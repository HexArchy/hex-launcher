//! Commands of the "Copies" screen: which store's copy of a game starts, and which copies share a tile (rules and tests: `hex_store` `copies.rs`).

use crate::commands::{emit_library_changed, CmdResult};
use crate::state::AppState;
use hex_store::{CopyInfo, Store, StoreError};
use tauri::{AppHandle, State};

fn change(app: &AppHandle, state: &AppState, f: impl FnOnce(&mut Store) -> Result<(), StoreError>) -> CmdResult<()> {
    let text = |e: &dyn std::fmt::Display| {
        eprintln!("[hex] copies: {e}");
        e.to_string()
    };
    state.store.lock().map_err(|e| text(&e)).and_then(|mut s| f(&mut s).map_err(|e| text(&e)))?;
    emit_library_changed(app)
}

#[tauri::command(async)]
pub fn game_copies(state: State<'_, AppState>, id: String) -> CmdResult<Vec<CopyInfo>> {
    Ok(state.store.lock().map_err(|e| e.to_string())?.copy_infos(&id))
}

/// `on: false` goes back to the automatic choice for the whole tile.
#[tauri::command(async)]
pub fn set_preferred_copy(app: AppHandle, state: State<'_, AppState>, id: String, on: bool) -> CmdResult<()> {
    change(&app, &state, |s| s.set_preferred_copy(&id, on))
}

#[tauri::command(async)]
pub fn separate_copy(app: AppHandle, state: State<'_, AppState>, id: String) -> CmdResult<()> {
    change(&app, &state, |s| s.separate_copy(&id))
}

#[tauri::command(async)]
pub fn join_games(app: AppHandle, state: State<'_, AppState>, id: String, other: String) -> CmdResult<()> {
    change(&app, &state, |s| s.join_games(&id, &other))
}
