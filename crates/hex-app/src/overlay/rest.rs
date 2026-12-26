//! "Close Steam while a game from another launcher runs": Steam keeps hundreds of megabytes for its pages even without a window. It is asked
//! to close when such a game has started, and started again as it was when the last game is over. Never under a game of Steam, while it
//! downloads, or when Hex itself runs inside of it. Off from the start; Steam is never closed for a game that was started without Hex.

use super::others::steam;
use crate::state::AppState;
use hex_accounts::steamswitch::{rest, SteamEnv, SHUTDOWN_WAIT};
use hex_core::{Game, GameRunState, Source};
use std::path::Path;
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

/// Closed by us; whether it had no window then. Held while Steam closes, so that a game that is over at once waits for it.
static CLOSED: Mutex<Option<bool>> = Mutex::new(None);

pub fn is_offered(app: &AppHandle) -> bool {
    steam(app).is_some_and(|e| e.root().is_dir())
}

/// Files of Steam started past it want it all the same.
fn needs_steam(g: &Game) -> bool {
    let inside = |p: &Path| p.components().any(|c| c.as_os_str().eq_ignore_ascii_case("steamapps"));
    g.source == Source::Steam || g.install_dir.as_deref().is_some_and(inside)
}

pub fn on_game_state(app: &AppHandle, id: &str, state: GameRunState, outside: bool) {
    let begins = match state {
        GameRunState::Launching => return,
        GameRunState::Running if outside || !super::ingame::rests() || crate::devenv::is_set("HEX_DRY_RUN") => return,
        GameRunState::Running => true,
        GameRunState::Stopped => false,
    };
    let (app, id) = (app.clone(), id.to_string());
    std::thread::spawn(move || {
        let mut closed = CLOSED.lock().unwrap_or_else(|e| e.into_inner());
        if begins {
            if closed.is_none() {
                *closed = close(&app, &id);
            }
        } else if closed.is_some() && !crate::phone::playing().iter().any(|(of, runs)| *runs && *of != id) {
            let silent = closed.take().unwrap_or(true);
            // the person may have opened it meanwhile
            let Some(e) = steam(&app).filter(|e| !e.running()) else { return };
            crate::prompts::expect(&app, Source::Steam, None, crate::prompts::watch::Why::Restart);
            let done = e.start(silent);
            crate::diag::note(&format!("Steam after the game: {}", if done.is_ok() { "open again" } else { "did not start" }));
        }
    });
}

fn close(app: &AppHandle, id: &str) -> Option<bool> {
    let st = app.try_state::<AppState>()?;
    let game = st.store.lock().ok()?.game(id)?;
    let e = steam(app).filter(|e| e.running())?;
    // one that is played on another PC needs nothing here
    if needs_steam(&game) || !st.launch.is_active(id) || st.launch.is_away(id) || crate::steamswitch::steam_game_active(app) {
        return None;
    }
    if crate::downloads::is_moving(app, Source::Steam) {
        crate::diag::note("Steam stays open beside the game: it downloads");
        return None;
    }
    let _only = crate::steamswitch::only_one().ok()?;
    match rest(&e, SHUTDOWN_WAIT) {
        Ok(was) => {
            crate::diag::note("Steam closed for the time of the game");
            was
        }
        Err(x) => {
            crate::diag::note(&format!("Steam stays open beside the game: {}", x.code()));
            None
        }
    }
}
