use crate::{HeroArt, Source};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Play statuses a user can set (wire values).
pub const STATUSES: [&str; 4] = ["playing", "done", "planned", "dropped"];

/// Stable id string, `"<source>:<native id>"`.
pub type GameId = String;

/// What a source adapter reports about one game. No user state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannedGame {
    pub source: Source,
    /// Launcher-native id (Steam appid, Epic AppName, ...). Final id = `source.make_id(native_id)`.
    pub native_id: String,
    pub title: String,
    pub installed: bool,
    #[serde(default)]
    pub install_dir: Option<PathBuf>,
    #[serde(default)]
    pub size_bytes: Option<u64>,
    /// Playtime the launcher itself reports (Steam does); store keeps the max with its own tracking.
    #[serde(default)]
    pub playtime_secs: u64,
    /// Unix seconds.
    #[serde(default)]
    pub last_played: Option<i64>,
    /// Absolute paths of local images (never URLs).
    #[serde(default)]
    pub cover: Option<PathBuf>,
    #[serde(default)]
    pub hero: Option<PathBuf>,
    #[serde(default)]
    pub logo: Option<PathBuf>,
    #[serde(default)]
    pub icon: Option<PathBuf>,
    /// Executable file name or relative path inside install_dir that identifies the running game.
    #[serde(default)]
    pub exe_hint: Option<String>,
}

impl ScannedGame {
    pub fn new(source: Source, native_id: impl Into<String>, title: impl Into<String>, installed: bool) -> Self {
        ScannedGame {
            source,
            native_id: native_id.into(),
            title: title.into(),
            installed,
            install_dir: None,
            size_bytes: None,
            playtime_secs: 0,
            last_played: None,
            cover: None,
            hero: None,
            logo: None,
            icon: None,
            exe_hint: None,
        }
    }

    pub fn id(&self) -> GameId {
        self.source.make_id(&self.native_id)
    }
}

/// One played session recorded by the launch service.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub start: i64,
    pub secs: u64,
}

/// Everything the user (or tracking) owns about a game. Survives rescans.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserState {
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub hidden: bool,
    /// Play status: one of `STATUSES` (None = not set).
    #[serde(default)]
    pub status: Option<String>,
    /// Names of the user collections this game is in.
    #[serde(default)]
    pub collections: Vec<String>,
    /// Playtime tracked by Hex Launcher itself (sum of sessions plus imported).
    #[serde(default)]
    pub playtime_secs: u64,
    #[serde(default)]
    pub last_played: Option<i64>,
    #[serde(default)]
    pub sessions: Vec<Session>,
    /// Fields of a newer build, kept and written back (see `Settings::extra`).
    #[serde(flatten, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub extra: std::collections::BTreeMap<String, serde_json::Value>,
}

/// One copy behind a tile that has several (see [`Game::copies`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CopyRef {
    pub id: GameId,
    pub source: Source,
    pub installed: bool,
}

/// The merged game record sent to the UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Game {
    pub id: GameId,
    pub source: Source,
    pub title: String,
    pub installed: bool,
    /// Installed OR bought on a signed-in account (see "Accounts" in docs/ARCHITECTURE.md). Always true when `installed`.
    #[serde(default)]
    pub owned: bool,
    pub install_dir: Option<PathBuf>,
    pub size_bytes: Option<u64>,
    pub playtime_secs: u64,
    pub last_played: Option<i64>,
    pub cover: Option<PathBuf>,
    /// Square key art with the logo (Xbox box art, or composed from hero + logo) for the home-row tiles; the library keeps `cover`.
    #[serde(default)]
    pub square: Option<PathBuf>,
    pub hero: Option<PathBuf>,
    /// Every background candidate with its size, best first (`hero` is the first one). Empty when none is known.
    #[serde(default)]
    pub heroes: Vec<HeroArt>,
    pub logo: Option<PathBuf>,
    pub icon: Option<PathBuf>,
    pub favorite: bool,
    pub hidden: bool,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub collections: Vec<String>,
    /// When the launcher first saw this game (unix s); None = unknown or it was already there.
    #[serde(default)]
    pub added_at: Option<i64>,
    pub exe_hint: Option<String>,
    /// Every copy of a tile that has more than one, the one that starts (this record's id) first; left out otherwise.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub copies: Vec<CopyRef>,
    /// The launcher's title when `title` is the user's own name for the game; left out otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_title: Option<String>,
    /// What the user changed: "title", "cover", "hero", "logo", "icon"; left out when nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edited: Vec<String>,
}

impl Game {
    /// Merge scan data with user state. Playtime and last_played take the larger value.
    pub fn merge(scanned: ScannedGame, user: &UserState) -> Game {
        Game {
            id: scanned.id(),
            source: scanned.source,
            title: scanned.title,
            installed: scanned.installed,
            owned: scanned.installed,
            install_dir: scanned.install_dir,
            size_bytes: scanned.size_bytes,
            playtime_secs: scanned.playtime_secs.max(user.playtime_secs),
            last_played: match (scanned.last_played, user.last_played) {
                (Some(a), Some(b)) => Some(a.max(b)),
                (a, b) => a.or(b),
            },
            cover: scanned.cover,
            square: None,
            hero: scanned.hero,
            heroes: Vec::new(),
            logo: scanned.logo,
            icon: scanned.icon,
            favorite: user.favorite,
            hidden: user.hidden,
            status: user.status.clone(),
            collections: user.collections.clone(),
            added_at: None,
            exe_hint: scanned.exe_hint,
            copies: Vec::new(),
            original_title: None,
            edited: Vec::new(),
        }
    }

    /// Native (launcher-side) id: the part after the first colon.
    pub fn native_id(&self) -> &str {
        self.id.split_once(':').map(|x| x.1).unwrap_or(&self.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_takes_max_and_keeps_flags() {
        let mut s = ScannedGame::new(Source::Steam, "578080", "PUBG", true);
        s.playtime_secs = 100;
        s.last_played = Some(50);
        let u = UserState { favorite: true, playtime_secs: 300, last_played: Some(40), ..Default::default() };
        let g = Game::merge(s, &u);
        assert_eq!(g.id, "steam:578080");
        assert_eq!(g.native_id(), "578080");
        assert_eq!(g.playtime_secs, 300);
        assert_eq!(g.last_played, Some(50));
        assert!(g.favorite && !g.hidden);
    }

    #[test]
    fn native_id_keeps_inner_colons() {
        let g = Game::merge(ScannedGame::new(Source::Custom, "a:b", "x", false), &UserState::default());
        assert_eq!(g.native_id(), "a:b");
    }

    #[test]
    fn camel_case_wire() {
        let g = Game::merge(ScannedGame::new(Source::Epic, "Fortnite", "Fortnite", false), &UserState::default());
        let v = serde_json::to_value(&g).unwrap();
        for k in ["installDir", "sizeBytes", "playtimeSecs", "lastPlayed", "exeHint", "favorite", "hidden"] {
            assert!(v.get(k).is_some(), "missing {k}");
        }
        assert_eq!(v["source"], "epic");
        let back: Game = serde_json::from_value(v).unwrap();
        assert_eq!(back, g);
    }

    #[test]
    fn scanned_minimal_json() {
        let s: ScannedGame = serde_json::from_str(r#"{"source":"gog","nativeId":"1","title":"T","installed":true}"#).unwrap();
        assert_eq!(s.id(), "gog:1");
        assert_eq!(s.playtime_secs, 0);
    }
}
