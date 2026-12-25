//! Epic's games on a Mac without a window of anybody: Hex runs legendary, the open tool inside of Heroic, with the sign-in the user made in
//! Heroic. The same files as Heroic's own installs, so the game is Heroic's as well. Only games with a version for the Mac: a Windows game
//! needs a Wine, and which one is asked in Heroic.
//!
//! legendary has no "pause": interrupted, it notes which files are complete, and the same command goes on from there. One download at a
//! time, none while a game runs. Which games have a newer version is asked twice a day; an old one starts all the same. The list is in `<profile>/heroic/queue.json`, the words of the tool beside it.

use hex_core::{DownloadAction, DownloadIssue, DownloadKind, DownloadRequest, DownloadState, DownloadTarget, DownloadWait, ObservedDownload};
use hex_platform::stores::heroic::{self, Legendary, Progress};
use hex_platform::tool;
use hex_store::persist::{read_json_mended, write_json_atomic};
use serde::{Deserialize, Serialize};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

type Look<T> = Box<dyn Fn() -> T + Send + Sync>;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    id: String,
    title: String,
    base: PathBuf,
    /// The folder below `base`, and whether it is there only because of this download.
    folder: String,
    fresh: bool,
    #[serde(default)]
    update: bool,
    #[serde(default)]
    held: bool,
    #[serde(default)]
    failed: Option<DownloadIssue>,
    /// The whole download, as the first run said it.
    #[serde(default)]
    size: Option<u64>,
    /// How much of it was there, until the next run has counted.
    #[serde(default)]
    got: Option<u64>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    rows: Vec<Row>,
}

struct State {
    saved: Saved,
    job: Option<(String, tool::Job)>,
    /// Installed games with a newer version, and the question about them.
    newer: Vec<String>,
    asks: Option<tool::Job>,
    asked: Instant,
    /// Until the next one.
    pause: Duration,
}

/// The first question waits until the start of Hex is over.
const FIRST: Duration = Duration::from_secs(120);
const AGAIN: Duration = Duration::from_secs(12 * 3600);
const ASKED: &str = "updates.log";

pub struct Epic {
    pub tool: Look<Option<Legendary>>,
    /// Heroic's config folder.
    pub root: Look<Option<PathBuf>>,
    /// Games Heroic has installed.
    pub installed: Look<Vec<String>>,
    dir: PathBuf,
    state: Mutex<State>,
}

/// An id goes into a command and into a file name.
fn plain(id: &str) -> bool {
    !id.is_empty() && id.len() <= 80 && !id.starts_with('-') && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

fn why(log: &str) -> DownloadIssue {
    let l = log.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| l.contains(w));
    match () {
        () if has(&["not enough available disk space", "no space left"]) => DownloadIssue::NoSpace,
        () if has(&["login failed", "log in", "not logged in", "no saved credentials"]) => DownloadIssue::SignIn,
        () if has(&["permission denied", "permissionerror"]) => DownloadIssue::NoAccess,
        () => DownloadIssue::StoreError,
    }
}

/// `list-installed --check-updates --csv`: id, title, version, the newest one, whether that is newer, size, folder, platform. A title may
/// have commas in it.
fn newer(csv: &str) -> Vec<String> {
    let line = |l: &str| Some(l.split_once(',')?.0).filter(|id| plain(id) && l.contains(",True,") && l.trim_end().ends_with(",Mac")).map(String::from);
    csv.lines().filter_map(line).collect()
}

/// How far the whole download is: what an earlier run fetched does not come again, and the tool counts only what is left.
fn done(size: Option<u64>, to_come: Option<u64>, p: Option<Progress>) -> (Option<u64>, Option<u64>) {
    let (Some(left), Some(p)) = (to_come, p) else { return (None, size) };
    let all = size.unwrap_or(left).max(left);
    (Some(all - left + (left as f64 * p.percent / 100.0) as u64), Some(all))
}

