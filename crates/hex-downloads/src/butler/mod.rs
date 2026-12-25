//! itch.io without its app: Hex drives butler, itch.io's own command-line tool, the way itch.io's guide for other launchers
//! describes (https://itch.io/docs/butler/launcher-integration.html). Install, queue, pause, update, uninstall and start all happen
//! in Hex; the user only ever sees itch.io's sign-in page in the browser.
//!
//! - [`tool`] fetches one pinned version, checks it and starts it; [`rpc`] talks to it; [`signin`] is the browser part.
//! - Butler keeps its own database in `<profile>/itch/butler.db`, apart from the itch app's. The account's key is in there and nowhere
//!   else, unencrypted (butler offers no other place). Hex closes the folder to other users and reads the key only to erase it: butler
//!   deletes the row at sign-out, but its bytes stay in the file. `library.json` (games, folders) and `queue.json` (rows, name) hold what Hex shows while butler is off.
//! - Butler runs only while there is something to do and ends with Hex. Nothing downloads while a game runs.
//! - Butler has no "pause" of its own. What it has: the queue can be stopped and started again, and a stopped download goes on from
//!   the files in its staging folder. A pause here is that; with several downloads the paused one goes behind the others.

pub mod licence;
pub mod rpc;
pub mod signin;
pub mod tool;

