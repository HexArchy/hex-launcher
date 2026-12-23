//! Game saves: where they are, backup, restore, automatic backup after playing. The careful file work is in
//! `hex_store::saves`; this module finds the folders, keeps the choices and answers the UI.
//!
//! Folders come from PCGamingWiki (the same cached page the details screen uses), from Steam's own cloud folder, or from
//! the user. The UI never sends a path: it names a place from the last answer, and the place is looked up again here.
//! Backups live in `<data root>/save-backups`, shared by all profiles, because the saves themselves are.

use crate::extras::Pcgw;
use crate::state::AppState;
use hex_core::{Game, Source};
use hex_store::launch::Matcher;
use hex_store::persist;
use hex_store::procs::{ProcessSource, SystemProcesses};
use hex_store::saves::paths::{is_registry, resolve, Folders};
use hex_store::saves::{measure, no_fault, Env, Guard, Kind, Loc, Outcome, Request, SaveError, SaveStore};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

type CmdResult<T> = Result<T, String>;

const EVENT: &str = "saves-changed";
const KEEP: [u32; 4] = [3, 5, 10, 20];

// ------------------------------------------------------------------ the user's choices

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct GameCfg {
    /// Folders the user picked.
    folders: Vec<PathBuf>,
    /// Found places the user does not want copied.
    excluded: Vec<Loc>,
    /// Back up after playing; None = the switch for all games.
    auto: Option<bool>,
    /// The user agreed to large copies of this game.
    large_ok: bool,
    /// Why the last automatic backup failed.
    last_error: Option<LastError>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct LastError {
    code: String,
    at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Cfg {
    auto_all: bool,
    keep: u32,
    games: BTreeMap<String, GameCfg>,
    /// Played, not backed up yet (Hex was closed meanwhile).
    pending: Vec<String>,
}

impl Default for Cfg {
    fn default() -> Self {
        Cfg { auto_all: false, keep: 5, games: BTreeMap::new(), pending: Vec::new() }
    }
}

fn root() -> PathBuf {
    hex_store::Paths::default_root().join("save-backups")
}

fn store() -> SaveStore {
    SaveStore::new(root())
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

static CFG: Mutex<Option<Cfg>> = Mutex::new(None);

fn load_cfg() -> Cfg {
    persist::read_json_lenient::<Cfg>(&root().join("config.json")).ok().and_then(|(v, _)| v).unwrap_or_default()
}

fn cfg() -> Cfg {
    lock(&CFG).get_or_insert_with(load_cfg).clone()
}

fn edit_cfg(f: impl FnOnce(&mut Cfg)) -> CmdResult<()> {
    let mut g = lock(&CFG);
    let c = g.get_or_insert_with(load_cfg);
    f(c);
    persist::write_json_atomic(&root().join("config.json"), c).map_err(|e| e.to_string())
}

fn edit_game(id: &str, f: impl FnOnce(&mut GameCfg)) -> CmdResult<()> {
    edit_cfg(|c| f(c.games.entry(id.to_string()).or_default()))
}

fn auto_on(c: &Cfg, id: &str) -> bool {
    c.games.get(id).and_then(|g| g.auto).unwrap_or(c.auto_all)
}

// ------------------------------------------------------------------ one operation at a time

/// Which game is being worked on, and how ("backup" or "restore").
static NOW: Mutex<Option<(String, &'static str)>> = Mutex::new(None);

struct Op(AppHandle, String);

impl Op {
    fn begin(app: &AppHandle, id: &str, what: &'static str) -> Option<Op> {
        let mut n = lock(&NOW);
        if n.is_some() {
            return None;
        }
        *n = Some((id.to_string(), what));
        drop(n);
        Some(Op(app.clone(), id.to_string()))
    }
}

impl Drop for Op {
    fn drop(&mut self) {
        *lock(&NOW) = None;
        let _ = self.0.emit(EVENT, serde_json::json!({ "id": self.1 }));
    }
}

/// No game may start while save files are being replaced.
pub fn blocks_play() -> CmdResult<()> {
    match &*lock(&NOW) {
        Some((_, "restore")) => Err("saves are being restored".into()),
        _ => Ok(()),
    }
}

/// On exit: a running restore gets time to end (one that is cut off anyway is undone at the next start).
pub fn wait_for_restore(max: Duration) {
    let end = Instant::now() + max;
    while blocks_play().is_err() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(50));
    }
}

// ------------------------------------------------------------------ finding the folders

struct Ctx {
    game: Game,
    folder: Option<PathBuf>,
    exe: Option<String>,
    steam: Option<PathBuf>,
    appid: Option<u32>,
    folders: Folders,
    guard: Guard,
    /// Windows paths make sense here (Windows itself, or the game's Wine prefix was found).
    windows: bool,
}

/// The `drive_c` of the game's Wine / Proton prefix.
fn prefix(game: &Game, folder: Option<&Path>) -> Option<PathBuf> {
    let dir = folder?;
    if let Some(c) = dir.ancestors().find(|a| a.file_name().is_some_and(|n| n == "drive_c")) {
        return Some(c.to_path_buf());
    }
    if cfg!(windows) || game.source != Source::Steam {
        return None;
    }
    let apps = dir.ancestors().find(|a| a.file_name().is_some_and(|n| n == "steamapps"))?;
    let c = apps.join("compatdata").join(game.native_id()).join("pfx").join("drive_c");
    c.is_dir().then_some(c)
}

/// The one user of a prefix: Proton's `steamuser`, else the first that is not `Public`.
fn prefix_home(c: &Path) -> Option<PathBuf> {
    let users = c.join("users");
    let own = users.join("steamuser");
    if own.is_dir() {
        return Some(own);
    }
    let mut v: Vec<PathBuf> = std::fs::read_dir(users)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && p.file_name().is_some_and(|n| !n.eq_ignore_ascii_case("public")))
        .collect();
    v.sort();
    v.into_iter().next()
}

fn env_dir(k: &str) -> Option<PathBuf> {
    std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from).filter(|p| p.is_absolute())
}

