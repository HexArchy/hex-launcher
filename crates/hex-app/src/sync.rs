//! Sync of the library between PCs through a folder the user chooses (OneDrive, Syncthing, a NAS). Off by default, no server.
//! How the libraries merge is in `hex_store::libsync`; this file reads and writes the folder and decides when.
//!
//! In the folder (`syncfolder`): one file `<device id>.json` per PC. A PC writes only its own file and reads all of them, so two PCs
//! never write the same file, and a "conflicted copy" a cloud drive makes is just one more old file to merge. A file that is
//! half copied, damaged, locked or not downloaded yet is left out and read at a later run. No file of another PC is ever changed or
//! deleted, but for the open and outdated ones when the folder gets a password (`synclock`). The files hold no paths, so Windows, macOS
//! and Linux share one folder.

use crate::backup::{self, Data};
use crate::state::AppState;
use crate::syncfolder::{self, within, SharedPicture};
use crate::synckey::{Key, Kind};
use crate::synclock::{self, Guard, Keys, Place};
use crate::syncrest;
use hex_platform::drives::{key_within, path_key};
use hex_platform::{CloudFolder, CloudFolders, CloudKind};
use hex_store::libsync::{self, Doc, Replica};
use hex_store::sealed::{self, BadFile};
use hex_store::{now_unix, persist, StoreError};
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
/// After the password was set or changed every backup in the folder is written again.
const CLEAN_WAIT: u64 = 300;
const DAY: i64 = 86_400;
/// All files of one run together; a library with everything in it has a few MB. What is over counts as not readable now.
const MAX_READ: usize = 4 * sealed::MAX_BYTES as usize;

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
    /// The password of the folder.
    guard: Guard,
}

/// The backups in the shared folder, when the user wants them there. What comes back asks the folder, so it belongs into [`within`]; it
/// fails while the folder has a password this PC does not know.
pub(crate) fn backup_place(root: &Path) -> Option<impl Fn() -> std::io::Result<Place> + Send + 'static> {
    let c = persist::read_json_lenient::<Config>(&root.join(CONFIG)).ok().and_then(|(v, _)| v)?;
    let (folder, guard) = (c.folder.filter(|_| c.backups)?, c.guard);
    Some(move || {
        let key = synclock::look(&folder, &guard, &synclock::keys(), crate::platform::get().clouds()).1;
        key.map(|key| Place { folder: folder.clone(), key }).map_err(std::io::Error::other)
    })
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

/// The key of the shared folder leaves the secret store of this PC (another folder is chosen, or the profile goes).
pub(crate) fn forget_key(root: &Path) {
    let c = persist::read_json_lenient::<Config>(&root.join(CONFIG)).ok().and_then(|(v, _)| v);
    if let Some(id) = c.and_then(|c| c.guard.id) {
        synclock::keys().forget(&id);
    }
}

fn save_config(root: &Path, c: &Config) -> CmdResult<()> {
    persist::write_json_atomic(&root.join(CONFIG), c).map_err(|e| e.to_string())
}

pub fn is_on(root: &Path) -> bool {
    persist::read_json_lenient::<Config>(&root.join(CONFIG)).ok().and_then(|(v, _)| v).is_some_and(|c| c.enabled)
}

/// Where the saves of this PC go, while the library is synced.
#[derive(Clone)]
pub(crate) struct Link {
    pub folder: PathBuf,
    pub device: String,
    guard: Guard,
}

impl Link {
    /// Asks the folder whether it has a password, so it belongs into [`within`]. The error is one of `synclock` or `noFolder`; the next
    /// run of the sync says it to the user. What was learned about the folder is for [`Link::keep`].
    pub fn look(&self) -> (Guard, Result<Option<Key>, &'static str>) {
        synclock::look(&self.folder, &self.guard, &synclock::keys(), crate::platform::get().clouds())
    }
    /// Saved beside the caller, a start does not wait for a run of the sync.
    pub fn keep(&self, root: &Path, guard: Guard) {
        if guard == self.guard {
            return;
        }
        let (root, was) = (root.to_path_buf(), self.clone());
        std::thread::spawn(move || {
            let _one = backup::exclusive();
            let mut c = load_config(&root);
            if c.enabled && c.device == was.device && c.guard == was.guard && c.folder.as_ref() == Some(&was.folder) {
                c.guard = guard;
                let _ = save_config(&root, &c);
            }
        });
    }
    /// The user has changed nothing about the folder or its password since.
    pub fn holds(&self, root: &Path) -> bool {
        link(root).is_some_and(|l| l.folder == self.folder && l.guard.id == self.guard.id)
    }
}

/// The id of this PC is only good after the first run here.
pub(crate) fn link(root: &Path) -> Option<Link> {
    let c = persist::read_json_lenient::<Config>(&root.join(CONFIG)).ok().and_then(|(v, _)| v).filter(|c| c.enabled)?;
    let known = c.device == load_config(root).device;
    let folder = c.folder?;
    known.then_some(Link { folder, device: c.device, guard: c.guard })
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
    /// The folder has a password.
    key: Option<Key>,
    found: Vec<Found>,
    waiting: usize,
    /// Those of `waiting` that changed today: they may only be half copied.
    fresh: usize,
    /// Files without protection in a folder that has it. They are not read.
    open: usize,
    away: usize,
    newer: usize,
    pictures: Vec<SharedPicture>,
}

fn file_name(c: &Config) -> String {
    format!("{}.json", c.device)
}

/// The name of this PC's file in the folder.
fn shared_name(mine: &str, key: Option<&Key>) -> String {
    key.map_or_else(|| mine.to_string(), |k| k.file_name(Kind::Library, mine))
}

