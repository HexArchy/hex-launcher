//! Sync of the library between PCs through a folder the user chooses (OneDrive, Syncthing, a NAS). Off by default, no server.
//! How the libraries merge is in `hex_store::libsync`; this file reads and writes the folder and decides when.
//!
//! In the folder (`syncfolder`): one file `<device id>.json` per PC. A PC writes only its own file and reads all of them, so two PCs
//! never write the same file, and a "conflicted copy" a cloud drive makes is just one more old file to merge. A file that is
//! half copied, damaged, locked or not downloaded yet is left out and read at a later run. No file of another PC is ever changed or
//! deleted. The files hold no paths, so Windows, macOS and Linux share one folder.

use crate::backup::{self, Data};
use crate::state::AppState;
use crate::syncfolder::{self, within};
use hex_platform::drives::{key_within, path_key};
use hex_platform::{CloudFolder, CloudFolders, CloudKind};
use hex_store::libsync::{self, Doc, Replica};
use hex_store::sealed::{self, BadFile};
use hex_store::{now_unix, persist};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

type CmdResult<T> = Result<T, String>;

/// Version of the file; a reader refuses `minFormat` above its own.
const FORMAT: u64 = 1;
const CONFIG: &str = "sync.json";
const REPLICA: &str = "library-sync.json";
/// Seconds the shared folder has to answer.
const READ_WAIT: u64 = 30;
const WRITE_WAIT: u64 = 15;
const DAY: i64 = 86_400;

/// `<profile>/sync.json`. About this PC only: never in a backup.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    pub enabled: bool,
    pub folder: Option<PathBuf>,
    /// Random id of this PC and profile; also its file name in the folder.
    pub device: String,
    /// Tells a copied data folder from the original: the copy gets an id of its own.
    machine: String,
    /// When the library was last backed up before changes from elsewhere.
    safety_at: i64,
    /// Keep backups in the folder too.
    backups: bool,
    /// When the last weekly backup went there.
    weekly_at: i64,
    /// The file of this PC also says which games are installed on it.
    tell: bool,
}

/// The shared folder, when the user wants backups in it.
pub fn backup_folder(root: &Path) -> Option<PathBuf> {
    let c = persist::read_json_lenient::<Config>(&root.join(CONFIG)).ok().and_then(|(v, _)| v)?;
    c.folder.filter(|_| c.backups)
}

fn load_config(root: &Path) -> Config {
    let mut c = persist::read_json_lenient::<Config>(&root.join(CONFIG)).ok().and_then(|(v, _)| v).unwrap_or_default();
    let machine = format!("{}|{}", crate::platform::get().system().computer_name(), root.display()).to_lowercase();
    let id_ok = c.device.len() == 16 && c.device.chars().all(|x| x.is_ascii_hexdigit());
    if !id_ok || c.machine != machine {
        let mut b = [0u8; 8];
        getrandom::fill(&mut b).expect("OS random generator");
        c.device = b.iter().map(|x| format!("{x:02x}")).collect();
        c.machine = machine;
    }
    c
}

fn save_config(root: &Path, c: &Config) -> CmdResult<()> {
    persist::write_json_atomic(&root.join(CONFIG), c).map_err(|e| e.to_string())
}

pub fn is_on(root: &Path) -> bool {
    persist::read_json_lenient::<Config>(&root.join(CONFIG)).ok().and_then(|(v, _)| v).is_some_and(|c| c.enabled)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub label: String,
    /// When it last wrote its file.
    pub at: i64,
    pub here: bool,
}

/// A PC that shares the folder, and the ids of the games installed on it when it says so. Kept in memory only.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OtherPc {
    pub device: String,
    pub label: String,
    pub installed: Option<std::collections::HashSet<String>>,
}

static OTHERS: Mutex<Vec<OtherPc>> = Mutex::new(Vec::new());

