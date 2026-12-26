use hex_core::{GameStateEvent, PrepareState, Session, Source, EVENT_GAME_STATE};
use hex_sources::{all_sources_with, SourceOptions};
use hex_store::components::Components;
use hex_store::enhance::ArtService;
use hex_store::procs::{ProcInfo, ProcessSource};
use hex_store::{mended, LaunchOptions, LaunchService, LaunchSink, Paths, Store};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

pub struct AppState {
    pub store: Arc<Mutex<Store>>,
    /// Allow-list of the image protocol: read without the store lock.
    pub images: Arc<hex_store::ImageIndex>,
    pub launch: Arc<LaunchService>,
    pub components: Arc<Components>,
    pub art: Arc<ArtService>,
    pub sources: Vec<Box<dyn hex_core::LibrarySource>>,
    /// Which launcher was picked last per third-party group (the library tile of Minecraft starts that one).
    pub thirdparty: hex_sources::thirdparty::Choices,
    /// State of the wizard's "preparing" step (see `prepare.rs`).
    pub prepare: Mutex<PrepareState>,
    pub prepare_running: AtomicBool,
    pub prepare_emit: Mutex<Instant>,
    /// Stored keys, card state, sync (crate `hex-accounts`); `signin` = the one open sign-in window.
    pub accounts: Arc<hex_accounts::Accounts>,
    pub signin: crate::accounts::SlotCell,
    /// Store tab: prices, free games, wishlist (crate `hex-shop`).
    pub shop: Arc<hex_shop::ShopService>,
    /// Notification centre (this profile).
    pub notes: Arc<crate::notify::Notes>,
    /// Per-game display choices (this profile).
    pub display_prefs: crate::display::Prefs,
    /// Per-game launch options (arguments, chosen exe).
    pub launch_opts: crate::launchopts::Prefs,
    /// Optional extras: achievements / friends (key, profile), HowLongToBeat flag.
    pub extras: crate::extras::Cfg,
    /// Friends panel: switches, manual links, last answer (this profile).
    pub friends: crate::friends::Friends,
    /// Addons (shared by all profiles): packages, state, storage, the call gate (crate `hex-addons`).
    pub addons: Arc<hex_addons::AddonHost>,
    /// MCP for AI assistants: off by default (see `mcp.rs`, docs/mcp.md). Lives in the base data root, shared by profiles.
    pub mcp: Arc<crate::mcp::Mcp>,
}

/// The Steam art pass runs at most once per process (startup pass or the wizard's preparation, whichever comes first).
pub static ART_STARTED: AtomicBool = AtomicBool::new(false);
pub static SQUARE_STARTED: AtomicBool = AtomicBool::new(false);
/// Number of art passes (steam, square) running now, and a request to run them again once they are all done (cache cleared meanwhile).
pub static PASSES_RUNNING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
pub static ART_RERUN: AtomicBool = AtomicBool::new(false);

