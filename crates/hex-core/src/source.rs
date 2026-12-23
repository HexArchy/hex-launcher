use crate::{Game, LaunchCmd, ScannedGame};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Which launcher a game belongs to. Wire form: lowercase (`"battlenet"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Steam,
    Epic,
    Ea,
    Riot,
    Gog,
    Ubisoft,
    BattleNet,
    /// Xbox app, PC Game Pass and Microsoft Store games.
    Xbox,
    Itch,
    Amazon,
    Rockstar,
    /// VK Play Game Center. This one and the next seven: `hex-sources::more`.
    VkPlay,
    /// Wargaming.net Game Center.
    Wargaming,
    /// Lesta Game Center.
    Lesta,
    Hoyoplay,
    Humble,
    Indiegala,
    Gamejolt,
    /// Legacy Games.
    Legacy,
    /// Minecraft instances of Prism Launcher and MultiMC that were played.
    Prism,
    Hydra,
    /// Heroic Games Launcher (Linux, macOS): the games it brings that no store source covers (Amazon, sideloaded).
    Heroic,
    /// Lutris (Linux): wine / native / emulator games.
    Lutris,
    /// CrossOver and Whisky bottles (macOS): Windows games in Wine prefixes, see `hex-sources::bottles`.
    Crossover,
    /// A game family played through several third-party launchers (Minecraft): one tile per detected group, see `thirdparty.rs`.
    Thirdparty,
    /// Games of the console emulators found on this computer; the console is `Game::system`. See `hex-sources::emulators`.
    Emulators,
    Custom,
}

impl Source {
    /// Every source, in launcher-bar order (Custom last).
    pub const ALL: [Source; 27] = [
        Source::Steam,
        Source::Epic,
        Source::Ea,
        Source::Riot,
        Source::Gog,
        Source::BattleNet,
        Source::Ubisoft,
        Source::Xbox,
        Source::Itch,
        Source::Amazon,
        Source::Rockstar,
        Source::VkPlay,
        Source::Wargaming,
        Source::Lesta,
        Source::Hoyoplay,
        Source::Humble,
        Source::Indiegala,
        Source::Gamejolt,
        Source::Legacy,
        Source::Prism,
        Source::Hydra,
        Source::Heroic,
        Source::Lutris,
        Source::Crossover,
        Source::Thirdparty,
        Source::Emulators,
        Source::Custom,
    ];

    /// Lowercase wire / id-prefix form.
    pub fn as_str(self) -> &'static str {
        match self {
            Source::Steam => "steam",
            Source::Epic => "epic",
            Source::Ea => "ea",
            Source::Riot => "riot",
            Source::Gog => "gog",
            Source::Ubisoft => "ubisoft",
            Source::BattleNet => "battlenet",
            Source::Xbox => "xbox",
            Source::Itch => "itch",
            Source::Amazon => "amazon",
            Source::Rockstar => "rockstar",
            Source::VkPlay => "vkplay",
            Source::Wargaming => "wargaming",
            Source::Lesta => "lesta",
            Source::Hoyoplay => "hoyoplay",
            Source::Humble => "humble",
            Source::Indiegala => "indiegala",
            Source::Gamejolt => "gamejolt",
            Source::Legacy => "legacy",
            Source::Prism => "prism",
            Source::Hydra => "hydra",
            Source::Heroic => "heroic",
            Source::Lutris => "lutris",
            Source::Crossover => "crossover",
            Source::Thirdparty => "thirdparty",
            Source::Emulators => "emulators",
            Source::Custom => "custom",
        }
    }

    pub fn parse(s: &str) -> Option<Source> {
        Source::ALL.iter().copied().find(|x| x.as_str() == s)
    }

    /// Name shown in the UI (Russian where a translation makes sense).
    pub fn display_name(self) -> &'static str {
        match self {
            Source::Steam => "Steam",
            Source::Epic => "Epic",
            Source::Ea => "EA",
            Source::Riot => "Riot",
            Source::Gog => "GOG",
            Source::Ubisoft => "Ubisoft",
            Source::BattleNet => "Battle.net",
            Source::Xbox => "Xbox",
            Source::Itch => "itch.io",
            Source::Amazon => "Amazon Games",
            Source::Rockstar => "Rockstar",
            Source::VkPlay => "VK Play",
            Source::Wargaming => "Wargaming",
            Source::Lesta => "Lesta Games",
            Source::Hoyoplay => "HoYoPlay",
            Source::Humble => "Humble App",
            Source::Indiegala => "IndieGala",
            Source::Gamejolt => "Game Jolt",
            Source::Legacy => "Legacy Games",
            Source::Prism => "Minecraft (Prism, MultiMC)",
            Source::Hydra => "Hydra",
            Source::Heroic => "Heroic",
            Source::Lutris => "Lutris",
            Source::Crossover => "CrossOver",
            Source::Thirdparty => "Сторонние лаунчеры",
            Source::Emulators => "Эмуляторы",
            Source::Custom => "Свои",
        }
    }

    /// The launchers of `hex-sources::more`: they show only where they are found, and Hex has no account or download of theirs.
    pub fn is_small(self) -> bool {
        matches!(
            self,
            Source::VkPlay
                | Source::Wargaming
                | Source::Lesta
                | Source::Hoyoplay
                | Source::Humble
                | Source::Indiegala
                | Source::Gamejolt
                | Source::Legacy
                | Source::Prism
        )
    }

    /// Stable game id: `"<source>:<native id>"`, e.g. `steam:578080`.
    pub fn make_id(self, native_id: &str) -> String {
        format!("{}:{}", self.as_str(), native_id)
    }
}

/// Result of probing for a launcher on this machine.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LauncherInfo {
    pub installed: bool,
    /// Path of the launcher executable if known.
    pub exe: Option<PathBuf>,
}

/// Errors a source adapter may return. Stringly on purpose: cloneable and wire-safe.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize, Deserialize)]
#[serde(tag = "kind", content = "message", rename_all = "camelCase")]
pub enum SourceError {
    #[error("launcher is not installed")]
    NotInstalled,
    #[error("not supported: {0}")]
    Unsupported(String),
    #[error("io error: {0}")]
    Io(String),
    #[error("parse error: {0}")]
    Parse(String),
    #[error("{0}")]
    Other(String),
}

impl From<std::io::Error> for SourceError {
    fn from(e: std::io::Error) -> Self {
        SourceError::Io(e.to_string())
    }
}

/// Adapter for one launcher. Implementations are read-only with respect to the launcher's files,
/// never read tokens/cookies/passwords, never execute anything: they only describe commands.
pub trait LibrarySource: Send + Sync {
    fn id(&self) -> Source;
    /// Cheap probe (registry / file existence). Must not fail.
    fn detect(&self) -> LauncherInfo;
    /// Enumerate games (installed and, where knowable offline, owned-but-not-installed).
    fn scan(&self) -> Result<Vec<ScannedGame>, SourceError>;
    /// How to start an installed game.
    fn launch_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError>;
    /// How to ask the launcher to install a game (usually a URI that opens the install dialog).
    fn install_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError>;
    /// How to open the launcher itself.
    fn open_launcher_cmd(&self) -> Result<LaunchCmd, SourceError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_names_match_as_str() {
        for s in Source::ALL {
            let json = serde_json::to_string(&s).unwrap();
            assert_eq!(json, format!("\"{}\"", s.as_str()));
            assert_eq!(Source::parse(s.as_str()), Some(s));
        }
        assert_eq!(Source::parse("nope"), None);
    }

    #[test]
    fn ids() {
        assert_eq!(Source::Steam.make_id("578080"), "steam:578080");
        assert_eq!(Source::BattleNet.make_id("wow"), "battlenet:wow");
    }

    #[test]
    fn error_roundtrip() {
        let e = SourceError::Parse("bad".into());
        let j = serde_json::to_string(&e).unwrap();
        assert_eq!(serde_json::from_str::<SourceError>(&j).unwrap(), e);
    }
}
