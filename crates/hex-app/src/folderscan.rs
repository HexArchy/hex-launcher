//! "Add a folder of games": the user points at a folder, [`hex_store::folderscan`] looks for games in the background, and the
//! user reviews the list before anything joins the library. The list stays here; the UI sends row ids and edits, never paths,
//! except for a file the user picked in the system dialog.
//!
//! Folders are remembered per profile (`gamefolders.json`) with what was already offered. A later check only says that there is
//! something new. Nothing here ever removes a game because its folder or drive is missing.

use crate::customgames::{grant, granted, version_strings};
use crate::state::AppState;
use hex_store::artlink;
use hex_store::custom::{self, Resolved};
use hex_store::folderscan::{self as fs, path_key, Cap, Found, Known, Limits, Program, Skipped, Sure, Why};
use hex_store::persist;
use hex_store::steamart::{FetchError, HttpFetcher};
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

const MAX_FOLDERS: usize = 20;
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
    /// Cached picture of the matching store page.
    pub image: Option<PathBuf>,
    #[serde(skip)]
    files: Vec<Program>,
    #[serde(skip)]
    key: String,
    #[serde(skip)]
    titled: bool,
    #[serde(skip)]
    appid: Option<u32>,
    #[serde(skip)]
    looked: bool,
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
}

#[derive(Default)]
struct Job {
    ticket: u64,
    state: ScanState,
    cancel: Arc<AtomicBool>,
    added_ids: Vec<String>,
}

static JOB: LazyLock<Mutex<Job>> = LazyLock::new(Mutex::default);
/// New games per remembered folder ([`path_key`]) from the last background check.
static FRESH: LazyLock<Mutex<HashMap<String, usize>>> = LazyLock::new(Mutex::default);
static CHECKED: Mutex<Option<Instant>> = Mutex::new(None);
/// One reader and writer of `gamefolders.json` at a time.
static FILE: Mutex<()> = Mutex::new(());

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
    file.folders.truncate(MAX_FOLDERS);
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderInfo {
    pub path: String,
    pub last_scan: i64,
    pub missing: bool,
    /// Games found by the background check and not offered yet.
    pub fresh: usize,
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
        })
        .collect();
    let due = locked(&CHECKED).is_none_or(|t| t.elapsed() > Duration::from_secs(60));
    if due && !list.is_empty() {
        let app = app.clone();
        std::thread::spawn(move || check_all(&app, false));
    }
    out
}

/// Stop offering games from this folder. Games already added stay.
#[tauri::command(async)]
pub fn folder_forget(app: AppHandle, path: String) -> CmdResult<()> {
    let k = path_key(Path::new(&path));
    locked(&FRESH).remove(&k);
    edit_file(&app, |f| f.folders.retain(|x| path_key(Path::new(&x.path)) != k))
}

fn known(app: &AppHandle) -> CmdResult<Known> {
    let state = app.state::<AppState>();
    let st = state.store.lock().map_err(err)?;
    let keys = |v: Vec<PathBuf>| v.iter().map(|p| path_key(p)).filter(|k| k.len() > 3).collect();
    Ok(Known { store_dirs: keys(st.store_install_dirs()), custom: keys(st.custom_targets()), ..Known::default() })
}

