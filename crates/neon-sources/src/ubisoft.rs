//! Ubisoft adapter. STUB: to be implemented (read-only: files/registry only, no tokens, no execution).

use neon_core::{Game, LaunchCmd, LauncherInfo, LibrarySource, ScannedGame, Source, SourceError};

#[derive(Debug, Default, Clone)]
pub struct UbisoftSource;

impl UbisoftSource {
    pub fn new() -> Self {
        Self
    }
}

impl LibrarySource for UbisoftSource {
    fn id(&self) -> Source {
        Source::Ubisoft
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
