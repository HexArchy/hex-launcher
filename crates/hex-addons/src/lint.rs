//! The addon check for developers: every problem of a folder at once, each with the file, the field, what is wrong and how to fix it.
//! It never decides anything: installing goes through [`crate::package`] and [`crate::manifest`], which stop at the first error.

use crate::manifest::{ext_of, Manifest, MANIFEST_FILE};
use crate::package::{self, ALLOWED_EXTS, MAX_FILE};
use crate::perms::{event_need, Permission, EVENTS, HOST_METHODS};
use crate::shape::{self, Places};
use serde::Serialize;
use serde_json::Value;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// The addon cannot be installed.
    Error,
    /// It installs, but something will not work as expected.
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Problem {
    pub level: Level,
    pub file: String,
    pub line: Option<usize>,
    pub field: Option<String>,
    pub message: String,
    pub hint: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Report {
    /// No errors (warnings are allowed).
    pub ok: bool,
    pub id: Option<String>,
    pub version: Option<String>,
    pub problems: Vec<Problem>,
}

impl Report {
    pub(crate) fn add(&mut self, level: Level, file: &str, field: Option<&str>, message: impl Into<String>, hint: Option<String>) {
        self.add_at(level, file, None, field, message, hint);
    }

    pub(crate) fn add_at(&mut self, level: Level, file: &str, line: Option<usize>, field: Option<&str>, message: impl Into<String>, hint: Option<String>) {
        if self.problems.len() < 40 {
            self.problems.push(Problem { level, file: file.into(), line, field: field.map(Into::into), message: message.into(), hint });
        }
    }
}

pub(crate) const PERMISSIONS: [&str; 20] = [
    "storage",
    "notifications",
    "games.read",
    "home.sections",
    "game.actions",
    "library.source",
    "theme",
    "launch.exe",
    "game.panels",
    "store.data",
    "metadata",
    "wallpapers",
    "launch.hooks",
    "commands",
    "background",
    "games.activity",
    "events.library",
    "events.games",
    "events.downloads",
    "store.provider",
];

fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.to_lowercase().chars().take(40).collect(), b.to_lowercase().chars().collect());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let cost = if x == y { prev } else { 1 + prev.min(row[j]).min(row[j + 1]) };
            prev = std::mem::replace(&mut row[j + 1], cost);
        }
    }
    row[b.len()]
}

/// `Did you mean "x"?` for a close enough name, or for the first half of one (`store` for `store.data`).
pub fn near<'a>(word: &str, known: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let known: Vec<&str> = known.into_iter().collect();
    let halves: Vec<String> = known.iter().filter(|k| k.strip_prefix(word).is_some_and(|r| r.starts_with('.'))).map(|k| format!("\"{k}\"")).collect();
    if !word.is_empty() && !halves.is_empty() {
        return Some(format!("Did you mean {}?", halves.join(" or ")));
    }
    let best = known.into_iter().filter(|k| !k.is_empty()).map(|k| (distance(word, k), k)).min()?;
    (best.0 <= 3 && best.0 < best.1.len()).then(|| format!("Did you mean \"{}\"?", best.1))
}

/// Checks a folder. Never fails: a folder that cannot be read is a report with one error.
pub fn check_folder(dir: &Path) -> Report {
    let mut r = Report::default();
    if !dir.is_dir() {
        r.add(Level::Error, "", None, "this is not a folder", None);
        return r;
    }
    let mut places = Places::default();
    let raw = match std::fs::metadata(dir.join(MANIFEST_FILE)).map_err(|e| e.to_string()) {
        Ok(m) if m.len() > 256 * 1024 => Err("the file is too large".to_string()),
        Ok(_) => std::fs::read_to_string(dir.join(MANIFEST_FILE)).map_err(|e| e.to_string()),
        Err(e) => Err(e),
    };
    match raw {
        Err(_) if !dir.join(MANIFEST_FILE).exists() => {
            r.add(Level::Error, MANIFEST_FILE, None, "the file is missing", Some("Every add-on needs hexaddon.json at the top of its folder.".into()));
        }
        Err(e) => r.add(Level::Error, MANIFEST_FILE, None, e, Some("Save it as UTF-8 text.".into())),
        Ok(text) => {
            places = Places::of(&text);
            check_manifest(&text, &places, &mut r);
        }
    }
    check_files(dir, &mut r);
    check_named(dir, &places, &mut r);
    let has_error = |r: &Report| r.problems.iter().any(|p| p.level == Level::Error);
    if !has_error(&r) {
        match package::read_source(dir) {
            Ok(p) => {
                check_package(&p, &mut r);
                check_code(&p, &mut r);
                let entry = p.manifest.entry.as_ref().and_then(|e| p.files.iter().find(|(f, _)| f == e));
                crate::texts::check(&p, entry.and_then(|(_, b)| std::str::from_utf8(b).ok()), &mut r);
                check_themes(&p, &mut r);
            }
            Err(package::PackageError::Format(e)) => r.add(Level::Error, MANIFEST_FILE, None, e, None),
            Err(e) => r.add(Level::Error, dir.file_name().map_or("".into(), |n| n.to_string_lossy()).as_ref(), None, e.to_string(), None),
        }
    }
    r.ok = !has_error(&r);
    for p in r.problems.iter_mut().filter(|p| p.file == MANIFEST_FILE && p.line.is_none()) {
        p.line = p.field.as_ref().and_then(|f| places.line(f));
    }
    r
}

