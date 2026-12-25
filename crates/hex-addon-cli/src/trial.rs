//! `hex-addon test`: asks an add-on for everything its manifest promises, the way Hex does. The gate, the limits and what is kept of an
//! answer are those of the app ([`AddonHost`], in a folder that is thrown away); only the user, the library and the web are made up. The
//! script runs in Node.js, in the sandbox script of Hex (`bridge.mjs`).

use crate::made_up::{MadeUp, Page};
use hex_addons::content::{MAX_ITEMS, MAX_TILES};
use hex_addons::manifest::{Manifest, StoreDef};
use hex_addons::providers::MAX_OFFERS;
use hex_addons::store::MAX_GAMES;
use hex_addons::{AddonHost, Outcome};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

const FILES: [(&str, &str); 3] = [
    ("frame.js", include_str!("../../hex-app/ui/addon-runtime/frame.js")),
    ("runtime.mjs", include_str!("runtime.mjs")),
    ("bridge.mjs", include_str!("bridge.mjs")),
];
/// How long Hex waits (`ui/js/addons.js`), in ms.
const START: u64 = 6000;
const CALL: u64 = 5000;
const PING: u64 = 4000;
const TASK: u64 = 8000;
/// Presses of the same kind that are tried.
const PRESSES: usize = 5;

/// What became of it.
pub enum Ran {
    Well {
        warnings: usize,
    },
    Badly,
    /// The program `node` is not there, does not start, or is too old.
    NoNode(String),
}

/// The throw-away folder of a run.
struct Tmp(PathBuf);
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A folder that is there already is somebody else's, or was left by a run that was killed: what is in it would run, so the next name is
/// taken.
fn own_folder(temp: &Path, id: u32) -> Result<Tmp, String> {
    let mut n = 0;
    loop {
        let d = temp.join(format!("hex-addon-test-{id}-{n}"));
        match std::fs::create_dir(&d) {
            Ok(()) => return Ok(Tmp(d)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && n < 100 => n += 1,
            Err(e) => return Err(format!("{}: {e}", d.display())),
        }
    }
}

pub fn run(dir: &Path, lang: &str, up: &MadeUp) -> Result<Ran, String> {
    if let Err(e) = node_version() {
        return Ok(Ran::NoNode(e));
    }
    let tmp = own_folder(&std::env::temp_dir(), std::process::id())?;
    for (name, text) in FILES {
        std::fs::write(tmp.0.join(name), text).map_err(|e| e.to_string())?;
    }
    let mut first = Trial::new(dir, &tmp.0, "a", lang, up, false)?;
    if first.manifest.entry.is_none() {
        println!("  no script: nothing to run");
        return Ok(Ran::Well { warnings: 0 });
    }
    if first.uses_web() {
        println!("  web       {}", up.about());
    }
    first.all();
    let (errors, mut warnings) = (first.errors.len(), first.warnings);
    // a television without a network is an ordinary evening
    if first.uses_web() && errors == 0 && first.fetched > 0 {
        let mut off = Trial::new(dir, &tmp.0, "b", lang, up, true)?;
        off.all();
        if off.errors.is_empty() {
            println!("  without a network it answers too");
        } else {
            warnings += 1;
            for e in off.errors.iter().take(4) {
                println!("  warning   without a network: {e}");
            }
            println!("            Hex then shows nothing. Better: catch the error, and answer with what hex.storage kept, with [], or a press with a toast.");
        }
    }
    Ok(if errors > 0 { Ran::Badly } else { Ran::Well { warnings } })
}

/// The oldest Node.js whose JavaScript is close to that of WebView2, where add-ons run (`Object.groupBy`, `Promise.withResolvers`, the methods of
/// `Set` and of iterators): under an older one a good add-on would be called broken.
pub const NODE: u32 = 22;

fn node_version() -> Result<(), String> {
    let o = Command::new("node").arg("--version").env_remove(crate::KEY_VARIABLE).output().map_err(|e| e.to_string())?;
    new_enough(String::from_utf8_lossy(&o.stdout).trim())
}

/// `said`: the answer of `node --version`, like `v22.11.0`.
fn new_enough(said: &str) -> Result<(), String> {
    match said.trim_start_matches('v').split('.').next().and_then(|n| n.parse::<u32>().ok()) {
        Some(n) if n >= NODE => Ok(()),
        _ => Err(format!("version {said} is too old")),
    }
}

/// One running copy of the script.
struct Node {
    child: Child,
    to: ChildStdin,
    from: Receiver<Value>,
}

impl Node {
    fn start(tmp: &Path) -> Result<Node, String> {
        let mut c = Command::new("node");
        // as the CSP of the sandbox: no eval, no new Function
        c.args(["--disallow-code-generation-from-strings", "bridge.mjs"]).current_dir(tmp);
        c.env_remove(crate::KEY_VARIABLE).stdin(Stdio::piped()).stdout(Stdio::piped()); // the add-on's code runs there
        let mut child = c.spawn().map_err(|e| format!("Node.js did not start: {e}"))?;
        let (Some(to), Some(out)) = (child.stdin.take(), child.stdout.take()) else { return Err("Node.js has no input".into()) };
        let (tx, from) = channel();
        std::thread::spawn(move || {
            for l in BufReader::new(out).lines().map_while(Result::ok) {
                if serde_json::from_str(&l).is_ok_and(|v: Value| tx.send(v).is_err()) {
                    break;
                }
            }
        });
        Ok(Node { child, to, from })
    }

    fn say(&mut self, m: &Value) {
        let _ = self.to.write_all(format!("{m}\n").as_bytes()).and_then(|()| self.to.flush());
    }
}

impl Drop for Node {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Trial<'a> {
    host: AddonHost,
    id: String,
    manifest: Manifest,
    tmp: PathBuf,
    lang: &'a str,
    up: &'a MadeUp,
    /// The second run: no web at all, and only the errors count.
    offline: bool,
    node: Option<Node>,
    /// The question under way got `{}`, the page nobody wrote.
    blank: bool,
    seq: u64,
    /// The last line of the add-on's log that was shown.
    seen: u64,
    started: Instant,
    /// Time that is taken as passed: somebody who presses is not a machine, and the limits of Hex count the seconds.
    ahead_ms: u64,
    calls: u64,
    fetched: usize,
    errors: Vec<String>,
    warnings: usize,
    folders: Vec<String>,
    told: Vec<String>,
}

type Object = serde_json::Map<String, Value>;

fn list(v: &Value) -> &[Value] {
    v.as_array().or_else(|| v.get("items").and_then(Value::as_array)).map_or(&[], Vec::as_slice)
}

fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or_default()
}