fn is_fresh(p: &Path) -> bool {
    let at = std::fs::metadata(p).and_then(|m| m.modified()).ok();
    at.and_then(|t| t.elapsed().ok()).is_none_or(|e| e < Duration::from_secs(DAY as u64))
}

/// Reads the folder; asks the cloud program for what is not on this disk yet. The error is `noFolder` or `noWrite`.
fn read_folder(folder: &Path, mine: &str, key: Option<Key>, clouds: &dyn CloudFolders) -> CmdResult<Folder> {
    if !folder.is_dir() {
        return Err("noFolder".into());
    }
    let mut out = Folder { dir: syncfolder::sync_dir(folder).map_err(|_| "noWrite")?, ..Default::default() };
    let files = syncfolder::sync_files(folder, &shared_name(mine, key.as_ref()), key.is_some(), clouds).map_err(|_| "noFolder")?;
    files.away.iter().for_each(|p| clouds.request(p));
    if key.is_some() {
        let open = syncfolder::sync_files(folder, "", false, clouds).unwrap_or_default();
        out.open = open.here.len() + open.away.len();
    }
    out.away = files.away.len();
    let mut left = MAX_READ;
    for p in files.here {
        let read = sealed::read_limited(&p).and_then(|b| {
            left = left.checked_sub(b.len()).ok_or(BadFile::TooBig)?;
            let Some(k) = &key else { return parse(&p, &b) };
            if crate::synckey::key_id(&b).is_some_and(|id| id != k.id) {
                return Err(BadFile::NotOurs); // an old password, or somebody else's
            }
            let name = p.file_name().unwrap_or_default().to_string_lossy();
            parse(&p, &k.open(Kind::Library, &name, &b).ok_or(BadFile::Damaged)?.1)
        });
        match read {
            Ok(f) => out.found.push(f),
            Err(BadFile::Newer) => out.newer += 1,
            Err(BadFile::NotOurs) => {}
            Err(e) => {
                let fresh = is_fresh(&p);
                out.fresh += fresh as usize;
                // sealed files are written whole: one that does not open after a day is spoiled for good, and nothing to wait for
                out.waiting += (key.is_none() || fresh || matches!(e, BadFile::Unreadable)) as usize;
            }
        }
    }
    out.pictures = syncfolder::pictures(folder, key.is_some(), clouds);
    out.key = key;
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
    pub(crate) fresh: usize,
    pub(crate) open: usize,
    pub(crate) others: Vec<OtherPc>,
    /// Settings and wishlist.
    pub(crate) rest: syncrest::Changed,
    /// Pictures that did not fit into this run.
    pub(crate) pictures_left: usize,
    /// What this run has carried, see [`SEEN`]. A click made while the files were still being written is for the next one.
    seen: (u64, u64),
}

/// `full` when the disk of this computer is, else `failed`.
fn code_of(e: &StoreError) -> &'static str {
    match e {
        StoreError::Io(e) if matches!(e.kind(), std::io::ErrorKind::StorageFull | std::io::ErrorKind::QuotaExceeded) => "full",
        _ => "failed",
    }
}

