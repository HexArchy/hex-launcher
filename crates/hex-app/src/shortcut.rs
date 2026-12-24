//! A shortcut to one game on the desktop. It starts Hex with `--play=<id>` and nothing else, so the start goes the way of every start in
//! Hex: the PIN, a child's rules, hidden games, launch options, time played. `stream::host` reads the argument.

use crate::state::AppState;
use crate::stream::host::{good_id, FLAG_PLAY};
use hex_platform::shortcut::Shortcut;
use std::path::Path;
use tauri::{AppHandle, Manager};

const ICONS: &str = "shortcuts";
const SIDE: u32 = 256;
/// Used when the game has no picture at all: Hex's own.
const HEX_ICON: &[u8] = include_bytes!("../icons/128x128@2x.png");

/// Answers the name of the file. Only for games Hex may name outside of itself: a hidden one gets none.
#[tauri::command]
pub async fn shortcut_make(app: AppHandle, id: String) -> Result<String, String> {
    crate::sync::blocking(move || {
        let (game, icons) = {
            let state = app.state::<AppState>();
            let st = state.store.lock().map_err(|e| e.to_string())?;
            let may = good_id(&id) && st.listable_installed().contains(&id);
            (may.then(|| st.game(&id)).flatten().ok_or("unknown game")?, st.paths().root.join(ICONS))
        };
        // a small icon is a grey smudge on today's desktops: rather the art, and the small one before nothing
        let icon = [(&game.icon, 64), (&game.square, 64), (&game.cover, 64), (&game.icon, 1)]
            .into_iter()
            .find_map(|(p, least)| hex_store::images::square_png(Path::new(p.as_ref()?), SIDE, least))
            .unwrap_or_else(|| HEX_ICON.to_vec());
        let exe = hex_platform::app_exe().map_err(|e| e.to_string())?;
        let arg = format!("{FLAG_PLAY}{id}");
        let cut = Shortcut { name: &game.title, exe: &exe, arg: &arg, icon: &icon, icons: &icons };
        if crate::devenv::is_set("HEX_DRY_RUN") {
            return Ok(hex_platform::shortcut::file_name(cut.name));
        }
        let p = crate::platform::get();
        let desktop = p.folders().known().desktop.ok_or("no desktop folder")?;
        let file = p.shortcuts().place(&desktop, &cut).map_err(|e| {
            crate::diag::step(&format!("no shortcut: {e}"));
            e.to_string()
        })?;
        Ok(file.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())
    })
    .await
}
