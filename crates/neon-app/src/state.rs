use neon_core::{GameStateEvent, Session, EVENT_GAME_STATE};
use neon_sources::all_sources;
use neon_store::{LaunchService, LaunchSink, Paths, Store};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter};

pub struct AppState {
    pub store: Arc<Mutex<Store>>,
    pub launch: LaunchService,
    pub sources: Vec<Box<dyn neon_core::LibrarySource>>,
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

impl AppState {
    pub fn init(app: AppHandle) -> Result<AppState, Box<dyn std::error::Error>> {
        let store = Arc::new(Mutex::new(Store::open(Paths::new(Paths::default_root()))?));
        let launch = LaunchService::new(Arc::new(Sink { app, store: store.clone() }));
        Ok(AppState { store, launch, sources: all_sources() })
    }
}