const JSON_HINT: &str = "JSON allows no comments and no comma after the last item, and every name is in double quotes.";

/// `trailing comma at line 3 column 1` without the place, which stands beside it.
fn json_fault(e: &serde_json::Error) -> String {
    let what = e.to_string();
    format!("not valid JSON at line {}, column {}: {}", e.line(), e.column(), what.split(" at line ").next().unwrap_or_default())
}

fn check_manifest(text: &str, places: &Places, r: &mut Report) {
    let v: Value = match serde_json::from_str(text.trim_start_matches('\u{feff}')) {
        Ok(v) => v,
        Err(e) => {
            r.add_at(Level::Error, MANIFEST_FILE, Some(e.line()), None, json_fault(&e), Some(JSON_HINT.into()));
            return;
        }
    };
    let Some(o) = v.as_object() else {
        r.add(Level::Error, MANIFEST_FILE, None, "the file must be one JSON object: { ... }", None);
        return;
    };
    r.id = o.get("id").and_then(Value::as_str).map(str::to_string);
    r.version = o.get("version").and_then(Value::as_str).map(str::to_string);
    let taken = Manifest::read(text);
    for (field, message, hint) in if taken.is_ok() { Vec::new() } else { shape::wrong(&v) } {
        // the fields every manifest has: with the example that fits exactly there
        let example =
            [("id", "\"dev.yourname.my-addon\""), ("name", "\"My add-on\""), ("version", "\"1.0.0\""), ("apiVersion", "2"), ("author", "\"Your name\"")];
        let hint = example.iter().find(|(k, _)| *k == field).map(|(k, e)| format!("Write \"{k}\": {e}")).or(hint);
        r.add(Level::Error, MANIFEST_FILE, Some(&field), message, hint);
    }
    if taken.is_err() && o.get("apiVersion").is_some_and(|x| x.as_u64().is_none()) {
        r.add(Level::Error, MANIFEST_FILE, Some("apiVersion"), "must be a whole number, without quotes", Some("Write \"apiVersion\": 2".into()));
    }
    let list = |v: Option<&Value>| v.and_then(Value::as_array).cloned().unwrap_or_default();
    for (i, x) in list(o.get("permissions")).iter().enumerate() {
        let line = places.line(&format!("permissions.{i}"));
        let Some(s) = x.as_str() else {
            r.add_at(Level::Error, MANIFEST_FILE, line, Some("permissions"), "every permission is text in double quotes", None);
            continue;
        };
        if Permission::parse(s).is_none() {
            let hint = if s.starts_with("net") {
                Some("Write the host only, like \"net:api.example.com\" or \"net:*.example.com\": no https://, no path, no local address.".into())
            } else {
                near(s, PERMISSIONS).or_else(|| Some(format!("One of {}, net:<host>, override:<store>", PERMISSIONS.join(", "))))
            };
            r.add_at(Level::Error, MANIFEST_FILE, line, Some("permissions"), format!("unknown permission \"{s}\""), hint);
        }
    }
    for (i, e) in list(o.get("contributes").and_then(|c| c.get("events"))).iter().enumerate() {
        if let Some(e) = e.as_str().filter(|e| event_need(e).is_none()) {
            let hint = near(e, EVENTS.iter().map(|x| x.0)).unwrap_or_else(|| format!("One of {}", EVENTS.map(|x| x.0).join(", ")));
            let line = places.line(&format!("contributes.events.{i}"));
            r.add_at(Level::Error, MANIFEST_FILE, line, Some("contributes.events"), format!("unknown event \"{e}\""), Some(hint));
        }
    }
    // the manifest parser of Hex has the last word
    let friendly = r.problems.len();
    match taken {
        Ok(m) => {
            for e in m.problems() {
                let told = |text: &str| r.problems[..friendly].iter().any(|p| p.message.contains(text) || p.hint.as_ref().is_some_and(|h| h.contains(text)));
                let hint = match e.message.split_once(" is required by ") {
                    // "home.section" is written there, and the hint about it said the right name
                    Some((p, _)) if told(&format!("\"{p}\"")) => continue,
                    Some((p, _)) => Some(format!("Add \"{p}\" to \"permissions\".")),
                    None => None,
                };
                if e.message.starts_with("unknown permission") || e.message.starts_with("unknown event") {
                    continue;
                }
                r.add(Level::Error, MANIFEST_FILE, Some(e.field.as_str()), e.message, hint);
            }
        }
        Err(e) if friendly == 0 => r.add(Level::Error, MANIFEST_FILE, None, e.message, None),
        Err(_) => {}
    }
}

