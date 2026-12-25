//! One queue and one history for every store. A thread polls the backends (seldom when idle, not at all while a game runs and
//! nothing downloads) and works through the queue: requests that need the client closed wait until no game runs and the store
//! downloads nothing, then all of them are done in one restart of the client.

use crate::safe::{self, Journal, Stage};
use crate::{place, relocate};
use hex_core::{
    ActionRoute, ActionSupport, BackendInfo, BackendStep, DownloadAction, DownloadBackend, DownloadIssue, DownloadItem, DownloadKind, DownloadPlan,
    DownloadRequest, DownloadState, DownloadTarget, DownloadWait, DownloadsView, FileEdit, InstalledMark, LaunchCmd, ObservedDownload, Source,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, RwLock};
use std::time::{Duration, Instant};

const RECENT: usize = 30;
const JOURNAL: &str = "downloads-journal";
/// Cloud saves can make a client slow to leave.
const EXIT_WAIT: Duration = Duration::from_secs(90);
const EXIT_POLL: Duration = Duration::from_millis(500);
/// A breath after the client is gone, before its files are touched.
const SETTLE: Duration = Duration::from_secs(1);
/// A client that leaves this many seconds after Hex gave up waiting still leaves because of Hex.
const EXIT_LATE: i64 = 600;
/// A client that Hex started has this many seconds to come up, and this many after that to take up its work. Until then a download it
/// was given is being prepared: its files still say "stopped", and offering to resume it would ask for the same thing again.
const COMES_UP: i64 = 120;
const TAKES_UP: i64 = 20;
/// Free space left on the drive after a move.
const SPARE: u64 = 512 << 20;

/// Everything outside this crate: processes, games, the library, the UI. The app brings the real one, tests a fake.
pub trait Host: Send + Sync {
    fn client_running(&self, s: Source) -> bool;
    /// A game Hex knows to be running. Asked every few seconds, so it is cheap.
    fn game_running(&self) -> bool;
    /// Looks at the processes themselves, also for games started outside Hex. Asked right before a client is closed.
    fn game_running_now(&self) -> bool;
    /// The client runs something for the user, a helper that is no game too, and would take it away with its exit. Cheap.
    fn client_holds(&self, _: Source) -> bool {
        false
    }
    /// What has to be closed when that is not a game Hex shows as running; `None`: unknown, or not to be named. Not under the state lock.
    fn in_the_way(&self) -> Option<String> {
        None
    }
    /// The client's own exit command. `Err` when it has none.
    fn exit_client(&self, s: Source) -> io::Result<()>;
    /// Starts the client in the tray.
    fn start_quiet(&self, s: Source) -> io::Result<()>;
    fn open(&self, cmd: &LaunchCmd) -> Result<(), String>;
    fn free_bytes(&self, p: &Path) -> Option<u64>;
    /// Short name of the drive a folder is on. Called under the state lock: may answer from a list read earlier.
    fn drive_name(&self, p: &Path) -> String;
    /// The store asks the user something right now: the game it is about, or an empty id when that is not known. Its client is not
    /// closed then, the question would be lost. Cheap: called under the state lock.
    fn question(&self, _: Source) -> Option<String> {
        None
    }
    fn title(&self, game_id: &str) -> Option<String>;
    fn wait(&self, d: Duration);
    fn changed(&self, view: &DownloadsView);
    fn finished(&self, item: &DownloadItem);
    /// The store installed or removed a game without a download that was seen here.
    fn library_changed(&self, _: Source) {}
    fn now(&self) -> i64;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Known {
    item: DownloadItem,
    /// It was seen working, so its disappearance means "finished" and not "taken off the list".
    busy: bool,
}

/// `downloads.json` in the profile.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Saved {
    queue: Vec<DownloadRequest>,
    known: HashMap<String, Known>,
    recent: Vec<DownloadItem>,
    /// Paused by closing the client. Forgotten when the client runs again.
    held: HashSet<String>,
}

#[derive(Default)]
struct State {
    saved: Saved,
    waits: HashMap<Source, DownloadWait>,
    /// The name of what `DownloadWait::GameRunning` waits for.
    in_the_way: Option<String>,
    /// What Hex itself is doing now (a move, or a change that needs the client closed).
    op: Option<DownloadItem>,
    /// id -> (bytes, when, smoothed speed)
    speed: HashMap<String, (u64, Instant, Option<f64>)>,
    view: DownloadsView,
    saved_key: String,
    /// Clients that were asked to exit and did not in time, and when.
    asked: HashMap<Source, i64>,
    /// Downloads given to a client that Hex just started: id -> until when it may take, and whether the client is up.
    starting: HashMap<String, (i64, bool)>,
    /// What each store had installed at the last look that could read everything.
    marks: HashMap<Source, InstalledMark>,
    /// Stores with a download that ended since then: the libraries are being read again already.
    ended: HashSet<Source>,
}

impl State {
    /// A store's own installs and removals since the last look. A folder that came or went is a drive, and other code's business.
    fn moved_by_itself(&mut self, source: Source, now: InstalledMark) -> bool {
        let known = self.ended.remove(&source);
        let old = self.marks.insert(source, now);
        let (Some(old), Some(new)) = (old, self.marks.get(&source)) else { return false };
        !known && old.iter().any(|(dir, ids)| new.get(dir).is_some_and(|n| n != ids))
    }
}

pub struct DownloadService {
    host: Arc<dyn Host>,
    backends: RwLock<Vec<Arc<dyn DownloadBackend>>>,
    dir: PathBuf,
    state: Mutex<State>,
    /// Held during a look at the stores; taken before `state`.
    looks: Mutex<()>,
    begun: std::sync::Once,
    cancel: AtomicBool,
    wake: (Mutex<bool>, Condvar),
}

/// Why a job stopped.
enum Stop {
    Failed(DownloadIssue),
    Cancelled,
    /// Not now: the request stays in the queue.
    Later,
}
impl From<DownloadIssue> for Stop {
    fn from(i: DownloadIssue) -> Stop {
        Stop::Failed(i)
    }
}

/// Marks the folders without room and answers which one to offer first: the drive with the most room, of equal ones the store's own choice.
fn choose(targets: &mut [DownloadTarget], need: Option<u64>) -> usize {
    for t in targets.iter_mut() {
        t.fits = need.zip(t.free_bytes).map(|(n, f)| f >= n);
    }
    (0..targets.len()).max_by_key(|&i| (targets[i].free_bytes, targets[i].is_default, std::cmp::Reverse(i))).unwrap_or(0)
}

/// How long until the next look.
pub fn interval(busy: bool, waiting: bool, game: bool, background: bool) -> Duration {
    Duration::from_secs(match (busy, waiting, game || background) {
        (true, _, false) => 2,
        (true, _, true) => 10,
        (_, true, _) => 5,
        (_, _, false) => 20,
        (_, _, true) => 60,
    })
}

fn kind_of(a: DownloadAction) -> DownloadKind {
    match a {
        DownloadAction::Move => DownloadKind::Move,
        DownloadAction::Update => DownloadKind::Update,
        _ => DownloadKind::Install,
    }
}

impl DownloadService {
    /// `dir`: the profile folder (state, journal, backups).
    pub fn new(host: Arc<dyn Host>, backends: Vec<Box<dyn DownloadBackend>>, dir: PathBuf) -> DownloadService {
        // not a plain read: a file that is only locked for a moment would be taken for an empty list and written over
        let saved = hex_store::persist::read_json_mended::<Saved>(&dir.join("downloads.json")).ok().and_then(|r| r.0).unwrap_or_default();
        let view = DownloadsView { recent: saved.recent.clone(), ..Default::default() };
        let state = Mutex::new(State { saved, view, ..Default::default() });
        DownloadService {
            host,
            backends: RwLock::new(backends.into_iter().map(Arc::from).collect()),
            dir,
            state,
            looks: Mutex::new(()),
            begun: std::sync::Once::new(),
            cancel: AtomicBool::new(false),
            wake: (Mutex::new(false), Condvar::new()),
        }
    }

    /// Puts right what a crash left and looks at the stores, once; whoever comes meanwhile waits for it. The page asks for the list before
    /// the polling begins, and without this a game that is half downloaded would offer to be installed until then.
    pub fn first_look(&self) {
        self.begun.call_once(|| {
            self.recover();
            self.tick();
        });
    }

    /// Starts the polling thread. `background`: the window is hidden or a game is in front. `aligned` moves a wait to the moment at which the
    /// other loops wake then, too.
    pub fn start(self: &Arc<Self>, background: fn() -> bool, aligned: fn(Duration) -> Duration) {
        let me = self.clone();
        let _ = std::thread::Builder::new().name("hex-downloads".into()).spawn(move || {
            me.first_look();
            loop {
                me.tick();
                if me.ready() {
                    let job = me.clone();
                    let _ = std::thread::Builder::new().name("hex-downloads-job".into()).spawn(move || job.run_next());
                }
                let (busy, waiting) = {
                    let s = me.lock();
                    (s.op.is_some() || s.view.active.iter().any(|i| i.state.is_busy()), !s.saved.queue.is_empty() || !s.asked.is_empty())
                };
                let d = interval(busy, waiting, me.host.game_running(), background());
                me.sleep(if background() { aligned(d) } else { d });
            }
        });
    }