impl Epic {
    /// `dir`: the profile folder.
    pub fn new(dir: &Path, tool: Look<Option<Legendary>>, root: Look<Option<PathBuf>>, installed: Look<Vec<String>>) -> Epic {
        let dir = dir.join("heroic");
        let saved = read_json_mended::<Saved>(&dir.join("queue.json")).ok().and_then(|r| r.0).unwrap_or_default();
        Epic { tool, root, installed, dir, state: Mutex::new(State { saved, job: None, newer: Vec::new(), asks: None, asked: Instant::now(), pause: FIRST }) }
    }
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
    fn log(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.log"))
    }
    fn words(&self, id: &str) -> String {
        std::fs::read(self.log(id)).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default()
    }
    fn save(&self, s: &State) {
        let _ = std::fs::create_dir_all(&self.dir).and_then(|()| write_json_atomic(&self.dir.join("queue.json"), &s.saved).map_err(std::io::Error::other));
    }

    pub fn has(&self, id: &str) -> bool {
        self.lock().saved.rows.iter().any(|r| r.id == id)
    }
    /// There is a newer version.
    pub fn is_old(&self, id: &str) -> bool {
        self.lock().newer.iter().any(|n| n == id)
    }
    /// Hex can install this game by itself.
    pub fn can(&self, id: &str) -> bool {
        plain(id) && (self.tool)().is_some() && (self.root)().is_some_and(|r| heroic::mac_folder(&r, id).is_some())
    }
    pub fn at_work(&self) -> bool {
        self.lock().saved.rows.iter().any(|r| !r.held && r.failed.is_none())
    }
    pub fn targets(&self) -> Vec<DownloadTarget> {
        let path = (self.root)().and_then(|r| heroic::default_folder(&r));
        path.into_iter().map(|path| DownloadTarget { path, drive: String::new(), free_bytes: None, fits: None, is_default: true }).collect()
    }

    pub fn act(&self, req: &DownloadRequest) -> Result<(), DownloadIssue> {
        let id = &req.native_id;
        let mut s = self.lock();
        let at = s.saved.rows.iter().position(|r| r.id == *id);
        match (req.action, at) {
            (DownloadAction::Install | DownloadAction::Update | DownloadAction::Resume, Some(i)) => {
                (s.saved.rows[i].held, s.saved.rows[i].failed) = (false, None);
            }
            (DownloadAction::Install, None) => {
                let folder = (self.root)().filter(|_| plain(id)).and_then(|r| heroic::mac_folder(&r, id)).ok_or(DownloadIssue::NotAvailable)?;
                let base = req.target.clone().or_else(|| Some(self.targets().pop()?.path)).ok_or(DownloadIssue::StartFailed)?;
                let fresh = !base.join(&folder).exists();
                s.saved.rows.push(Row {
                    id: id.clone(),
                    title: req.title.clone(),
                    base,
                    folder,
                    fresh,
                    update: false,
                    held: false,
                    failed: None,
                    size: None,
                    got: None,
                });
            }
            (DownloadAction::Pause, Some(i)) => {
                s.saved.rows[i].held = true;
                Self::halt(&mut s, id);
            }
            (DownloadAction::Cancel, Some(i)) => {
                Self::halt(&mut s, id);
                let r = s.saved.rows.remove(i);
                if r.fresh && !(self.installed)().contains(id) {
                    let _ = std::fs::remove_dir_all(r.base.join(&r.folder));
                }
                if let Some(t) = (self.tool)() {
                    // what it noted is about files that are gone
                    let _ = std::fs::remove_file(t.config.join("tmp").join(format!("{id}.resume")));
                }
                let _ = std::fs::remove_file(self.log(id));
            }
            (DownloadAction::Update, None) if s.newer.contains(id) => {
                let folder = (self.root)().and_then(|r| heroic::mac_folder(&r, id)).ok_or(DownloadIssue::NotAvailable)?;
                let base = req.install_dir.as_deref().and_then(Path::parent).ok_or(DownloadIssue::StartFailed)?.to_path_buf();
                s.saved.rows.push(Row {
                    id: id.clone(),
                    title: req.title.clone(),
                    base,
                    folder,
                    fresh: false,
                    update: true,
                    held: false,
                    failed: None,
                    size: None,
                    got: None,
                });
            }
            _ => return Err(DownloadIssue::StartFailed),
        }
        self.save(&s);
        drop(s);
        self.keep(false);
        Ok(())
    }

