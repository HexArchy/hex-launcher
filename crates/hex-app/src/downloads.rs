//! Downloads: the Tauri side. The queue, the polling and every write to a store's files are in `hex-downloads`; this file gives
//! it the real processes, games and links ([`RealHost`]) and the commands. Nothing is closed or started under `HEX_DRY_RUN` or tests.

use crate::prompts::watch::Why;
use crate::state::AppState;
use crate::steamswitch::RealEnv;
use hex_accounts::steamswitch::SteamEnv;
use hex_core::{
    ActionRoute, BackendInfo, DownloadAction, DownloadBackend, DownloadIssue, DownloadItem, DownloadPlan, DownloadRequest, DownloadsView, LaunchCmd, Source,
    EVENT_DOWNLOADS_CHANGED,
};
use hex_downloads::heroic::HeroicBackend;
use hex_downloads::legendary::Epic;
use hex_downloads::official::Official;
use hex_downloads::service::{DownloadService, Host};
use hex_downloads::{battlenet::BattleNetBackend, epic::EpicBackend, riot::RiotBackend, steam::SteamBackend};
use hex_platform::drives::{detached_root, drive_for, key_within, path_key, short_name};
use hex_platform::{DriveInfo, Os};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

type CmdResult<T> = Result<T, String>;

/// The first look waits until the window is up and the start-up work is over.
const START_DELAY: Duration = Duration::from_secs(5);

static SERVICE: OnceLock<Arc<DownloadService>> = OnceLock::new();

struct RealHost {
    app: AppHandle,
    /// Set once Steam is there: it may be installed while Hex runs.
    steam: OnceLock<RealEnv>,
    /// Names of the running processes, kept for a second: several stores are asked in one look.
    procs: Mutex<Option<(Instant, Vec<String>)>>,
    /// The drive list of `hex-platform`, the one the disk space screen shows.
    drives: Mutex<Option<(Instant, Arc<Vec<DriveInfo>>)>>,
    /// The last app of Steam that stood in the way, and its name from Steam's own list: that list is large.
    app_name: Mutex<Option<(u32, Option<String>)>>,
}

impl RealHost {
    /// What Steam says it runs, 0: nothing.
    fn steam_app(&self) -> u32 {
        self.steam().filter(|s| s.running()).map_or(0, |s| s.running_app_id())
    }
    fn steam_name(&self, app: u32) -> Option<String> {
        let mut c = self.app_name.lock().unwrap_or_else(PoisonError::into_inner);
        if c.as_ref().is_none_or(|(a, _)| *a != app) {
            let info = self.steam().and_then(|s| hex_platform::steam::app_info(&s.root(), app));
            *c = Some((app, info.and_then(|i| Some(i.path(&["common", "name"])?.as_str()?.to_string()))));
        }
        c.as_ref()?.1.clone()
    }
    /// A game that was started past Hex, found by its folder; `true` as well when the processes cannot be read.
    fn game_in_processes(&self) -> bool {
        // Steam's own games are in its registry; the others are known by their folder. The user's own entries may point anywhere.
        let dirs: Vec<PathBuf> = match self.app.state::<AppState>().store.lock() {
            Ok(st) => {
                // every one of them, also those the profile does not show now
                let games = st.every_copy().into_iter().filter(|g| g.installed);
                games
                    .filter(|g| !matches!(g.source, Source::Steam | Source::Custom | Source::Thirdparty | Source::Emulators))
                    .filter_map(|g| g.install_dir)
                    .collect()
            }
            Err(_) => return true,
        };
        // no process list: better to wait than to close a client under a game
        let Ok(all) = crate::platform::get().launcher().processes() else { return true };
        runs_in(crate::platform::get().os(), &all.into_iter().filter_map(|p| p.image).collect::<Vec<_>>(), &dirs)
    }
    fn steam(&self) -> Option<&RealEnv> {
        if self.steam.get().is_none() {
            let root = hex_store::steamart::steam_root_from(&self.app.state::<AppState>().sources)?;
            let _ = self.steam.set(RealEnv::new(root));
        }
        self.steam.get()
    }
    fn drives(&self, max_age: Duration) -> Arc<Vec<DriveInfo>> {
        let mut c = self.drives.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, v)) = c.as_ref().filter(|(at, _)| at.elapsed() < max_age) {
            return v.clone();
        }
        let v = Arc::new(crate::platform::get().system().drives().unwrap_or_default());
        *c = Some((Instant::now(), v.clone()));
        v
    }
}