/// One run with what was read from the folder. `safety` makes a backup; it is asked for at most once a day, before changes from
/// another PC are taken in. The error is a code the UI has a text for: `noWrite`, `safety`, `full` or `failed`.
fn run_once(d: &Data, c: &mut Config, mut files: Folder, now_ms: i64, clouds: &dyn CloudFolders, safety: &dyn Fn() -> CmdResult<()>) -> CmdResult<Report> {
    let fail = |e: &dyn std::fmt::Display| {
        crate::diag::step(&format!("sync: {e}"));
        "failed".to_string()
    };
    let io = |e: StoreError| {
        crate::diag::step(&format!("sync: {e}"));
        code_of(&e).to_string()
    };
    let docs: Vec<Doc> = files.found.iter().map(|f| f.doc.clone()).collect();
    let replica = load_replica(&d.root)?;
    let folder = c.folder.clone().unwrap_or_default();
    let named: Vec<&Doc> = docs.iter().chain(replica.as_ref().map(|r| &r.doc)).collect();
    let brought = syncrest::bring(d, &folder, &named, std::mem::take(&mut files.pictures), files.key.as_ref(), clouds);
    let device = c.device.clone();
    let plan = |st: &mut hex_store::Store| -> CmdResult<(Value, syncrest::Rest, libsync::Outcome, hex_store::syncmore::Pictures)> {
        let pics = syncrest::known(st, &brought);
        let lib = st.library_value().map_err(io)?;
        let rest = syncrest::read(d, st);
        let o = libsync::run_all(&lib, replica.as_ref(), &docs, &st.copy_groups(), &device, now_ms, &rest.more, &pics);
        Ok((lib, rest, o, pics))
    };
    if c.safety_at + DAY <= now_ms / 1000 || c.safety_at > now_ms / 1000 + DAY {
        let news = {
            let (lib, rest, o, _) = plan(&mut *d.store.lock().map_err(|e| fail(&e))?)?;
            rest.would_change(&o.more) || o.library.is_some_and(|l| differs(&l, &lib))
        };
        if news {
            safety().map_err(|_| "safety")?;
            c.safety_at = now_ms / 1000;
            save_config(&d.root, c).map_err(|e| fail(&e))?;
        }
    }
    // the store stays locked from reading the library to writing it: a click in between is not lost
    let (doc, changed, installed, rest, pics, seen) = {
        let mut st = d.store.lock().map_err(|e| fail(&e))?;
        // the replica must not know a click that a crash can still take away: its absence would look like the user undoing it
        st.flush().map_err(io)?;
        // settings and wishlist before the replica: it notes what is really there afterwards
        let mut tries = 0;
        let (lib, o, rest, pics) = loop {
            let (lib, was, mut o, pics) = plan(&mut st)?;
            if let Some((rest, after)) = was.apply(d, &mut st, &o.more).map_err(|e| fail(&e))? {
                o.replica.settle(&after);
                break (lib, o, rest, pics);
            }
            tries += 1;
            if tries > 3 {
                return Err("failed".into());
            }
        };
        // the replica first, see `Outcome::library`
        if replica.as_ref() != Some(&o.replica) {
            persist::write_json_atomic(&d.root.join(REPLICA), &o.replica).map_err(io)?;
        }
        st.trust_settings();
        d.shop.trust();
        let mut changed = false;
        if let Some(l) = o.library {
            changed = differs(&l, &lib);
            st.replace_library(l).map_err(io)?;
        }
        let seen = (st.change_count(), syncrest::mark_of(d, &st));
        (o.replica.doc, changed, c.tell.then(|| installed_here(&st)), rest, pics, seen)
    };
    let own = hex_store::Paths::new(&d.root).user_art();
    let pictures_left = brought.left + syncrest::send(&folder, &own, &doc, &pics, &brought.list, files.key.as_ref());
    if files.waiting + files.away + files.newer == 0 {
        syncrest::tidy(&docs.iter().chain([&doc]).collect::<Vec<_>>(), &brought.list, files.key.as_ref());
    }

    let name = shared_name(&file_name(c), files.key.as_ref());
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
        let mut bytes = sealed::seal(o).map_err(|e| fail(&e))?;
        if let Some(k) = &files.key {
            bytes = k.seal(Kind::Library, &file_name(c), &bytes).ok_or("failed")?;
        }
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
    // a computer whose clock is ahead has not changed anything tomorrow
    devices.iter_mut().for_each(|x| x.at = x.at.min(now_ms / 1000));
    devices.sort_by_key(|x| (!x.here, -x.at));
    let others = others.into_values().map(|(_, o)| o).collect();
    Ok(Report {
        changed,
        devices,
        waiting: files.waiting,
        away: files.away,
        newer: files.newer,
        fresh: files.fresh,
        open: files.open,
        others,
        rest,
        pictures_left,
        seen,
    })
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
    /// The folder has a password.
    pub protected: bool,
    /// This system could not keep it: it is asked for after each start.
    pub ask_again: bool,
    /// Files without protection in a folder that has it. They are not read.
    pub open: usize,
    #[serde(skip)]
    fresh: usize,
    #[serde(skip)]
    pictures_left: usize,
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
/// `Store::change_count` when the last run read the library.
static SEEN: AtomicU64 = AtomicU64::new(u64::MAX);
/// `syncrest::mark` then.
static SEEN_REST: AtomicU64 = AtomicU64::new(0);
/// Pictures are still to come or to go.
static MORE: AtomicBool = AtomicBool::new(false);

fn changed_since(d: &Data, seen: (u64, u64)) -> bool {
    d.store.lock().is_ok_and(|s| s.change_count() != seen.0) || syncrest::mark(d) != seen.1
}

/// Something here has changed since the last run.
fn pending(d: &Data) -> bool {
    changed_since(d, (SEEN.load(Ordering::SeqCst), SEEN_REST.load(Ordering::SeqCst)))
}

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
            if synclock::is_locked(&dir, clouds) {
                return (Vec::new(), true); // the names of the PCs are behind the password
            }
            let files = syncfolder::sync_files(&dir, &mine, false, clouds).unwrap_or_default();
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
    (s.protected, s.ask_again) = (c.guard.id.is_some(), synclock::keys().only_now(&c.guard));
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

/// A child's profile takes part in nothing, whatever its `sync.json` says: what a child plays stays out of every other profile.
fn takes_part(child: bool, c: &Config) -> bool {
    c.enabled && !child
}

/// Keeps a second run out, also while the folder is read.
static ONE: Mutex<()> = Mutex::new(());

/// A run, or a restore from a backup.
pub fn working() -> bool {
    RUNNING.load(Ordering::SeqCst) || backup::working()
}

/// A panic becomes a failed run: it must not end the sync for the session.
fn unharmed<T>(f: impl FnOnce() -> CmdResult<T>) -> CmdResult<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_| Err("failed".into()))
}

/// A run with everything around it. Waits for a restore or another run to end.
fn run(app: &AppHandle) -> CmdResult<()> {
    let _run = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let d = Data::of(app)?;
    let c = {
        let _one = backup::exclusive();
        let c = load_config(&d.root);
        if !takes_part(crate::family::is_child(), &c) {
            return Ok(());
        }
        save_config(&d.root, &c)?; // a new id (see `machine`) has to stay
        c
    };
    RUNNING.store(true, Ordering::SeqCst);
    let _ = app.emit("sync-changed", ());
    let r = unharmed(|| run_with(&d, &c));
    RUNNING.store(false, Ordering::SeqCst);
    let out = match r {
        Ok(r) => {
            SEEN.store(r.seen.0, Ordering::SeqCst);
            SEEN_REST.store(r.seen.1, Ordering::SeqCst);
            MORE.store(r.pictures_left > 0, Ordering::SeqCst);
            if r.changed {
                crate::commands::emit_library_if_changed(app);
            }
            if let Some((before, after)) = &r.rest.settings {
                crate::commands::settings_changed(app, before, after);
                // a locked page learns nothing; it reads everything anew after the PIN
                if !crate::family::is_locked() {
                    let _ = app.emit("settings-changed", after);
                }
            }
            if r.rest.shop {
                crate::shop::synced(app, r.rest.region);
            }
            weekly_backup(&d);
            *OTHERS.lock().unwrap_or_else(|e| e.into_inner()) = r.others;
            live(|s| (s.last_ok, s.error, s.devices, s.waiting, s.away, s.newer) = (now_unix(), None, r.devices, r.waiting, r.away, r.newer));
            live(|s| (s.fresh, s.open, s.pictures_left) = (r.fresh, r.open, r.pictures_left));
            Ok(())
        }
        Err(e) => {
            live(|s| s.error = Some(e.clone()));
            // said once per start, for somebody who never opens this page
            static SAID: AtomicBool = AtomicBool::new(false);
            if [synclock::ASK, synclock::CHANGED, synclock::GONE].contains(&e.as_str()) && !SAID.swap(true, Ordering::SeqCst) {
                let _ = app.emit("sync-password", ());
            }
            Err(e)
        }
    };
    let _ = app.emit("sync-changed", ());
    out
}