/// The other PCs as of the last run.
pub(crate) fn others() -> Vec<OtherPc> {
    OTHERS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The library is synced, and with the list of what is installed here.
pub(crate) fn told(root: &Path) -> (bool, bool) {
    let c = persist::read_json_lenient::<Config>(&root.join(CONFIG)).ok().and_then(|(v, _)| v).unwrap_or_default();
    (c.enabled, c.enabled && c.tell)
}

/// Version of the `pc` part of the file: `{ "v": 1, "installed": [game ids] }`. A Hex that does not know it skips it.
const PC_PART: u64 = 1;
const MAX_INSTALLED: usize = 20_000;

/// Ids only: never a folder, a size or a name, and never a hidden game. Sorted, so an unchanged list is an unchanged file.
fn installed_here(st: &hex_store::Store) -> Vec<String> {
    let mut v = st.listable_installed();
    v.retain(|i| good_installed(i));
    v.truncate(MAX_INSTALLED);
    v
}

fn good_installed(id: &str) -> bool {
    id.len() <= 200 && hex_store::libdata::good_id(id) && !libsync::is_path(id)
}

fn read_installed(o: &Map<String, Value>) -> Option<Vec<String>> {
    let pc = o.get("pc")?;
    if pc.get("v").and_then(Value::as_u64) != Some(PC_PART) {
        return None;
    }
    let list = pc.get("installed")?.as_array()?;
    Some(list.iter().take(MAX_INSTALLED).filter_map(Value::as_str).filter(|i| good_installed(i)).map(str::to_string).collect())
}

struct Found {
    path: PathBuf,
    device: String,
    label: String,
    at: i64,
    doc: Doc,
    installed: Option<Vec<String>>,
}

fn parse(path: &Path, bytes: &[u8]) -> Result<Found, BadFile> {
    let (mut o, sealed_ok) = sealed::unseal(bytes)?;
    if o.get("kind").and_then(Value::as_str) != Some("hex-sync") {
        return Err(BadFile::NotOurs);
    }
    if !sealed_ok {
        return Err(BadFile::Damaged);
    }
    if o.get("minFormat").and_then(Value::as_u64).unwrap_or(1) > FORMAT {
        return Err(BadFile::Newer);
    }
    let text = |k: &str| o.get(k).and_then(Value::as_str).unwrap_or_default().chars().filter(|c| !c.is_control()).take(40).collect::<String>();
    let (device, label, at) = (text("device"), text("label"), o.get("at").and_then(Value::as_i64).unwrap_or(0));
    let installed = read_installed(&o);
    let doc = serde_json::from_value(o.remove("doc").unwrap_or_default()).map_err(|_| BadFile::Damaged)?;
    Ok(Found { path: path.to_path_buf(), device, label, at, doc, installed })
}

/// Everything readable in the folder, and how many files could not be used now (`waiting`), are still in the cloud (`away`) or need
/// a newer Hex.
#[derive(Default)]
struct Folder {
    /// Where the own file belongs.
    dir: PathBuf,
    found: Vec<Found>,
    waiting: usize,
    away: usize,
    newer: usize,
}

fn file_name(c: &Config) -> String {
    format!("{}.json", c.device)
}

/// Reads the folder; asks the cloud program for what is not on this disk yet. The error is `noFolder` or `noWrite`.
fn read_folder(folder: &Path, mine: &str, clouds: &dyn CloudFolders) -> CmdResult<Folder> {
    if !folder.is_dir() {
        return Err("noFolder".into());
    }
    let mut out = Folder { dir: syncfolder::sync_dir(folder).map_err(|_| "noWrite")?, ..Default::default() };
    let files = syncfolder::sync_files(folder, mine, clouds).map_err(|_| "noFolder")?;
    files.away.iter().for_each(|p| clouds.request(p));
    out.away = files.away.len();
    for p in files.here {
        match sealed::read_limited(&p).and_then(|b| parse(&p, &b)) {
            Ok(f) => out.found.push(f),
            Err(BadFile::Newer) => out.newer += 1,
            Err(BadFile::NotOurs) => {}
            Err(_) => out.waiting += 1,
        }
    }
    Ok(out)
}

/// `Ok(None)`: this PC has never synced. A file that is there but cannot be opened now is an error, not "never".
fn load_replica(root: &Path) -> Result<Option<Replica>, String> {
    let path = root.join(REPLICA);
    match persist::read_json::<Replica>(&path) {
        Ok(r) => Ok(r),
        Err(_) if std::fs::read(&path).is_ok() => Ok(persist::read_json::<Replica>(&persist::backup_path(&path)).ok().flatten()),
        Err(_) => Err("failed".into()),
    }
}

#[derive(Debug, Default)]
pub struct Report {
    /// The library changed.
    pub changed: bool,
    pub devices: Vec<Device>,
    pub waiting: usize,
    pub away: usize,
    pub newer: usize,
    pub(crate) others: Vec<OtherPc>,
}

/// One run with what was read from the folder. `safety` makes a backup; it is asked for at most once a day, before changes from
/// another PC are taken in. The error is a code the UI has a text for: `noWrite`, `safety` or `failed`.
fn run_once(d: &Data, c: &mut Config, files: Folder, now_ms: i64, safety: &dyn Fn() -> CmdResult<()>) -> CmdResult<Report> {
    let fail = |e: &dyn std::fmt::Display| {
        crate::diag::step(&format!("sync: {e}"));
        "failed".to_string()
    };
    let docs: Vec<Doc> = files.found.iter().map(|f| f.doc.clone()).collect();
    let replica = load_replica(&d.root)?;
    let plan = || -> CmdResult<(Value, libsync::Outcome)> {
        let st = d.store.lock().map_err(|e| fail(&e))?;
        let lib = st.library_value().map_err(|e| fail(&e))?;
        let o = libsync::run(&lib, replica.as_ref(), &docs, &st.copy_groups(), &c.device, now_ms);
        Ok((lib, o))
    };
    if c.safety_at + DAY <= now_ms / 1000 || c.safety_at > now_ms / 1000 + DAY {
        let (lib, o) = plan()?;
        if o.library.is_some_and(|l| differs(&l, &lib)) {
            safety().map_err(|_| "safety")?;
            c.safety_at = now_ms / 1000;
            save_config(&d.root, c).map_err(|e| fail(&e))?;
        }
    }
    // the store stays locked from reading the library to writing it: a click in between is not lost
    let (doc, changed, installed) = {
        let mut st = d.store.lock().map_err(|e| fail(&e))?;
        // the replica must not know a click that a crash can still take away: its absence would look like the user undoing it
        st.flush().map_err(|e| fail(&e))?;
        let lib = st.library_value().map_err(|e| fail(&e))?;
        let o = libsync::run(&lib, replica.as_ref(), &docs, &st.copy_groups(), &c.device, now_ms);
        // the replica first, see `Outcome::library`
        if replica.as_ref() != Some(&o.replica) {
            persist::write_json_atomic(&d.root.join(REPLICA), &o.replica).map_err(|e| fail(&e))?;
        }
        let mut changed = false;
        if let Some(l) = o.library {
            changed = differs(&l, &lib);
            st.replace_library(l).map_err(|e| fail(&e))?;
        }
        (o.replica.doc, changed, c.tell.then(|| installed_here(&st)))
    };

    let name = file_name(c);
    let mine = files.dir.join(&name);
    // a cloud may have changed the case of the name
    let is_mine = |p: &Path| p.parent() == Some(&files.dir) && p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(&name));
    let same = files.found.iter().find(|f| is_mine(&f.path) && f.doc == doc && f.installed == installed);
    let mut at = same.map_or(0, |f| f.at);
    if same.is_none() {
        at = now_ms / 1000;
        let mut o = Map::new();
        for (k, v) in [("kind", json!("hex-sync")), ("version", json!(env!("CARGO_PKG_VERSION"))), ("format", json!(FORMAT)), ("minFormat", json!(1))] {
            o.insert(k.into(), v);
        }
        for (k, v) in [("device", json!(c.device)), ("label", json!(crate::platform::get().system().computer_name())), ("at", json!(at)), ("doc", json!(doc))] {
            o.insert(k.into(), v);
        }
        if let Some(i) = &installed {
            o.insert("pc".into(), json!({ "v": PC_PART, "installed": i }));
        }
        let bytes = sealed::seal(o).map_err(|e| fail(&e))?;
        within(WRITE_WAIT, move || sealed::write_atomic(&mine, &bytes)).and_then(Result::ok).ok_or("noWrite")?;
    }

    let mut by_id: BTreeMap<String, Device> = BTreeMap::new();
    let mut others: BTreeMap<String, (i64, OtherPc)> = BTreeMap::new();
    for f in &files.found {
        // a "conflicted copy" is an older word of the same PC
        if f.device != c.device && others.get(&f.device).is_none_or(|(at, _)| f.at > *at) {
            let installed = f.installed.as_ref().map(|l| l.iter().cloned().collect());
            others.insert(f.device.clone(), (f.at, OtherPc { device: f.device.clone(), label: f.label.clone(), installed }));
        }
        let e = by_id.entry(f.device.clone()).or_insert_with(|| Device { label: String::new(), at: i64::MIN, here: false });
        if f.at > e.at {
            *e = Device { label: f.label.clone(), at: f.at, here: false };
        }
    }
    by_id.insert(c.device.clone(), Device { label: crate::platform::get().system().computer_name(), at, here: true });
    let mut devices: Vec<Device> = by_id.into_values().collect();
    devices.sort_by_key(|x| (!x.here, -x.at));
    let others = others.into_values().map(|(_, o)| o).collect();
    Ok(Report { changed, devices, waiting: files.waiting, away: files.away, newer: files.newer, others })
}

