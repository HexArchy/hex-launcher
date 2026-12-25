use crate::{Game, LauncherInfo, Source};
use serde::{Deserialize, Serialize};

/// Tauri event names.
pub const EVENT_LIBRARY_CHANGED: &str = "library-changed";
/// Newer details of a game are on disk: `{id, kind}`, `kind` is `details` or `reviews`.
pub const EVENT_DETAILS_UPDATED: &str = "details-updated";
pub const EVENT_GAME_STATE: &str = "game-state";
pub const EVENT_COMPONENT_PROGRESS: &str = "component-progress";
pub const EVENT_ACCOUNT_CHANGED: &str = "account-changed";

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
    /// User collection names (also the empty ones), in creation order.
    #[serde(default)]
    pub collections: Vec<String>,
    /// Smart collections (saved library filters), in creation order.
    #[serde(default)]
    pub smart: Vec<SmartCollection>,
}

/// A saved library filter that updates itself. `rules` is an open map (see "Smart collections" in docs/ARCHITECTURE.md):
/// a rule a build does not know is ignored and kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmartCollection {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub rules: serde_json::Map<String, serde_json::Value>,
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
    /// Hex noticed the game, it did not start it. Left out otherwise.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub outside: bool,
}

/// Launcher bar entries in `Source::ALL` order for every source that is installed or has games. Custom, Thirdparty, Emulators, Heroic,
/// Lutris, CrossOver and Minecraft instances show only with games; Hydra, itch.io, Amazon, Rockstar and the small launchers with games or an install. Hidden games are not counted.
pub fn summarize_launchers(games: &[Game], detected: &[(Source, LauncherInfo)]) -> Vec<LauncherSummary> {
    Source::ALL
        .iter()
        .filter_map(|&src| {
            // a tile with copies from two stores is a game of both
            let mine = games.iter().filter(|g| !g.hidden).filter_map(|g| match g.source == src {
                true => Some(g.installed),
                false => g.copies.iter().filter(|c| c.source == src).map(|c| c.installed).reduce(|a, b| a || b),
            });
            let game_count = mine.clone().count() as u32;
            let installed_count = mine.filter(|installed| *installed).count() as u32;
            let launcher_installed = detected.iter().any(|(s, i)| *s == src && i.installed);
            if (matches!(src, Source::Custom | Source::Thirdparty | Source::Emulators | Source::Heroic | Source::Lutris | Source::Crossover | Source::Prism)
                && game_count == 0)
                || ((src.is_small() || matches!(src, Source::Hydra | Source::Itch | Source::Amazon | Source::Rockstar))
                    && game_count == 0
                    && !launcher_installed)
            {
                return None;
            }
            Some(LauncherSummary { source: src, name: src.display_name().to_string(), installed: launcher_installed, game_count, installed_count })
        })
        .collect()
}

/// Event with the progress of the "preparing" step (scan, art), payload [`PrepareState`].
pub const EVENT_PREPARE_PROGRESS: &str = "prepare-progress";

fn text_scale_default() -> u32 {
    100
}

/// Facts about this PC and this install that the setup wizard needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Environment {
    pub version: String,
    /// The language of the system when Hex speaks it (a code of [`crate::Lang`]), else `en`.
    pub system_language: String,
    /// How the system writes the time: `h23`, `h12`, or a locale that has the answer (`en-DE`); empty where it cannot be known.
    #[serde(default)]
    pub clock: String,
    /// Text size the user chose in the OS, in percent (Windows: Accessibility > Text size, 100..=225); 100 where it is not known.
    #[serde(default = "text_scale_default")]
    pub text_scale: u32,
    /// The desktop asks for more contrast (Linux; elsewhere the page's own media query tells).
    #[serde(default)]
    pub high_contrast: bool,
    /// Diagonal of the built-in screen in mm when it is the only one that is on (the text size of the first start), else nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panel_mm: Option<u32>,
    /// The computer runs from its battery (later changes: the event `power-source`).
    #[serde(default)]
    pub on_battery: bool,
    /// `vulkan-1.dll` is present (the optional AI enhancer needs it).
    pub vulkan: bool,
    pub data_dir: String,
    /// Data lives next to the executable.
    pub portable: bool,
    pub installed_game_count: u32,
    /// This session runs WebView2 without the Chromium sandbox (a last resort; never remembered, shown in Settings).
    #[serde(default)]
    pub sandbox_off: bool,
}

