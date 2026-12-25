//! "Shelves from Steam": favourites, hidden games and collections of the account Steam is signed in with, added to the library on a press.
//! The files are read by `hex_platform::steam::collections`, what changes is decided in `hex_store` (`shelves.rs`). They are read when the
//! page opens and again at the press, never in the background, and nothing is written into Steam's folder.

use crate::state::AppState;
use crate::steamswitch::{active_steam_id, env};
use hex_accounts::steamswitch::{account_id, SteamEnv};
use hex_platform::steam::collections::{self, SteamShelves};
use hex_store::{ShelvesPreview, Taken};
use tauri::{AppHandle, Manager};

type CmdResult<T> = Result<T, String>;

fn shelves(app: &AppHandle) -> Option<SteamShelves> {
    let account = account_id(&active_steam_id(app)?)?;
    collections::read(&env(app)?.root(), account)
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> CmdResult<T> + Send + 'static) -> CmdResult<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

/// What could be added; `null` when there is nothing.
#[tauri::command]
pub async fn steam_shelves_preview(app: AppHandle) -> CmdResult<Option<ShelvesPreview>> {
    blocking(move || {
        let Some(s) = shelves(&app) else { return Ok(None) };
        let p = app.state::<AppState>().store.lock().map_err(|e| e.to_string())?.shelves_preview(&s);
        Ok(Some(p).filter(|p| p.favorites + p.hidden + p.collections.len() > 0))
    })
    .await
}

#[tauri::command]
pub async fn steam_shelves_take(app: AppHandle) -> CmdResult<Taken> {
    blocking(move || {
        let s = shelves(&app).ok_or("no-shelves")?;
        let t = app.state::<AppState>().store.lock().map_err(|e| e.to_string())?.take_shelves(&s).map_err(|e| e.to_string())?;
        crate::commands::emit_library_changed(&app)?;
        Ok(t)
    })
    .await
}

/// Takes back what the last press added; returns how many games it was.
#[tauri::command]
pub async fn steam_shelves_undo(app: AppHandle) -> CmdResult<usize> {
    blocking(move || {
        let n = app.state::<AppState>().store.lock().map_err(|e| e.to_string())?.undo_shelves().map_err(|e| e.to_string())?;
        crate::commands::emit_library_changed(&app)?;
        Ok(n)
    })
    .await
}