/// Where Windows says a user folder is (OneDrive and the user move Documents), without the network ones.
fn shell_folder(name: &str, home: &Path) -> Vec<PathBuf> {
    use hex_sources::reg::{string, Hive};
    let v = string(Hive::Cu, r"Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders", name).unwrap_or_default();
    let v = match v.get(..13) {
        Some(p) if p.eq_ignore_ascii_case("%USERPROFILE%") => format!("{}{}", home.display(), &v[13..]),
        _ => v,
    };
    let p = PathBuf::from(&v);
    (p.is_absolute() && !v.contains('%') && !hex_store::is_unc(&p)).then_some(p).into_iter().collect()
}

fn context(app: &AppHandle, id: &str) -> CmdResult<Ctx> {
    let state = app.state::<AppState>();
    let (game, custom) = {
        let st = state.store.lock().map_err(|e| e.to_string())?;
        (st.game(id).ok_or("unknown game")?, st.custom_def(id).filter(|d| d.is_exe()).map(|d| PathBuf::from(&d.target)))
    };
    // a game added by hand: the folder of its file, watched by the file's own name (the folder may be a shared one)
    let exe = if game.install_dir.is_none() { custom.as_deref().and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned()) } else { None };
    let folder = game.install_dir.clone().or_else(|| custom.as_deref().and_then(Path::parent).map(Path::to_path_buf));
    let steam = hex_store::steamart::steam_root_from(&state.sources);
    let home = hex_platform::paths::PathEnv::from_process().home.ok_or("no home folder")?;

    let mut f = Folders { user_name: home.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), ..Default::default() };
    let mut shared = vec![home.clone()];
    let pfx = prefix(&game, folder.as_deref());
    if let Some(c) = &pfx {
        if let Some(h) = prefix_home(c) {
            f.user_name = h.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            f.add_profile(&h, vec![h.join("My Documents")], vec![], vec![], vec![]);
        }
        f.add("%PROGRAMDATA%", [c.join("ProgramData")]);
        f.add(r"%PUBLIC%\Documents", [c.join("users/Public/Documents")]);
        f.add("%PUBLIC%", [c.join("users/Public")]);
        shared.push(c.clone());
    } else if cfg!(windows) {
        f.add_profile(
            &home,
            shell_folder("Personal", &home),
            shell_folder("{4C5C32FF-BB9D-43B0-B5B4-2D72E54EAAA4}", &home),
            env_dir("APPDATA").into_iter().collect(),
            env_dir("LOCALAPPDATA").into_iter().collect(),
        );
        f.add("%PROGRAMDATA%", env_dir("ProgramData"));
        f.add(r"%PUBLIC%\Documents", env_dir("PUBLIC").map(|p| p.join("Documents")));
        f.add("%PUBLIC%", env_dir("PUBLIC"));
        let uplay = hex_sources::reg::string(hex_sources::reg::Hive::Lm, r"SOFTWARE\WOW6432Node\Ubisoft\Launcher", "InstallDir").map(PathBuf::from);
        if let Some(u) = uplay {
            shared.push(u.join("savegames"));
            f.add("<ubisoftconnect>", [u.clone()]);
            f.add("<uplay>", [u]);
        }
    }
    if cfg!(target_os = "linux") {
        f.add("<linuxhome>", [home.clone()]);
        f.add("<xdgdatahome>", [env_dir("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local/share"))]);
        f.add("<xdgconfighome>", [env_dir("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config"))]);
    } else if cfg!(target_os = "macos") {
        f.add("<osxhome>", [home.clone()]);
        shared.extend(["Library/Application Support", "Library/Preferences", "Library/Containers"].map(|d| home.join(d)));
    }
    if let Some(s) = &steam {
        f.add("<Steam folder>", [s.clone()]);
        shared.push(s.join("userdata"));
        if let Some(u) = crate::steamswitch::active_steam_id(app) {
            f.user_ids.extend(hex_accounts::steamswitch::account_id(&u).map(|n| n.to_string()));
            f.user_ids.push(u);
        }
    }
    if let Some(d) = &folder {
        f.add("<game folder>", [d.clone()]);
        shared.extend(d.parent().map(Path::to_path_buf));
    }
    shared.extend(f.all().cloned());
    for d in shared.clone() {
        shared.push(d.join("My Games"));
        shared.push(d.join("Packages"));
    }
    shared.extend(["Desktop", "Downloads", "Pictures", "Music", "Videos"].map(|d| home.join(d)));
    shared.extend(["OneDrive", "OneDriveConsumer", "OneDriveCommercial", "ProgramFiles", "ProgramFiles(x86)"].iter().filter_map(|k| env_dir(k)));
    let mut forbidden = vec![hex_store::Paths::default_root()];
    forbidden.extend(env_dir("SystemRoot"));
    let guard = Guard { shared, programs: folder.iter().cloned().collect(), forbidden };
    Ok(Ctx { appid: crate::details::details_appid(app, id), windows: cfg!(windows) || pfx.is_some(), game, folder, exe, steam, folders: f, guard })
}