fn plural(n: usize, one: &str) -> String {
    match (n, one.strip_suffix('y')) {
        (1, _) => format!("1 {one}"),
        (_, Some(stem)) => format!("{n} {stem}ies"),
        _ => format!("{n} {one}s"),
    }
}

/// `3 games: Pebble, Puddle, Meadow`.
fn named(all: &[Value], one: &str) -> String {
    let name = |x: &Value| [text(x, "title"), text(x, "game")].into_iter().find(|s| !s.is_empty()).unwrap_or("?").to_string();
    let names: Vec<String> = all.iter().take(6).map(name).collect();
    let more = if all.len() > 6 { format!(" and {} more", all.len() - 6) } else { String::new() };
    if all.is_empty() {
        format!("no {one}: an empty list")
    } else {
        format!("{}: {}{more}", plural(all.len(), one), names.join(", "))
    }
}

/// What a press leads to, in words.
fn outcome(v: &Value) -> Option<String> {
    let l = v.get("launch").filter(|l| !l.is_null());
    let mut parts = Vec::new();
    if let Some(t) = v.get("toast").and_then(Value::as_str) {
        parts.push(format!("shows \"{t}\""));
    }
    if let Some(u) = l.and_then(|l| l.get("url")).and_then(Value::as_str) {
        parts.push(format!("opens {u}"));
    } else if let Some(l) = l {
        parts.push(format!("starts {} {}", text(l, "exe"), l.get("args").map_or(String::new(), Value::to_string)));
    }
    if let Some(p) = v.get("play").and_then(Value::as_str) {
        parts.push(format!("starts the game {p}"));
    }
    (!parts.is_empty()).then(|| parts.join(", "))
}

