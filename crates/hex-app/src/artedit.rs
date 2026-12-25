//! Commands of the "Name and pictures" screen: what the user changes about how any game looks (rules and tests: `hex_store` `useredits.rs`).
//!
//! The page never names a picture file: it is picked in the system dialog opened here, found on Steam by app id, or taken from the
//! gallery's own index (`media_set_backdrop`). Errors are codes the UI words (`ed.e.*`).

use crate::commands::{emit_library_changed, CmdResult};
use crate::customgames::pick_file;
use crate::state::AppState;
use hex_platform::desk::Files;
use hex_store::steamart::{self, FetchError, HttpFetcher};
use hex_store::{prepare_icon_from_cover, prepare_picture, read_picture, EditField, Store, StoreError};
use std::path::Path;
use tauri::{AppHandle, Manager};

fn text(e: impl std::fmt::Display) -> String {
    let s = e.to_string();
    eprintln!("[hex] name and pictures: {s}");
    s
}

fn change(app: &AppHandle, f: impl FnOnce(&mut Store) -> Result<(), StoreError>) -> CmdResult<()> {
    app.state::<AppState>().store.lock().map_err(text).and_then(|mut s| f(&mut s).map_err(text))?;
    emit_library_changed(app)
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> CmdResult<T> + Send + 'static) -> CmdResult<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(text)?
}

/// `file` is read, checked and copied into Hex's own folder; the original is never kept in use.
pub(crate) fn use_file(app: &AppHandle, id: &str, field: EditField, file: &Path) -> CmdResult<()> {
    let pic = read_picture(file).and_then(|b| prepare_picture(field, &b)).map_err(text)?;
    change(app, |s| s.set_user_picture(id, field, &pic))
}

/// `null`, an empty name or the launcher's own one brings the original back.
#[tauri::command(async)]
pub fn set_user_title(app: AppHandle, id: String, title: Option<String>) -> CmdResult<()> {
    change(&app, |s| s.set_user_title(&id, title.as_deref()))
}

/// Opens the system dialog and uses the picked picture; false when the user cancels.
#[tauri::command]
pub async fn pick_user_art(app: AppHandle, id: String, kind: EditField, title: String, filter: String, own: bool) -> CmdResult<bool> {
    let Some(file) = pick_file(&app, title, filter, Files::Pictures, own).await? else { return Ok(false) };
    blocking(move || use_file(&app, &id, kind, Path::new(&file))).await?;
    Ok(true)
}

/// Uses one picture of a Steam game found with `art_candidates`.
#[tauri::command]
pub async fn set_user_art_from_steam(app: AppHandle, id: String, kind: EditField, appid: u32) -> CmdResult<()> {
    let steam_root = steamart::steam_root_from(&app.state::<AppState>().sources);
    blocking(move || {
        let bytes = steamart::picture_of(&HttpFetcher::new().map_err(text)?, kind, appid, steam_root.as_deref()).map_err(|e| match e {
            FetchError::NotFound => "none".to_string(),
            FetchError::Net(e) => {
                text(e);
                "offline".to_string()
            }
        })?;
        let pic = if kind == EditField::Icon { prepare_icon_from_cover(&bytes) } else { prepare_picture(kind, &bytes) }.map_err(text)?;
        change(&app, |s| s.set_user_picture(&id, kind, &pic))
    })
    .await
}

/// One field back to the original, or all of them (`kind: null`).
#[tauri::command(async)]
pub fn reset_user_edit(app: AppHandle, id: String, kind: Option<EditField>) -> CmdResult<()> {
    change(&app, |s| s.reset_user_edit(&id, kind))
}
