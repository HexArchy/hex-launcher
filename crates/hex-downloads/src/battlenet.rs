//! Battle.net, watching only: the Agent keeps every product's state in `%ProgramData%\Battle.net\Agent\product.db` (protobuf).
//! The Agent also has a local HTTP interface that could steer downloads; Blizzard's licence forbids third-party connections to its
//! platform, so Hex does not use it.

use crate::official::Official;
use hex_core::{
    ActionRoute, BackendInfo, BackendStep, ControlLevel, DownloadBackend, DownloadIssue, DownloadKind, DownloadRequest, DownloadState, ObservedDownload,
    Source, SourceError,
};
use hex_sources::battlenet::{parse_product_db, Operation, Product};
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
        // held right now: what was known stays, and the next look reads again
        let Ok(bytes) = std::fs::read(db) else { return c.as_ref().map(|(_, v)| v.clone()).unwrap_or_default() };
        let v = parse_product_db(&bytes).unwrap_or_default();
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
                state: match p.operation {
                    _ if !client_running => DownloadState::Paused,
                    Some(Operation::Repair) => DownloadState::Verifying,
                    // stopped by the user or not begun: only the client can say which, and only it can go on
                    Some(Operation::Idle) => DownloadState::Paused,
                    Some(Operation::Update | Operation::Backfill) | None => DownloadState::Downloading,
                },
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdir::Dir;

    fn part(n: u8, v: &[u8]) -> Vec<u8> {
        [&[n << 3 | 2, v.len() as u8], v].concat()
    }

    /// A product.db with one product: 100 bytes, 40 of them to come. `operation`: field 5 of the product.
    fn db(operation: &[u8]) -> Vec<u8> {
        let state = [part(1, &[8, 1, 16, 1, 24, 0]), part(4, &[32, 100, 40, 40])].concat();
        part(1, &[part(1, b"moss"), part(3, &part(1, b"D:/Moss")), part(4, &state), operation.to_vec()].concat())
    }

    /// The Agent closes its file without another change: the look that found it held must not count as the answer.
    #[cfg(windows)]
    #[test]
    fn a_file_that_was_in_use_is_read_at_the_next_look() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = Dir::new("bnet-held");
        let file = d.0.join("product.db");
        std::fs::write(&file, db(&part(5, &[8, 0]))).unwrap();
        let hold = std::fs::File::options().read(true).share_mode(0).open(&file).unwrap();
        let b = BattleNetBackend { db: Some(file), official: Official::none(Source::BattleNet), cache: Mutex::default() };
        assert!(b.watch(true).unwrap().is_empty());
        drop(hold);
        assert_eq!(b.watch(true).unwrap().len(), 1);
    }

    #[test]
    fn the_row_says_what_the_client_does() {
        use DownloadState::{Downloading, Paused, Verifying};
        let mut idle = vec![8];
        idle.extend([0xff; 9]);
        idle.push(1);
        for (op, running) in
            [(part(5, &[8, 0]), Downloading), (part(5, &[8, 1]), Downloading), (part(5, &[8, 2]), Verifying), (part(5, &idle), Paused), (vec![], Downloading)]
        {
            let d = Dir::new("bnet");
            let file = d.0.join("product.db");
            std::fs::write(&file, db(&op)).unwrap();
            let b = BattleNetBackend { db: Some(file), official: Official::none(Source::BattleNet), cache: Mutex::default() };
            let row = |up| b.watch(up).unwrap().into_iter().map(|o| (o.kind, o.state, o.bytes_done, o.bytes_total)).collect::<Vec<_>>();
            assert_eq!(row(true), [(DownloadKind::Update, running, Some(60), Some(100))], "{op:?}");
            assert_eq!(row(false), [(DownloadKind::Update, Paused, Some(60), Some(100))], "{op:?}");
        }
    }
}
