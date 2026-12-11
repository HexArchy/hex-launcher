use hex_core::{GameStateEvent, Session, EVENT_GAME_STATE};
use hex_sources::all_sources;
use hex_store::procs::{ProcInfo, ProcessSource};
use hex_store::components::Components;
use hex_store::enhance::ArtService;
use hex_store::{LaunchOptions, LaunchService, LaunchSink, Paths, Store};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter};

pub struct AppState {
    pub store: Arc<Mutex<Store>>,
    pub launch: Arc<LaunchService>,
    pub components: Arc<Components>,
    pub art: Arc<ArtService>,
    pub sources: Vec<Box<dyn hex_core::LibrarySource>>,
}

struct Sink {
    app: AppHandle,
    store: Arc<Mutex<Store>>,
}

impl LaunchSink for Sink {
    fn state(&self, event: GameStateEvent) {
        let _ = self.app.emit(EVENT_GAME_STATE, event);
    }
    fn session(&self, game_id: &str, session: Session) {
        if let Ok(mut st) = self.store.lock() {
            let _ = st.record_session(game_id, session);
        }
        let _ = crate::commands::emit_library_changed(&self.app);
    }
}

/// Dry run never sees any process, so tracking ends quickly with "stopped".
struct NoProcesses;
impl ProcessSource for NoProcesses {
    fn snapshot(&self) -> Vec<ProcInfo> {
        Vec::new()
    }
}

impl AppState {
    pub fn init(app: AppHandle) -> Result<AppState, Box<dyn std::error::Error>> {
        let store = Arc::new(Mutex::new(Store::open(Paths::new(Paths::default_root()))?));
        let sink = Arc::new(Sink { app: app.clone(), store: store.clone() });
        // HEX_DRY_RUN=1: commands are validated but nothing is ever started (for testing).
        let dry_run = std::env::var("HEX_DRY_RUN").map(|v| v == "1").unwrap_or(false);
        let launch = Arc::new(if dry_run {
            let opts = LaunchOptions {
                dry_run: true,
                poll: Duration::from_millis(500),
                start_timeout: Duration::from_secs(4),
                ..LaunchOptions::default()
            };
            LaunchService::with_options(sink, opts, Arc::new(NoProcesses))
        } else {
            LaunchService::new(sink)
        });
        let tools = store.lock().map_err(|_| "store lock")?.paths().tools();
        let components = Components::new(tools);
        let (l2, a2) = (launch.clone(), app.clone());
        let art = ArtService::new(
            store.clone(),
            components.clone(),
            Arc::new(move || l2.any_active()),
            Arc::new(move || {
                let _ = crate::commands::emit_library_changed(&a2);
            }),
        );
        Ok(AppState { store, launch, components, art, sources: all_sources() })
    }
}

/// Background pass: high-resolution Steam art (local librarycache first, then the Steam image CDN).
/// Once per start, never blocks the UI; emits `library-changed` while art arrives. `HEX_NO_ART=1` disables it.
pub fn start_art_pass(app: &AppHandle) {
    if std::env::var("HEX_NO_ART").as_deref() == Ok("1") {
        return;
    }
    use tauri::Manager;
    let state = app.state::<AppState>();
    {
        let s = state.store.lock().map(|st| st.settings()).unwrap_or_default();
        if !s.download_art || !s.setup_done {
            return;
        }
    }
    static STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if STARTED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let root = hex_store::steamart::steam_root_from(&state.sources);
    let handle = app.clone();
    let pass = hex_store::steamart::spawn_pass(state.store.clone(), root, move || {
        let _ = crate::commands::emit_library_changed(&handle);
    });
    // then the enhancer (Lanczos, or the AI upscaler when installed and enabled), installed games first
    let art = state.art.clone();
    std::thread::spawn(move || {
        let _ = pass.join();
        art.kick();
    });
}
