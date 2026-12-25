//! Game saves: where they are, backup, restore, automatic backup after playing. The careful file work is in
//! `hex_store::saves`; this module finds the folders, keeps the choices and answers the UI.
//!
//! Folders come from PCGamingWiki (the same cached page the details screen uses), from the store (`named`), from Steam's own cloud
//! folder, or from the user. The UI never sends a path: it names a place from the last answer, and the place is looked up again here.
//! Backups live in `<data root>/save-backups`, shared by all profiles, because the saves themselves are.

use crate::extras::Pcgw;
use crate::state::AppState;
use hex_core::{Game, Source};
use hex_platform::drives::{key_within, path_key};
use hex_platform::{prefixes, Os};
use hex_store::launch::Matcher;
use hex_store::persist;
use hex_store::procs::{ProcessSource, SystemProcesses};
use hex_store::saves::paths::{is_registry, resolve, Folders};
use hex_store::saves::{measure, no_fault, Env, Guard, Kind, Loc, Outcome, Request, SaveError, SaveStore};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

mod named;
mod sealed;
pub mod travel;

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

/// The choices, on disk and in memory. All profiles share them.
struct Book {
    file: PathBuf,
    cfg: Mutex<Option<Cfg>>,
}

static BOOK: LazyLock<Book> = LazyLock::new(|| Book::new(&root()));

impl Book {
    fn new(root: &Path) -> Book {
        Book { file: root.join("config.json"), cfg: Mutex::new(None) }
    }

    fn load(&self) -> Cfg {
        persist::read_json_lenient::<Cfg>(&self.file).ok().and_then(|(v, _)| v).unwrap_or_default()
    }

    fn cfg(&self) -> Cfg {
        lock(&self.cfg).get_or_insert_with(|| self.load()).clone()
    }

    fn edit(&self, f: impl FnOnce(&mut Cfg)) -> CmdResult<()> {
        let mut g = lock(&self.cfg);
        let c = g.get_or_insert_with(|| self.load());
        f(c);
        persist::write_json_atomic(&self.file, c).map_err(|e| e.to_string())
    }
}

fn cfg() -> Cfg {
    BOOK.cfg()
}

fn edit_cfg(f: impl FnOnce(&mut Cfg)) -> CmdResult<()> {
    BOOK.edit(f)
}

fn edit_game(id: &str, f: impl FnOnce(&mut GameCfg)) -> CmdResult<()> {
    edit_cfg(|c| f(c.games.entry(id.to_string()).or_default()))
}

