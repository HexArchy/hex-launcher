//! Commands for what API 2 added: events, stores provided by addons, and developer mode (docs/addons.md). The rules live in `hex-addons`.

use crate::state::AppState;
use hex_addons::dev::Reload;
use hex_addons::host::Broken;
use hex_addons::lint::Report;
use hex_addons::logs::Line;
use hex_addons::{ApiError, InstallOutcome};
use serde::Serialize;
use serde_json::Value;
use std::path::PathBuf;
use tauri::{AppHandle, Manager, State};

async fn blocking<T: Send + 'static>(app: AppHandle, f: impl FnOnce(&hex_addons::AddonHost) -> T + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || f(&app.state::<AppState>().addons)).await.map_err(|e| e.to_string())
}

fn path_of(s: &str) -> PathBuf {
    PathBuf::from(s.trim().trim_matches('"'))
}

/// Folders in the addons folder that Hex cannot use, with the reason.
#[tauri::command(async)]
pub fn addons_broken(state: State<'_, AppState>) -> Vec<Broken> {
    state.addons.broken()
}

#[derive(Serialize)]
pub struct Delivery {
    pub addon: String,
    pub data: Value,
}

/// Something happened: who may hear it, and what each addon gets. The UI hands it to their sandboxes.
#[tauri::command(async)]
pub fn addons_event(state: State<'_, AppState>, name: String, data: Value) -> Vec<Delivery> {
    let Ok(hidden) = state.store.lock().map(|s| s.hidden_ids()) else { return Vec::new() };
    state.addons.event_targets(&name, &data, &hidden).into_iter().map(|(addon, data)| Delivery { addon, data }).collect()
}

/// What a store of an addon answered, reduced to plain data (see `hex_addons::store`).
#[tauri::command(async)]
pub fn addons_store_answer(state: State<'_, AppState>, id: String, store: String, kind: String, value: Value) -> Result<Value, ApiError> {
    state.addons.store_answer(&id, &store, &kind, &value)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Drive {
    pub drive: String,
    pub free_bytes: Option<u64>,
}

/// Drives the user can choose for a store of an addon. The addon is given the letter and the free space of the chosen one, no path.
#[tauri::command]
pub async fn addons_drives() -> Result<Vec<Drive>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let sys = crate::platform::get();
        let free = |p: &std::path::Path| sys.system().free_bytes(p).ok().filter(|b| *b > 0);
        if cfg!(windows) {
            // a drive that reports no space (an empty card reader, a disc) is not a place for a game
            ('C'..='Z').filter_map(|c| Some(Drive { drive: format!("{c}:"), free_bytes: Some(free(std::path::Path::new(&format!("{c}:\\")))?) })).collect()
        } else {
            sys.paths().home_dir().map(|h| vec![Drive { drive: "~".into(), free_bytes: free(&h) }]).unwrap_or_default()
        }
    })
    .await
    .map_err(|e| e.to_string())
}

// ---- developer mode

#[tauri::command(async)]
pub fn addons_dev_get(state: State<'_, AppState>) -> bool {
    state.addons.dev_mode()
}

#[tauri::command(async)]
pub fn addons_dev_set(state: State<'_, AppState>, on: bool) {
    state.addons.set_dev_mode(on);
}

#[tauri::command]
pub async fn addons_dev_link(app: AppHandle, path: String) -> Result<InstallOutcome, String> {
    blocking(app, move |h| h.dev_link(&path_of(&path))).await?
}

/// A new addon from the template, written to a new or empty folder and loaded from there.
#[tauri::command]
pub async fn addons_dev_create(app: AppHandle, path: String, name: String) -> Result<InstallOutcome, String> {
    blocking(app, move |h| h.dev_create(&path_of(&path), &name)).await?
}

#[tauri::command]
pub async fn addons_dev_reload(app: AppHandle, id: String) -> Result<Reload, String> {
    blocking(app, move |h| h.dev_reload(&id)).await?
}

/// Reloads the linked folders whose files changed. The UI asks a few times a second while developer mode is on.
#[tauri::command]
pub async fn addons_dev_poll(app: AppHandle) -> Result<Vec<Reload>, String> {
    blocking(app, |h| h.dev_poll()).await
}

#[tauri::command]
pub async fn addons_dev_check(app: AppHandle, target: String) -> Result<Report, String> {
    blocking(app, move |h| h.dev_check(&target)).await?
}

#[derive(Serialize)]
pub struct Packed {
    pub folder: String,
    pub signed: bool,
}

/// Writes the `.hexaddon` file and what goes with it into `<source folder>-release`, signed when this computer has an author key.
#[tauri::command]
pub async fn addons_dev_pack(app: AppHandle, id: String) -> Result<Packed, String> {
    blocking(app, move |h| {
        let key = crate::addons_updates::author_key()?;
        h.dev_pack(&id, key.as_ref()).map(|(folder, p)| Packed { folder: folder.display().to_string(), signed: p.key.is_some() })
    })
    .await?
}

#[tauri::command(async)]
pub fn addons_dev_log(state: State<'_, AppState>, id: String, after: u64) -> Vec<Line> {
    state.addons.dev_log(&id, after)
}

#[tauri::command]
pub fn addons_dev_log_clear(state: State<'_, AppState>, id: String) {
    state.addons.dev_log_clear(&id);
}

/// A note of the sandbox host about an addon (a handler that threw, a slow answer), for its log.
#[tauri::command]
pub fn addons_dev_note(state: State<'_, AppState>, id: String, level: String, text: String) {
    state.addons.dev_note(&id, hex_addons::logs::level_of(&level), &text);
}