fn check_files(dir: &Path, r: &mut Report) {
    fn walk(base: &Path, dir: &Path, depth: usize, seen: &mut usize, r: &mut Report) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Ok(meta) = std::fs::symlink_metadata(e.path()) else { continue };
            if name.starts_with('.') || package::is_dev_only(&name, meta.is_dir()) {
                continue;
            }
            *seen += 1;
            if *seen > 2000 {
                return;
            }
            let rel = e.path().strip_prefix(base).map(|p| p.to_string_lossy().replace('\\', "/")).unwrap_or(name);
            if meta.file_type().is_symlink() {
                r.add(Level::Error, &rel, None, "links are not allowed", Some("Copy the real file into the folder.".into()));
            } else if meta.is_dir() {
                if depth < 6 {
                    walk(base, &e.path(), depth + 1, seen, r);
                }
            } else if !ALLOWED_EXTS.contains(&ext_of(&rel).as_str()) {
                let hint = format!("Allowed: {}. Move the file out of the add-on's folder.", ALLOWED_EXTS.join(", "));
                r.add(Level::Error, &rel, None, "this file type is not allowed", Some(hint));
            } else if meta.len() > MAX_FILE {
                r.add(Level::Error, &rel, None, "larger than 2 MB", None);
            }
        }
    }
    walk(dir, dir, 0, &mut 0, r);
}

/// The files the manifest names: is each there, and can the language files be read?
fn check_named(dir: &Path, places: &Places, r: &mut Report) {
    let Some(m) = std::fs::read_to_string(dir.join(MANIFEST_FILE)).ok().and_then(|t| Manifest::parse(&t).ok()) else { return };
    let c = &m.contributes;
    let named = [("entry", m.entry.as_ref()), ("icon", m.icon.as_ref())].into_iter().filter_map(|(f, p)| Some((f, p?)));
    let named = named.chain(c.wallpapers.iter().map(|w| ("contributes.wallpapers", &w.image))).chain(c.locales.values().map(|p| ("contributes.locales", p)));
    for (field, path) in named {
        if !dir.join(path).is_file() {
            r.add(Level::Error, path, None, "the file is missing", {
                let line = places.line(field).map(|l| format!(" (line {l})")).unwrap_or_default();
                Some(format!("\"{field}\" in hexaddon.json names it{line}. Put the file there, or take the line out."))
            });
        } else if field == "contributes.locales" && std::fs::metadata(dir.join(path)).is_ok_and(|m| m.len() <= MAX_FILE) {
            let text = std::fs::read_to_string(dir.join(path)).unwrap_or_default();
            match serde_json::from_str::<Value>(&text) {
                Ok(v) if v.is_object() => {}
                Ok(_) => r.add(Level::Error, path, None, "the file must be one JSON object: { \"key\": \"text\" }", None),
                Err(e) => {
                    let hint = format!("{JSON_HINT} Save it as UTF-8 without a byte order mark.");
                    r.add_at(Level::Error, path, Some(e.line()), None, json_fault(&e), Some(hint));
                }
            }
        }
    }
}

/// Hex writes in white, so a theme has to stay dark.
fn check_themes(p: &package::Package, r: &mut Report) {
    let shared = p.manifest.contributes.themes.iter().map(|t| (&t.id, &t.vars));
    for (id, vars) in shared {
        for (k, v) in vars.iter().filter(|(k, _)| k.starts_with("--bg") || *k == "--tint") {
            if crate::theme::contrast_with_white(v).is_some_and(|c| c < 7.0) {
                let hint = "Hex writes in white on it, and a theme cannot change the colour of the text. Take a darker colour.";
                r.add(Level::Warning, MANIFEST_FILE, Some(&format!("contributes.themes.{id}.{k}")), format!("{v} is too light to read on"), Some(hint.into()));
            }
        }
    }
}

