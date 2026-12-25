//! The disk space screen: drives, installed games by size, and removal through each game's own launcher.
//!
//! Hex never deletes a game file. Removing asks the launcher (`steam://uninstall`, the game's page in GOG Galaxy) or opens the
//! launcher, then [`watch_removal`] waits for the game's files to go and rescans the library.
//! Sizes come from the launchers (`hex_store::diskuse`); missing ones are measured by one idle-priority thread that waits while a
//! game runs and stops when the screen is left. After a scan of the library the same thread measures quietly what is still unknown,
//! so the library can filter by size without this screen.

use crate::launchopts::{manage_cmd, Manage};
use crate::state::AppState;
use hex_core::{Game, LibrarySource, Source};
use hex_platform::drives::{detached_root, drive_for, path_key, short_name};
use hex_platform::{DriveInfo, DriveKind};
use hex_store::diskuse::{self, Gate, Item, SizeCache, Sized};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

type CmdResult<T> = Result<T, String>;

const EVENT: &str = "storage-changed";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveOut {
    pub id: String,
    pub name: String,
    pub label: String,
    pub kind: DriveKind,
    pub ready: bool,
    pub total: u64,
    pub free: u64,
    /// Bytes of the games on it whose size is known, shared folders once.
    pub games: u64,
    pub count: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameOut {
    pub id: String,
    pub title: String,
    pub source: Source,
    /// Id of a drive in the same answer; `None` when the launcher names no folder.
    pub drive: Option<String>,
    pub size_bytes: Option<u64>,
    /// The part of it that is mods outside of the game's folder.
    pub mods_bytes: Option<u64>,
    /// The real size is larger: part of the folder could not be read.
    pub partial: bool,
    /// This size will be measured.
    pub pending: bool,
    pub last_played: Option<i64>,
    pub playtime_secs: u64,
    /// Title of the game whose folder this one is in (counted there).
    pub shared_with: Option<String>,
    /// How it can be removed: `direct` (the launcher asks and removes), `page` (its page in the launcher), `launcher` (only opens the
    /// launcher), `none`.
    pub remove: &'static str,
    /// The launcher was asked and the files are still there.
    pub removing: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// `idle`, `running` or `paused` (a game runs).
    pub state: &'static str,
    pub done: usize,
    pub total: usize,
}

/// Emulated games too small or too many for rows of their own, per drive.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Small {
    pub drive: Option<String>,
    pub count: u32,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub drives: Vec<DriveOut>,
    pub games: Vec<GameOut>,
    /// Known once all of them are measured.
    pub small: Vec<Small>,
    pub measure: Progress,
}

/// The one measuring job of the process. A new `run` number makes an older worker stop at its next question.
#[derive(Default)]
struct Job {
    run: u64,
    /// Nobody asked for it: the screen is not told, and gives way to nothing but the screen's own job.
    quiet: bool,
    progress: Progress,
}

static JOB: Mutex<Job> = Mutex::new(Job { run: 0, quiet: false, progress: Progress { state: "idle", done: 0, total: 0 } });
/// Game id -> (number of the watch, the launcher still works on it or waits for an answer). A new request replaces the older watch.
static REMOVING: Mutex<BTreeMap<String, (u64, bool)>> = Mutex::new(BTreeMap::new());

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn is_removing(id: &str) -> bool {
    lock(&REMOVING).get(id).is_some_and(|w| w.1)
}

struct Entry {
    game: Game,
    /// Where the files really are: junctions and links on the way are resolved.
    dir: Option<PathBuf>,
    /// Index into the drives.
    drive: Option<usize>,
    mods: Vec<ModsDir>,
}

/// A folder with mods of a game that lies outside of the game's own.
struct ModsDir {
    key: String,
    dir: PathBuf,
    drive: usize,
    /// Steam states it, or it was measured.
    size: Option<diskuse::Measured>,
    /// Hex measures it, and has not lately.
    todo: bool,
    stated: bool,
}

impl Entry {
    fn mods_size(&self) -> Option<diskuse::Measured> {
        let known: Vec<_> = self.mods.iter().filter_map(|m| m.size).collect();
        (!known.is_empty()).then(|| diskuse::Measured { bytes: known.iter().map(|s| s.bytes).sum(), partial: known.iter().any(|s| s.partial) })
    }
}

struct Snapshot {
    drives: Vec<DriveInfo>,
    entries: Vec<Entry>,
    sizes: Vec<Sized>,
    cache_file: PathBuf,
}