/// Looks for new games in the remembered folders. Adds nothing; `tell` puts a note into the notification centre.
fn check_all(app: &AppHandle, tell: bool) {
    static RUNNING: AtomicBool = AtomicBool::new(false);
    if RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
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
        let news: Vec<&Found> = r.found.iter().filter(|x| x.sure != Sure::Low).collect();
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
    RUNNING.store(false, Ordering::SeqCst);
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
pub async fn folder_pick(app: AppHandle, title: String) -> CmdResult<Option<String>> {
    #[cfg(windows)]
    let hwnd = app.get_webview_window("main").and_then(|w| w.hwnd().ok()).map_or(0, |h| h.0 as isize);
    #[cfg(not(windows))]
    let hwnd = {
        let _ = &app;
        0isize
    };
    let picked = tauri::async_runtime::spawn_blocking(move || pick_folder(hwnd, &title)).await.map_err(err)?;
    let picked = picked.and_then(|p| p.to_str().map(str::to_string));
    if let Some(p) = &picked {
        grant(p);
    }
    Ok(picked)
}

#[cfg(windows)]
#[allow(unsafe_code, reason = "Win32 folder dialog")]
fn pick_folder(hwnd: isize, title: &str) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::System::Ole::{OleInitialize, OleUninitialize};
    use windows_sys::Win32::UI::Shell::{
        SHBrowseForFolderW, SHGetPathFromIDListEx, BIF_NEWDIALOGSTYLE, BIF_NONEWFOLDERBUTTON, BIF_RETURNONLYFSDIRS, BROWSEINFOW,
    };
    const LONG: usize = 32768;
    let t: Vec<u16> = title.replace('\0', " ").encode_utf16().chain([0]).collect();
    let mut name = [0u16; 260];
    let mut path = vec![0u16; LONG];
    // SAFETY: BROWSEINFOW is plain data (all-zero is valid); `t`, `name` (MAX_PATH, as the API asks) and `path` (its length is
    // passed) outlive the calls; the returned list is freed once; OLE is released only when its start succeeded on this thread.
    let ok = unsafe {
        let ole = OleInitialize(std::ptr::null()) >= 0;
        let mut b: BROWSEINFOW = std::mem::zeroed();
        b.hwndOwner = hwnd as _;
        b.pszDisplayName = name.as_mut_ptr();
        b.lpszTitle = t.as_ptr();
        b.ulFlags = BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE | BIF_NONEWFOLDERBUTTON;
        let list = SHBrowseForFolderW(&b);
        let ok = !list.is_null() && SHGetPathFromIDListEx(list, path.as_mut_ptr(), LONG as u32, 0) != 0;
        CoTaskMemFree(list.cast());
        if ole {
            OleUninitialize();
        }
        ok
    };
    let n = path.iter().position(|c| *c == 0).unwrap_or(0);
    (ok && n > 0).then(|| PathBuf::from(std::ffi::OsString::from_wide(&path[..n])))
}

/// macOS: AppleScript's `choose folder`; the title is an argument, never script source. Linux: GNOME's or KDE's dialog helper.
#[cfg(not(windows))]
fn pick_folder(_: isize, title: &str) -> Option<PathBuf> {
    use std::process::Command;
    let title = title.replace('\0', " ");
    let mut c = if cfg!(target_os = "macos") {
        let mut c = Command::new("/usr/bin/osascript");
        c.args(["-e", "on run argv", "-e", "return POSIX path of (choose folder with prompt (item 1 of argv))", "-e", "end run"]).arg(&title);
        c
    } else if Path::new("/usr/bin/zenity").is_file() {
        let mut c = Command::new("/usr/bin/zenity");
        c.args(["--file-selection", "--directory"]).arg(format!("--title={title}"));
        c
    } else {
        let mut c = Command::new("/usr/bin/kdialog");
        c.args(["--title", &title, "--getexistingdirectory"]);
        c
    };
    let out = c.output().ok().filter(|o| o.status.success())?;
    let s = String::from_utf8(out.stdout).ok()?;
    let s = s.trim_end_matches(['\n', '\r']);
    (!s.is_empty()).then(|| PathBuf::from(s))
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
        image: None,
        files: f.programs,
        key,
        titled: false,
        appid: None,
        looked: false,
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
        let r = fs::scan(&root, &known, &Limits::default(), &version_strings, &cancel, &mut progress);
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
                s.rows = r.found.into_iter().enumerate().map(|(i, f)| row_of(i as u32, f, &offered)).collect();
            }
        }
        tick(&app, ticket);
        find_art(&app, ticket);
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
}

// ------------------------------------------------------------------ pictures