fn reread(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let _ = crate::commands::refresh(app).await;
    });
}

/// Somebody who tidies up in Steam removes one game after the other: the libraries are read at most this often because of that.
const REREAD_GAP: Duration = Duration::from_secs(30);
static REREAD: Mutex<Seldom> = Mutex::new(Seldom { last: None, planned: false });

struct Seldom {
    last: Option<Instant>,
    planned: bool,
}

impl Seldom {
    /// How long to wait before the next one; `None`: one that is planned covers this change, too.
    fn ask(&mut self, now: Instant) -> Option<Duration> {
        if std::mem::replace(&mut self.planned, true) {
            return None;
        }
        let wait = self.last.map_or(Duration::ZERO, |l| REREAD_GAP.saturating_sub(now.saturating_duration_since(l)));
        self.last = Some(now + wait);
        Some(wait)
    }
}

/// Does one of these programs run from one of these folders? Paths only: no process is opened.
fn runs_in(os: Os, images: &[PathBuf], dirs: &[PathBuf]) -> bool {
    // counted in the key, not by `Path`: that one splits by the rules of the system Hex runs on. A share is `//server/name`
    let inside = |k: &String| k.split('/').filter(|p| !p.is_empty()).count() > if k.starts_with("//") { 2 } else { 1 };
    let dirs: Vec<String> = dirs.iter().map(|d| path_key(os, d)).filter(inside).collect();
    images.iter().map(|p| path_key(os, p)).any(|p| dirs.iter().any(|d| key_within(&p, d)))
}

fn client_names(s: Source) -> &'static [&'static str] {
    match s {
        // the last ones as they are called on macOS
        Source::Epic => &["epicgameslauncher.exe", "epicgameslauncher", "epicgameslauncher-mac-shipping"],
        Source::Riot => &["riotclientservices.exe", "riotclientservices"],
        Source::BattleNet => &["battle.net.exe", "battle.net"],
        // only opened, never watched. No catch-all: a new store has to be decided on here and in `backend_for`
        Source::Steam | Source::Gog | Source::Ea | Source::Ubisoft | Source::Xbox | Source::Itch | Source::Amazon | Source::Rockstar => &[],
        // no link that installs a game, or none Hex offers: they are only opened
        Source::VkPlay
        | Source::Wargaming
        | Source::Lesta
        | Source::Hoyoplay
        | Source::Humble
        | Source::Indiegala
        | Source::Gamejolt
        | Source::Legacy
        | Source::Prism => &[],
        Source::Hydra | Source::Heroic | Source::Lutris | Source::Crossover | Source::Thirdparty | Source::Emulators | Source::Custom => &[],
    }
}

/// Clients are neither closed nor started by tests and dry runs.
fn hands_off() -> io::Result<()> {
    if cfg!(test) || crate::devenv::is_set("HEX_DRY_RUN") {
        return Err(io::Error::other("dry run"));
    }
    Ok(())
}

/// A game, not one of Steam's helpers (a wallpaper, SteamVR) that can run all day. Behind Steam's test app (480) is a game that borrows
/// its number, never a helper.
fn is_game(steam_app: u32) -> bool {
    steam_app == 480 || steam_app != 0 && !hex_accounts::steam::is_tool_appid(steam_app)
}

/// The name for "Starts when you close ...". A game the user hid is not named, and nothing is in a child's or a locked profile.
fn may_name(id: &str, hidden: impl FnOnce() -> bool, closed_profile: bool, name: impl FnOnce(&str) -> Option<String>) -> Option<String> {
    if closed_profile || hidden() {
        return None;
    }
    name(id).map(|n| n.trim().to_string()).filter(|n| !n.is_empty())
}