    fn halt(s: &mut State, id: &str) {
        if let Some((_, mut j)) = s.job.take_if(|j| j.0 == id) {
            j.stop();
        }
    }

    /// Goes on, holds still while a game runs, and notes what has ended.
    pub fn keep(&self, game: bool) {
        let mut s = self.lock();
        if let Some(ok) = s.job.as_mut().and_then(|(_, j)| j.ended()) {
            let (id, _) = s.job.take().expect("just seen");
            // "ended well" and "is in the list" may each be missing for a moment or for a warning at its exit; either says that it came
            let update = s.saved.rows.iter().any(|r| r.id == id && r.update);
            let there = ok || !update && (self.installed)().contains(&id) || self.words(&id).contains("Finished installation process");
            if there {
                s.newer.retain(|n| *n != id);
                s.saved.rows.retain(|r| r.id != id);
                let _ = std::fs::remove_file(self.log(&id));
            } else {
                let issue = why(&self.words(&id));
                s.saved.rows.iter_mut().filter(|r| r.id == id).for_each(|r| r.failed = Some(issue));
            }
            self.save(&s);
        }
        if s.asks.as_mut().is_some_and(|j| j.ended().is_some()) {
            s.asks = None;
            s.newer = newer(&std::fs::read_to_string(self.dir.join(ASKED)).unwrap_or_default());
        }
        if game {
            if let Some((_, mut j)) = s.job.take() {
                j.stop();
            }
            return;
        }
        self.ask(&mut s);
        if s.job.is_some() {
            return;
        }
        let Some(r) = s.saved.rows.iter().find(|r| !r.held && r.failed.is_none()).cloned() else { return };
        let started = (self.tool)().ok_or(DownloadIssue::SignIn).and_then(|t| self.start(&t, &r).map_err(|_| DownloadIssue::ToolFailed));
        match started {
            Ok(j) => s.job = Some((r.id, j)),
            Err(i) => {
                s.saved.rows.iter_mut().filter(|x| x.id == r.id).for_each(|x| x.failed = Some(i));
                self.save(&s);
            }
        }
    }

    fn ask(&self, s: &mut State) {
        if s.asked.elapsed() < s.pause || s.asks.is_some() || s.job.is_some() || (self.installed)().is_empty() {
            return;
        }
        (s.asked, s.pause) = (Instant::now(), AGAIN);
        let Some(t) = (self.tool)() else { return };
        let args = ["list-installed", "--check-updates", "--csv"].map(OsStr::new);
        let _ = std::fs::create_dir_all(&self.dir);
        s.asks = tool::start(&t.exe, &args, &[("LEGENDARY_CONFIG_PATH", t.config.as_os_str())], &self.dir.join(ASKED)).ok();
    }

    fn start(&self, t: &Legendary, r: &Row) -> std::io::Result<tool::Job> {
        std::fs::create_dir_all(&self.dir)?;
        std::fs::create_dir_all(&r.base)?;
        let o = OsStr::new;
        let args = [o("-y"), o("install"), o(&r.id), o("--platform"), o("Mac"), o("--base-path"), r.base.as_os_str(), o("--skip-sdl"), o("--skip-dlcs")];
        tool::start(&t.exe, &args, &[("LEGENDARY_CONFIG_PATH", t.config.as_os_str())], &self.log(&r.id))
    }