/// The folder is read before anything else has to wait for it: a restore is not held up by a drive that does not answer.
fn run_with(d: &Data, c: &Config) -> CmdResult<Report> {
    let (folder, mine, guard) = (c.folder.clone().ok_or("noFolder")?, file_name(c), c.guard.clone());
    let read = move || look_and_read(&folder, &mine, &guard, &synclock::keys(), crate::platform::get().clouds());
    let (guard, files) = within(READ_WAIT, read).ok_or("noFolder")?;
    let _one = backup::exclusive();
    let mut now = load_config(&d.root);
    if !now.enabled || now.folder != c.folder || now.device != c.device || now.guard != c.guard {
        return Err("failed".into()); // switched meanwhile; the next run knows the new state
    }
    if now.guard != guard {
        now.guard = guard;
        save_config(&d.root, &now)?;
    }
    let files = files?;
    let key = files.key.clone();
    let r = run_once(d, &mut now, files, now_unix() * 1000, crate::platform::get().clouds(), &|| backup::safety_backup(d).map(drop))?;
    let (folder, g, device, done) = (now.folder.clone().unwrap_or_default(), now.guard.clone(), now.device.clone(), r.pictures_left == 0);
    let clean = move || synclock::clean(&folder, &g, key.as_ref(), &device, done, &synclock::keys(), crate::platform::get().clouds());
    if let Some((g, old_keys)) = within(CLEAN_WAIT, clean).flatten() {
        now.guard = g;
        save_config(&d.root, &now)?;
        old_keys.iter().for_each(|id| synclock::keys().forget(id));
    }
    Ok(r)
}

/// What the password of the folder allows, and the folder if it does. The guard has to be saved either way.
fn look_and_read(folder: &Path, mine: &str, guard: &Guard, keys: &Keys, clouds: &dyn CloudFolders) -> (Guard, CmdResult<Folder>) {
    if !folder.is_dir() {
        return (guard.clone(), Err("noFolder".into()));
    }
    let (g, key) = synclock::look(folder, guard, keys, clouds);
    (g, key.map_err(String::from).and_then(|k| read_folder(folder, mine, k, clouds)))
}

/// Once a week, when the user wants backups in the folder. A failure is tried again a day later.
fn weekly_backup(d: &Data) {
    let mut c = load_config(&d.root);
    let now = now_unix();
    let Some(place) = backup_place(&d.root).filter(|_| c.weekly_at + 7 * DAY <= now || c.weekly_at > now + DAY) else { return };
    let place = within(READ_WAIT, place).and_then(Result::ok).ok_or_else(|| "noFolder".to_string());
    let done = place.and_then(|p| backup::weekly(d, p, &c.device));
    if let Err(e) = &done {
        crate::diag::step(&format!("weekly backup: {e}"));
    }
    let _one = backup::exclusive();
    c = load_config(&d.root);
    c.weekly_at = if done.is_ok() { now } else { now - 6 * DAY };
    let _ = save_config(&d.root, &c);
}

/// What the loop knows at one look.
struct Look {
    /// Since the last run.
    since: Option<Duration>,
    failed: bool,
    /// Pictures are left for another run.
    more: bool,
    playing: bool,
    /// Nobody looks at Hex.
    hidden: bool,
}

/// Is a run due? `mine` asks the memory, `folder` the disk or the network: not while nobody looks. What was played here still goes out
/// then, the other PC may be next; what others wrote is fetched once somebody looks again.
fn run_due(l: &Look, mine: impl FnOnce() -> bool, folder: impl FnOnce() -> bool) -> bool {
    let due = |secs| l.since.is_none_or(|t| t >= Duration::from_secs(secs));
    if l.playing || !due(30) {
        return false;
    }
    if l.hidden {
        return due(3600) || (!l.failed || due(300)) && (l.more && due(60) || mine());
    }
    due(300) || mine() || l.more && due(60) || folder()
}

/// Pauses while hidden, and while the sync is off: turning it on rings.
const AWAY: Duration = Duration::from_secs(60);
const OFF: (Duration, Duration) = (Duration::from_secs(120), Duration::from_secs(600));

/// Soon after the start, then within a minute of a change here or in the folder, and every five minutes. Never while a game runs.
pub fn start_background(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(8));
        let mut last: Option<Instant> = None;
        let mut failed = false;
        let mut seen_folder = Vec::new();
        loop {
            let look = Look {
                since: last.map(|t| t.elapsed()),
                failed,
                more: MORE.load(Ordering::SeqCst),
                playing: app.state::<AppState>().launch.any_active(),
                hidden: crate::background::is_background(),
            };
            let playing = look.playing;
            let on = || root_of(&app).ok().map(|r| load_config(&r)).filter(|c| c.enabled);
            let c = (!playing).then(on).flatten();
            let off = c.is_none() && !playing;
            if let Some(c) = c {
                let folder = c.folder.unwrap_or_default();
                let seen = || {
                    let f = folder.clone();
                    within(READ_WAIT, move || syncfolder::seen(&f, crate::platform::get().clouds())).unwrap_or_default()
                };
                if run_due(&look, || Data::of(&app).is_ok_and(|d| pending(&d)), || seen() != seen_folder) {
                    failed = unharmed(|| run(&app)).is_err();
                    seen_folder = seen();
                    last = Some(Instant::now());
                }
            }
            if off {
                crate::pulse::nap(OFF.0, OFF.1);
            } else {
                crate::pulse::nap(Duration::from_secs(10), AWAY);
            }
        }
    });
}

