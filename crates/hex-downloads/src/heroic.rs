//! Heroic beside or instead of the clients of Epic and GOG (macOS, Linux): what it downloads for the store is shown like the store's own
//! downloads. Installing is Heroic's question and dialog; Hex only reads its queue and the log of the install that is at work
//! (`hex_platform::stores::heroic`). Everything else goes to the backend of the store itself.

use crate::legendary::Epic;
use hex_core::{
    ActionRoute, ActionSupport, BackendInfo, BackendStep, ControlLevel, DownloadAction, DownloadBackend, DownloadIssue, DownloadKind, DownloadRequest,
    DownloadState, DownloadTarget, InstalledMark, ObservedDownload, Source, SourceError,
};
use hex_platform::stores::heroic::{self, Progress, Queued};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// The tools write a line every second. Silent for so long, Heroic has paused them: it says so nowhere.
const SILENT: Duration = Duration::from_secs(20);
/// Enough for the last few reports.
const TAIL: u64 = 8 << 10;

type Look<T> = Box<dyn Fn() -> T + Send + Sync>;

pub struct HeroicBackend {
    pub inner: Box<dyn DownloadBackend>,
    /// The store's name in Heroic.
    pub runner: &'static str,
    /// Heroic's config folder; it comes with its first start.
    pub root: Look<Option<PathBuf>>,
    pub running: Look<bool>,
    /// Games of this store that Heroic has installed.
    pub installed: Look<Vec<String>>,
    /// Epic's Mac games, which Hex installs by itself.
    pub direct: Option<Epic>,
}

/// The end of the log and how long ago it was written, when it is of this install and not of one before.
fn log_of(root: &Path, q: &Queued) -> Option<(String, Duration)> {
    let mut f = std::fs::File::open(heroic::progress_log(root, q)?).ok()?;
    let m = f.metadata().ok()?;
    let at = m.modified().ok()?;
    let began = SystemTime::UNIX_EPOCH + Duration::from_millis(q.started?);
    if at < began {
        return None;
    }
    f.seek(SeekFrom::Start(m.len().saturating_sub(TAIL))).ok()?;
    let mut b = Vec::new();
    f.take(TAIL).read_to_end(&mut b).ok()?;
    Some((String::from_utf8_lossy(&b).into_owned(), SystemTime::now().duration_since(at).unwrap_or_default()))
}

fn state(running: bool, first: bool, log: Option<(Option<Progress>, Duration)>) -> DownloadState {
    match log {
        _ if !running => DownloadState::Paused,
        _ if !first => DownloadState::Queued,
        Some((Some(p), _)) if p.percent >= 100.0 => DownloadState::Installing,
        Some((_, silent)) if silent >= SILENT => DownloadState::Paused,
        Some((Some(_), _)) => DownloadState::Downloading,
        _ => DownloadState::Preparing,
    }
}

fn observed(q: Queued, state: DownloadState, p: Option<Progress>) -> ObservedDownload {
    // of what went on after a pause the tool counts only its own part, so the share is what counts
    let total = q.size.or_else(|| p.filter(|p| p.percent > 0.0).and_then(|p| Some((p.done? as f64 * 100.0 / p.percent) as u64)));
    ObservedDownload {
        native_id: q.id,
        title: q.title,
        kind: if q.update { DownloadKind::Update } else { DownloadKind::Install },
        state,
        issue: None,
        bytes_done: total.zip(p).map(|(t, p)| (t as f64 * p.percent / 100.0) as u64),
        bytes_total: total,
        estimated: true,
        speed_bps: p.and_then(|p| p.speed).filter(|_| state == DownloadState::Downloading),
        wait: None,
        folder: q.path,
    }
}

impl HeroicBackend {
    fn rows(&self) -> Result<Vec<ObservedDownload>, SourceError> {
        let Some(root) = (self.root)() else { return Ok(Vec::new()) };
        let all = heroic::queue(&root).ok_or_else(|| SourceError::Other("Heroic's queue cannot be read now".into()))?;
        let running = !all.is_empty() && (self.running)();
        let mine = all.into_iter().enumerate().filter(|(_, q)| q.runner == self.runner);
        Ok(mine
            .map(|(i, q)| {
                let first = i == 0 && q.started.is_some();
                let log = first.then(|| log_of(&root, &q)).flatten().map(|(t, silent)| (heroic::progress(&t), silent));
                observed(q, state(running, first, log), log.and_then(|l| l.0))
            })
            .collect())
    }
}