impl Snapshot {
    /// Cache keys of all folders.
    fn folders(&self) -> HashSet<String> {
        let os = crate::platform::get().os();
        let mods = self.entries.iter().flat_map(|e| &e.mods).map(|m| m.key.clone());
        self.entries.iter().filter_map(|e| e.dir.as_deref()).map(|d| path_key(os, d)).chain(mods).collect()
    }
}

/// The folder and its drive. `Err(())`: the drive is here and the folder is not, so the game is gone.
fn locate(drives: &mut Vec<DriveInfo>, dir: &Path) -> Result<(PathBuf, Option<usize>), ()> {
    let os = hex_platform::Os::current();
    let at = |drives: &[DriveInfo], p: &Path| {
        let id = drive_for(os, drives, p).map(|d| d.id.clone())?;
        drives.iter().position(|d| d.id == id)
    };
    // a share is never opened: that would send this user's Windows credentials to it
    let here = if hex_store::is_unc(dir) { None } else { at(drives, dir) };
    if let Some(i) = here {
        if !drives[i].ready || drives[i].kind == DriveKind::Network {
            return Ok((dir.to_path_buf(), Some(i)));
        }
        match std::fs::canonicalize(dir) {
            Ok(real) => {
                let s = real.to_string_lossy();
                let plain = s.strip_prefix(r"\\?\").filter(|r| r.as_bytes().get(1) == Some(&b':')).map(PathBuf::from);
                let real = if cfg!(windows) { plain.unwrap_or_else(|| dir.to_path_buf()) } else { real.clone() };
                let i = at(drives, &real).or(Some(i));
                return Ok((real, i));
            }
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Ok((dir.to_path_buf(), Some(i))),
            // on Unix the folder of an unplugged disk is "missing" on the system disk
            Err(_) => {}
        }
    }
    let Some(root) = detached_root(os, dir).filter(|r| here.is_none_or(|i| !drives[i].mounts.contains(r))) else { return Err(()) };
    let id = root.to_string_lossy().into_owned();
    let i = drives.iter().position(|d| d.id == id).unwrap_or_else(|| {
        let kind = if hex_store::is_unc(&root) { DriveKind::Network } else { DriveKind::Removable };
        drives.push(DriveInfo { id, name: short_name(os, &root), label: String::new(), kind, ready: false, total: 0, free: 0, mounts: vec![root] });
        drives.len() - 1
    });
    Ok((dir.to_path_buf(), Some(i)))
}

/// Every installed copy (not the merged tiles: the same game from two launchers takes space twice).
fn installed(state: &AppState) -> CmdResult<(Vec<Game>, PathBuf)> {
    let st = state.store.lock().map_err(|e| e.to_string())?;
    let mut games: Vec<Game> = st.copy_ids().iter().filter_map(|id| st.game(id)).filter(|g| g.installed).collect();
    // an entry the launcher itself reports speaks for its folder before an imported or hand-made one
    games.sort_by_key(|g| (g.source == Source::Custom, !st.is_live(&g.id)));
    Ok((games, st.paths().disk_sizes()))
}

fn snapshot(state: &AppState) -> CmdResult<Snapshot> {
    let platform = crate::platform::get();
    let (games, cache_file) = installed(state)?;
    let mut drives = platform.system().drives().unwrap_or_default();
    let mut entries: Vec<Entry> = Vec::new();
    let mut seen = HashSet::new();
    for game in games {
        let (dir, drive) = match game.install_dir.as_deref() {
            Some(d) => match locate(&mut drives, d) {
                Ok((dir, drive)) => (Some(dir), drive),
                Err(()) => continue,
            },
            None if game.size_bytes.is_some() => (None, None),
            None => continue, // a link or a group of launchers: nothing on a disk that Hex knows of
        };
        // one install listed twice (an import and the live scan, Epic's entry of a Riot game) is one row
        let twin = dir.as_deref().map(|d| (path_key(platform.os(), d), hex_store::normalize_title(&game.title)));
        if twin.is_none_or(|t| seen.insert(t)) {
            entries.push(Entry { game, dir, drive, mods: Vec::new() });
        }
    }
    let items: Vec<Item> = entries
        .iter()
        .map(|e| Item {
            dir: e.dir.clone(),
            stated: e.game.size_bytes,
            guessed: matches!(e.game.source, Source::Custom | Source::Hydra | Source::Thirdparty | Source::Emulators),
            readable: e.drive.is_some_and(|i| drives[i].ready && drives[i].kind != DriveKind::Network),
        })
        .collect();
    let cache = SizeCache::load(&cache_file);
    add_mods(state, &mut drives, &mut entries, &cache);
    let sizes = diskuse::plan(platform.os(), platform.paths().home_dir().as_deref(), &items, &|k| cache.get(k), hex_store::now_unix());
    Ok(Snapshot { drives, entries, sizes, cache_file })
}

/// Mods outside of the games' folders belong to the size of their game. A folder counts for one game only.
fn add_mods(state: &AppState, drives: &mut Vec<DriveInfo>, entries: &mut [Entry], cache: &SizeCache) {
    let games: Vec<&Game> = entries.iter().filter(|e| e.drive.is_some_and(|i| drives[i].ready)).map(|e| &e.game).collect();
    let mut found = crate::mods::outside(state, &games);
    let os = crate::platform::get().os();
    let mut seen: HashSet<String> = entries.iter().filter_map(|e| e.dir.as_deref()).map(|d| path_key(os, d)).collect();
    for e in entries {
        for o in found.remove(&e.game.id).unwrap_or_default() {
            let Ok((dir, Some(drive))) = locate(drives, &o.dir) else { continue };
            let key = path_key(os, &dir);
            if !drives[drive].ready || drives[drive].kind == DriveKind::Network || !seen.insert(key.clone()) {
                continue;
            }
            let known = cache.get(&key);
            let size = o.bytes.map(|bytes| diskuse::Measured { bytes, partial: false }).or(known.map(|k| k.size));
            let todo = o.bytes.is_none() && !known.is_some_and(|k| diskuse::is_fresh(&k, hex_store::now_unix()));
            e.mods.push(ModsDir { key, dir, drive, size, todo, stated: o.bytes.is_some() });
        }
    }
}

fn remove_kind(sources: &[Box<dyn LibrarySource>], g: &Game, ready: bool, opens: &mut HashMap<Source, bool>) -> &'static str {
    if !ready || matches!(g.source, Source::Custom | Source::Thirdparty | Source::Emulators) {
        return "none";
    }
    if manage_cmd(g, Manage::Uninstall).is_some() {
        return match g.source {
            s if crate::launchopts::asks_itself(s) => "direct",
            s if crate::launchopts::own_uninstaller(s) => "setup",
            _ => "page",
        };
    }
    let can = *opens.entry(g.source).or_insert_with(|| sources.iter().any(|s| s.id() == g.source && s.open_launcher_cmd().is_ok()));
    if can {
        "launcher"
    } else {
        "none"
    }
}