impl Host for RealHost {
    fn client_running(&self, s: Source) -> bool {
        if s == Source::Steam {
            return self.steam().is_some_and(SteamEnv::running);
        }
        let mut c = self.procs.lock().unwrap_or_else(PoisonError::into_inner);
        if c.as_ref().is_none_or(|(at, _)| at.elapsed() > Duration::from_secs(1)) {
            let all = crate::platform::get().launcher().processes().unwrap_or_default();
            *c = Some((Instant::now(), all.into_iter().map(|p| p.name.to_ascii_lowercase()).collect()));
        }
        c.as_ref().is_some_and(|(_, names)| names.iter().any(|n| client_names(s).contains(&n.as_str())))
    }
    fn game_running(&self) -> bool {
        self.app.state::<AppState>().launch.any_active() || is_game(self.steam_app())
    }
    fn game_running_now(&self) -> bool {
        // a helper counts here: a client is about to be closed, and it would go with it
        self.app.state::<AppState>().launch.any_active() || self.client_holds(Source::Steam) || self.game_in_processes()
    }
    fn client_holds(&self, s: Source) -> bool {
        s == Source::Steam && self.steam_app() != 0
    }
    fn in_the_way(&self) -> Option<String> {
        let st = self.app.state::<AppState>();
        let app = self.steam_app();
        if app == 0 || st.launch.any_active() {
            return None;
        }
        let id = format!("steam:{app}");
        // a library that cannot be asked may hide it
        let hidden = || st.store.lock().map_or(true, |s| s.hidden_ids().contains(&id));
        may_name(&id, hidden, crate::family::is_child() || crate::family::is_locked(), |id| self.title(id).or_else(|| self.steam_name(app)))
    }
    fn exit_client(&self, s: Source) -> io::Result<()> {
        hands_off()?;
        crate::prompts::stay_in_front(&self.app, s);
        match (self.steam(), s) {
            (Some(e), Source::Steam) => e.shutdown(),
            _ => Err(io::Error::other("this client has no exit command")),
        }
    }
    fn start_quiet(&self, s: Source) -> io::Result<()> {
        hands_off()?;
        // "in the tray" can still end in a sign-in window
        crate::prompts::expect(&self.app, s, None, Why::Restart);
        crate::prompts::stay_in_front(&self.app, s);
        match (self.steam(), s) {
            (Some(e), Source::Steam) => e.start(true),
            _ => Ok(()),
        }
    }
    fn open(&self, cmd: &LaunchCmd) -> Result<(), String> {
        self.app.state::<AppState>().launch.run_untracked(cmd).map_err(|e| e.to_string())
    }
    fn free_bytes(&self, p: &Path) -> Option<u64> {
        let drives = self.drives(Duration::from_secs(1));
        drive_for(crate::platform::get().os(), &drives, p).filter(|d| d.ready).map(|d| d.free)
    }
    fn drive_name(&self, p: &Path) -> String {
        let os = crate::platform::get().os();
        let drives = self.drives(Duration::from_secs(600));
        let away = || short_name(os, &detached_root(os, p).unwrap_or_else(|| p.to_path_buf()));
        drive_for(os, &drives, p).map_or_else(away, |d| d.name.clone())
    }
    fn question(&self, s: Source) -> Option<String> {
        crate::prompts::question(s)
    }
    fn title(&self, id: &str) -> Option<String> {
        self.app.state::<AppState>().store.lock().ok()?.shown_title(id)
    }
    fn wait(&self, d: Duration) {
        std::thread::sleep(d);
    }
    fn changed(&self, view: &DownloadsView) {
        crate::awake::seen(&self.app, view);
        crate::prompts::downloads(&self.app, view);
        let _ = self.app.emit(EVENT_DOWNLOADS_CHANGED, view);
    }
    fn finished(&self, item: &DownloadItem) {
        crate::diag::note(&format!("download finished: {}", item.id));
        crate::dldone::ended(&self.app, item);
        // the game is installed or lives elsewhere now: read the libraries again
        reread(&self.app);
    }
    fn library_changed(&self, s: Source) {
        let Some(wait) = REREAD.lock().unwrap_or_else(PoisonError::into_inner).ask(Instant::now()) else { return };
        crate::diag::note(&format!("{} changed its games by itself: the libraries are read again", s.as_str()));
        let app = self.app.clone();
        let _ = std::thread::Builder::new().name("hex-library-changed".into()).spawn(move || {
            std::thread::sleep(wait);
            REREAD.lock().unwrap_or_else(PoisonError::into_inner).planned = false;
            reread(&app);
        });
    }
    fn now(&self) -> i64 {
        hex_store::now_unix()
    }
}