/// What only matters once the add-on leaves its author's computer.
fn check_package(p: &package::Package, r: &mut Report) {
    if let Some(f) = crate::author::holds_private_key(&p.files) {
        let hint = "Whoever has it can publish updates as you. Keep it out of the folder.";
        r.add(Level::Error, f, None, "this file holds a private key", Some(hint.into()));
    }
    if let Some((f, _)) = p.files.iter().find(|(f, _)| !f.is_ascii()) {
        r.add(Level::Warning, f, None, "a signed package takes plain Latin file names only", Some("Rename the file.".into()));
    }
}

/// Does the script mention `name` as a string literal?
fn mentions(code: &str, name: &str) -> bool {
    ['\'', '"', '`'].iter().any(|q| code.contains(&format!("{q}{name}{q}")))
}

/// The names a script hands to `hex.on(` or `hex.events.on(` as a plain literal, and where.
fn calls<'a>(code: &'a str, call: &'static str) -> impl Iterator<Item = (&'a str, usize)> {
    code.match_indices(call).filter_map(move |(i, _)| {
        let rest = code[i + call.len()..].trim_start();
        let q = rest.chars().next().filter(|q| matches!(q, '\'' | '"' | '`'))?;
        let name = rest[1..].split(q).next()?;
        (name.len() < 60 && !name.contains(['\n', '$', '\\'])).then_some((name, i))
    })
}

/// Where `name` stands as a word of its own, not as the end of another one.
fn bare(code: &str, name: &str) -> Option<usize> {
    code.match_indices(name).map(|x| x.0).find(|i| !code[..*i].ends_with(|c: char| c == '.' || c == '_' || c == '$' || c.is_alphanumeric()))
}