fn overview(state: &AppState) -> CmdResult<Overview> {
    let own = crate::itch::removed_by_hex(state);
    let snap = snapshot(state)?;
    let mut drives: Vec<DriveOut> = snap
        .drives
        .iter()
        .map(|d| DriveOut {
            id: d.id.clone(),
            name: d.name.clone(),
            label: d.label.clone(),
            kind: d.kind,
            ready: d.ready,
            total: d.total,
            free: d.free,
            games: 0,
            count: 0,
        })
        .collect();
    let named = state.store.lock().map_err(|e| e.to_string())?.shown_titles();
    let title = |g: &Game| named.get(&g.id).unwrap_or(&g.title).clone();
    let mut opens = HashMap::new();
    // several stores look the game up in the Windows list: read once for all of them
    let programs = hex_sources::reg::UninstallList::current();
    let mut games = Vec::with_capacity(snap.entries.len());
    for (e, s) in snap.entries.iter().zip(&snap.sizes) {
        if let Some(d) = e.drive.map(|i| &mut drives[i]) {
            d.count += 1;
            d.games += s.bytes.filter(|_| s.counted).unwrap_or(0);
        }
        for m in &e.mods {
            drives[m.drive].games += m.size.map_or(0, |s| s.bytes);
        }
        let mods = e.mods_size();
        games.push(GameOut {
            id: e.game.id.clone(),
            title: title(&e.game),
            source: e.game.source,
            drive: e.drive.map(|i| snap.drives[i].id.clone()),
            size_bytes: s.bytes.map(|b| b + mods.map_or(0, |m| m.bytes)),
            mods_bytes: mods.map(|m| m.bytes),
            partial: s.partial || mods.is_some_and(|m| m.partial),
            pending: s.todo.is_some() || e.mods.iter().any(|m| m.todo && m.size.is_none()),
            last_played: e.game.last_played,
            playtime_secs: e.game.playtime_secs,
            shared_with: s.shared.map(|j| title(&snap.entries[j].game)),
            remove: if own.contains(&e.game.id) {
                "hex"
            } else {
                programs.share(|| remove_kind(&state.sources, &e.game, e.drive.is_none_or(|i| snap.drives[i].ready), &mut opens))
            },
            removing: is_removing(&e.game.id),
        });
    }
    let small = add_emulated(state, &snap, &mut drives, &mut games, &title)?;
    for d in &mut drives {
        // a launcher's figure can be larger than what is really used (compressed folders, an update still loading)
        if d.ready {
            d.games = d.games.min(d.total.saturating_sub(d.free));
        }
    }
    // an empty card reader or a dead share without games is nobody's question here
    drives.retain(|d| d.ready || d.count > 0);
    drives.sort_by_key(|d| (d.count == 0, !d.ready));
    games.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes).then_with(|| a.title.cmp(&b.title)));
    Ok(Overview { drives, games, small, measure: shown_progress() })
}

