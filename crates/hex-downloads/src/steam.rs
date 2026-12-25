//! Steam. Watching: the manifests of every library plus the content log ([`crate::steamlog`]).
//! Steering: Steam reads its manifests when it starts, so Hex closes it (its own `-shutdown`), changes one manifest and starts it in
//! the tray; Steam then does the work. The pause is Steam's exit itself (no file is changed): the service offers it only while this
//! is the one thing Steam works on and no game runs.

use crate::acf;
use crate::place::same;
use crate::steamlog::Log;
use hex_core::{
    ActionRoute, ActionSupport, BackendInfo, BackendStep, ControlLevel, DownloadAction, DownloadBackend, DownloadIssue, DownloadKind, DownloadRequest,
    DownloadState, DownloadTarget, DownloadWait, FileEdit, InstalledMark, LaunchCmd, ObservedDownload, Source, SourceError,
};
use hex_platform::steam::app_info;
use hex_sources::steam::{libraries, parse_manifest, Manifest};
use hex_sources::vdf;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

/// Bits of `StateFlags` (community documentation).
pub mod flag {
    pub const UPDATE_REQUIRED: u32 = 2;
    pub const FULLY_INSTALLED: u32 = 4;
    pub const UPDATE_RUNNING: u32 = 256;
    pub const UPDATE_PAUSED: u32 = 512;
    pub const UPDATE_STARTED: u32 = 1024;
    pub const UNINSTALLING: u32 = 2048;
}
/// A start that is closer than this is "soon", not a time of day.
const DUE_SOON: i64 = 120;
/// "Steamworks Common Redistributables": Steam's own helper, not something the user asked for.
const REDIST: u32 = 228_980;

/// What a result of Steam's scheduler means for the download.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// No connection: Steam goes on by itself.
    Net,
    /// The game runs: Steam updates it afterwards.
    Game,
    /// Steam is busy with itself and comes back to it.
    Soon,
    /// It stays like this until somebody does something.
    Bad(DownloadIssue),
}

pub fn verdict(result: &str) -> Verdict {
    let r = result.trim().to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| r.contains(w));
    match r.as_str() {
        "no connection" | "connection timeout" | "no connection to content servers" => Verdict::Net,
        "application running" => Verdict::Game,
        "still busy" | "waiting for disk" | "self updating" => Verdict::Soon,
        _ if has(&["space", "quota"]) => Verdict::Bad(DownloadIssue::NoSpace),
        _ if has(&["disk write failure", "disk read failure", "corrupt disk"]) => Verdict::Bad(DownloadIssue::DiskError),
        _ if has(&["missing file permissions"]) => Verdict::Bad(DownloadIssue::NoAccess),
        _ if has(&["file locked"]) => Verdict::Bad(DownloadIssue::FileLocked),
        _ if has(&["purchase pending", "not released", "region restricted", "parental control blocked"]) => Verdict::Bad(DownloadIssue::NotAvailable),
        _ => Verdict::Bad(DownloadIssue::StoreError),
    }
}

type Stamp = (Option<SystemTime>, u64);
type Cached = (Stamp, Option<(Manifest, Progress)>);

pub struct SteamBackend {
    root: Option<PathBuf>,
    /// Steam cannot be closed here (it runs the session): everything goes through its window.
    keep_running: bool,
    /// Reading a manifest again only when the file changed keeps a poll at a few `stat` calls.
    cache: Mutex<HashMap<PathBuf, Cached>>,
    log: Mutex<Log>,
    /// When Steam starts the updates that wait in its queue, as of the last look.
    due: Mutex<HashMap<u32, i64>>,
    /// The installed games of the last reading of the manifests; `None`: one of them could not be read.
    mark: Mutex<Option<InstalledMark>>,
}

#[derive(Debug, Clone, Default)]
struct Progress {
    done: u64,
    total: u64,
}

struct Found {
    library: PathBuf,
    path: PathBuf,
    m: Manifest,
    p: Progress,
}

impl SteamBackend {
    pub fn new(root: Option<PathBuf>) -> SteamBackend {
        let log = Log::new(root.as_ref().map(|r| r.join("logs").join("content_log.txt")).unwrap_or_default());
        SteamBackend { root, keep_running: false, cache: Mutex::default(), log: Mutex::new(log), due: Mutex::default(), mark: Mutex::default() }
    }

    pub fn keep_running(mut self, on: bool) -> SteamBackend {
        self.keep_running = on;
        self
    }

    fn libraries(&self) -> Vec<PathBuf> {
        let Some(root) = &self.root else { return Vec::new() };
        let mut v = libraries(root);
        v.retain(|p| p.join("steamapps").is_dir());
        v
    }