use crate::official::Official;
use hex_core::{
    ActionRoute, ActionSupport, BackendInfo, BackendStep, ControlLevel, DownloadAction, DownloadBackend, DownloadIssue, DownloadKind, DownloadRequest,
    DownloadState, DownloadTarget, DownloadVariant, DownloadWait, ObservedDownload, Source, SourceError,
};
use hex_sources::itch::{HexCave, HexLibrary, HexOwned};
use hex_sources::sqlite::Db;
use hex_sources::util::unix_seconds;
use hex_store::persist::{read_json_mended, write_json_atomic};
use rpc::{Answer, Events, Fault, Request, Rpc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tool::{Process, Tool};

/// Butler is ended after this long without work.
const IDLE: Duration = Duration::from_secs(45);
/// After a failed start.
const RETRY: Duration = Duration::from_secs(60);
const SHORT: Duration = Duration::from_secs(20);
const LONG: Duration = Duration::from_secs(120);
const PAGE: usize = 100;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Account {
    pub id: i64,
    pub name: String,
    pub last_sync: Option<i64>,
    pub expired: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Row {
    id: String,
    game_id: i64,
    title: String,
    update: bool,
    folder: Option<PathBuf>,
    total: Option<u64>,
    /// Paused by the user.
    held: bool,
    /// Butler's error code.
    failed: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Queue {
    account: Option<Account>,
    /// In butler's order.
    rows: Vec<Row>,
    /// Games a newer version was found for.
    updates: Vec<i64>,
    /// A cancelled download whose files butler has not deleted yet.
    clean: bool,
}

struct State {
    lib: HexLibrary,
    queue: Queue,
    game: bool,
    retry_at: Option<Instant>,
    used: Instant,
    /// The file of `lib` or of `queue` could not be written (a full disk, a file in use): tried again at the next look.
    unsaved: (bool, bool),
}

#[derive(Debug, Clone, Default)]
struct Progress {
    stage: String,
    part: f64,
    bps: f64,
}

/// What butler told us since the last look.
#[derive(Default)]
struct News {
    changed: bool,
    cleaned: usize,
    current: Option<String>,
    progress: HashMap<String, Progress>,
}

#[derive(Default)]
struct Inbox(Mutex<News>);

impl Events for Inbox {
    fn notice(&self, method: &str, p: &Value) {
        let Some(what) = method.strip_prefix("Downloads.Drive.") else { return };
        let id = p["download"]["id"].as_str().unwrap_or("").to_string();
        let mut n = lock(&self.0);
        match what {
            "Progress" => {
                let x = &p["progress"];
                let part = x["progress"].as_f64().filter(|v| v.is_finite()).unwrap_or(0.0).clamp(0.0, 1.0);
                let new = Progress { stage: x["stage"].as_str().unwrap_or("").into(), part, bps: x["bps"].as_f64().unwrap_or(0.0).max(0.0) };
                n.current = Some(id.clone());
                n.progress.insert(id, new);
            }
            "Started" => {
                n.current = Some(id);
                n.changed = true;
            }
            "Finished" | "Errored" => {
                n.current = None;
                n.changed = true;
            }
            "Discarded" => {
                n.cleaned += 1;
                n.changed = true;
            }
            _ => {}
        }
    }
}

struct Live {
    rpc: Arc<Rpc>,
    process: Mutex<Box<dyn Process>>,
    /// `Downloads.Drive`: open while butler works through its queue.
    drive: Mutex<Option<Receiver<Answer>>>,
}

pub struct Itch {
    tool: Box<dyn Tool>,
    dir: PathBuf,
    /// Hex's id at itch.io. Empty in builds without one: then there is no sign-in and everything goes to the itch app.
    client_id: String,
    /// Folders games can go to, the usual one first.
    places: Box<dyn Fn() -> Vec<PathBuf> + Send + Sync>,
    official: Official,
    inbox: Arc<Inbox>,
    state: Mutex<State>,
    live: Mutex<Option<Arc<Live>>>,
    /// One change of butler's queue at a time.
    turn: Mutex<()>,
    calls: AtomicU32,
    /// A licence the user is reading.
    asked: Mutex<Option<licence::Asked>>,
    closed: AtomicBool,
    /// Keys butler has forgotten whose bytes may still be in its file.
    gone: Mutex<Vec<String>>,
}

fn issue(f: Fault) -> DownloadIssue {
    match f {
        Fault::Tool => DownloadIssue::ToolFailed,
        Fault::Gone | Fault::Timeout => DownloadIssue::StoreError,
        Fault::Refused { code, .. } => issue_of(code),
    }
}

/// Butler's error codes (butlerd/codes).
fn issue_of(code: i64) -> DownloadIssue {
    match code {
        3003 => DownloadIssue::NoSpace,
        3004 => DownloadIssue::WriteFailed,
        20000 => DownloadIssue::SignIn,
        _ => DownloadIssue::StoreError,
    }
}

fn size(v: &Value) -> Option<u64> {
    v.as_u64().filter(|n| *n > 0)
}
fn text(v: &Value) -> Option<String> {
    v.as_str().filter(|s| !s.is_empty()).map(str::to_string)
}
fn items(v: &Value, key: &str) -> Vec<Value> {
    v[key].as_array().cloned().unwrap_or_default()
}
fn cover(game: &Value) -> Option<String> {
    text(&game["stillCoverUrl"]).or_else(|| text(&game["coverUrl"]))
}
fn upload_name(u: &Value) -> String {
    text(&u["displayName"]).or_else(|| text(&u["filename"])).unwrap_or_default()
}

/// Every place in the file with one of `words` gets zeros. The length stays, so a database stays whole.
fn blank(file: &Path, words: &[String]) -> std::io::Result<()> {
    use std::io::{Seek, SeekFrom, Write};
    let data = std::fs::read(file)?;
    let mut f = std::fs::OpenOptions::new().write(true).open(file)?;
    for w in words.iter().filter(|w| !w.is_empty()) {
        for (at, _) in data.windows(w.len()).enumerate().filter(|(_, x)| *x == w.as_bytes()) {
            f.seek(SeekFrom::Start(at as u64))?;
            f.write_all(&vec![0; w.len()])?;
        }
    }
    f.sync_all()
}

impl Itch {
    /// `dir`: `<profile>/itch`.
    pub fn new(tool: Box<dyn Tool>, dir: PathBuf, client_id: String, places: Box<dyn Fn() -> Vec<PathBuf> + Send + Sync>, official: Official) -> Itch {
        // both are written again later: one that is only locked now must not count as empty (the account and the games would be gone)
        let lib = read_json_mended::<HexLibrary>(&dir.join("library.json")).ok().and_then(|r| r.0).unwrap_or_default();
        let queue = read_json_mended::<Queue>(&dir.join("queue.json")).ok().and_then(|r| r.0).unwrap_or_default();
        let state = Mutex::new(State { lib, queue, game: false, retry_at: None, used: Instant::now(), unsaved: (false, false) });
        Itch {
            tool,
            dir,
            client_id,
            places,
            official,
            inbox: Arc::default(),
            state,
            live: Mutex::default(),
            turn: Mutex::default(),
            calls: 0.into(),
            asked: Mutex::default(),
            closed: false.into(),
            gone: Mutex::default(),
        }
    }

    pub fn available(&self) -> bool {
        !self.client_id.is_empty() || self.account().is_some()
    }
    pub fn account(&self) -> Option<Account> {
        lock(&self.state).queue.account.clone()
    }
    pub fn owned_count(&self) -> usize {
        lock(&self.state).lib.owned.len()
    }
    /// Installed by Hex (not by the itch app).
    pub fn has(&self, native_id: &str) -> bool {
        self.cave(native_id).is_some()
    }
    fn cave(&self, native_id: &str) -> Option<HexCave> {
        lock(&self.state).lib.cave(native_id).cloned()
    }

    /// Changes what is remembered and writes it down.
    fn edit(&self, f: impl FnOnce(&mut State)) {
        let mut s = lock(&self.state);
        let old = (s.lib.clone(), s.queue.clone());
        f(&mut s);
        let _ = std::fs::create_dir_all(&self.dir);
        if s.unsaved.0 || s.lib != old.0 {
            s.unsaved.0 = write_json_atomic(&self.dir.join("library.json"), &s.lib).is_err();
        }
        if s.unsaved.1 || s.queue != old.1 {
            s.unsaved.1 = write_json_atomic(&self.dir.join("queue.json"), &s.queue).is_err();
        }
    }

    // ---- the daemon

    fn running(&self) -> Option<Arc<Live>> {
        let mut l = lock(&self.live);
        if l.as_ref().is_some_and(|l| !l.rpc.alive()) {
            *l = None; // it ended by itself: dropping it also reaps the process
        }
        l.clone()
    }

    fn live(&self) -> Result<Arc<Live>, DownloadIssue> {
        if let Some(l) = self.running() {
            return Ok(l);
        }
        let mut slot = lock(&self.live);
        if let Some(l) = slot.as_ref() {
            return Ok(l.clone());
        }
        if self.closed.load(Ordering::SeqCst) {
            return Err(DownloadIssue::NotNow);
        }
        if self.tool.exe().is_none() {
            self.tool.fetch().map_err(|_| DownloadIssue::ToolFailed)?;
        }
        let _ = std::fs::create_dir_all(&self.dir);
        let _ = hex_platform::Platform::shared().paths().close_to_others(&self.dir);
        let db = self.dir.join("butler.db");
        let mut s = self.tool.start(&db).map_err(issue)?;
        let rpc = match Rpc::connect(s.addr, &s.secret, self.inbox.clone()) {
            Ok(r) => r,
            Err(e) => {
                s.process.end(Duration::ZERO);
                return Err(issue(e));
            }
        };
        let exe = self.tool.exe();
        self.edit(|st| {
            (st.lib.butler, st.lib.db) = (exe, Some(db));
            st.used = Instant::now();
        });
        let l = Arc::new(Live { rpc, process: Mutex::new(s.process), drive: Mutex::default() });
        *slot = Some(l.clone());
        Ok(l)
    }

    fn call(&self, l: &Live, method: &str, params: Value, limit: Duration) -> Answer {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let r = l.rpc.call(method, params, limit);
        self.calls.fetch_sub(1, Ordering::SeqCst);
        lock(&self.state).used = Instant::now();
        r
    }

    /// The program Hex may start, checked again. For a game start through butler.
    pub fn checked_exe(&self) -> Option<PathBuf> {
        self.tool.exe()
    }

    /// Ends butler. The queue stays where it is.
    pub fn stop(&self) {
        self.withdraw_licence();
        let Some(l) = lock(&self.live).take() else { return };
        self.halt(&l);
        let _ = l.rpc.call("Meta.Shutdown", json!({}), Duration::from_secs(2));
        l.rpc.close();
        lock(&l.process).end(Duration::from_secs(3));
        lock(&self.inbox.0).current = None;
        self.erase();
    }

    // ---- the key

    fn keys(&self) -> Vec<String> {
        let rows = Db::open(&self.dir.join("butler.db")).and_then(|d| d.table("profiles", &["api_key"])).unwrap_or_default();
        // a very short one could match something else
        rows.iter().filter_map(|r| r.first()?.text()).filter(|k| k.len() >= 16).collect()
    }

    /// Butler forgets every account but `keep`. `before`: the keys it had.
    fn forget(&self, l: &Live, before: Vec<String>, also: Option<i64>, keep: Option<i64>) -> Result<(), DownloadIssue> {
        let r = self.call(l, "Profile.List", json!({}), SHORT).map_err(issue)?;
        let ids: BTreeSet<i64> = items(&r, "profiles").iter().filter_map(|p| p["id"].as_i64()).chain(also).filter(|id| Some(*id) != keep).collect();
        for id in ids {
            self.call(l, "Profile.Forget", json!({ "profileId": id }), SHORT).map_err(issue)?;
        }
        let now = self.keys();
        lock(&self.gone).extend(before.into_iter().filter(|k| !now.contains(k)));
        Ok(())
    }

    /// Writes zeros over the keys butler has forgotten. Only while butler is off and its log is worked into the file.
    fn erase(&self) {
        let off = lock(&self.live);
        let mut gone = lock(&self.gone);
        if gone.is_empty() || off.is_some() || std::fs::metadata(self.dir.join("butler.db-wal")).is_ok_and(|m| m.len() > 0) {
            return;
        }
        let now = self.keys();
        gone.retain(|k| !now.contains(k));
        if blank(&self.dir.join("butler.db"), &gone).is_ok() {
            gone.clear();
        }
    }

    /// Hex is closing: nothing starts again.
    pub fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        self.stop();
    }

    // ---- the queue

    /// Stops the queue and waits until butler has let go of the files.
    fn halt(&self, l: &Live) {
        let Some(rx) = lock(&l.drive).take() else { return };
        let _ = self.call(l, "Downloads.Drive.Cancel", json!({}), SHORT);
        let _ = rx.recv_timeout(Duration::from_secs(10));
        lock(&self.inbox.0).current = None;
    }

    fn drive(&self, l: &Live) -> Result<(), DownloadIssue> {
        let mut d = lock(&l.drive);
        if d.is_none() {
            *d = Some(l.rpc.start("Downloads.Drive", json!({})).map_err(issue)?);
        }
        Ok(())
    }

    /// Reads butler's queue, and its games when something finished. Butler tells of each change once: a look that failed is owed.
    fn reload(&self, l: &Live) -> Result<(), DownloadIssue> {
        self.read_queue(l).inspect_err(|_| lock(&self.inbox.0).changed = true)
    }

    fn read_queue(&self, l: &Live) -> Result<(), DownloadIssue> {
        let r = self.call(l, "Downloads.List", json!({}), SHORT).map_err(issue)?;
        let old = lock(&self.state).queue.rows.clone();
        let mut rows = Vec::new();
        for d in items(&r, "downloads") {
            let (Some(id), Some(game_id)) = (text(&d["id"]), d["game"]["id"].as_i64()) else { continue };
            let failed = (!d["error"].is_null()).then(|| d["errorCode"].as_i64().unwrap_or(0));
            if !d["finishedAt"].is_null() && failed.is_none() {
                continue;
            }
            // <library>/downloads/<three-words>
            let folder = text(&d["stagingFolder"]).and_then(|s| Some(Path::new(&s).parent()?.parent()?.to_path_buf()));
            rows.push((
                d["position"].as_i64().unwrap_or(0),
                Row {
                    game_id,
                    title: text(&d["game"]["title"]).unwrap_or_default(),
                    update: d["reason"] == "update",
                    folder,
                    total: size(&d["upload"]["size"]),
                    held: false,
                    failed,
                    id,
                },
            ));
        }
        rows.sort_by_key(|r| r.0);
        let mut rows: Vec<Row> = rows.into_iter().map(|r| r.1).collect();
        let over: Vec<i64> = old.iter().filter(|o| rows.iter().all(|r| r.id != o.id)).map(|o| o.game_id).collect();
        // the games first: a row that is gone would not lead to them a second time
        if !over.is_empty() {
            self.reload_games(l, &over)?;
        }
        self.edit(|s| {
            // paused or cancelled while butler answered
            rows.retain(|r| old.iter().all(|o| o.id != r.id) || s.queue.rows.iter().any(|n| n.id == r.id));
            rows.iter_mut().for_each(|r| r.held = s.queue.rows.iter().any(|n| n.id == r.id && n.held));
            s.queue.rows = rows;
            s.queue.updates.retain(|g| !over.contains(g));
        });
        Ok(())
    }

    /// `again`: games whose program has to be looked up anew.
    fn reload_games(&self, l: &Live, again: &[i64]) -> Result<(), DownloadIssue> {
        let old = lock(&self.state).lib.caves.clone();
        let mut caves = Vec::new();
        for c in self.pages(l, "Fetch.Caves", json!({}))? {
            let (Some(id), Some(game_id)) = (text(&c["id"]), c["game"]["id"].as_i64()) else { continue };
            let Some(dir) = text(&c["installInfo"]["installFolder"]).map(PathBuf::from) else { continue };
            // an install that has not finished is no game yet
            if c["stats"]["installedAt"].is_null() {
                continue;
            }
            let mut cave = HexCave {
                game_id,
                title: text(&c["game"]["title"]).unwrap_or_default(),
                cover: cover(&c["game"]),
                dir,
                size: size(&c["installInfo"]["installedSize"]),
                secs: c["stats"]["secondsRun"].as_u64().unwrap_or(0).max(c["stats"]["localSecondsRun"].as_u64().unwrap_or(0)),
                touched: text(&c["stats"]["localLastRunAt"]).and_then(|t| unix_seconds(&t)),
                exe: None,
                looked: false,
                id,
            };
            match old.iter().find(|o| o.id == cave.id && o.looked && !again.contains(&game_id)) {
                Some(o) => (cave.exe, cave.looked) = (o.exe.clone(), true),
                None => {
                    if let Ok(t) = self.call(l, "Launch.GetTargets", json!({ "caveId": cave.id }), SHORT) {
                        let all = items(&t, "targets");
                        let native = all.iter().find(|t| t["strategy"]["strategy"] == "native");
                        cave.exe = native.and_then(|t| text(&t["strategy"]["fullTargetPath"])).map(PathBuf::from);
                        cave.looked = true;
                    }
                }
            }
            caves.push(cave);
        }
        self.edit(|s| s.lib.caves = caves);
        Ok(())
    }

    fn pages(&self, l: &Live, method: &str, mut params: Value) -> Result<Vec<Value>, DownloadIssue> {
        let mut out = Vec::new();
        params["limit"] = json!(PAGE);
        // a library of 20,000 games is the end of patience, not of memory
        for _ in 0..200 {
            let r = self.call(l, method, params.clone(), LONG).map_err(issue)?;
            out.extend(items(&r, "items"));
            match text(&r["nextCursor"]) {
                Some(c) => params["cursor"] = json!(c),
                None => break,
            }
        }
        Ok(out)
    }

    /// Makes butler do what the rows say: work, hold still, or work on another one first.
    fn steer(&self) -> Result<(), DownloadIssue> {
        let _turn = lock(&self.turn);
        let news = {
            let mut n = lock(&self.inbox.0);
            std::mem::take(&mut n.changed)
        };
        if let Some(l) = self.running() {
            let ended = lock(&l.drive).as_ref().is_some_and(|rx| !matches!(rx.try_recv(), Err(TryRecvError::Empty)));
            if ended {
                *lock(&l.drive) = None;
            }
            if news || ended {
                self.reload(&l)?;
            }
        }
        let (game, clean, rows) = {
            let s = lock(&self.state);
            (s.game, s.queue.clean, s.queue.rows.clone())
        };
        if clean && !game {
            self.clean(1)?;
        }
        let mut open = rows.iter().filter(|r| r.failed.is_none());
        let Some(next) = open.clone().find(|r| !r.held).filter(|_| !game) else {
            if let Some(l) = self.running() {
                self.halt(&l);
            }
            return Ok(());
        };
        let l = self.live()?;
        // butler takes the first one, so a paused one must not be the first
        if open.next().is_some_and(|r| r.held) {
            self.call(&l, "Downloads.Prioritize", json!({ "downloadId": next.id }), SHORT).map_err(issue)?;
            self.reload(&l)?;
        }
        self.drive(&l)
    }

    /// Butler deletes the files of cancelled downloads only while its queue runs.
    fn clean(&self, n: usize) -> Result<(), DownloadIssue> {
        let l = self.live()?;
        lock(&self.inbox.0).cleaned = 0;
        self.drive(&l)?;
        let until = Instant::now() + Duration::from_secs(5);
        while Instant::now() < until && lock(&self.inbox.0).cleaned < n && l.rpc.alive() {
            std::thread::sleep(Duration::from_millis(30));
        }
        self.edit(|s| s.queue.clean = false);
        Ok(())
    }

    // ---- account

    /// The whole sign-in. `open` shows itch.io's page in the browser, `page` is what the browser tab says afterwards.
    pub fn sign_in(&self, open: &dyn Fn(&str) -> bool, page: &str, cancelled: &dyn Fn() -> bool) -> Result<(), &'static str> {
        if self.client_id.is_empty() {
            return Err("no-client-id");
        }
        let l = self.live().map_err(|_| "tool")?;
        let ticket = signin::Ticket::new(&self.client_id).map_err(|_| "window-failed")?;
        if !open(&ticket.url) {
            return Err("window-failed");
        }
        // an idle butler would be ended while the user types
        self.calls.fetch_add(1, Ordering::SeqCst);
        let code = ticket.wait(Duration::from_secs(300), page, cancelled);
        self.calls.fetch_sub(1, Ordering::SeqCst);
        if code.is_err() {
            self.clear(); // no account after all: nothing stays behind
        }
        let code = code.map_err(|e| match e {
            signin::NoCode::Cancelled => "cancelled",
            signin::NoCode::Timeout => "sign-in-timeout",
            signin::NoCode::Refused => "sign-in-refused",
        })?;
        let params = json!({ "code": code, "codeVerifier": ticket.verifier, "redirectUri": ticket.redirect, "clientId": self.client_id });
        let (before, old) = (self.keys(), self.account().map(|a| a.id));
        // the answer also has a website cookie: dropped right here
        let r = self.call(&l, "Profile.LoginWithOAuthCode", params, LONG).map_err(|_| "sign-in-refused")?;
        let p = &r["profile"];
        let id = p["id"].as_i64().ok_or("sign-in-refused")?;
        // another account that was signed in before does not stay behind
        let _ = self.forget(&l, before, old, Some(id));
        let name = text(&p["user"]["displayName"]).or_else(|| text(&p["user"]["username"])).unwrap_or_default();
        self.edit(|s| {
            s.queue.account = Some(Account { id, name, last_sync: None, expired: false });
            s.lib.signed_in = true;
        });
        Ok(())
    }

    /// Reads the owned games, the installed ones and what has a newer version.
    pub fn sync(&self, now: i64) -> Result<(), DownloadIssue> {
        let account = self.account().ok_or(DownloadIssue::SignIn)?;
        let l = self.live()?;
        match self.call(&l, "Profile.UseSavedLogin", json!({ "profileId": account.id }), SHORT) {
            Ok(_) => {}
            // offline
            Err(Fault::Refused { code: 9000, .. }) => return Err(DownloadIssue::StoreError),
            Err(Fault::Refused { .. }) => {
                self.edit(|s| s.queue.account.iter_mut().for_each(|a| a.expired = true));
                return Err(DownloadIssue::SignIn);
            }
            Err(e) => return Err(issue(e)),
        }
        let keys = self.pages(&l, "Fetch.ProfileOwnedKeys", json!({ "profileId": account.id, "fresh": true, "filters": { "classification": "game" } }))?;
        let mut owned: Vec<HexOwned> = Vec::new();
        for g in keys.iter().map(|k| &k["game"]) {
            if let (Some(game_id), Some(title)) = (g["id"].as_i64(), text(&g["title"])) {
                if owned.iter().all(|o| o.game_id != game_id) {
                    owned.push(HexOwned { game_id, title, cover: cover(g) });
                }
            }
        }
        {
            let _turn = lock(&self.turn);
            self.reload(&l)?;
            self.reload_games(&l, &[])?;
        }
        let updates = match self.call(&l, "CheckUpdate", json!({}), LONG) {
            Ok(r) => Some(items(&r, "updates").iter().filter(|u| u["direct"] == true).filter_map(|u| u["game"]["id"].as_i64()).collect()),
            Err(_) => None,
        };
        self.edit(|s| {
            // signed out in the meantime: nothing of it is kept
            if s.queue.account.as_ref().is_some_and(|a| a.id == account.id) {
                s.lib.owned = owned;
                s.lib.signed_in = true;
                s.queue.updates = updates.unwrap_or_else(|| std::mem::take(&mut s.queue.updates));
                s.queue.account.iter_mut().for_each(|a| (a.last_sync, a.expired) = (Some(now), false));
            }
        });
        Ok(())
    }

    /// Downloads that are not finished go with the account, installed games stay and start without butler. With none installed
    /// everything butler had on this PC goes, and Hex is as it was before the first sign-in.
    pub fn sign_out(&self) -> Result<(), DownloadIssue> {
        let Some(a) = self.account() else { return Ok(()) };
        self.edit(|s| {
            s.queue.clean = false;
            s.queue.rows.iter_mut().for_each(|r| r.held = true);
        });
        // only what is here: signing out does not download the tool, and works offline
        match self.tool.exe().and_then(|_| self.live().ok()) {
            Some(l) => {
                self.halt(&l);
                self.discard_all(&l);
                self.forget(&l, self.keys(), Some(a.id), None)?;
                self.leave();
                self.stop();
                // butler may leave its log behind; a second start works it into the file
                if !lock(&self.gone).is_empty() && self.live().is_ok() {
                    self.stop();
                }
            }
            None => {
                let log = std::fs::metadata(self.dir.join("butler.db-wal")).is_ok_and(|m| m.len() > 0);
                let alone = lock(&self.state).lib.caves.is_empty();
                let db = self.dir.join("butler.db");
                if !alone && (log || db.is_file() && blank(&db, &self.keys()).is_err()) {
                    return Err(DownloadIssue::ToolFailed);
                }
                self.leave();
            }
        }
        self.clear();
        Ok(())
    }

    fn leave(&self) {
        self.edit(|s| {
            (s.queue.account, s.lib.signed_in) = (None, false);
            s.lib.owned.clear();
            s.queue.rows.clear();
            s.queue.updates.clear();
        });
    }

    /// Butler deletes the half-loaded files. What it does not manage stays in the library's `downloads` folder.
    fn discard_all(&self, l: &Live) {
        let rows = lock(&self.state).queue.rows.clone();
        let n = rows.iter().filter(|r| self.call(l, "Downloads.Discard", json!({ "downloadId": r.id }), SHORT).is_ok()).count();
        self.edit(|s| s.queue.rows.clear());
        if n > 0 {
            let _ = self.clean(n);
            self.halt(l);
        }
    }

    /// Nobody is signed in and nothing is installed: butler's database, Hex's lists and the tool itself go.
    fn clear(&self) {
        let nothing = |s: &State| s.queue.account.is_none() && s.lib.caves.is_empty();
        if !nothing(&lock(&self.state)) {
            return;
        }
        self.stop();
        self.edit(|s| (s.lib, s.queue) = Default::default());
        let _ = blank(&self.dir.join("butler.db"), &self.keys());
        lock(&self.gone).clear();
        let _ = std::fs::remove_dir_all(&self.dir);
        lock(&self.state).unsaved = (false, false);
        self.tool.remove();
    }

    // ---- games

    fn uploads(&self, l: &Live, native_id: &str) -> Result<Value, DownloadIssue> {
        let game: i64 = native_id.parse().map_err(|_| DownloadIssue::StartFailed)?;
        let profile = self.account().ok_or(DownloadIssue::SignIn)?.id;
        self.call(l, "Install.GetUploads", json!({ "gameId": game, "profileId": profile }), LONG).map_err(issue)
    }

    /// The library folder in butler's list, added when it is new.
    fn location(&self, l: &Live, dir: &Path) -> Result<String, DownloadIssue> {
        std::fs::create_dir_all(dir).map_err(|_| DownloadIssue::WriteFailed)?;
        let key = |p: &str| hex_platform::drives::path_key(hex_platform::Platform::shared().os(), Path::new(p));
        let dir = dir.to_string_lossy().into_owned();
        let find =
            |r: &Value| items(r, "installLocations").iter().find(|x| x["path"].as_str().is_some_and(|p| key(p) == key(&dir))).and_then(|x| text(&x["id"]));
        let list = self.call(l, "Install.Locations.List", json!({}), SHORT).map_err(issue)?;
        if let Some(id) = find(&list) {
            return Ok(id);
        }
        let r = self.call(l, "Install.Locations.Add", json!({ "path": dir }), SHORT).map_err(issue)?;
        text(&r["installLocation"]["id"]).ok_or(DownloadIssue::StoreError)
    }

    fn install(&self, req: &DownloadRequest) -> Result<(), DownloadIssue> {
        let places = (self.places)();
        let dir = match &req.target {
            Some(t) => places.into_iter().find(|p| p == t),
            None => places.into_iter().next(),
        };
        let dir = dir.ok_or(DownloadIssue::StartFailed)?;
        let l = self.live()?;
        let r = self.uploads(&l, &req.native_id)?;
        let all = items(&r, "uploads");
        let upload = match &req.variant {
            Some(v) => all.iter().find(|u| u["id"].as_i64().is_some_and(|id| id.to_string() == *v)),
            None => all.first(),
        };
        let upload = upload.ok_or(DownloadIssue::StartFailed)?;
        let location = self.location(&l, &dir)?;
        let profile = self.account().ok_or(DownloadIssue::SignIn)?.id;
        let q = json!({ "game": r["game"], "upload": upload, "installLocationId": location, "reason": "install", "queueDownload": true, "profileId": profile });
        self.call(&l, "Install.Queue", q, LONG).map_err(issue)?;
        self.reload_in_turn(&l)
    }

    fn update(&self, req: &DownloadRequest) -> Result<(), DownloadIssue> {
        let cave = self.cave(&req.native_id).ok_or(DownloadIssue::StartFailed)?;
        let l = self.live()?;
        let r = self.call(&l, "CheckUpdate", json!({ "caveIds": [cave.id] }), LONG).map_err(issue)?;
        let sure = |c: &Value| c["confidence"].as_f64().unwrap_or(0.0);
        let found = items(&r, "updates").into_iter().find(|u| u["direct"] == true && u["caveId"] == cave.id).map(|u| items(&u, "choices"));
        let best = found.and_then(|c| c.into_iter().max_by(|a, b| sure(a).total_cmp(&sure(b))));
        let Some(best) = best else {
            self.edit(|s| s.queue.updates.retain(|g| *g != cave.game_id));
            return Err(DownloadIssue::UpToDate);
        };
        let mut q = json!({ "caveId": cave.id, "reason": "update", "upload": best["upload"], "queueDownload": true });
        if !best["build"].is_null() {
            q["build"] = best["build"].clone();
        }
        self.call(&l, "Install.Queue", q, LONG).map_err(issue)?;
        self.reload_in_turn(&l)
    }

    fn reload_in_turn(&self, l: &Live) -> Result<(), DownloadIssue> {
        let _turn = lock(&self.turn);
        self.reload(l)
    }

    /// Deletes a game Hex installed. The user was asked before.
    pub fn uninstall(&self, native_id: &str) -> Result<(), DownloadIssue> {
        let cave = self.cave(native_id).ok_or(DownloadIssue::StartFailed)?;
        if lock(&self.state).queue.rows.iter().any(|r| r.game_id == cave.game_id) {
            return Err(DownloadIssue::NotNow);
        }
        let l = self.live()?;
        self.call(&l, "Uninstall.Perform", json!({ "caveId": cave.id }), Duration::from_secs(900)).map_err(issue)?;
        self.edit(|s| s.queue.updates.retain(|g| *g != cave.game_id));
        self.reload_games(&l, &[])?;
        // the last one of somebody who has signed out
        self.clear();
        Ok(())
    }

    fn row(&self, native_id: &str) -> Option<Row> {
        lock(&self.state).queue.rows.iter().find(|r| r.game_id.to_string() == native_id).cloned()
    }
    fn hold(&self, id: &str, held: bool) {
        self.edit(|s| s.queue.rows.iter_mut().filter(|r| r.id == id).for_each(|r| r.held = held));
    }

    fn resume(&self, row: &Row) -> Result<(), DownloadIssue> {
        self.hold(&row.id, false);
        let first = lock(&self.state).queue.rows.iter().find(|r| r.failed.is_none()).is_some_and(|r| r.id == row.id);
        if row.failed.is_none() && first {
            return Ok(());
        }
        let l = self.live()?;
        let method = if row.failed.is_some() { "Downloads.Retry" } else { "Downloads.Prioritize" };
        self.call(&l, method, json!({ "downloadId": row.id }), SHORT).map_err(issue)?;
        self.reload_in_turn(&l)
    }
}

impl DownloadBackend for Itch {
    fn source(&self) -> Source {
        Source::Itch
    }

    fn info(&self) -> BackendInfo {
        let mut info = self.official.info();
        if self.account().is_none() {
            return info;
        }
        use DownloadAction as A;
        let window = |a: &ActionSupport| self.official.installed && a.action == A::OpenClient;
        let mut actions: Vec<ActionSupport> = info.actions.iter().filter(|a| window(a)).copied().collect();
        actions.extend([A::Install, A::Update, A::Pause, A::Resume, A::Cancel].map(|action| ActionSupport { action, route: ActionRoute::Quiet }));
        info.actions = actions;
        info.level = ControlLevel::Full;
        info.installed = true;
        (info.drive_choice, info.watches, info.shows_progress, info.shows_speed) = (true, true, true, true);
        info
    }

    fn watch(&self, _: bool) -> Result<Vec<ObservedDownload>, SourceError> {
        let s = lock(&self.state);
        let n = lock(&self.inbox.0);
        let mut out: Vec<ObservedDownload> = s
            .queue
            .rows
            .iter()
            .map(|r| {
                let p = n.progress.get(&r.id);
                let now = n.current.as_deref() == Some(&*r.id) && !s.game;
                let state = match p.map(|p| p.stage.as_str()) {
                    _ if r.failed.is_some() => DownloadState::Failed,
                    _ if r.held => DownloadState::Paused,
                    _ if !now => DownloadState::Queued,
                    Some("install") => DownloadState::Installing,
                    Some("download" | "update" | "heal") => DownloadState::Downloading,
                    _ => DownloadState::Preparing,
                };
                ObservedDownload {
                    native_id: r.game_id.to_string(),
                    title: Some(r.title.clone()),
                    kind: if r.update { DownloadKind::Update } else { DownloadKind::Install },
                    issue: r.failed.map(issue_of),
                    // butler reports a share of the whole, not bytes
                    bytes_done: p.zip(r.total).map(|(p, t)| (p.part * t as f64) as u64),
                    bytes_total: r.total,
                    estimated: true,
                    speed_bps: p.filter(|_| state == DownloadState::Downloading).map(|p| p.bps as u64),
                    folder: r.folder.clone(),
                    wait: (s.game && state == DownloadState::Queued).then_some(DownloadWait::GameRunning),
                    state,
                }
            })
            .collect();
        for g in s.queue.updates.iter().filter(|g| s.queue.rows.iter().all(|r| r.game_id != **g)) {
            let Some(c) = s.lib.caves.iter().find(|c| c.game_id == *g) else { continue };
            out.push(ObservedDownload {
                native_id: g.to_string(),
                title: Some(c.title.clone()),
                kind: DownloadKind::Update,
                state: DownloadState::Queued,
                issue: None,
                bytes_done: None,
                bytes_total: None,
                estimated: false,
                speed_bps: None,
                folder: None,
                wait: Some(DownloadWait::StoreQueue),
            });
        }
        Ok(out)
    }

    fn is_installed(&self, native_id: &str) -> bool {
        self.has(native_id)
    }

    fn targets(&self) -> Vec<DownloadTarget> {
        let t = |(i, path)| DownloadTarget { path, drive: String::new(), free_bytes: None, fits: None, is_default: i == 0 };
        (self.places)().into_iter().enumerate().map(t).collect()
    }

    fn route(&self, req: &DownloadRequest) -> Result<ActionRoute, DownloadIssue> {
        use DownloadAction as A;
        let row = self.row(&req.native_id).is_some();
        match req.action {
            // the server decides whether the account may have it; nothing is bought here
            A::Install if self.account().is_some() => Ok(ActionRoute::Quiet),
            A::Update if self.account().is_some() && (row || self.has(&req.native_id)) => Ok(ActionRoute::Quiet),
            A::Pause | A::Resume | A::Cancel if row => Ok(ActionRoute::Quiet),
            _ => self.official.route(req),
        }
    }
    fn step(&self, req: &DownloadRequest) -> Result<BackendStep, DownloadIssue> {
        self.official.step(req)
    }

    fn drives(&self) -> bool {
        true
    }

    fn offer(&self, req: &DownloadRequest) -> Result<(Vec<DownloadVariant>, Option<u64>), DownloadIssue> {
        if req.action != DownloadAction::Install {
            return Ok((Vec::new(), None));
        }
        let l = self.live()?;
        let all = items(&self.uploads(&l, &req.native_id)?, "uploads");
        if all.is_empty() {
            return Err(DownloadIssue::StartFailed);
        }
        let list: Vec<DownloadVariant> =
            all.iter().map(|u| DownloadVariant { id: u["id"].to_string(), name: upload_name(u), size_bytes: size(&u["size"]) }).collect();
        let one = match &req.variant {
            Some(v) => list.iter().find(|x| x.id == *v),
            None => list.first().filter(|_| list.len() == 1),
        };
        // the room for the download and the unpacked game together; unknown when butler cannot tell in time
        let need = one.and_then(|x| x.id.parse::<i64>().ok()).and_then(|id| {
            let r = self.call(&l, "Install.PlanUpload", json!({ "uploadId": id, "id": format!("plan-{id}") }), SHORT);
            if matches!(r, Err(Fault::Timeout)) {
                let _ = self.call(&l, "Install.Cancel", json!({ "id": format!("plan-{id}") }), SHORT);
            }
            let d = r.ok()?["info"]["diskUsage"].take();
            size(&d["neededFreeSpace"]).max(size(&d["finalDiskUsage"]))
        });
        Ok((list, need))
    }

    fn act(&self, req: &DownloadRequest) -> Result<(), DownloadIssue> {
        let row = self.row(&req.native_id);
        match (req.action, &row) {
            (DownloadAction::Install | DownloadAction::Update, Some(r)) => self.resume(r)?,
            (DownloadAction::Install, None) => self.install(req)?,
            (DownloadAction::Update, None) => self.update(req)?,
            (DownloadAction::Pause, Some(r)) => self.hold(&r.id, true),
            (DownloadAction::Resume, Some(r)) => self.resume(r)?,
            (DownloadAction::Cancel, Some(r)) => {
                let l = self.live()?;
                self.call(&l, "Downloads.Discard", json!({ "downloadId": r.id }), SHORT).map_err(issue)?;
                self.edit(|s| {
                    s.queue.rows.retain(|x| x.id != r.id);
                    s.queue.clean = true;
                });
            }
            _ => return Err(DownloadIssue::StartFailed),
        }
        self.steer()
    }

    fn has_work(&self) -> bool {
        let s = lock(&self.state);
        s.queue.clean || s.queue.rows.iter().any(|r| !r.held && r.failed.is_none())
    }

    fn keep(&self, game: bool) {
        if self.closed.load(Ordering::SeqCst) {
            return;
        }
        let wait = {
            let mut s = lock(&self.state);
            s.game = game;
            s.retry_at.is_some_and(|t| Instant::now() < t)
        };
        let on = self.running().is_some();
        if on || (self.has_work() && !game && !wait) {
            let failed = self.steer().is_err();
            lock(&self.state).retry_at = failed.then(|| Instant::now() + RETRY);
        }
        self.forget_old_licence();
        if lock(&self.state).unsaved != (false, false) {
            self.edit(|_| {});
        }
        if let Some(l) = self.running() {
            let idle = lock(&l.drive).is_none() && self.calls.load(Ordering::SeqCst) == 0 && lock(&self.state).used.elapsed() > IDLE;
            if idle {
                self.stop();
            }
        }
    }
}

impl Drop for Itch {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests;