/// Games of console emulators. Their folder can hold thousands of files of a few kilobytes: only the large ones get a row, the others
/// count for their drive and are summed up.
fn add_emulated(
    state: &AppState,
    snap: &Snapshot,
    drives: &mut [DriveOut],
    games: &mut Vec<GameOut>,
    title: &dyn Fn(&Game) -> String,
) -> CmdResult<Vec<Small>> {
    const LARGE: u64 = 100 << 20;
    const MAX_ROWS: usize = 300;
    let os = crate::platform::get().os();
    let sizes = SizeCache::load(&snap.cache_file).emulated;
    let st = state.store.lock().map_err(|e| e.to_string())?;
    let mut known: Vec<(String, Option<usize>, diskuse::Measured)> = Vec::new();
    let mut open = false;
    for (id, files) in st.emulated() {
        let at = drive_for(os, &snap.drives, &files[0]).and_then(|d| snap.drives.iter().position(|x| x.id == d.id));
        if let Some(d) = at.map(|i| &mut drives[i]) {
            d.count += 1;
            d.games += sizes.get(&id).map_or(0, |e| e.size.bytes);
        }
        match sizes.get(&id) {
            Some(e) => known.push((id, at, e.size)),
            None => open = true,
        }
    }
    known.sort_by_key(|k| std::cmp::Reverse(k.2.bytes));
    let mut small: Vec<Small> = Vec::new();
    for (n, (id, at, size)) in known.into_iter().enumerate() {
        let drive = at.map(|i| snap.drives[i].id.clone());
        let game = if n < MAX_ROWS && size.bytes >= LARGE { st.game(&id) } else { None };
        if let Some(g) = game {
            games.push(GameOut {
                title: title(&g),
                source: g.source,
                drive,
                size_bytes: Some(size.bytes),
                mods_bytes: None,
                partial: size.partial,
                pending: false,
                last_played: g.last_played,
                playtime_secs: g.playtime_secs,
                shared_with: None,
                remove: "none",
                removing: false,
                id,
            });
            continue;
        }
        let i = small.iter().position(|s| s.drive == drive).unwrap_or_else(|| {
            small.push(Small { drive, ..Small::default() });
            small.len() - 1
        });
        small[i].count += 1;
        small[i].bytes += size.bytes;
    }
    if open {
        small.clear();
    }
    Ok(small)
}

