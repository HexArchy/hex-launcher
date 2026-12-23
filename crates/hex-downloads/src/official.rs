//! Stores that Hex can only ask: the install happens in the store's own window. Also the fallback of every other backend.

use hex_core::{
    ActionRoute, ActionSupport, BackendInfo, BackendStep, ControlLevel, DownloadAction, DownloadBackend, DownloadIssue, DownloadRequest, LaunchCmd,
    ObservedDownload, Source, SourceError,
};

type Cmd = Box<dyn Fn(&DownloadRequest) -> Option<LaunchCmd> + Send + Sync>;

pub struct Official {
    pub source: Source,
    pub installed: bool,
    /// The store's own install link or program.
    pub install: Cmd,
    /// Opens the client.
    pub open: Cmd,
}

impl Official {
    pub fn none(source: Source) -> Official {
        Official { source, installed: true, install: Box::new(|_| None), open: Box::new(|_| None) }
    }
}

impl DownloadBackend for Official {
    fn source(&self) -> Source {
        self.source
    }
    fn info(&self) -> BackendInfo {
        let a = |action| ActionSupport { action, route: ActionRoute::ClientWindow };
        BackendInfo {
            source: self.source,
            level: ControlLevel::WatchOnly,
            actions: vec![a(DownloadAction::Install), a(DownloadAction::OpenClient)],
            drive_choice: false,
            watches: false,
            shows_progress: false,
            shows_speed: false,
            installed: self.installed,
        }
    }
    fn watch(&self, _: bool) -> Result<Vec<ObservedDownload>, SourceError> {
        Ok(Vec::new())
    }
    fn is_installed(&self, _: &str) -> bool {
        false
    }
    fn route(&self, req: &DownloadRequest) -> Result<ActionRoute, DownloadIssue> {
        self.step(req).map(|_| ActionRoute::ClientWindow)
    }
    fn step(&self, req: &DownloadRequest) -> Result<BackendStep, DownloadIssue> {
        // without the client its links open nothing, or Windows' "pick an app" question
        if !self.installed {
            return Err(DownloadIssue::ClientMissing);
        }
        let cmd = match req.action {
            DownloadAction::Install => (self.install)(req).or_else(|| (self.open)(req)),
            DownloadAction::OpenClient => (self.open)(req),
            _ => None,
        };
        cmd.map(BackendStep::Open).ok_or(DownloadIssue::StartFailed)
    }
}
