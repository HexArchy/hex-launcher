use crate::{Game, LauncherInfo, Source};
use serde::{Deserialize, Serialize};

/// Tauri event names.
pub const EVENT_LIBRARY_CHANGED: &str = "library-changed";
pub const EVENT_GAME_STATE: &str = "game-state";
pub const EVENT_COMPONENT_PROGRESS: &str = "component-progress";

/// One entry of the launcher bar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LauncherSummary {
    pub source: Source,
    pub name: String,
    /// The launcher itself is installed on this PC.
    pub installed: bool,
    pub game_count: u32,
    pub installed_count: u32,
}

/// Return value of `get_library` / `refresh` and payload of `library-changed`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryPayload {
    pub games: Vec<Game>,
    pub launchers: Vec<LauncherSummary>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GameRunState {
    Launching,
    Running,
    Stopped,
}

/// Payload of the `game-state` event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameStateEvent {
    pub id: String,
    pub state: GameRunState,
}

/// Build the launcher bar data. One entry per source that either was detected as installed or has
/// games (Custom only when it has games), in `Source::ALL` order. Hidden games are not counted.
pub fn summarize_launchers(games: &[Game], detected: &[(Source, LauncherInfo)]) -> Vec<LauncherSummary> {
    Source::ALL
        .iter()
        .filter_map(|&src| {
            let mine = games.iter().filter(|g| g.source == src && !g.hidden);
            let game_count = mine.clone().count() as u32;
            let installed_count = mine.filter(|g| g.installed).count() as u32;
            let launcher_installed = detected.iter().any(|(s, i)| *s == src && i.installed);
            if src == Source::Custom && game_count == 0 {
                return None;
            }
            Some(LauncherSummary {
                source: src,
                name: src.display_name().to_string(),
                installed: launcher_installed,
                game_count,
                installed_count,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ScannedGame, UserState};

    fn g(src: Source, id: &str, inst: bool, hidden: bool) -> Game {
        Game::merge(
            ScannedGame::new(src, id, id, inst),
            &UserState { hidden, ..Default::default() },
        )
    }

    #[test]
    fn counts() {
        let games = vec![
            g(Source::Steam, "1", true, false),
            g(Source::Steam, "2", false, false),
            g(Source::Steam, "3", true, true),
            g(Source::Epic, "a", true, false),
        ];
        let det = vec![(Source::Steam, LauncherInfo { installed: true, exe: None })];
        let s = summarize_launchers(&games, &det);
        assert_eq!(s.len(), 7);
        assert_eq!(s[0].source, Source::Steam);
        assert_eq!((s[0].game_count, s[0].installed_count, s[0].installed), (2, 1, true));
        assert_eq!((s[1].game_count, s[1].installed), (1, false));
        assert!(s.iter().all(|x| x.source != Source::Custom));
    }

    #[test]
    fn event_wire() {
        let e = GameStateEvent { id: "steam:1".into(), state: GameRunState::Launching };
        assert_eq!(serde_json::to_value(&e).unwrap(), serde_json::json!({"id":"steam:1","state":"launching"}));
        let l = LauncherSummary { source: Source::BattleNet, name: "Battle.net".into(), installed: true, game_count: 1, installed_count: 1 };
        let v = serde_json::to_value(&l).unwrap();
        assert_eq!(v["gameCount"], 1);
        assert_eq!(v["installedCount"], 1);
        assert_eq!(v["source"], "battlenet");
    }
}