/// Emulated games to measure: `all`, or only those not measured lately. Games on a network drive are left alone.
fn emulated_todo(state: &AppState, snap: &Snapshot, all: bool) -> Vec<(String, Vec<PathBuf>)> {
    let os = crate::platform::get().os();
    let have = SizeCache::load(&snap.cache_file).emulated;
    let now = hex_store::now_unix();
    let list = state.store.lock().map(|s| s.emulated()).unwrap_or_default();
    list.into_iter()
        .filter(|(id, _)| all || !have.get(id).is_some_and(|e| diskuse::is_fresh(e, now)))
        .filter(|(_, f)| !f.iter().any(|p| hex_store::is_unc(p)) && drive_for(os, &snap.drives, &f[0]).is_none_or(|d| d.ready && d.kind != DriveKind::Network))
        .collect()
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> CmdResult<T> + Send + 'static) -> CmdResult<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

/// Drives and installed games with their sizes. Reads no game folder.
#[tauri::command]
pub async fn storage_overview(app: AppHandle) -> CmdResult<Overview> {
    blocking(move || overview(&app.state::<AppState>())).await
}

fn idle() -> Progress {
    Progress { state: "idle", ..Default::default() }
}

/// What the screen sees: a quiet job is none of its business.
fn shown_progress() -> Progress {
    let j = lock(&JOB);
    if j.quiet {
        idle()
    } else {
        j.progress.clone()
    }
}

fn progress(app: &AppHandle, run: u64, change: impl FnOnce(&mut Progress)) {
    let p = {
        let mut j = lock(&JOB);
        if j.run != run {
            return;
        }
        change(&mut j.progress);
        if j.quiet {
            return;
        }
        j.progress.clone()
    };
    let _ = app.emit(EVENT, p);
}

/// Measures the folders nobody states a size for, in the background; `force`: also those measured lately. Returns at once.
/// Progress and every new size come as `storage-changed`.
#[tauri::command]
pub async fn storage_measure(app: AppHandle, force: bool) -> CmdResult<()> {
    blocking(move || {
        let snap = snapshot(&app.state::<AppState>())?;
        let mut todo: Vec<(String, PathBuf)> = snap.sizes.iter().filter_map(|s| s.todo.clone()).collect();
        let mods = snap.entries.iter().flat_map(|e| &e.mods);
        todo.extend(mods.filter(|m| m.todo || force && !m.stated).map(|m| (m.key.clone(), m.dir.clone())));
        if force {
            let os = crate::platform::get().os();
            let again = snap.entries.iter().zip(&snap.sizes).filter(|(_, s)| s.measured && s.counted && s.todo.is_none());
            todo.extend(again.filter_map(|(e, _)| e.dir.clone()).map(|d| (path_key(os, &d), d)));
        }
        let emulated = emulated_todo(&app.state::<AppState>(), &snap, force);
        let run = {
            let mut j = lock(&JOB);
            if (todo.is_empty() && emulated.is_empty()) || (j.progress.state != "idle" && !j.quiet) {
                return Ok(());
            }
            j.run += 1;
            j.quiet = false;
            j.progress = Progress { state: "running", done: 0, total: todo.len() + usize::from(!emulated.is_empty()) };
            j.run
        };
        let known = snap.folders();
        let worker = app.clone();
        let started = std::thread::Builder::new().name("hex-disk-sizes".into()).spawn(move || work(&worker, run, todo, emulated, &known, &snap.cache_file));
        if started.is_err() {
            progress(&app, run, |p| *p = idle());
        }
        Ok(())
    })
    .await
}

/// After a scan of the library: measures the games of launchers that state no size (Riot, Xbox, some of Amazon and Rockstar) and hands
/// all measured sizes to the library. A while later and at idle priority, so neither the start nor a game notices.
pub fn measure_quietly(app: &AppHandle) {
    const AFTER: Duration = Duration::from_secs(20);
    let run = {
        let mut j = lock(&JOB);
        if j.progress.state != "idle" {
            return;
        }
        j.run += 1;
        j.quiet = true;
        j.progress = Progress { state: "running", ..Default::default() };
        j.run
    };
    let a = app.clone();
    let started = std::thread::Builder::new().name("hex-disk-sizes".into()).spawn(move || {
        std::thread::sleep(AFTER);
        let state = a.state::<AppState>();
        while state.launch.any_active() && lock(&JOB).run == run {
            std::thread::sleep(Duration::from_secs(5));
        }
        if lock(&JOB).run != run {
            return;
        }
        let Ok(snap) = snapshot(&state) else {
            return progress(&a, run, |p| *p = idle());
        };
        let by_launcher = |e: &Entry| !matches!(e.game.source, Source::Custom | Source::Hydra | Source::Thirdparty | Source::Emulators);
        let todo = snap.entries.iter().zip(&snap.sizes).filter(|(e, _)| by_launcher(e)).filter_map(|(_, s)| s.todo.clone()).collect();
        let emulated = emulated_todo(&state, &snap, false);
        work(&a, run, todo, emulated, &snap.folders(), &snap.cache_file);
    });
    if started.is_err() {
        progress(app, run, |p| *p = idle());
    }
}

fn work(app: &AppHandle, run: u64, todo: Vec<(String, PathBuf)>, emulated: Vec<(String, Vec<PathBuf>)>, known: &HashSet<String>, file: &Path) {
    crate::platform::get().system().idle_this_thread();
    let launch = app.state::<AppState>().launch.clone();
    let mut paused = false;
    let mut gate = || {
        if lock(&JOB).run != run {
            return Gate::Stop;
        }
        let wait = launch.any_active();
        if wait != paused {
            paused = wait;
            progress(app, run, |p| p.state = if wait { "paused" } else { "running" });
        }
        if wait {
            Gate::Wait
        } else {
            Gate::Go
        }
    };
    let mut cache = SizeCache::load(file);
    // while games are hidden or this is a child's view, a folder that is not in the list is not gone
    if !app.state::<AppState>().store.lock().is_ok_and(|s| s.is_narrowed()) {
        cache.keep(known);
    }
    for (key, dir) in todo {
        let size = diskuse::measure(&dir, &mut gate);
        if lock(&JOB).run != run {
            return;
        }
        if let Some(size) = size {
            cache.put(key, size, hex_store::now_unix());
            if let Err(e) = cache.save(file) {
                crate::diag::step(&format!("disk sizes not saved: {e}"));
            }
        }
        progress(app, run, |p| p.done += 1);
    }
    if !emulated.is_empty() {
        let save = |cache: &SizeCache| {
            if let Err(e) = cache.save(file) {
                crate::diag::step(&format!("disk sizes not saved: {e}"));
            }
        };
        for (n, (id, files)) in emulated.into_iter().enumerate() {
            if n % 16 == 0 {
                loop {
                    match gate() {
                        Gate::Go => break,
                        Gate::Stop => return save(&cache),
                        Gate::Wait => std::thread::sleep(Duration::from_millis(500)),
                    }
                }
            }
            if let Some(size) = diskuse::measure_files(&files, &mut gate) {
                cache.emulated.insert(id, diskuse::Entry { size, at: hex_store::now_unix() });
            }
        }
        if lock(&JOB).run != run {
            return save(&cache);
        }
        save(&cache);
        progress(app, run, |p| p.done += 1);
    }
    let changed = share(app, &mut cache, file);
    progress(app, run, |p| *p = idle());
    if changed {
        crate::commands::emit_library_if_changed(app);
    }
}

/// Hands the measured sizes to the library, now and for the next start.
fn share(app: &AppHandle, cache: &mut SizeCache, file: &Path) -> bool {
    let state = app.state::<AppState>();
    let Ok(snap) = snapshot(&state) else { return false };
    let measured = snap.entries.iter().zip(&snap.sizes).filter(|(_, s)| s.measured).filter_map(|(e, s)| Some((e.game.id.clone(), s.bytes?)));
    let mut games: BTreeMap<String, u64> = measured.collect();
    // an emulated game whose drive is away keeps its size: it comes back with the drive
    if let Ok(st) = state.store.lock() {
        games.extend(std::mem::take(&mut cache.games).into_iter().filter(|(id, _)| st.is_veiled(id)));
        cache.emulated.retain(|id, _| st.title_of(id).is_some());
    }
    cache.games = games;
    cache.games.extend(cache.emulated.iter().map(|(id, e)| (id.clone(), e.size.bytes)));
    let changed = state.store.lock().is_ok_and(|mut st| st.set_measured_sizes(cache.games.clone()));
    if changed {
        if let Err(e) = cache.save(file) {
            crate::diag::step(&format!("disk sizes not saved: {e}"));
        }
    }
    changed
}

/// Stops measuring (the screen was left, or the user asked). Folders already measured keep their size.
#[tauri::command(async)]
pub fn storage_cancel(app: AppHandle) {
    let was = {
        let mut j = lock(&JOB);
        if j.quiet {
            return;
        }
        let was = j.progress.state != "idle";
        j.run += 1;
        j.progress = idle();
        was
    };
    if was {
        let _ = app.emit(EVENT, idle());
    }
}

// ---- removal -------------------------------------------------------------------------------------------------------------------------

/// Signs that a game's files are going: its folder, Steam's manifest, its program file.
struct Marks {
    root: PathBuf,
    dir: PathBuf,
    files: Vec<PathBuf>,
}

impl Marks {
    fn of(g: &Game) -> Option<Marks> {
        let dir = g.install_dir.clone().filter(|d| !hex_store::is_unc(d))?;
        let root = detached_root(crate::platform::get().os(), &dir).unwrap_or_else(|| "/".into());
        let mut files = Vec::new();
        if g.source == Source::Steam {
            files.extend(dir.parent().and_then(Path::parent).map(|p| p.join(format!("appmanifest_{}.acf", g.native_id()))));
        }
        files.extend(g.exe_hint.as_deref().map(|e| dir.join(e)));
        files.retain(|f| f.is_file());
        Some(Marks { root, dir, files })
    }
    /// An unplugged disk is not a removal.
    fn gone(&self) -> bool {
        self.root.exists() && (!self.dir.exists() || self.files.iter().any(|f| !f.exists()))
    }
}

/// The user said no in the launcher: its question has been over this long and every file is still there.
const SAID_NO: Duration = Duration::from_secs(20);

/// Is the launcher still at it? `asks`: the launcher's question is open (`None`: that cannot be seen here); `since` keeps the time it
/// has been over.
fn at_it(asks: Option<bool>, since: &mut Option<Instant>, now: Instant) -> bool {
    match asks {
        Some(false) => now.duration_since(*since.get_or_insert(now)) < SAID_NO,
        _ => {
            *since = None;
            true
        }
    }
}

/// Waits for the launcher to remove the game (or for the user to say no there), then rescans the library.
fn watch_removal(app: &AppHandle, game: Game) {
    const EVERY: Duration = Duration::from_secs(3);
    const GIVE_UP: Duration = Duration::from_secs(10 * 60);
    static NUMBER: AtomicU64 = AtomicU64::new(1);
    let Some(marks) = Marks::of(&game) else { return };
    let my = NUMBER.fetch_add(1, Ordering::Relaxed);
    lock(&REMOVING).insert(game.id.clone(), (my, true));
    let (app2, id) = (app.clone(), game.id.clone());
    let started = std::thread::Builder::new().name("hex-removal-watch".into()).spawn(move || {
        let end = Instant::now() + GIVE_UP;
        let (mut next_scan, mut over) = (Instant::now(), None);
        while Instant::now() < end {
            std::thread::sleep(EVERY);
            let shown = match lock(&REMOVING).get(&game.id) {
                Some((n, shown)) if *n == my => *shown,
                _ => return,
            };
            if !marks.gone() {
                // the row stops waiting; a launcher that only took its time is still noticed below
                if shown && !at_it(crate::prompts::asks_removal(game.source, &game.id), &mut over, Instant::now()) {
                    if let Some(w) = lock(&REMOVING).get_mut(&game.id).filter(|w| w.0 == my) {
                        w.1 = false;
                    }
                    let _ = app2.emit(EVENT, shown_progress());
                }
                continue;
            }
            if Instant::now() < next_scan {
                continue;
            }
            // the launcher writes its own list last: give it a moment, and look again if it still names the game
            std::thread::sleep(Duration::from_secs(2));
            let _ = tauri::async_runtime::block_on(crate::commands::refresh(app2.clone()));
            let still = app2.state::<AppState>().store.lock().map(|s| s.is_installed(&game.id)).unwrap_or(false);
            if !still {
                break;
            }
            next_scan = Instant::now() + Duration::from_secs(20);
        }
        forget(&game.id, my);
        let _ = app2.emit(EVENT, shown_progress());
    });
    if started.is_err() {
        forget(&id, my);
    }
}

fn forget(id: &str, number: u64) {
    let mut r = lock(&REMOVING);
    if r.get(id).is_some_and(|w| w.0 == number) {
        r.remove(id);
    }
}

/// Hands one game to its launcher for removal; the user has confirmed it in Hex. Returns the way it was done: `direct`, `page`, `setup` (the game's own uninstaller) or `launcher`, or
/// `hex` for an itch.io game Hex installed, which is gone then.
#[tauri::command]
pub async fn storage_remove(app: AppHandle, id: String) -> CmdResult<&'static str> {
    blocking(move || {
        let state = app.state::<AppState>();
        let game = state.store.lock().map_err(|e| e.to_string())?.game(&id).filter(|g| g.is_ready()).ok_or("game is not installed")?;
        if state.launch.is_active(&id) {
            return Err("the game is running".into());
        }
        let own = crate::itch::has(&app, &id);
        let tool = hex_sources::heroic::is_own(game.source, game.native_id());
        let how = if own || tool { "hex" } else { remove_kind(&state.sources, &game, true, &mut HashMap::new()) };
        match how {
            "hex" if tool => crate::downloads::epic_uninstall(&app, game.native_id())?,
            "hex" => crate::itch::uninstall(&app, &id)?,
            "direct" | "page" | "setup" => crate::launchopts::game_uninstall(app.clone(), app.state(), id)?,
            "launcher" => {
                crate::prompts::expect(&app, game.source, Some(&game.id), crate::prompts::watch::Why::Uninstall);
                crate::commands::open_client(&state, game.source)?;
            }
            _ => return Err("this game has no launcher that can remove it".into()),
        }
        crate::diag::note(&format!("removal of {} handed to its launcher ({how})", game.id));
        watch_removal(&app, game);
        Ok(how)
    })
    .await
}