    pub fn watch(&self) -> Vec<ObservedDownload> {
        let mut s = self.lock();
        let now = s.job.as_ref().map(|j| j.0.clone());
        let mut learned = false;
        let rows = s.saved.rows.iter_mut().map(|r| {
            let words = self.words(&r.id);
            let (left, p) = (heroic::to_come(&words), heroic::progress(&words));
            if r.size.is_none() && left.is_some() {
                (r.size, learned) = (left, true);
            }
            let works = now.as_deref() == Some(&r.id);
            let state = match (r.failed, r.held) {
                (Some(_), _) => DownloadState::Failed,
                (_, true) => DownloadState::Paused,
                _ if !works => DownloadState::Queued,
                _ => match p {
                    None => DownloadState::Preparing,
                    Some(p) if p.percent >= 100.0 => DownloadState::Installing,
                    Some(_) => DownloadState::Downloading,
                },
            };
            let (counted, bytes_total) = done(r.size, left, p);
            // on disk now and then: after a restart the row does not begin at nothing
            if let Some(n) = counted.filter(|n| works && n.abs_diff(r.got.unwrap_or(0)) > r.size.unwrap_or(0) / 50) {
                (r.got, learned) = (Some(n), true);
            }
            let bytes_done = counted.or(r.got);
            ObservedDownload {
                native_id: r.id.clone(),
                title: Some(r.title.clone()).filter(|t| !t.is_empty()),
                kind: if r.update { DownloadKind::Update } else { DownloadKind::Install },
                state,
                issue: r.failed,
                bytes_done,
                bytes_total,
                estimated: false,
                speed_bps: p.and_then(|p| p.speed).filter(|_| state == DownloadState::Downloading),
                wait: None,
                folder: Some(r.base.clone()),
            }
        });
        let mut rows: Vec<_> = rows.collect();
        if learned {
            self.save(&s);
        }
        for id in s.newer.iter().filter(|n| !s.saved.rows.iter().any(|r| r.id == **n)) {
            rows.push(ObservedDownload {
                native_id: id.clone(),
                title: None,
                kind: DownloadKind::Update,
                state: DownloadState::Queued,
                issue: None,
                bytes_done: None,
                bytes_total: None,
                estimated: false,
                speed_bps: None,
                wait: Some(DownloadWait::StoreQueue),
                folder: None,
            });
        }
        rows
    }
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::*;
    use crate::testdir::Dir;
    use hex_core::Source;
    use std::os::unix::fs::PermissionsExt;
    use std::time::Duration;

    fn req(action: DownloadAction, base: &Path) -> DownloadRequest {
        let (id, title) = ("epic:8f".to_string(), "Pathway".to_string());
        DownloadRequest {
            id,
            source: Source::Epic,
            native_id: "8f".into(),
            title,
            action,
            target: Some(base.into()),
            owned: true,
            install_dir: None,
            size_bytes: None,
            variant: None,
            at: 0,
        }
    }

    /// Stands in for legendary: says what the real one said on 25 December 2026, goes on until it is told or `finish` is there.
    const TOOL: &str = r#"#!/bin/sh
d=$(dirname "$0"); echo "$@" >> "$d/calls"; mkdir -p "$7/Pathway"; mkdir -p "$LEGENDARY_CONFIG_PATH/tmp"
trap 'touch "$LEGENDARY_CONFIG_PATH/tmp/8f.resume"; exit 1' INT
[ -f "$d/full" ] && { echo "[cli] CRITICAL: Not enough available disk space!"; exit 1; }
if [ -f "$LEGENDARY_CONFIG_PATH/tmp/8f.resume" ]; then s=100; else s=200; fi
echo "[cli] INFO: Download size: $s.00 MiB (Compression savings: 44.1%)"
printf '= Progress: 50.00%% (1/2), ETA: 00:09:09\n - Downloaded: 41.99 MiB, Written: 1 MiB\n + Download\t- 4.00 MiB/s (raw)\n'
while [ ! -f "$d/finish" ]; do sleep 0.05; done
touch "$d/installed"
"#;

