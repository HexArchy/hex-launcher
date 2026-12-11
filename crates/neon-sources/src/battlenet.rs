//! BattleNet adapter. STUB: to be implemented (read-only: files/registry only, no tokens, no execution).

use neon_core::{Game, LaunchCmd, LauncherInfo, LibrarySource, ScannedGame, Source, SourceError};

#[derive(Debug, Default, Clone)]
pub struct BattleNetSource;

impl BattleNetSource {
    pub fn new() -> Self {
        Self
    }
}

impl LibrarySource for BattleNetSource {
    fn id(&self) -> Source {
        Source::BattleNet
    }
    fn detect(&self) -> LauncherInfo {
        LauncherInfo::default()
    }
    fn scan(&self) -> Result<Vec<ScannedGame>, SourceError> {
        Ok(Vec::new())
    }
    fn launch_cmd(&self, _game: &Game) -> Result<LaunchCmd, SourceError> {
        Err(SourceError::Unsupported("not implemented yet".into()))
    }
    fn install_cmd(&self, _game: &Game) -> Result<LaunchCmd, SourceError> {
        Err(SourceError::Unsupported("not implemented yet".into()))
    }
    fn open_launcher_cmd(&self) -> Result<LaunchCmd, SourceError> {
        Err(SourceError::Unsupported("not implemented yet".into()))
    }
}