/// Whether the user would see a difference (the run counter alone is none).
fn differs(a: &Value, b: &Value) -> bool {
    let strip = |v: &Value| {
        let mut v = v.clone();
        if let Some(o) = v.as_object_mut() {
            o.remove(libsync::REV);
        }
        v
    };
    strip(a) != strip(b)
}

// ---- when

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub enabled: bool,
    pub folder: Option<PathBuf>,
    /// Backups go to the folder too.
    pub backups: bool,
    pub running: bool,
    /// Last run that worked, unix time; 0 = none since the start.
    pub last_ok: i64,
    pub error: Option<String>,
    pub devices: Vec<Device>,
    /// Files that could not be read yet: still copying, damaged or locked.
    pub waiting: usize,
    /// Files the cloud program has not downloaded yet. It was asked to.
    pub away: usize,
    /// Files of a newer Hex.
    pub newer: usize,
    /// Folders on this PC that are synced already (OneDrive, Dropbox...), offered so that no dialog is needed. The first is the best.
    pub suggestions: Vec<Offer>,
    /// The cloud of this system when it is not turned on: the easiest way to get a folder.
    pub turn_on: Option<&'static str>,
    /// There is no such cloud here (Linux): the page names programs to use instead.
    pub no_cloud: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    #[serde(flatten)]
    pub folder: CloudFolder,
    /// Another computer has already put its library there.
    pub in_use: bool,
}

static LIVE: Mutex<Option<Status>> = Mutex::new(None);
static RUNNING: AtomicBool = AtomicBool::new(false);
/// `Store::change_count` at the end of the last run.
static SEEN: AtomicU64 = AtomicU64::new(u64::MAX);

fn live(f: impl FnOnce(&mut Status)) {
    f(LIVE.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Status::default));
}

/// The folders of this computer, one that already holds a library first.
pub(crate) fn offers(clouds: &dyn CloudFolders) -> Vec<Offer> {
    let found = clouds.find();
    // a mounted drive may be asleep
    let look = |c: &CloudFolder| clouds.may_look() && !matches!(c.kind, CloudKind::Mount | CloudKind::Network);
    let paths: Vec<Option<PathBuf>> = found.iter().map(|c| look(c).then(|| c.path.clone())).collect();
    let used = within(3, move || paths.iter().map(|p| p.as_deref().is_some_and(syncfolder::in_use)).collect::<Vec<bool>>()).unwrap_or_default();
    let mut v: Vec<Offer> = found.into_iter().enumerate().map(|(i, folder)| Offer { folder, in_use: used.get(i) == Some(&true) }).collect();
    v.sort_by_key(|o| !o.in_use);
    v
}

/// The folder of the library sync, on or off: the sign-in transfer (`signins.rs`) starts with it.
pub(crate) fn folder_of(root: &Path) -> Option<PathBuf> {
    load_config(root).folder
}

/// A cloud folder with the library of another computer in it, and the names of those computers (none while the cloud still brings their
/// files). Only looks, and only where `offers` may: nothing is written into a folder on offer and nothing is asked of its cloud.
pub(crate) fn other_library(root: &Path, clouds: &'static dyn CloudFolders) -> Option<(CloudFolder, Vec<String>)> {
    let c = load_config(root);
    let (me, mine) = (c.device.clone(), file_name(&c));
    offers(clouds).into_iter().filter(|o| o.in_use).find_map(|o| {
        let (dir, me, mine) = (o.folder.path.clone(), me.clone(), mine.clone());
        let (mut found, away) = within(5, move || {
            let files = syncfolder::sync_files(&dir, &mine, clouds).unwrap_or_default();
            let found = files.here.iter().filter_map(|p| parse(p, &sealed::read_limited(p).ok()?).ok()).filter(|f| f.device != me);
            (found.map(|f| (f.at, f.label)).collect::<Vec<_>>(), !files.away.is_empty())
        })?;
        found.sort_by_key(|f| std::cmp::Reverse(f.0));
        let mut names: Vec<String> = Vec::new();
        for (_, l) in found {
            if !names.contains(&l) {
                names.push(l);
            }
        }
        (away || !names.is_empty()).then_some((o.folder, names))
    })
}

