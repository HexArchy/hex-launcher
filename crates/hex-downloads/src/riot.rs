//! Riot. The client says per product whether an update waits (`Metadata\<product>\*.update-status.json`). It patches in the
//! background by itself while it runs, so "update" is: start it the way it starts with Windows (`--launch-background-mode`).
//! Whether it then patches is the user's own setting in the Riot Client.

use crate::official::Official;
use hex_core::{
    ActionRoute, ActionSupport, BackendInfo, BackendStep, ControlLevel, DownloadAction, DownloadBackend, DownloadIssue, DownloadKind, DownloadRequest,
    DownloadState, LaunchCmd, ObservedDownload, Source, SourceError,
};
use serde_json::Value;
use std::path::PathBuf;

pub struct RiotBackend {
    pub metadata: Option<PathBuf>,
    pub client: Option<PathBuf>,
    pub official: Official,
}

impl RiotBackend {
    /// (native id, an update waits)
    fn products(&self) -> Vec<(String, bool)> {
        let Some(rd) = self.metadata.as_ref().and_then(|d| std::fs::read_dir(d).ok()) else { return Vec::new() };
        rd.flatten()
            .filter_map(|e| {
                let id = e.file_name().to_string_lossy().into_owned(); // `valorant.live`, the same as the game id
                if !id.contains('.') || id.starts_with("riot_client") {
                    return None;
                }
                let status = std::fs::read_dir(e.path()).ok()?.flatten().find(|f| f.file_name().to_string_lossy().ends_with(".update-status.json"))?;
                let v: Value = serde_json::from_str(hex_sources::util::read_text(&status.path()).ok()?.trim_start_matches('\u{feff}')).ok()?;
                let on = |k: &str| v.get("status").and_then(|s| s.get(k)).and_then(Value::as_bool).unwrap_or(false);
                Some((id, on("updateAvailable") || on("updateRequired")))
            })
            .collect()
    }
}

impl DownloadBackend for RiotBackend {
    fn source(&self) -> Source {
        Source::Riot
    }
    fn info(&self) -> BackendInfo {
        let mut i = self.official.info();
        i.level = ControlLevel::StartAndWatch;
        i.watches = true;
        i.actions.insert(0, ActionSupport { action: DownloadAction::Update, route: ActionRoute::Quiet });
        i
    }
    fn watch(&self, _: bool) -> Result<Vec<ObservedDownload>, SourceError> {
        let waiting = self.products().into_iter().filter(|p| p.1);
        Ok(waiting
            .map(|(native_id, _)| ObservedDownload {
                native_id,
                title: None,
                kind: DownloadKind::Update,
                // the client does not say when it is working on it
                state: DownloadState::Queued,
                issue: None,
                bytes_done: None,
                bytes_total: None,
                estimated: false,
                speed_bps: None,
                wait: None,
                folder: None,
            })
            .collect())
    }
    fn is_installed(&self, native_id: &str) -> bool {
        self.products().iter().any(|(id, _)| id == native_id)
    }
    fn route(&self, req: &DownloadRequest) -> Result<ActionRoute, DownloadIssue> {
        match req.action {
            DownloadAction::Update => self.step(req).map(|_| ActionRoute::Quiet),
            _ => self.official.route(req),
        }
    }
    fn step(&self, req: &DownloadRequest) -> Result<BackendStep, DownloadIssue> {
        match req.action {
            DownloadAction::Update => {
                let exe = self.client.as_ref().ok_or(DownloadIssue::ClientMissing)?;
                Ok(BackendStep::Open(LaunchCmd::exe(exe.to_string_lossy(), vec!["--launch-background-mode".into()])))
            }
            _ => self.official.step(req),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdir::Dir;

    #[test]
    fn an_available_update_is_seen() {
        let d = Dir::new("riot");
        let s = |a: bool| format!("{{\"productSessionId\":\"\",\"status\":{{\"updateAvailable\":{a},\"updateRequired\":false}}}}");
        d.put("valorant.live/valorant.live.update-status.json", &s(true));
        d.put("league_of_legends.live/league_of_legends.live.update-status.json", &s(false));
        let b = RiotBackend { metadata: Some(d.0.clone()), client: Some("C:/Riot/RiotClientServices.exe".into()), official: Official::none(Source::Riot) };
        let v = b.watch(true).unwrap();
        assert_eq!((v.len(), v[0].state, v[0].kind), (1, DownloadState::Queued, DownloadKind::Update));
        assert!(b.is_installed(&v[0].native_id));
    }
}