/// Hints from the text of the script. It is a text search, not a parser, so everything here is a warning at most.
fn check_code(p: &package::Package, r: &mut Report) {
    let m = &p.manifest;
    let c = &m.contributes;
    let declared = m.declared();
    let Some(entry) = &m.entry else { return };
    let Some(code) = p.files.iter().find(|(f, _)| f == entry).and_then(|(_, b)| std::str::from_utf8(b).ok()) else { return };
    // whole-line comments often name what the script does not use
    let code: String = code.lines().flat_map(|l| [if l.trim_start().starts_with("//") { "" } else { l }, "\n"]).collect();
    let code = code.as_str();
    let line = |i: usize| Some(code[..i].matches('\n').count() + 1);
    let line_of = |what: &str| code.find(what).and_then(line);
    let caps = c.provider.as_ref().map(|d| d.capabilities.clone()).unwrap_or_default();
    let store = |cap: &str| c.stores.iter().any(|s| s.capabilities.iter().any(|x| x == cap));
    let mut handlers = vec![
        (!c.home_sections.is_empty(), "home.section", "homeSections"),
        (!c.game_actions.is_empty(), "game.action", "gameActions"),
        (!c.library_sources.is_empty(), "library.games", "librarySources"),
        (!c.game_panels.is_empty(), "game.panel", "gamePanels"),
        (!c.store_sources.is_empty(), "store.data", "storeSources"),
        (!c.metadata.is_empty(), "metadata.get", "metadata"),
        (c.launch_hooks.iter().any(|h| h.when == "before"), "launch.before", "launchHooks"),
        (c.launch_hooks.iter().any(|h| h.when == "after"), "launch.after", "launchHooks"),
        (!c.commands.is_empty(), "command.run", "commands"),
        (!c.tasks.is_empty(), "task.run", "tasks"),
        (store("library"), "store.library", "stores"),
        (store("launch"), "store.launch", "stores"),
        (store("install"), "store.install", "stores"),
        (store("update"), "store.update", "stores"),
        (store("uninstall"), "store.uninstall", "stores"),
        (store("pause"), "store.pause", "stores"),
        (store("pause"), "store.resume", "stores"),
        (store("cancel"), "store.cancel", "stores"),
        (store("move"), "store.move", "stores"),
        (store("progress"), "store.downloads", "stores"),
    ];
    let cap = |c: &str| caps.iter().any(|x| x == c);
    handlers.extend([
        (!c.home_sections.is_empty(), "tile.activate", "homeSections"),
        (cap("library"), "provider.library", "provider"),
        (cap("launch"), "provider.launch", "provider"),
        (cap("art"), "provider.art", "provider"),
        (cap("storeData"), "provider.storeData", "provider"),
    ]);
    debug_assert_eq!(handlers.len(), HOST_METHODS.len());
    let mut silent: Vec<(&str, Vec<&str>)> = Vec::new();
    for (_, handler, field) in handlers.iter().filter(|(on, h, _)| *on && *h != "tile.activate" && !mentions(code, h)) {
        match silent.iter_mut().find(|(f, _)| f == field) {
            Some((_, list)) => list.push(handler),
            None => silent.push((field, vec![handler])),
        }
    }
    for (field, list) in silent {
        let hint = format!("Add hex.on('{}', async (request) => ...){}", list[0], if list.len() > 1 { ", and the others the same way" } else { "" });
        let message = format!("the script never answers '{}'", list.join("', '"));
        r.add_at(Level::Warning, entry, None, Some(&format!("contributes.{field}")), message, Some(hint));
    }
    for (name, at) in calls(code, "hex.on(") {
        let (message, hint) = match handlers.iter().find(|(_, h, _)| *h == name) {
            Some((true, ..)) => continue,
            Some((false, _, field)) => {
                let what = if *field == "stores" { "a capability of contributes.stores".to_string() } else { format!("contributes.{field}") };
                (format!("Hex never asks for '{name}'"), format!("It is asked for only with {what} in hexaddon.json."))
            }
            None if event_need(name).is_some() => (format!("'{name}' is an event"), format!("Write hex.events.on('{name}', (data) => ...)")),
            None => (format!("there is no '{name}' to answer"), near(name, HOST_METHODS).unwrap_or_else(|| format!("One of {}", HOST_METHODS.join(", ")))),
        };
        r.add_at(Level::Warning, entry, line(at), None, message, Some(hint));
    }
    for (name, at) in calls(code, "hex.events.on(").filter(|(n, _)| !c.events.iter().any(|e| e == n)) {
        let (message, hint) = match event_need(name) {
            Some(p) => (format!("'{name}' is not declared"), format!("Add it to \"contributes\": {{ \"events\": [...] }}, and \"{p}\" to \"permissions\".")),
            None => {
                let names = EVENTS.map(|x| x.0);
                (format!("there is no event '{name}'"), near(name, names).unwrap_or_else(|| format!("One of {}", names.join(", "))))
            }
        };
        r.add_at(Level::Warning, entry, line(at), None, message, Some(hint));
    }
    for e in c.events.iter().filter(|e| !mentions(code, e)) {
        r.add(
            Level::Warning,
            entry,
            Some("contributes.events"),
            format!("the script never listens to '{e}'"),
            Some(format!("Add hex.events.on('{e}', (data) => ...)")),
        );
    }
    let has = |p: &Permission| declared.contains(p);
    let any_net = declared.iter().any(|p| matches!(p, Permission::Net(_)));
    for (used, ok, perm) in [
        ("hex.storage.", has(&Permission::Storage), "storage"),
        ("hex.games.", has(&Permission::GamesRead), "games.read"),
        ("hex.toast(", has(&Permission::Notifications), "notifications"),
        ("hex.notify(", has(&Permission::Notifications), "notifications"),
        ("hex.net.fetch", any_net, "net:<host>"),
    ] {
        if code.contains(used) && !ok {
            r.add_at(
                Level::Warning,
                entry,
                line_of(used),
                Some("permissions"),
                format!("the script uses {} without the permission", used.trim_end_matches(['.', '('])),
                Some(format!("Add \"{perm}\" to \"permissions\" in hexaddon.json.")),
            );
        }
    }
    // the permissions a user has to say yes to for nothing. The bare word is looked for, so that a script written in another way is not blamed
    for (perm, ok, words) in [
        ("storage", has(&Permission::Storage), &["storage"][..]),
        ("notifications", has(&Permission::Notifications), &["toast(", "notify"]),
        ("launch.exe", has(&Permission::LaunchExe), &["exe", "launch"]),
        ("net:", any_net, &["fetch"]),
    ] {
        if ok && !words.iter().any(|w| code.contains(w)) {
            let at = m.permissions.iter().find(|p| p.starts_with(perm)).map_or(perm, String::as_str);
            let hint = "Take it out of \"permissions\": the user is asked about each of them.";
            r.add(Level::Warning, MANIFEST_FILE, Some("permissions"), format!("the script does not use \"{at}\""), Some(hint.into()));
        }
    }
    let events = c.events.iter().any(|e| e.starts_with("game."));
    let handed = !c.game_actions.is_empty() || !c.game_panels.is_empty() || !c.launch_hooks.is_empty();
    // a script that goes through games of its own (from its web address) needs no permission for their titles
    let own = ["game =>", "(game) =>", "(game, ", "const game ", "let game ", "var game "].iter().any(|w| code.contains(w));
    if (events || handed) && !own && !has(&Permission::GamesRead) && !code.contains("hex.games.") {
        // an action or a panel has the id also without the permission
        let id = events && !handed;
        let words = ["game.title", "game.source", "game.installed"].into_iter().chain(id.then_some("game.id"));
        if let Some((w, i)) = words.filter_map(|w| Some((w, bare(code, w)?))).min_by_key(|x| x.1) {
            let without = if events { "game is null in an event" } else { "only game.id is there" };
            let hint = format!("Add \"games.read\" to \"permissions\" in hexaddon.json: without it {without}.");
            r.add_at(Level::Warning, entry, line(i), Some("permissions"), format!("the script uses {w} without the permission"), Some(hint));
        }
    }
    if let Some(i) = ["get", "set", "remove"].iter().find_map(|f| code.find(&format!("hex.storage.{f}(game.id"))) {
        let hint = "Keep all games in one value: { [game.id]: ... }. An id may hold signs a key may not, and there are 128 keys at most.";
        r.add_at(Level::Warning, entry, line(i), None, "the id of a game is not always a valid key", Some(hint.into()));
    }
    let activity = ["playtimeSeconds", "lastPlayed", ".favorite"].into_iter().find(|w| code.contains(w));
    if let Some(w) = activity.filter(|_| has(&Permission::GamesRead) && !has(&Permission::GamesActivity)) {
        let hint = "Add \"games.activity\" to \"permissions\" in hexaddon.json: without it the field is not there.";
        r.add_at(
            Level::Warning,
            entry,
            line_of(w),
            Some("permissions"),
            format!("the script uses {} without the permission", w.trim_start_matches('.')),
            Some(hint.into()),
        );
    }
    if m.api_version < 2 {
        for used in ["hex.events.", "hex.log.", "hex.permissions.", "hex.refresh(", "hex.games.get("] {
            if code.contains(used) {
                let what = used.trim_end_matches(['.', '(']);
                r.add_at(Level::Warning, entry, line_of(used), None, format!("{what} needs API 2"), Some("Write \"apiVersion\": 2 in hexaddon.json.".into()));
            }
        }
    }
    let low = code.to_lowercase();
    if c.provider.is_none() {
        for link in ["steam://run", "steam://install", "steam://open", "?action=launch", "?action=install", "uplay://", "battlenet://"] {
            if let Some(i) = low.find(link) {
                r.add_at(
                    Level::Warning,
                    entry,
                    Some(low[..i].matches('\n').count() + 1),
                    None,
                    format!("Hex does not open links like {link}"),
                    Some(crate::links::REFUSED.into()),
                );
            }
        }
    }
    for (n, line) in code.lines().map(str::trim_start).enumerate() {
        if line.starts_with("import ") || line.starts_with("export ") || line.contains("require(") {
            let hint = "An add-on is one script. Join the files with a bundler (for example esbuild --bundle).";
            r.add_at(Level::Warning, entry, Some(n + 1), None, "import, export and require do not work", Some(hint.into()));
            break;
        }
    }
    if let Some(i) = bare(code, "eval(").or_else(|| bare(code, "new Function(")) {
        let hint =
            "The sandbox makes no code out of text. Read data with JSON.parse; a bundler has a setting that writes plain code (devtool: false in webpack).";
        r.add_at(Level::Warning, entry, line(i), None, "eval and new Function do not work", Some(hint.into()));
    }
    if let Some(i) = bare(code, "fetch(") {
        r.add_at(
            Level::Warning,
            entry,
            line(i),
            None,
            "fetch() is not available",
            Some("Use hex.net.fetch(url) and declare the host as a net: permission.".into()),
        );
    }
    if let Some(l) = line_of("document.").or_else(|| line_of("localStorage")) {
        r.add_at(
            Level::Warning,
            entry,
            Some(l),
            None,
            "there is no page: document and localStorage do not exist",
            Some("Return data and Hex draws it; keep values with hex.storage.".into()),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(tag: &str, files: &[(&str, &str)]) -> Report {
        let dir = std::env::temp_dir().join(format!("hexaddon-lint-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (n, t) in files {
            std::fs::write(dir.join(n), t).unwrap();
        }
        let r = check_folder(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        r
    }

    fn text(r: &Report) -> String {
        r.problems.iter().map(|p| format!("{:?} {} {:?} {} {:?}\n", p.level, p.file, p.field, p.message, p.hint)).collect()
    }

    #[test]
    fn all_problems_at_once_with_suggestions() {
        let r = check(
            "many",
            &[
                (
                    "hexaddon.json",
                    r#"{ "id": "dev.t.x", "nmae": "X", "apiVersion": "2", "author": "a", "permissions": ["storge", "net:https://a.com"], "contributes": { "homeSection": [] } }"#,
                ),
                ("run.exe", "x"),
            ],
        );
        let t = text(&r);
        assert!(!r.ok);
        for needle in
            ["nmae", "Did you mean \\\"name\\\"", "without quotes", "\\\"storage\\\"", "Write the host only", "homeSections", "run.exe", "\"version\""]
        {
            assert!(t.contains(needle), "{needle} in\n{t}");
        }
    }

    #[test]
    fn json_errors_name_the_place() {
        let r = check("json", &[("hexaddon.json", "{\n  \"id\": \"a.b\",\n}")]);
        assert!(text(&r).contains("line 3"), "{}", text(&r));
        assert!(!check("none", &[]).ok);
    }

    #[test]
    fn every_mistake_has_its_line_and_its_cure() {
        let m = r#"{ "id": "dev.t.x", "name": "X", "version": "1.0",
          "apiVersion": 2, "author": "a", "entry": "main.js",
          "permissions": ["home.section",
             "storage"],
          "contributes": { "homeSections": [
             { "id": "Bad Id", "title": "A" }],
             "tasks": [{ "id": "t", "everyMinutes": 5 }],
             "events": ["game.start"] } }"#;
        let r = check("lines", &[("hexaddon.json", m), ("main.js", "")]);
        let at = |what: &str| r.problems.iter().find(|p| p.message.contains(what)).unwrap_or_else(|| panic!("{what} in\n{}", text(&r))).line;
        assert_eq!(at("semantic version"), Some(1));
        assert_eq!(at("unknown permission"), Some(3));
        assert_eq!(at("Bad Id"), Some(5));
        assert_eq!(at("15 to 1440"), Some(7));
        assert_eq!(at("unknown event"), Some(8));
        assert_eq!(at("background is required"), Some(3));
        assert!(!text(&r).contains("home.sections is required"), "the typo was named already\n{}", text(&r));
    }

    #[test]
    fn half_a_name_gets_the_whole_ones() {
        assert_eq!(near("store", PERMISSIONS).unwrap(), "Did you mean \"store.data\" or \"store.provider\"?");
        assert_eq!(near("storag", PERMISSIONS).unwrap(), "Did you mean \"storage\"?");
        assert_eq!((near("", PERMISSIONS), near("something else", PERMISSIONS)), (None, None));
    }

    #[test]
    fn the_script_is_told_what_hex_never_asks() {
        let m = r#"{ "id": "dev.t.x", "name": "X", "version": "1.0.0", "apiVersion": 2, "author": "a", "entry": "main.js", "permissions": ["home.sections", "store.provider"],
            "contributes": { "homeSections": [{ "id": "a", "title": "A" }], "stores": [{ "id": "s", "name": "S", "capabilities": ["library", "install"] }] } }"#;
        let code = "// hex.on('nothing')\nhex.on('home.sections', f);\nhex.on(\n 'game.panel', f);\nhex.events.on('game.started', f);\nhex.on('game.stopped', f);\nhex.events.on('gone', f);";
        let r = check("names", &[("hexaddon.json", m), ("main.js", code)]);
        let t = text(&r);
        for (line, needle) in [
            (2, "there is no 'home.sections' to answer"),
            (3, "Hex never asks for 'game.panel'"),
            (5, "'game.started' is not declared"),
            (6, "'game.stopped' is an event"),
            (7, "there is no event 'gone'"),
        ] {
            assert!(r.problems.iter().any(|p| p.line == Some(line) && p.message.contains(needle)), "{line} {needle} in\n{t}");
        }
        assert!(t.contains("Did you mean \\\"home.section\\\"?"), "{t}");
        assert!(t.contains("never answers 'store.library', 'store.install'"), "one line for one store\n{t}");
    }

    /// The list of the check is never the one that decides: what Hex takes has no error, what it refuses has one.
    #[test]
    fn the_check_and_hex_agree() {
        let cases: Value = serde_json::from_str(include_str!("../tests/manifests.json")).unwrap();
        for (list, good) in [("good", true), ("bad", false), ("hexOnly", false)] {
            for case in cases[list].as_array().unwrap() {
                let mut m = cases["base"].clone();
                crate::sync::merge(&mut m, &case[1]);
                let mut r = Report::default();
                let t = m.to_string();
                check_manifest(&t, &Places::of(&t), &mut r);
                assert_eq!(r.problems.is_empty(), good, "{list}: {}\n{}", case[0], text(&r));
            }
        }
    }

    #[test]
    fn a_silent_contribution_and_a_missing_permission_are_warnings() {
        let m = r#"{ "id": "dev.t.x", "name": "X", "version": "1.0.0", "apiVersion": 2, "author": "a", "entry": "main.js", "permissions": ["home.sections", "events.games"],
            "contributes": { "homeSections": [{ "id": "a", "title": "A" }], "events": ["game.started"] } }"#;
        let r = check(
            "warn",
            &[("hexaddon.json", m), ("main.js", "const x = await fetch('https://a.com'); hex.storage.get('a');\nmy.eval('1'); eval('1');"), ("types.d.ts", "")],
        );
        let t = text(&r);
        assert!(r.ok, "{t}");
        for needle in ["home.section'", "game.started'", "fetch() is not available", "hex.storage without", "eval and new Function"] {
            assert!(t.contains(needle), "{needle} in\n{t}");
        }
        let good = "hex.on('home.section', () => []); hex.events.on('game.started', () => {});";
        assert!(check("good", &[("hexaddon.json", m), ("main.js", good)]).problems.is_empty());
    }

    #[test]
    fn a_permission_for_nothing_and_a_game_without_a_name_are_said() {
        let m = r#"{ "id": "dev.t.x", "name": "X", "version": "1.0.0", "apiVersion": 2, "author": "a", "entry": "main.js", "permissions": ["events.games", "storage", "notifications", "launch.exe", "net:a.example.com"],
            "contributes": { "events": ["game.stopped"] } }"#;
        let r = check("nothing", &[("hexaddon.json", m), ("main.js", "hex.events.on('game.stopped', () => {});")]);
        let t = text(&r);
        assert_eq!(t.matches("the script does not use").count(), 4, "{t}");
        assert!(t.contains("net:a.example.com"), "{t}");
        let code = "hex.events.on('game.stopped', async ({ game }) => {\n  await hex.storage.set(game.id, 1); hex.toast(game.title); await hex.net.fetch('x'); return { exe: 1 };\n});";
        let r = check("null", &[("hexaddon.json", m), ("main.js", code)]);
        let t = text(&r);
        assert!(t.contains("game.id without the permission") && t.contains("game is null in an event") && t.contains("not always a valid key"), "{t}");
        assert_eq!((r.problems.len(), r.problems[0].line), (2, Some(2)), "{t}");
        // an action gets the id without any permission
        let m = m.replace(r#""events": ["game.stopped"]"#, r#""gameActions": [{ "id": "a", "title": "A" }]"#).replace("events.games", "game.actions");
        let code = "hex.on('game.action', ({ game }) => { hex.storage; hex.toast(game.id); fetch_(); return { exe: 1 }; });";
        assert!(check("action", &[("hexaddon.json", &m), ("main.js", code)]).problems.is_empty());
        let code = "hex.on('game.action', ({ game }) => { hex.storage; hex.toast(game.title); return { exe: 1 }; });\nhex.net.fetch";
        assert!(text(&check("title", &[("hexaddon.json", &m), ("main.js", code)])).contains("game.title without the permission"));
        // games of the add-on's own are no business of the permission, and nobody should ask for it because of this check
        let own = format!("{}\nconst list = (l) => l.map((game) => ({{ id: game.id, title: game.title }}));", code.replace("game.title", "game.id"));
        assert!(check("own", &[("hexaddon.json", &m), ("main.js", &own)]).problems.is_empty());
        let row = m
            .replace(r#""gameActions": [{ "id": "a", "title": "A" }]"#, r#""homeSections": [{ "id": "a", "title": "A" }]"#)
            .replace("game.actions", "home.sections");
        let code = "hex.on('home.section', async () => { hex.storage; hex.toast('x'); const { game } = await hex.net.fetch('x'); return [{ id: 'exe', title: game.title }]; });";
        assert!(check("row", &[("hexaddon.json", &row), ("main.js", code)]).problems.is_empty());
    }

    #[test]
    fn samples_and_template_pass_without_a_word() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut dirs: Vec<_> = std::fs::read_dir(base.join("examples/addons")).unwrap().flatten().map(|e| e.path()).collect();
        dirs.extend(std::fs::read_dir(base.join("sdk/templates")).unwrap().flatten().map(|e| e.path()));
        for d in dirs {
            let r = check_folder(&d);
            assert!(r.ok && r.problems.is_empty(), "{d:?}\n{}", text(&r));
        }
    }
}