/// Does a wiki row (its "system" column) speak about this copy of the game?
fn row_fits(os: &str, c: &Ctx) -> bool {
    match os {
        "windows" | "microsoft windows" => c.windows,
        "linux" => cfg!(target_os = "linux"),
        "os x" | "macos" | "mac os" => cfg!(target_os = "macos"),
        "steam" => c.game.source == Source::Steam,
        "epic games launcher" | "epic games store" => c.game.source == Source::Epic,
        "gog.com" => c.game.source == Source::Gog,
        "ubisoft connect" | "uplay" => c.game.source == Source::Ubisoft,
        "ea app" | "ea desktop" | "origin" => c.game.source == Source::Ea,
        "battle.net" => c.game.source == Source::BattleNet,
        _ => false,
    }
}

struct Place {
    loc: Loc,
    /// "wiki", "steam" or "user".
    by: &'static str,
    excluded: bool,
}

#[derive(Default)]
struct Finds {
    places: Vec<Place>,
    /// The wiki also names registry keys.
    registry: bool,
    /// Where the wiki expects them, for "nothing there yet".
    expected: Option<String>,
    wiki: Option<Pcgw>,
}

fn find(app: &AppHandle, c: &Ctx, g: &GameCfg) -> Finds {
    let mut out = Finds { wiki: c.appid.and_then(|a| crate::extras::pcgw_for(app, a)), ..Default::default() };
    let mut add = |loc: Loc, by: &'static str| {
        let Ok(loc) = c.guard.check(&loc) else { return };
        if !out.places.iter().any(|p| p.loc.same(&loc)) {
            let excluded = by != "user" && g.excluded.iter().any(|e| e.same(&loc));
            out.places.push(Place { loc, by, excluded });
        }
    };
    if let Some(w) = &out.wiki {
        // an entry cached by an older version has only the short list
        let rows: Vec<(&str, &str)> = if w.save_rows.is_empty() {
            w.saves.iter().map(|p| ("windows", p.as_str())).collect()
        } else {
            w.save_rows.iter().map(|r| (r.os.as_str(), r.path.as_str())).collect()
        };
        for (_, path) in rows.into_iter().filter(|(os, _)| row_fits(os, c)) {
            if is_registry(path) {
                out.registry = true;
                continue;
            }
            out.expected.get_or_insert_with(|| path.to_string());
            for l in resolve(path, &c.folders) {
                add(l, "wiki");
            }
        }
    }
    if let (Source::Steam, Some(a), true) = (c.game.source, c.appid, out.places.is_empty()) {
        let mut add = |loc: Loc| {
            if let Ok(loc) = c.guard.check(&loc) {
                let excluded = g.excluded.iter().any(|e| e.same(&loc));
                out.places.push(Place { loc, by: "steam", excluded });
            }
        };
        for l in resolve(&format!(r"<Steam folder>\userdata\<user id>\{a}\remote\"), &c.folders) {
            add(l);
        }
    }
    for d in &g.folders {
        if let Ok(loc) = c.guard.check(&Loc::folder(d)) {
            if !out.places.iter().any(|p| p.loc.same(&loc)) {
                out.places.push(Place { loc, by: "user", excluded: false });
            }
        }
    }
    out
}