impl<'a> Trial<'a> {
    fn new(dir: &Path, tmp: &Path, name: &str, lang: &'a str, up: &'a MadeUp, offline: bool) -> Result<Trial<'a>, String> {
        let host = AddonHost::open(&tmp.join(name));
        host.set_dev_mode(true);
        let id = host.dev_link(dir)?.id;
        let manifest = hex_addons::package::read_source(dir).map_err(|e| e.to_string())?.manifest;
        host.set_enabled(&id, true)?;
        host.grant_all(&id)?;
        for p in &manifest.permissions {
            host.set_permission(&id, p, true)?;
        }
        for o in &manifest.overrides {
            host.set_override(o, &id, true)?;
        }
        for (k, v) in &up.settings {
            // --set knows only texts: `count=5` is a number where the setting is one
            let plain = || v.as_str().and_then(|s| serde_json::from_str(s).ok()).map_or(Err("".to_string()), |x| host.set_setting(&id, k, &x));
            host.set_setting(&id, k, v).or_else(|e| plain().map_err(|_| e)).map_err(|e| {
                let known: Vec<&str> = manifest.contributes.settings.iter().map(|f| f.key.as_str()).collect();
                format!("the setting \"{k}\": {e}. The settings of this add-on: {}", if known.is_empty() { "none".into() } else { known.join(", ") })
            })?;
        }
        let seen = host.dev_log(&id, 0).last().map_or(0, |l| l.seq);
        Ok(Trial {
            host,
            id,
            manifest,
            tmp: tmp.to_path_buf(),
            lang,
            up,
            offline,
            node: None,
            blank: false,
            seq: 0,
            seen,
            started: Instant::now(),
            ahead_ms: 0,
            calls: 0,
            fetched: 0,
            errors: Vec::new(),
            warnings: 0,
            folders: Vec::new(),
            told: Vec::new(),
        })
    }

    fn uses_web(&self) -> bool {
        self.manifest.permissions.iter().any(|p| p.starts_with("net:"))
    }

    // ---- what is printed

    fn say(&self, what: &str, text: &str) {
        if !self.offline {
            println!("  {what:<9} {text}");
        }
    }
    fn error(&mut self, text: String) {
        self.say("error", &text);
        if !self.errors.contains(&text) {
            self.errors.push(text);
        }
    }
    fn warn(&mut self, text: &str) {
        self.warnings += 1;
        self.say("warning", text);
    }

    /// Shows what came into the log since the last time. `lost`: what Hex dropped was all of an answer, or whole entries of it.
    fn log(&mut self, lost: bool) {
        for l in self.host.dev_log(&self.id, self.seen) {
            self.seen = l.seq;
            match (l.source, l.level) {
                ("addon", "error") => self.error(format!("log: {}", l.text)),
                ("addon", level) => self.say("log", &format!("{level:<5} {}", l.text)),
                _ if lost || l.level == "error" || l.text.starts_with("hex.") => self.error(l.text),
                _ => self.warn(&l.text),
            }
        }
    }

    // ---- the script

    fn now(&self) -> u64 {
        1_000_000 + self.ahead_ms + u64::try_from(self.started.elapsed().as_millis()).unwrap_or(0)
    }

    fn boot(&mut self) -> Result<(), String> {
        self.node = None;
        let code = self.host.entry_source(&self.id).map_err(|e| e.message)?;
        let mut node = Node::start(&self.tmp)?;
        let m = &self.manifest;
        node.say(&json!({ "t": "boot", "code": code, "api": m.api_version, "events": m.contributes.events, "dev": true, "file": m.entry }));
        self.node = Some(node);
        self.wait(START, "ready", 0).map(|_| ()).map_err(|e| format!("it does not start: {e}"))
    }

    /// Serves the add-on's calls until it sends `kind` (and `id`), as the page of Hex does.
    fn wait(&mut self, ms: u64, kind: &str, id: u64) -> Result<Value, String> {
        let mut end = Instant::now() + Duration::from_millis(ms);
        loop {
            let left = end.saturating_duration_since(Instant::now());
            let Some(node) = &self.node else { return Err("it does not run any more".into()) };
            // asked while the page before was still under way: Hex loads those side by side, and here they come one after the other
            let ready = node.from.try_recv().ok();
            let beside = ready.is_some();
            let m = match ready.map_or_else(|| node.from.recv_timeout(left), Ok) {
                Ok(m) => m,
                Err(RecvTimeoutError::Timeout) => {
                    self.node = None;
                    return Err(format!("no answer in {} s. Hex then ends the add-on", ms as f64 / 1000.0));
                }
                Err(RecvTimeoutError::Disconnected) => {
                    self.node = None;
                    return Err("Node.js ended".into());
                }
            };
            match text(&m, "t") {
                "call" => {
                    self.calls += 1;
                    let since = Instant::now();
                    let (method, params) = (text(&m, "method").to_string(), m.get("params").cloned().unwrap_or(json!({})));
                    let mut reply = match self.serve(&method, &params) {
                        Ok(v) => json!({ "ok": true, "value": v }),
                        Err((code, message)) => json!({ "ok": false, "error": { "code": code, "message": message } }),
                    };
                    if beside && method == "net.fetch" {
                        end += since.elapsed();
                    }
                    reply["t"] = json!("reply");
                    reply["id"] = m["id"].clone();
                    if let Some(n) = &mut self.node {
                        n.say(&reply);
                    }
                }
                "fatal" => {
                    self.node = None;
                    return Err(text(&m, "error").to_string());
                }
                t if t == kind && (kind != "result" || m["id"].as_u64() == Some(id)) => return Ok(m),
                _ => {}
            }
        }
    }

    fn serve(&mut self, method: &str, params: &Value) -> Result<Value, (&'static str, String)> {
        let out = self.host.call(&self.id, method, params, self.now()).map_err(|e| (e.code, e.message))?;
        self.log(false);
        Ok(match out {
            Outcome::Value(v) => v,
            Outcome::Toast(t) => {
                self.say("shows", &t);
                json!(true)
            }
            Outcome::Notify { title, body } => {
                self.say("shows", &if body.is_empty() { title } else { format!("{title}: {body}") });
                json!(true)
            }
            Outcome::Refresh => {
                self.say("refresh", "Hex would ask for its rows, games and stores again");
                json!(true)
            }
            Outcome::Games { activity, id } => {
                let all = self.up.games.iter().filter(|g| id.as_ref().is_none_or(|id| text(g, "id") == id)).map(|g| {
                    let mut g = g.clone();
                    if let Some(o) = g.as_object_mut().filter(|_| !activity) {
                        o.retain(|k, _| ["id", "title", "source", "installed"].contains(&k.as_str()));
                    }
                    g
                });
                if id.is_some() {
                    all.into_iter().next().unwrap_or(Value::Null)
                } else {
                    all.collect()
                }
            }
            Outcome::Fetch(req) => {
                self.fetched += 1;
                self.blank |= !self.offline && self.up.blank();
                let what = format!("{} {}", req.method, req.url);
                let page = if self.offline { Page::NoAnswer } else { self.up.answer(&req) };
                let (reply, line) = match page {
                    Page::Real(r) => {
                        let line = r.as_ref().map_or_else(|e| format!("no answer: {e}"), |r| format!("{} ({} characters)", r.status, r.text.chars().count()));
                        (r.map(|r| serde_json::to_value(r).unwrap_or_default()), line)
                    }
                    Page::Text { status, text } => {
                        let line = format!("{status} {}", text.chars().take(80).collect::<String>());
                        (Ok(json!({ "status": status, "ok": (200..300).contains(&status), "text": text, "truncated": false })), line)
                    }
                    Page::NoAnswer => (Err("host not found".into()), "no answer".into()),
                    Page::Unknown => {
                        (Err("host not found".into()), format!("no answer: nothing in \"web\" fits. Add \"{}\": {{ ... }}", crate::made_up::path_of(&req.url)))
                    }
                };
                // a store is asked for its downloads every second: the same line once
                let line = format!("{what} -> {line}");
                if !self.told.contains(&line) {
                    self.say("web", &line);
                    self.told.push(line);
                }
                return reply.map_err(|e| ("failed", e));
            }
        })
    }

    /// One question of Hex. `None`: it went wrong, and was said.
    fn ask(&mut self, method: &str, mut params: Value, ms: u64) -> Option<Value> {
        if self.node.is_none() {
            // it was ended by the question before: Hex starts it again for the next one
            if let Err(e) = self.boot() {
                self.error(e);
                return None;
            }
        }
        self.seq += 1;
        self.blank = false;
        params["lang"] = json!(self.lang);
        let id = self.seq;
        if let Some(n) = &mut self.node {
            n.say(&json!({ "t": "invoke", "id": id, "method": method, "params": params }));
        }
        let r = self.wait(ms, "result", id).and_then(|m| match m["ok"].as_bool() {
            Some(true) => Ok(m.get("value").cloned().unwrap_or(Value::Null)),
            _ => Err(if text(&m, "where").is_empty() { text(&m, "error") } else { text(&m, "where") }.to_string()),
        });
        self.log(false);
        match r {
            Ok(v) => {
                self.pick_folders(&v);
                Some(v)
            }
            Err(e) => {
                self.error(format!("{method}: {e}"));
                if self.blank {
                    self.say("", "  the web it asked is made up and answered {}. Write what the page really says into hexaddon.test.json, or use --online");
                }
                None
            }
        }
    }

    /// Something the user does: the seconds before it have passed.
    fn press(&mut self, method: &str, params: Value) -> Option<Value> {
        self.ahead_ms += 30_000;
        self.ask(method, params, CALL)
    }

    /// Programs start only in folders the user picked. Nobody is here to pick one, so the folder of a program it names is taken.
    fn pick_folders(&mut self, v: &Value) {
        match v {
            Value::Object(o) => {
                if let Some(exe) = o.get("exe").and_then(Value::as_str) {
                    let dir = exe.rfind(['\\', '/']).map_or("", |i| &exe[..i]).to_string();
                    if !self.folders.contains(&dir) && self.host.add_exe_root(&self.id, &dir).is_ok() {
                        self.say("folder", &format!("{dir}, as if the user had picked it for the programs of this add-on"));
                        self.folders.push(dir);
                    }
                }
                o.values().for_each(|x| self.pick_folders(x));
            }
            Value::Array(a) => a.iter().for_each(|x| self.pick_folders(x)),
            _ => {}
        }
    }

    // ---- everything the manifest promises

    fn all(&mut self) {
        if let Err(e) = self.boot() {
            self.log(false);
            return self.error(e);
        }
        self.log(false);
        self.say("started", "and waits for questions");
        let c = self.manifest.contributes.clone();
        for s in &c.home_sections {
            self.section(&s.id);
        }
        for s in &c.library_sources {
            if let Some(raw) = self.ask("library.games", json!({ "source": s.id }), CALL) {
                let kept = self.host.sanitize(&self.id, "games", &raw).map(|l| serde_json::to_value(l).unwrap_or_default());
                self.kept(&format!("library.games ({})", s.id), "game", &raw, kept);
            }
        }
        for s in c.store_sources.iter().filter(|s| s.kind == "deals") {
            if let Some(raw) = self.ask("store.data", json!({ "source": s.id }), CALL) {
                let kept = self.host.sanitize_rich(&self.id, "store", &raw);
                self.kept(&format!("store.data ({})", s.id), "offer", &raw, kept);
            }
        }
        for b in self.manifest.overrides.clone() {
            self.provider(&b, &c.provider.as_ref().map(|p| p.capabilities.clone()).unwrap_or_default());
        }
        for s in &c.stores {
            self.store(s);
        }
        let game = self.game();
        for h in &c.launch_hooks {
            let method = if h.when == "before" { "launch.before" } else { "launch.after" };
            self.ahead_ms += 30_000;
            if let Some(raw) = self.ask(method, json!({ "hook": h.id, "game": game }), u64::from(h.timeout_ms.unwrap_or(1500))) {
                let kept = self.host.sanitize_rich(&self.id, "hook", &raw);
                self.pressed(&format!("{method} ({})", h.id), &raw, kept, true);
            }
        }
        for a in &c.game_actions {
            if let Some(raw) = self.press("game.action", json!({ "action": a.id, "game": game })) {
                let kept = self.host.sanitize_rich(&self.id, "action", &raw);
                self.pressed(&format!("game.action ({})", a.id), &raw, kept, false);
            }
        }
        for p in &c.game_panels {
            self.panel(&p.id);
        }
        for m in &c.metadata {
            if let Some(raw) = self.press("metadata.get", json!({ "provider": m.id, "game": game })) {
                match self.host.sanitize_rich(&self.id, "metadata", &raw) {
                    Ok(v) => {
                        let shown: Vec<String> = v
                            .as_object()
                            .into_iter()
                            .flatten()
                            .filter(|(_, x)| !x.is_null() && x.as_array().is_none_or(|a| !a.is_empty()))
                            .map(|(k, x)| format!("{k} {x}"))
                            .collect();
                        self.say(
                            "answered",
                            &format!(
                                "metadata.get ({}): {}",
                                m.id,
                                if shown.is_empty() { "nothing about this game".into() } else { shown.join(", ").chars().take(200).collect::<String>() }
                            ),
                        );
                    }
                    Err(e) => self.error(format!("metadata.get: {}", e.message)),
                }
                self.log(false);
            }
        }
        for x in &c.commands {
            if let Some(raw) = self.press("command.run", json!({ "command": x.id })) {
                let kept = self.host.sanitize_rich(&self.id, "command", &raw);
                self.pressed(&format!("command.run ({})", x.id), &raw, kept, false);
            }
        }
        for t in &c.tasks {
            // twice: what a task notices is often a change since the last time
            for n in ["", ", the second time"] {
                self.ahead_ms += 15 * 60_000;
                if self.ask("task.run", json!({ "task": t.id }), TASK).is_none() {
                    break;
                }
                self.say("answered", &format!("task.run ({}){n}", t.id));
            }
        }
        for name in &c.events {
            self.event(name);
        }
        self.settle("events");
    }

    /// The first installed game of the library, as much of it as Hex hands over.
    fn game(&self) -> Value {
        let g = self.up.games.iter().find(|g| g["installed"] == json!(true)).or(self.up.games.first()).cloned().unwrap_or_default();
        self.game_for(&g)
    }

    fn game_for(&self, g: &Value) -> Value {
        if self.manifest.permissions.iter().any(|p| p == "games.read") {
            json!({ "id": g["id"], "title": g["title"], "source": g["source"], "installed": g["installed"] })
        } else {
            json!({ "id": g["id"] })
        }
    }

    /// Says what is left of a list.
    fn kept(&mut self, what: &str, one: &str, raw: &Value, kept: Result<Value, hex_addons::ApiError>) -> Vec<Value> {
        match kept {
            Ok(v) => {
                let got = list(&v).to_vec();
                self.say("answered", &format!("{what}: {}", named(&got, one)));
                // what is over the limit is a warning, an entry that is gone is a mistake
                let full = [MAX_TILES, MAX_OFFERS, MAX_ITEMS, MAX_GAMES].contains(&got.len());
                let gone = list(raw).len() != got.len() && !full || raw.as_array().or_else(|| raw.get("items")?.as_array()).is_none();
                self.log(gone);
                got
            }
            Err(e) => {
                self.log(true);
                self.error(format!("{what}: {}", e.message));
                Vec::new()
            }
        }
    }

    /// Says what a press leads to. `quiet`: no answer is a good answer.
    fn pressed(&mut self, what: &str, raw: &Value, kept: Result<Value, hex_addons::ApiError>, quiet: bool) {
        match kept {
            Ok(v) => match outcome(&v) {
                Some(o) => {
                    self.say("answered", &format!("{what}: {o}"));
                    self.log(false);
                }
                None => {
                    self.say("answered", &format!("{what}: {}", if quiet { "done, and no message" } else { "nothing. The user sees no reply to the press" }));
                    self.log(!raw.is_null() && raw.as_object().is_none_or(|o| !o.is_empty()));
                }
            },
            Err(e) => {
                self.log(true);
                self.error(format!("{what}: {}", e.message));
            }
        }
    }

    fn section(&mut self, id: &str) {
        let Some(raw) = self.ask("home.section", json!({ "section": id }), CALL) else { return };
        let kept = self.host.sanitize(&self.id, "tiles", &raw).map(|l| serde_json::to_value(l).unwrap_or_default());
        let tiles = self.kept(&format!("home.section ({id})"), "tile", &raw, kept);
        let own: Vec<&Value> = tiles.iter().filter(|t| t["launch"].is_null() && t["game"].is_null()).collect();
        for t in tiles.iter().filter_map(|t| t["game"].as_str()) {
            if !self.up.games.iter().any(|g| text(g, "id") == t) {
                self.warn(&format!("home.section: the game {t} is not in the library"));
            }
        }
        for t in own.iter().take(PRESSES) {
            let item = text(t, "id");
            if let Some(raw) = self.press("tile.activate", json!({ "section": id, "item": item })) {
                let kept = self.host.sanitize_rich(&self.id, "action", &raw);
                self.pressed(&format!("tile.activate ({item})"), &raw, kept, false);
            } else {
                break;
            }
        }
    }

    fn panel(&mut self, id: &str) {
        // a panel may have nothing to say about a game, so a few are tried
        let games: Vec<Value> = self.up.games.iter().take(10).map(|g| self.game_for(g)).collect();
        for game in games {
            let about = text(&game, "id").to_string();
            let Some(raw) = self.press("game.panel", json!({ "panel": id, "game": game })) else { return };
            if raw.get("ui").or(raw.get("type")).is_none_or(Value::is_null) {
                let _ = self.host.sanitize_rich(&self.id, "panel", &raw);
                self.log(!raw.is_null());
                continue;
            }
            let mut buttons = self.draw(&format!("game.panel ({id}, {about})"), &raw);
            buttons.truncate(PRESSES);
            for b in buttons {
                if let Some(raw) = self.press("game.panel", json!({ "panel": id, "game": game, "action": b })) {
                    if raw.is_null() {
                        self.error(format!(
                            "game.panel, button \"{b}\": the answer is nothing, and the panel has to be drawn again. Answer {{ ui }}, as without the button"
                        ));
                    } else {
                        self.draw(&format!("game.panel, button \"{b}\""), &raw);
                    }
                }
            }
            return;
        }
        self.warn(&format!(
            "game.panel ({id}) has nothing to say about any game of the library. Give it one with \"games\"{} in hexaddon.test.json",
            if self.uses_web() { ", or the page it asks for with \"web\"," } else { "" }
        ));
    }

    /// Shows a panel as lines and gives its buttons back.
    fn draw(&mut self, what: &str, raw: &Value) -> Vec<String> {
        fn lines(n: &Value, out: &mut Vec<String>, buttons: &mut Vec<String>) {
            match text(n, "type") {
                "stack" => n["children"].as_array().into_iter().flatten().for_each(|c| lines(c, out, buttons)),
                "row" => out.push(format!("{}  {}", text(n, "label"), text(n, "value"))),
                "progress" => out.push(format!("{}  {:.0} %", text(n, "label"), n["value"].as_f64().unwrap_or(0.0) * 100.0)),
                "button" => {
                    out.push(format!("[ {} ]", text(n, "label")));
                    buttons.push(text(n, "id").to_string());
                }
                "image" | "divider" => {}
                _ => out.push(text(n, "text").to_string()),
            }
        }
        let (mut out, mut buttons) = (Vec::new(), Vec::new());
        match self.host.sanitize_rich(&self.id, "panel", raw) {
            Ok(v) => {
                lines(&v, &mut out, &mut buttons);
                self.say("answered", &format!("{what}:"));
                out.iter().for_each(|l| self.say("", &format!("  | {l}")));
                self.log(out.is_empty());
            }
            Err(_) => self.log(true),
        }
        buttons
    }

    fn provider(&mut self, builtin: &str, caps: &[String]) {
        let has = |c: &str| caps.iter().any(|x| x == c);
        let mut game = json!({ "id": "1", "title": "Ten" });
        if has("library") {
            let Some(raw) = self.ask("provider.library", json!({ "provider": builtin }), CALL) else { return };
            let kept = self.host.sanitize_provider(&self.id, builtin, "library", &raw);
            let games = self.kept(&format!("provider.library ({builtin})"), "game", &raw, kept);
            if let Some(g) = games.first() {
                game = json!({ "id": g["id"], "title": g["title"] });
            }
            for g in games.iter().filter(|_| has("launch")).take(PRESSES) {
                let id = text(g, "id");
                let Some(raw) = self.press("provider.launch", json!({ "provider": builtin, "game": id })) else { break };
                let kept = self.host.sanitize_provider(&self.id, builtin, "launch", &raw).map(|l| json!({ "launch": l }));
                self.pressed(&format!("provider.launch ({id})"), &raw, kept, false);
            }
        }
        if has("art") {
            if let Some(raw) = self.ask("provider.art", json!({ "provider": builtin, "game": game }), CALL) {
                let kept = self.host.sanitize_provider(&self.id, builtin, "art", &raw).unwrap_or_default();
                let got: Vec<&str> = kept.as_object().into_iter().flatten().filter(|(_, v)| !v.is_null()).map(|(k, _)| k.as_str()).collect();
                self.say("answered", &format!("provider.art: {}", if got.is_empty() { "no pictures".into() } else { got.join(", ") }));
                self.log(false);
            }
        }
    }

    // ---- a store: every declared action, in an order a user could press them

    fn store_list(&mut self, st: &StoreDef, what: &str, say: bool) -> Option<Vec<Value>> {
        let raw = self.ask(&format!("store.{what}"), json!({ "store": st.id }), CALL)?;
        let kept = self.host.store_answer(&self.id, &st.id, what, &raw);
        if say {
            return Some(self.kept(&format!("store.{what} ({})", st.id), if what == "library" { "game" } else { "download" }, &raw, kept));
        }
        self.log(false);
        kept.ok().map(|v| list(&v).to_vec())
    }

    /// What `store.downloads` says about a game.
    fn download(&mut self, st: &StoreDef, game: &str) -> Option<String> {
        let all = self.store_list(st, "downloads", false)?;
        let d = all.iter().find(|d| text(d, "game") == game)?;
        let part = match (d["bytesDone"].as_f64(), d["bytesTotal"].as_f64()) {
            (Some(a), Some(b)) if b > 0.0 => format!(" {:.0} %", a / b * 100.0),
            _ => String::new(),
        };
        self.say("", &format!("  {game}: {}{part}", text(d, "state")));
        Some(text(d, "state").to_string())
    }

    fn store_do(&mut self, st: &StoreDef, what: &str, game: &str, target: bool) -> bool {
        let mut q = json!({ "store": st.id, "game": game });
        if target {
            // as Hex says it on this computer
            let drive = if std::path::MAIN_SEPARATOR == '\\' { "D:" } else { "~" };
            q["target"] = json!({ "drive": drive, "freeBytes": 1_000_000_000_000_u64 });
        }
        let Some(raw) = self.press(&format!("store.{what}"), q) else { return false };
        let kept = self.host.store_answer(&self.id, &st.id, what, &raw);
        self.pressed(&format!("store.{what} ({game})"), &raw, kept, what != "launch");
        true
    }

    fn store(&mut self, st: &StoreDef) {
        let has = |c: &str| st.capabilities.iter().any(|x| x == c);
        let Some(games) = self.store_list(st, "library", true) else { return };
        if games.is_empty() {
            return self.warn("a store without games: nothing else of it can be tried. Give it some with \"web\" in hexaddon.test.json");
        }
        let find = |f: &dyn Fn(&Value) -> bool| games.iter().find(|g| f(g)).map(|g| text(g, "id").to_string());
        let free = find(&|g| g["installed"] != json!(true));
        let own = find(&|g| g["installed"] == json!(true));
        let old = find(&|g| g["updateAvailable"] == json!(true));
        let skip = |me: &Self, what: &str, why: &str| me.say("skipped", &format!("store.{what}: {why}"));
        if self.up.online {
            // it would really install and uninstall something, in the account whose key was given
            for what in ["install", "update", "move", "uninstall"].into_iter().filter(|w| has(w)) {
                skip(self, what, "with --online it would really happen. Press it in Hex, or test without --online");
            }
        }
        let has = |c: &str| has(c) && (!self.up.online || matches!(c, "launch" | "progress"));
        if has("install") {
            match &free {
                None => skip(self, "install", "every game of the answer is installed"),
                Some(g) => {
                    if self.store_do(st, "install", g, has("driveChoice")) && has("progress") {
                        self.expect(st, g, "install", |s| matches!(s, Some(s) if s != "failed"), "is in its list, so that the user sees it start");
                        if has("pause") {
                            self.store_do(st, "pause", g, false);
                            self.expect(st, g, "pause", |s| s == Some("paused"), "says 'paused'");
                            self.store_do(st, "resume", g, false);
                            self.expect(st, g, "resume", |s| matches!(s, Some(s) if s != "paused"), "does not say 'paused' any more");
                        }
                        if has("cancel") {
                            self.store_do(st, "cancel", g, false);
                            self.expect(st, g, "cancel", |s| matches!(s, None | Some("failed")), "does not list it any more");
                        }
                    }
                }
            }
        }
        if has("update") {
            match &old {
                None => skip(self, "update", "no game of the answer has installed: true and updateAvailable: true"),
                Some(g) => {
                    self.store_do(st, "update", g, false);
                }
            }
        }
        for (what, target) in [("launch", false), ("move", true), ("uninstall", false)] {
            if has(what) {
                match &own {
                    None => skip(self, what, "no game of the answer is installed"),
                    Some(g) => {
                        self.store_do(st, what, g, target);
                    }
                }
            }
        }
        if has("progress") {
            self.store_list(st, "downloads", true);
        }
    }

    /// A made-up web cannot know what was pressed, so a list that does not follow is a hint and no mistake.
    fn expect(&mut self, st: &StoreDef, game: &str, after: &str, good: fn(Option<&str>) -> bool, want: &str) {
        let s = self.download(st, game);
        if self.node.is_some() && !good(s.as_deref()) {
            self.warn(&format!(
                "after store.{after} of \"{game}\" a good store.downloads {want}, and it {}",
                s.map_or("does not list it".into(), |s| format!("says '{s}'"))
            ));
        }
    }

    // ---- events

    fn event(&mut self, name: &str) {
        let game = self.up.games.iter().find(|g| g["installed"] == json!(true)).or(self.up.games.first()).cloned().unwrap_or_default();
        let ids: Vec<&Value> = self.up.games.iter().map(|g| &g["id"]).take(1).collect();
        let data = match name {
            "game.started" => json!({ "game": game }),
            "game.stopped" => json!({ "game": game, "seconds": 3600 }),
            "library.changed" => {
                json!({ "total": self.up.games.len(), "installed": self.up.games.iter().filter(|g| g["installed"] == json!(true)).count(), "added": ids, "removed": [] })
            }
            _ => {
                json!({ "id": game["id"], "source": game["source"], "title": game["title"], "kind": "install", "state": "done", "bytesDone": 1000, "bytesTotal": 1000 })
            }
        };
        self.ahead_ms += 30_000;
        for (_, data) in self.host.event_targets(name, &data, &Default::default()) {
            if self.node.is_none() && self.boot().is_err() {
                return;
            }
            let nobody = data.get("game").is_some_and(Value::is_null) || data.get("id").is_some_and(Value::is_null);
            self.say("told", &format!("{name} {data}{}", if nobody { ". Which game is said only with the permission games.read" } else { "" }));
            if let Some(n) = &mut self.node {
                n.say(&json!({ "t": "event", "name": name, "data": data }));
            }
            self.settle(name);
        }
    }

    /// Waits until the script is at rest: it answers a ping and asked for nothing since the last one.
    fn settle(&mut self, after: &str) {
        let end = Instant::now() + Duration::from_millis(TASK);
        while self.node.is_some() && Instant::now() < end {
            let before = self.calls;
            if let Some(n) = &mut self.node {
                n.say(&json!({ "t": "ping" }));
            }
            if let Err(e) = self.wait(PING, "pong", 0) {
                self.error(format!("{after}: {e}"));
            }
            self.log(false);
            if self.calls == before {
                break;
            }
        }
    }
}

