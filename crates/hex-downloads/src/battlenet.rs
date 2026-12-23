//! Battle.net, watching only: the Agent keeps every product's state in `%ProgramData%\Battle.net\Agent\product.db` (protobuf).
//! The Agent also has a local HTTP interface that could steer downloads; Blizzard's licence forbids third-party connections to its
//! platform, so Hex does not use it.

use crate::official::Official;
use hex_core::{
    ActionRoute, BackendInfo, BackendStep, ControlLevel, DownloadBackend, DownloadIssue, DownloadKind, DownloadRequest, DownloadState, ObservedDownload,
    Source, SourceError,
};
use hex_sources::battlenet::{parse_product_db, Product};
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

pub struct BattleNetBackend {
    pub db: Option<PathBuf>,
    pub official: Official,
    pub cache: Mutex<Option<(SystemTime, Vec<Product>)>>,
}

impl BattleNetBackend {
    fn products(&self) -> Vec<Product> {
        let Some(db) = &self.db else { return Vec::new() };
        let Ok(at) = std::fs::metadata(db).and_then(|m| m.modified()) else { return Vec::new() };
        let mut c = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, v)) = c.as_ref().filter(|(t, _)| *t == at) {
            return v.clone();
        }
        let v = std::fs::read(db).ok().and_then(|b| parse_product_db(&b)).unwrap_or_default();
        *c = Some((at, v.clone()));
        v
    }
}

impl DownloadBackend for BattleNetBackend {
    fn source(&self) -> Source {
        Source::BattleNet
    }
    fn info(&self) -> BackendInfo {
        let mut i = self.official.info();
        i.level = ControlLevel::StartAndWatch;
        i.watches = true;
        i.shows_progress = true;
        i.shows_speed = true;
        i
    }
    fn watch(&self, client_running: bool) -> Result<Vec<ObservedDownload>, SourceError> {
        let busy = |p: &Product| !matches!(p.uid.as_str(), "agent" | "battle.net" | "bna") && !p.complete && p.total > 0 && p.remaining > 0;
        Ok(self
            .products()
            .into_iter()
            .filter(busy)
            .map(|p| ObservedDownload {
                native_id: p.uid,
                title: None,
                kind: if p.installed || p.playable { DownloadKind::Update } else { DownloadKind::Install },
                state: if client_running { DownloadState::Downloading } else { DownloadState::Paused },
                issue: None,
                bytes_done: Some(p.total.saturating_sub(p.remaining)),
                bytes_total: Some(p.total),
                estimated: false,
                speed_bps: None,
                wait: None,
                folder: p.dir.map(PathBuf::from),
            })
            .collect())
    }
    fn is_installed(&self, native_id: &str) -> bool {
        self.products().iter().any(|p| p.uid == native_id && (p.complete || p.playable))
    }
    fn route(&self, req: &DownloadRequest) -> Result<ActionRoute, DownloadIssue> {
        self.official.route(req)
    }
    fn step(&self, req: &DownloadRequest) -> Result<BackendStep, DownloadIssue> {
        self.official.step(req)
    }
}
