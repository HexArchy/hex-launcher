//! "Back to game": the window of a running game to the front, the way a click on its taskbar button (its Dock icon) does it.
//!
//! Only a window of the processes the launch service follows for this game, never one found by its title, and never a helper's (anti-cheat
//! box, crash reporter, launcher). Window facts and one activation ([`hex_platform::clientwin`]): no process is opened, nothing is sent to
//! the game. Where the system lets no program do that (Wayland, Game Mode) the answer is "no window" and the button keeps saying "In game".

use crate::commands::CmdResult;
use crate::state::AppState;
use hex_platform::clientwin::{ClientWindow, ClientWindows, Raised};
use hex_store::launch::LaunchService;
use std::time::{Duration, Instant};
use tauri::State;

/// The game's own window: the largest one. A splash or a tool window is smaller.
fn pick(windows: &[ClientWindow]) -> Option<u64> {
    let size = |w: &ClientWindow| i64::from(w.width) * i64::from(w.height);
    windows.iter().copied().reduce(|best, w| if size(&w) > size(&best) { w } else { best }).map(|w| w.id)
}

/// A full-screen game takes up to a second to accept the switch.
pub(crate) const ACCEPT: Duration = Duration::from_millis(1500);

pub(crate) fn window_of(launch: &LaunchService, id: &str) -> Option<u64> {
    let w = crate::platform::get().client_windows();
    if !w.support().is_usable() {
        return None;
    }
    own_window(w, launch.game_pids(id))
}

/// A process that is not in the list any more has ended: its number may be somebody else's by now.
fn own_window(w: &dyn ClientWindows, mut pids: Vec<u32>) -> Option<u64> {
    if pids.is_empty() {
        return None;
    }
    let side = |n: &str| crate::stage::is_helper_exe(n) || hex_store::prelaunch::is_prelauncher_exe(n);
    let game: Vec<u32> = w.procs().into_iter().filter(|p| !side(&p.info.name)).map(|p| p.info.pid).collect();
    pids.retain(|p| game.contains(p));
    pick(&w.windows(&pids))
}

/// One activation, then only a look. Not `stage.rs`'s way for a store's window: that shares the input of whatever is in front with Hex's
/// UI thread, so a game that hangs would stop Hex, and one with an anti-cheat must never be joined like that.
pub(crate) fn switch(w: &dyn ClientWindows, id: u64, accept: Duration) -> bool {
    match w.raise(id) {
        Raised::Front => return true,
        Raised::Gone => return false,
        Raised::Refused => {}
    }
    let until = Instant::now() + accept;
    loop {
        if w.foreground().is_some_and(|f| f.id == id) {
            return true;
        }
        if Instant::now() >= until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Whether [`game_return`] has a window to go to right now.
#[tauri::command]
pub async fn game_window(state: State<'_, AppState>, id: String) -> CmdResult<bool> {
    let launch = state.launch.clone();
    tauri::async_runtime::spawn_blocking(move || window_of(&launch, &id).is_some()).await.map_err(|e| e.to_string())
}

/// Back to the running game. False: there is no window to go to, or the system kept the foreground.
#[tauri::command]
pub async fn game_return(state: State<'_, AppState>, id: String) -> CmdResult<bool> {
    let launch = state.launch.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let Some(w) = window_of(&launch, &id) else { return false };
        let there = crate::stage::window_ops_allowed() && switch(crate::platform::get().client_windows(), w, ACCEPT);
        crate::diag::step(if there { "back to the running game" } else { "the system did not let Hex switch to the running game" });
        there
    })
    .await
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_platform::caps::ProcInfo;
    use hex_platform::clientwin::{ClientProc, FakeWindows};

    #[test]
    fn only_a_window_of_the_game_itself_is_raised() {
        let d = FakeWindows::default();
        let names = [(1, "Game.exe"), (2, "Game_BE.exe"), (3, "Launcher.exe"), (4, "dowser.exe"), (5, "UnityCrashHandler64.exe"), (9, "notepad.exe")];
        d.state().procs = names.iter().map(|(pid, n)| ClientProc { info: ProcInfo { pid: *pid, name: n.to_string(), image: None }, parent: 0 }).collect();
        // the others are larger, and 7 has ended although a window still bears its number
        let sized = |pid: u32, side| ClientWindow { id: u64::from(pid) * 10, pid, width: side, height: side, cover: 0.0, minimised: false };
        d.state().windows = [2, 3, 4, 5, 7, 9].map(|p| sized(p, 2000)).into_iter().chain([sized(1, 800)]).collect();
        assert_eq!(own_window(&d, vec![1, 2, 3, 4, 5, 7]), Some(10));
        assert_eq!((own_window(&d, vec![2, 3, 4, 5, 7]), own_window(&d, vec![])), (None, None));
        assert!(switch(&d, 10, Duration::ZERO));
        assert!(!switch(&d, 999, Duration::from_secs(60)), "gone: nothing to wait for");
        d.state().refuse = true;
        assert!(!switch(&d, 20, Duration::ZERO));
        assert_eq!(d.state().raised, [10, 999, 20], "asked once each");
    }

    #[test]
    fn the_largest_window_is_the_game() {
        let w = |id, width, height, minimised| ClientWindow { id, pid: 1, width, height, cover: 0.0, minimised };
        assert_eq!(pick(&[]), None);
        assert_eq!(pick(&[w(1, 400, 300, false), w(2, 2560, 1440, true), w(3, 800, 600, false)]), Some(2), "a minimised one counts too");
        assert_eq!(pick(&[w(5, 800, 600, false), w(6, 800, 600, false)]), Some(5), "the one in front of two alike");
    }
}
