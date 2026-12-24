//! GeForce NOW as one more place to play from: the installed app, started at the game when the user has made a shortcut to it there,
//! else only opened (`hex_platform::geforcenow` says why). Hex cannot see such a game, so nothing is followed and no time is counted.

use super::CmdResult;
use crate::state::AppState;
use hex_core::Game;
use hex_platform::geforcenow::{CloudApp, Shortcut};
use hex_store::normalize_title;
use serde::Serialize;
use std::collections::HashSet;
use tauri::{AppHandle, Manager};

/// The app is here.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cloud {
    /// Tiles the user has a shortcut to.
    pub games: Vec<String>,
    /// A shortcut made in the app would be found.
    pub shortcuts: bool,
}

fn shortcut_to<'a>(app: &'a CloudApp, title: &str) -> Option<&'a Shortcut> {
    let want = normalize_title(title);
    app.shortcuts.iter().find(|s| !want.is_empty() && normalize_title(&s.title) == want)
}

fn tiles_with_shortcut(app: &CloudApp, tiles: &[(Game, Vec<String>)]) -> Vec<String> {
    let names: HashSet<String> = app.shortcuts.iter().map(|s| normalize_title(&s.title)).filter(|t| !t.is_empty()).collect();
    tiles.iter().filter(|(g, _)| names.contains(&normalize_title(&g.title))).map(|(g, _)| g.id.clone()).collect()
}

pub(super) fn view(state: &AppState) -> CmdResult<Option<Cloud>> {
    let play = crate::platform::get().cloud_play();
    let Some(app) = play.find() else { return Ok(None) };
    let games =
        if app.shortcuts.is_empty() { Vec::new() } else { tiles_with_shortcut(&app, &state.store.lock().map_err(|e| e.to_string())?.games_with_copies()) };
    Ok(Some(Cloud { games, shortcuts: play.makes_shortcuts() }))
}

/// Opens GeForce NOW for this tile. True: at the game itself, through the user's own shortcut. `noCloud`: the app is gone.
#[tauri::command]
pub async fn cloud_start(app: AppHandle, id: String) -> CmdResult<bool> {
    crate::sync::blocking(move || {
        let play = crate::platform::get().cloud_play();
        let found = play.find().ok_or("noCloud")?;
        let title = app.state::<AppState>().store.lock().map_err(|e| e.to_string())?.game(&id).ok_or("gone")?.title;
        let shortcut = shortcut_to(&found, &title);
        if !crate::devenv::is_set("HEX_DRY_RUN") {
            play.open(&found, shortcut).map_err(|e| e.to_string())?;
        }
        crate::diag::note(&format!("open GeForce NOW for {id} ({})", if shortcut.is_some() { "shortcut" } else { "app" }));
        Ok(shortcut.is_some())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_core::{ScannedGame, Source, UserState};

    #[test]
    fn a_shortcut_belongs_to_the_game_of_its_name() {
        let s = |t: &str| Shortcut { title: t.into(), file: format!("{t}.gfnpc").into() };
        let app = CloudApp { exe: "x".into(), shortcuts: vec![s("Baldurs Gate 3"), s("™")] };
        let tile = |id: &str, title: &str| (Game::merge(ScannedGame::new(Source::Steam, id, title, false), &UserState::default()), Vec::new());
        let tiles = [tile("1", "Baldur's Gate 3"), tile("2", "Baldur's Gate"), tile("3", "®")];
        assert_eq!(tiles_with_shortcut(&app, &tiles), ["steam:1"]);
        assert_eq!(shortcut_to(&app, "BALDUR'S GATE 3").map(|s| s.title.as_str()), Some("Baldurs Gate 3"));
        assert!(shortcut_to(&app, "Baldur's Gate").is_none() && shortcut_to(&app, "®").is_none());
    }
}
