//! "Switch other overlays off" in Settings: Steam's and the Game Bar of Windows for all games, and back to what was there before. The files
//! and the way back are in `hex_overlays`. Steam writes its own file when it ends, so it is closed for this and started again; the page
//! says so before. Programs that keep their switch to themselves are only named.

use crate::steamswitch::{client, env, only_one, steam_game_active, RealEnv};
use hex_accounts::steamswitch::{while_closed, SteamEnv, SHUTDOWN_WAIT};
use hex_overlays::change::{accounts, file_of, is_on, Book, Place, Refused};
use serde::Serialize;
use tauri::AppHandle;

#[derive(Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    /// Asked for, and still so: nothing Hex can switch is on.
    off: bool,
    steam: bool,
    /// The Game Bar of Windows.
    bar: bool,
    /// Steam would be closed and started again.
    steam_open: bool,
    /// Running programs whose overlay only they themselves switch off.
    by_hand: Vec<&'static str>,
}

fn book() -> Book {
    Book::new(&crate::sysmod::base_root())
}

/// Steam, where its file is Hex's to write: a Steam that holds the session is never closed.
fn steam(app: &AppHandle) -> Option<RealEnv> {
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
        off: book().is_off() && !on.contains(&true) && bar.iter().all(|b| b.1 == Some(0)),
        steam: !on.is_empty(),
        bar: !bar.is_empty(),
        steam_open: steam.is_some_and(|e| e.running()),
        by_hand: hex_overlays::others::by_hand(running.iter().map(|p| p.name.as_str())),
    }
}

/// Every account that has to change. One that cannot be read is no reason to leave the others.
fn change_steam(e: &RealEnv, off: bool) -> Result<(), Refused> {
    let book = book();
    let all = if off { accounts(&e.root()).into_iter().filter(|a| with(e, *a, is_on) == Some(true)).collect() } else { book.accounts() };
    all.into_iter().map(|a| with(e, a, |p| if off { book.steam_off(p) } else { book.steam_back(p) })).fold(Ok(()), Result::and)
}

fn set(app: &AppHandle, off: bool) -> Result<View, String> {
    if !super::ingame::is_usable() {
        return Err("not here".into());
    }
    let e = steam(app);
    // Steam is not closed for nothing
    let waits = |e: &RealEnv| if off { accounts(&e.root()).into_iter().any(|a| with(e, a, is_on) == Some(true)) } else { !book().accounts().is_empty() };
    if let Some(e) = e.filter(waits) {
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
    }
    let overlay = crate::platform::get().overlay();
    let write = |name: &str, v: Option<u32>| overlay.set_bar(name, v).inspect_err(|e| crate::diag::note(&format!("{name}: {e}"))).is_ok();
    let done = if off { book().bar_off(&overlay.bar(), write) } else { book().bar_back(&overlay.bar(), write) };
    done.and_then(|()| book().set_off(off)).map_err(|x| x.code().to_string())?;
    crate::diag::note(if off { "other overlays: off" } else { "other overlays: as before" });
    Ok(view(app))
}

#[tauri::command]
pub async fn overlay_info(app: AppHandle) -> Result<View, String> {
    tauri::async_runtime::spawn_blocking(move || view(&app)).await.map_err(|e| e.to_string())
}

/// Switches them off, or puts back what was there before. Errors: `busy`, those of `hex_accounts::steamswitch::SwitchError` and of
/// `hex_overlays::change::Refused`.
#[tauri::command]
pub async fn overlay_set(app: AppHandle, off: bool) -> Result<View, String> {
    if crate::devenv::is_set("HEX_DRY_RUN") {
        return Err("dry-run".into());
    }
    let only = only_one()?;
    tauri::async_runtime::spawn_blocking(move || {
        let _only = only;
        set(&app, off)
    })
    .await
    .map_err(|e| e.to_string())?
}