/// One launcher as the wizard shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LauncherDetection {
    pub source: Source,
    pub name: String,
    pub installed: bool,
    pub game_count: u32,
    pub installed_count: u32,
    pub enabled: bool,
    pub error: Option<String>,
}

/// Is a Playnite library importable on this PC (`reason`: `ok`, `no-playnite`, `no-exporter`, `no-powershell`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayniteInfo {
    pub found: bool,
    pub data_dir: Option<String>,
    pub reason: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayniteImportReport {
    pub imported: u32,
    pub matched: u32,
    pub unmatched: u32,
    pub duplicates: u32,
    pub images_copied: u32,
    pub images_failed: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PreparePhase {
    Idle,
    Scanning,
    Art,
    Done,
}

/// Progress of the wizard's last step (event `prepare-progress`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrepareState {
    pub phase: PreparePhase,
    pub done: u32,
    /// 0 = unknown.
    pub total: u32,
    pub label: Option<String>,
    pub offline: bool,
    pub error: Option<String>,
}

impl PrepareState {
    pub fn idle() -> Self {
        PrepareState { phase: PreparePhase::Idle, done: 0, total: 0, label: None, offline: false, error: None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ScannedGame, UserState};

    fn g(src: Source, id: &str, inst: bool, hidden: bool) -> Game {
        Game::merge(ScannedGame::new(src, id, id, inst), &UserState { hidden, ..Default::default() })
    }

    #[test]
    fn a_game_from_two_stores_counts_for_both() {
        let mut two = g(Source::Steam, "1", true, false);
        let copy = |source, id: &str, installed| crate::CopyRef { id: id.into(), source, installed, away: false };
        two.copies = vec![copy(Source::Steam, "steam:1", true), copy(Source::Gog, "gog:1", false), copy(Source::Gog, "gog:2", true)];
        let count = |games: &[Game], src| summarize_launchers(games, &[]).into_iter().find(|l| l.source == src).map(|l| (l.game_count, l.installed_count));
        assert_eq!(count(&[two.clone()], Source::Steam), Some((1, 1)));
        assert_eq!(count(&[two.clone()], Source::Gog), Some((1, 1)));
        assert_eq!(count(&[two.clone()], Source::Epic), Some((0, 0)));
        two.hidden = true;
        assert_eq!(count(&[two], Source::Gog), Some((0, 0)));
    }

    #[test]
    fn counts() {
        let games =
            vec![g(Source::Steam, "1", true, false), g(Source::Steam, "2", false, false), g(Source::Steam, "3", true, true), g(Source::Epic, "a", true, false)];
        let det = vec![(Source::Steam, LauncherInfo { installed: true, exe: None })];
        let s = summarize_launchers(&games, &det);
        assert_eq!(s.len(), 8);
        assert_eq!(s[0].source, Source::Steam);
        assert_eq!((s[0].game_count, s[0].installed_count, s[0].installed), (2, 1, true));
        assert_eq!((s[1].game_count, s[1].installed), (1, false));
        assert!(s.iter().all(|x| x.source != Source::Custom));
        assert!(s.iter().all(|x| x.source != Source::Thirdparty), "the third-party tile appears only once a group is found");
        let mc = vec![g(Source::Thirdparty, "minecraft", true, false)];
        assert!(summarize_launchers(&mc, &[]).iter().any(|x| x.source == Source::Thirdparty && x.game_count == 1));
        assert!(s.iter().all(|x| x.source != Source::Hydra), "Hydra stays out of the bar when it is not installed and has no games");
        let det_h = vec![(Source::Hydra, LauncherInfo { installed: true, exe: None })];
        assert!(summarize_launchers(&[], &det_h).iter().any(|x| x.source == Source::Hydra));
        let imported = vec![g(Source::Hydra, "steam:1", true, false)];
        assert!(summarize_launchers(&imported, &[]).iter().any(|x| x.source == Source::Hydra));
    }

    #[test]
    fn event_wire() {
        let e = GameStateEvent { id: "steam:1".into(), state: GameRunState::Launching, outside: false };
        assert_eq!(serde_json::to_value(&e).unwrap(), serde_json::json!({"id":"steam:1","state":"launching"}));
        let l = LauncherSummary { source: Source::BattleNet, name: "Battle.net".into(), installed: true, game_count: 1, installed_count: 1 };
        let v = serde_json::to_value(&l).unwrap();
        assert_eq!(v["gameCount"], 1);
        assert_eq!(v["installedCount"], 1);
        assert_eq!(v["source"], "battlenet");
    }
}
