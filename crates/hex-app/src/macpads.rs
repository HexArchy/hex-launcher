//! macOS: the controllers GameController.framework sees (any kind it supports: Xbox, DualSense, DualShock 4, Switch Pro,
//! MFi), with their battery, for the quiet line in Settings > Геймпад. Input itself goes through WebKit's Gamepad API (which
//! uses the same framework); this only reads names and charge. Empty on other systems.

use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MacPad {
    pub name: String,
    /// Charge 0..100 when the controller reports one.
    pub battery: Option<u8>,
    pub charging: bool,
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code, reason = "GameController getters are plain Objective-C property reads; called on the main thread")]
fn read() -> Vec<MacPad> {
    use objc2_game_controller::{GCController, GCDevice, GCDeviceBatteryState};
    // SAFETY: `controllers` and the property getters below only read state the framework owns; `mac_pads` runs this on the
    // main thread, as GameController expects, and every returned object is retained for as long as it is used here.
    unsafe {
        GCController::controllers()
            .iter()
            .map(|c| {
                let name = c.vendorName().map(|s| s.to_string()).filter(|s| !s.trim().is_empty()).unwrap_or_else(|| c.productCategory().to_string());
                let (battery, charging) = match c.battery() {
                    Some(b) => {
                        let (level, state) = (b.batteryLevel(), b.batteryState());
                        let known = state != GCDeviceBatteryState::Unknown && (0.0..=1.0).contains(&level);
                        (known.then(|| (level * 100.0).round() as u8), state == GCDeviceBatteryState::Charging)
                    }
                    None => (None, false),
                };
                MacPad { name, battery, charging }
            })
            .collect()
    }
}

/// Connected controllers (read on the main thread, as the framework expects).
#[tauri::command]
pub async fn mac_pads(app: tauri::AppHandle) -> Vec<MacPad> {
    #[cfg(target_os = "macos")]
    {
        let (tx, rx) = std::sync::mpsc::channel();
        if app
            .run_on_main_thread(move || {
                let _ = tx.send(read());
            })
            .is_err()
        {
            return Vec::new();
        }
        tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(std::time::Duration::from_secs(2)).unwrap_or_default()).await.unwrap_or_default()
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = app;
        Vec::new()
    }
}
