//! "Hex in your Steam library": the commands. Files, order of steps and tests are in `hex_accounts::steamentry`; this file names the
//! program and brings its pictures (`steam/`, drawn by `tools/steam-art.mjs`). Steam is reached through the account switcher's
//! [`crate::steamswitch::RealEnv`], which never closes, starts or writes anything under `cargo test`.

use crate::steamswitch::{self as switcher, client, env};
use hex_accounts::steamentry::{self as entry, EntryView, Picture, Program};
use hex_accounts::steamswitch::{SteamEnv, SHUTDOWN_WAIT};
use tauri::AppHandle;

macro_rules! picture {
    ($place:literal, $name:literal, $ending:literal) => {
        Picture { place: $place, ending: $ending, bytes: include_bytes!(concat!("../steam/", $name, ".", $ending)) }
    };
}
const ART: [Picture; 5] = [
    picture!("p", "cover", "jpg"),
    picture!("", "wide", "jpg"),
    picture!("_hero", "hero", "jpg"),
    picture!("_logo", "logo", "png"),
    picture!("_icon", "icon", "png"),
];

fn with_hex<T>(run: impl FnOnce(&Program) -> T) -> Result<T, String> {
    let exe = hex_platform::app_exe().map_err(|e| e.to_string())?;
    // full screen from the start: Steam opens it on a television or a handheld
    Ok(run(&Program { name: crate::vibepollo::APP_NAME, exe: &exe, options: crate::vibepollo::FLAG_BIG, art: &ART }))
}

/// Nothing to offer without Steam, and none where Steam has to stay up (Game Mode, or Steam started Hex).
fn status(app: &AppHandle) -> EntryView {
    let Some(e) = env(app).filter(|_| !client().is_our_host()) else { return EntryView::default() };
    with_hex(|p| entry::view(&e, p)).unwrap_or_default()
}

fn change(app: &AppHandle, add: bool) -> Result<EntryView, String> {
    let e = env(app).ok_or("no-steam")?;
    if client().is_our_host() {
        return Err("no-steam".into());
    }
    if switcher::steam_game_active(app) {
        return Err("game-running".into());
    }
    if e.running() {
        crate::prompts::expect(app, hex_core::Source::Steam, None, crate::prompts::watch::Why::Restart);
    }
    with_hex(|p| if add { entry::add(&e, p, SHUTDOWN_WAIT) } else { entry::remove(&e, p, SHUTDOWN_WAIT) })?.map_err(|x| x.code().to_string())?;
    Ok(status(app))
}

#[tauri::command]
pub async fn steam_entry_status(app: AppHandle) -> Result<EntryView, String> {
    tauri::async_runtime::spawn_blocking(move || status(&app)).await.map_err(|e| e.to_string())
}

/// Add Hex to the library of the signed-in account, or take it off. Closes a running Steam and starts it again: the UI asks before.
#[tauri::command]
pub async fn steam_entry_set(app: AppHandle, on: bool) -> Result<EntryView, String> {
    if crate::devenv::is_set("HEX_DRY_RUN") {
        return Err("dry-run".into());
    }
    let _only = switcher::only_one()?;
    tauri::async_runtime::spawn_blocking(move || change(&app, on)).await.map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_picture_says_whose_it_is() {
        for a in ART {
            assert!(a.bytes[..256].windows(entry::MARK.len()).any(|w| w == entry::MARK), "{}", a.place);
            let png = a.bytes.starts_with(b"\x89PNG");
            assert_eq!(png, a.ending == "png");
            assert!(a.bytes.len() < 200_000);
        }
    }
}