/// The last session and clicks go out before the PC is switched off, if the folder answers within two seconds. A run that is cut
/// off is safe: every file is written as a whole, and the next start goes on from there.
pub fn on_exit(app: &AppHandle) {
    if app.try_state::<AppState>().is_none() || crate::family::is_child() {
        return;
    }
    let changed = Data::of(app).is_ok_and(|d| pending(&d));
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
pub async fn sync_choose(app: AppHandle, path: Option<String>, title: String, own: bool) -> CmdResult<Status> {
    blocking(move || {
        let folder = match path {
            Some(p) => crate::platform::get().clouds().find().into_iter().map(|c| c.path).find(|s| s.to_string_lossy() == p).ok_or("noFolder")?,
            None => match crate::dialogs::pick_folder(&app, &title, own) {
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
        if c.folder.as_ref() != Some(&folder) {
            forget_key(&root);
            c.guard = Guard::default(); // the password belongs to the folder
        }
        (c.enabled, c.folder, c.safety_at) = (true, Some(folder), now_unix());
        save_config(&root, &c).map_err(|_| "failed")?;
        live(|s| *s = Status::default());
    }
    // a folder that does not answer now is shown on the page and tried again
    let _ = run(app);
    crate::pulse::ring();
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

/// Runs until everything of the other PCs is here: before the folder changes its state their files in it go.
fn take_all_in(app: &AppHandle) -> CmdResult<()> {
    for _ in 0..30 {
        run(app)?;
        if !MORE.load(Ordering::SeqCst) {
            break;
        }
    }
    let l = LIVE.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default();
    if l.away + l.newer + l.fresh + l.pictures_left > 0 {
        return Err("notYet".into());
    }
    Ok(())
}

/// Sets or changes the password of the folder. Where the old one is lost, the folder starts anew from what is on this PC.
#[tauri::command]
pub async fn sync_protect(app: AppHandle, password: String) -> CmdResult<Status> {
    blocking(move || {
        let anew = match take_all_in(&app) {
            Err(e) if [synclock::ASK, synclock::CHANGED].contains(&e.as_str()) => true,
            r => r.map(|()| false)?,
        };
        change_guard(&app, move |folder, g, keys, clouds| synclock::protect(folder, g, &password, anew, keys, clouds))
    })
    .await
}

/// The password of a folder that another PC has protected.
#[tauri::command]
pub async fn sync_unlock(app: AppHandle, password: String) -> CmdResult<Status> {
    blocking(move || change_guard(&app, move |folder, g, keys, clouds| synclock::unlock(folder, g, &password, keys, clouds))).await
}

/// Takes the password off, or goes on without it where another PC did.
#[tauri::command]
pub async fn sync_unprotect(app: AppHandle) -> CmdResult<Status> {
    blocking(move || {
        let state = take_all_in(&app).err();
        if state.as_deref().is_some_and(|e| e != synclock::GONE) {
            return Err(state.unwrap_or_default());
        }
        change_guard(&app, move |folder, g, keys, clouds| synclock::unprotect(folder, g, state.as_deref(), keys, clouds))
    })
    .await
}

/// Asks the folder and the password for the new state, keeps it, and runs. The state is saved before anything is written there.
fn change_guard(app: &AppHandle, f: impl FnOnce(&Path, &Guard, &Keys, &dyn CloudFolders) -> Result<Guard, &'static str> + Send + 'static) -> CmdResult<Status> {
    let root = root_of(app)?;
    {
        let _run = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let c = load_config(&root);
        let (folder, g) = (c.folder.clone().filter(|_| c.enabled).ok_or("noFolder")?, c.guard.clone());
        let g = within(CLEAN_WAIT, move || f(&folder, &g, &synclock::keys(), crate::platform::get().clouds())).unwrap_or(Err("noFolder"))?;
        let _one = backup::exclusive();
        let mut now = load_config(&root);
        if now.folder != c.folder || now.guard != c.guard {
            return Err("failed".into());
        }
        now.guard = g;
        save_config(&root, &now).map_err(|_| "failed")?;
    }
    let _ = run(app);
    status(app)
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
    mod locked {
        include!("synclock_tests.rs");
    }

    use super::*;

    #[test]
    fn a_panic_is_a_failed_run() {
        assert_eq!(unharmed::<()>(|| panic!("a run that breaks")), Err("failed".into()));
        assert_eq!(unharmed(|| Ok(1)), Ok(1));
    }

    #[test]
    fn a_hidden_window_leaves_the_folder_alone_but_sends_what_was_played() {
        let asked = std::cell::Cell::new(0);
        let due = |secs: u64, failed, more, hidden, mine: bool| {
            let l = Look { since: Some(Duration::from_secs(secs)), failed, more, playing: false, hidden };
            run_due(
                &l,
                || mine,
                || {
                    asked.set(asked.get() + 1);
                    true
                },
            )
        };
        assert!(due(30, false, false, false, false) && asked.take() == 1, "somebody looks: news in the folder come in");
        for secs in (30..3600).step_by(10) {
            assert!(!due(secs, false, false, true, false), "{secs}");
        }
        assert_eq!(asked.get(), 0, "no disk is woken for nobody");
        assert!(due(3600, false, false, true, false));
        assert!(due(30, false, false, true, true) && !due(20, false, false, true, true), "a game was played");
        assert!(due(60, false, true, true, false), "a first run with many pictures goes on");
        assert!(!due(299, true, true, true, true) && due(300, true, false, true, true), "a folder that is not there is not asked all the time");
        assert_eq!(asked.get(), 0);
        let l = Look { since: None, failed: false, more: true, playing: true, hidden: true };
        assert!(!run_due(&l, || true, || true) && run_due(&Look { playing: false, ..l }, || false, || false), "the first run after the start");
    }

    use hex_core::Session;
    use hex_platform::clouds::FixedClouds;
    use hex_store::{Paths, Store};

    const T: i64 = 1_800_000_000_000;
    const PICTURE: &[u8] = include_bytes!("../icons/128x128.png");

    struct Pc {
        root: PathBuf,
        store: Mutex<Store>,
        shop: hex_shop::ShopService,
        display: crate::display::Prefs,
        launch: crate::launchopts::Prefs,
        secrets: Box<dyn hex_platform::SecretStore>,
        memory: Mutex<BTreeMap<String, (Key, bool)>>,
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
                secrets: Box::new(hex_platform::secret::MemoryStore::default()),
                memory: Default::default(),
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
            let (g, files) = look_and_read(self.c.folder.as_ref().unwrap(), &file_name(&self.c), &self.c.guard, &self.keys(), &FixedClouds::default());
            self.c.guard = g;
            save_config(&self.root, &self.c)?;
            let files = files?;
            let key = files.key.clone();
            let r = run_once(&d, &mut self.c, files, now, &FixedClouds::default(), &|| Ok(()))?;
            let folder = self.c.folder.clone().unwrap();
            if let Some((g, old_keys)) =
                synclock::clean(&folder, &self.c.guard, key.as_ref(), &self.c.device, r.pictures_left == 0, &self.keys(), &FixedClouds::default())
            {
                self.c.guard = g;
                old_keys.iter().for_each(|id| self.keys().forget(id));
            }
            save_config(&self.root, &self.c)?;
            Ok(r)
        }
        fn read(&self) -> CmdResult<Folder> {
            read_folder(self.c.folder.as_ref().unwrap(), &file_name(&self.c), None, &FixedClouds::default())
        }
        fn keys(&self) -> Keys<'_> {
            Keys { store: &*self.secrets, memory: &self.memory }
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

    /// The files go to a slow folder after the library was read: what is clicked then is not in them.
    #[test]
    fn a_click_during_a_run_is_left_for_the_next_one() {
        let t = Tmp::new("during");
        let mut a = t.pc("a");
        let changed = |a: &Pc, r: &Report| {
            let d = Data { root: a.root.clone(), store: &a.store, shop: &a.shop, display: &a.display, launch: &a.launch, room: Default::default() };
            changed_since(&d, r.seen)
        };
        let r = a.sync(T).unwrap();
        assert!(!changed(&a, &r), "a run is no change of its own");
        a.s().set_favorite("steam:1", true).unwrap();
        assert!(changed(&a, &r));
        let r = a.sync(T + 2000).unwrap();
        assert!(!changed(&a, &r));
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

    /// Each PC keeps its own answers about copying and carrying saves: they do not go through the folder, and what comes changes none.
    #[test]
    fn the_choices_about_saves_do_not_travel() {
        let t = Tmp::new("svchoice");
        let (mut a, mut b) = (t.pc("a"), t.pc("b"));
        let write = |p: &Pc, on: bool| {
            std::fs::create_dir_all(p.root.join("save-backups")).unwrap();
            std::fs::write(p.root.join("save-backups/config.json"), json!({ "autoAll": on, "games": { "steam:1": { "auto": !on } } }).to_string()).unwrap();
            std::fs::write(p.root.join("save-travel.json"), json!({ "all": on, "games": { "steam:1": { "on": !on } } }).to_string()).unwrap();
        };
        let read = |p: &Pc| ["save-backups/config.json", "save-travel.json"].map(|f| std::fs::read_to_string(p.root.join(f)).unwrap());
        write(&a, true);
        write(&b, false);
        let before = (read(&a), read(&b));
        a.s().set_favorite("steam:1", true).unwrap();
        a.sync(T).unwrap();
        assert!(b.sync(T).unwrap().changed);
        a.sync(T + 1000).unwrap();
        assert_eq!((read(&a), read(&b)), before);
        assert!(!String::from_utf8(std::fs::read(a.file()).unwrap()).unwrap().contains("autoAll"));
    }

    /// "Play next" changed on both PCs while they were apart, with the moves the user makes: one order in the end, no game lost, and the
    /// same after a restart.
    #[test]
    fn play_next_changed_on_two_pcs_at_once_becomes_one_order() {
        let t = Tmp::new("next");
        let (mut a, mut b) = (t.pc("a"), t.pc("b"));
        let more = |p: &Pc| {
            let game = |i: u8| hex_core::ScannedGame::new(hex_core::Source::Steam, i.to_string(), format!("Game {i}"), true);
            let info = hex_core::LauncherInfo { installed: true, exe: None };
            p.s().apply_scan(vec![hex_sources::ScanReport { source: hex_core::Source::Steam, info, result: Ok((1..=6).map(game).collect()) }]).unwrap();
        };
        more(&a);
        more(&b);
        let put = |p: &Pc, id: &str, before: Option<&str>| p.s().set_play_next(id, true, before).unwrap();
        for id in ["steam:1", "steam:2", "steam:3", "steam:4"] {
            put(&a, id, None);
        }
        a.sync(T).unwrap();
        b.sync(T).unwrap();
        assert_eq!(b.s().play_next(), ["steam:1", "steam:2", "steam:3", "steam:4"]);
        // apart: here 4 goes first and 5 is added behind 1; there 1 goes last, 2 is finished and 6 is added in front
        put(&a, "steam:4", Some("steam:1"));
        put(&a, "steam:5", Some("steam:2"));
        put(&b, "steam:1", None);
        b.s().set_status("steam:2", Some("done")).unwrap();
        put(&b, "steam:6", Some("steam:3"));
        for now in [T + 60_000, T + 120_000, T + 180_000] {
            a.sync(now).unwrap();
            b.sync(now + 1000).unwrap();
        }
        let (one, two) = (a.s().play_next(), b.s().play_next());
        assert_eq!(one, two);
        assert_eq!((one.first().map(String::as_str), one.last().map(String::as_str)), (Some("steam:4"), Some("steam:1")), "both moves are kept: {one:?}");
        let mut all = one.clone();
        all.sort();
        assert_eq!(all, ["steam:1", "steam:3", "steam:4", "steam:5", "steam:6"], "the finished game is gone, the added ones are there");
        // the same game moved on both: the later move counts on both
        put(&a, "steam:3", Some(&one[0]));
        a.sync(T + 240_000).unwrap();
        put(&b, "steam:3", None);
        b.sync(T + 300_000).unwrap();
        a.sync(T + 360_000).unwrap();
        let last = a.s().play_next();
        assert_eq!(last, b.s().play_next());
        assert_eq!(last.last().map(String::as_str), Some("steam:3"));
        let again = Pc::open(a.root.clone(), &t.0.join("cloud"));
        assert_eq!(again.s().play_next(), b.s().play_next());
    }

    /// Settings, Home, wishlist, own names and pictures of one PC show up on the other; what is about one PC does not.
    #[test]
    fn the_other_pc_becomes_like_this_one() {
        let t = Tmp::new("like");
        let (mut a, mut b) = (t.pc("a"), t.pc("b"));
        let set = |p: &Pc, f: &dyn Fn(&mut hex_core::Settings)| {
            let mut s = p.s().settings();
            f(&mut s);
            p.s().set_settings(s).unwrap();
        };
        set(&a, &|s| (s.theme, s.home_pins, s.tray, s.setup_done) = ("black".into(), vec!["steam:2".into()], true, true));
        let wish =
            json!({ "items": [{ "key": "steam:77", "title": "Wish", "addedAt": 5, "target": { "minor": 500, "currency": "USD" } }], "ignored": ["steam:78"] });
        a.shop.import_backup(&serde_json::from_value(wish).unwrap(), false).unwrap();
        a.s().set_user_title("steam:1", Some("My name")).unwrap();
        let pic = hex_store::prepare_picture(hex_store::EditField::Cover, PICTURE).unwrap();
        a.s().set_user_picture("steam:1", hex_store::EditField::Cover, &pic).unwrap();
        a.sync(T).unwrap();
        let r = b.sync(T).unwrap();
        assert!(r.changed && r.rest.shop && r.rest.settings.is_some() && r.pictures_left == 0);
        let s = b.s().settings();
        assert_eq!((s.theme.as_str(), s.home_pins.len(), s.tray, s.setup_done), ("black", 1, false, false));
        let (w, _) = b.shop.shared().unwrap();
        assert_eq!((w.wishes["steam:77"]["target"]["minor"].as_i64(), w.ignored.len()), (Some(500), 1));
        let g = b.s().shown_games().into_iter().find(|g| g.id == "steam:1").unwrap();
        assert_eq!(g.title, "My name");
        let cover = g.cover.unwrap();
        assert!(cover.starts_with(b.root.join("useart")) && cover.is_file(), "{cover:?}");
        // quiet now: nothing here or in the folder is written again
        let all = |p: &Pc| ["settings.json", "library.json", "library-sync.json", "shop/wishlist.json"].map(|f| std::fs::read(p.root.join(f)).unwrap());
        a.sync(T + 1000).unwrap();
        b.sync(T + 1000).unwrap();
        let before = (all(&a), all(&b), std::fs::read(b.file()).unwrap());
        a.sync(T + 60_000).unwrap();
        b.sync(T + 60_000).unwrap();
        assert!(before == (all(&a), all(&b), std::fs::read(b.file()).unwrap()));
        // the settings file of b is damaged: a keeps what it has and b gets it back
        b = {
            let root = b.root.clone();
            drop(b);
            for f in ["settings.json", "settings.json.bak", "shop/wishlist.json", "shop/wishlist.json.bak"] {
                let _ = std::fs::write(root.join(f), "{");
            }
            Pc::open(root, &t.0.join("cloud"))
        };
        assert_eq!((b.s().settings().theme.as_str(), b.shop.shared().unwrap().0.wishes.len()), ("dark", 0));
        b.sync(T + 70_000).unwrap();
        a.sync(T + 71_000).unwrap();
        for p in [&a, &b] {
            let s = p.s().settings();
            assert_eq!((s.theme.as_str(), s.home_pins.len(), p.shop.shared().unwrap().0.wishes.len()), ("black", 1, 1));
        }
        // and taking things back works as well
        b.shop.wishlist_remove("steam:77").unwrap();
        set(&b, &|s| s.home_pins.clear());
        b.s().reset_user_edit("steam:1", None).unwrap();
        b.sync(T + 80_000).unwrap();
        a.sync(T + 81_000).unwrap();
        assert_eq!((a.shop.shared().unwrap().0.wishes.len(), a.s().settings().home_pins.len()), (0, 0));
        assert!(a.s().shown_games().iter().all(|g| g.title != "My name"));
    }

    /// Steam on the PC, GOG on the Mac: one game, one status, and the hours of both on its tile, each session once.
    #[test]
    fn the_same_game_from_another_store_there_is_the_same_game_here() {
        let t = Tmp::new("stores");
        let (mut a, mut b) = (t.pc("a"), Pc::open(t.0.join("b"), &t.0.join("cloud")));
        let game = hex_core::ScannedGame::new(hex_core::Source::Gog, "9", "GAME 1".to_string(), true);
        let info = hex_core::LauncherInfo { installed: true, exe: None };
        b.s().apply_scan(vec![hex_sources::ScanReport { source: hex_core::Source::Gog, info, result: Ok(vec![game]) }]).unwrap();
        let start = now_unix() - 90_000;
        a.s().record_session("steam:1", Session { start, secs: 600 }).unwrap();
        a.s().set_status("steam:1", Some("playing")).unwrap();
        b.s().record_session("gog:9", Session { start: start + 5000, secs: 60 }).unwrap();
        for i in 0..3 {
            a.sync(T + i).unwrap();
            b.sync(T + i).unwrap();
        }
        for (p, id) in [(&a, "steam:1"), (&b, "gog:9")] {
            let games = p.s().shown_games();
            let g = games.iter().find(|g| g.id == id).unwrap();
            assert_eq!((g.playtime_secs, g.last_played, g.status.as_deref()), (660, Some(start + 5000), Some("playing")), "{id}");
            assert_eq!(p.s().tile(id).unwrap().playtime_secs, 660);
        }
        assert_eq!(b.s().shown_games().len(), 1, "no tile for a copy this PC does not have");
    }

    #[test]
    fn a_picture_that_is_late_damaged_or_foreign() {
        let t = Tmp::new("pics");
        let (mut a, mut b) = (t.pc("a"), t.pc("b"));
        let pic = hex_store::prepare_picture(hex_store::EditField::Cover, PICTURE).unwrap();
        a.s().set_user_picture("steam:1", hex_store::EditField::Cover, &pic).unwrap();
        a.sync(T).unwrap();
        let dir = t.0.join("cloud").join("Hex Launcher").join("Pictures");
        let file = std::fs::read_dir(&dir).unwrap().next().unwrap().unwrap().path();
        let good = std::fs::read(&file).unwrap();
        let shown = |p: &Pc| p.s().library_value().unwrap()["userEdits"]["steam:1"]["cover"].is_object();
        std::fs::write(&file, &good[..good.len() / 2]).unwrap();
        b.sync(T + 1).unwrap();
        assert!(!shown(&b), "half of a file");
        std::fs::remove_file(&file).unwrap();
        b.sync(T + 2).unwrap();
        a.sync(T + 3).unwrap();
        assert!(!shown(&b) && shown(&a) && file.is_file(), "the one that has it puts it back");
        b.sync(T + 4).unwrap();
        assert!(shown(&b));
        // a text that goes by its right checksum is still no picture
        let text = b"not a picture";
        let sha = hex_store::sealed_sha(text);
        std::fs::write(dir.join(format!("{sha}.png")), text).unwrap();
        let doc: Doc = serde_json::from_value(json!({ "spaces": { "look": { "steam:2|cover": [T, "x", { "h": sha, "t": "png" }] } } })).unwrap();
        let mut o = Map::new();
        for (k, v) in [("kind", json!("hex-sync")), ("device", json!("ffffffffffffffff")), ("at", json!(i64::MAX / 4)), ("doc", json!(doc))] {
            o.insert(k.into(), v);
        }
        std::fs::write(a.file().with_file_name("ffffffffffffffff.json"), sealed::seal(o).unwrap()).unwrap();
        let r = b.sync(T + 5).unwrap();
        assert!(b.s().library_value().unwrap()["userEdits"]["steam:2"].is_null());
        assert!(r.devices.iter().all(|d| d.at <= T / 1000 + 1), "no computer changes things tomorrow");
        // unused for a month: gone; unused since today: kept
        a.s().reset_user_edit("steam:1", None).unwrap();
        a.sync(T + 6).unwrap();
        b.sync(T + 7).unwrap();
        a.sync(T + 8).unwrap();
        assert!(file.is_file());
        let old = std::time::SystemTime::now() - Duration::from_secs(40 * 86_400);
        std::fs::File::options().write(true).open(&file).unwrap().set_modified(old).unwrap();
        a.sync(T + 9).unwrap();
        assert!(!file.exists() && dir.join(format!("{sha}.png")).is_file());
    }

    #[test]
    fn a_child_takes_part_in_nothing() {
        let on = Config { enabled: true, ..Default::default() };
        assert!(takes_part(false, &on) && !takes_part(true, &on) && !takes_part(false, &Config::default()));
    }

    /// The lock of a profile is no part of what it shares.
    #[test]
    fn no_pin_and_no_rule_is_in_the_folder() {
        let t = Tmp::new("family");
        let mut a = t.pc("a");
        for f in ["pins.json", "family.json", "family-time.json"] {
            std::fs::write(a.root.join(f), "{\"secret-mark\":1}").unwrap();
        }
        a.sync(T).unwrap();
        let text = String::from_utf8(std::fs::read(a.file()).unwrap()).unwrap();
        assert!(!text.contains("secret-mark") && !text.contains("familyLock") && !text.contains("argon"));
        assert_eq!(std::fs::read_dir(a.file().parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn a_full_disk_has_a_name_of_its_own() {
        let e = |k| StoreError::Io(std::io::Error::from(k));
        assert_eq!((code_of(&e(std::io::ErrorKind::StorageFull)), code_of(&e(std::io::ErrorKind::NotFound))), ("full", "failed"));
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
            run_once(&d, &mut a.c, files, now, &FixedClouds::default(), &|| {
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
