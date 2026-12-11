//! Launch service. STUB for the process-tracking part.
//!
//! Contract: `play` executes a `LaunchCmd` (Uri via shell open, Exe via spawn), then emits
//! `launching`, watches for a process whose image path is under the game's `install_dir` using
//! Toolhelp snapshots ONLY (never OpenProcess / handles / injection on game processes: anti-cheats),
//! emits `running`, and on exit emits `stopped` and reports a `Session`.

use neon_core::{Game, GameStateEvent, LaunchCmd, Session};
use std::sync::Arc;

#[derive(Debug, thiserror::Error)]
pub enum LaunchError {
    #[error("already running: {0}")]
    AlreadyRunning(String),
    #[error("failed to start: {0}")]
    Start(String),
    #[error("not implemented yet")]
    NotImplemented,
}

/// Receiver of launch-service output; implemented by the app (emits Tauri events, stores sessions).
pub trait LaunchSink: Send + Sync + 'static {
    fn state(&self, event: GameStateEvent);
    fn session(&self, game_id: &str, session: Session);
}

pub struct LaunchService {
    #[allow(dead_code)]
    sink: Arc<dyn LaunchSink>,
}

impl LaunchService {
    pub fn new(sink: Arc<dyn LaunchSink>) -> Self {
        Self { sink }
    }

    /// Run `cmd` and track the game. Returns as soon as the command was issued; tracking continues
    /// on a background thread.
    pub fn play(&self, _game: &Game, _cmd: &LaunchCmd) -> Result<(), LaunchError> {
        Err(LaunchError::NotImplemented)
    }

    /// Run a command with no tracking (install, open launcher).
    pub fn run_untracked(&self, _cmd: &LaunchCmd) -> Result<(), LaunchError> {
        Err(LaunchError::NotImplemented)
    }

    /// Whether a game is currently launching/running.
    pub fn is_active(&self, _game_id: &str) -> bool {
        false
    }
}