    fn manifests(&self) -> Vec<Found> {
        let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        let (mut out, mut fresh) = (Vec::new(), HashMap::new());
        let mut mark = self.root.as_ref().map(|_| InstalledMark::new());
        for lib in self.libraries() {
            let Ok(rd) = std::fs::read_dir(lib.join("steamapps")) else { continue };
            // an empty library is one, too: its last game may have just been removed
            let mut here = BTreeSet::new();
            for e in rd.flatten() {
                let n = e.file_name();
                let n = n.to_string_lossy();
                if !(n.starts_with("appmanifest_") && n.ends_with(".acf")) {
                    continue;
                }
                let path = e.path();
                let stamp = e.metadata().map(|m| (m.modified().ok(), m.len())).unwrap_or_default();
                let (stamp, got) = match cache.remove(&path) {
                    Some((s, v)) if s == stamp => (stamp, v),
                    old => match std::fs::read(&path) {
                        Ok(b) => (stamp, String::from_utf8(b).ok().and_then(|t| read_manifest(&t))),
                        // held right now: what was known stays, and the next look reads again
                        Err(_) => {
                            mark = None;
                            old.unwrap_or(((None, 0), None))
                        }
                    },
                };
                match &got {
                    Some((m, _)) if m.state_flags & (flag::FULLY_INSTALLED | flag::UNINSTALLING) == flag::FULLY_INSTALLED && m.appid != REDIST => {
                        here.insert(m.appid.to_string());
                    }
                    Some(_) => {}
                    None => mark = None,
                }
                if let Some((m, p)) = &got {
                    out.push(Found { library: lib.clone(), path: path.clone(), m: m.clone(), p: p.clone() });
                }
                fresh.insert(path, (stamp, got));
            }
            if let Some(m) = &mut mark {
                m.insert(lib, here);
            }
        }
        *cache = fresh;
        *self.mark.lock().unwrap_or_else(PoisonError::into_inner) = mark;
        out
    }

    fn find(&self, appid: u32) -> Vec<Found> {
        self.manifests().into_iter().filter(|f| f.m.appid == appid).collect()
    }

    /// Exactly one manifest, read fresh from disk.
    fn one(&self, appid: u32) -> Result<(Found, String), DownloadIssue> {
        let mut v = self.find(appid);
        let f = v.pop().filter(|_| v.is_empty()).ok_or(DownloadIssue::UnknownFormat)?;
        let text = std::fs::read_to_string(&f.path).map_err(|_| DownloadIssue::UnknownFormat)?;
        let (m, p) = read_manifest(&text).filter(|(m, _)| m.appid == appid).ok_or(DownloadIssue::UnknownFormat)?;
        Ok((Found { m, p, ..f }, text))
    }

    /// Name and folder Steam uses for an app, when Hex may start the install itself: a released game without a licence agreement.
    fn install_facts(&self, appid: u32) -> Option<(String, String)> {
        let info = app_info(self.root.as_ref()?, appid)?;
        let common = info.get("common")?;
        let released = common.get_str("releasestate").is_none_or(|s| s.eq_ignore_ascii_case("released"));
        let game = common.get_str("type").is_some_and(|t| t.eq_ignore_ascii_case("game") || t.eq_ignore_ascii_case("demo"));
        // Steam on a Mac installs only what has a Mac version; its own dialog says so
        let here = !cfg!(target_os = "macos") || common.get_str("oslist").is_some_and(|l| l.split(',').any(|o| o.trim() == "macos"));
        if common.get("eulas").is_some() || !released || !game || !here {
            return None;
        }
        Some((common.get_str("name").unwrap_or("").to_string(), info.path(&["config", "installdir"])?.as_str()?.to_string()))
    }

    fn library(&self, target: Option<&Path>) -> Option<PathBuf> {
        let mut libs = self.libraries().into_iter();
        match target {
            Some(t) => libs.find(|l| l == t),
            None => libs.next(),
        }
    }

    fn quiet_install(&self, req: &DownloadRequest) -> Option<Vec<FileEdit>> {
        let id = appid(&req.native_id)?;
        if self.keep_running || !req.owned || !self.find(id).is_empty() {
            return None;
        }
        let (name, dir) = self.install_facts(id)?;
        let apps = self.library(req.target.as_deref())?.join("steamapps");
        let path = apps.join(format!("appmanifest_{id}.acf"));
        let text = acf::new_manifest(id, &name, &dir, flag::UPDATE_REQUIRED | flag::UPDATE_STARTED)?;
        // a manifest Hex cannot read, or a folder with files in it: Steam's own dialog decides about it
        if path.exists() || std::fs::read_dir(apps.join("common").join(&dir)).is_ok_and(|mut d| d.next().is_some()) {
            return None;
        }
        Some(vec![FileEdit { path, before: None, after: Some(text.into_bytes()) }])
    }

    /// Half downloaded and at rest: "install" means going on with it. Steam's own dialog would only say that it is on the list already.
    fn go_on(&self, id: u32) -> Option<Vec<FileEdit>> {
        let at_work = self.log.lock().unwrap_or_else(PoisonError::into_inner).apps.get(&id).is_some_and(|l| l.phase.is_some());
        let (f, _) = self.one(id).ok()?;
        let begun = f.m.state_flags & flag::UPDATE_STARTED != 0 && f.m.state_flags & flag::FULLY_INSTALLED == 0;
        (begun && !at_work && !self.keep_running).then(|| self.resume(id).ok())?
    }