/// The store's own install link, or its window.
pub(crate) fn official(app: &AppHandle, source: Source) -> Official {
    let (a, b) = (app.clone(), app.clone());
    let installed = app.state::<AppState>().sources.iter().find(|s| s.id() == source).is_some_and(|s| s.detect().installed);
    Official {
        source,
        installed,
        install: Box::new(move |q| {
            let heroic = hex_sources::heroic::install_cmd(source, &q.native_id);
            if let Some(c) = heroic.or_else(|| hex_accounts::urls::install_cmd(source, &q.native_id)) {
                return Some(c);
            }
            let st = a.state::<AppState>();
            let game = st.store.lock().ok()?.game(&q.id)?;
            let cmd = st.sources.iter().find(|s| s.id() == source)?.install_cmd(&game).ok()?;
            // it goes out right after this
            let Some(g) = crate::gogstart::Install::new(&a, &game, &cmd) else { return Some(cmd) };
            let cmd = g.command(&cmd);
            g.follow(&a);
            Some(cmd)
        }),
        open: Box::new(move |q| {
            // asked for from a download: straight to the list of downloads, where a client has a link for it
            if source == Source::Xbox && q.action == DownloadAction::OpenClient {
                if let Some(c) = hex_sources::xbox::downloads_cmd() {
                    return Some(c);
                }
            }
            b.state::<AppState>().sources.iter().find(|s| s.id() == source)?.open_launcher_cmd().ok()
        }),
    }
}

fn profile_dir(app: &AppHandle) -> PathBuf {
    app.state::<AppState>().store.lock().map(|s| s.paths().root.clone()).unwrap_or_else(|_| hex_store::Paths::default_root())
}

/// Removes an Epic game with legendary; the user has confirmed it in Hex. Waits for the end.
pub(crate) fn epic_uninstall(app: &AppHandle, native_id: &str) -> CmdResult<()> {
    hands_off().map_err(|e| e.to_string())?;
    let t = hex_sources::heroic::legendary().ok_or("nobody is signed in to Epic in Heroic")?;
    let dir = profile_dir(app).join("heroic");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let args = ["-y", "uninstall", native_id].map(std::ffi::OsStr::new);
    let log = dir.join("uninstall.log");
    let mut j = hex_platform::tool::start(&t.exe, &args, &[("LEGENDARY_CONFIG_PATH", t.config.as_os_str())], &log).map_err(|e| e.to_string())?;
    let from = Instant::now();
    while from.elapsed() < Duration::from_secs(180) {
        match j.ended() {
            Some(true) => return Ok(()),
            Some(false) => return Err("legendary could not remove the game".into()),
            None => std::thread::sleep(Duration::from_millis(200)),
        }
    }
    Err("legendary did not end".into())
}

/// What Heroic downloads for this store is shown as well, where Heroic can be.
fn with_heroic(profile: &Path, s: Source, inner: Box<dyn DownloadBackend>) -> Box<dyn DownloadBackend> {
    let Some(runner) = hex_sources::heroic::runner(s).filter(|_| hex_sources::heroic::installed().is_some()) else { return inner };
    let runs = || {
        let all = crate::platform::get().launcher().processes().unwrap_or_default();
        all.iter().any(|p| p.name.eq_ignore_ascii_case("heroic"))
    };
    let installed = move || hex_sources::heroic::games(s).into_iter().map(|(g, _)| g.native_id).collect::<Vec<_>>();
    let direct = (s == Source::Epic && hex_sources::heroic::legendary().is_some())
        .then(|| Epic::new(profile, Box::new(hex_sources::heroic::legendary), Box::new(hex_sources::heroic::root), Box::new(installed)));
    Box::new(HeroicBackend { inner, runner, root: Box::new(hex_sources::heroic::root), running: Box::new(runs), installed: Box::new(installed), direct })
}