fn key_of(l: &Loc) -> String {
    match &l.files {
        Some(f) => l.dir.join(f).to_string_lossy().into_owned(),
        None => l.dir.to_string_lossy().into_owned(),
    }
}

fn wanted(f: &Finds) -> Vec<Loc> {
    f.places.iter().filter(|p| !p.excluded).map(|p| p.loc.clone()).collect()
}

/// The game, or any game Hex follows, is running. Process list only, no handles.
fn running(app: &AppHandle, c: &Ctx) -> bool {
    if app.state::<AppState>().launch.any_active() {
        return true;
    }
    if c.game.source == Source::Steam && c.appid.is_some_and(|a| crate::steamswitch::steam_running_app(app) == a) {
        return true;
    }
    let m = Matcher::new(c.folder.as_deref(), c.exe.as_deref());
    m.can_track() && SystemProcesses.snapshot().iter().any(|p| m.matches(p))
}

fn free(p: &Path) -> Option<u64> {
    crate::platform::get().system().free_bytes(p).ok()
}

// ------------------------------------------------------------------ answers for the UI

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PlaceView {
    key: String,
    by: &'static str,
    excluded: bool,
    bytes: u64,
    files: usize,
    /// Why it cannot be read now.
    error: Option<&'static str>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct BackupView {
    id: String,
    at: i64,
    kind: Kind,
    bytes: u64,
    files: usize,
}