    fn resume(&self, id: u32) -> Result<Vec<FileEdit>, DownloadIssue> {
        let (f, text) = self.one(id)?;
        if f.m.state_flags & flag::UNINSTALLING != 0 {
            return Err(DownloadIssue::UnknownFormat);
        }
        let flags = (f.m.state_flags & flag::FULLY_INSTALLED) | flag::UPDATE_REQUIRED | flag::UPDATE_STARTED;
        let new = acf::set_numbers(&text, id, &[("StateFlags", flags.into(), false), ("ScheduledAutoUpdate", 0, true)]).ok_or(DownloadIssue::UnknownFormat)?;
        Ok(vec![FileEdit { path: f.path, before: Some(text.into_bytes()), after: Some(new.into_bytes()) }])
    }

    fn relocate(&self, id: u32, target: Option<&Path>) -> Result<BackendStep, DownloadIssue> {
        let bad = DownloadIssue::UnknownFormat;
        let (f, text) = self.one(id)?;
        let to_lib = self.library(Some(target.ok_or(bad)?)).ok_or(bad)?;
        let (from, to) = (f.library.join("steamapps"), to_lib.join("steamapps"));
        let dir = &f.m.install_dir;
        // only a finished, idle game; `new_manifest` checks that the folder name stays inside `common`
        let idle = f.m.state_flags & !flag::UPDATE_REQUIRED == flag::FULLY_INSTALLED && !from.join("downloading").join(id.to_string()).exists();
        if !idle || to_lib == f.library || acf::new_manifest(id, "", dir, flag::FULLY_INSTALLED).is_none() {
            return Err(bad);
        }
        let mut folders = vec![(from.join("common").join(dir), to.join("common").join(dir))];
        // several games can live in one folder (Half-Life and its expansions, the two halves of a Call of Duty): moving it for one
        // would take it from the others
        let shared = self.manifests().iter().any(|o| o.m.appid != id && o.library == f.library && o.m.install_dir.to_lowercase() == dir.to_lowercase());
        if shared || !folders[0].0.is_dir() {
            return Err(bad);
        }
        // Linux: the Proton prefix, with the saves of games that have no cloud. Left behind, the game would start anew without them.
        // It is full of links: `relocate` copies those that mean the same there and refuses the whole move for any other
        let prefix = PathBuf::from("compatdata").join(id.to_string());
        if from.join(&prefix).is_dir() {
            folders.push((from.join(&prefix), to.join(&prefix)));
        }
        let mut edits = vec![];
        // the game's workshop items live beside it and are listed in a file of their own
        let ws = PathBuf::from("workshop").join(format!("appworkshop_{id}.acf"));
        if let Ok(b) = std::fs::read(from.join(&ws)) {
            let items = PathBuf::from("workshop").join("content").join(id.to_string());
            if from.join(&items).is_dir() {
                folders.push((from.join(&items), to.join(&items)));
            }
            edits.push(FileEdit { path: to.join(&ws), before: None, after: Some(b.clone()) });
            edits.push(FileEdit { path: from.join(&ws), before: Some(b), after: None });
        }
        edits.push(FileEdit { path: to.join(format!("appmanifest_{id}.acf")), before: None, after: Some(text.clone().into_bytes()) });
        edits.push(FileEdit { path: f.path, before: Some(text.into_bytes()), after: None });
        // a leftover in the other library: known now, not after hours of copying
        if edits.iter().any(|e| e.before.is_none() && e.path.exists()) {
            return Err(bad);
        }
        Ok(BackendStep::Relocate { folders, edits })
    }
}

fn read_manifest(text: &str) -> Option<(Manifest, Progress)> {
    let m = parse_manifest(text)?;
    let v = vdf::parse_text(text).ok()?;
    let s = v.get("AppState")?;
    let n = |k: &str| s.get_u64(k).unwrap_or(0);
    let p = match n("BytesToDownload") {
        0 => Progress { done: n("BytesStaged"), total: n("BytesToStage") },
        t => Progress { done: n("BytesDownloaded"), total: t },
    };
    Some((m, p))
}

fn appid(native: &str) -> Option<u32> {
    native.parse().ok().filter(|n| *n > 0)
}

fn uri(verb: &str, id: u32) -> BackendStep {
    BackendStep::Open(LaunchCmd::uri(format!("steam://{verb}/{id}")))
}

/// Steam asks for an agreement before it installs this one.
pub fn has_agreement(root: &Path, appid: u32) -> bool {
    app_info(root, appid).is_some_and(|i| i.get("common").is_some_and(|c| c.get("eulas").is_some()))
}

impl DownloadBackend for SteamBackend {
    fn source(&self) -> Source {
        Source::Steam
    }