    fn sleep(&self, d: Duration) {
        let g = self.wake.0.lock().unwrap_or_else(PoisonError::into_inner);
        let mut g = self.wake.1.wait_timeout_while(g, d, |woken| !*woken).unwrap_or_else(PoisonError::into_inner).0;
        *g = false;
    }
    /// Ends the pause before the next look at the stores.
    pub fn look_soon(&self) {
        self.wake();
    }
    fn wake(&self) {
        *self.wake.0.lock().unwrap_or_else(PoisonError::into_inner) = true;
        self.wake.1.notify_all();
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
    fn backends(&self) -> Vec<Arc<dyn DownloadBackend>> {
        self.backends.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn backend(&self, s: Source) -> Option<Arc<dyn DownloadBackend>> {
        self.backends().into_iter().find(|b| b.source() == s)
    }

    /// The store's client came to this computer.
    pub fn replace_backend(&self, new: Box<dyn DownloadBackend>) {
        let mut all = self.backends.write().unwrap_or_else(PoisonError::into_inner);
        if let Some(b) = all.iter_mut().find(|b| b.source() == new.source()) {
            *b = Arc::from(new);
        }
    }
    /// One file per piece of work: one that could not be ended (an old folder in use, a store's file that is held) stays for the next
    /// start, and what is done after it must not write over it.
    fn journals(&self) -> Vec<PathBuf> {
        let number = |name: &str| match name.strip_prefix(JOURNAL)?.strip_suffix(".json")? {
            "" => Some(1),
            n => n.strip_prefix('-')?.parse::<u32>().ok(),
        };
        let files = std::fs::read_dir(&self.dir).into_iter().flatten().flatten();
        let mut all: Vec<_> = files.filter_map(|f| Some((number(f.file_name().to_str()?)?, f.path()))).collect();
        all.sort();
        all.into_iter().map(|j| j.1).collect()
    }
    fn free_journal(&self) -> PathBuf {
        let mut free = self.dir.join(format!("{JOURNAL}.json"));
        let mut n = 1;
        while free.exists() {
            n += 1;
            free = self.dir.join(format!("{JOURNAL}-{n}.json"));
        }
        free
    }

    /// Hex itself is moving a game or changing a store's files now.
    pub fn working(&self) -> bool {
        self.lock().op.is_some()
    }
    pub fn view(&self) -> DownloadsView {
        self.lock().view.clone()
    }
    /// A question of a store came or went: the rows say so at once.
    pub fn questions_changed(&self) {
        self.publish(&mut self.lock(), None);
    }
    pub fn stores(&self) -> Vec<BackendInfo> {
        self.backends().iter().map(|b| b.info()).collect()
    }

    /// A client that is not running needs no restart: the change is made and it starts in the tray.
    fn seen_route(&self, r: ActionRoute, s: Source) -> ActionRoute {
        if r == ActionRoute::ClientRestart && !self.host.client_running(s) {
            ActionRoute::Quiet
        } else {
            r
        }
    }

    /// What will happen, and what the user can choose.
    pub fn plan(&self, req: &DownloadRequest) -> Result<DownloadPlan, DownloadIssue> {
        let b = self.backend(req.source).ok_or(DownloadIssue::ClientMissing)?;
        let route = b.route(req)?;
        let mut targets = match (req.action, route) {
            (DownloadAction::Move, _) | (DownloadAction::Install, ActionRoute::ClientRestart | ActionRoute::Quiet) => b.targets(),
            _ => Vec::new(),
        };
        if req.action == DownloadAction::Move {
            targets.retain(|t| !req.install_dir.as_ref().is_some_and(|d| d.starts_with(&t.path)));
        }
        if req.action == DownloadAction::Install {
            // what is half there goes on where it began
            let begun = self.lock().saved.known.get(&req.id).filter(|k| k.item.kind == DownloadKind::Install).and_then(|k| k.item.folder.clone());
            if let Some(f) = begun.filter(|f| targets.iter().any(|t| t.path == *f)) {
                targets.retain(|t| t.path == f);
            }
        }
        for t in &mut targets {
            t.free_bytes = self.host.free_bytes(&t.path);
            t.drive = self.host.drive_name(&t.path);
        }
        let (variants, size) = if b.drives() && route == ActionRoute::Quiet { b.offer(req)? } else { (Vec::new(), None) };
        let size_bytes = size.or(req.size_bytes);
        let need = size_bytes.map(|n| if req.action == DownloadAction::Move { n + SPARE } else { n });
        let preferred = choose(&mut targets, need);
        let route = self.seen_route(route, req.source);
        Ok(DownloadPlan { id: req.id.clone(), action: req.action, route, targets, preferred, size_bytes, variants })
    }

    /// Does it now (a window or link of the store) or puts it in the queue. Answers what the user will see of the client.
    pub fn request(&self, mut req: DownloadRequest) -> Result<ActionRoute, DownloadIssue> {
        if req.action == DownloadAction::Cancel && self.cancel_own(&req.id) {
            return Ok(ActionRoute::Quiet);
        }
        let b = self.backend(req.source).ok_or(DownloadIssue::ClientMissing)?;
        let route = b.route(&req)?;
        if route == ActionRoute::ClientStops {
            return self.pause(&*b, &req).map(|()| route);
        }
        if b.drives() && route == ActionRoute::Quiet {
            b.act(&req)?;
            // a failure from before is history now
            self.lock().saved.recent.retain(|r| r.id != req.id || r.state != DownloadState::Failed);
            self.tick();
            // it is Hex's own download, although it is found by looking like the stores' ones
            if let Some(k) = self.lock().saved.known.get_mut(&req.id) {
                k.item.external = false;
            }
            self.wake();
            return Ok(route);
        }
        if !matches!(route, ActionRoute::ClientRestart | ActionRoute::ClientClosed) {
            if let BackendStep::Open(cmd) = b.step(&req)? {
                self.host.open(&cmd).map_err(|_| DownloadIssue::StartFailed)?;
                self.wake();
                return Ok(route);
            }
        }
        req.at = self.host.now();
        {
            let mut s = self.lock();
            if s.op.as_ref().is_some_and(|o| o.id == req.id) {
                return Ok(ActionRoute::Quiet);
            }
            s.saved.queue.retain(|q| q.id != req.id);
            s.saved.recent.retain(|r| r.id != req.id || r.state != DownloadState::Failed);
            let source = req.source;
            s.saved.queue.push(req);
            self.publish(&mut s, None);
            drop(s);
            self.wake();
            Ok(self.seen_route(route, source))
        }
    }

    /// Several updates at once: all that need a store's client closed are done in one restart of it. Never opens a window: what would need
    /// one is refused with `NotNow`.
    pub fn request_all(&self, reqs: Vec<DownloadRequest>) -> Vec<(String, Result<ActionRoute, DownloadIssue>)> {
        let (mut out, mut queue, mut started) = (Vec::new(), Vec::new(), HashMap::new());
        for mut req in reqs {
            let id = req.id.clone();
            let b = self.backend(req.source).ok_or(DownloadIssue::ClientMissing);
            let r = match b.and_then(|b| Ok((b.route(&req)?, b.drives()))) {
                Ok((ActionRoute::ClientRestart, _)) => {
                    let route = self.seen_route(ActionRoute::ClientRestart, req.source);
                    req.at = self.host.now();
                    queue.push(req);
                    Ok(route)
                }
                Ok((ActionRoute::Quiet, true)) => self.request(req),
                // the client that starts looks after all of its games by itself
                Ok((ActionRoute::Quiet, false)) => *started.entry(req.source).or_insert_with(|| self.request(req)),
                Ok(_) => Err(DownloadIssue::NotNow),
                Err(i) => Err(i),
            };
            out.push((id, r));
        }
        if !queue.is_empty() {
            let mut s = self.lock();
            queue.retain(|q| s.op.as_ref().is_none_or(|o| o.id != q.id));
            let ids: HashSet<String> = queue.iter().map(|q| q.id.clone()).collect();
            s.saved.queue.retain(|q| !ids.contains(&q.id));
            s.saved.recent.retain(|r| !ids.contains(&r.id) || r.state != DownloadState::Failed);
            s.saved.queue.extend(queue);
            self.publish(&mut s, None);
            drop(s);
            self.wake();
        }
        out
    }

    /// May the client be closed to pause this download? Only when it is the one thing the store works on, Hex has nothing waiting
    /// that would start the client again, and no game runs.
    fn pausable(&self, s: &State, id: &str, source: Source) -> bool {
        let mut busy = s.saved.known.values().map(|k| &k.item).filter(|i| i.source == source && i.state.is_busy());
        let only = busy.next().is_some_and(|i| i.id == id && i.state == DownloadState::Downloading) && busy.next().is_none();
        only && s.op.is_none()
            && s.saved.queue.iter().all(|q| q.source != source)
            && self.backend(source).is_some_and(|b| !b.busy_elsewhere())
            && !self.host.game_running()
            && !self.host.client_holds(source)
            && self.host.question(source).is_none()
    }

    fn pause(&self, b: &dyn DownloadBackend, req: &DownloadRequest) -> Result<(), DownloadIssue> {
        {
            let mut s = self.lock();
            if !self.pausable(&s, &req.id, req.source) {
                return Err(DownloadIssue::NotNow);
            }
            let Some(mut item) = s.saved.known.get(&req.id).map(|k| k.item.clone()) else { return Err(DownloadIssue::NotNow) };
            item.wait = Some(DownloadWait::ClosingClient);
            (item.speed_bps, item.eta_secs) = (None, None);
            item.actions.clear();
            s.op = Some(item);
            self.publish(&mut s, None);
        }
        let r = self.stop_for_pause(b, req);
        {
            let mut s = self.lock();
            s.op = None;
            if r.is_ok() {
                s.saved.held.insert(req.id.clone());
            }
            self.publish(&mut s, None);
        }
        self.tick();
        self.wake();
        r
    }

    fn stop_for_pause(&self, b: &dyn DownloadBackend, req: &DownloadRequest) -> Result<(), DownloadIssue> {
        if b.step(req)? != BackendStep::Close {
            return Err(DownloadIssue::UnknownFormat);
        }
        // the picture may be two seconds old: look again, the games last
        let now = b.watch(true).map_err(|_| DownloadIssue::UnknownFormat)?;
        let mut busy = now.iter().filter(|o| o.state.is_busy());
        let only = busy.next().is_some_and(|o| o.native_id == req.native_id && o.state == DownloadState::Downloading) && busy.next().is_none();
        if !only || b.busy_elsewhere() || self.host.game_running_now() || self.host.question(req.source).is_some() {
            return Err(DownloadIssue::NotNow);
        }
        self.exit(req.source)
    }

    /// Takes a request out of Hex's own queue, or stops Hex's own copy. False: it is the store's download.
    fn cancel_own(&self, id: &str) -> bool {
        let mut s = self.lock();
        if s.op.as_ref().is_some_and(|o| o.id == id) {
            self.cancel.store(true, Ordering::SeqCst);
            return true;
        }
        let n = s.saved.queue.len();
        s.saved.queue.retain(|q| q.id != id);
        let hit = s.saved.queue.len() != n;
        if hit {
            self.publish(&mut s, None);
        }
        hit
    }

    pub fn clear_recent(&self) {
        let mut s = self.lock();
        s.saved.recent.clear();
        self.publish(&mut s, None);
    }

    /// Puts right what a crash left behind. Before the first tick.
    pub fn recover(&self) {
        let known = |j: &Journal| {
            let (store, native) = j.game_id.split_once(':').unwrap_or_default();
            let files: Vec<&Path> = j.edits.iter().map(|e| e.path.as_path()).collect();
            let backend = self.backends().into_iter().find(|b| b.source().as_str() == store);
            backend.is_some_and(|b| b.may_recover(native, &files, &j.folders)) && j.folders.iter().all(|(f, t)| place::one_game(f) && place::one_game(t))
        };
        for (id, done) in self.journals().iter().filter_map(|j| safe::recover(j, &known)) {
            let mut s = self.lock();
            // it is not started again by itself: the user decides
            if let Some(i) = s.saved.queue.iter().position(|q| q.id == id) {
                let q = s.saved.queue.remove(i);
                let mut item = self.item_of(&q, DownloadState::Queued);
                item.state = if done { DownloadState::Done } else { DownloadState::Failed };
                item.issue = (!done).then_some(DownloadIssue::Interrupted);
                self.remember(&mut s, item);
            }
            self.publish(&mut s, None);
        }
    }

    fn remember(&self, s: &mut State, mut item: DownloadItem) {
        item.finished_at = Some(self.host.now());
        item.speed_bps = None;
        item.eta_secs = None;
        item.wait = None;
        item.due_at = None;
        item.wait_for = None;
        item.actions = match item.state {
            DownloadState::Failed => self.support(item.source, DownloadAction::OpenClient).into_iter().collect(),
            _ => Vec::new(),
        };
        s.saved.recent.retain(|r| r.id != item.id);
        s.saved.recent.insert(0, item);
        s.saved.recent.truncate(RECENT);
    }

    fn support(&self, s: Source, a: DownloadAction) -> Option<ActionSupport> {
        let route = self.backend(s)?.info().route(a)?;
        Some(ActionSupport { action: a, route: self.seen_route(route, s) })
    }

    fn item_of(&self, q: &DownloadRequest, state: DownloadState) -> DownloadItem {
        DownloadItem {
            id: q.id.clone(),
            source: q.source,
            title: q.title.clone(),
            kind: kind_of(q.action),
            state,
            wait: None,
            issue: None,
            bytes_done: None,
            bytes_total: q.size_bytes,
            estimated: false,
            speed_bps: None,
            eta_secs: None,
            drive: q.target.as_deref().map(|t| self.host.drive_name(t)),
            folder: q.target.clone(),
            external: false,
            actions: vec![ActionSupport { action: DownloadAction::Cancel, route: ActionRoute::Quiet }],
            started_at: q.at,
            finished_at: None,
            due_at: None,
            wait_for: None,
        }
    }

    // ---- polling

    /// A client that left after all, too late for what it was asked for, is started again: the user had it running.
    fn bring_back(&self) {
        let (now, asked) = {
            let s = self.lock();
            if s.op.is_some() || s.asked.is_empty() {
                return;
            }
            (self.host.now(), s.asked.clone())
        };
        for (source, at) in asked {
            let left = !self.host.client_running(source);
            if left || !(0..EXIT_LATE).contains(&(now - at)) {
                self.lock().asked.remove(&source);
            }
            if left {
                let _ = self.host.start_quiet(source);
            }
        }
    }

    /// One look at every store.
    pub fn tick(&self) {
        // two at once could end in the wrong order, and what one had read first would replace what the other had read last
        let _turn = self.looks.lock().unwrap_or_else(PoisonError::into_inner);
        self.bring_back();
        for b in self.backends().iter().filter(|b| b.drives()) {
            b.keep(self.host.game_running() || (b.has_work() && self.host.game_running_now()));
        }
        let quiet = {
            let s = self.lock();
            s.op.is_none() && s.saved.queue.is_empty() && !s.view.active.iter().any(|i| i.state.is_busy())
        };
        if quiet && self.host.game_running() {
            return;
        }
        let (mut seen, mut up, mut marks) = (Vec::new(), HashSet::new(), Vec::new());
        // a store whose client was removed shows nothing any more: its last row would stay on the list for ever
        seen.extend(self.backends().iter().filter(|b| b.info().watches && !b.info().installed).map(|b| (b.source(), Vec::new())));
        for b in self.backends().iter().filter(|b| b.info().watches && b.info().installed) {
            let running = self.host.client_running(b.source());
            if running {
                up.insert(b.source());
            }
            if let Ok(v) = b.watch(running) {
                seen.push((b.source(), v));
                marks.extend(b.installed_mark().map(|m| (b.source(), m)));
            }
        }
        let sources: HashSet<Source> = self.lock().saved.queue.iter().map(|q| q.source).collect();
        let waits: HashMap<Source, DownloadWait> = sources.into_iter().filter_map(|s| self.blocked(s).map(|w| (s, w))).collect();
        let in_the_way = self.name_for(waits.values().copied().find(|w| *w == DownloadWait::GameRunning));
        let mut s = self.lock();
        s.waits = waits;
        s.in_the_way = in_the_way;
        s.saved.held.retain(|id| !up.iter().any(|u| id.split(':').next() == Some(u.as_str())));
        let now = self.host.now();
        for (id, (until, is_up)) in &mut s.starting {
            if !*is_up && up.iter().any(|u| id.split(':').next() == Some(u.as_str())) {
                (*until, *is_up) = ((*until).min(now + TAKES_UP), true);
            }
        }
        s.starting.retain(|_, (until, _)| (0..=COMES_UP).contains(&(*until - now)));
        self.publish(&mut s, Some(seen));
        // while Hex itself moves a game the old picture stays and is compared afterwards
        if s.op.is_some() {
            return;
        }
        let changed: Vec<Source> = marks.into_iter().filter_map(|(source, m)| s.moved_by_itself(source, m).then_some(source)).collect();
        drop(s);
        for source in changed {
            self.host.library_changed(source);
        }
    }

    fn store_item(&self, s: &mut State, source: Source, mut o: ObservedDownload) -> DownloadItem {
        let id = format!("{}:{}", source.as_str(), o.native_id);
        if o.state == DownloadState::Queued && s.saved.held.contains(&id) {
            o.state = DownloadState::Paused;
        }
        if s.starting.contains_key(&id) {
            if matches!(o.state, DownloadState::Paused | DownloadState::Queued) {
                o.state = DownloadState::Preparing;
            } else {
                s.starting.remove(&id);
            }
        }
        let known = s.saved.known.get(&id).map(|k| (k.item.started_at, k.item.external, k.item.title.clone()));
        let (started_at, external, old_title) = known.unwrap_or((self.host.now(), true, String::new()));
        let title = self.host.title(&id).or(o.title).or(Some(old_title).filter(|t| !t.is_empty())).unwrap_or(o.native_id);

        let mut speed = None;
        if o.state == DownloadState::Downloading {
            let now = Instant::now();
            let old = s.speed.get(&id).copied();
            let raw = o.speed_bps.map(|x| x as f64).or_else(|| {
                let (done, (was, at, _)) = (o.bytes_done?, old?);
                let dt = now.duration_since(at).as_secs_f64();
                (dt > 0.5 && done >= was).then(|| (done - was) as f64 / dt)
            });
            let smooth = match (old.and_then(|x| x.2), raw) {
                (Some(a), Some(b)) => Some(a * 0.7 + b * 0.3),
                (a, b) => b.or(a),
            };
            s.speed.insert(id.clone(), (o.bytes_done.unwrap_or(0), now, smooth));
            speed = smooth.map(|x| x as u64);
        } else {
            s.speed.remove(&id);
        }
        let eta = match (speed, o.bytes_done, o.bytes_total) {
            (Some(v), Some(d), Some(t)) if v > 0 && t > d => Some((t - d) / v),
            _ => None,
        };
        let native = id.split_once(':').map_or("", |i| i.1);
        let drives = self.backend(source).is_some_and(|b| b.drives_game(native));
        // a program beside Hex's own tool: what Hex does by itself is no use for its downloads
        let foreign = !drives && self.backend(source).is_some_and(|b| b.drives());
        let wait = if drives { o.wait } else { (o.state == DownloadState::Queued).then_some(o.wait.unwrap_or(DownloadWait::StoreQueue)) };
        let due_at = (wait == Some(DownloadWait::StoreQueue)).then(|| self.backend(source)?.due_at(id.split_once(':')?.1)).flatten();
        let mut wanted = Vec::new();
        match o.state {
            _ if drives => {
                let planned = o.wait == Some(DownloadWait::StoreQueue);
                wanted.extend(match o.state {
                    DownloadState::Paused => Some(DownloadAction::Resume),
                    DownloadState::Failed => Some(DownloadAction::Update),
                    DownloadState::Queued if planned => Some(DownloadAction::Update),
                    // an installer that is running cannot be stopped half-way
                    DownloadState::Installing => None,
                    _ => Some(DownloadAction::Pause),
                });
                if !planned && o.kind != DownloadKind::Install {
                    wanted.push(DownloadAction::Cancel);
                }
            }
            DownloadState::Paused => wanted.push(DownloadAction::Resume),
            DownloadState::Queued | DownloadState::Failed => wanted.push(DownloadAction::Update),
            DownloadState::Downloading => wanted.push(DownloadAction::Pause),
            _ => {}
        }
        if o.kind == DownloadKind::Install {
            wanted.push(DownloadAction::Cancel);
        }
        if !drives {
            wanted.push(DownloadAction::OpenClient); // the client knows nothing of what Hex downloads by itself
        }
        DownloadItem {
            source,
            title,
            kind: o.kind,
            state: o.state,
            wait,
            issue: o.issue,
            bytes_done: o.bytes_done,
            bytes_total: o.bytes_total,
            estimated: o.estimated,
            speed_bps: speed,
            eta_secs: eta,
            drive: o.folder.as_deref().map(|p| self.host.drive_name(p)),
            folder: o.folder,
            external,
            actions: wanted.into_iter().filter_map(|a| self.support(source, a)).filter(|a| !foreign || a.route != ActionRoute::Quiet).collect(),
            started_at,
            finished_at: None,
            due_at,
            wait_for: None,
            id,
        }
    }

    /// Rebuilds the view. `seen`: what the stores show now; `None` keeps what was known.
    fn publish(&self, s: &mut State, seen: Option<Vec<(Source, Vec<ObservedDownload>)>>) {
        if let Some(seen) = seen {
            let looked: HashSet<Source> = seen.iter().map(|x| x.0).collect();
            let mut fresh = HashMap::new();
            for (source, list) in seen {
                for o in list {
                    let item = self.store_item(s, source, o);
                    let busy = item.state.is_busy() || s.saved.known.get(&item.id).is_some_and(|k| k.busy);
                    fresh.insert(item.id.clone(), Known { item, busy });
                }
            }
            for (id, k) in std::mem::take(&mut s.saved.known) {
                if fresh.contains_key(&id) {
                    continue;
                }
                if !looked.contains(&k.item.source) {
                    fresh.insert(id, k);
                    continue;
                }
                s.speed.remove(&id);
                let native = id.split_once(':').map_or("", |x| x.1);
                // what the files of a removed client still list was not finished by it
                let there = self.backend(k.item.source).is_some_and(|b| b.info().installed && b.is_installed(native));
                if there && (k.busy || k.item.kind == DownloadKind::Install) {
                    let item = DownloadItem { state: DownloadState::Done, issue: None, bytes_done: k.item.bytes_total, ..k.item };
                    self.host.finished(&item);
                    s.ended.insert(item.source);
                    self.remember(s, item);
                }
            }
            s.saved.known = fresh;
        }
        let mut own: Vec<DownloadItem> = s.op.iter().cloned().collect();
        for q in s.saved.queue.iter().filter(|q| s.op.as_ref().is_none_or(|o| o.id != q.id)) {
            let mut i = self.item_of(q, DownloadState::Queued);
            i.wait = s.waits.get(&q.source).copied();
            i.wait_for = s.in_the_way.clone().filter(|_| i.wait == Some(DownloadWait::GameRunning));
            own.push(i);
        }
        let mut active: Vec<DownloadItem> = s.saved.known.values().map(|k| k.item.clone()).filter(|i| own.iter().all(|o| o.id != i.id)).collect();
        active.extend(own);
        for i in &mut active {
            if !i.state.is_over() && self.host.question(i.source).is_some_and(|id| id == i.id) {
                i.wait = Some(DownloadWait::YourAnswer);
                i.wait_for = None;
                i.eta_secs = None;
            }
        }
        // a pause that closes the client is offered only while that is safe; opening the store's window always is
        for i in &mut active {
            let closes = |a: &ActionSupport| a.action == DownloadAction::Pause && a.route == ActionRoute::ClientStops;
            if i.actions.iter().any(closes) && !self.pausable(s, &i.id, i.source) {
                i.actions.retain(|a| !closes(a));
            }
        }
        let rank = |st: DownloadState| match st {
            x if x.is_busy() => 0,
            DownloadState::Paused => 1,
            DownloadState::Failed => 2,
            _ => 3,
        };
        active.sort_by(|a, b| (rank(a.state), a.started_at, &a.title).cmp(&(rank(b.state), b.started_at, &b.title)));
        let view = DownloadsView { speed_bps: active.iter().filter_map(|i| i.speed_bps).sum(), active, recent: s.saved.recent.clone() };
        if view != s.view {
            self.host.changed(&view);
            s.view = view;
        }
        // the numbers change every two seconds, the file only when a row comes, goes or changes its state
        let row = |i: &DownloadItem| format!("{} {:?}", i.id, i.state);
        let key = s.view.active.iter().chain(&s.view.recent).map(row).collect::<Vec<_>>().join("\n");
        if key != s.saved_key {
            // a full disk or a file in use: the next look writes it
            if hex_store::persist::write_json_atomic(&self.dir.join("downloads.json"), &s.saved).is_ok() {
                s.saved_key = key;
            }
        }
    }

    // ---- the queue

    /// Why the client of this store must not be closed now.
    fn blocked(&self, s: Source) -> Option<DownloadWait> {
        if self.host.game_running_now() {
            return Some(DownloadWait::GameRunning);
        }
        let b = self.backend(s)?;
        if !self.host.client_running(s) {
            // it is on its way up and reads its files right now
            let starts = self.lock().starting.iter().any(|(id, (_, up))| !up && id.split(':').next() == Some(s.as_str()));
            return starts.then_some(DownloadWait::OtherDownload);
        }
        if self.host.question(s).is_some() {
            return Some(DownloadWait::YourAnswer);
        }
        // an unreadable store counts as busy
        let busy = b.watch(true).map_or(true, |v| v.iter().any(|o| o.state.is_busy()));
        if busy || b.busy_elsewhere() {
            return Some(DownloadWait::OtherDownload);
        }
        // only a client with an exit command of its own is closed by Hex
        let closes = b.info().actions.iter().any(|a| a.route == ActionRoute::ClientRestart);
        (!closes).then_some(DownloadWait::CloseClient)
    }

    fn name_for(&self, w: Option<DownloadWait>) -> Option<String> {
        w.filter(|w| *w == DownloadWait::GameRunning).and_then(|_| self.host.in_the_way())
    }

    fn ready(&self) -> bool {
        let first = {
            let s = self.lock();
            if s.op.is_some() {
                return false;
            }
            s.saved.queue.iter().map(|q| q.source).collect::<Vec<_>>()
        };
        first.into_iter().any(|s| self.blocked(s).is_none())
    }

    /// The first store whose client may be closed: one move, or everything else that waits for it.
    pub fn run_next(&self) {
        let queue = {
            let s = self.lock();
            if s.op.is_some() {
                return;
            }
            s.saved.queue.clone()
        };
        let Some(first) = queue.iter().find(|q| self.blocked(q.source).is_none()).cloned() else { return };
        let is_move = first.action == DownloadAction::Move;
        let jobs: Vec<DownloadRequest> =
            if is_move { vec![first.clone()] } else { queue.into_iter().filter(|q| q.source == first.source && q.action != DownloadAction::Move).collect() };
        {
            let mut s = self.lock();
            if s.op.is_some() {
                return;
            }
            self.cancel.store(false, Ordering::SeqCst);
            s.op = Some(self.item_of(&first, DownloadState::Preparing));
            self.publish(&mut s, None);
        }
        let Some(b) = self.backend(first.source) else { return };
        let results: Vec<(DownloadRequest, Result<(), Stop>)> = if is_move {
            let r = self.relocate(&*b, &first);
            vec![(first, r)]
        } else {
            self.edit(&*b, jobs)
        };
        let mut s = self.lock();
        let op = s.op.take();
        for (q, r) in results {
            if matches!(r, Err(Stop::Later)) {
                continue;
            }
            s.saved.queue.retain(|x| x.id != q.id);
            let mut item = op.clone().filter(|o| o.id == q.id).unwrap_or_else(|| self.item_of(&q, DownloadState::Preparing));
            match r {
                Ok(()) if is_move => {
                    item.state = DownloadState::Done;
                    self.host.finished(&item);
                    s.ended.insert(item.source);
                    self.remember(&mut s, item);
                }
                // the store has it now and shows up in the next look
                Ok(()) => {
                    item.external = false;
                    item.actions.clear();
                    s.starting.insert(q.id.clone(), (self.host.now() + COMES_UP, false));
                    s.saved.known.insert(q.id.clone(), Known { item, busy: false });
                }
                Err(Stop::Failed(i)) => {
                    item.state = DownloadState::Failed;
                    item.issue = Some(i);
                    self.remember(&mut s, item);
                }
                Err(_) => {}
            }
        }
        self.publish(&mut s, None);
        drop(s);
        self.wake();
    }

    fn show(&self, f: impl FnOnce(&mut DownloadItem)) {
        let mut s = self.lock();
        if let Some(o) = s.op.as_mut() {
            f(o);
        }
        self.publish(&mut s, None);
    }

    /// Closes the client by its own exit. `Ok(true)`: it had been running.
    fn close(&self, s: Source) -> Result<bool, Stop> {
        // looked at again right before: a game may have been started since
        if self.blocked(s).is_some() {
            return Err(Stop::Later);
        }
        if !self.host.client_running(s) {
            return Ok(false);
        }
        if self.host.game_running_now() {
            return Err(Stop::Later);
        }
        self.exit(s)?;
        Ok(true)
    }

    /// Asks the client to exit and waits until it is gone; it is never ended by force. Every check comes before this.
    fn exit(&self, s: Source) -> Result<(), DownloadIssue> {
        self.host.exit_client(s).map_err(|_| DownloadIssue::ClientDidNotClose)?;
        let mut waited = Duration::ZERO;
        while self.host.client_running(s) {
            if waited >= EXIT_WAIT {
                self.lock().asked.insert(s, self.host.now());
                return Err(DownloadIssue::ClientDidNotClose);
            }
            self.host.wait(EXIT_POLL);
            waited += EXIT_POLL;
        }
        self.lock().asked.remove(&s);
        self.host.wait(SETTLE);
        Ok(())
    }

    fn apply(&self, q: &DownloadRequest, edits: &[FileEdit]) -> Result<(), DownloadIssue> {
        safe::apply(edits, &self.dir.join("launcher-backups").join(q.source.as_str()), self.host.now())
    }

    fn edit(&self, b: &dyn DownloadBackend, jobs: Vec<DownloadRequest>) -> Vec<(DownloadRequest, Result<(), Stop>)> {
        let source = b.source();
        // a request that cannot be done costs nobody a restart of the client
        let (jobs, mut out): (Vec<_>, Vec<_>) = {
            let (mut good, mut bad) = (Vec::new(), Vec::new());
            for q in jobs {
                match b.step(&q) {
                    Err(i) => bad.push((q, Err(Stop::Failed(i)))),
                    Ok(BackendStep::Open(cmd)) => {
                        let r = self.host.open(&cmd).map_err(|_| Stop::Failed(DownloadIssue::StartFailed));
                        bad.push((q, r));
                    }
                    Ok(_) => good.push(q),
                }
            }
            (good, bad)
        };
        if jobs.is_empty() {
            return out;
        }
        if let Err(stop) = self.close(source) {
            let issue = match stop {
                Stop::Failed(i) => Some(i),
                _ => None,
            };
            out.extend(jobs.into_iter().map(|q| (q, Err(issue.map_or(Stop::Later, Stop::Failed)))));
            return out;
        }
        let mut links = Vec::new();
        for q in jobs {
            // worked out again: the client may have written its files on the way out
            let r = match b.step(&q) {
                Err(i) => Err(i),
                Ok(BackendStep::Open(cmd)) => {
                    links.push(cmd);
                    Ok(())
                }
                Ok(BackendStep::Edit(edits)) => {
                    let j = Journal { game_id: q.id.clone(), edits: edits.clone(), folders: vec![], stage: Stage::Switching };
                    let path = self.free_journal();
                    let r = safe::save_journal(&path, &j).and_then(|()| self.apply(&q, &edits));
                    // a file that could not be put back is tried again at the next start
                    if r.is_ok() || !safe::half_done(&edits) {
                        let _ = std::fs::remove_file(path);
                    }
                    r
                }
                Ok(BackendStep::Relocate { .. } | BackendStep::Close) => Err(DownloadIssue::UnknownFormat),
            };
            out.push((q, r.map_err(Stop::Failed)));
        }
        // always: it was running, or it has work to do now
        let started = self.host.start_quiet(source);
        for cmd in &links {
            let _ = self.host.open(cmd);
        }
        if started.is_err() {
            for (_, r) in out.iter_mut().filter(|(_, r)| r.is_ok()) {
                *r = Err(Stop::Failed(DownloadIssue::StartFailed));
            }
        }
        out
    }

    fn relocate(&self, b: &dyn DownloadBackend, q: &DownloadRequest) -> Result<(), Stop> {
        let BackendStep::Relocate { folders, edits } = b.step(q)? else { return Err(Stop::Failed(DownloadIssue::UnknownFormat)) };
        let lists: Vec<_> = folders.iter().map(|(from, _)| relocate::list(from)).collect::<io::Result<_>>().map_err(|_| DownloadIssue::MoveFailed)?;
        let total: u64 = lists.iter().map(|l| relocate::total(l)).sum();
        if let Some(free) = q.target.as_deref().and_then(|t| self.host.free_bytes(t)) {
            if free < total + SPARE {
                return Err(Stop::Failed(DownloadIssue::NoSpace));
            }
        }
        let mut j = Journal { game_id: q.id.clone(), edits, folders, stage: Stage::Copying };
        let journal = self.free_journal();
        safe::save_journal(&journal, &j)?;
        let r = self.relocate_in(b, q, &mut j, &journal, &lists, total);
        match &r {
            // the old folder could not be deleted completely: the journal stays and the next start finishes it
            Ok(false) => {}
            Ok(true) => drop(std::fs::remove_file(&journal)),
            Err(_) => {
                let undone = safe::untouched(&j.edits);
                let gone = undone && j.folders.iter().all(|(f, t)| relocate::discard_copy(f, t, j.stage != Stage::Copying).is_ok());
                if gone {
                    let _ = std::fs::remove_file(&journal);
                }
            }
        }
        r.map(|_| ())
    }

    fn relocate_in(
        &self,
        b: &dyn DownloadBackend,
        q: &DownloadRequest,
        j: &mut Journal,
        journal: &Path,
        lists: &[Vec<relocate::Listed>],
        total: u64,
    ) -> Result<bool, Stop> {
        let source = b.source();
        self.show(|o| {
            o.state = DownloadState::Downloading;
            (o.bytes_done, o.bytes_total) = (Some(0), Some(total));
        });
        let (mut done, begin, mut shown) = (0u64, Instant::now(), Instant::now());
        for ((from, to), files) in j.folders.iter().zip(lists) {
            let whole = relocate::copy(from, to, files, &mut |n| {
                done += n;
                if shown.elapsed() > Duration::from_secs(1) {
                    shown = Instant::now();
                    let bps = (done as f64 / begin.elapsed().as_secs_f64().max(0.1)) as u64;
                    self.show(|o| {
                        o.bytes_done = Some(done);
                        o.speed_bps = Some(bps);
                        o.eta_secs = (bps > 0).then(|| total.saturating_sub(done) / bps);
                    });
                }
                !self.cancel.load(Ordering::SeqCst)
            })?;
            if !whole {
                return Err(Stop::Cancelled);
            }
        }
        // the client stays usable during the copy; from here on it is closed for some seconds
        self.show(|o| {
            o.state = DownloadState::Verifying;
            (o.bytes_done, o.speed_bps, o.eta_secs) = (Some(total), None, None);
        });
        let was_running = loop {
            match self.close(source) {
                Err(Stop::Later) => {
                    let wait = self.blocked(source);
                    let name = self.name_for(wait);
                    self.show(|o| (o.wait, o.wait_for) = (wait, name));
                    if self.cancel.load(Ordering::SeqCst) {
                        return Err(Stop::Cancelled);
                    }
                    self.host.wait(Duration::from_secs(5));
                }
                r => break r?,
            }
        };
        self.show(|o| {
            (o.wait, o.wait_for) = (None, None);
            o.state = DownloadState::Installing;
            o.actions.clear();
        });
        let switched = self.switch(b, q, j, journal, lists);
        if was_running && self.host.start_quiet(source).is_err() && switched.is_ok() {
            // the move itself is complete; the client is started by the user
        }
        switched?;
        Ok(j.folders.iter().all(|(from, to)| relocate::retire(from, to).is_ok()))
    }

    /// The client is closed: check, rename the copies, change the files.
    fn switch(
        &self,
        b: &dyn DownloadBackend,
        q: &DownloadRequest,
        j: &mut Journal,
        journal: &Path,
        lists: &[Vec<relocate::Listed>],
    ) -> Result<(), DownloadIssue> {
        // the game must be exactly what was copied, also in the store's eyes
        match b.step(q)? {
            BackendStep::Relocate { folders, edits } if folders == j.folders => j.edits = edits,
            _ => return Err(DownloadIssue::UnknownFormat),
        }
        if !j.folders.iter().zip(lists).all(|((f, t), l)| relocate::complete(f, t, l)) {
            return Err(DownloadIssue::MoveFailed);
        }
        // the client took its time to leave: a game or the client may have been started since
        if self.host.game_running_now() || j.folders.iter().zip(lists).any(|((f, _), l)| relocate::in_use(f, l)) {
            return Err(DownloadIssue::MoveFailed);
        }
        if self.host.client_running(b.source()) {
            return Err(DownloadIssue::ClientDidNotClose);
        }
        // the store's file for workshop items may be the first of its kind in that library
        for p in j.edits.iter().filter(|e| e.before.is_none()).filter_map(|e| e.path.parent()) {
            std::fs::create_dir_all(p).map_err(|_| DownloadIssue::WriteFailed)?;
        }
        j.stage = Stage::Switching;
        safe::save_journal(journal, j)?;
        for (_, to) in &j.folders {
            relocate::settle(to).map_err(|_| DownloadIssue::MoveFailed)?;
        }
        self.apply(q, &j.edits)?;
        j.stage = Stage::Cleaning;
        // when this fails the older entry still leads to the same end
        let _ = safe::save_journal(journal, j);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::steam::tests::{manifest, req, setup};
    use crate::testdir::Dir;
    use std::sync::atomic::AtomicU32;

    struct Fake {
        running: AtomicBool,
        game: AtomicBool,
        /// A game only the process list shows.
        outside: AtomicBool,
        /// A helper started through the client.
        helper: Mutex<Option<String>>,
        asks: Mutex<Option<String>>,
        stuck: bool,
        /// The client takes its time to come up.
        slow: AtomicBool,
        free: u64,
        polls: AtomicU32,
        calls: Mutex<Vec<String>>,
        /// Runs while the client is on its way out.
        on_exit: Mutex<Option<Box<dyn FnMut() + Send>>>,
        clock: std::sync::atomic::AtomicI64,
    }
    impl Fake {
        fn new() -> Fake {
            Fake {
                running: true.into(),
                game: false.into(),
                outside: false.into(),
                helper: Mutex::default(),
                asks: Mutex::default(),
                stuck: false,
                slow: false.into(),
                free: 1 << 40,
                polls: 0.into(),
                calls: Mutex::default(),
                on_exit: Mutex::default(),
                clock: 1000.into(),
            }
        }
        fn log(&self, s: &str) {
            self.calls.lock().unwrap().push(s.into());
        }
        fn calls(&self) -> String {
            self.calls.lock().unwrap().join(",")
        }
    }
    impl Host for Fake {
        fn client_running(&self, _: Source) -> bool {
            self.running.load(Ordering::SeqCst)
        }
        fn game_running(&self) -> bool {
            self.polls.fetch_add(1, Ordering::SeqCst);
            self.game.load(Ordering::SeqCst)
        }
        fn game_running_now(&self) -> bool {
            self.game.load(Ordering::SeqCst) || self.outside.load(Ordering::SeqCst) || self.client_holds(Source::Steam)
        }
        fn client_holds(&self, _: Source) -> bool {
            self.helper.lock().unwrap().is_some()
        }
        fn in_the_way(&self) -> Option<String> {
            self.helper.lock().unwrap().clone()
        }
        fn drive_name(&self, p: &Path) -> String {
            if p.to_string_lossy().contains("lib2") { "E:" } else { "C:" }.into()
        }
        fn exit_client(&self, _: Source) -> io::Result<()> {
            self.log("exit");
            if let Some(f) = self.on_exit.lock().unwrap().as_mut() {
                f();
            }
            self.running.store(self.stuck, Ordering::SeqCst);
            Ok(())
        }
        fn start_quiet(&self, _: Source) -> io::Result<()> {
            self.log("start");
            self.running.store(!self.slow.load(Ordering::SeqCst), Ordering::SeqCst);
            Ok(())
        }
        fn open(&self, cmd: &LaunchCmd) -> Result<(), String> {
            self.log(&format!("{cmd:?}").chars().filter(|c| !"\"{} ".contains(*c)).collect::<String>());
            Ok(())
        }
        fn free_bytes(&self, _: &Path) -> Option<u64> {
            Some(self.free)
        }
        fn question(&self, _: Source) -> Option<String> {
            self.asks.lock().unwrap().clone()
        }
        fn title(&self, _: &str) -> Option<String> {
            None
        }
        fn wait(&self, _: Duration) {}
        fn changed(&self, _: &DownloadsView) {}
        fn finished(&self, i: &DownloadItem) {
            self.log(&format!("finished {}", i.id));
        }
        fn library_changed(&self, s: Source) {
            self.log(&format!("changed {}", s.as_str()));
        }
        fn now(&self) -> i64 {
            self.clock.load(Ordering::SeqCst)
        }
    }

    fn service(d: &Dir, f: Fake) -> (Arc<Fake>, DownloadService) {
        let f = Arc::new(f);
        let s = DownloadService::new(f.clone(), vec![Box::new(setup(d))], d.0.join("hex"));
        (f, s)
    }
    fn game(d: &Dir) -> DownloadRequest {
        d.put("steam/steamapps/appmanifest_1.acf", &manifest(1, 4, "One"));
        d.put("steam/steamapps/common/One/g.exe", "exe");
        d.put("steam/steamapps/common/One/data/p", "0123");
        req(1, DownloadAction::Move, Some(d.0.join("lib2")))
    }
    fn stayed(d: &Dir) {
        assert!(d.0.join("steam/steamapps/common/One/data/p").exists() && d.0.join("steam/steamapps/appmanifest_1.acf").exists());
        assert!(!d.0.join("lib2/steamapps/appmanifest_1.acf").exists());
        assert_eq!(std::fs::read_dir(d.0.join("lib2/steamapps/common")).unwrap().count(), 0);
        assert!(!d.0.join("hex/downloads-journal.json").exists());
    }

    #[test]
    fn a_damaged_list_comes_back_from_its_copy_and_a_newer_one_is_left_alone() {
        let d = Dir::new("svc-list");
        let recent = r#"{"schemaVersion":1,"recent":[]}"#;
        let p = d.put("hex/downloads.json", "{ half");
        d.put("hex/downloads.json.bak", recent);
        drop(service(&d, Fake::new()));
        assert_eq!(std::fs::read_to_string(&p).unwrap(), recent);
        let newer = r#"{"schemaVersion":999,"queue":"other"}"#;
        std::fs::write(&p, newer).unwrap();
        let (_, s) = service(&d, Fake::new());
        assert!(hex_store::persist::write_json_atomic(&p, &s.lock().saved).is_err());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), newer);
    }

    #[test]
    fn a_download_from_before_the_start_is_there_at_the_first_look() {
        let d = Dir::new("svc-first");
        let (_, s) = service(&d, Fake::new());
        d.put("steam/steamapps/appmanifest_2.acf", &manifest(2, 1026, "Two"));
        assert!(s.view().active.is_empty());
        s.first_look();
        assert_eq!(s.view().active.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["steam:2"]);
        // only once: afterwards the polling looks
        std::fs::remove_file(d.0.join("steam/steamapps/appmanifest_2.acf")).unwrap();
        s.first_look();
        assert_eq!(s.view().active.len(), 1);
    }

    #[test]
    fn a_helper_keeps_steam_open_and_is_named_but_does_not_stop_the_looks() {
        let d = Dir::new("svc-helper");
        let (f, s) = service(&d, Fake::new());
        d.put("steam/steamapps/appmanifest_2.acf", &manifest(2, 1026, "Two"));
        d.put("steam/logs/content_log.txt", LOG);
        assert!(can_pause(&s));
        *f.helper.lock().unwrap() = Some("Moving Pictures".into());
        assert!(!can_pause(&s), "seen, and closing Steam would close the helper");
        s.request(req(77, DownloadAction::Install, None)).unwrap();
        s.tick();
        s.run_next();
        let row = || s.view().active.into_iter().find(|i| i.id == "steam:77").unwrap();
        assert_eq!((row().wait, row().wait_for.as_deref(), f.calls().as_str()), (Some(DownloadWait::GameRunning), Some("Moving Pictures"), ""));
        *f.helper.lock().unwrap() = None;
        s.tick();
        assert_eq!((row().wait, row().wait_for), (Some(DownloadWait::OtherDownload), None));
    }

    #[test]
    fn what_steam_installs_or_removes_by_itself_is_noticed_once() {
        let d = Dir::new("svc-mark");
        let (f, s) = service(&d, Fake::new());
        let put = |id: u32, flags: u32| d.put(&format!("steam/steamapps/appmanifest_{id}.acf"), &manifest(id, flags, "G"));
        let look = || {
            s.tick();
            std::mem::take(&mut *f.calls.lock().unwrap()).join(",")
        };
        let one = put(1, 4);
        put(2, 4);
        d.put("lib2/steamapps/appmanifest_3.acf", &manifest(3, 4, "Three"));
        assert_eq!(look(), "", "the first look only remembers");
        d.put("steam/steamapps/appmanifest_1.acf", &(manifest(1, 4, "G") + "\n"));
        assert_eq!(look(), "", "another size and time");
        std::fs::remove_file(&one).unwrap();
        assert_eq!((look().as_str(), look().as_str()), ("changed steam", ""), "a removal");
        for flags in [6, 4] {
            put(2, flags);
            assert_eq!(look(), "", "an update of an installed game");
        }
        put(2, 2052);
        assert_eq!(look(), "changed steam", "on its way out");
        put(2, 4);
        look();
        // a manifest in the middle of being written
        put(5, 4);
        d.put("steam/steamapps/appmanifest_6.acf", "\"AppState\" {");
        assert_eq!(look(), "");
        put(6, 4);
        assert_eq!((look().as_str(), look().as_str()), ("changed steam", ""));
        // a drive goes and comes back
        std::fs::rename(d.0.join("lib2"), d.0.join("away")).unwrap();
        assert_eq!(look(), "");
        std::fs::rename(d.0.join("away"), d.0.join("lib2")).unwrap();
        assert_eq!(look(), "");
        // the last game of a library
        std::fs::remove_file(d.0.join("lib2/steamapps/appmanifest_3.acf")).unwrap();
        assert_eq!(look(), "changed steam");
        // a download that ends is told once, by itself
        put(7, 1026);
        assert_eq!(look(), "");
        put(7, 4);
        assert_eq!((look().as_str(), look().as_str()), ("finished steam:7", ""));
        // while a game runs nothing is read; the look after it finds the difference
        f.game.store(true, Ordering::SeqCst);
        put(8, 4);
        assert_eq!(look(), "");
        f.game.store(false, Ordering::SeqCst);
        assert_eq!(look(), "changed steam");
    }

    #[test]
    fn a_waiting_update_says_when_and_does_not_wander() {
        let d = Dir::new("svc-due");
        let (f, s) = service(&d, Fake::new());
        d.put("steam/steamapps/appmanifest_4.acf", &manifest(4, 6, "Four"));
        let waits = "[2026-12-23 04:00:00] AppID 4 state changed : Update Required,Update Started, (Update delayed for 7200 secs)\n";
        let log = d.put("steam/logs/content_log.txt", waits);
        let due = || {
            s.tick();
            s.view().active[0].due_at
        };
        let at = due().unwrap();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
        assert!((7000..=7300).contains(&(at - now)) && at % 60 == 0);
        let view = s.view();
        s.tick();
        assert_eq!(s.view(), view);
        f.running.store(false, Ordering::SeqCst);
        assert_eq!(due(), None, "nobody starts it while Steam is closed");
        f.running.store(true, Ordering::SeqCst);
        assert_eq!(due(), Some(at));
        std::fs::write(&log, format!("{waits}[2026-12-23 04:00:01] AppID 4 scheduler update : Priority First, 0 seconds\n")).unwrap();
        assert_eq!(due(), None);
        assert!(!serde_json::to_string(&s.view()).unwrap().contains("dueAt"));
    }

    /// A word of a newer Hex in the list costs its own row, not the list.
    #[test]
    fn an_unknown_word_loses_one_row_at_most() {
        let d = Dir::new("svc-words");
        let (_, s) = service(&d, Fake::new());
        d.put("steam/steamapps/appmanifest_4.acf", &manifest(4, 6, "Four"));
        d.put("steam/steamapps/appmanifest_5.acf", &manifest(5, 6, "Five"));
        s.request(req(77, DownloadAction::Install, None)).unwrap();
        s.tick();
        drop(s);
        let p = d.0.join("hex/downloads.json");
        let mut v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        v["known"]["steam:4"]["item"]["wait"] = "somethingNew".into();
        std::fs::write(&p, v.to_string()).unwrap();
        // a good copy beside it would be taken as it is
        std::fs::remove_file(d.0.join("hex/downloads.json.bak")).unwrap();
        let (_, s) = service(&d, Fake::new());
        let s = s.lock();
        assert_eq!(s.saved.queue.len(), 1);
        assert!(s.saved.known.contains_key("steam:5"));
    }

    #[test]
    fn several_requests_need_one_restart() {
        let d = Dir::new("svc");
        let (f, s) = service(&d, Fake::new());
        let four = manifest(4, 518, "Four");
        d.put("lib2/steamapps/appmanifest_4.acf", &four);
        assert_eq!(s.request(req(77, DownloadAction::Install, Some(d.0.join("lib2")))), Ok(ActionRoute::ClientRestart));
        assert_eq!(s.request(req(4, DownloadAction::Resume, None)), Ok(ActionRoute::ClientRestart));
        assert_eq!(s.view().active.len(), 2);
        s.run_next();
        assert_eq!(f.calls(), "exit,start");
        assert!(d.0.join("lib2/steamapps/appmanifest_77.acf").exists());
        let now = std::fs::read_to_string(d.0.join("lib2/steamapps/appmanifest_4.acf")).unwrap();
        assert!(now.contains("\"1030\""));
        assert_eq!(std::fs::read_to_string(d.0.join("hex/launcher-backups/steam/1000-0-appmanifest_4.acf")).unwrap(), four);
        s.tick();
        let v = s.view();
        assert!(v.active.len() == 2 && v.active.iter().all(|i| !i.external) && v.recent.is_empty(), "{v:?}");
    }

    #[test]
    fn a_download_of_a_client_that_was_removed_goes_from_the_list() {
        let d = Dir::new("svc-removed");
        d.put("m/half.item", r#"{"AppName":"Half","DisplayName":"Half","InstallLocation":"D:/Games/Half","bIsIncompleteInstall":true}"#);
        let upd = r#"{"installationId":"2","artifactId":"Upd","complete":true,"pendingVersion":"2"}"#;
        d.put("u/installations.jsonl", &format!("{{\"version\":1}}\n{upd}\n"));
        let epic = |installed| crate::epic::EpicBackend {
            installed,
            manifests: Some(d.0.join("m")),
            installed_dat: None,
            user: Some(d.0.join("u")),
            official: crate::official::Official::none(Source::Epic),
        };
        let f = Arc::new(Fake::new());
        let open = |installed| DownloadService::new(f.clone(), vec![Box::new(epic(installed))], d.0.join("hex"));
        let s = open(true);
        s.tick();
        assert_eq!(s.view().active.len(), 2);
        // the update was on its way
        s.lock().saved.known.values_mut().for_each(|k| k.busy = true);
        hex_store::persist::write_json_atomic(&d.0.join("hex/downloads.json"), &s.lock().saved).unwrap();
        drop(s);
        // Hex starts again and Epic is gone
        let s = open(false);
        s.tick();
        assert!(s.view().active.is_empty() && s.view().recent.is_empty(), "{:?}", s.view());
        assert_eq!(f.calls(), "", "nobody finished that update");
    }

    #[test]
    fn all_updates_need_one_restart() {
        let d = Dir::new("svc-all");
        let (f, s) = service(&d, Fake::new());
        let updates = |ids: &[u32]| ids.iter().map(|id| req(*id, DownloadAction::Update, None)).collect::<Vec<_>>();
        for id in [4, 5, 6] {
            d.put(&format!("steam/steamapps/appmanifest_{id}.acf"), &manifest(id, 6, "G"));
        }
        s.tick();
        // 9 is not installed: it is refused by itself and holds up nobody
        let r = s.request_all(updates(&[4, 5, 9, 6]));
        assert_eq!(r.iter().filter(|(_, r)| *r == Ok(ActionRoute::ClientRestart)).count(), 3);
        assert_eq!(r[2], ("steam:9".into(), Err(DownloadIssue::UnknownFormat)));
        assert_eq!((s.view().active.len(), f.calls().as_str()), (3, ""));
        s.run_next();
        s.run_next();
        assert_eq!(f.calls(), "exit,start");
        assert!(s.lock().saved.queue.is_empty());
        for id in [4, 5, 6] {
            assert!(std::fs::read_to_string(d.0.join(format!("steam/steamapps/appmanifest_{id}.acf"))).unwrap().contains("\"1030\""));
        }
    }

    #[test]
    fn all_updates_open_no_window_and_start_riot_once() {
        let d = Dir::new("svc-all");
        d.put("steam/steamapps/appmanifest_4.acf", &manifest(4, 6, "G"));
        for p in ["one.live", "two.live"] {
            d.put(&format!("riot/{p}/{p}.update-status.json"), r#"{"status":{"updateAvailable":true}}"#);
        }
        let riot = crate::riot::RiotBackend {
            metadata: Some(d.0.join("riot")),
            client: Some("riot.exe".into()),
            official: crate::official::Official::none(Source::Riot),
        };
        let f = Arc::new(Fake::new());
        let s = DownloadService::new(f.clone(), vec![Box::new(setup(&d).keep_running(true)), Box::new(riot)], d.0.join("hex"));
        assert_eq!(s.request_all(vec![req(4, DownloadAction::Update, None)]), [("steam:4".into(), Err(DownloadIssue::NotNow))]);
        assert!(s.view().active.is_empty() && f.calls().is_empty(), "Game Mode: nothing queued, nothing opened");
        let of = |n: &str| DownloadRequest { id: format!("riot:{n}"), source: Source::Riot, native_id: n.into(), ..req(1, DownloadAction::Update, None) };
        let r = s.request_all(vec![of("one.live"), of("two.live")]);
        assert!(r.iter().all(|(_, r)| *r == Ok(ActionRoute::Quiet)));
        assert_eq!(f.calls().matches("riot.exe").count(), 1);
    }

    /// Seen with the real Steam: 20 seconds of "paused" with a "resume" while it was starting.
    #[test]
    fn a_client_that_comes_up_late_is_no_pause() {
        let d = Dir::new("svc");
        let (f, s) = service(&d, Fake { slow: true.into(), ..Fake::new() });
        d.put("lib2/steamapps/appmanifest_4.acf", &manifest(4, 518, "Four"));
        s.request(req(77, DownloadAction::Install, Some(d.0.join("lib2")))).unwrap();
        s.request(req(4, DownloadAction::Resume, None)).unwrap();
        s.run_next();
        let states = || {
            s.tick();
            let v = s.view().active;
            assert_eq!(v.len(), 2);
            let offers = v.iter().any(|i| i.actions.iter().any(|a| matches!(a.action, DownloadAction::Resume | DownloadAction::Update)));
            (v[0].state, v[1].state, offers)
        };
        let preparing = (DownloadState::Preparing, DownloadState::Preparing, false);
        assert_eq!(states(), preparing);
        // its files are left alone while it reads them
        s.request(req(4, DownloadAction::Update, None)).unwrap();
        s.run_next();
        assert_eq!(f.calls(), "exit,start");
        s.request(req(4, DownloadAction::Cancel, None)).unwrap();
        f.clock.fetch_add(60, Ordering::SeqCst);
        assert_eq!(states(), preparing);
        // up, and nothing in its log yet
        f.running.store(true, Ordering::SeqCst);
        assert_eq!(states(), preparing);
        f.clock.fetch_add(TAKES_UP + 1, Ordering::SeqCst);
        assert_eq!(states(), (DownloadState::Queued, DownloadState::Queued, true), "what the client says counts again");

        // it never comes up: the user can try again
        let d = Dir::new("svc");
        let (f, s) = service(&d, Fake { slow: true.into(), ..Fake::new() });
        d.put("lib2/steamapps/appmanifest_4.acf", &manifest(4, 518, "Four"));
        s.request(req(4, DownloadAction::Resume, None)).unwrap();
        s.run_next();
        s.tick();
        assert_eq!(s.view().active[0].state, DownloadState::Preparing);
        f.clock.fetch_add(COMES_UP + 1, Ordering::SeqCst);
        s.tick();
        let i = s.view().active[0].clone();
        assert_eq!((i.state, i.actions[0].action), (DownloadState::Paused, DownloadAction::Resume));
    }

    #[test]
    fn waits_for_games_and_downloads_and_can_be_cancelled() {
        let d = Dir::new("svc");
        let (f, s) = service(&d, Fake::new());
        d.put("lib2/steamapps/appmanifest_4.acf", &manifest(4, 518, "Four"));
        f.game.store(true, Ordering::SeqCst);
        s.request(req(77, DownloadAction::Install, None)).unwrap();
        s.tick();
        s.run_next();
        assert_eq!(s.view().active.iter().find(|i| i.id == "steam:77").unwrap().wait, Some(DownloadWait::GameRunning));
        f.game.store(false, Ordering::SeqCst);
        d.put("steam/logs/content_log.txt", "[2026-12-23 04:00:01] AppID 4 App update changed : Running Update,Downloading,\n");
        s.tick();
        s.run_next();
        assert_eq!(s.view().active.iter().find(|i| i.id == "steam:77").unwrap().wait, Some(DownloadWait::OtherDownload));
        assert_eq!(f.calls(), "");
        assert_eq!(s.request(req(77, DownloadAction::Cancel, None)), Ok(ActionRoute::Quiet));
        assert!(s.view().active.iter().all(|i| i.id != "steam:77"));
    }

    #[test]
    fn a_client_that_stays_open_changes_nothing() {
        let d = Dir::new("svc");
        let (f, s) = service(&d, Fake { stuck: true, ..Fake::new() });
        s.request(req(77, DownloadAction::Install, None)).unwrap();
        s.run_next();
        assert_eq!(f.calls(), "exit");
        assert_eq!(s.view().recent[0].issue, Some(DownloadIssue::ClientDidNotClose));
        assert!(!d.0.join("steam/steamapps/appmanifest_77.acf").exists());
    }

    #[test]
    fn a_client_that_leaves_too_late_comes_back_once() {
        for (after, back) in [(30, true), (2 * EXIT_LATE, false)] {
            let d = Dir::new("svc");
            let (f, s) = service(&d, Fake { stuck: true, ..Fake::new() });
            s.request(game(&d)).unwrap();
            s.run_next();
            s.tick();
            assert_eq!(f.calls(), "exit", "it still runs");
            stayed(&d);
            f.clock.fetch_add(after, Ordering::SeqCst);
            s.tick();
            f.running.store(false, Ordering::SeqCst);
            s.tick();
            assert_eq!(f.calls(), if back { "exit,start" } else { "exit" });
            stayed(&d);
            // closed by the user now
            f.running.store(false, Ordering::SeqCst);
            s.tick();
            assert_eq!(f.calls(), if back { "exit,start" } else { "exit" });
        }
    }

    #[test]
    fn a_file_the_client_changed_into_something_unknown_is_left_alone_and_the_client_comes_back() {
        let d = Dir::new("svc");
        let (f, s) = service(&d, Fake::new());
        let p = d.put("lib2/steamapps/appmanifest_4.acf", &manifest(4, 518, "Four"));
        let p2 = p.clone();
        *f.on_exit.lock().unwrap() = Some(Box::new(move || std::fs::write(&p2, "{ new format }").unwrap()));
        s.request(req(4, DownloadAction::Resume, None)).unwrap();
        s.run_next();
        assert_eq!(f.calls(), "exit,start");
        assert_eq!(std::fs::read_to_string(p).unwrap(), "{ new format }");
        let r = &s.view().recent[0];
        assert_eq!((r.issue, r.actions[0].action), (Some(DownloadIssue::UnknownFormat), DownloadAction::OpenClient));
    }

    #[test]
    fn moves_a_game() {
        let d = Dir::new("svc");
        let (f, s) = service(&d, Fake::new());
        s.request(game(&d)).unwrap();
        s.run_next();
        assert_eq!(f.calls(), "exit,start,finished steam:1");
        assert_eq!(std::fs::read_to_string(d.0.join("lib2/steamapps/common/One/data/p")).unwrap(), "0123");
        assert!(d.0.join("lib2/steamapps/appmanifest_1.acf").exists() && !d.0.join("steam/steamapps/appmanifest_1.acf").exists());
        assert!(!d.0.join("steam/steamapps/common/One").exists() && !d.0.join("hex/downloads-journal.json").exists());
        assert_eq!(s.view().recent[0].state, DownloadState::Done);
    }

    /// The old folder is in use when it should go: that is ended at the next start, also when Hex did something else meanwhile.
    #[cfg(windows)]
    #[test]
    fn an_old_folder_that_could_not_go_is_not_forgotten() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = Dir::new("svc");
        let (f, s) = service(&d, Fake::new());
        s.request(game(&d)).unwrap();
        let old = d.0.join("steam/steamapps/common/One");
        let (held, p) = (Arc::new(Mutex::new(None)), old.join("data/p"));
        let h = held.clone();
        // opened by something that only reads: the move goes on, the file cannot be deleted
        *f.on_exit.lock().unwrap() = Some(Box::new(move || *h.lock().unwrap() = Some(std::fs::File::options().read(true).share_mode(3).open(&p).unwrap())));
        s.run_next();
        *f.on_exit.lock().unwrap() = None;
        assert_eq!(s.view().recent[0].state, DownloadState::Done);
        assert!(old.join("data/p").exists() && d.0.join("lib2/steamapps/common/One/data/p").exists());
        d.put("lib2/steamapps/appmanifest_4.acf", &manifest(4, 518, "Four"));
        s.request(req(4, DownloadAction::Resume, None)).unwrap();
        s.run_next();
        held.lock().unwrap().take();
        let s = DownloadService::new(f, vec![Box::new(setup(&d))], d.0.join("hex"));
        s.recover();
        assert!(!old.exists() && d.0.join("lib2/steamapps/common/One/data/p").exists());
        assert!(s.journals().is_empty());
    }

    #[test]
    fn however_much_is_unfinished_nothing_writes_over_it() {
        let d = Dir::new("svc");
        let (_, s) = service(&d, Fake::new());
        d.put("hex/downloads.json", "{}");
        d.put("hex/downloads-journal.json.bak", "x");
        let mut all = Vec::new();
        for _ in 0..12 {
            let j = s.free_journal();
            assert!(!all.contains(&j));
            std::fs::write(&j, "{}").unwrap();
            all.push(j);
        }
        assert_eq!(s.journals(), all, "in the order of the work");
    }

    #[test]
    fn a_move_that_fails_leaves_the_game_where_it_was() {
        // no room
        let d = Dir::new("svc");
        let (f, s) = service(&d, Fake { free: 100, ..Fake::new() });
        s.request(game(&d)).unwrap();
        s.run_next();
        assert_eq!((f.calls().as_str(), s.view().recent[0].issue), ("", Some(DownloadIssue::NoSpace)));
        stayed(&d);
        // the game changed between the copy and the switch
        let d = Dir::new("svc");
        let (f, s) = service(&d, Fake::new());
        let save = d.0.join("steam/steamapps/common/One/new.save");
        *f.on_exit.lock().unwrap() = Some(Box::new(move || std::fs::write(&save, "x").unwrap()));
        s.request(game(&d)).unwrap();
        s.run_next();
        assert_eq!((f.calls().as_str(), s.view().recent[0].issue), ("exit,start", Some(DownloadIssue::MoveFailed)));
        stayed(&d);
        // a game was started while the client was closing
        let d = Dir::new("svc");
        let f = Arc::new(Fake::new());
        let s = DownloadService::new(f.clone(), vec![Box::new(setup(&d))], d.0.join("hex"));
        let f2 = f.clone();
        *f.on_exit.lock().unwrap() = Some(Box::new(move || f2.game.store(true, Ordering::SeqCst)));
        s.request(game(&d)).unwrap();
        s.run_next();
        assert_eq!(s.view().recent[0].issue, Some(DownloadIssue::MoveFailed));
        stayed(&d);
        *f.on_exit.lock().unwrap() = None;
        // the manifest cannot be written (a folder is in its way): the renamed copy goes away again
        let d = Dir::new("svc");
        let (f, s) = service(&d, Fake::new());
        let bad = d.0.join("lib2/steamapps/appmanifest_1.acf.hex-tmp");
        std::fs::create_dir_all(&bad).unwrap();
        s.request(game(&d)).unwrap();
        s.run_next();
        assert_eq!((f.calls().as_str(), s.view().recent[0].issue), ("exit,start", Some(DownloadIssue::WriteFailed)));
        stayed(&d);
    }

    #[test]
    fn a_crash_in_the_middle_of_a_move_is_put_right() {
        for (stage, switched) in [(Stage::Copying, false), (Stage::Switching, false), (Stage::Cleaning, true)] {
            let d = Dir::new("svc");
            let (_, s) = service(&d, Fake::new());
            let r = game(&d);
            s.request(r.clone()).unwrap();
            let BackendStep::Relocate { folders, edits } = setup(&d).step(&r).unwrap() else { panic!() };
            let (from, to) = folders[0].clone();
            relocate::copy(&from, &to, &relocate::list(&from).unwrap(), &mut |_| true).unwrap();
            if stage != Stage::Copying {
                relocate::settle(&to).unwrap();
            }
            if switched {
                safe::apply(&edits, &d.0.join("b"), 1).unwrap();
            }
            std::fs::create_dir_all(d.0.join("hex")).unwrap();
            safe::save_journal(&d.0.join("hex/downloads-journal.json"), &Journal { game_id: "steam:1".into(), edits, folders, stage }).unwrap();
            // Hex starts again
            let (_, s) = (0, DownloadService::new(Arc::new(Fake::new()), vec![Box::new(setup(&d))], d.0.join("hex")));
            s.recover();
            let v = s.view();
            assert!(v.active.is_empty());
            if switched {
                assert_eq!(v.recent[0].state, DownloadState::Done);
                assert!(!from.exists() && to.join("g.exe").exists() && !d.0.join("hex/downloads-journal.json").exists());
            } else {
                assert_eq!(v.recent[0].issue, Some(DownloadIssue::Interrupted));
                stayed(&d);
            }
        }
    }

    #[test]
    fn a_journal_with_foreign_paths_touches_nothing() {
        let d = Dir::new("svc");
        let photo = d.put("Photos/2020/a.jpg", "mine");
        d.put("steam/steamapps/common/One/a.jpg", "mine");
        let lib = d.0.join("steam").join("steamapps");
        let one = lib.join("common").join("One");
        let note = d.put("note.txt", "new");
        let edit = |p: &Path| FileEdit { path: p.into(), before: None, after: Some("new".into()) };
        let acf = edit(&d.put("steam/steamapps/appmanifest_1.acf", "new"));
        let cases = [
            // the photos would be "the old folder" of a finished move, or "the copy" of a broken one
            ("steam:1", vec![acf.clone()], vec![(d.0.join("Photos/2020"), one.clone())], Stage::Cleaning),
            ("steam:1", vec![edit(&lib.join("appmanifest_1.acf.x"))], vec![(one.clone(), d.0.join("Photos/2020"))], Stage::Switching),
            ("steam:1", vec![acf.clone()], vec![(lib.join("common"), one.clone())], Stage::Cleaning),
            // a file that is not the store's would be deleted
            ("steam:1", vec![edit(&note)], vec![], Stage::Switching),
            ("steam:2", vec![acf.clone()], vec![], Stage::Switching),
            ("riot:1", vec![acf], vec![], Stage::Switching),
        ];
        for (id, edits, folders, stage) in cases {
            let j = d.0.join("hex/downloads-journal.json");
            safe::save_journal(&j, &Journal { game_id: id.into(), edits, folders, stage }).unwrap();
            DownloadService::new(Arc::new(Fake::new()), vec![Box::new(setup(&d))], d.0.join("hex")).recover();
            assert!(photo.exists() && note.exists() && one.join("a.jpg").exists() && lib.join("appmanifest_1.acf").exists(), "{id}");
            assert!(j.exists());
        }
    }

    /// A store whose first look after `slow` takes so long that another one could overtake it.
    struct Slow {
        busy: AtomicBool,
        slow: AtomicBool,
        reading: AtomicBool,
        overtaken: AtomicBool,
    }
    impl DownloadBackend for Slow {
        fn source(&self) -> Source {
            Source::Steam
        }
        fn info(&self) -> BackendInfo {
            BackendInfo {
                source: Source::Steam,
                level: hex_core::ControlLevel::Full,
                actions: Vec::new(),
                drive_choice: false,
                watches: true,
                shows_progress: true,
                shows_speed: false,
                installed: true,
            }
        }
        fn watch(&self, _: bool) -> Result<Vec<ObservedDownload>, hex_core::SourceError> {
            let one = ObservedDownload {
                native_id: "2".into(),
                title: None,
                kind: DownloadKind::Install,
                state: DownloadState::Downloading,
                issue: None,
                bytes_done: Some(1),
                bytes_total: Some(2),
                estimated: false,
                wait: None,
                speed_bps: None,
                folder: None,
            };
            let seen = if self.busy.load(Ordering::SeqCst) { vec![one] } else { Vec::new() };
            if self.slow.swap(false, Ordering::SeqCst) {
                self.reading.store(true, Ordering::SeqCst);
                let from = Instant::now();
                while !self.overtaken.load(Ordering::SeqCst) && from.elapsed() < Duration::from_millis(400) {
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
            Ok(seen)
        }
        fn is_installed(&self, _: &str) -> bool {
            !self.busy.load(Ordering::SeqCst)
        }
        fn route(&self, _: &DownloadRequest) -> Result<ActionRoute, DownloadIssue> {
            Err(DownloadIssue::NotNow)
        }
        fn step(&self, _: &DownloadRequest) -> Result<BackendStep, DownloadIssue> {
            Err(DownloadIssue::NotNow)
        }
    }

    /// The thread that polls has read the files, then the download ends and a click looks as well.
    #[test]
    fn a_slow_look_does_not_bring_a_finished_download_back() {
        let d = Dir::new("svc-turns");
        let f = Arc::new(Fake::new());
        let store = Arc::new(Slow { busy: true.into(), slow: false.into(), reading: false.into(), overtaken: false.into() });
        let s = DownloadService::new(f.clone(), vec![Box::new(store.clone())], d.0.join("hex"));
        s.tick();
        store.slow.store(true, Ordering::SeqCst);
        std::thread::scope(|sc| {
            sc.spawn(|| s.tick());
            while !store.reading.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(1));
            }
            store.busy.store(false, Ordering::SeqCst);
            s.tick();
            store.overtaken.store(true, Ordering::SeqCst);
        });
        assert!(s.view().active.is_empty(), "{:?}", s.view().active);
        s.tick();
        assert_eq!(f.calls(), "finished steam:2");
    }

    /// The disk was full, or the file held, at the moment the row came.
    #[test]
    fn a_list_that_could_not_be_written_is_written_later() {
        let d = Dir::new("svc-full");
        let (_, s) = service(&d, Fake::new());
        d.put("steam/steamapps/appmanifest_4.acf", &manifest(4, 6, "Four"));
        // no folder can be made where a file is
        d.put("hex", "");
        s.tick();
        std::fs::remove_file(d.0.join("hex")).unwrap();
        s.tick();
        assert!(d.0.join("hex/downloads.json").exists());
    }

    #[test]
    fn a_download_of_the_store_ends_in_the_history() {
        let d = Dir::new("svc");
        let (f, s) = service(&d, Fake::new());
        d.put("steam/steamapps/appmanifest_2.acf", &manifest(2, 1026, "Two"));
        s.tick();
        let i = s.view().active[0].clone();
        assert!(
            i.external && i.drive.as_deref() == Some("C:") && i.actions.iter().all(|a| a.action != DownloadAction::Pause),
            "nothing runs, nothing to pause"
        );
        d.put("steam/steamapps/appmanifest_2.acf", &manifest(2, 4, "Two__"));
        // also across a restart of Hex
        let s = DownloadService::new(f.clone(), vec![Box::new(setup(&d))], d.0.join("hex"));
        s.tick();
        assert!(s.view().active.is_empty() && s.view().recent[0].state == DownloadState::Done);
        assert_eq!(f.calls(), "finished steam:2");
    }

    const LOG: &str = "[2026-12-23 04:00:01] AppID 2 App update changed : Running Update,Downloading,\n";
    fn can_pause(s: &DownloadService) -> bool {
        s.tick();
        s.view()
            .active
            .iter()
            .find(|i| i.id == "steam:2")
            .unwrap()
            .actions
            .iter()
            .any(|a| (a.action, a.route) == (DownloadAction::Pause, ActionRoute::ClientStops))
    }

    #[test]
    fn a_pause_closes_the_client_and_resume_brings_it_back() {
        let d = Dir::new("svc");
        let (f, s) = service(&d, Fake::new());
        let p = d.put("steam/steamapps/appmanifest_2.acf", &manifest(2, 1026, "Two"));
        d.put("steam/logs/content_log.txt", LOG);
        assert!(can_pause(&s));
        assert_eq!(s.request(req(2, DownloadAction::Pause, None)), Ok(ActionRoute::ClientStops));
        assert_eq!((f.calls().as_str(), std::fs::read_to_string(&p).unwrap()), ("exit", manifest(2, 1026, "Two")), "no file is touched");
        // also after a restart of Hex, and nothing starts the client by itself
        let s = DownloadService::new(f.clone(), vec![Box::new(setup(&d))], d.0.join("hex"));
        s.tick();
        s.run_next();
        let i = s.view().active[0].clone();
        assert_eq!((i.state, i.wait, f.calls().as_str()), (DownloadState::Paused, None, "exit"));
        assert_eq!(i.actions[0].action, DownloadAction::Resume);
        assert_eq!(s.request(req(2, DownloadAction::Resume, None)), Ok(ActionRoute::Quiet));
        s.run_next();
        assert_eq!(f.calls(), "exit,start");
        s.tick();
        assert!(s.lock().saved.held.is_empty());
    }

    #[test]
    fn a_pause_is_refused_when_closing_the_client_would_hurt() {
        let d = Dir::new("svc");
        let (f, s) = service(&d, Fake::new());
        d.put("steam/steamapps/appmanifest_2.acf", &manifest(2, 1026, "Two"));
        d.put("steam/logs/content_log.txt", LOG);
        let refused = |why: &str| {
            assert_eq!(s.request(req(2, DownloadAction::Pause, None)), Err(DownloadIssue::NotNow), "{why}");
            assert!(!f.calls().contains("exit"), "{why}");
            assert!(s.view().active.iter().all(|i| i.wait != Some(DownloadWait::ClosingClient)));
        };
        assert!(can_pause(&s));
        // seen only by the last look, right before the exit
        f.outside.store(true, Ordering::SeqCst);
        refused("a game started outside Hex");
        f.outside.store(false, Ordering::SeqCst);
        f.game.store(true, Ordering::SeqCst);
        assert!(!can_pause(&s));
        refused("a game");
        f.game.store(false, Ordering::SeqCst);
        // a second download began after the last look
        assert!(can_pause(&s));
        d.put("lib2/steamapps/appmanifest_4.acf", &manifest(4, 1030, "Four"));
        d.put("steam/logs/content_log.txt", &format!("{LOG}{}", LOG.replace("AppID 2", "AppID 4")));
        refused("another download, not in the view yet");
        assert!(!can_pause(&s));
        // something of Hex waits for Steam and would start it again
        let d = Dir::new("svc");
        let (_, s) = service(&d, Fake::new());
        d.put("steam/steamapps/appmanifest_2.acf", &manifest(2, 1026, "Two"));
        d.put("steam/logs/content_log.txt", LOG);
        assert!(can_pause(&s));
        s.request(req(77, DownloadAction::Install, None)).unwrap();
        assert!(!can_pause(&s));
    }

    /// Closing the client would take the question away with it.
    #[test]
    fn an_open_question_is_on_the_row_and_keeps_the_client_open() {
        let d = Dir::new("svc");
        let (f, s) = service(&d, Fake::new());
        d.put("steam/steamapps/appmanifest_2.acf", &manifest(2, 1026, "Two"));
        d.put("steam/logs/content_log.txt", LOG);
        assert!(can_pause(&s));
        *f.asks.lock().unwrap() = Some("steam:2".into());
        assert_eq!(s.request(req(2, DownloadAction::Pause, None)), Err(DownloadIssue::NotNow));
        s.questions_changed();
        assert_eq!(s.view().active[0].wait, Some(DownloadWait::YourAnswer));
        assert!(!can_pause(&s));
        // a question about something else is not this row's, but the client stays open for it too
        *f.asks.lock().unwrap() = Some(String::new());
        assert!(!can_pause(&s));
        assert_eq!(s.view().active[0].wait, None);
        s.request(req(77, DownloadAction::Install, None)).unwrap();
        d.put("steam/logs/content_log.txt", "");
        s.run_next();
        assert_eq!(f.calls(), "");
        *f.asks.lock().unwrap() = None;
        assert!(s.blocked(Source::Steam) != Some(DownloadWait::YourAnswer));
    }

    #[test]
    fn a_client_that_does_not_exit_is_not_paused() {
        let d = Dir::new("svc");
        let (f, s) = service(&d, Fake { stuck: true, ..Fake::new() });
        d.put("steam/steamapps/appmanifest_2.acf", &manifest(2, 1026, "Two"));
        d.put("steam/logs/content_log.txt", LOG);
        s.tick();
        assert_eq!(s.request(req(2, DownloadAction::Pause, None)), Err(DownloadIssue::ClientDidNotClose));
        assert_eq!((f.calls().as_str(), s.view().active[0].state), ("exit", DownloadState::Downloading));
    }

    #[test]
    fn a_folder_with_room_is_offered_first() {
        let t = |free: u64, is_default| DownloadTarget { path: PathBuf::new(), drive: String::new(), free_bytes: Some(free), fits: None, is_default };
        let pick = |v: &[DownloadTarget], need| {
            let mut v = v.to_vec();
            (choose(&mut v, need), v.iter().map(|t| t.fits).collect::<Vec<_>>())
        };
        let v = [t(41, true), t(100, false), t(812, false)];
        assert_eq!(pick(&v, Some(47)), (2, vec![Some(false), Some(true), Some(true)]));
        assert_eq!(pick(&v, Some(40)).0, 2, "the default fits, but is the fuller one");
        assert_eq!(pick(&v, None), (2, vec![None; 3]), "unknown size");
        assert_eq!(pick(&[t(812, false), t(812, true)], Some(47)).0, 1, "two folders of one drive: the store's own");
        assert_eq!(pick(&[], Some(1)), (0, vec![]));
    }

    #[test]
    fn a_window_of_the_store_is_opened_at_once_and_nothing_is_read_while_playing() {
        let d = Dir::new("svc");
        let (f, s) = service(&d, Fake::new());
        assert_eq!(s.request(req(78, DownloadAction::Install, None)), Ok(ActionRoute::ClientWindow));
        assert!(f.calls().contains("steam://install/78") && s.view().active.is_empty());
        f.game.store(true, Ordering::SeqCst);
        d.put("steam/steamapps/appmanifest_2.acf", &manifest(2, 1026, "Two"));
        s.tick();
        assert!(s.view().active.is_empty());
        assert_eq!(interval(false, false, true, false), Duration::from_secs(60));
    }
}