#[derive(Debug, Serialize)]
struct CloudView {
    name: &'static str,
    /// False: the store has a cloud, but whether this game uses it is not known.
    sure: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavesInfo {
    places: Vec<PlaceView>,
    expected: Option<String>,
    registry: bool,
    backups: Vec<BackupView>,
    auto: bool,
    auto_all: bool,
    keep: u32,
    cloud: Option<CloudView>,
    running: bool,
    last_error: Option<LastError>,
    /// "backup" or "restore" while this game is worked on.
    busy: Option<&'static str>,
    /// An earlier restore was cut off and could not be undone yet.
    interrupted: bool,
}

/// A store's cloud that may put its own copy back over a restored one.
fn cloud(c: &Ctx, w: Option<&Pcgw>) -> Option<CloudView> {
    let name = match c.game.source {
        Source::Steam => "Steam",
        Source::Epic => "Epic",
        Source::Gog => "GOG Galaxy",
        Source::Ubisoft => "Ubisoft Connect",
        Source::Ea => "EA app",
        _ => return None,
    };
    // Steam keeps this file for every game whose saves it syncs
    let synced = c.game.source == Source::Steam
        && c.steam.as_deref().zip(c.appid).is_some_and(|(s, a)| {
            std::fs::read_dir(s.join("userdata")).into_iter().flatten().flatten().any(|u| u.path().join(a.to_string()).join("remotecache.vdf").is_file())
        });
    match w.and_then(|w| w.cloud.as_ref()) {
        _ if synced => Some(CloudView { name, sure: true }),
        Some(list) => list.iter().any(|n| n == name).then_some(CloudView { name, sure: true }),
        None => Some(CloudView { name, sure: false }),
    }
}

fn info_blocking(app: &AppHandle, id: &str) -> CmdResult<SavesInfo> {
    let ctx = context(app, id)?;
    let s = store();
    let busy = lock(&NOW).as_ref().filter(|(g, _)| g == id).map(|(_, w)| *w);
    let run = running(app, &ctx);
    if s.interrupted(id) && !run {
        if let Some(_op) = Op::begin(app, id, "restore") {
            recover(app, &s, id, &ctx);
        }
    }
    let c = cfg();
    let g = c.games.get(id).cloned().unwrap_or_default();
    let f = find(app, &ctx, &g);
    let places = f
        .places
        .iter()
        .map(|p| {
            let m = measure(&p.loc);
            let size = m.as_ref().copied().unwrap_or_default();
            PlaceView { key: key_of(&p.loc), by: p.by, excluded: p.excluded, bytes: size.bytes, files: size.files, error: m.err().map(|e| e.code()) }
        })
        .collect();
    let backups = s.backups(id).into_iter().map(|m| BackupView { id: m.id, at: m.created_at, kind: m.kind, bytes: m.bytes, files: m.files.len() }).collect();
    Ok(SavesInfo {
        places,
        expected: f.expected.clone(),
        registry: f.registry,
        backups,
        auto: auto_on(&c, id),
        auto_all: c.auto_all,
        keep: c.keep,
        cloud: cloud(&ctx, f.wiki.as_ref()),
        running: run,
        last_error: g.last_error,
        busy,
        interrupted: s.interrupted(id),
    })
}

fn recover(app: &AppHandle, s: &SaveStore, id: &str, c: &Ctx) {
    let r = s.recover(id, &c.guard, &Env { free: &free, may_write: &|| !running(app, c), fault: &no_fault });
    crate::diag::step(&format!("saves {id}: interrupted restore {}", r.map_or_else(|e| format!("not undone: {}", e.code()), |()| "undone".into())));
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> CmdResult<T> + Send + 'static) -> CmdResult<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

/// Errors reach the UI as their code; the text goes to the log without the path.
fn code(id: &str, what: &str, e: &SaveError) -> String {
    crate::diag::note(&format!("saves {id}: {what} failed: {}", e.code()));
    e.code().to_string()
}

#[tauri::command]
pub async fn saves_info(app: AppHandle, id: String) -> CmdResult<SavesInfo> {
    blocking(move || info_blocking(&app, &id)).await
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupResult {
    /// "done", "unchanged" or "large" (ask, then call again with `allow_large`).
    status: &'static str,
    bytes: u64,
    files: usize,
}

fn backup_now(app: &AppHandle, id: &str, kind: Kind, allow_large: bool) -> Result<BackupResult, SaveError> {
    let ctx = context(app, id).map_err(SaveError::Io)?;
    let c = cfg();
    let g = c.games.get(id).cloned().unwrap_or_default();
    let locs = wanted(&find(app, &ctx, &g));
    let req = Request { game_id: id, title: &ctx.game.title, kind, locs: &locs, keep: c.keep as usize, allow_large: allow_large || g.large_ok };
    match store().backup(&req, &ctx.guard, &Env { free: &free, may_write: &|| !running(app, &ctx), fault: &no_fault }) {
        Ok(Outcome::Done(m)) => {
            crate::diag::note(&format!("saves {id}: {} files backed up", m.files.len()));
            Ok(BackupResult { status: "done", bytes: m.bytes, files: m.files.len() })
        }
        Ok(Outcome::Unchanged(_)) => Ok(BackupResult { status: "unchanged", bytes: 0, files: 0 }),
        Err(SaveError::Large { bytes, files }) if kind == Kind::Manual => Ok(BackupResult { status: "large", bytes, files }),
        Err(e) => Err(e),
    }
}

#[tauri::command]
pub async fn saves_backup(app: AppHandle, id: String, allow_large: bool) -> CmdResult<BackupResult> {
    blocking(move || {
        let _op = Op::begin(&app, &id, "backup").ok_or("busy")?;
        if allow_large {
            edit_game(&id, |g| g.large_ok = true)?;
        }
        let r = backup_now(&app, &id, Kind::Manual, allow_large).map_err(|e| code(&id, "backup", &e))?;
        if r.status != "large" {
            edit_game(&id, |g| g.last_error = None)?;
        }
        Ok(r)
    })
    .await
}

/// True when the saves that were there are kept as a safety copy (false: there were none).
#[tauri::command]
pub async fn saves_restore(app: AppHandle, id: String, backup: String) -> CmdResult<bool> {
    blocking(move || {
        let _op = Op::begin(&app, &id, "restore").ok_or("busy")?;
        let ctx = context(&app, &id)?;
        let env = Env { free: &free, may_write: &|| !running(&app, &ctx), fault: &no_fault };
        let r = store().restore(&id, &backup, &ctx.guard, &env).map_err(|e| code(&id, "restore", &e))?;
        crate::diag::note(&format!("saves {id}: restored {backup}"));
        Ok(r.is_some())
    })
    .await
}

#[tauri::command]
pub async fn saves_delete(app: AppHandle, id: String, backup: String) -> CmdResult<()> {
    blocking(move || {
        let _op = Op::begin(&app, &id, "backup").ok_or("busy")?;
        store().delete(&id, &backup).map_err(|e| code(&id, "delete", &e))
    })
    .await
}

/// `auto`: this game's switch. `auto_all` and `keep`: for all games. None leaves a value as it is.
#[tauri::command]
pub async fn saves_set(id: Option<String>, auto: Option<bool>, auto_all: Option<bool>, keep: Option<u32>) -> CmdResult<()> {
    if keep.is_some_and(|k| !KEEP.contains(&k)) {
        return Err("bad number".into());
    }
    blocking(move || {
        edit_cfg(|c| {
            if let (Some(id), Some(a)) = (id, auto) {
                c.games.entry(id).or_default().auto = Some(a);
            }
            if let Some(a) = auto_all {
                c.auto_all = a;
            }
            if let Some(k) = keep {
                c.keep = k;
            }
        })
    })
    .await
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavesSettings {
    auto_all: bool,
}

#[tauri::command]
pub async fn saves_settings() -> CmdResult<SavesSettings> {
    blocking(|| Ok(SavesSettings { auto_all: cfg().auto_all })).await
}

/// `what`: "exclude", "include", "remove" (a folder the user added) or "open".
#[tauri::command]
pub async fn saves_place(app: AppHandle, id: String, key: String, what: String) -> CmdResult<()> {
    blocking(move || {
        let ctx = context(&app, &id)?;
        let f = find(&app, &ctx, &cfg().games.get(&id).cloned().unwrap_or_default());
        let p = f.places.iter().find(|p| key_of(&p.loc) == key).ok_or("unknown place")?;
        match what.as_str() {
            "open" => crate::platform::get().launcher().open_path(&p.loc.dir).map_err(|e| e.to_string()),
            "exclude" => edit_game(&id, |g| g.excluded.push(p.loc.clone())),
            "include" => edit_game(&id, |g| g.excluded.retain(|e| !e.same(&p.loc))),
            "remove" => edit_game(&id, |g| g.folders.retain(|d| !Loc::folder(d).same(&p.loc))),
            _ => Err("unknown action".into()),
        }
    })
    .await
}

/// Opens the folder with this game's backups in the file manager.
#[tauri::command]
pub async fn saves_open_backups(id: String) -> CmdResult<()> {
    blocking(move || {
        let d = store().game_dir(&id);
        let d = if d.is_dir() { d } else { return Err("no backups".into()) };
        crate::platform::get().launcher().open_path(&d).map_err(|e| e.to_string())
    })
    .await
}

/// The system's folder dialog. False: cancelled. An unusable folder is an error code.
#[tauri::command]
pub async fn saves_pick_folder(app: AppHandle, id: String, title: String) -> CmdResult<bool> {
    #[cfg(windows)]
    let hwnd = app.get_webview_window("main").and_then(|w| w.hwnd().ok()).map_or(0, |h| h.0 as isize);
    #[cfg(not(windows))]
    let hwnd = 0isize;
    blocking(move || {
        let Some(dir) = pick_folder(hwnd, &title) else { return Ok(false) };
        let ctx = context(&app, &id)?;
        let loc = ctx.guard.check(&Loc::folder(dir)).map_err(|e| e.code().to_string())?;
        measure(&loc).map_err(|e| e.code().to_string())?;
        edit_game(&id, |g| {
            g.excluded.retain(|e| !e.same(&loc));
            if !g.folders.contains(&loc.dir) {
                g.folders.push(loc.dir.clone());
            }
        })?;
        Ok(true)
    })
    .await
}

#[cfg(windows)]
#[allow(unsafe_code, reason = "Win32 folder dialog")]
fn pick_folder(hwnd: isize, title: &str) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::System::Ole::{OleInitialize, OleUninitialize};
    use windows_sys::Win32::UI::Shell::{
        SHBrowseForFolderW, SHGetPathFromIDListW, BIF_NEWDIALOGSTYLE, BIF_NONEWFOLDERBUTTON, BIF_RETURNONLYFSDIRS, BROWSEINFOW,
    };
    let t: Vec<u16> = title.replace('\0', " ").encode_utf16().chain([0]).collect();
    let mut name = [0u16; 260];
    let mut path = [0u16; 260];
    // SAFETY: BROWSEINFOW is plain data (all-zero is valid); `t` and both buffers (MAX_PATH, as the API asks) outlive the calls;
    // the returned list is freed once; OLE is initialised on this thread and released only when that succeeded.
    let ok = unsafe {
        let ole = OleInitialize(std::ptr::null()) >= 0;
        let mut b: BROWSEINFOW = std::mem::zeroed();
        b.hwndOwner = hwnd as _;
        b.pszDisplayName = name.as_mut_ptr();
        b.lpszTitle = t.as_ptr();
        b.ulFlags = BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE | BIF_NONEWFOLDERBUTTON;
        let list = SHBrowseForFolderW(&b);
        let ok = !list.is_null() && SHGetPathFromIDListW(list, path.as_mut_ptr()) != 0;
        CoTaskMemFree(list.cast());
        if ole {
            OleUninitialize();
        }
        ok
    };
    let n = path.iter().position(|c| *c == 0).unwrap_or(0);
    (ok && n > 0).then(|| PathBuf::from(std::ffi::OsString::from_wide(&path[..n])))
}

/// macOS: AppleScript's `choose folder`. The title is an argument, never script source.
#[cfg(target_os = "macos")]
fn pick_folder(_: isize, title: &str) -> Option<PathBuf> {
    let script = ["-e", "on run argv", "-e", "return POSIX path of (choose folder with prompt (item 1 of argv))", "-e", "end run"];
    picked(std::process::Command::new("/usr/bin/osascript").args(script).arg(title.replace('\0', " ")))
}

/// Linux: the desktop's own dialog helper, GNOME's or KDE's.
#[cfg(not(any(windows, target_os = "macos")))]
fn pick_folder(_: isize, title: &str) -> Option<PathBuf> {
    let title = title.replace('\0', " ");
    let has = |p: &str| Path::new(p).is_file();
    if has("/usr/bin/zenity") {
        return picked(std::process::Command::new("/usr/bin/zenity").args(["--file-selection", "--directory"]).arg(format!("--title={title}")));
    }
    has("/usr/bin/kdialog").then(|| picked(std::process::Command::new("/usr/bin/kdialog").args(["--title", &title, "--getexistingdirectory"]))).flatten()
}

#[cfg(not(windows))]
fn picked(c: &mut std::process::Command) -> Option<PathBuf> {
    let out = c.output().ok().filter(|o| o.status.success())?;
    let s = String::from_utf8(out.stdout).ok()?;
    let s = s.trim_end_matches(['\n', '\r']);
    (!s.is_empty()).then(|| PathBuf::from(s))
}

// ------------------------------------------------------------------ after playing

/// A play session ended. The wish is written down first: Hex may be closing right now.
pub fn on_session_end(app: &AppHandle, id: &str) {
    if !auto_on(&cfg(), id) {
        return;
    }
    let _ = edit_cfg(|c| {
        if !c.pending.iter().any(|p| p == id) {
            c.pending.push(id.to_string());
        }
    });
    let (app, id) = (app.clone(), id.to_string());
    std::thread::spawn(move || {
        // the game's last writes and the store's cloud upload
        std::thread::sleep(Duration::from_secs(10));
        auto_backup(&app, &id);
    });
}

fn auto_backup(app: &AppHandle, id: &str) {
    let mut last = None;
    for n in 0..4 {
        if n > 0 {
            std::thread::sleep(Duration::from_secs(30));
        }
        if app.state::<AppState>().launch.is_active(id) {
            return; // played again: the end of that session comes back here
        }
        let Some(op) = Op::begin(app, id, "backup") else { continue };
        let r = backup_now(app, id, Kind::Auto, false);
        drop(op);
        match r {
            Ok(_) => {
                last = None;
                break;
            }
            Err(e) => {
                last = Some(e.code());
                if !matches!(e, SaveError::Locked(_) | SaveError::Changed(_) | SaveError::Running) {
                    break;
                }
            }
        }
    }
    // no saves found is not news: the screen says so itself
    let last = last.filter(|c| *c != "empty");
    if let Some(c) = last {
        crate::diag::note(&format!("saves {id}: automatic backup failed: {c}"));
    }
    let _ = edit_cfg(|c| {
        c.pending.retain(|p| p != id);
        if last.is_some() || c.games.contains_key(id) {
            c.games.entry(id.to_string()).or_default().last_error = last.map(|code| LastError { code: code.into(), at: hex_store::now_unix() });
        }
    });
    let _ = app.emit(EVENT, serde_json::json!({ "id": id }));
}

/// At start: undo a restore that was cut off, then the backups the last run had no time for.
pub fn start(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        if !root().is_dir() {
            return;
        }
        let s = store();
        for id in s.interrupted_games() {
            if let (Ok(ctx), Some(_op)) = (context(&app, &id), Op::begin(&app, &id, "restore")) {
                recover(&app, &s, &id, &ctx);
            }
        }
        std::thread::sleep(Duration::from_secs(15));
        for id in cfg().pending {
            auto_backup(&app, &id);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_games_own_switch_wins_over_the_one_for_all() {
        let mut c = Cfg { auto_all: true, ..Default::default() };
        assert!(auto_on(&c, "steam:1"));
        c.games.insert("steam:1".into(), GameCfg { auto: Some(false), ..Default::default() });
        assert!(!auto_on(&c, "steam:1") && auto_on(&c, "steam:2"));
        assert!(!auto_on(&Cfg::default(), "steam:2"), "off until asked for");
    }
}