/// Exhaustive on purpose: a new source does not compile until someone decides how it downloads. `official` is the safe answer.
fn backend_for(app: &AppHandle, s: Source, steam_root: Option<&Path>) -> Option<Box<dyn DownloadBackend>> {
    Some(match s {
        Source::Steam => Box::new(SteamBackend::new(steam_root.map(Path::to_path_buf)).keep_running(crate::platform::get().steam().is_our_host())),
        Source::Epic => {
            let (manifests, installed_dat, user) = hex_sources::EpicSource::new().state_files();
            let official = official(app, s);
            with_heroic(&profile_dir(app), s, Box::new(EpicBackend { installed: official.installed, manifests, installed_dat, user, official }))
        }
        Source::Riot => {
            let riot = hex_sources::RiotSource::new();
            Box::new(RiotBackend { metadata: riot.metadata_dir(), client: riot.client_exe(), official: official(app, s) })
        }
        Source::BattleNet => {
            let db = hex_sources::battlenet::product_db();
            Box::new(BattleNetBackend { db, official: official(app, s), cache: Mutex::default() })
        }
        // with butler once somebody is signed in, until then like the others below
        Source::Itch => Box::new(crate::itch::get(app, || official(app, s))),
        Source::Gog => with_heroic(&profile_dir(app), s, Box::new(official(app, s))),
        Source::Ea | Source::Ubisoft | Source::Xbox | Source::Amazon | Source::Rockstar => Box::new(official(app, s)),
        // other launchers' libraries and the user's own files: nothing to download from here
        Source::VkPlay
        | Source::Wargaming
        | Source::Lesta
        | Source::Hoyoplay
        | Source::Humble
        | Source::Indiegala
        | Source::Gamejolt
        | Source::Legacy
        | Source::Prism => return None,
        Source::Hydra | Source::Heroic | Source::Lutris | Source::Crossover | Source::Thirdparty | Source::Emulators | Source::Custom => return None,
    })
}

/// Hex is moving a game or has a client closed for a change: not the time to end the process.
pub fn working() -> bool {
    SERVICE.get().is_some_and(|s| s.working())
}

fn real_host(app: &AppHandle) -> RealHost {
    RealHost { app: app.clone(), steam: OnceLock::new(), procs: Mutex::default(), drives: Mutex::default(), app_name: Mutex::default() }
}

/// A game Hex has started, or one Steam says it runs.
pub(crate) fn game_running(app: &AppHandle) -> bool {
    real_host(app).game_running()
}

/// The same with a look at every process.
pub(crate) fn game_running_now(app: &AppHandle) -> bool {
    let h = real_host(app);
    h.game_running() || h.game_in_processes()
}

fn service(app: &AppHandle) -> Arc<DownloadService> {
    SERVICE
        .get_or_init(|| {
            let st = app.state::<AppState>();
            let steam_root = hex_store::steamart::steam_root_from(&st.sources);
            let backends = Source::ALL.iter().filter_map(|&s| backend_for(app, s, steam_root.as_deref())).collect();
            let dir: PathBuf = st.store.lock().map(|s| s.paths().root.clone()).unwrap_or_else(|_| hex_store::Paths::default_root());
            Arc::new(DownloadService::new(Arc::new(real_host(app)), backends, dir))
        })
        .clone()
}

/// Steam's own list says the game has a licence agreement, which Steam shows before an install.
pub(crate) fn has_agreement(app: &AppHandle, id: &str) -> bool {
    let app_id = id.strip_prefix("steam:").and_then(|n| n.parse().ok());
    let root = hex_store::steamart::steam_root_from(&app.state::<AppState>().sources);
    app_id.zip(root).is_some_and(|(a, r)| hex_downloads::steam::has_agreement(&r, a))
}

/// A question of a store came or went.
pub(crate) fn questions_changed() {
    if let Some(s) = SERVICE.get() {
        s.questions_changed();
    }
}

/// The launcher of a store was installed while Hex runs: what can be done with its games is worked out anew. itch.io stays as it is,
/// Hex installs there by itself.
pub(crate) fn launcher_came(app: &AppHandle, s: Source) {
    let Some(service) = SERVICE.get().filter(|_| s != Source::Itch) else { return };
    let steam_root = hex_store::steamart::steam_root_from(&app.state::<AppState>().sources);
    if let Some(b) = backend_for(app, s, steam_root.as_deref()) {
        service.replace_backend(b);
    }
}

/// Something may have begun: look now instead of at the end of the pause.
pub(crate) fn look_soon() {
    if let Some(s) = SERVICE.get() {
        s.look_soon();
    }
}