struct PassGuard;
impl PassGuard {
    fn new() -> PassGuard {
        PASSES_RUNNING.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        PassGuard
    }
}
impl Drop for PassGuard {
    fn drop(&mut self) {
        PASSES_RUNNING.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

/// A pass for the covers that ended because nothing answered. It runs once per start, so it has to be made up for, or the games of this evening
/// have no covers until Hex is started again.
pub struct CutShort(AtomicBool);
pub static ART_CUT: CutShort = CutShort(AtomicBool::new(false));

impl CutShort {
    /// A pass is over. `back`: the network came back while it ran. `true`: run it again now.
    pub fn over(&self, cut: bool, back: bool) -> bool {
        self.0.store(cut && !back, std::sync::atomic::Ordering::SeqCst);
        cut && back
    }

    fn take(&self) -> bool {
        self.0.swap(false, std::sync::atomic::Ordering::SeqCst)
    }
}

/// The network is back, or the stores answer again: a pass for the covers that was cut short runs again.
pub fn art_when_back(app: &AppHandle) {
    if ART_CUT.take() {
        rerun_art_passes(app);
    }
}

/// After the cache was cleared: run the passes again now, or (when one is still running) once the last one has finished.
pub fn rerun_art_passes(app: &AppHandle) {
    ART_RERUN.store(true, std::sync::atomic::Ordering::SeqCst);
    rerun_if_asked(app);
}

fn rerun_if_asked(app: &AppHandle) {
    use std::sync::atomic::Ordering::SeqCst;
    use tauri::Manager;
    if PASSES_RUNNING.load(SeqCst) != 0 || app.state::<AppState>().prepare_running.load(SeqCst) {
        return;
    }
    if ART_RERUN.swap(false, SeqCst) {
        ART_STARTED.store(false, SeqCst);
        SQUARE_STARTED.store(false, SeqCst);
        start_art_pass(app);
    }
}

struct Sink {
    app: AppHandle,
    store: Arc<Mutex<Store>>,
    open: hex_store::playlog::OpenSessions,
}

impl Sink {
    /// Played on another PC (`stream`): the saves of this one have nothing to do with it.
    fn away(&self, id: &str) -> bool {
        self.app.try_state::<AppState>().is_some_and(|s| s.launch.is_away(id))
    }
}

impl LaunchSink for Sink {
    fn before_start(&self, id: &str, followed: bool) {
        crate::sysmod::before_game(&self.app, id, followed);
    }
    fn not_started(&self, id: &str) {
        crate::sysmod::after_game(id);
    }
    fn state(&self, event: GameStateEvent) {
        // with the play line this tells "never started" (stopped without running) from "started and closed" in a friend's log
        if event.state != hex_core::GameRunState::Launching {
            let from = if event.outside { " (started elsewhere)" } else { "" };
            crate::diag::note(&format!("game {}: {:?}{from}", event.id, event.state).to_lowercase());
        }
        if event.state == hex_core::GameRunState::Running && !event.outside {
            crate::sysmod::game_runs(&event.id);
        }
        // a game that is played on another PC, or was started elsewhere, never changed anything here
        if event.state == hex_core::GameRunState::Stopped && !event.outside {
            crate::sysmod::after_game(&event.id);
        }
        crate::haptics::on_game_state(&event.id, event.state);
        crate::frames::on_game_state(&self.app, &event.id, event.state);
        crate::overlay::rest::on_game_state(&self.app, &event.id, event.state, event.outside);
        crate::overlay::web::on_game_state(&self.app, &event.id, event.state);
        crate::phone::on_game_state(&event.id, event.state);
        match event.state {
            hex_core::GameRunState::Launching => crate::family::game_begun(),
            hex_core::GameRunState::Running if event.outside => crate::family::game_noticed(),
            hex_core::GameRunState::Running => {}
            hex_core::GameRunState::Stopped => crate::family::game_over(&self.app),
        }
        // after the clock of a child has booked the time until now
        crate::pulse::ring();
        if event.outside && !self.app.try_state::<AppState>().is_some_and(|s| crate::outside::told(&s, &event.id)) {
            return;
        }
        let _ = self.app.emit(EVENT_GAME_STATE, event);
    }
    fn session(&self, game_id: &str, session: Session) {
        let secs = session.secs;
        crate::diag::note(&format!("game {game_id}: session {secs} s recorded"));
        // not written: it stays in the journal, and the flusher tries the library again
        let recorded = self.open.record(&mut mended(&self.store), game_id, session);
        if let Err(e) = recorded {
            crate::diag::step(&format!("session of {game_id} not saved yet: {e}"));
        }
        let _ = crate::commands::emit_library_changed(&self.app);
        if self.away(game_id) {
            return; // its saves are on the other PC
        }
        crate::trophies::on_session_end(&self.app, game_id);
        crate::saves::on_session_end(&self.app, game_id, secs);
    }
    fn checkpoint(&self, game_id: &str, open: Option<Session>) {
        self.open.set(game_id, open);
    }
}

/// Dry run never sees any process, so tracking ends quickly with "stopped".
struct NoProcesses;
impl ProcessSource for NoProcesses {
    fn snapshot(&self) -> Vec<ProcInfo> {
        Vec::new()
    }
}

/// Everything read from the data folder at start, before anything runs (see `upgrade_tests`).
pub(crate) struct Opened {
    pub store: Arc<Mutex<Store>>,
    pub open: hex_store::playlog::OpenSessions,
    pub accounts: Arc<hex_accounts::Accounts>,
    pub shop: Arc<hex_shop::ShopService>,
    pub notes: Arc<crate::notify::Notes>,
    pub display_prefs: crate::display::Prefs,
    pub launch_opts: crate::launchopts::Prefs,
    pub extras: crate::extras::Cfg,
    pub friends: crate::friends::Friends,
    pub addons: Arc<hex_addons::AddonHost>,
    pub mcp: Arc<crate::mcp::Mcp>,
}

/// `base` is the data root; the active profile's folder is inside it (the default profile is the data root itself).
pub(crate) fn open_data(base: &std::path::Path, sealer: Arc<dyn hex_platform::Sealer>) -> Result<Opened, Box<dyn std::error::Error>> {
    let root = crate::profiles::active_root(base)?;
    crate::backup::recover_at_start(&root)?;
    let mut st = Store::open(Paths::new(&root))?;
    // a crash or a power cut while a game ran left its session in the journal
    let open = hex_store::playlog::OpenSessions::new(&root);
    match open.recover(&mut st) {
        Ok(v) => v.iter().for_each(|(id, s)| crate::diag::note(&format!("game {id}: session {} s recovered after an unclean exit", s.secs))),
        Err(e) => crate::diag::step(&format!("interrupted play sessions not saved yet: {e}")),
    }
    let notes = Arc::new(crate::notify::Notes::open(&root));
    // the message at the start passes by; what was damaged and what to do about it stays among the notifications
    for n in crate::commands::data_notices(&st) {
        notes.push("data", &n.file, &n.kind, "", hex_store::now_unix());
    }
    let store = Arc::new(Mutex::new(st));
    seed_ea_offers(&store, &root.join("ea-offers.json"));
    let accounts = Arc::new(hex_accounts::Accounts::open_with(&root, sealer));
    // the switch must hold for the page too: it asks for the store by itself soon after the start
    let paths = Paths::new(&root);
    let shop = Arc::new(if crate::shop::switched_off() { hex_shop::ShopService::offline(&paths) } else { hex_shop::ShopService::open(&paths) });
    if shop.is_fresh() {
        shop.adopt_region(system_country().as_deref());
    }
    Ok(Opened {
        store,
        open,
        shop,
        notes,
        display_prefs: crate::display::Prefs::open(&root),
        launch_opts: crate::launchopts::Prefs::open(&root),
        extras: crate::extras::Cfg::open(&root, accounts.clone()),
        accounts,
        friends: crate::friends::Friends::open(&root),
        addons: Arc::new(hex_addons::AddonHost::open(&base.join("addons"))),
        mcp: Arc::new(crate::mcp::Mcp::open(base)),
    })
}

impl AppState {
    /// The launchers a look at this computer asks. None with `HEX_NO_SCAN` (selftest only): the library of a test stays as it was written.
    pub fn scan_sources(&self) -> &[Box<dyn hex_core::LibrarySource>] {
        if crate::devenv::is_set("HEX_NO_SCAN") {
            &[]
        } else {
            &self.sources
        }
    }

    pub fn init(app: AppHandle) -> Result<AppState, Box<dyn std::error::Error>> {
        let base = Paths::default_root();
        let data = open_data(&base, hex_platform::Platform::shared().sealer_arc())?;
        let (store, open) = (data.store, data.open);
        crate::family::init(&base);
        store.lock().map_err(|_| "store lock")?.set_view(crate::family::view());
        start_library_flusher(&app, &store);
        let sink = Arc::new(Sink { app: app.clone(), store: store.clone(), open });
        // HEX_DRY_RUN=1: commands are validated but nothing is ever started (for testing).
        let dry_run = crate::devenv::var("HEX_DRY_RUN").map(|v| v == "1").unwrap_or(false);
        let launch = Arc::new(if dry_run {
            let opts = LaunchOptions { dry_run: true, poll: Duration::from_millis(500), start_timeout: Duration::from_secs(4), ..LaunchOptions::default() };
            LaunchService::with_options(sink, opts, Arc::new(NoProcesses))
        } else {
            LaunchService::new(sink)
        });
        // optional components are shared by all profiles
        let tools = Paths::new(base.clone()).tools();
        let components = Components::new(tools);
        let (l2, a2) = (launch.clone(), app.clone());
        let art = ArtService::new(
            store.clone(),
            components.clone(),
            Arc::new(move || l2.any_active()),
            Arc::new({
                let app = app.clone();
                move || screens(&app)
            }),
            Arc::new(move || {
                crate::commands::emit_library_if_changed(&a2);
            }),
        );
        let root = store.lock().map_err(|_| "store lock")?.paths().root.clone();
        let offers = root.join("ea-offers.json");
        let choice_file = root.join("thirdparty-choice.json");
        let sources = all_sources_with(&SourceOptions {
            ea_offer_cache: Some(offers),
            thirdparty_choice: Some(choice_file.clone()),
            game_folders: Some(root.join("gamefolders.json")),
            itch_library: Some(root.join("itch").join("library.json")),
        });
        let images = store.lock().map_err(|_| "store lock")?.image_index();
        Ok(AppState {
            store,
            images,
            launch,
            components,
            art,
            sources,
            thirdparty: hex_sources::thirdparty::Choices::new(Some(choice_file)),
            prepare: Mutex::new(PrepareState::idle()),
            prepare_running: AtomicBool::new(false),
            prepare_emit: Mutex::new(Instant::now()),
            accounts: data.accounts,
            signin: Mutex::new(None),
            shop: data.shop,
            notes: data.notes,
            display_prefs: data.display_prefs,
            launch_opts: data.launch_opts,
            extras: data.extras,
            friends: data.friends,
            addons: data.addons,
            mcp: data.mcp,
        })
    }
}

static STORE: OnceLock<Weak<Mutex<Store>>> = OnceLock::new();

/// A thread has just panicked (the hook of `diag.rs`). Should it hold the store, the lock is made usable again as soon as it is let go.
pub fn mend_after_panic() {
    // the mending itself fell: not again and again
    if std::thread::current().name() == Some("mend") {
        return;
    }
    if let Some(store) = STORE.get().cloned() {
        let _ = std::thread::Builder::new().name("mend".into()).spawn(move || store.upgrade().map(|s| drop(mended(&s))));
    }
}

/// Favourite, hidden, status and collection clicks only mark the library dirty; this thread, asleep until then, writes them a second later,
/// so a burst of clicks is one write. The exit path flushes too ([`crate::sysmod::shutdown_cleanup`]).
/// The click itself has long answered "done", so a disk that refuses the write is told to the user here (`library-save`), once
/// per trouble; the retries slow down so a full disk is not hammered and the log not flooded.
fn start_library_flusher(app: &AppHandle, store: &Arc<Mutex<Store>>) {
    let weak = Arc::downgrade(store);
    let _ = STORE.set(weak.clone());
    let Ok(bell) = store.lock().map(|s| s.bell()) else { return };
    let app = app.clone();
    std::thread::spawn(move || {
        let mut failed = 0u32;
        loop {
            if failed == 0 {
                bell.wait();
            }
            std::thread::sleep(flush_pause(failed));
            let Some(store) = weak.upgrade() else { return };
            // the disk is waited for without the lock
            let (save, unused) = {
                let st = mended(&store);
                (st.flush_later(), st.take_unused_art())
            };
            let r = save.map_or(Ok(()), |s| s.write());
            if unused {
                crate::backup::sweep_later(&app);
            }
            match r {
                Ok(()) if failed == 0 => {}
                Ok(()) => {
                    failed = 0;
                    crate::diag::step("library saved again");
                    let _ = app.emit("library-save", serde_json::json!({ "ok": true }));
                }
                Err(e) => {
                    failed = failed.saturating_add(1);
                    // the first try can hit a passing lock (antivirus, backup): the second one in a row is trouble
                    if failed == 2 {
                        crate::diag::step(&format!("library save failed: {e}"));
                        let _ = app.emit("library-save", serde_json::json!({ "ok": false }));
                    }
                }
            }
        }
    });
}

/// Pause before the next flush after `failed` failures in a row.
fn flush_pause(failed: u32) -> Duration {
    Duration::from_secs((1u64 << failed.min(5)).min(30))
}

/// The longer and the shorter side of the largest screen the enhancer has worked for; 0: it has not run yet.
static LARGEST: [AtomicU32; 2] = [AtomicU32::new(0), AtomicU32::new(0)];

/// Sizes of the connected screens in pixels.
fn screens(app: &AppHandle) -> Vec<(u32, u32)> {
    let all: Vec<_> = app.available_monitors().unwrap_or_default().iter().map(|m| (m.size().width, m.size().height)).collect();
    for s in &all {
        is_larger(*s);
    }
    all
}

/// Whether this is larger than anything before it, which it is from then on no more.
fn is_larger((w, h): (u32, u32)) -> bool {
    let grown = |n: usize, v: u32| LARGEST[n].fetch_max(v, Ordering::SeqCst) < v;
    grown(0, w.max(h)) | grown(1, w.min(h))
}

/// A window larger than every screen so far stands on a new one, for which some pictures have to be enlarged after all.
fn watch_for_larger_screens(app: &AppHandle) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    let Some(win) = app.get_webview_window("main") else { return };
    let app = app.clone();
    ONCE.call_once(move || {
        win.on_window_event(move |e| {
            if let tauri::WindowEvent::Resized(s) = e {
                if LARGEST[0].load(Ordering::SeqCst) > 0 && is_larger((s.width, s.height)) {
                    app.state::<AppState>().art.kick();
                }
            }
        });
    });
}

/// The art passes stand still while a game runs and decode at the lowest priority.
fn manners(app: &AppHandle) -> hex_store::steamart::Manners {
    let launch = app.state::<AppState>().launch.clone();
    hex_store::steamart::Manners::new(move || launch.any_active(), crate::background::thread_priority)
}

/// Background pass: high-resolution Steam art (local librarycache first, then the Steam image CDN).
/// Once per start, never blocks the UI; emits `library-changed` while art arrives. `HEX_NO_ART=1` disables it.
pub fn start_art_pass(app: &AppHandle) {
    use tauri::Manager;
    let state = app.state::<AppState>();
    watch_for_larger_screens(app);
    // the override list is applied to the art already on disk first (local, no network): existing caches stop showing the update art
    {
        let (store, handle) = (state.store.clone(), app.clone());
        std::thread::spawn(move || {
            if hex_store::steamart::apply_local_overrides(&store) {
                crate::commands::emit_library_if_changed(&handle);
            }
        });
    }
    let settings = state.store.lock().map(|st| st.settings()).unwrap_or_default();
    let no_art = std::env::var("HEX_NO_ART").as_deref() == Ok("1");
    // Squares already on disk are applied at once, not after the whole Steam pass. Until then a tile would show a centre crop
    // of the portrait cover. A second pass after the Steam art composes from the new heroes.
    if settings.setup_done {
        let handle = app.clone();
        // with downloads allowed the store squares are fetched in parallel with the Steam pass (recent and installed games first)
        let network = !no_art && settings.download_art;
        let _ = hex_store::squareart::spawn_pass_with(state.store.clone(), network, false, manners(app), move || {
            crate::commands::emit_library_if_changed(&handle);
        });
        if network {
            // wide Xbox / PlayStation backgrounds of installed and played non-Steam games (Fortnite, VALORANT, ...), beside the Steam pass
            let handle = app.clone();
            let _ = hex_store::squareart::spawn_hero_pass(state.store.clone(), manners(app), move || {
                crate::commands::emit_library_if_changed(&handle);
            });
        }
    }
    if no_art || !settings.download_art || !settings.setup_done {
        // No downloads, but squares composed from the art already on disk are local and free, so tiles stay square.
        if settings.setup_done {
            start_square_pass(app, false);
        }
        return;
    }
    if state.prepare_running.load(std::sync::atomic::Ordering::SeqCst) || ART_STARTED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let guard = PassGuard::new();
    let root = hex_store::steamart::steam_root_from(&state.sources);
    let handle = app.clone();
    let pass = hex_store::steamart::spawn_pass(state.store.clone(), root, manners(app), move || {
        crate::commands::emit_library_if_changed(&handle);
    });
    // then the enhancer (Lanczos, or the AI upscaler when installed and enabled), installed games first
    let art = state.art.clone();
    let sq_app = app.clone();
    let times = crate::online::times_back();
    std::thread::spawn(move || {
        let cut = pass.join().is_ok_and(|r| r.cut_short);
        if ART_CUT.over(cut, crate::online::times_back() != times) {
            ART_RERUN.store(true, std::sync::atomic::Ordering::SeqCst); // looked at below
        }
        start_square_pass(&sq_app, true);
        art.kick();
        drop(guard);
        rerun_if_asked(&sq_app);
    });
}

/// Square home-tile art (Xbox box art, else composed from hero + logo), once per start, in the background.
/// Emits `library-changed` while squares arrive. `network` false: only the local composition.
pub fn start_square_pass(app: &AppHandle, network: bool) {
    use tauri::Manager;
    if SQUARE_STARTED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let state = app.state::<AppState>();
    let handle = app.clone();
    let guard = PassGuard::new();
    let pass = hex_store::squareart::spawn_pass_with(state.store.clone(), network, network, manners(app), move || {
        crate::commands::emit_library_if_changed(&handle);
    });
    let again = app.clone();
    std::thread::spawn(move || {
        let _ = pass.join();
        drop(guard);
        rerun_if_asked(&again);
    });
}

/// Offer ids the library already knows (from earlier scans) become cached evidence, so an EA game keeps its id even if the EA app's logs
/// were trimmed. Derived from this PC's own data only.
fn seed_ea_offers(store: &Arc<Mutex<Store>>, cache: &std::path::Path) {
    let Ok(st) = store.lock() else { return };
    let pairs: Vec<(String, String)> = st
        .copy_ids()
        .into_iter()
        .filter_map(|id| {
            let native = id.strip_prefix(&format!("{}:", Source::Ea.as_str()))?.to_string();
            native.starts_with("Origin.OFR.").then(|| (native, hex_sources::util::slugify(&st.title_of(&id).unwrap_or_default())))
        })
        .collect();
    drop(st);
    if !pairs.is_empty() {
        hex_sources::ea::remember_offers(cache, &pairs);
    }
}

/// The computer's country (two letters): Windows' location setting (what `GetUserDefaultGeoName` reads), else the country part of
/// the locale: Windows' locale name, macOS' `AppleLocale`, then `LC_ALL` / `LC_CTYPE` / `LANG` (`uz_UZ.UTF-8`).
fn system_country() -> Option<String> {
    use hex_sources::reg::{string, Hive};
    let geo = string(Hive::Cu, r"Control Panel\International\Geo", "Name");
    // the first locale that names a country (`LC_CTYPE=UTF-8` does not hide `LANG=en_GB`)
    let env = || ["LC_ALL", "LC_CTYPE", "LANG"].iter().find_map(|k| std::env::var(k).ok().and_then(|v| country_of(&v, true)));
    let win = || string(Hive::Cu, r"Control Panel\International", "LocaleName").and_then(|l| country_of(&l, true));
    geo.as_deref().and_then(|g| country_of(g, false)).or_else(win).or_else(|| apple_locale().and_then(|l| country_of(&l, true))).or_else(env)
}

/// `en-US`, `uz_UZ.UTF-8`, `ru_RU@rg=kzzzzz` -> the two-letter country. `locale`: a bare language tag (`ru`, `ar`) has no
/// country part and gives none (Windows' Geo name is a bare `US`, so it is taken as it is).
fn country_of(s: &str, locale: bool) -> Option<String> {
    let s = s.split(['.', '@']).next().unwrap_or("");
    if locale && !s.contains(['-', '_']) {
        return None;
    }
    let c = s.rsplit(['-', '_']).next().unwrap_or("").to_ascii_uppercase();
    (c.len() == 2 && c.chars().all(|ch| ch.is_ascii_uppercase())).then_some(c)
}

#[cfg(target_os = "macos")]
fn apple_locale() -> Option<String> {
    let out = std::process::Command::new("/usr/bin/defaults").args(["read", "-g", "AppleLocale"]).output().ok()?;
    let s = String::from_utf8(out.stdout).ok()?.trim().to_string();
    (out.status.success() && !s.is_empty()).then_some(s)
}

#[cfg(not(target_os = "macos"))]
fn apple_locale() -> Option<String> {
    None
}

#[cfg(test)]
mod cut_tests {
    use super::*;