    fn info(&self) -> BackendInfo {
        let a = |action, route| ActionSupport { action, route: if self.keep_running { ActionRoute::ClientWindow } else { route } };
        BackendInfo {
            source: Source::Steam,
            level: ControlLevel::StartAndWatch,
            actions: vec![
                a(DownloadAction::Install, ActionRoute::ClientRestart),
                a(DownloadAction::Update, ActionRoute::ClientRestart),
                a(DownloadAction::Pause, ActionRoute::ClientStops),
                a(DownloadAction::Resume, ActionRoute::ClientRestart),
                a(DownloadAction::Move, ActionRoute::ClientRestart),
                a(DownloadAction::Cancel, ActionRoute::ClientWindow),
                a(DownloadAction::OpenClient, ActionRoute::ClientWindow),
            ]
            .into_iter()
            .filter(|s| !self.keep_running || !matches!(s.action, DownloadAction::Move | DownloadAction::Pause))
            .collect(),
            drive_choice: !self.keep_running,
            watches: true,
            shows_progress: true,
            shows_speed: true,
            installed: self.root.is_some(),
        }
    }

    fn watch(&self, client_running: bool) -> Result<Vec<ObservedDownload>, SourceError> {
        let mut log = self.log.lock().unwrap_or_else(PoisonError::into_inner);
        log.refresh();
        if !client_running {
            log.stopped();
        }
        let now = SystemTime::now();
        let from = now.duration_since(SystemTime::UNIX_EPOCH).map_or(i64::MAX, |d| d.as_secs() as i64).saturating_add(DUE_SOON);
        let (mut out, mut due) = (Vec::new(), HashMap::new());
        for f in self.manifests() {
            let (id, flags) = (f.m.appid, f.m.state_flags);
            let l = log.apps.get(&id);
            let phase = l.and_then(|l| l.phase);
            let active = flags & (flag::UPDATE_REQUIRED | flag::UPDATE_RUNNING | flag::UPDATE_PAUSED | flag::UPDATE_STARTED) != 0;
            // the log is ahead of the manifest: an app it works on counts even while the manifest still says "idle"
            if id == REDIST || flags & flag::UNINSTALLING != 0 || (!active && phase.is_none() && flags & flag::FULLY_INSTALLED != 0) {
                continue;
            }
            let error = l.and_then(|l| l.error.as_deref()).filter(|_| client_running).map(verdict);
            let (state, issue, wait) = match (phase, error) {
                (Some(p), _) => (p, None, None),
                (_, Some(Verdict::Bad(issue))) => (DownloadState::Failed, Some(issue), None),
                _ if flags & flag::UPDATE_PAUSED != 0 || l.is_some_and(|l| l.suspended) => (DownloadState::Paused, None, None),
                (_, Some(Verdict::Net)) => (DownloadState::Queued, None, Some(DownloadWait::NoConnection)),
                (_, Some(Verdict::Game)) => (DownloadState::Queued, None, Some(DownloadWait::GameRunning)),
                _ if !client_running && flags & flag::UPDATE_STARTED != 0 => (DownloadState::Paused, None, None),
                _ => (DownloadState::Queued, None, None),
            };
            if let Some(at) = l.and_then(|l| l.due_at).filter(|at| client_running && state == DownloadState::Queued && wait.is_none() && *at > from) {
                due.insert(id, at);
            }
            let (mut done, mut total, speed) = log.progress(id, now);
            let estimated = state == DownloadState::Downloading && done.is_some_and(|d| d > f.p.done);
            if !estimated && f.p.total > 0 {
                (done, total) = (Some(f.p.done.max(done.unwrap_or(0)).min(f.p.total)), Some(f.p.total));
            }
            out.push(ObservedDownload {
                native_id: id.to_string(),
                title: Some(f.m.name.clone()).filter(|n| !n.is_empty()),
                kind: if flags & flag::FULLY_INSTALLED != 0 { DownloadKind::Update } else { DownloadKind::Install },
                state,
                issue,
                bytes_done: done,
                bytes_total: total,
                estimated,
                speed_bps: speed.filter(|_| state == DownloadState::Downloading),
                wait,
                folder: Some(f.library),
            });
        }
        *self.due.lock().unwrap_or_else(PoisonError::into_inner) = due;
        Ok(out)
    }