fn status(app: &AppHandle) -> CmdResult<Status> {
    let root = root_of(app)?;
    let c = load_config(&root);
    let mut s = LIVE.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default();
    s.enabled = c.enabled;
    (s.folder, s.backups) = (c.folder, c.backups);
    s.running = RUNNING.load(Ordering::SeqCst);
    let clouds = crate::platform::get().clouds();
    s.suggestions = offers(clouds);
    s.turn_on = clouds.system_cloud().filter(|n| !s.suggestions.iter().any(|o| o.folder.name.starts_with(n)));
    s.no_cloud = clouds.system_cloud().is_none();
    Ok(s)
}

/// The name of the shared folder and of the computers that use it (for `bugreport`, which keeps them out of a report).
pub(crate) fn names(root: &Path) -> (Vec<String>, Vec<String>) {
    let folder = folder_of(root).map(|f| {
        f.components()
            .filter_map(|c| match c {
                std::path::Component::Normal(n) => Some(n.to_string_lossy().into_owned()),
                _ => None,
            })
            .collect()
    });
    let others = LIVE.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|s| s.devices.iter().map(|d| d.label.clone()).collect());
    (folder.unwrap_or_default(), others.unwrap_or_default())
}

pub(crate) fn root_of(app: &AppHandle) -> CmdResult<PathBuf> {
    Ok(app.state::<AppState>().store.lock().map_err(|e| e.to_string())?.paths().root.clone())
}

/// A run with everything around it. Waits for a restore or another run to end.
fn run(app: &AppHandle) -> CmdResult<()> {
    // also keeps a second run out while the folder is read
    static ONE: Mutex<()> = Mutex::new(());
    let _run = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let d = Data::of(app)?;
    let c = {
        let _one = backup::exclusive();
        let c = load_config(&d.root);
        if !c.enabled {
            return Ok(());
        }
        save_config(&d.root, &c)?; // a new id (see `machine`) has to stay
        c
    };
    RUNNING.store(true, Ordering::SeqCst);
    let _ = app.emit("sync-changed", ());
    let r = run_with(&d, &c);
    RUNNING.store(false, Ordering::SeqCst);
    let out = match r {
        Ok(r) => {
            SEEN.store(d.store.lock().map(|s| s.change_count()).unwrap_or(u64::MAX), Ordering::SeqCst);
            if r.changed {
                crate::commands::emit_library_if_changed(app);
            }
            weekly_backup(&d);
            *OTHERS.lock().unwrap_or_else(|e| e.into_inner()) = r.others;
            live(|s| (s.last_ok, s.error, s.devices, s.waiting, s.away, s.newer) = (now_unix(), None, r.devices, r.waiting, r.away, r.newer));
            Ok(())
        }
        Err(e) => {
            live(|s| s.error = Some(e.clone()));
            Err(e)
        }
    };
    let _ = app.emit("sync-changed", ());
    out
}

/// The folder is read before anything else has to wait for it: a restore is not held up by a drive that does not answer.
fn run_with(d: &Data, c: &Config) -> CmdResult<Report> {
    let (folder, mine) = (c.folder.clone().ok_or("noFolder")?, file_name(c));
    let read = move || read_folder(&folder, &mine, crate::platform::get().clouds());
    let files = within(READ_WAIT, read).unwrap_or_else(|| Err("noFolder".into()))?;
    let _one = backup::exclusive();
    let mut now = load_config(&d.root);
    if !now.enabled || now.folder != c.folder || now.device != c.device {
        return Err("failed".into()); // switched meanwhile; the next run knows the new state
    }
    run_once(d, &mut now, files, now_unix() * 1000, &|| backup::safety_backup(d).map(drop))
}

/// Once a week, when the user wants backups in the folder. A failure is tried again a day later.
fn weekly_backup(d: &Data) {
    let mut c = load_config(&d.root);
    let now = now_unix();
    let Some(folder) = c.folder.clone().filter(|_| c.backups && (c.weekly_at + 7 * DAY <= now || c.weekly_at > now + DAY)) else { return };
    let done = backup::weekly(d, &folder, &c.device);
    if let Err(e) = &done {
        crate::diag::step(&format!("weekly backup: {e}"));
    }
    let _one = backup::exclusive();
    c = load_config(&d.root);
    c.weekly_at = if done.is_ok() { now } else { now - 6 * DAY };
    let _ = save_config(&d.root, &c);
}

/// Soon after the start, then within a minute of a change here or in the folder, and every five minutes. Never while a game runs.
pub fn start_background(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(8));
        let mut last: Option<Instant> = None;
        let mut seen_folder = Vec::new();
        loop {
            let state = app.state::<AppState>();
            let due = |secs| last.is_none_or(|t| t.elapsed() >= Duration::from_secs(secs));
            if due(30) && !state.launch.any_active() {
                if let Some(c) = root_of(&app).ok().map(|r| load_config(&r)).filter(|c| c.enabled) {
                    let folder = c.folder.unwrap_or_default();
                    let seen = || {
                        let f = folder.clone();
                        within(READ_WAIT, move || syncfolder::seen(&f, crate::platform::get().clouds())).unwrap_or_default()
                    };
                    let mine = state.store.lock().map(|s| s.change_count()).unwrap_or(0) != SEEN.load(Ordering::SeqCst);
                    if due(300) || mine || seen() != seen_folder {
                        let _ = run(&app);
                        seen_folder = seen();
                        last = Some(Instant::now());
                    }
                }
            }
            std::thread::sleep(Duration::from_secs(10));
        }
    });
}