    #[test]
    fn a_pass_for_the_covers_that_was_cut_short_is_made_up_for_once() {
        let c = CutShort(AtomicBool::new(false));
        assert!(!c.over(false, true) && !c.take(), "it got everything");
        assert!(!c.over(true, false), "nothing answers: not again at once");
        assert!(c.take() && !c.take(), "once, when the network is back");
        assert!(c.over(true, true) && !c.take(), "back while it ran: now");
        c.over(true, false);
        c.over(false, false);
        assert!(!c.take(), "a later one got everything");
    }
}

#[cfg(test)]
mod country_tests {
    use super::country_of;

    #[test]
    fn locale_names_give_the_country_and_bare_languages_none() {
        assert_eq!(country_of("US", false).as_deref(), Some("US"));
        assert_eq!(country_of("en-GB", true).as_deref(), Some("GB"));
        assert_eq!(country_of("uz_UZ.UTF-8", true).as_deref(), Some("UZ"));
        assert_eq!(country_of("ru_RU@rg=kzzzzz", true).as_deref(), Some("RU"));
        assert_eq!(country_of("ar", true), None, "a language is not a country (Arabic is not Argentina)");
        assert_eq!(country_of("C.UTF-8", true), None);
    }
}

#[cfg(test)]
#[path = "upgrade_tests.rs"]
mod upgrade_tests;
