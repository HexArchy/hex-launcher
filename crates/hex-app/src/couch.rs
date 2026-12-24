//! The system menu (R3 / F10): volume and output, batteries, network, sleep / restart / shut down.
//! With `HEX_DRY_RUN` everything that would change the PC goes to an in-memory stand-in.

use crate::state::AppState;
use hex_platform::couch::{AudioState, Battery, DryRun, Network, PadBattery, PowerAbilities, PowerAction};
use hex_platform::{AudioControl, PowerControl};
use serde::Serialize;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

fn dry() -> Option<&'static DryRun> {
    static DRY: OnceLock<DryRun> = OnceLock::new();
    crate::devenv::is_set("HEX_DRY_RUN").then(|| DRY.get_or_init(DryRun::default))
}

fn audio() -> &'static dyn AudioControl {
    match dry() {
        Some(d) => d,
        None => crate::platform::get().audio(),
    }
}

fn power() -> &'static dyn PowerControl {
    match dry() {
        Some(d) => d,
        None => crate::platform::get().power(),
    }
}

/// For the phone page (phone.rs): the same sound and power as the system menu, the stand-in included.
pub(crate) fn sound() -> Option<AudioState> {
    audio().state().ok()
}
pub(crate) fn abilities() -> PowerAbilities {
    power().abilities()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CouchStatus {
    /// None: no sound device, or no way to control it.
    audio: Option<AudioState>,
    battery: Option<Battery>,
    network: Option<Network>,
    pads: Vec<PadBattery>,
    power: PowerAbilities,
    later: crate::awake::Later,
}

#[tauri::command]
pub async fn couch_status(app: AppHandle) -> Result<CouchStatus, String> {
    let mac = crate::macpads::mac_pads(app).await;
    tauri::async_runtime::spawn_blocking(move || {
        let status = crate::platform::get().status();
        let mut pads = status.pads();
        pads.extend(mac.into_iter().filter(|p| p.battery.is_some()).map(|p| PadBattery {
            name: p.name,
            percent: p.battery,
            level: None,
            charging: p.charging,
        }));
        CouchStatus {
            audio: audio().state().ok(),
            battery: status.battery(),
            network: status.network(),
            pads,
            power: power().abilities(),
            later: crate::awake::later(),
        }
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn couch_volume(volume: Option<u8>, muted: Option<bool>) -> Result<(), String> {
    if let Some(v) = volume {
        audio().set_volume(v).map_err(|e| e.to_string())?;
    }
    if let Some(m) = muted {
        audio().set_muted(m).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Switches the default output; the answer is the new state, because every output has its own volume.
#[tauri::command(async)]
pub fn couch_output(id: String) -> Result<AudioState, String> {
    audio().set_output(&id).and_then(|()| audio().state()).map_err(|e| e.to_string())
}

/// Shows the system's Bluetooth page, where the user pairs a new game pad.
#[tauri::command(async)]
pub fn bluetooth_open() -> Result<(), String> {
    if dry().is_some() {
        return Ok(());
    }
    crate::platform::get().bluetooth().open().map_err(|e| e.to_string())
}

/// The second line of defence behind the UI's question: `with_game` must be set while a game runs, and one request is enough.
fn may_run(game_active: bool, with_game: bool, since_last: Option<Duration>) -> Result<(), &'static str> {
    if game_active && !with_game {
        return Err("a game is running");
    }
    if since_last.is_some_and(|d| d < Duration::from_secs(5)) {
        return Err("already asked");
    }
    Ok(())
}

#[tauri::command(async)]
pub fn couch_power(app: AppHandle, action: PowerAction, with_game: bool) -> Result<(), String> {
    carry_out(&app, action, with_game)
}

/// Also for the sleep that was planned (awake.rs).
pub(crate) fn carry_out(app: &AppHandle, action: PowerAction, with_game: bool) -> Result<(), String> {
    let state = app.state::<AppState>();
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    {
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        may_run(state.launch.any_active(), with_game, last.map(|t| t.elapsed()))?;
        *last = Some(Instant::now());
    }
    crate::diag::step(&format!("system menu: {action:?}{}", if dry().is_some() { " (dry run)" } else { "" }));
    if let Ok(Err(e)) = state.store.lock().map(|s| s.flush()) {
        crate::diag::step(&format!("library save before {action:?} failed: {e}"));
    }
    if action != PowerAction::Sleep {
        crate::sysmod::restore_display();
    }
    power().run(action).map_err(|e| {
        crate::diag::step(&format!("{action:?} failed: {e}"));
        if action != PowerAction::Sleep {
            crate::sysmod::display_again(app);
        }
        e.to_string()
    })?;
    // leave the way Quit does, so a running game is recorded before the system ends the process
    if action != PowerAction::Sleep && dry().is_none() {
        crate::sysmod::quit(app);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_running_game_needs_a_yes_and_repeats_are_dropped() {
        assert!(may_run(false, false, None).is_ok());
        assert!(may_run(true, false, None).is_err());
        assert!(may_run(true, true, None).is_ok());
        assert!(may_run(false, false, Some(Duration::from_millis(300))).is_err());
        assert!(may_run(false, false, Some(Duration::from_secs(60))).is_ok());
    }
}