    fn installed_mark(&self) -> Option<InstalledMark> {
        self.mark.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn due_at(&self, native_id: &str) -> Option<i64> {
        self.due.lock().unwrap_or_else(PoisonError::into_inner).get(&appid(native_id)?).copied()
    }

    fn busy_elsewhere(&self) -> bool {
        self.log.lock().unwrap_or_else(PoisonError::into_inner).workshop
    }

    fn is_installed(&self, native_id: &str) -> bool {
        appid(native_id).is_some_and(|id| self.find(id).iter().any(|f| f.m.state_flags & flag::FULLY_INSTALLED != 0))
    }

    fn targets(&self) -> Vec<DownloadTarget> {
        let libs = self.libraries();
        libs.into_iter().enumerate().map(|(i, path)| DownloadTarget { path, drive: String::new(), free_bytes: None, fits: None, is_default: i == 0 }).collect()
    }

    fn route(&self, req: &DownloadRequest) -> Result<ActionRoute, DownloadIssue> {
        let id = appid(&req.native_id).ok_or(DownloadIssue::UnknownFormat)?;
        self.root.as_ref().ok_or(DownloadIssue::ClientMissing)?;
        Ok(match req.action {
            DownloadAction::Move | DownloadAction::Pause if self.keep_running => return Err(DownloadIssue::StartFailed),
            DownloadAction::Update | DownloadAction::Resume if self.keep_running => ActionRoute::ClientWindow,
            DownloadAction::Install if self.quiet_install(req).or_else(|| self.go_on(id)).is_some() => ActionRoute::ClientRestart,
            DownloadAction::Update | DownloadAction::Resume => self.resume(id).map(|_| ActionRoute::ClientRestart)?,
            DownloadAction::Move if req.target.is_some() => self.relocate(id, req.target.as_deref()).map(|_| ActionRoute::ClientRestart)?,
            // the folder is not chosen yet
            DownloadAction::Move => self.one(id).map(|_| ActionRoute::ClientRestart)?,
            DownloadAction::Pause => self.one(id).map(|_| ActionRoute::ClientStops)?,
            _ => ActionRoute::ClientWindow,
        })
    }

    fn may_recover(&self, native_id: &str, files: &[&Path], folders: &[(PathBuf, PathBuf)]) -> bool {
        let Ok(id) = native_id.parse::<u32>() else { return false };
        let apps: Vec<PathBuf> = self.libraries().iter().map(|l| l.join("steamapps")).collect();
        let file = |p: &Path| {
            let names = [format!("appmanifest_{id}.acf"), format!("workshop/appworkshop_{id}.acf")];
            apps.iter().any(|a| names.iter().any(|n| same(p, &a.join(n))))
        };
        let folder = |p: &Path| {
            let common = p.parent().is_some_and(|d| apps.iter().any(|a| same(d, &a.join("common"))));
            // the Proton prefix (Linux) goes along with the game, see `relocate`
            common || apps.iter().any(|a| ["workshop/content", "compatdata"].iter().any(|n| same(p, &a.join(n).join(id.to_string()))))
        };
        files.iter().all(|p| file(p)) && folders.iter().all(|(f, t)| folder(f) && folder(t))
    }

    fn step(&self, req: &DownloadRequest) -> Result<BackendStep, DownloadIssue> {
        let id = appid(&req.native_id).ok_or(DownloadIssue::UnknownFormat)?;
        self.root.as_ref().ok_or(DownloadIssue::ClientMissing)?;
        let window = || Ok(BackendStep::Open(LaunchCmd::uri("steam://open/downloads")));
        match req.action {
            DownloadAction::Move | DownloadAction::Pause if self.keep_running => Err(DownloadIssue::StartFailed),
            DownloadAction::Update | DownloadAction::Resume if self.keep_running => window(),
            DownloadAction::Install => Ok(self.quiet_install(req).or_else(|| self.go_on(id)).map_or_else(|| uri("install", id), BackendStep::Edit)),
            DownloadAction::Update | DownloadAction::Resume => self.resume(id).map(BackendStep::Edit),
            DownloadAction::Move => self.relocate(id, req.target.as_deref()),
            // Steam asks before it deletes
            DownloadAction::Cancel => Ok(uri("uninstall", id)),
            DownloadAction::OpenClient => window(),
            // a manifest Hex does not understand could not be resumed from Hex either
            DownloadAction::Pause => self.one(id).map(|_| BackendStep::Close),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::relocate;
    use crate::testdir::Dir;

    pub fn manifest(id: u32, flags: u32, dir: &str) -> String {
        format!("\"AppState\"\n{{\n\t\"appid\"\t\t\"{id}\"\n\t\"name\"\t\t\"Game {id}\"\n\t\"StateFlags\"\t\t\"{flags}\"\n\t\"installdir\"\t\t\"{dir}\"\n\t\"BytesToDownload\"\t\t\"1000\"\n\t\"BytesDownloaded\"\t\t\"250\"\n\t\"ScheduledAutoUpdate\"\t\t\"5\"\n}}\n")
    }

    /// One app in the version 0x28 format (keys inline).
    fn appinfo(id: u32, eula: bool, state: &str) -> Vec<u8> {
        fn s(b: &mut Vec<u8>, k: &str, v: &str) {
            b.push(1);
            b.extend([k.as_bytes(), &[0], v.as_bytes(), &[0]].concat());
        }
        fn open(b: &mut Vec<u8>, k: &str) {
            b.push(0);
            b.extend([k.as_bytes(), &[0]].concat());
        }
        let mut kv = Vec::new();
        open(&mut kv, "appinfo");
        open(&mut kv, "common");
        s(&mut kv, "name", "New Game");
        s(&mut kv, "type", "Game");
        s(&mut kv, "releasestate", state);
        s(&mut kv, "oslist", "windows,macos,linux");
        if eula {
            open(&mut kv, "eulas");
            kv.push(8);
        }
        kv.push(8);
        open(&mut kv, "config");
        s(&mut kv, "installdir", "NewGame");
        kv.extend([8, 8, 8]);
        let mut out = Vec::new();
        for n in [0x0756_4428u32, 1, id, 60 + kv.len() as u32] {
            out.extend(n.to_le_bytes());
        }
        out.extend([0u8; 60]);
        out.extend(kv);
        out.extend(0u32.to_le_bytes());
        out
    }

    fn esc(p: &Path) -> String {
        p.to_string_lossy().replace('\\', "\\\\")
    }

    pub fn setup(d: &Dir) -> SteamBackend {
        let (main, lib2) = (d.0.join("steam"), d.0.join("lib2"));
        std::fs::create_dir_all(lib2.join("steamapps").join("common")).unwrap();
        d.put(
            "steam/steamapps/libraryfolders.vdf",
            &format!("\"libraryfolders\" {{ \"0\" {{ \"path\" \"{}\" }} \"1\" {{ \"path\" \"{}\" }} }}", esc(&main), esc(&lib2)),
        );
        std::fs::create_dir_all(main.join("appcache")).unwrap();
        std::fs::write(main.join("appcache").join("appinfo.vdf"), appinfo(77, false, "released")).unwrap();
        SteamBackend::new(Some(main))
    }

    /// Steam closes its file without another change: the look that found it held must not count as the answer.
    #[cfg(windows)]
    #[test]
    fn a_manifest_that_was_in_use_is_read_at_the_next_look() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = Dir::new("steam-held");
        let b = setup(&d);
        let rel = "steam/steamapps/appmanifest_5.acf";
        let held = || std::fs::File::options().read(true).share_mode(0).open(d.0.join(rel)).unwrap();
        d.put(rel, &manifest(5, 4, "Five"));
        let hold = held();
        assert!(!b.is_installed("5"));
        drop(hold);
        assert!(b.is_installed("5"));
        // what was known stays while the new text cannot be read
        d.put(rel, &(manifest(5, 1026, "Five") + "\n"));
        let hold = held();
        assert!(b.is_installed("5"));
        drop(hold);
        assert!(!b.is_installed("5"));
    }

    pub fn req(id: u32, action: DownloadAction, target: Option<PathBuf>) -> DownloadRequest {
        DownloadRequest {
            id: format!("steam:{id}"),
            source: Source::Steam,
            native_id: id.to_string(),
            title: "T".into(),
            action,
            target,
            owned: true,
            install_dir: None,
            size_bytes: None,
            variant: None,
            at: 0,
        }
    }

    #[test]
    fn watches_manifests_and_log() {
        let d = Dir::new("steam");
        let b = setup(&d);
        d.put("steam/steamapps/appmanifest_1.acf", &manifest(1, 4, "One"));
        d.put("steam/steamapps/appmanifest_2.acf", &manifest(2, 1026, "Two"));
        d.put("lib2/steamapps/appmanifest_3.acf", &manifest(3, 6, "Three"));
        d.put("lib2/steamapps/appmanifest_4.acf", &manifest(4, 518, "Four"));
        d.put("steam/logs/content_log.txt", "[2026-12-23 04:00:01] AppID 2 update started : download 250/1000, store 0/0, stage 0/3\n[2026-12-23 04:00:01] AppID 2 App update changed : Running Update,Downloading,\n");
        let find = |v: &[ObservedDownload], id: &str| v.iter().find(|x| x.native_id == id).cloned();
        let v = b.watch(true).unwrap();
        assert!(find(&v, "1").is_none());
        let two = find(&v, "2").unwrap();
        assert_eq!((two.state, two.kind, two.bytes_done, two.bytes_total), (DownloadState::Downloading, DownloadKind::Install, Some(250), Some(1000)));
        let three = find(&v, "3").unwrap();
        assert_eq!((three.state, three.kind), (DownloadState::Queued, DownloadKind::Update));
        assert_eq!(find(&v, "4").unwrap().state, DownloadState::Paused);
        // Steam is gone: nothing downloads any more
        assert_eq!(find(&b.watch(false).unwrap(), "2").unwrap().state, DownloadState::Paused);
        assert!(b.is_installed("1") && !b.is_installed("2") && !b.is_installed("99"));
    }

    #[test]
    fn a_lost_connection_waits_and_a_real_failure_says_which() {
        let d = Dir::new("steam-verdict");
        let b = setup(&d);
        d.put("steam/steamapps/appmanifest_2.acf", &manifest(2, 1030, "Two"));
        let log = std::cell::RefCell::new(String::new());
        let after = |lines: &str| {
            log.borrow_mut().push_str(lines);
            d.put("steam/logs/content_log.txt", &log.borrow());
            let o = b.watch(true).unwrap().remove(0);
            (o.state, o.wait, o.issue)
        };
        let (queued, failed) = (DownloadState::Queued, DownloadState::Failed);
        let run = "[2026-12-23 04:00:01] AppID 2 App update changed : Running Update,Downloading,\n[2026-12-23 04:00:02] AppID 2 App update changed : None\n";
        let end =
            |r: &str, state: &str| format!("{run}[2026-12-23 04:00:03] AppID 2 scheduler finished : removed from schedule (result {r}, state {state}) \n");
        assert_eq!(after(&end("Connection timeout", "0x41a")), (queued, Some(DownloadWait::NoConnection), None));
        assert_eq!(after("[2026-12-23 04:00:38] AppID 2 scheduler update : Priority First, 0 seconds\n"), (queued, None, None));
        assert_eq!(after(&end("Application Running", "0x406")), (queued, Some(DownloadWait::GameRunning), None));
        assert_eq!(after(&end("Still busy", "0x406")), (queued, None, None));
        assert_eq!(after(&end("Missing file permissions", "0x406")), (failed, None, Some(DownloadIssue::NoAccess)));
        assert_eq!(after(&end("Never heard of", "0x406")), (failed, None, Some(DownloadIssue::StoreError)));
        assert_eq!(b.watch(false).unwrap()[0].issue, None, "Steam is closed: its error says nothing now");
        d.put("steam/steamapps/appmanifest_2.acf", &manifest(2, 1542, "Two"));
        assert_eq!(after(&end("Disk write failure", "0x212")), (failed, None, Some(DownloadIssue::DiskError)));
        assert_eq!(after(&end("No connection", "0x212")), (DownloadState::Paused, None, None));
    }

    #[test]
    fn every_result_has_a_verdict() {
        for (r, v) in [
            ("No connection to content servers", Verdict::Net),
            ("NO CONNECTION", Verdict::Net),
            ("Waiting for disk", Verdict::Soon),
            ("Not enough disk space", Verdict::Bad(DownloadIssue::NoSpace)),
            ("Disk quota exceeded", Verdict::Bad(DownloadIssue::NoSpace)),
            ("Content file locked", Verdict::Bad(DownloadIssue::FileLocked)),
            ("Region restricted", Verdict::Bad(DownloadIssue::NotAvailable)),
            ("No connection lines", Verdict::Bad(DownloadIssue::StoreError)),
        ] {
            assert_eq!(verdict(r), v, "{r}");
        }
    }

    #[test]
    fn quiet_install_only_for_an_owned_released_game_without_agreement() {
        let d = Dir::new("steam");
        let b = setup(&d);
        let info = d.0.join("steam").join("appcache").join("appinfo.vdf");
        let r = req(77, DownloadAction::Install, Some(d.0.join("lib2")));
        assert_eq!(b.route(&r), Ok(ActionRoute::ClientRestart));
        let BackendStep::Edit(e) = b.step(&r).unwrap() else { panic!() };
        assert_eq!((e.len(), e[0].path.clone(), e[0].before.clone()), (1, d.0.join("lib2").join("steamapps").join("appmanifest_77.acf"), None));
        let m = parse_manifest(std::str::from_utf8(e[0].after.as_ref().unwrap()).unwrap()).unwrap();
        assert_eq!((m.appid, m.state_flags, m.install_dir.as_str()), (77, 1026, "NewGame"));

        let window = |r: &DownloadRequest| {
            assert_eq!(b.route(r), Ok(ActionRoute::ClientWindow));
            assert_eq!(b.step(r), Ok(uri("install", appid(&r.native_id).unwrap())));
        };
        window(&DownloadRequest { owned: false, ..r.clone() });
        window(&DownloadRequest { target: Some(d.0.join("elsewhere")), ..r.clone() });
        window(&req(78, DownloadAction::Install, None));
        std::fs::write(&info, appinfo(77, true, "released")).unwrap();
        assert!(has_agreement(&d.0.join("steam"), 77) && !has_agreement(&d.0.join("steam"), 78));
        window(&r);
        std::fs::write(&info, appinfo(77, false, "prerelease")).unwrap();
        window(&r);
        std::fs::write(&info, appinfo(77, false, "released")).unwrap();
        d.put("lib2/steamapps/common/NewGame/something", "x");
        window(&r);
    }

    #[test]
    fn to_install_what_is_half_there_is_to_go_on() {
        let d = Dir::new("steam-goon");
        let b = setup(&d);
        let r = req(2, DownloadAction::Install, Some(d.0.join("lib2")));
        d.put("steam/steamapps/appmanifest_2.acf", &manifest(2, 1538, "Two"));
        assert_eq!(b.route(&r), Ok(ActionRoute::ClientRestart));
        let BackendStep::Edit(e) = b.step(&r).unwrap() else { panic!() };
        assert_eq!(e[0].path, d.0.join("steam/steamapps/appmanifest_2.acf"), "in the library where it began");
        assert!(String::from_utf8(e[0].after.clone().unwrap()).unwrap().contains("\"1026\""));
        // Steam works on it: nothing to do but to show it
        d.put("steam/logs/content_log.txt", "[2026-12-23 04:00:01] AppID 2 update started : download 250/1000, store 0/0, stage 0/3\n[2026-12-23 04:00:01] AppID 2 App update changed : Running Update,Downloading,\n");
        b.watch(true).unwrap();
        assert_eq!(b.step(&r), Ok(uri("install", 2)));
        // an update of an installed game is no install
        d.put("steam/steamapps/appmanifest_3.acf", &manifest(3, 1030, "Three"));
        assert_eq!(b.step(&req(3, DownloadAction::Install, None)), Ok(uri("install", 3)));
        assert_eq!(setup(&d).keep_running(true).step(&r), Ok(uri("install", 2)));
    }

    #[test]
    fn resume_keeps_everything_else() {
        let d = Dir::new("steam");
        let b = setup(&d);
        let text = manifest(4, 518, "Four");
        d.put("lib2/steamapps/appmanifest_4.acf", &text);
        let BackendStep::Edit(e) = b.step(&req(4, DownloadAction::Resume, None)).unwrap() else { panic!() };
        assert_eq!(String::from_utf8(e[0].after.clone().unwrap()).unwrap(), text.replace("\"518\"", "\"1030\"").replace("\"5\"", "\"0\""));
        d.put("lib2/steamapps/appmanifest_4.acf", "{ something new }");
        assert!(b.step(&req(4, DownloadAction::Resume, None)).is_err());
        assert!(b.step(&req(4, DownloadAction::Pause, None)).is_err());
        d.put("lib2/steamapps/appmanifest_4.acf", &text);
        assert_eq!(b.step(&req(4, DownloadAction::Pause, None)), Ok(BackendStep::Close));
    }

    #[test]
    fn a_steam_that_runs_the_session_is_never_restarted() {
        let d = Dir::new("steam");
        let b = setup(&d).keep_running(true);
        d.put("steam/steamapps/appmanifest_1.acf", &manifest(1, 4, "One"));
        d.put("steam/steamapps/common/One/g.exe", "x");
        assert!(b.info().actions.iter().all(|a| a.route == ActionRoute::ClientWindow && !matches!(a.action, DownloadAction::Move | DownloadAction::Pause)));
        for a in [DownloadAction::Update, DownloadAction::Resume, DownloadAction::OpenClient] {
            assert_eq!(b.route(&req(1, a, None)), Ok(ActionRoute::ClientWindow));
            assert!(matches!(b.step(&req(1, a, None)), Ok(BackendStep::Open(_))));
        }
        assert_eq!(b.step(&req(77, DownloadAction::Install, None)), Ok(uri("install", 77)));
        assert!(b.step(&req(1, DownloadAction::Move, Some(d.0.join("lib2")))).is_err());
        assert!(b.route(&req(1, DownloadAction::Pause, None)).is_err() && b.step(&req(1, DownloadAction::Pause, None)).is_err());
    }

    #[test]
    fn move_takes_only_an_idle_game_and_its_workshop_items() {
        let d = Dir::new("steam");
        let b = setup(&d);
        d.put("steam/steamapps/appmanifest_1.acf", &manifest(1, 4, "One"));
        d.put("steam/steamapps/common/One/g.exe", "x");
        d.put("steam/steamapps/workshop/appworkshop_1.acf", "ws");
        d.put("steam/steamapps/workshop/content/1/9/item", "x");
        let r = req(1, DownloadAction::Move, Some(d.0.join("lib2")));
        let BackendStep::Relocate { folders, edits } = b.step(&r).unwrap() else { panic!() };
        assert_eq!((folders.len(), edits.len()), (2, 4));
        assert!(folders.iter().all(|(f, t)| f.starts_with(d.0.join("steam")) && t.starts_with(d.0.join("lib2"))));
        d.put("steam/steamapps/compatdata/1/pfx/drive_c/save", "x");
        let BackendStep::Relocate { folders, edits } = b.step(&r).unwrap() else { panic!() };
        assert!(folders.iter().any(|(_, t)| *t == d.0.join("lib2").join("steamapps").join("compatdata").join("1")), "the Proton prefix goes along");
        let files: Vec<&Path> = edits.iter().map(|e| e.path.as_path()).collect();
        assert!(b.may_recover("1", &files, &folders), "and a move with it can be put right after a crash");
        assert!(!b.may_recover("2", &files, &folders), "not another game's prefix");
        // left behind, the save of a game without a cloud would be lost to it
        for (from, to) in &folders {
            let files = relocate::list(from).unwrap();
            relocate::copy(from, to, &files, &mut |_| true).unwrap();
            relocate::settle(to).unwrap();
        }
        assert_eq!(std::fs::read_to_string(d.0.join("lib2/steamapps/compatdata/1/pfx/drive_c/save")).unwrap(), "x");
        folders.iter().for_each(|(_, to)| relocate::delete_tree(to).unwrap());
        assert!(b.step(&DownloadRequest { target: Some(d.0.join("steam")), ..r.clone() }).is_err(), "same library");
        assert!(b.step(&DownloadRequest { target: Some(d.0.join("x")), ..r.clone() }).is_err(), "not a library");
        d.put("lib2/steamapps/workshop/appworkshop_1.acf", "left behind");
        assert!(b.step(&r).is_err());
        std::fs::remove_file(d.0.join("lib2/steamapps/workshop/appworkshop_1.acf")).unwrap();
        d.put("steam/steamapps/appmanifest_5.acf", &manifest(5, 4, "ONE"));
        assert!(b.step(&r).is_err(), "another game lives in the same folder");
        std::fs::remove_file(d.0.join("steam/steamapps/appmanifest_5.acf")).unwrap();
        assert!(b.step(&r).is_ok());
        for flags in [1030, 68, 1026] {
            d.put("steam/steamapps/appmanifest_1.acf", &manifest(1, flags, "One"));
            assert!(b.step(&r).is_err(), "{flags}");
        }
        d.put("steam/steamapps/appmanifest_1.acf", &manifest(1, 4, ".."));
        assert!(b.step(&r).is_err());
    }
}