// ---- room for an install -------------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomDrive {
    pub name: String,
    pub free: u64,
}

/// The drive this launcher usually installs to has too little room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Room {
    pub short: RoomDrive,
    /// The drive with the most room among those where the game fits.
    pub fits: Option<RoomDrive>,
}

/// `per_drive`: how many games of this launcher are on each drive. With none yet the roomiest drive is asked.
fn room(drives: &[DriveInfo], per_drive: &[usize], need: u64) -> Option<Room> {
    let out = |d: &DriveInfo| RoomDrive { name: d.name.clone(), free: d.free };
    let usable = || drives.iter().enumerate().filter(|(_, d)| d.ready && d.kind != DriveKind::Network);
    let roomiest = usable().map(|(_, d)| d).max_by_key(|d| d.free)?;
    let usual = usable().filter(|(i, _)| per_drive[*i] > 0).max_by_key(|(i, d)| (per_drive[*i], d.free)).map_or(roomiest, |(_, d)| d);
    (usual.free < need).then(|| Room { short: out(usual), fits: (roomiest.free >= need).then(|| out(roomiest)) })
}

/// Is there room for a game of `need` bytes from this launcher? `None`: yes, or not known.
#[tauri::command]
pub async fn storage_room(app: AppHandle, source: Source, need: u64) -> CmdResult<Option<Room>> {
    blocking(move || {
        let drives = crate::platform::get().system().drives().map_err(|e| e.to_string())?;
        let (games, _) = installed(&app.state::<AppState>())?;
        let mut per_drive = vec![0; drives.len()];
        for dir in games.iter().filter(|g| g.source == source).filter_map(|g| g.install_dir.as_deref()) {
            let id = drive_for(crate::platform::get().os(), &drives, dir).map(|d| &d.id);
            if let Some(i) = drives.iter().position(|d| Some(&d.id) == id) {
                per_drive[i] += 1;
            }
        }
        Ok(room(&drives, &per_drive, need))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drive(name: &str, free: u64, ready: bool) -> DriveInfo {
        let root = format!("{name}\\");
        DriveInfo { id: root.clone(), name: name.into(), label: String::new(), kind: DriveKind::Fixed, ready, total: 1000, free, mounts: vec![root.into()] }
    }

    #[test]
    fn room_is_judged_on_the_launchers_usual_drive() {
        let d = [drive("C:", 50, true), drive("D:", 200, true), drive("E:", 0, false)];
        assert_eq!(room(&d, &[3, 1, 9], 40), None);
        let r = room(&d, &[3, 1, 9], 100).unwrap();
        assert_eq!((r.short.name.as_str(), r.fits.unwrap().name.as_str()), ("C:", "D:"));
        assert_eq!(room(&d, &[0, 0, 0], 100), None, "a new launcher: the roomiest drive decides");
        assert_eq!(room(&d, &[0, 0, 0], 300).unwrap().fits, None);
        assert_eq!(room(&[], &[], 1), None);
    }

    #[test]
    fn a_no_in_the_launcher_ends_the_wait() {
        let t = Instant::now();
        let at = |s| t + Duration::from_secs(s);
        let mut since = None;
        assert!(at_it(Some(true), &mut since, at(0)) && at_it(Some(false), &mut since, at(300)));
        assert!(at_it(Some(false), &mut since, at(319)) && !at_it(Some(false), &mut since, at(320)));
        // it asks again: the clock starts anew
        assert!(at_it(Some(true), &mut since, at(321)) && at_it(Some(false), &mut since, at(330)));
        // where the desktop cannot be seen only the time limit ends it
        assert!(at_it(None, &mut since, at(500)));
    }

    #[test]
    fn a_missing_folder_is_gone_only_when_its_drive_is_here() {
        let tmp = std::env::temp_dir().join(format!("hex-test-storage-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let mut drives = crate::platform::get().system().drives().unwrap();
        let n = drives.len();
        assert!(locate(&mut drives, &tmp).unwrap().1.is_some());
        assert!(locate(&mut drives, &tmp.join("gone")).is_err());
        assert_eq!(drives.len(), n);
        let share = if cfg!(windows) { r"\\nas.invalid\games\x" } else { "/media/nobody/NoSuchDisk/x" };
        let (_, i) = locate(&mut drives, Path::new(share)).unwrap();
        assert!(!drives[i.unwrap()].ready && drives.len() == n + 1);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