fn auto_on(c: &Cfg, id: &str) -> bool {
    // the save folders are those of the PC game with that title; an emulator keeps its own
    if id.starts_with("emulators:") {
        return false;
    }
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

/// A copy or a restore runs now.
pub fn working() -> bool {
    lock(&NOW).is_some()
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
    /// Nothing about this game may be asked for on the network.
    quiet: bool,
}

/// For the page: only a game this profile shows now.
fn context(app: &AppHandle, id: &str) -> CmdResult<Ctx> {
    context_of(app, id, false)
}

/// The game and whether nothing about it may be asked for on the network. `after`: nobody asked, the game was played. Then it does not
/// matter whether Hex shows it now, and for a hidden game nothing is sent.
fn game_of(st: &hex_store::Store, id: &str, after: bool) -> Option<(Game, bool)> {
    let game = if after { st.any_game(id) } else { st.game(id) }?;
    let quiet = after && (game.hidden || st.is_veiled(id));
    Some((game, quiet))
}

fn context_of(app: &AppHandle, id: &str, after: bool) -> CmdResult<Ctx> {
    let state = app.state::<AppState>();
    let (game, quiet, custom) = {
        let st = state.store.lock().map_err(|e| e.to_string())?;
        let (game, quiet) = game_of(&st, id, after).ok_or("unknown game")?;
        (game, quiet, st.custom_def(id).filter(|d| d.is_exe()).map(|d| PathBuf::from(&d.target)))
    };
    // a game added by hand: the folder of its file, watched by the file's own name (the folder may be a shared one)
    let exe = if game.install_dir.is_none() { custom.as_deref().and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned()) } else { None };
    let folder = game.install_dir.clone().or_else(|| custom.as_deref().and_then(Path::parent).map(Path::to_path_buf));
    let steam = hex_store::steamart::steam_root_from(&state.sources);
    let os = Os::current();
    let known = crate::platform::get().folders().known();
    let home = known.home.clone().ok_or("no home folder")?;
    let app_id = (game.source == Source::Steam).then(|| game.native_id());
    let find = |d: &PathBuf| prefixes::find(os, &home, known.config.as_deref(), &prefixes::Query { dir: d, steam_app: app_id, id: game.native_id() });
    let pfx = folder.as_ref().map(find).unwrap_or_default();
    let sandbox = steam.as_deref().filter(|_| game.source == Source::Steam).and_then(prefixes::sandbox_home);
    let mut f = Folders::of_system(os, &known, &pfx, sandbox.as_deref());
    let mut shared = known.shared();
    shared.extend(pfx.iter().cloned());
    // Windows only: the registry is empty elsewhere
    let uplay = hex_sources::reg::string(hex_sources::reg::Hive::Lm, r"SOFTWARE\WOW6432Node\Ubisoft\Launcher", "InstallDir").map(PathBuf::from);
    if let Some(u) = uplay.filter(|_| pfx.is_empty()) {
        shared.push(u.join("savegames"));
        f.add("<ubisoftconnect>", [u.clone()]);
        f.add("<uplay>", [u]);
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
    let mut forbidden = vec![hex_store::Paths::default_root()];
    forbidden.extend(known.system.iter().cloned());
    let guard = Guard { shared, programs: folder.iter().cloned().collect(), forbidden };
    let appid = if quiet { crate::details::known_appid(app, id) } else { crate::details::details_appid(app, id) };
    Ok(Ctx { appid, quiet, windows: os == Os::Windows || !pfx.is_empty(), game, folder, exe, steam, folders: f, guard })
}

/// Does a wiki row (its "system" column) speak about this copy of the game?
fn row_fits(os: &str, c: &Ctx) -> bool {
    match os {
        "windows" | "microsoft windows" => c.windows,
        "linux" => Os::current() == Os::Linux,
        "os x" | "macos" | "mac os" => Os::current() == Os::Macos,
        "steam" => c.game.source == Source::Steam,
        "epic games launcher" | "epic games store" => c.game.source == Source::Epic,
        "gog.com" => c.game.source == Source::Gog,
        "ubisoft connect" | "uplay" => c.game.source == Source::Ubisoft,
        "ea app" | "ea desktop" | "origin" => c.game.source == Source::Ea,
        "battle.net" => c.game.source == Source::BattleNet,
        "microsoft store" => c.game.source == Source::Xbox,
        _ => false,
    }
}

struct Place {
    loc: Loc,
    /// "wiki", "gog", "epic", "steam" or "user".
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
    /// The store's own word about its cloud.
    cloud: Option<bool>,
    /// The wiki names Xbox's own save store, which is left alone.
    managed: bool,
}

/// `ask` false: neither the wiki nor the store is asked, only what is known already counts.
fn find(app: &AppHandle, c: &Ctx, g: &GameCfg, ask: bool) -> Finds {
    let wiki = c.appid.and_then(|a| if ask { crate::extras::pcgw_for(app, a) } else { crate::extras::pcgw_cached(app, a) });
    gather(c, g, wiki, &named::said(app, c, ask))
}

fn gather(c: &Ctx, g: &GameCfg, wiki: Option<Pcgw>, said: &named::Said) -> Finds {
    let mut out = Finds { wiki, cloud: said.cloud, ..Default::default() };
    let add = |places: &mut Vec<Place>, loc: Loc, by: &'static str| {
        let Some(loc) = usable(c, &loc) else { return };
        if !places.iter().any(|p| p.loc.same(&loc)) {
            let excluded = by != "user" && g.excluded.iter().any(|e| e.same(&loc));
            places.push(Place { loc, by, excluded });
        }
    };
    if let Some(w) = &out.wiki {
        // an entry cached by an older version has only the short list
        let rows: Vec<(&str, &str)> = if w.save_rows.is_empty() {
            w.saves.iter().map(|p| ("windows", p.as_str())).collect()
        } else {
            w.save_rows.iter().map(|r| (r.os.as_str(), r.path.as_str())).collect()
        };
        // "Windows" is then the copy of the other stores
        let packaged = c.game.source == Source::Xbox && rows.iter().any(|(os, _)| *os == "microsoft store");
        for (_, path) in rows.into_iter().filter(|(os, _)| row_fits(os, c) && !(packaged && os.ends_with("windows"))) {
            if is_registry(path) {
                out.registry = true;
                continue;
            }
            if named::is_xbox_store(path) {
                out.managed = true;
                continue;
            }
            out.expected.get_or_insert_with(|| path.to_string());
            for l in resolve(path, &c.folders) {
                add(&mut out.places, l, "wiki");
            }
        }
    }
    // by the same spelling as the places: a link or a short name (C:\Users\RUNNER~1) is the same folder
    let own: Vec<PathBuf> = g.folders.iter().map(|d| usable(c, &Loc::folder(d)).map_or_else(|| d.clone(), |l| l.dir)).collect();
    for n in &said.places {
        if n.expected {
            out.expected.get_or_insert_with(|| n.path.clone());
        }
        for l in resolve(&n.path, &c.folders).into_iter().filter_map(|l| usable(c, &l)) {
            // what the wiki or the user named stays as exact as it is: "Game\Saves" does not become all of "Game" with its settings, nor
            // does a folder that was switched off come back as a part of another
            let known = out.places.iter().filter(|p| p.by == "wiki").map(|p| &p.loc.dir).chain(&own);
            if !known.into_iter().any(|d| nested(d, &l.dir)) {
                add(&mut out.places, l, n.by);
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
        if let Some(loc) = usable(c, &Loc::folder(d)) {
            if !out.places.iter().any(|p| p.loc.same(&loc)) {
                out.places.push(Place { loc, by: "user", excluded: false });
            }
        }
    }
    out
}

/// Past the guard, and neither in Xbox's own save store nor around it.
fn usable(c: &Ctx, l: &Loc) -> Option<Loc> {
    c.guard.check(l).ok().filter(|l| !named::is_xbox_store(&l.dir.to_string_lossy()) && !(l.files.is_none() && named::holds_xbox_store(&l.dir)))
}

/// One is the other, or lies inside it.
fn nested(a: &Path, b: &Path) -> bool {
    let (a, b) = (path_key(Os::current(), a), path_key(Os::current(), b));
    key_within(&a, &b) || key_within(&b, &a)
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
    app.state::<AppState>().launch.any_active() || running_itself(app, c)
}

/// This game runs, started by Hex or not.
fn running_itself(app: &AppHandle, c: &Ctx) -> bool {
    if app.state::<AppState>().launch.is_active(&c.game.id) {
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
    /// Xbox keeps them in the game's package: nothing to copy.
    by_store: bool,
    backups: Vec<BackupView>,
    /// This game's own answer; nothing: as for all games.
    auto_own: Option<bool>,
    auto_all: bool,
    keep: u32,
    cloud: Option<CloudView>,
    running: bool,
    last_error: Option<LastError>,
    /// "backup" or "restore" while this game is worked on.
    busy: Option<&'static str>,
    /// An earlier restore was cut off and could not be undone yet.
    interrupted: bool,
    /// Going on on another PC; nothing while the library is not synced.
    travel: Option<travel::TravelView>,
}

/// A store's cloud that may put its own copy back over a restored one. `said`: the store's own word. A "no" does not outweigh a wiki that
/// names the cloud: GOG says "no" for every number it does not know, and of the two mistakes a warning too many loses nothing.
fn cloud(c: &Ctx, w: Option<&Pcgw>, galaxy: bool, said: Option<bool>) -> Option<CloudView> {
    let name = match c.game.source {
        Source::Steam => "Steam",
        Source::Epic => "Epic",
        // Galaxy syncs only what it starts
        Source::Gog if galaxy => "GOG Galaxy",
        Source::Ubisoft => "Ubisoft Connect",
        Source::Ea => "EA app",
        Source::Xbox => "Xbox",
        _ => return None,
    };
    // Steam keeps this file for every game whose saves it syncs
    let synced = c.game.source == Source::Steam
        && c.steam.as_deref().zip(c.appid).is_some_and(|(s, a)| {
            std::fs::read_dir(s.join("userdata")).into_iter().flatten().flatten().any(|u| u.path().join(a.to_string()).join("remotecache.vdf").is_file())
        });
    match w.and_then(|w| w.cloud.as_ref()) {
        _ if synced || said == Some(true) => Some(CloudView { name, sure: true }),
        Some(list) => list.iter().any(|n| n == name).then_some(CloudView { name, sure: true }),
        None if said == Some(false) => None,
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
    let f = find(app, &ctx, &g, true);
    let galaxy = app.state::<AppState>().store.lock().is_ok_and(|s| s.settings().gog_galaxy);
    let places = f
        .places
        .iter()
        .map(|p| {
            let m = measure(&p.loc);
            let size = m.as_ref().copied().unwrap_or_default();
            PlaceView { key: key_of(&p.loc), by: p.by, excluded: p.excluded, bytes: size.bytes, files: size.files, error: m.err().map(|e| e.code()) }
        })
        .collect();
    let backups = s
        .backups(id)
        .into_iter()
        .filter(|m| m.kind != Kind::Incoming)
        .map(|m| BackupView { id: m.id, at: m.created_at, kind: m.kind, bytes: m.bytes, files: m.files.len() })
        .collect();
    Ok(SavesInfo {
        travel: travel::view(app, &ctx, &g, f.wiki.as_ref(), f.cloud),
        places,
        expected: f.expected.clone(),
        registry: f.registry,
        by_store: ctx.game.source == Source::Xbox && (f.managed || f.cloud == Some(true)),
        backups,
        auto_own: g.auto,
        auto_all: c.auto_all,
        keep: c.keep,
        cloud: cloud(&ctx, f.wiki.as_ref(), galaxy, f.cloud),
        running: run,
        last_error: g.last_error,
        busy,
        interrupted: s.interrupted(id),
    })
}

fn recover(app: &AppHandle, s: &SaveStore, id: &str, c: &Ctx) {
    let r = s.recover(id, &c.guard, &Env { free: &free, may_write: &|| !running(app, c), away: &hex_platform::drives::is_away, fault: &no_fault });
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
    let ctx = context_of(app, id, kind == Kind::Auto).map_err(SaveError::Io)?;
    let c = cfg();
    let g = c.games.get(id).cloned().unwrap_or_default();
    let locs = wanted(&find(app, &ctx, &g, !ctx.quiet));
    let req = Request { game_id: id, title: &ctx.game.title, kind, locs: &locs, keep: c.keep as usize, allow_large: allow_large || g.large_ok };
    match store().backup(&req, &ctx.guard, &Env { free: &free, may_write: &|| !running(app, &ctx), away: &hex_platform::drives::is_away, fault: &no_fault }) {
        Ok(Outcome::Done(m)) => {
            crate::diag::note(&format!("saves {id}: {} files backed up", m.files.len()));
            Ok(BackupResult { status: "done", bytes: m.bytes, files: m.files.len() })
        }
        Ok(Outcome::Unchanged(_)) => Ok(BackupResult { status: "unchanged", bytes: 0, files: 0 }),
        Err(SaveError::Large { bytes, files }) if kind == Kind::Manual => Ok(BackupResult { status: "large", bytes, files }),
        Err(e) => Err(e),
    }
}

/// A copy before something else changes the game, for [`crate::proton`]. True: they are kept (also from before), false: there are none
/// that Hex knows. The error is a code of [`SaveError`]; large saves nobody has agreed to are one too.
pub(crate) fn copy_now(app: &AppHandle, id: &str) -> Result<bool, &'static str> {
    let _op = Op::begin(app, id, "backup").ok_or("busy")?;
    match backup_now(app, id, Kind::Manual, false) {
        Ok(r) if r.status == "large" => Err("large"),
        Ok(_) => Ok(true),
        Err(SaveError::Empty) => Ok(false),
        Err(e) => {
            code(id, "backup", &e);
            Err(e.code())
        }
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
        let env = Env { free: &free, may_write: &|| !running(&app, &ctx), away: &hex_platform::drives::is_away, fault: &no_fault };
        let r = store().restore(&id, &backup, &ctx.guard, &env).map_err(|e| code(&id, "restore", &e))?;
        crate::diag::note(&format!("saves {id}: restored {backup}"));
        travel::restored(&app, &id);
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

/// The answer of one game to a switch that is there for all games.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Own {
    /// As for all games, also when that changes later.
    All,
    Yes,
    No,
}

impl Own {
    /// As it is stored. A file from before `All` could be chosen reads the same: nothing stored is `All`, true and false are the answers.
    fn stored(self) -> Option<bool> {
        match self {
            Own::All => None,
            Own::Yes => Some(true),
            Own::No => Some(false),
        }
    }
}

/// `auto` and `travel`: this game's answers. `auto_all`, `travel_all` and `keep`: for all games. None leaves a value as it is.
#[tauri::command]
pub async fn saves_set(
    app: AppHandle,
    id: Option<String>,
    auto: Option<Own>,
    auto_all: Option<bool>,
    keep: Option<u32>,
    travel: Option<Own>,
    travel_all: Option<bool>,
) -> CmdResult<()> {
    if keep.is_some_and(|k| !KEEP.contains(&k)) {
        return Err("bad number".into());
    }
    blocking(move || {
        travel::set(&app, id.as_deref(), travel, travel_all)?;
        if auto.is_none() && auto_all.is_none() && keep.is_none() {
            return Ok(());
        }
        edit_cfg(|c| {
            if let (Some(id), Some(a)) = (id, auto) {
                c.games.entry(id).or_default().auto = a.stored();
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
    /// How many copies of each kind a game keeps.
    keep: u32,
    /// Saves go on on the other PCs; nothing while the library is not synced.
    travel_all: Option<bool>,
}

#[tauri::command]
pub async fn saves_settings(app: AppHandle) -> CmdResult<SavesSettings> {
    blocking(move || {
        let c = cfg();
        Ok(SavesSettings { auto_all: c.auto_all, keep: c.keep, travel_all: travel::all(&app) })
    })
    .await
}

/// `what`: "exclude", "include", "remove" (a folder the user added) or "open".
#[tauri::command]
pub async fn saves_place(app: AppHandle, id: String, key: String, what: String) -> CmdResult<()> {
    blocking(move || {
        let ctx = context(&app, &id)?;
        let f = find(&app, &ctx, &cfg().games.get(&id).cloned().unwrap_or_default(), true);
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
pub async fn saves_pick_folder(app: AppHandle, id: String, title: String, own: bool) -> CmdResult<bool> {
    blocking(move || {
        let Some(dir) = crate::dialogs::pick_folder(&app, &title, own) else { return Ok(false) };
        let ctx = context(&app, &id)?;
        let loc = ctx.guard.check(&Loc::folder(dir)).map_err(|e| e.code().to_string())?;
        let loc = usable(&ctx, &loc).ok_or_else(|| SaveError::Broad(loc.dir).code().to_string())?;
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

// ------------------------------------------------------------------ after playing

/// What the automatic backup needs of the app.
trait Host {
    fn plays(&self, id: &str) -> bool;
    /// Is it a game of the open profile, shown now or not?
    fn knows(&self, id: &str) -> bool;
    /// `None`: something else is being copied right now.
    fn backup(&self, id: &str) -> Option<Result<(), SaveError>>;
    fn changed(&self, _id: &str) {}
}

impl Host for AppHandle {
    fn plays(&self, id: &str) -> bool {
        self.state::<AppState>().launch.is_active(id)
    }
    fn knows(&self, id: &str) -> bool {
        self.state::<AppState>().store.lock().is_ok_and(|s| game_of(&s, id, true).is_some())
    }
    fn backup(&self, id: &str) -> Option<Result<(), SaveError>> {
        let _op = Op::begin(self, id, "backup")?;
        Some(backup_now(self, id, Kind::Auto, false).map(drop))
    }
    fn changed(&self, id: &str) {
        let _ = self.emit(EVENT, serde_json::json!({ "id": id }));
    }
}

struct Pace {
    /// The game's last writes and the store's cloud upload.
    settle: Duration,
    again: Duration,
    /// Hex has just started.
    start: Duration,
}

const PACE: Pace = Pace { settle: Duration::from_secs(10), again: Duration::from_secs(30), start: Duration::from_secs(15) };

/// A play session ended. The wish is written down first: Hex may be closing right now.
pub fn on_session_end(app: &AppHandle, id: &str, secs: u64) {
    travel::on_session_end(app, id, secs);
    if !note_played(&BOOK, id) {
        return;
    }
    let (app, id) = (app.clone(), id.to_string());
    std::thread::spawn(move || {
        std::thread::sleep(PACE.settle);
        auto_backup(&BOOK, &app, &PACE, &id);
    });
}

fn note_played(book: &Book, id: &str) -> bool {
    if !auto_on(&book.cfg(), id) {
        return false;
    }
    let _ = book.edit(|c| {
        if !c.pending.iter().any(|p| p == id) {
            c.pending.push(id.to_string());
        }
    });
    true
}

fn auto_backup(book: &Book, host: &impl Host, pace: &Pace, id: &str) {
    let mut last = None;
    for n in 0..4 {
        if n > 0 {
            std::thread::sleep(pace.again);
        }
        if host.plays(id) {
            return; // played again: the end of that session comes back here
        }
        let Some(r) = host.backup(id) else { continue };
        match r {
            Ok(()) => {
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
    let _ = book.edit(|c| {
        c.pending.retain(|p| p != id);
        if last.is_some() || c.games.contains_key(id) {
            c.games.entry(id.to_string()).or_default().last_error = last.map(|code| LastError { code: code.into(), at: hex_store::now_unix() });
        }
    });
    host.changed(id);
}

/// The backups the last run had no time for. The list is that of all profiles: a game of another one waits for it.
fn catch_up(book: &Book, host: &impl Host, pace: &Pace) {
    for id in book.cfg().pending.into_iter().filter(|id| host.knows(id)) {
        auto_backup(book, host, pace, &id);
    }
}

/// At start: undo a restore that was cut off, then the backups the last run had no time for.
pub fn start(app: &AppHandle) {
    travel::start(app);
    let app = app.clone();
    std::thread::spawn(move || {
        if !root().is_dir() {
            return;
        }
        let s = store();
        for id in s.interrupted_games() {
            if let (Ok(ctx), Some(_op)) = (context_of(&app, &id, true), Op::begin(&app, &id, "restore")) {
                recover(&app, &s, &id, &ctx);
            }
        }
        std::thread::sleep(PACE.start);
        catch_up(&BOOK, &app, &PACE);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_core::{LauncherInfo, ScannedGame};
    use hex_store::Store;
    use serde_json::json;
    use std::sync::Arc;

    struct Pc {
        dir: PathBuf,
        store: Arc<Mutex<Store>>,
    }

    impl Pc {
        /// A profile with one game, whose saves lie in `game`.
        fn new(base: &Path, profile: &str, source: Source, id: &str) -> Pc {
            let mut st = Store::open(hex_store::Paths::new(base.join(profile))).unwrap();
            let info = LauncherInfo { installed: true, exe: None };
            st.apply_scan(vec![hex_sources::ScanReport { source, info, result: Ok(vec![ScannedGame::new(source, id, "Doom", true)]) }]).unwrap();
            std::fs::create_dir_all(base.join("game")).unwrap();
            std::fs::write(base.join("game/slot1.sav"), profile).unwrap();
            Pc { dir: base.to_path_buf(), store: Arc::new(Mutex::new(st)) }
        }
        fn saves(&self) -> SaveStore {
            SaveStore::new(self.dir.join("save-backups"))
        }
    }

    impl Host for Pc {
        fn plays(&self, _: &str) -> bool {
            false
        }
        fn knows(&self, id: &str) -> bool {
            game_of(&lock(&self.store), id, true).is_some()
        }
        fn backup(&self, id: &str) -> Option<Result<(), SaveError>> {
            let Some((game, _)) = game_of(&lock(&self.store), id, true) else { return Some(Err(SaveError::Io("unknown game".into()))) };
            let locs = [Loc::folder(self.dir.join("game"))];
            let req = Request { game_id: id, title: &game.title, kind: Kind::Auto, locs: &locs, keep: 5, allow_large: false };
            let guard = Guard { shared: vec![], programs: vec![], forbidden: vec![] };
            Some(
                self.saves()
                    .backup(&req, &guard, &Env { free: &|_| None, may_write: &|| true, away: &hex_platform::drives::is_away, fault: &no_fault })
                    .map(drop),
            )
        }
    }

    fn base(name: &str) -> (PathBuf, Book) {
        let d = std::env::temp_dir().join(format!("hex-test-saves-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("save-backups")).unwrap();
        let book = Book::new(&d.join("save-backups"));
        book.edit(|c| c.auto_all = true).unwrap();
        (d, book)
    }

    const FAST: Pace = Pace { settle: Duration::from_millis(100), again: Duration::ZERO, start: Duration::ZERO };

    /// Hex waits in the tray for the end of a hidden game and locks itself soon after; the backup comes later than that.
    #[test]
    fn a_hidden_game_is_backed_up_although_hex_locked_itself_meanwhile() {
        let (d, book) = base("locked");
        let pc = Pc::new(&d, "me", Source::Epic, "doom");
        lock(&pc.store).set_hidden("epic:doom", true).unwrap();
        assert!(note_played(&book, "epic:doom"));
        let store = pc.store.clone();
        let locks = std::thread::spawn(move || {
            std::thread::sleep(FAST.settle / 5);
            lock(&store).set_view(hex_store::View::NoHidden);
        });
        std::thread::sleep(FAST.settle);
        locks.join().unwrap();
        assert!(game_of(&lock(&pc.store), "epic:doom", false).is_none(), "the page does not show it");
        auto_backup(&book, &pc, &FAST, "epic:doom");
        assert_eq!(pc.saves().backups("epic:doom").len(), 1);
        let c = Book::new(&d.join("save-backups")).cfg();
        assert!(c.pending.is_empty() && c.games.is_empty(), "no error is noted: {c:?}");
        assert!(game_of(&lock(&pc.store), "epic:doom", true).unwrap().1, "its name is sent nowhere");
        lock(&pc.store).set_view(hex_store::View::All);
        assert!(game_of(&lock(&pc.store), "epic:doom", true).unwrap().1, "neither while it is shown");
        lock(&pc.store).set_hidden("epic:doom", false).unwrap();
        assert!(!game_of(&lock(&pc.store), "epic:doom", true).unwrap().1);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A PC of invented folders with one installed game of `source`.
    fn ctx(home: &Path, source: Source, id: &str) -> Ctx {
        let folder = home.join("Games").join("Racer");
        std::fs::create_dir_all(&folder).unwrap();
        let mut folders = Folders::default();
        folders.add_profile(home, vec![], vec![], vec![], vec![]);
        folders.add("<game folder>", [folder.clone()]);
        let guard = Guard { shared: folders.all().cloned().collect(), programs: vec![folder.clone()], forbidden: vec![] };
        let game = Game::merge(ScannedGame::new(source, id, "Racer", true), &hex_core::UserState::default());
        Ctx { game, folder: Some(folder), exe: None, steam: None, appid: None, folders, guard, windows: true, quiet: false }
    }

    fn wiki(rows: &[(&str, &str)], cloud: serde_json::Value) -> Pcgw {
        let rows: Vec<_> = rows.iter().map(|(os, path)| json!({ "os": os, "path": path })).collect();
        serde_json::from_value(
            json!({ "title": "Racer", "url": "", "saves": [], "saveRows": rows, "cloud": cloud, "hdr": null, "ultrawide": null, "controller": null }),
        )
        .unwrap()
    }

    #[test]
    fn the_folder_a_store_names_is_found_once_and_under_the_users_choices() {
        let home = base("named").0;
        let c = ctx(&home, Source::Gog, "11");
        let saves = home.join("Saved Games").join("Studio").join("Racer");
        std::fs::create_dir_all(saves.join("slot")).unwrap();
        std::fs::create_dir_all(home.join("Documents")).unwrap();
        let one = |path: &str, expected| named::Named { path: path.into(), by: "gog", expected };
        let named = r"%USERPROFILE%\Saved Games\Studio\Racer\";
        let said = |places| named::Said { cloud: Some(true), places };
        let by = |f: &Finds| f.places.iter().map(|p| (p.by, p.excluded)).collect::<Vec<_>>();
        let g = GameCfg::default();

        let f = gather(&c, &g, None, &said(vec![one(named, true)]));
        assert_eq!((by(&f), f.expected.as_deref()), (vec![("gog", false)], Some(named)));
        assert_eq!(f.places[0].loc.dir.file_name(), saves.file_name());
        // the wiki knows it too: one place, and its word for "nothing there yet"
        let w = wiki(&[("windows", r"%USERPROFILE%\Saved Games\Studio\Racer")], json!(null));
        let f = gather(&c, &g, Some(w), &said(vec![one(named, true)]));
        assert_eq!((by(&f), f.expected.as_deref()), (vec![("wiki", false)], Some(r"%USERPROFILE%\Saved Games\Studio\Racer")));
        // not wanted by the user
        let loc = f.places[0].loc.clone();
        let g2 = GameCfg { excluded: vec![loc], ..Default::default() };
        assert_eq!(by(&gather(&c, &g2, None, &said(vec![one(named, true)]))), [("gog", true)]);
        // the wiki or the user names a part of it, or more than it: theirs stays as it is, also when it is switched off
        for (path, dir) in
            [(r"%USERPROFILE%\Saved Games\Studio\Racer\slot\", saves.join("slot")), (r"%USERPROFILE%\Saved Games\Studio\", home.join("Saved Games/Studio"))]
        {
            let f = gather(&c, &g, Some(wiki(&[("windows", path)], json!(null))), &said(vec![one(named, true)]));
            assert_eq!(by(&f), [("wiki", false)], "{path}");
            let off = GameCfg { excluded: vec![f.places[0].loc.clone()], ..Default::default() };
            let f = gather(&c, &off, Some(wiki(&[("windows", path)], json!(null))), &said(vec![one(named, true)]));
            assert!(by(&f) == [("wiki", true)] && wanted(&f).is_empty(), "{path}");
            let own = GameCfg { folders: vec![dir], ..Default::default() };
            assert_eq!(by(&gather(&c, &own, None, &said(vec![one(named, true)]))), [("user", false)], "{path}");
        }
        // the store's usual folder counts only when it is there; a whole program folder or Documents never does
        let usual = r"%LOCALAPPDATA%\GOG.com\Galaxy\Applications\5011\Storage\Shared\Files\";
        let f = gather(&c, &g, None, &said(vec![one(usual, false)]));
        assert!(f.places.is_empty() && f.expected.is_none());
        std::fs::create_dir_all(home.join("AppData/Local/GOG.com/Galaxy/Applications/5011/Storage/Shared/Files")).unwrap();
        assert_eq!(by(&gather(&c, &g, None, &said(vec![one(usual, false)]))), [("gog", false)]);
        for wide in ["<game folder>\\", r"%USERPROFILE%\Documents\", r"%USERPROFILE%\Saved Games\", r"%USERPROFILE%\Documents\..\"] {
            assert!(gather(&c, &g, None, &said(vec![one(wide, true)])).places.is_empty(), "{wide}");
        }
        let _ = std::fs::remove_dir_all(&home);
    }

    const FAMILY: &str = "Contoso.Racer_8wekyb3d8bbwe";

    #[test]
    fn an_xbox_copy_reads_its_own_rows_and_leaves_xboxs_save_store_alone() {
        let home = base("xboxrows").0;
        let (x, steam) = (ctx(&home, Source::Xbox, FAMILY), ctx(&home, Source::Steam, "7"));
        assert!(row_fits("microsoft store", &x) && row_fits("windows", &x) && !row_fits("steam", &x));
        assert!(!row_fits("microsoft store", &steam) && row_fits("steam", &steam) && row_fits("windows", &steam));

        // the way the page of Forza Horizon 5 is written: one row for each store
        let store = format!(r"%LOCALAPPDATA%\Packages\{FAMILY}\SystemAppData\wgs\");
        let w = || wiki(&[("microsoft store", &store), ("windows", r"%USERPROFILE%\Documents\Racer")], json!(["Xbox"]));
        for d in [format!("AppData/Local/Packages/{FAMILY}/SystemAppData/wgs/0123_4567"), "Documents/Racer".into()] {
            std::fs::create_dir_all(home.join(d)).unwrap();
        }
        let (g, none) = (GameCfg::default(), named::Said::default());
        let f = gather(&x, &g, Some(w()), &none);
        assert!(f.places.is_empty() && f.expected.is_none() && f.managed);
        let f = gather(&steam, &g, Some(w()), &none);
        assert!(f.places.len() == 1 && f.places[0].loc.dir.ends_with("Racer") && !f.managed);
        // only a "Windows" row: that is all there is to go by
        let f = gather(&x, &g, Some(wiki(&[("windows", r"%USERPROFILE%\Documents\Racer")], json!(null))), &none);
        assert!(f.places.len() == 1 && !f.managed);
        // another folder of the package is an ordinary one
        let state = format!(r"%LOCALAPPDATA%\Packages\{FAMILY}\LocalState\Saves");
        std::fs::create_dir_all(home.join(format!("AppData/Local/Packages/{FAMILY}/LocalState/Saves"))).unwrap();
        let f = gather(&x, &g, Some(wiki(&[("microsoft store", &state)], json!(null))), &none);
        assert!(f.places.len() == 1 && f.expected.is_some() && !f.managed);
        // however it is written, and added by hand
        for p in [r"%LocalAppData%/Packages/<user id>/systemappdata/XGS/a", r"%LOCALAPPDATA%\Packages\X_1\SystemAppData\WGS"] {
            assert!(gather(&x, &g, Some(wiki(&[("microsoft store", p)], json!(null))), &none).managed, "{p}");
        }
        let g = GameCfg { folders: vec![home.join(format!("AppData/Local/Packages/{FAMILY}/SystemAppData/wgs/0123_4567"))], ..Default::default() };
        assert!(gather(&x, &g, None, &none).places.is_empty());
        // nor a folder that holds it
        for d in ["", "/SystemAppData"] {
            let g = GameCfg { folders: vec![home.join(format!("AppData/Local/Packages/{FAMILY}{d}"))], ..Default::default() };
            assert!(gather(&x, &g, None, &none).places.is_empty(), "{d}");
        }
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn xbox_is_sure_when_the_wiki_says_so_or_the_store_is_there() {
        let home = base("xboxcloud").0;
        let c = ctx(&home, Source::Xbox, FAMILY);
        let sure = |w: Option<serde_json::Value>| {
            let v = cloud(&c, w.map(|v| wiki(&[], v)).as_ref(), true, named::xbox_keeps(&c).then_some(true));
            v.map(|v| (v.name, v.sure))
        };
        assert_eq!((sure(Some(json!(["Xbox"]))), sure(Some(json!(["Steam"]))), sure(None)), (Some(("Xbox", true)), None, Some(("Xbox", false))));
        std::fs::create_dir_all(home.join(format!("AppData/Local/Packages/{FAMILY}/SystemAppData/xgs"))).unwrap();
        assert_eq!((sure(Some(json!(["Steam"]))), sure(None)), (Some(("Xbox", true)), Some(("Xbox", true))));
        assert!(!named::xbox_keeps(&ctx(&home, Source::Xbox, "..")) && !named::xbox_keeps(&ctx(&home, Source::Steam, FAMILY)));
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn the_stores_word_about_its_cloud_counts() {
        let home = base("cloud").0;
        let c = ctx(&home, Source::Gog, "11");
        let sure = |w: Option<&Pcgw>, galaxy, said| cloud(&c, w, galaxy, said).map(|v| v.sure);
        let (yes, no) = (wiki(&[], json!(["GOG Galaxy"])), wiki(&[], json!([])));
        assert_eq!((sure(Some(&no), true, Some(true)), sure(None, true, Some(false))), (Some(true), None));
        assert_eq!(sure(Some(&yes), true, Some(false)), Some(true), "they disagree: rather a warning too many");
        assert_eq!((sure(Some(&yes), true, None), sure(Some(&no), true, None), sure(None, true, None)), (Some(true), None, Some(false)));
        assert_eq!(sure(Some(&yes), false, Some(true)), None, "Galaxy syncs only what it starts");
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_waiting_backup_of_another_profile_stays_on_the_list() {
        let (d, book) = base("profiles");
        let (a, b) = (Pc::new(&d, "a", Source::Epic, "doom"), Pc::new(&d, "b", Source::Gog, "9"));
        assert!(note_played(&book, "epic:doom") && note_played(&book, "gog:9") && note_played(&book, "gog:9"));
        assert!(!note_played(&book, "emulators:snes/x"));
        // Hex was closed before; now the other profile is opened, and it is a child's with nothing on its list
        lock(&b.store).set_view(hex_store::View::Only(["gog:1".to_string()].into()));
        let book = Book::new(&d.join("save-backups"));
        catch_up(&book, &b, &FAST);
        assert_eq!(book.cfg().pending, ["epic:doom"]);
        assert!(book.cfg().games.is_empty());
        assert_eq!((b.saves().backups("gog:9").len(), b.saves().backups("epic:doom").len()), (1, 0));
        catch_up(&book, &a, &FAST);
        assert!(book.cfg().pending.is_empty());
        assert_eq!(a.saves().backups("epic:doom").len(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// `config.json` as it was written while a game's page had only an on/off switch, and what that version makes of ours.
    #[test]
    fn the_answers_of_before_keep_their_meaning() {
        let d = std::env::temp_dir().join(format!("hex-test-saves-own-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let old = r#"{"autoAll":true,"keep":10,"games":{
            "steam:1":{"folders":[],"excluded":[],"auto":false,"largeOk":true,"lastError":null},
            "steam:2":{"folders":[],"excluded":[],"auto":true,"largeOk":false,"lastError":null},
            "steam:3":{"folders":[],"excluded":[],"auto":null,"largeOk":false,"lastError":null},
            "steam:4":{"folders":[]}},"pending":["steam:2"]}"#;
        std::fs::write(d.join("config.json"), old).unwrap();
        let on = |c: &Cfg| ["steam:1", "steam:2", "steam:3", "steam:4", "steam:5"].map(|id| auto_on(c, id));
        let book = Book::new(&d);
        assert_eq!(on(&book.cfg()), [false, true, true, true, true]);
        // the switch for all games moves only those without an answer of their own
        book.edit(|c| c.auto_all = false).unwrap();
        assert_eq!(on(&book.cfg()), [false, true, false, false, false]);
        // back to "as for all games"; what else is known about the game stays
        book.edit(|c| c.games.get_mut("steam:2").unwrap().auto = Own::All.stored()).unwrap();
        book.edit(|c| c.games.get_mut("steam:3").unwrap().auto = Own::Yes.stored()).unwrap();
        let again = Book::new(&d).cfg();
        assert_eq!(on(&again), [false, false, true, false, false]);
        assert!(again.keep == 10 && again.games["steam:1"].large_ok && again.pending == ["steam:2"]);
        // the older version reads a switch per game or null, and that is what is written
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(d.join("config.json")).unwrap()).unwrap();
        let auto = |id: &str| v["games"][id]["auto"].clone();
        assert_eq!([auto("steam:1"), auto("steam:2"), auto("steam:3")], [json!(false), json!(null), json!(true)]);
        assert!(serde_json::from_value::<Own>(json!("all")).unwrap() == Own::All && serde_json::from_value::<Own>(json!(true)).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_games_own_switch_wins_over_the_one_for_all() {
        let mut c = Cfg { auto_all: true, ..Default::default() };
        assert!(auto_on(&c, "steam:1"));
        c.games.insert("steam:1".into(), GameCfg { auto: Some(false), ..Default::default() });
        assert!(!auto_on(&c, "steam:1") && auto_on(&c, "steam:2"));
        assert!(!auto_on(&Cfg::default(), "steam:2"), "off until asked for");
    }
}