fn letters(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Pictures for the rows, by title, from Steam's public search (as for every custom game). Doubtful rows are left out: a folder
/// that may not be a game is nobody's business until the user picks it.
fn find_art(app: &AppHandle, ticket: u64) {
    static RUNNING: Mutex<()> = Mutex::new(());
    let _one = locked(&RUNNING); // one search at a time; the next one waits and then sees what is left
    let (on, covers) = {
        let state = app.state::<AppState>();
        let Ok(st) = state.store.lock() else { return };
        (st.settings().download_art && std::env::var("HEX_NO_ART").as_deref() != Ok("1"), st.paths().covers().join("candidates"))
    };
    if !on {
        return;
    }
    let Ok(f) = HttpFetcher::new() else { return };
    loop {
        let next = {
            let mut j = locked(&JOB);
            if j.ticket != ticket || j.state.phase != Phase::Review {
                return;
            }
            j.state.rows.iter_mut().find(|r| !r.looked && (r.sure != Sure::Low || r.edited)).map(|r| {
                r.looked = true;
                (r.id, r.title.clone())
            })
        };
        let Some((id, title)) = next else { return };
        match artlink::search(&f, &title) {
            Ok(list) => {
                // "HollowKnight" and "Hollow Knight" are the same name; the store has the right spelling
                let same = list.iter().find(|c| letters(&c.name) == letters(&title));
                let hit = same.or_else(|| artlink::pick_link(&title, &list)).cloned();
                if let Some(c) = hit {
                    let spelled = letters(&c.name) == letters(&title);
                    let mut one = [c];
                    artlink::cache_images(&f, &covers, &mut one);
                    let [c] = one;
                    let mut j = locked(&JOB);
                    if j.ticket != ticket {
                        return;
                    }
                    if let Some(r) = j.state.rows.iter_mut().find(|r| r.id == id && r.title == title) {
                        r.appid = Some(c.appid);
                        r.image = c.image;
                        if spelled && !r.titled {
                            r.title = c.name;
                        }
                    }
                    drop(j);
                    tick(app, ticket);
                }
            }
            Err(FetchError::NotFound) => {}
            Err(FetchError::Net(_)) => return, // offline: the normal picture pass looks again after the games are added
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

// ------------------------------------------------------------------ review

/// Change a row: its title, one of its programs (`program` = index), or another file (`path`, picked in the file dialog).
#[tauri::command(async)]
pub fn folder_scan_edit(app: AppHandle, id: u32, title: Option<String>, program: Option<usize>, path: Option<String>) -> CmdResult<Row> {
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
    let (row, ticket, look) = {
        let mut j = locked(&JOB);
        let ticket = j.ticket;
        if j.state.phase != Phase::Review {
            return Err("no list".into());
        }
        let r = j.state.rows.iter_mut().find(|r| r.id == id).ok_or("unknown row")?;
        let mut look = !r.looked;
        if let Some(t) = title {
            let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
            if t.is_empty() || t.chars().count() > 120 {
                return Err("bad title".into());
            }
            if t != r.title {
                (r.title, r.titled, r.looked, r.appid, r.image) = (t, true, false, None, None);
                look = true;
            }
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
        (r.clone(), ticket, look)
    };
    if look {
        std::thread::spawn(move || find_art(&app, ticket));
    }
    Ok(row)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Added {
    pub added: usize,
    pub existing: usize,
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
    for r in &rows {
        match resolved(r) {
            Ok(x) => items.push((x, r.title.clone(), r.appid)),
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
            j.added_ids = new;
        }
    }
    locked(&FRESH).remove(&path_key(Path::new(&root)));
    let keys: Vec<String> = keys.into_iter().filter(|k| !failed_keys.contains(k)).collect();
    // the games are in: a folder that could not be written down only means it is not remembered
    let _ = edit_file(&app, |f| remember(f, &root, &keys, hex_store::now_unix()));
    if n > 0 {
        let _ = crate::commands::emit_library_changed(&app);
        crate::state::rerun_art_passes(&app);
    }
    Ok(Added { added: n, existing, failed })
}

/// Take back what the last [`folder_scan_add`] added. A running game stays.
#[tauri::command(async)]
pub fn folder_scan_undo(app: AppHandle) -> CmdResult<usize> {
    let state = app.state::<AppState>();
    let (gone, stay): (Vec<String>, Vec<String>) = std::mem::take(&mut locked(&JOB).added_ids).into_iter().partition(|id| !state.launch.is_active(id));
    let n = state.store.lock().map_err(err)?.remove_custom_many(&gone).map_err(err)?;
    for id in &gone {
        let _ = state.launch_opts.set(id, Default::default());
    }
    {
        let mut j = locked(&JOB);
        j.state.added = stay.len();
        j.added_ids = stay;
    }
    crate::commands::emit_library_changed(&app)?;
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
    fn network_and_missing_folders_are_refused() {
        assert_eq!(real_root(r"\\srv\games").unwrap_err(), "network");
        assert_eq!(real_root(&std::env::temp_dir().join("hex-no-such-folder").to_string_lossy()).unwrap_err(), "missing");
        assert!(real_root(&std::env::temp_dir().to_string_lossy()).is_ok_and(|p| !p.to_string_lossy().starts_with(r"\\?\")));
    }
}
