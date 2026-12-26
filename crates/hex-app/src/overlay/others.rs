//! The switches for the overlays of others in Settings: Steam's and the Game Bar of Windows for all games, and back to what was there before. The files
//! and the way back are in `hex_overlays`. Steam writes its own file when it ends, so it is closed for this and started again; the page
//! says so before. Programs that keep their switch to themselves are only named.

use crate::steamswitch::{client, env, only_one, steam_game_active, RealEnv};
use hex_accounts::steamswitch::{while_closed, SteamEnv, SHUTDOWN_WAIT};
use hex_overlays::change::{accounts, file_of, is_on, opens as opens_for, Book, Place, Refused};
use serde::Serialize;
use tauri::{AppHandle, Manager};

/// One overlay Hex has the switch of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Switch {
    On,
    /// Hex has switched it off and can put it back.
    Off,
}

#[derive(Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    /// `None`: not here, or off already without Hex. Then there is nothing to switch.
    steam: Option<Switch>,
    /// The Game Bar of Windows.
    bar: Option<Switch>,
    /// Steam would be closed and started again.
    steam_open: bool,
    /// Running programs whose overlay only they themselves switch off.
    by_hand: Vec<&'static str>,
}

fn switch(on: bool, ours: bool) -> Option<Switch> {
    match (on, ours) {
        (true, _) => Some(Switch::On),
        (false, true) => Some(Switch::Off),
        _ => None,
    }
}

fn book() -> Book {
    Book::new(&crate::sysmod::base_root())
}

/// Steam, where its file is Hex's to write: a Steam that holds the session is never closed.
pub(super) fn steam(app: &AppHandle) -> Option<RealEnv> {
    env(app).filter(|_| !client().is_our_host())
}

fn with<T>(e: &RealEnv, account: u32, run: impl FnOnce(&Place) -> T) -> T {
    run(&Place { account, file: file_of(&e.root(), account), steam_runs: &|| e.running() })
}

fn view(app: &AppHandle) -> View {
    if !super::ingame::is_usable() {
        return View::default();
    }
    let steam = steam(app);
    let on: Vec<bool> = steam.iter().flat_map(|e| accounts(&e.root()).into_iter().filter_map(|a| with(e, a, is_on))).collect();
    let bar = crate::platform::get().overlay().bar();
    let running = crate::frames::programs();
    View {
        steam: steam.as_ref().and_then(|_| switch(on.contains(&true), !book().accounts().is_empty())),
        bar: switch(bar.iter().any(|b| b.1 != Some(0)), !bar.is_empty() && book().has_bar()),
        steam_open: steam.is_some_and(|e| e.running()),
        by_hand: hex_overlays::others::by_hand(running.iter().map(|p| p.name.as_str())),
    }
}

/// Until the window of Hex is gone and the game has the next frame.
const GONE: std::time::Duration = std::time::Duration::from_millis(150);

pub fn runs(app: &AppHandle) -> bool {
    steam(app).is_some_and(|e| e.running())
}

/// Steam's own overlay is on for who is signed in, and a press of Hex reaches it.
pub fn opens(app: &AppHandle) -> bool {
    let e = steam(app).filter(|e| crate::platform::get().overlay().can_press() && e.running());
    e.is_some_and(|e| Some(e.active_account_id()).filter(|a| *a != 0).is_some_and(|a| with(&e, a, opens_for)))
}

/// Presses its key when the game is in front, and nowhere else.
pub fn open(app: &AppHandle, id: &str) {
    let (app, id) = (app.clone(), id.to_string());
    std::thread::spawn(move || {
        std::thread::sleep(GONE);
        let pids = app.state::<crate::state::AppState>().launch.pids_in(&id, &crate::frames::programs()).0;
        let overlay = crate::platform::get().overlay();
        if overlay.front(&pids).is_some() {
            overlay.press_shift_tab();
        }
    });
}

/// Every account that has to change. One that cannot be read is no reason to leave the others.
fn change_steam(e: &RealEnv, off: bool) -> Result<(), Refused> {
    let book = book();
    let all = if off { accounts(&e.root()).into_iter().filter(|a| with(e, *a, is_on) == Some(true)).collect() } else { book.accounts() };
    all.into_iter().map(|a| with(e, a, |p| if off { book.steam_off(p) } else { book.steam_back(p) })).fold(Ok(()), Result::and)
}

/// Each by itself; `true`: off. The Game Bar needs nothing but three values, Steam is closed for it when it runs.
fn set(app: &AppHandle, to_steam: Option<bool>, to_bar: Option<bool>) -> Result<View, String> {
    if !super::ingame::is_usable() {
        return Err("not here".into());
    }
    if let Some(off) = to_steam {
        set_steam(app, off)?;
    }
    if let Some(off) = to_bar {
        let overlay = crate::platform::get().overlay();
        let write = |name: &str, v: Option<u32>| overlay.set_bar(name, v).inspect_err(|e| crate::diag::note(&format!("{name}: {e}"))).is_ok();
        let done = if off { book().bar_off(&overlay.bar(), write) } else { book().bar_back(&overlay.bar(), write) };
        done.map_err(|x| x.code().to_string())?;
        crate::diag::note(if off { "Game Bar: off" } else { "Game Bar: as before" });
    }
    Ok(view(app))
}

fn set_steam(app: &AppHandle, off: bool) -> Result<(), String> {
    let e = steam(app).ok_or("not here")?;
    // Steam is not closed for nothing
    let waits = if off { accounts(&e.root()).into_iter().any(|a| with(&e, a, is_on) == Some(true)) } else { !book().accounts().is_empty() };
    if !waits {
        return Ok(());
    }
    if steam_game_active(app) {
        return Err("game-running".into());
    }
    if e.running() {
        crate::prompts::expect(app, hex_core::Source::Steam, None, crate::prompts::watch::Why::Restart);
    }
    let work = || {
        let done = change_steam(&e, off);
        // half of it would be nobody's wish, and the switch could not lead back from there
        if off && done.is_err() {
            let _ = change_steam(&e, false);
        }
        done
    };
    while_closed(&e, SHUTDOWN_WAIT, work).map_err(|x| x.code().to_string())?.map_err(|x| x.code().to_string())?;
    crate::diag::note(if off { "Steam's overlay: off" } else { "Steam's overlay: as before" });
    Ok(())
}

#[tauri::command]
pub async fn overlay_info(app: AppHandle) -> Result<View, String> {
    tauri::async_runtime::spawn_blocking(move || view(&app)).await.map_err(|e| e.to_string())
}

/// Switches them off, or puts back what was there before. Errors: `busy`, those of `hex_accounts::steamswitch::SwitchError` and of
/// `hex_overlays::change::Refused`.
#[tauri::command]
pub async fn overlay_set(app: AppHandle, steam: Option<bool>, bar: Option<bool>) -> Result<View, String> {
    if crate::devenv::is_set("HEX_DRY_RUN") {
        return Err("dry-run".into());
    }
    let only = only_one()?;
    tauri::async_runtime::spawn_blocking(move || {
        let _only = only;
        set(&app, steam, bar)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_person_switched_off_is_no_switch_of_hex() {
        assert_eq!(
            [switch(true, false), switch(true, true), switch(false, true), switch(false, false)],
            [Some(Switch::On), Some(Switch::On), Some(Switch::Off), None]
        );
    }
}