/// A made-up game from the test file.
pub fn game_of(o: &Object) -> Value {
    let or = |k: &str, d: Value| o.get(k).cloned().unwrap_or(d);
    json!({
        "id": or("id", json!("steam:10")),
        "title": or("title", json!("Ten")),
        "source": or("source", json!(text(&or("id", json!("steam:10")), "").split(':').next().unwrap_or("steam"))),
        "installed": or("installed", json!(true)),
        "lastPlayed": or("lastPlayed", Value::Null),
        "playtimeSeconds": or("playtimeSeconds", json!(0)),
        "favorite": or("favorite", json!(false)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_node_that_is_taken_is_the_one_the_help_asks_for() {
        for (said, good) in [("v22.0.0", true), ("v24.24.0", true), ("v21.7.3", false), ("v18.20.4", false), ("", false)] {
            assert_eq!(super::new_enough(said).is_ok(), good, "{said}");
        }
        let main = include_str!("main.rs");
        let named: Vec<&str> = main.split("Node.js ").skip(1).map(|x| x.split(' ').next().unwrap()).filter(|x| x.parse::<u32>().is_ok()).collect();
        assert!(named.len() == 2 && named.iter().all(|n| *n == super::NODE.to_string()), "{named:?}");
    }

    #[test]
    fn a_folder_that_was_left_is_neither_used_nor_emptied() {
        let id = std::process::id();
        let first = own_folder(&std::env::temp_dir(), id).unwrap();
        std::fs::write(first.0.join("left.mjs"), "x").unwrap();
        let second = own_folder(&std::env::temp_dir(), id).unwrap();
        assert!(first.0 != second.0 && first.0.join("left.mjs").exists());
        assert_eq!(std::fs::read_dir(&second.0).unwrap().count(), 0);
    }
}