/// The last session and clicks go out before the PC is switched off, if the folder answers within two seconds. A run that is cut
/// off is safe: every file is written as a whole, and the next start goes on from there.
pub fn on_exit(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else { return };
    let changed = state.store.lock().map(|s| s.change_count() != SEEN.load(Ordering::SeqCst)).unwrap_or(false);
    if !changed || !root_of(app).is_ok_and(|r| is_on(&r)) {
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let app = app.clone();
    std::thread::spawn(move || {
        let _ = run(&app);
        let _ = tx.send(());
    });
    let _ = rx.recv_timeout(Duration::from_secs(2));
}

// ---- commands

pub(crate) async fn blocking<T: Send + 'static>(f: impl FnOnce() -> CmdResult<T> + Send + 'static) -> CmdResult<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

/// Another profile on this PC, or Hex's own data folder, must not share the folder.
pub(crate) fn check_folder(base: &Path, root: &Path, folder: &Path) -> CmdResult<()> {
    let os = crate::platform::get().os();
    let norm = |p: &Path| path_key(os, &std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()));
    if !folder.is_absolute() || !folder.is_dir() {
        return Err("noFolder".into());
    }
    let f = norm(folder);
    if key_within(&f, &norm(base)) {
        return Err("inHex".into());
    }
    for p in crate::profiles::view(base) {
        let other = crate::profiles::root_of(base, &p.id);
        if norm(&other) != norm(root) && load_config(&other).folder.is_some_and(|x| norm(&x) == f) {
            return Err("otherProfile".into());
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn sync_status(app: AppHandle) -> CmdResult<Status> {
    blocking(move || status(&app)).await
}

/// Chooses the folder: one of the suggestions, or (without `path`) the system dialog with `title`. Turns sync on and runs it.
#[tauri::command]
pub async fn sync_choose(app: AppHandle, path: Option<String>, title: String) -> CmdResult<Status> {
    blocking(move || {
        let folder = match path {
            Some(p) => crate::platform::get().clouds().find().into_iter().map(|c| c.path).find(|s| s.to_string_lossy() == p).ok_or("noFolder")?,
            None => match crate::dialogs::pick_folder(&app, &title) {
                Some(p) => p,
                None => return status(&app),
            },
        };
        turn_on(&app, folder)?;
        status(&app)
    })
    .await
}

fn turn_on(app: &AppHandle, folder: PathBuf) -> CmdResult<()> {
    let root = root_of(app)?;
    let folder = syncfolder::base_of(&folder);
    let (r, f) = (root.clone(), folder.clone());
    within(WRITE_WAIT, move || check_folder(&crate::sysmod::base_root(), &r, &f)).unwrap_or_else(|| Err("noFolder".into()))?;
    {
        let _one = backup::exclusive();
        backup::safety_backup(&Data::of(app)?).map_err(|_| "safety")?;
        let mut c = load_config(&root);
        (c.enabled, c.folder, c.safety_at) = (true, Some(folder), now_unix());
        save_config(&root, &c).map_err(|_| "failed")?;
        live(|s| *s = Status::default());
    }
    // a folder that does not answer now is shown on the page and tried again
    let _ = run(app);
    Ok(())
}

/// Turns sync on (with the folder chosen before) or off. Off leaves everything where it is, also the file in the folder.
#[tauri::command]
pub async fn sync_enable(app: AppHandle, on: bool) -> CmdResult<Status> {
    blocking(move || {
        let root = root_of(&app)?;
        let mut c = load_config(&root);
        if on {
            turn_on(&app, c.folder.ok_or("noFolder")?)?;
        } else {
            let _one = backup::exclusive();
            c.enabled = false;
            save_config(&root, &c).map_err(|_| "failed")?;
            OTHERS.lock().unwrap_or_else(|e| e.into_inner()).clear();
        }
        status(&app)
    })
    .await
}

/// Backups in the folder too: a copy of each one the user makes, and one a week. Off leaves the files there.
#[tauri::command]
pub async fn sync_backups(app: AppHandle, on: bool) -> CmdResult<Status> {
    blocking(move || {
        let root = root_of(&app)?;
        {
            let _one = backup::exclusive();
            let mut c = load_config(&root);
            (c.backups, c.weekly_at) = (on && c.folder.is_some(), 0);
            save_config(&root, &c).map_err(|_| "failed")?;
        }
        if on {
            let _ = run(&app);
        }
        status(&app)
    })
    .await
}

/// Also say which games are installed on this PC, so another one can offer to play them from here. Off takes the list out of the file.
#[tauri::command]
pub async fn stream_tell(app: AppHandle, on: bool) -> CmdResult<()> {
    blocking(move || {
        let root = root_of(&app)?;
        {
            let _one = backup::exclusive();
            let mut c = load_config(&root);
            c.tell = on;
            save_config(&root, &c).map_err(|_| "failed")?;
        }
        run(&app)
    })
    .await
}

#[tauri::command]
pub async fn sync_now(app: AppHandle) -> CmdResult<Status> {
    blocking(move || {
        let _ = run(&app);
        status(&app)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_core::Session;
    use hex_platform::clouds::FixedClouds;
    use hex_store::{Paths, Store};

    const T: i64 = 1_800_000_000_000;

    struct Pc {
        root: PathBuf,
        store: Mutex<Store>,
        shop: hex_shop::ShopService,
        display: crate::display::Prefs,
        launch: crate::launchopts::Prefs,
        c: Config,
    }
    impl Pc {
        fn open(root: PathBuf, folder: &Path) -> Pc {
            std::fs::create_dir_all(&root).unwrap();
            let mut c = load_config(&root);
            (c.enabled, c.folder) = (true, Some(folder.to_path_buf()));
            save_config(&root, &c).unwrap();
            Pc {
                store: Mutex::new(Store::open(Paths::new(&root)).unwrap()),
                shop: hex_shop::ShopService::open(&Paths::new(&root)),
                display: crate::display::Prefs::open(&root),
                launch: crate::launchopts::Prefs::open(&root),
                root,
                c,
            }
        }
        fn scan(&self) {
            let game = |i: &str| hex_core::ScannedGame::new(hex_core::Source::Steam, i, format!("Game {i}"), true);
            let info = hex_core::LauncherInfo { installed: true, exe: None };
            let r = hex_sources::ScanReport { source: hex_core::Source::Steam, info, result: Ok(vec![game("1"), game("2")]) };
            self.s().apply_scan(vec![r]).unwrap();
        }
        fn s(&self) -> std::sync::MutexGuard<'_, Store> {
            self.store.lock().unwrap()
        }
        fn sync(&mut self, now: i64) -> CmdResult<Report> {
            let d =
                Data { root: self.root.clone(), store: &self.store, shop: &self.shop, display: &self.display, launch: &self.launch, room: Default::default() };
            let files = self.read()?;
            run_once(&d, &mut self.c, files, now, &|| Ok(()))
        }
        fn read(&self) -> CmdResult<Folder> {
            read_folder(self.c.folder.as_ref().unwrap(), &file_name(&self.c), &FixedClouds::default())
        }
        fn file(&self) -> PathBuf {
            self.c.folder.clone().unwrap().join("Hex Launcher").join("Sync").join(file_name(&self.c))
        }
    }

    struct Tmp(PathBuf);
    impl Tmp {
        fn new(name: &str) -> Tmp {
            let d = std::env::temp_dir().join(format!("hex-test-sync-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(d.join("cloud")).unwrap();
            Tmp(d)
        }
        fn pc(&self, n: &str) -> Pc {
            let p = Pc::open(self.0.join(n), &self.0.join("cloud"));
            p.scan();
            p
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_pc_says_what_it_has_only_when_asked_to() {
        let t = Tmp::new("tell");
        let (mut a, mut b) = (t.pc("a"), t.pc("b"));
        a.sync(T).unwrap();
        let r = b.sync(T).unwrap();
        assert_eq!((r.others.len(), r.others[0].installed.clone()), (1, None));
        let text = |p: &Pc| String::from_utf8(std::fs::read(p.file()).unwrap()).unwrap();
        assert!(!text(&a).contains("\"pc\""));
        a.c.tell = true;
        a.sync(T + 1000).unwrap();
        assert!(text(&a).contains("\"pc\"") && !text(&a).contains("installDir"));
        let r = b.sync(T + 1000).unwrap();
        let has = r.others[0].installed.clone().unwrap();
        assert!(has.contains("steam:1") && has.len() == 2);
        // nothing new: the file stays as it is; switched off, the list goes
        let before = text(&a);
        a.sync(T + 60_000).unwrap();
        assert_eq!(text(&a), before);
        // hidden later: gone with the next write, here and for the other PC
        a.store.lock().unwrap().set_hidden("steam:1", true).unwrap();
        a.sync(T + 90_000).unwrap();
        let has = b.sync(T + 90_000).unwrap().others[0].installed.clone().unwrap();
        assert!(!has.contains("steam:1") && has.len() == 1, "{has:?}");
        a.c.tell = false;
        a.sync(T + 120_000).unwrap();
        assert!(!text(&a).contains("\"pc\""));
        assert_eq!(b.sync(T + 120_000).unwrap().others[0].installed, None);
    }

    #[test]
    fn an_odd_list_of_another_pc_is_cut_down_to_ids() {
        let read = |v: Value| read_installed(v.as_object().unwrap());
        assert_eq!(read(json!({})), None);
        assert_eq!(read(json!({"pc": {"v": 2, "installed": ["steam:1"]}})), None, "a newer kind of list");
        assert_eq!(read(json!({"pc": {"v": 1, "installed": "steam:1"}})), None);
        let odd = json!({"pc": {"v": 1, "installed": ["steam:1", 5, null, "x", "custom:C:\\Games\\a.exe", "steam:2\n", "y:".to_string() + &"z".repeat(400)]}});
        assert_eq!(read(odd).unwrap(), ["steam:1"]);
    }

    #[test]
    fn two_pcs_through_a_real_folder_with_reopen() {
        let t = Tmp::new("two");
        let (mut a, mut b) = (t.pc("a"), t.pc("b"));
        assert_ne!(a.c.device, b.c.device);
        a.s().set_favorite("steam:1", true).unwrap();
        a.s().record_session("steam:1", Session { start: 1000, secs: 60 }).unwrap();
        b.s().create_collection("Co-op").unwrap();
        b.s().set_in_collection("steam:2", "Co-op", true).unwrap();
        b.s().record_session("steam:1", Session { start: 5000, secs: 30 }).unwrap();
        a.sync(T).unwrap();
        assert!(b.sync(T).unwrap().changed && a.sync(T).unwrap().changed);
        // both are closed and opened again
        let (ra, rb) = (a.root.clone(), b.root.clone());
        (a, b) = (Pc::open(ra, &t.0.join("cloud")), Pc::open(rb, &t.0.join("cloud")));
        for p in [&a, &b] {
            let g = p.s().game("steam:1").unwrap();
            assert_eq!((g.favorite, g.playtime_secs), (true, 90));
            assert_eq!(p.s().game("steam:2").unwrap().collections, ["Co-op"]);
        }
        // nothing changed: nothing is written, here or in the folder
        let before = (std::fs::read(a.file()).unwrap(), std::fs::read(a.root.join("library.json")).unwrap());
        let r = a.sync(T + 60_000).unwrap();
        assert!(!r.changed && r.devices.len() == 2 && r.devices[0].here);
        assert_eq!((std::fs::read(a.file()).unwrap(), std::fs::read(a.root.join("library.json")).unwrap()), before);
        b.s().set_favorite("steam:1", false).unwrap();
        b.sync(T + 61_000).unwrap();
        a.sync(T + 62_000).unwrap();
        assert!(!a.s().game("steam:1").unwrap().favorite);
    }

    #[test]
    fn bad_files_in_the_folder_never_reach_the_library() {
        let t = Tmp::new("bad");
        let (mut a, mut b) = (t.pc("a"), t.pc("b"));
        b.s().set_favorite("steam:1", true).unwrap();
        b.sync(T).unwrap();
        let good = std::fs::read(b.file()).unwrap();
        let dir = b.file().parent().unwrap().to_path_buf();
        for n in [0, 10, good.len() / 2, good.len() - 1] {
            std::fs::write(b.file(), &good[..n]).unwrap();
            let r = a.sync(T + 1).unwrap();
            assert_eq!((r.changed, r.waiting), (false, 1), "cut at {n}");
        }
        std::fs::write(b.file(), vec![0u8; good.len()]).unwrap();
        std::fs::write(dir.join("notes.json"), "{\"a\":1}").unwrap();
        std::fs::create_dir(dir.join("folder.json")).unwrap();
        let mut newer = sealed::unseal(&good).unwrap().0;
        newer.insert("minFormat".into(), 9.into());
        std::fs::write(dir.join("newer.json"), sealed::seal(newer).unwrap()).unwrap();
        let r = a.sync(T + 2).unwrap();
        assert_eq!((r.changed, r.waiting, r.newer), (false, 2, 1));
        // it arrives in the end, as a conflicted copy
        std::fs::write(dir.join(format!("{}-LAPTOP.json", b.c.device)), &good).unwrap();
        assert!(a.sync(T + 3).unwrap().changed);
        assert!(a.s().game("steam:1").unwrap().favorite);
        // b's own broken file is written again
        b.sync(T + 4).unwrap();
        assert!(parse(&b.file(), &std::fs::read(b.file()).unwrap()).is_ok());
    }

    /// iCloud Drive and OneDrive list files that are not on this disk.
    #[test]
    fn a_file_that_is_only_in_the_cloud_is_waited_for_and_two_new_folders_are_one() {
        let t = Tmp::new("away");
        let (mut a, mut b) = (t.pc("a"), t.pc("b"));
        b.s().set_favorite("steam:1", true).unwrap();
        b.sync(T).unwrap();
        let (file, stub) = (b.file(), b.file().with_file_name(format!(".{}.icloud", file_name(&b.c))));
        std::fs::rename(&file, &stub).unwrap();
        let r = a.sync(T + 1).unwrap();
        assert_eq!((r.changed, r.away, r.waiting), (false, 1, 0));
        // it arrives, in a second "Hex Launcher" folder the cloud made because both computers created one
        std::fs::rename(&stub, &file).unwrap();
        let second = t.0.join("cloud").join("Hex Launcher 2").join("Sync");
        std::fs::create_dir_all(&second).unwrap();
        std::fs::rename(&file, second.join(file_name(&b.c))).unwrap();
        let r = a.sync(T + 2).unwrap();
        assert_eq!((r.changed, r.away, r.devices.len()), (true, 0, 2));
        assert!(a.s().game("steam:1").unwrap().favorite);
        // another cloud put the own name in capitals: still the own file, not a third computer
        let up = a.file().with_file_name(file_name(&a.c).to_uppercase());
        std::fs::rename(a.file(), &up).unwrap();
        assert_eq!(a.sync(T + 3).unwrap().devices.len(), 2);
    }

    #[test]
    fn the_folder_another_computer_uses_is_offered_first() {
        let t = Tmp::new("offers");
        let f = |n: &str, kind| CloudFolder { kind, name: n.into(), path: t.0.join(n) };
        std::fs::create_dir_all(t.0.join("Dropbox").join("Hex Launcher").join("Sync")).unwrap();
        std::fs::create_dir_all(t.0.join("nas").join("Hex Launcher").join("Sync")).unwrap();
        let o = offers(&FixedClouds(vec![f("OneDrive", CloudKind::OneDrive), f("Dropbox", CloudKind::Dropbox), f("nas", CloudKind::Network)]));
        let names: Vec<(&str, bool)> = o.iter().map(|o| (o.folder.name.as_str(), o.in_use)).collect();
        assert_eq!(names, [("Dropbox", true), ("OneDrive", false), ("nas", false)], "a share is not looked at");
        let json = serde_json::to_value(&o[0]).unwrap();
        assert!(json["path"].is_string() && json["kind"] == "dropbox" && json["inUse"] == true);
    }

    #[test]
    fn the_library_of_another_computer_is_found_without_a_trace() {
        let t = Tmp::new("other");
        let mut b = t.pc("b");
        let cloud = |n: &str| CloudFolder { kind: CloudKind::OneDrive, name: n.into(), path: t.0.join(n) };
        std::fs::create_dir_all(t.0.join("empty")).unwrap();
        let clouds: &'static FixedClouds = Box::leak(Box::new(FixedClouds(vec![cloud("empty"), cloud("cloud")])));
        let me = t.0.join("me");
        std::fs::create_dir_all(&me).unwrap();
        assert!(other_library(&me, clouds).is_none());
        assert_eq!(std::fs::read_dir(t.0.join("empty")).unwrap().count(), 0, "only looked at");
        b.sync(T).unwrap();
        let (f, names) = other_library(&me, clouds).unwrap();
        assert_eq!((f.name.as_str(), names.len()), ("cloud", 1));
        // iCloud has the file, this Mac does not yet
        std::fs::rename(b.file(), b.file().with_file_name(format!(".{}.icloud", file_name(&b.c)))).unwrap();
        assert_eq!(other_library(&me, clouds).unwrap().1.len(), 0);
    }

    #[test]
    fn a_missing_folder_or_a_failed_write_changes_nothing_and_is_caught_up() {
        let t = Tmp::new("gone");
        let (mut a, mut b) = (t.pc("a"), t.pc("b"));
        b.s().set_favorite("steam:1", true).unwrap();
        b.sync(T).unwrap();
        a.sync(T).unwrap();
        let (cloud, away) = (t.0.join("cloud"), t.0.join("away"));
        std::fs::rename(&cloud, &away).unwrap();
        assert_eq!(a.sync(T + 1).unwrap_err(), "noFolder");
        assert!(!cloud.exists(), "a drive that is not there is not replaced by a new folder");
        a.s().set_status("steam:2", Some("done")).unwrap();
        std::fs::rename(&away, &cloud).unwrap();
        // the library cannot be written: the replica is ahead, and the next run repairs the library from it
        b.s().set_status("steam:1", Some("playing")).unwrap();
        b.sync(T + 2).unwrap();
        a.s().flush().unwrap();
        let lib = a.root.join("library.json");
        let old = std::fs::read(&lib).unwrap();
        a.sync(T + 3).unwrap();
        let root = a.root.clone();
        drop(a);
        std::fs::write(&lib, &old).unwrap();
        let mut a = Pc::open(root, &cloud);
        assert!(a.s().game("steam:1").unwrap().status.is_none());
        a.sync(T + 4).unwrap();
        b.sync(T + 5).unwrap();
        for p in [&a, &b] {
            assert_eq!(p.s().game("steam:1").unwrap().status.as_deref(), Some("playing"));
            assert_eq!(p.s().game("steam:2").unwrap().status.as_deref(), Some("done"));
        }
    }

    #[test]
    fn edits_after_a_library_that_could_not_be_written_stay() {
        let t = Tmp::new("libfail");
        let (mut a, mut b) = (t.pc("a"), t.pc("b"));
        b.s().set_status("steam:1", Some("playing")).unwrap();
        b.sync(T).unwrap();
        a.sync(T).unwrap();
        a.s().flush().unwrap();
        b.s().set_favorite("steam:2", true).unwrap();
        b.sync(T + 1).unwrap();
        // the library cannot be replaced for a while
        let (lib, away) = (a.root.join("library.json"), a.root.join("away.json"));
        std::fs::rename(&lib, &away).unwrap();
        std::fs::create_dir(&lib).unwrap();
        assert_eq!(a.sync(T + 2).unwrap_err(), "failed");
        std::fs::remove_dir(&lib).unwrap();
        std::fs::rename(&away, &lib).unwrap();
        a.s().set_status("steam:1", Some("done")).unwrap();
        a.sync(T + 3).unwrap();
        b.sync(T + 4).unwrap();
        for p in [&a, &b] {
            assert_eq!(p.s().game("steam:1").unwrap().status.as_deref(), Some("done"));
            assert!(p.s().game("steam:2").unwrap().favorite);
        }
    }

    #[test]
    fn a_click_synced_but_lost_in_a_crash_is_not_taken_back_elsewhere() {
        let t = Tmp::new("crash");
        let (mut a, mut b) = (t.pc("a"), t.pc("b"));
        a.sync(T).unwrap();
        a.s().set_favorite("steam:1", true).unwrap();
        a.sync(T + 1).unwrap();
        // the process dies before the library is written by itself
        a = Pc::open(a.root.clone(), &t.0.join("cloud"));
        a.sync(T + 2).unwrap();
        b.sync(T + 3).unwrap();
        assert!(a.s().game("steam:1").unwrap().favorite && b.s().game("steam:1").unwrap().favorite);
    }

    #[test]
    fn a_backup_comes_before_the_first_changes_of_a_day_and_its_failure_stops_the_run() {
        let t = Tmp::new("safety");
        let (mut a, mut b) = (t.pc("a"), t.pc("b"));
        b.s().set_favorite("steam:1", true).unwrap();
        b.sync(T).unwrap();
        let made = std::cell::Cell::new(0);
        let go = |a: &mut Pc, now: i64, ok: bool| {
            let d = Data { root: a.root.clone(), store: &a.store, shop: &a.shop, display: &a.display, launch: &a.launch, room: Default::default() };
            let files = a.read()?;
            run_once(&d, &mut a.c, files, now, &|| {
                made.set(made.get() + 1);
                if ok {
                    Ok(())
                } else {
                    Err("full disk".into())
                }
            })
        };
        assert_eq!(go(&mut a, T, false).unwrap_err(), "safety");
        assert!(!a.s().game("steam:1").unwrap().favorite);
        go(&mut a, T, true).unwrap();
        b.s().set_favorite("steam:2", true).unwrap();
        b.sync(T + 1000).unwrap();
        go(&mut a, T + 2000, true).unwrap();
        assert!(a.s().game("steam:2").unwrap().favorite);
        assert_eq!(made.get(), 2, "once a day");
    }

    #[test]
    fn a_copied_data_folder_gets_its_own_id_and_unfit_folders_are_refused() {
        let t = Tmp::new("ids");
        let a = t.pc("a");
        assert_eq!(load_config(&a.root).device, a.c.device);
        let copy = t.0.join("copy");
        std::fs::create_dir_all(&copy).unwrap();
        std::fs::copy(a.root.join(CONFIG), copy.join(CONFIG)).unwrap();
        assert_ne!(load_config(&copy).device, a.c.device);
        assert_eq!(check_folder(&a.root, &a.root, &a.root.join("missing")).unwrap_err(), "noFolder");
        std::fs::create_dir_all(a.root.join("x")).unwrap();
        assert_eq!(check_folder(&a.root, &a.root, &a.root.join("x")).unwrap_err(), "inHex");
        assert!(check_folder(&a.root, &a.root, &t.0.join("cloud")).is_ok());
        let id = crate::profiles::create(&a.root, "Second", 5).unwrap();
        assert_eq!(check_folder(&a.root, &crate::profiles::root_of(&a.root, &id), &t.0.join("cloud")).unwrap_err(), "otherProfile");
    }
}
