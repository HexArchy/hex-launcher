//! "Back to game": the window of a running game to the front, the way a click on its taskbar button (its Dock icon) does it.
//!
//! Only a window of the processes the launch service follows for this game, never one found by its title, and never a helper's (anti-cheat
//! box, crash reporter, launcher). Window facts and one activation ([`hex_platform::clientwin`]): no process is opened, nothing is sent to
//! the game. Where the system lets no program do that (Wayland, Game Mode) the answer is "no window" and the button keeps saying "In game".

use crate::commands::CmdResult;
use crate::state::AppState;
use hex_platform::clientwin::ClientWindow;
use hex_store::launch::LaunchService;
use tauri::{AppHandle, State};

/// The game's own window: the largest one. A splash or a tool window is smaller.
fn pick(windows: &[ClientWindow]) -> Option<u64> {
    let size = |w: &ClientWindow| i64::from(w.width) * i64::from(w.height);
    windows.iter().copied().reduce(|best, w| if size(&w) > size(&best) { w } else { best }).map(|w| w.id)
}

fn window_of(launch: &LaunchService, id: &str) -> Option<u64> {
    let w = crate::platform::get().client_windows();
    if !w.support().is_usable() {
        return None;
    }
    let mut pids = launch.game_pids(id);
    if pids.is_empty() {
        return None;
    }
    let helpers: Vec<u32> = w.procs().into_iter().filter(|p| crate::stage::is_helper_exe(&p.info.name)).map(|p| p.info.pid).collect();
    pids.retain(|p| !helpers.contains(p));
    pick(&w.windows(&pids))
}

/// Whether [`game_return`] has a window to go to right now.
#[tauri::command]
pub async fn game_window(state: State<'_, AppState>, id: String) -> CmdResult<bool> {
    let launch = state.launch.clone();
    tauri::async_runtime::spawn_blocking(move || window_of(&launch, &id).is_some()).await.map_err(|e| e.to_string())
}

/// Back to the running game. False: there is no window to go to, or the system kept the foreground.
#[tauri::command]
pub async fn game_return(app: AppHandle, state: State<'_, AppState>, id: String) -> CmdResult<bool> {
    let launch = state.launch.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let Some(w) = window_of(&launch, &id) else { return false };
        let there = crate::stage::bring(&app, w as isize);
        crate::diag::step(if there { "back to the running game" } else { "the system did not let Hex switch to the running game" });
        there
    })
    .await
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_largest_window_is_the_game() {
        let w = |id, width, height, minimised| ClientWindow { id, pid: 1, width, height, cover: 0.0, minimised };
        assert_eq!(pick(&[]), None);
        assert_eq!(pick(&[w(1, 400, 300, false), w(2, 2560, 1440, true), w(3, 800, 600, false)]), Some(2), "a minimised one counts too");
        assert_eq!(pick(&[w(5, 800, 600, false), w(6, 800, 600, false)]), Some(5), "the one in front of two alike");
    }
}
