//! "Add a folder of games": the user points at a folder, [`hex_store::folderscan`] looks for games in the background, and the
//! user reviews the list before anything joins the library. The list stays here; the UI sends row ids and edits, never paths,
//! except for a file the user picked in the system dialog.
//!
//! Names in the folder can be private, so nothing is looked up online for this list: pictures are found by the normal pass, and
//! only for games the user added.
//!
//! Folders are remembered per profile (`gamefolders.json`) with what was already offered. A later check only says that there is
//! something new. Nothing here ever removes a game because its folder or drive is missing.

use crate::customgames::{grant, granted, version_strings};
use crate::state::AppState;
use hex_sources::emulators::added::{self, Portable};
use hex_store::custom::{self, Resolved};
use hex_store::folderscan::{self as fs, path_key, Cap, Found, Known, Limits, Program, Skipped, Sure, Why};
use hex_store::persist;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

type CmdResult<T> = Result<T, String>;

/// Payload [`Tick`]. The UI asks for the state again unless `phase` is `scan`.
pub const EVENT_SCAN: &str = "folder-scan";
/// A folder was dropped on the window; payload: its path (granted).
pub const EVENT_DROP: &str = "folder-drop";

pub const MAX_FOLDERS: usize = 20;
const MAX_OFFERED: usize = 5000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    #[default]
    Idle,
    Scan,
    Review,
    Done,
}