/// Our window came to the front, perhaps from the store's own: what changed there is seen now, not in up to a minute.
pub(crate) fn came_forward() {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    if last.is_some_and(|l| l.elapsed() < Duration::from_secs(10)) || crate::devenv::is_set("HEX_DRY_RUN") {
        return;
    }
    *last = Some(Instant::now());
    look_soon();
}

pub fn start_background(app: &AppHandle) {
    let app = app.clone();
    let _ = std::thread::Builder::new().name("hex-downloads-start".into()).spawn(move || {
        std::thread::sleep(START_DELAY);
        crate::getlauncher::tidy_leftovers(&app);
        service(&app).start(crate::background::is_background, crate::pulse::aligned);
    });
}

/// Errors reach the UI as codes (`noSpace`); it has the words.
fn code(i: DownloadIssue) -> String {
    serde_json::to_value(i).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default()
}

fn request_for(
    app: &AppHandle,
    id: &str,
    action: DownloadAction,
    target: Option<PathBuf>,
    size: Option<u64>,
    variant: Option<String>,
) -> CmdResult<DownloadRequest> {
    let (game, title) = {
        let state = app.state::<AppState>();
        let st = state.store.lock().map_err(|e| e.to_string())?;
        (st.game(id), st.shown_title(id))
    };
    let (source, native) = id.split_once(':').ok_or("unknown game")?;
    let source = Source::ALL.iter().copied().find(|s| s.as_str() == source).ok_or("unknown game")?;
    Ok(DownloadRequest {
        id: id.to_string(),
        source,
        native_id: native.to_string(),
        title: title.unwrap_or_else(|| native.to_string()),
        action,
        target,
        owned: game.as_ref().is_some_and(|g| g.owned || g.installed || g.family),
        install_dir: game.as_ref().and_then(|g| g.install_dir.clone()),
        size_bytes: game.and_then(|g| g.size_bytes).or(size),
        variant,
        at: 0,
    })
}

/// Whether this store moves something right now, as far as Hex has seen.
pub(crate) fn is_moving(app: &AppHandle, source: Source) -> bool {
    let s = service(app);
    s.first_look();
    s.view().active.iter().any(|d| d.source == source && !matches!(d.state, hex_core::DownloadState::Paused))
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> CmdResult<T> + Send + 'static) -> CmdResult<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn downloads_view(app: AppHandle) -> CmdResult<DownloadsView> {
    blocking(move || {
        let s = service(&app);
        s.first_look();
        Ok(s.view())
    })
    .await
}

/// What each store supports on this PC.
#[tauri::command]
pub async fn downloads_stores(app: AppHandle) -> CmdResult<Vec<BackendInfo>> {
    blocking(move || Ok(service(&app).stores())).await
}

/// What an action would do and which folders can be chosen. Changes nothing.
/// `size`: bytes the game needs, when the page has learned it from the store and the library does not know it.
#[tauri::command]
pub async fn downloads_plan(app: AppHandle, id: String, action: DownloadAction, size: Option<u64>, variant: Option<String>) -> CmdResult<DownloadPlan> {
    blocking(move || service(&app).plan(&request_for(&app, &id, action, None, size, variant)?).map_err(code)).await
}

/// `target` is one of the folders of the plan and `variant` one of its variants; anything else is refused by the backend.
#[tauri::command]
pub async fn downloads_request(
    app: AppHandle,
    id: String,
    action: DownloadAction,
    target: Option<PathBuf>,
    size: Option<u64>,
    variant: Option<String>,
) -> CmdResult<ActionRoute> {
    blocking(move || {
        let req = request_for(&app, &id, action, target, size, variant)?;
        let source = req.source;
        // before the command: only what opens afterwards is a question
        let why = match action {
            DownloadAction::Install => Some(Why::Install),
            DownloadAction::OpenClient => Some(Why::Open),
            DownloadAction::Update => Some(Why::Verify),
            DownloadAction::Pause | DownloadAction::Resume | DownloadAction::Cancel | DownloadAction::Move => None,
        };
        if let Some(w) = why {
            crate::prompts::expect(&app, source, Some(&id), w);
        }
        let route = service(&app).request(req);
        if why.is_some() && route != Ok(ActionRoute::ClientWindow) {
            crate::prompts::nothing_asked(&app, source);
        }
        route.map_err(code)
    })
    .await
}