impl DownloadBackend for HeroicBackend {
    fn source(&self) -> Source {
        self.inner.source()
    }
    fn info(&self) -> BackendInfo {
        let mut i = self.inner.info();
        if self.direct.is_some() {
            use DownloadAction as A;
            i.actions.retain(|a| a.action == A::OpenClient);
            let quiet = [A::Install, A::Update, A::Pause, A::Resume, A::Cancel].map(|action| ActionSupport { action, route: ActionRoute::Quiet });
            i.actions.splice(0..0, quiet);
        }
        BackendInfo {
            level: if i.level == ControlLevel::WatchOnly { ControlLevel::StartAndWatch } else { i.level },
            watches: true,
            shows_progress: true,
            shows_speed: true,
            ..i
        }
    }
    fn watch(&self, client_running: bool) -> Result<Vec<ObservedDownload>, SourceError> {
        let mut own = self.inner.watch(client_running)?;
        own.extend(self.direct.iter().flat_map(Epic::watch));
        for r in self.rows()? {
            if !own.iter().any(|o| o.native_id == r.native_id) {
                own.push(r);
            }
        }
        Ok(own)
    }
    fn installed_mark(&self) -> Option<InstalledMark> {
        let mut m = self.inner.installed_mark().unwrap_or_default();
        m.insert(PathBuf::from("heroic"), (self.installed)().into_iter().collect());
        Some(m)
    }
    fn due_at(&self, native_id: &str) -> Option<i64> {
        self.inner.due_at(native_id)
    }
    fn busy_elsewhere(&self) -> bool {
        self.inner.busy_elsewhere()
    }
    fn is_installed(&self, native_id: &str) -> bool {
        self.inner.is_installed(native_id) || (self.installed)().iter().any(|i| i == native_id)
    }
    fn targets(&self) -> Vec<DownloadTarget> {
        self.direct.as_ref().map_or_else(|| self.inner.targets(), Epic::targets)
    }
    fn route(&self, req: &DownloadRequest) -> Result<ActionRoute, DownloadIssue> {
        let ours = self.direct.as_ref().is_some_and(|e| {
            let id = &req.native_id;
            // a game of the library of the account that is signed in there, so it is owned
            req.action != DownloadAction::OpenClient
                && (e.has(id) || req.action == DownloadAction::Install && e.can(id) || req.action == DownloadAction::Update && e.is_old(id))
        });
        if ours {
            return Ok(ActionRoute::Quiet);
        }
        self.inner.route(req)
    }
    fn drives(&self) -> bool {
        self.direct.is_some()
    }
    fn drives_game(&self, native_id: &str) -> bool {
        self.direct.as_ref().is_some_and(|e| e.has(native_id) || e.is_old(native_id))
    }
    fn act(&self, req: &DownloadRequest) -> Result<(), DownloadIssue> {
        self.direct.as_ref().ok_or(DownloadIssue::StartFailed)?.act(req)
    }
    fn has_work(&self) -> bool {
        self.direct.as_ref().is_some_and(Epic::at_work)
    }
    fn keep(&self, game: bool) {
        if let Some(e) = &self.direct {
            e.keep(game);
        }
    }
    fn step(&self, req: &DownloadRequest) -> Result<BackendStep, DownloadIssue> {
        self.inner.step(req)
    }
    fn may_recover(&self, native_id: &str, files: &[&Path], folders: &[(PathBuf, PathBuf)]) -> bool {
        self.inner.may_recover(native_id, files, folders)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::official::Official;
    use crate::testdir::Dir;

    #[test]
    fn heroics_downloads_are_the_stores() {
        let d = Dir::new("heroic");
        let root = d.0.join("Library/Application Support/heroic");
        let on = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        let (r, o) = (root.clone(), on.clone());
        let b = HeroicBackend {
            inner: Box::new(Official::none(Source::Epic)),
            runner: "legendary",
            root: Box::new(move || Some(r.clone())),
            running: Box::new(move || o.load(std::sync::atomic::Ordering::SeqCst)),
            installed: Box::new(|| vec!["Done".into()]),
            direct: None,
        };
        assert_eq!(b.watch(false), Ok(vec![]));
        let queue = |started: u64| {
            d.put(
                "Library/Application Support/heroic/store/download-manager.json",
                &format!(r#"{{"queue":[{{"type":"install","startTime":{started},"params":{{"appName":"Sugar","runner":"legendary","size":"200 MiB","gameInfo":{{"title":"Rocket League"}}}}}},
                    {{"type":"install","params":{{"appName":"1","runner":"gog"}}}},{{"type":"update","params":{{"appName":"Fn","runner":"legendary"}}}}]}}"#),
            );
        };
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_millis() as u64;
        queue(now - 60_000);
        let states = || b.watch(true).unwrap().iter().map(|o| (o.native_id.clone(), o.state)).collect::<Vec<_>>();
        let row = |id: &str, s| (id.to_string(), s);
        assert_eq!(states(), [row("Sugar", DownloadState::Preparing), row("Fn", DownloadState::Queued)], "GOG's is not Epic's");
        let log = d.put(
            "Library/Logs/Heroic Games Launcher/games/Sugar_legendary/install.log",
            "= Progress: 25.00% (1/4), ETA: 00:03:49\n - Downloaded: 50.00 MiB, Written: 1 MiB\n + Download\t- 2.00 MiB/s (raw)\n",
        );
        let o = b.watch(true).unwrap().remove(0);
        assert_eq!((o.state, o.bytes_done, o.bytes_total, o.speed_bps), (DownloadState::Downloading, Some(50 << 20), Some(200 << 20), Some(2 << 20)));
        let f = std::fs::File::options().write(true).open(&log).unwrap();
        f.set_modified(SystemTime::now() - Duration::from_secs(40)).unwrap();
        assert_eq!(states()[0].1, DownloadState::Paused, "nothing was written for a while");
        f.set_modified(SystemTime::now() - Duration::from_secs(90)).unwrap();
        assert_eq!(states()[0].1, DownloadState::Preparing, "the log of an install before this one");
        on.store(false, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(states()[0].1, DownloadState::Paused, "Heroic is closed");
        d.put("Library/Application Support/heroic/store/download-manager.json", "{ half");
        assert!(b.watch(true).is_err(), "held right now: what was known stays");
        assert!(b.is_installed("Done") && !b.is_installed("Sugar"));
        assert!(b.info().watches && b.info().shows_progress);
    }
}