#[derive(Debug, Clone, Serialize)]
struct Tick {
    phase: Phase,
    done: usize,
    total: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub id: u32,
    pub title: String,
    pub dir: String,
    /// Display paths of the programs to choose from, best first.
    pub programs: Vec<String>,
    pub pick: usize,
    pub args: String,
    pub sure: Sure,
    pub why: Option<Why>,
    /// The user chose the program or the title.
    pub edited: bool,
    /// Offered in an earlier review and not added then.
    pub before: bool,
    /// Suggested tick.
    pub on: bool,
    /// This is an emulator: its games join, not the program.
    pub emulator: bool,
    #[serde(skip)]
    files: Vec<Program>,
    #[serde(skip)]
    key: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanState {
    pub phase: Phase,
    pub root: String,
    pub done: usize,
    pub total: usize,
    pub rows: Vec<Row>,
    pub skipped: Skipped,
    pub capped: Option<Cap>,
    /// `missing`: the folder or its drive went away while looking.
    pub error: Option<String>,
    /// How many games the last "add" put into the library (they can be taken back).
    pub added: usize,
    /// And how many emulators.
    pub emulators: usize,
}

#[derive(Default)]
struct Job {
    ticket: u64,
    state: ScanState,
    cancel: Arc<AtomicBool>,
    added_ids: Vec<String>,
    added_emulators: Vec<String>,
}

static JOB: LazyLock<Mutex<Job>> = LazyLock::new(Mutex::default);
/// New games per remembered folder ([`path_key`]) from the last background check.
static FRESH: LazyLock<Mutex<HashMap<String, usize>>> = LazyLock::new(Mutex::default);
static CHECKED: Mutex<Option<Instant>> = Mutex::new(None);
/// One reader and writer of `gamefolders.json` at a time.
pub static FILE: Mutex<()> = Mutex::new(());

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn err<E: std::fmt::Display>(e: E) -> String {
    let s = e.to_string();
    eprintln!("[hex] game folders: {s}");
    s
}

// ------------------------------------------------------------------ remembered folders

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Remembered {
    path: String,
    last_scan: i64,
    /// Everything a review already showed ([`path_key`]).
    offered: Vec<String>,
    /// Emulators in it whose games are in the library; the adapter reads them here.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    emulators: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct FoldersFile {
    folders: Vec<Remembered>,
}

fn file_path(app: &AppHandle) -> CmdResult<PathBuf> {
    Ok(app.state::<AppState>().store.lock().map_err(err)?.paths().root.join("gamefolders.json"))
}

fn read_file(app: &AppHandle) -> FoldersFile {
    let _one = locked(&FILE);
    file_path(app).ok().and_then(|p| persist::read_json_lenient::<FoldersFile>(&p).ok()).and_then(|(v, _)| v).unwrap_or_default()
}

fn edit_file(app: &AppHandle, f: impl FnOnce(&mut FoldersFile)) -> CmdResult<()> {
    let path = file_path(app)?;
    let _one = locked(&FILE);
    let mut v = persist::read_json_lenient::<FoldersFile>(&path).ok().and_then(|(v, _)| v).unwrap_or_default();
    f(&mut v);
    persist::write_json_atomic(&path, &v).map_err(err)
}

/// Writes down that this folder was reviewed and what it offered.
fn remember(file: &mut FoldersFile, root: &str, keys: &[String], now: i64) {
    let k = path_key(Path::new(root));
    let mut r = match file.folders.iter().position(|f| path_key(Path::new(&f.path)) == k) {
        Some(i) => file.folders.remove(i),
        None => Remembered { path: root.to_string(), ..Remembered::default() },
    };
    r.last_scan = now;
    for key in keys {
        if !r.offered.contains(key) {
            r.offered.push(key.clone());
        }
    }
    let over = r.offered.len().saturating_sub(MAX_OFFERED);
    r.offered.drain(..over);
    file.folders.insert(0, r);
    // a folder with an emulator is more than a reminder: its games would leave with it
    while file.folders.len() > MAX_FOLDERS {
        let last = file.folders.iter().rposition(|f| f.emulators.is_empty()).unwrap_or(file.folders.len() - 1);
        file.folders.remove(last);
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderInfo {
    pub path: String,
    pub last_scan: i64,
    pub missing: bool,
    /// Games found by the background check and not offered yet.
    pub fresh: usize,
    /// Games of its emulators are in the library.
    pub emulators: usize,
}

/// The remembered folders. Also starts a check for new games (at most once a minute).
#[tauri::command(async)]
pub fn folder_list(app: AppHandle) -> Vec<FolderInfo> {
    let list = read_file(&app).folders;
    let fresh = locked(&FRESH).clone();
    let out = list
        .iter()
        .map(|f| FolderInfo {
            path: f.path.clone(),
            last_scan: f.last_scan,
            missing: !Path::new(&f.path).is_dir(),
            fresh: fresh.get(&path_key(Path::new(&f.path))).copied().unwrap_or(0),
            emulators: f.emulators.len(),
        })
        .collect();
    let due = locked(&CHECKED).is_none_or(|t| t.elapsed() > Duration::from_secs(60));
    if due && !list.is_empty() {
        let app = app.clone();
        std::thread::spawn(move || check_all(&app, false));
    }
    out
}

/// Stop offering games from this folder. Games already added stay; those of its emulators go, their notes and times are kept.
#[tauri::command(async)]
pub fn folder_forget(app: AppHandle, path: String) -> CmdResult<()> {
    let k = path_key(Path::new(&path));
    locked(&FRESH).remove(&k);
    let mut gone = Vec::new();
    edit_file(&app, |f| {
        gone = f.folders.iter().filter(|x| path_key(Path::new(&x.path)) == k).flat_map(|x| x.emulators.iter().map(PathBuf::from)).collect();
        f.folders.retain(|x| path_key(Path::new(&x.path)) != k);
    })?;
    if !gone.is_empty() {
        app.state::<AppState>().store.lock().map_err(err)?.forget_runners(&gone).map_err(err)?;
        rescan(&app);
    }
    Ok(())
}

/// The library is looked through again in the background: the games of an emulator come or go.
fn rescan(app: &AppHandle) {
    let _ = crate::commands::emit_library_changed(app);
    let app = app.clone();
    tauri::async_runtime::spawn(async move { crate::commands::refresh(app).await });
}

/// The program itself is no game: it has its own row.
fn is_emulator(f: &Found) -> bool {
    f.programs.iter().any(|p| added::is_emulator(&p.path))
}

fn known(app: &AppHandle) -> CmdResult<Known> {
    let state = app.state::<AppState>();
    let st = state.store.lock().map_err(err)?;
    let keys = |v: Vec<PathBuf>| v.iter().map(|p| path_key(p)).filter(|k| k.len() > 3).collect();
    Ok(Known { store_dirs: keys(st.store_install_dirs()), custom: keys(st.custom_targets()), ..Known::default() })
}

static CHECKING: AtomicBool = AtomicBool::new(false);

/// The one background check. Given back when dropped, also when the check panics: else no check would run until the next start.
struct Turn;
impl Turn {
    fn take() -> Option<Turn> {
        (!CHECKING.swap(true, Ordering::SeqCst)).then_some(Turn)
    }
}
impl Drop for Turn {
    fn drop(&mut self) {
        CHECKING.store(false, Ordering::SeqCst);
    }
}

/// Looks for new games in the remembered folders. Adds nothing; `tell` puts a note into the notification centre.
fn check_all(app: &AppHandle, tell: bool) {
    let Some(_one) = Turn::take() else { return };
    *locked(&CHECKED) = Some(Instant::now());
    let mut changed = false;
    for f in read_file(app).folders {
        let root = PathBuf::from(&f.path);
        // a disk-heavy check has no place next to a running game
        if app.state::<AppState>().launch.any_active() || !root.is_dir() {
            continue;
        }
        let Ok(mut k) = known(app) else { continue };
        k.ignore = f.offered.iter().cloned().collect();
        let r = fs::scan(&root, &k, &Limits::default(), &|_| (None, None), &AtomicBool::new(false), &mut |_, _| {});
        if r.gone {
            continue;
        }
        // programs Hex is unsure about are not news
        let news: Vec<&Found> = r.found.iter().filter(|x| x.sure != Sure::Low && !is_emulator(x)).collect();
        let key = path_key(&root);
        // reviewed or forgotten while this was looking
        let same = read_file(app).folders.iter().any(|x| path_key(Path::new(&x.path)) == key && x.offered.len() == f.offered.len());
        if !same {
            continue;
        }
        changed |= locked(&FRESH).insert(key.clone(), news.len()) != Some(news.len());
        if let (true, Some(first)) = (tell, news.first()) {
            let more = news.len() - 1;
            let mut ids: Vec<String> = news.iter().map(|x| path_key(&x.dir)).collect();
            ids.sort();
            crate::sysmod::announce(app, "folder", &ids.join("|"), &first.title, &if more > 0 { more.to_string() } else { String::new() });
        }
    }
    if changed {
        let _ = app.emit(EVENT_SCAN, Tick { phase: Phase::Idle, done: 0, total: 0 });
    }
}

/// One quiet check a while after the start.
pub fn start_background(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(45));
        check_all(&app, true);
    });
}

