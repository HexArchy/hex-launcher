//! Heroic's Amazon / sideloaded games and every Lutris game (Linux, macOS for Heroic): launchers whose games no store source covers.
//! The readers live in hex-platform (`stores::heroic`, `stores::lutris`); this is the bridge to the library types.
//! Games start through the launcher (`heroic://launch?...`, `lutris:rungameid/<id>`). Read-only; nothing here runs anything.
//! Heroic's Epic and GOG games are not here: they merge into the Epic / GOG sources (`heroic.rs`).

use crate::report;
use hex_core::{Game, LaunchCmd, LauncherInfo, LibrarySource, ScannedGame, Source, SourceError};
use hex_platform::{ExternalGame, Platform, StoreId};

pub struct ExternalSource {
    source: Source,
    store: StoreId,
}

impl ExternalSource {
    pub fn heroic() -> Self {
        ExternalSource { source: Source::Heroic, store: StoreId::Heroic }
    }
    pub fn lutris() -> Self {
        ExternalSource { source: Source::Lutris, store: StoreId::Lutris }
    }

    fn all(&self) -> Vec<(ScannedGame, LaunchCmd)> {
        // Heroic is not read on Windows (its games there are Epic / GOG / Amazon through their own launchers)
        if cfg!(windows) {
            return Vec::new();
        }
        let Some(loc) = Platform::shared().store(self.store) else { return Vec::new() };
        let games: Vec<ExternalGame> = loc.games(&mut |file, why| report::problem(file, why)).unwrap_or_default();
        games.into_iter().filter_map(|g| g.to_scanned()).filter(|(g, _)| g.source == self.source).collect()
    }
}

impl LibrarySource for ExternalSource {
    fn id(&self) -> Source {
        self.source
    }

    fn detect(&self) -> LauncherInfo {
        if cfg!(windows) {
            return LauncherInfo::default();
        }
        match Platform::shared().store(self.store).and_then(|l| l.locate().ok().flatten()) {
            // an exe for the launcher button when we know it; the data folder alone still proves the install
            Some(i) => LauncherInfo { installed: true, exe: Some(i.client.or(i.root).unwrap_or_default()) },
            None => LauncherInfo::default(),
        }
    }

    fn scan(&self) -> Result<Vec<ScannedGame>, SourceError> {
        Ok(self.all().into_iter().map(|(g, _)| g).collect())
    }

    fn launch_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        self.all().into_iter().find(|(g, _)| g.native_id == game.native_id()).map(|(_, c)| c).ok_or(SourceError::NotInstalled)
    }

    fn install_cmd(&self, _: &Game) -> Result<LaunchCmd, SourceError> {
        Err(SourceError::Unsupported("installing goes through the launcher itself".into()))
    }

    fn open_launcher_cmd(&self) -> Result<LaunchCmd, SourceError> {
        let exe = self.detect().exe.filter(|p| p.is_file()).ok_or(SourceError::NotInstalled)?;
        Ok(LaunchCmd::exe(exe.to_string_lossy(), vec![]))
    }
}