    #[test]
    fn a_newer_version_is_told_by_the_list() {
        let csv = "App name,App title,Installed version,Available version,Update available,Install size,Install path,Platform\r\n\
                   8f,\"Pathway, the game\",1.4,1.5,True,1065,/Users/x/Games/Heroic/Pathway,Mac\r\nab,Same,1,1,False,1,/x,Mac\r\nwin,W,1,2,True,1,/x,Windows\r\n[cli] INFO: words\n";
        assert_eq!(newer(csv), ["8f"]);
        assert!(newer("").is_empty());
    }

    #[test]
    fn a_game_comes_without_a_window_and_can_be_held() {
        let d = Dir::new("legendary");
        let exe = d.put("legendary", TOOL);
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        d.put("root/store_cache/legendary_library.json", r#"{"library":[{"app_name":"8f","title":"Pathway","folder_name":"Pathway","is_mac_native":true},{"app_name":"win","folder_name":"W","is_mac_native":false}]}"#);
        let (config, root, done_mark) = (d.0.join("config"), d.0.join("root"), d.0.join("installed"));
        let make = || {
            let (e, c, r, m) = (exe.clone(), config.clone(), root.clone(), done_mark.clone());
            Epic::new(
                &d.0.join("hex"),
                Box::new(move || Some(Legendary { exe: e.clone(), config: c.clone() })),
                Box::new(move || Some(r.clone())),
                Box::new(move || if m.exists() { vec!["8f".into()] } else { vec![] }),
            )
        };
        let e = make();
        let until = |e: &Epic, want: Option<DownloadState>| {
            for _ in 0..200 {
                e.keep(false);
                if e.watch().first().map(|o| o.state) == want {
                    return;
                }
                std::thread::sleep(Duration::from_millis(30));
            }
            panic!("{want:?}: {:?}", e.watch());
        };
        assert!(e.can("8f") && !e.can("win") && !e.can("-y") && !e.can("a/b"));
        let base = d.0.join("Games");
        e.act(&req(DownloadAction::Install, &base)).unwrap();
        until(&e, Some(DownloadState::Downloading));
        let o = e.watch().remove(0);
        assert_eq!((o.bytes_done, o.bytes_total, o.speed_bps), (Some(100 << 20), Some(200 << 20), Some(4 << 20)));
        e.act(&req(DownloadAction::Pause, &base)).unwrap();
        assert_eq!((e.watch()[0].state, e.at_work()), (DownloadState::Paused, false));
        drop(e);
        // Hex was closed in between; half was there, half of the rest came
        std::fs::remove_file(d.0.join("hex/heroic/8f.log")).unwrap();
        let e = make();
        assert_eq!((e.watch()[0].state, e.watch()[0].bytes_done), (DownloadState::Paused, Some(100 << 20)), "known without the words of the last run");
        e.act(&req(DownloadAction::Resume, &base)).unwrap();
        until(&e, Some(DownloadState::Downloading));
        assert_eq!(e.watch()[0].bytes_done, Some(150 << 20));
        e.keep(true);
        assert_eq!(e.watch()[0].state, DownloadState::Queued, "a game runs");
        e.act(&req(DownloadAction::Cancel, &base)).unwrap();
        assert!(e.watch().is_empty() && !base.join("Pathway").exists() && !config.join("tmp/8f.resume").exists());
        d.put("full", "");
        e.act(&req(DownloadAction::Install, &base)).unwrap();
        until(&e, Some(DownloadState::Failed));
        assert_eq!(e.watch()[0].issue, Some(DownloadIssue::NoSpace));
        std::fs::remove_file(d.0.join("full")).unwrap();
        d.put("finish", "");
        e.act(&req(DownloadAction::Update, &base)).unwrap();
        until(&e, None);
        assert!(base.join("Pathway").exists());
        let calls = std::fs::read_to_string(d.0.join("calls")).unwrap();
        assert!(calls.starts_with("-y install 8f --platform Mac --base-path ") && calls.contains("--skip-dlcs"));
    }
}