// ------------------------------------------------------------------ choosing a folder

/// The real local folder behind a path: links are resolved once, here, so the scan itself never meets one.
fn real_root(path: &str) -> CmdResult<PathBuf> {
    let p = Path::new(path);
    if hex_store::is_unc(p) {
        return Err("network".into());
    }
    if !p.is_dir() {
        return Err("missing".into());
    }
    let Ok(real) = std::fs::canonicalize(p) else { return Ok(p.to_path_buf()) };
    if hex_store::is_unc(&real) {
        return Err("network".into());
    }
    let s = real.to_str().ok_or("missing")?;
    Ok(PathBuf::from(s.strip_prefix(r"\\?\").unwrap_or(s)))
}

/// The system's folder dialog. `None`: cancelled.
#[tauri::command]
pub async fn folder_pick(app: AppHandle, title: String, own: bool) -> CmdResult<Option<String>> {
    let picked = tauri::async_runtime::spawn_blocking(move || crate::dialogs::pick_folder(&app, &title, own)).await.map_err(err)?;
    let picked = picked.and_then(|p| p.to_str().map(str::to_string));
    if let Some(p) = &picked {
        grant(p);
    }
    Ok(picked)
}

/// A folder dropped on the window opens the same review as a picked one.
pub fn on_folder_drop(app: &AppHandle, path: &Path) {
    if let Some(p) = path.to_str().filter(|_| !hex_store::is_unc(path)) {
        grant(p);
        let _ = app.emit(EVENT_DROP, p);
    }
}

// ------------------------------------------------------------------ the scan

fn tick(app: &AppHandle, ticket: u64) {
    let t = {
        let j = locked(&JOB);
        if j.ticket != ticket {
            return;
        }
        Tick { phase: j.state.phase, done: j.state.done, total: j.state.total }
    };
    let _ = app.emit(EVENT_SCAN, t);
}

fn row_of(id: u32, f: Found, offered: &HashSet<String>) -> Row {
    let key = path_key(&f.dir);
    let before = offered.contains(&key);
    Row {
        id,
        title: f.title,
        dir: f.dir.to_string_lossy().into_owned(),
        programs: f.programs.iter().map(|p| p.rel.clone()).collect(),
        pick: 0,
        args: f.programs.first().map(|p| p.args.join(" ")).unwrap_or_default(),
        sure: f.sure,
        why: f.why,
        edited: false,
        before,
        on: f.sure != Sure::Low && !before,
        emulator: false,
        files: f.programs,
        key,
    }
}

fn emulator_row(id: u32, root: &Path, e: Portable, offered: &HashSet<String>) -> Row {
    let dir = e.program.parent().unwrap_or(root).to_path_buf();
    let rel = e.program.strip_prefix(&dir).unwrap_or(&e.program).to_string_lossy().into_owned();
    let key = path_key(&e.program);
    let before = offered.contains(&key);
    Row {
        id,
        title: e.name.to_string(),
        dir: dir.to_string_lossy().into_owned(),
        programs: vec![rel.clone()],
        pick: 0,
        args: String::new(),
        sure: Sure::High,
        why: None,
        edited: false,
        before,
        on: !before,
        emulator: true,
        files: vec![Program { path: e.program, rel, args: vec![], cwd: None }],
        key,
    }
}

/// Start looking. `path` must come from the folder dialog, a drop or the remembered list.
#[tauri::command(async)]
pub fn folder_scan_start(app: AppHandle, path: String) -> CmdResult<ScanState> {
    let file = read_file(&app);
    let k = path_key(Path::new(&path));
    if !file.folders.iter().any(|f| path_key(Path::new(&f.path)) == k) && !granted(&path, false) {
        return Err("pick the folder first".into());
    }
    let root = real_root(&path)?;
    let root_key = path_key(&root);
    let have: HashSet<String> = file.folders.iter().flat_map(|f| &f.emulators).map(|p| path_key(Path::new(p))).collect();
    let offered: HashSet<String> =
        file.folders.into_iter().find(|f| path_key(Path::new(&f.path)) == root_key).map(|f| f.offered.into_iter().collect()).unwrap_or_default();
    let known = Known { last: offered.clone(), ..known(&app)? };
    let cancel = Arc::new(AtomicBool::new(false));
    let (ticket, first) = {
        let mut j = locked(&JOB);
        j.cancel.store(true, Ordering::SeqCst);
        j.ticket += 1;
        j.cancel = cancel.clone();
        j.added_ids.clear();
        j.added_emulators.clear();
        j.state = ScanState { phase: Phase::Scan, root: root.to_string_lossy().into_owned(), ..ScanState::default() };
        (j.ticket, j.state.clone())
    };
    std::thread::spawn(move || {
        let mut told = Instant::now();
        let mut progress = |done: usize, total: usize| {
            {
                let mut j = locked(&JOB);
                if j.ticket != ticket {
                    return;
                }
                (j.state.done, j.state.total) = (done, total);
            }
            if told.elapsed() > Duration::from_millis(120) {
                told = Instant::now();
                tick(&app, ticket);
            }
        };
        // a folder that trips the scan ends as "could not be read", not as a search that never ends
        let r =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| fs::scan(&root, &known, &Limits::default(), &version_strings, &cancel, &mut progress)))
                .unwrap_or_else(|_| fs::Report { gone: true, ..Default::default() });
        let mut emulators = if r.gone { Vec::new() } else { added::in_folder(&root, &cancel) };
        emulators.retain(|e| !have.contains(&path_key(&e.program)));
        {
            let mut j = locked(&JOB);
            if j.ticket != ticket {
                return;
            }
            let s = &mut j.state;
            s.phase = Phase::Review;
            s.skipped = r.skipped;
            s.capped = r.capped;
            s.error = r.gone.then(|| "missing".to_string());
            if !r.gone {
                let n = emulators.len() as u32;
                s.rows = emulators.into_iter().zip(0..).map(|(e, i)| emulator_row(i, &root, e, &offered)).collect();
                s.rows.extend(r.found.into_iter().filter(|f| !is_emulator(f)).zip(n..).map(|(f, i)| row_of(i, f, &offered)));
            }
        }
        tick(&app, ticket);
    });
    Ok(first)
}

#[tauri::command(async)]
pub fn folder_scan_state() -> ScanState {
    locked(&JOB).state.clone()
}

/// Stop and forget the current list. Returns at once; a folder read that hangs on a slow disk ends on its own and is ignored.
#[tauri::command(async)]
pub fn folder_scan_cancel() {
    let mut j = locked(&JOB);
    j.cancel.store(true, Ordering::SeqCst);
    j.ticket += 1;
    j.state = ScanState::default();
    j.added_ids.clear();
    j.added_emulators.clear();
}

// ------------------------------------------------------------------ review

/// Change a row: its title, one of its programs (`program` = index), or another file (`path`, picked in the file dialog).
#[tauri::command(async)]
pub fn folder_scan_edit(id: u32, title: Option<String>, program: Option<usize>, path: Option<String>) -> CmdResult<Row> {
    let file = match path {
        Some(p) => {
            if hex_store::is_unc(Path::new(&p)) || !granted(&p, true) {
                return Err("pick the file with the file picker".into());
            }
            // only a program: a shortcut could carry arguments nobody has seen
            let r = custom::resolve_file(Path::new(&p), |x| x.is_file())?;
            if !Path::new(&p).extension().is_some_and(|e| e.eq_ignore_ascii_case("exe") || e.eq_ignore_ascii_case("app")) {
                return Err("pick an .exe".into());
            }
            Some(PathBuf::from(r.def.target))
        }
        None => None,
    };
    let mut j = locked(&JOB);
    if j.state.phase != Phase::Review {
        return Err("no list".into());
    }
    let r = j.state.rows.iter_mut().find(|r| r.id == id).ok_or("unknown row")?;
    if r.emulator {
        return Err("an emulator has nothing to change".into());
    }
    if let Some(t) = title {
        let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
        if t.is_empty() || t.chars().count() > 120 {
            return Err("bad title".into());
        }
        r.title = t;
    }
    if let Some(p) = file {
        let k = path_key(&p);
        let at = r.files.iter().position(|x| path_key(&x.path) == k).unwrap_or_else(|| {
            let rel = p.strip_prefix(&r.dir).unwrap_or(&p).to_string_lossy().into_owned();
            r.programs.push(rel.clone());
            r.files.push(Program { path: p, rel, args: vec![], cwd: None });
            r.files.len() - 1
        });
        r.pick = at;
    }
    if let Some(i) = program {
        if i >= r.files.len() {
            return Err("unknown program".into());
        }
        r.pick = i;
    }
    r.edited = true;
    r.args = r.files.get(r.pick).map(|p| p.args.join(" ")).unwrap_or_default();
    Ok(r.clone())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Added {
    pub added: usize,
    pub existing: usize,
    pub emulators: usize,
    /// Titles that could not be added (the file is gone).
    pub failed: Vec<String>,
}

fn resolved(r: &Row) -> CmdResult<Resolved> {
    let p = r.files.get(r.pick).ok_or("unknown program")?;
    let mut out = custom::resolve_file(&p.path, |x| x.is_file())?;
    out.def.args.clone_from(&p.args);
    if let Some(d) = &p.cwd {
        out.def.cwd = Some(d.to_string_lossy().into_owned());
    }
    Ok(out)
}

/// Add the ticked rows (none is fine: the folder is remembered and these games are not offered again).
#[tauri::command(async)]
pub fn folder_scan_add(app: AppHandle, ids: Vec<u32>) -> CmdResult<Added> {
    let (ticket, root, rows, keys) = {
        let j = locked(&JOB);
        if j.state.phase != Phase::Review || j.state.error.is_some() {
            return Err("no list".into());
        }
        let rows: Vec<Row> = j.state.rows.iter().filter(|r| ids.contains(&r.id)).cloned().collect();
        (j.ticket, j.state.root.clone(), rows, j.state.rows.iter().map(|r| r.key.clone()).collect::<Vec<_>>())
    };
    if !Path::new(&root).is_dir() {
        return Err("missing".into());
    }
    let mut failed = Vec::new();
    let mut failed_keys = HashSet::new();
    let mut items = Vec::new();
    let mut emulators: Vec<String> = Vec::new();
    for r in &rows {
        if r.emulator {
            match r.files.first().and_then(|p| p.path.to_str()).filter(|p| Path::new(p).exists()) {
                Some(p) => emulators.push(p.to_string()),
                None => {
                    failed.push(r.title.clone());
                    failed_keys.insert(r.key.clone());
                }
            }
            continue;
        }
        match resolved(r) {
            Ok(x) => items.push((x, r.title.clone())),
            Err(_) => {
                failed.push(r.title.clone());
                failed_keys.insert(r.key.clone());
            }
        }
    }
    let state = app.state::<AppState>();
    let done = if items.is_empty() { Vec::new() } else { state.store.lock().map_err(err)?.add_custom_many(&items).map_err(err)? };
    let existing = done.iter().flatten().filter(|(_, old)| *old).count();
    let new: Vec<String> = done.into_iter().flatten().filter(|(_, old)| !old).map(|(id, _)| id).collect();
    let n = new.len();
    {
        let mut j = locked(&JOB);
        if j.ticket == ticket {
            j.state.phase = Phase::Done;
            j.state.rows.clear();
            j.state.added = n;
            j.state.emulators = emulators.len();
            j.added_ids = new;
            j.added_emulators.clone_from(&emulators);
        }
    }
    locked(&FRESH).remove(&path_key(Path::new(&root)));
    let keys: Vec<String> = keys.into_iter().filter(|k| !failed_keys.contains(k)).collect();
    // the games are in: a folder that could not be written down only means it is not remembered
    let kept = edit_file(&app, |f| {
        remember(f, &root, &keys, hex_store::now_unix());
        f.folders[0].emulators.extend(emulators.iter().cloned());
    });
    // an emulator lives only in that file
    if !emulators.is_empty() {
        kept?;
    }
    if n > 0 {
        let _ = crate::commands::emit_library_changed(&app);
        crate::state::rerun_art_passes(&app);
    }
    if !emulators.is_empty() {
        rescan(&app);
    }
    Ok(Added { added: n, existing, emulators: emulators.len(), failed })
}

/// Take back what the last [`folder_scan_add`] added. A running game stays.
#[tauri::command(async)]
pub fn folder_scan_undo(app: AppHandle) -> CmdResult<usize> {
    let state = app.state::<AppState>();
    let (ids, emulators) = {
        let mut j = locked(&JOB);
        (std::mem::take(&mut j.added_ids), std::mem::take(&mut j.added_emulators))
    };
    if !emulators.is_empty() {
        edit_file(&app, |f| f.folders.iter_mut().for_each(|x| x.emulators.retain(|p| !emulators.contains(p))))?;
    }
    let mut store = state.store.lock().map_err(err)?;
    // a game played since keeps its place: its play time would go with it
    let (gone, stay): (Vec<String>, Vec<String>) = ids.into_iter().partition(|id| !state.launch.is_active(id) && !store.was_played(id));
    let n = store.remove_custom_many(&gone).map_err(err)?;
    drop(store);
    for id in &gone {
        let _ = state.launch_opts.set(id, Default::default());
    }
    {
        let mut j = locked(&JOB);
        j.state.added = stay.len();
        j.state.emulators = 0;
        j.added_ids = stay;
    }
    if emulators.is_empty() {
        crate::commands::emit_library_changed(&app)?;
    } else {
        rescan(&app);
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reviewed_folder_is_kept_once_with_everything_it_offered() {
        let mut f = FoldersFile::default();
        remember(&mut f, r"D:\Games", &["a".into(), "b".into()], 1);
        remember(&mut f, r"E:\More", &[], 2);
        remember(&mut f, r"d:\games\", &["b".into(), "c".into()], 3);
        assert_eq!(f.folders.len(), 2);
        assert_eq!((f.folders[0].path.as_str(), f.folders[0].last_scan), (r"D:\Games", 3));
        assert_eq!(f.folders[0].offered, ["a", "b", "c"]);
        for i in 0..40 {
            remember(&mut f, &format!(r"F:\{i}"), &[], 4);
        }
        assert_eq!(f.folders.len(), MAX_FOLDERS);
    }

    #[test]
    fn a_folder_with_an_emulator_is_not_pushed_out() {
        let mut f = FoldersFile::default();
        remember(&mut f, "/emu", &[], 1);
        f.folders[0].emulators.push("/emu/pcsx2".into());
        (0..40).for_each(|i| remember(&mut f, &format!("/f/{i}"), &[], 2));
        assert_eq!(f.folders.len(), MAX_FOLDERS);
        assert!(f.folders.iter().any(|x| x.path == "/emu"));
        remember(&mut f, "/emu", &[], 3);
        assert_eq!(f.folders[0].emulators, ["/emu/pcsx2"], "looking again keeps it");
    }

    #[test]
    fn network_and_missing_folders_are_refused() {
        assert_eq!(real_root(r"\\srv\games").unwrap_err(), "network");
        assert_eq!(real_root(&std::env::temp_dir().join("hex-no-such-folder").to_string_lossy()).unwrap_err(), "missing");
        assert!(real_root(&std::env::temp_dir().to_string_lossy()).is_ok_and(|p| !p.to_string_lossy().starts_with(r"\\?\")));
    }
}