#[derive(Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct Updated {
    /// Updates that wait for their turn now, or whose store was told.
    queued: usize,
    failed: usize,
}

/// More than any store has waiting; what a page sends is bounded anyway.
const UPDATE_ALL: usize = 200;

/// "Update all": one restart for all games of a store, and no window of any store.
#[tauri::command]
pub async fn downloads_update_all(app: AppHandle, ids: Vec<String>) -> CmdResult<Updated> {
    blocking(move || {
        let ids: std::collections::BTreeSet<String> = ids.into_iter().take(UPDATE_ALL).collect();
        let reqs: Vec<DownloadRequest> = ids.iter().filter_map(|id| request_for(&app, id, DownloadAction::Update, None, None, None).ok()).collect();
        let mut asked: Vec<Source> = Vec::new();
        for r in &reqs {
            if !asked.contains(&r.source) {
                asked.push(r.source);
                crate::prompts::expect(&app, r.source, Some(&r.id), Why::Verify);
            }
        }
        let queued = service(&app).request_all(reqs).iter().filter(|(_, r)| r.is_ok()).count();
        // no store was asked for a window
        asked.into_iter().for_each(|s| crate::prompts::nothing_asked(&app, s));
        Ok(Updated { queued, failed: ids.len() - queued })
    })
    .await
}

#[tauri::command]
pub async fn downloads_clear(app: AppHandle) -> CmdResult<()> {
    blocking(move || {
        service(&app).clear_recent();
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issues_are_codes_and_tests_touch_no_client() {
        assert_eq!(code(DownloadIssue::ClientDidNotClose), "clientDidNotClose");
        assert!(hands_off().is_err());
    }

    #[test]
    fn a_helper_is_no_game_and_a_hidden_game_is_not_named() {
        assert!(is_game(570) && is_game(480) && !is_game(0));
        assert!(!is_game(431_960) && !is_game(250_820), "a wallpaper, SteamVR");
        let name = |_: &str| Some(" Some Game ".to_string());
        assert_eq!(may_name("steam:1", || false, false, name).as_deref(), Some("Some Game"));
        assert_eq!(may_name("steam:1", || true, false, name), None);
        assert_eq!(may_name("steam:1", || false, true, name), None, "a child's profile");
        assert_eq!(may_name("steam:1", || false, false, |_| Some(" ".into())), None);
    }

    #[test]
    fn many_changes_read_the_libraries_seldom() {
        let (mut r, t, s) = (Seldom { last: None, planned: false }, Instant::now(), Duration::from_secs);
        assert_eq!(r.ask(t), Some(s(0)));
        assert_eq!(r.ask(t), None, "that one has not begun yet");
        r.planned = false;
        assert_eq!(r.ask(t + s(10)), Some(s(20)), "done when the time is over, not dropped");
        assert_eq!(r.ask(t + s(12)), None);
        r.planned = false;
        assert_eq!(r.ask(t + s(100)), Some(s(0)));
    }

    #[test]
    fn a_game_is_recognised_by_its_folder() {
        let p = |s: &str| vec![PathBuf::from(s)];
        assert!(runs_in(Os::Windows, &p(r"D:\Games\Alan Wake 2\aw2.exe"), &p(r"d:\games\alan wake 2\")));
        assert!(!runs_in(Os::Windows, &p(r"D:\Games\Alan Wake 2 Tools\x.exe"), &p(r"D:\Games\Alan Wake 2")));
        assert!(!runs_in(Os::Windows, &p(r"D:\x.exe"), &p(r"D:\")), "a whole drive is not a game folder");
        assert!(runs_in(Os::Macos, &p("/Applications/Hades.app/Contents/MacOS/Hades"), &p("/Applications/Hades.app")));
        assert!(!runs_in(Os::Macos, &p("/Applications/Hades.app/Contents/MacOS/Hades"), &p("/Applications")), "nor is the folder of all apps");
        assert!(!runs_in(Os::Windows, &p(r"\\nas\games\x.exe"), &p(r"\\nas\games")), "nor is a whole share");
        assert!(runs_in(Os::Linux, &p("/mnt/ssd/Hades/hades"), &p("/mnt/ssd/Hades")));
        assert!(!runs_in(Os::Linux, &p("/home/x"), &p("/home")) && !runs_in(Os::Macos, &p("/x"), &p("/")));
    }
}
