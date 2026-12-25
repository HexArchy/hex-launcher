//! CrossOver / Whisky bottles (macOS): Windows games in Wine prefixes as a library source. The reader lives in hex-platform
//! (`stores::bottles`); this is the bridge to the library types. A game starts with one click through the bottle's own Wine
//! (`wine --bottle <name> start /unix ...`, or Whisky's Wine with `WINEPREFIX`). Steam games inside a bottle start through
//! that bottle's Steam (`steam://rungameid/<id>`) and carry their app id for art and store data.
//! Read-only; nothing here runs anything. Empty on every OS but macOS.

use hex_core::{Game, LaunchCmd, LauncherInfo, LibrarySource, ScannedGame, Source, SourceError};
use hex_platform::stores::bottles::{self, BottleGame};
use std::path::PathBuf;

pub struct BottlesSource;

impl BottlesSource {
    pub fn new() -> Self {
        BottlesSource
    }

    fn home() -> Option<PathBuf> {
        std::env::var_os("HOME").map(PathBuf::from)
    }

    /// The games, and the folders with games on drives that are not connected.
    fn all() -> (Vec<BottleGame>, Vec<PathBuf>) {
        if !cfg!(target_os = "macos") {
            return Default::default();
        }
        Self::home().map(|h| bottles::all_games(&h)).unwrap_or_default()
    }
}

impl Default for BottlesSource {
    fn default() -> Self {
        Self::new()
    }
}

/// The Steam app id inside a bottle game's native id (`<app>:<bottle>/steam/<appid>`).
pub fn steam_appid(native_id: &str) -> Option<u32> {
    let (_, rest) = native_id.rsplit_once("/steam/")?;
    rest.parse::<u32>().ok().filter(|n| *n > 0)
}

fn scanned(g: &BottleGame) -> ScannedGame {
    let mut s = ScannedGame::new(Source::Crossover, g.id.clone(), g.title.clone(), true);
    s.install_dir = g.install_dir.clone();
    s.size_bytes = g.size_bytes;
    s.exe_hint = g.exe_hint.clone();
    s
}

impl LibrarySource for BottlesSource {
    fn id(&self) -> Source {
        Source::Crossover
    }

    fn detect(&self) -> LauncherInfo {
        if !cfg!(target_os = "macos") {
            return LauncherInfo::default();
        }
        match Self::home().and_then(|h| bottles::client_app(&h)) {
            Some(app) => LauncherInfo { installed: true, exe: Some(app) },
            None => LauncherInfo::default(),
        }
    }

    fn scan(&self) -> Result<Vec<ScannedGame>, SourceError> {
        let (games, away) = Self::all();
        Ok(games.iter().map(scanned).chain(away.iter().map(|d| crate::util::unseen(Source::Crossover, d))).collect())
    }

    fn launch_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        Self::all().0.into_iter().find(|g| g.id == game.native_id()).map(|g| g.cmd).ok_or(SourceError::NotInstalled)
    }

    fn install_cmd(&self, _: &Game) -> Result<LaunchCmd, SourceError> {
        Err(SourceError::Unsupported("games are installed inside CrossOver / Whisky".into()))
    }

    fn open_launcher_cmd(&self) -> Result<LaunchCmd, SourceError> {
        let app = self.detect().exe.ok_or(SourceError::NotInstalled)?;
        Ok(crate::util::open_app(&app))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steam_ids_inside_bottle_ids() {
        assert_eq!(steam_appid("crossover:Games/steam/1091500"), Some(1091500));
        assert_eq!(steam_appid("whisky:My Bottle/steam/730"), Some(730));
        assert_eq!(steam_appid("crossover:Games/ProgramData/Microsoft/Windows/Start Menu/Programs/X.lnk"), None);
        assert_eq!(steam_appid("crossover:Games/steam/0"), None);
    }
}
