//! Launch service: runs a `LaunchCmd` and tracks the game by watching the process list.
//!
//! `play` runs the command, emits `launching`, then polls process snapshots for an image under the game's
//! `install_dir` (and matching `exe_hint` if any). Snapshots only: never OpenProcess, handles or injection on game
//! processes, because anti-cheats flag that. The first hit emits `running`. After `exit_grace` without a match it
//! records a `Session` and emits `stopped`; the grace bridges bootstrap-exe to real-exe hand-offs.
//!
//! Time the computer slept is not play time: a gap of a minute or more between two polls is left out, one of half an hour
//! or more also ends the session, and a new one starts after it. A corrected system clock moves the start with it.
//!
//! A pre-launcher (REDlauncher and the like, see `prelaunch`) is not the game: while one waits for the user the game stays
//! `launching`, however long that takes, and once it is closed without a game the launch is over soon.
//!
//! Without an install dir an `Exe` is tracked under its own folder. A `Uri` cannot be tracked: it emits `stopped`
//! after `untracked_stop_after`, with no session.
//!
//! `adopt` follows a game somebody else started (see `outside`): nothing is run or set for it, and it is never closed from here.

use crate::prelaunch::{is_crash_box, is_prelauncher_exe, lives_outside};
use crate::procs::{ProcInfo, ProcessSource, SystemProcesses};
use crate::store::{now_unix, SharedStore};
use hex_core::{Game, GameRunState, GameStateEvent, LaunchCmd, LibraryPayload, Session};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, thiserror::Error)]
pub enum LaunchError {
    #[error("already running: {0}")]
    AlreadyRunning(String),
    #[error("failed to start: {0}")]
    Start(String),
}

/// Receiver of launch-service output; implemented by the app (emits Tauri events, stores sessions).
pub trait LaunchSink: Send + Sync + 'static {
    /// Right before a game of this PC is started, on the caller's thread: the start waits for it. `followed`: its end will be seen, so
    /// what is changed for it can be given back in time. Followed by `state(Stopped)`, or by `not_started` when the command failed.
    fn before_start(&self, _game_id: &str, _followed: bool) {}
    fn not_started(&self, _game_id: &str) {}
    fn state(&self, event: GameStateEvent);
    fn session(&self, game_id: &str, session: Session);
    /// How far a running game has got, so a crash of the launcher does not lose the session. `None`: nothing is open any
    /// more (called after `session`).
    fn checkpoint(&self, _game_id: &str, _open: Option<Session>) {}
}

/// Tunables. `dry_run` only validates commands and still tracks, so tests with a fake `ProcessSource` run the
/// whole state machine without starting anything.
#[derive(Debug, Clone)]
pub struct LaunchOptions {
    pub dry_run: bool,
    pub poll: Duration,
    /// Give up waiting for the first matching process after this long.
    pub start_timeout: Duration,
    /// The same, counted from the moment a pre-launcher was closed.
    pub after_prelauncher: Duration,
    /// No matching process for this long = the game has exited.
    pub exit_grace: Duration,
    /// Sessions shorter than this are discarded (crash on start, launcher hiccup).
    pub min_session_secs: u64,
    pub untracked_stop_after: Duration,
    /// A running game is noted this often (`LaunchSink::checkpoint`).
    pub checkpoint: Duration,
}

impl Default for LaunchOptions {
    fn default() -> Self {
        LaunchOptions {
            dry_run: false,
            poll: Duration::from_secs(2),
            start_timeout: Duration::from_secs(300),
            after_prelauncher: Duration::from_secs(60),
            exit_grace: Duration::from_secs(8),
            min_session_secs: 5,
            untracked_stop_after: Duration::from_secs(15),
            checkpoint: Duration::from_secs(60),
        }
    }
}

/// The games that were started and have not ended. One that ended counts as over at once, but keeps its place until the sink has heard
/// everything about that run: the next start waits for it, or the old `Stopped` would be taken for the new game's.
#[derive(Default)]
struct Active {
    /// `true`: over, the sink is being told.
    games: Mutex<HashMap<String, bool>>,
    told: Condvar,
}

impl Active {
    /// The sink writes one session to the disk; longer than this is a fault.
    const PATIENCE: Duration = Duration::from_secs(5);

    fn begin(&self, id: &str) -> bool {
        let g = lock(&self.games);
        let (mut g, _) = self.told.wait_timeout_while(g, Self::PATIENCE, |g| g.get(id) == Some(&true)).unwrap_or_else(|e| e.into_inner());
        if g.contains_key(id) {
            return false;
        }
        g.insert(id.to_string(), false);
        true
    }

    fn over(&self, id: &str) {
        if let Some(over) = lock(&self.games).get_mut(id) {
            *over = true;
        }
    }

    /// Until everybody knows that a run which is over has ended.
    fn wait_told(&self, id: &str) {
        let _ = self.told.wait_timeout_while(lock(&self.games), Self::PATIENCE, |g| g.get(id) == Some(&true));
    }

    fn remove(&self, id: &str) {
        lock(&self.games).remove(id);
        self.told.notify_all();
    }

    fn ids(&self) -> Vec<String> {
        lock(&self.games).iter().filter(|(_, over)| !**over).map(|(id, _)| id.clone()).collect()
    }
}

/// "Is this run really over?", asked from outside while its tracker still waits (see [`LaunchService::end_now`]).
#[derive(Default)]
struct Ask {
    state: AtomicU8,
    /// Which start this is, so that whoever repeats it for a busy client can tell it from the next one.
    no: u64,
    /// The user does not wait for the game any more. If it still comes, it is followed as ever.
    given_up: AtomicBool,
}

impl Ask {
    const NONE: u8 = 0;
    const ASKED: u8 = 1;
    const NO: u8 = 2;
    const OVER: u8 = 3;

    fn is(&self, s: u8) -> bool {
        self.state.load(Ordering::SeqCst) == s
    }

    fn is_given_up(&self) -> bool {
        self.given_up.load(Ordering::SeqCst)
    }

    /// A run that is over stays over.
    fn turn(&self, from: u8, to: u8) {
        let _ = self.state.compare_exchange(from, to, Ordering::SeqCst, Ordering::SeqCst);
    }
}

/// Ends the pauses of the trackers: Hex closes, a game is no longer followed, or somebody asks for a look. A game runs for hours beside
/// them, so nobody wakes up only to ask whether one of these has happened.
#[derive(Default)]
struct Bell(Mutex<()>, Condvar);

impl Bell {
    /// After the flag that a pause looks at was set.
    fn ring(&self) {
        drop(lock(&self.0));
        self.1.notify_all();
    }

    /// Until the end of `d`, or `over`, which is asked under the lock: whoever sets its flag rings after that.
    fn pause(&self, d: Duration, over: impl Fn() -> bool) {
        let _ = self.1.wait_timeout_while(lock(&self.0), d, |()| !over());
    }
}

/// So long somebody who pressed Play waits for the look at the processes.
const ASK_WAIT: Duration = Duration::from_secs(if cfg!(test) { 60 } else { 3 }); // a test asks what the answer is, not how busy the PC is

pub struct LaunchService {
    sink: Arc<dyn LaunchSink>,
    procs: Arc<dyn ProcessSource>,
    opts: LaunchOptions,
    active: Arc<Active>,
    /// Matcher of every game started by `play` (used by `quit_game` only while the game is active).
    matchers: Arc<Mutex<HashMap<String, Matcher>>>,
    pres: Arc<Mutex<HashMap<String, Arc<Pres>>>>,
    asks: Arc<Mutex<HashMap<String, Arc<Ask>>>>,
    /// Games whose last start was [`LaunchService::play_through`].
    away: Mutex<HashSet<String>>,
    /// Games that were found running, each with the flag that ends the watching.
    outside: Mutex<HashMap<String, Arc<AtomicBool>>>,
    /// Processes still in a game's folder when its run was over: no new run of it.
    left: Arc<Mutex<HashSet<u32>>>,
    shutdown: Arc<AtomicBool>,
    bell: Arc<Bell>,
    /// Tracker threads, joined by `shutdown_and_wait`.
    threads: Mutex<Vec<std::thread::JoinHandle<()>>>,
}

impl LaunchService {
    pub fn new(sink: Arc<dyn LaunchSink>) -> Self {
        Self::with_options(sink, LaunchOptions::default(), Arc::new(SystemProcesses))
    }

    pub fn with_options(sink: Arc<dyn LaunchSink>, opts: LaunchOptions, procs: Arc<dyn ProcessSource>) -> Self {
        LaunchService {
            sink,
            procs,
            opts,
            active: Arc::default(),
            matchers: Arc::default(),
            pres: Arc::default(),
            asks: Arc::default(),
            away: Mutex::default(),
            outside: Mutex::default(),
            left: Arc::default(),
            shutdown: Arc::default(),
            bell: Arc::default(),
            threads: Mutex::default(),
        }
    }

    /// Runs `cmd` and returns; tracking continues on a background thread.
    pub fn play(&self, game: &Game, cmd: &LaunchCmd) -> Result<(), LaunchError> {
        self.play_with(game, cmd, &[])
    }

    /// [`Self::play`]. `also`: install folders of the same game from other stores. A game of one store may start through another
    /// client (Epic and Steam copies of EA games), which then runs the copy it has installed itself.
    pub fn play_with(&self, game: &Game, cmd: &LaunchCmd, also: &[PathBuf]) -> Result<(), LaunchError> {
        self.start(&game.id, cmd, Matcher::for_game(game, cmd).with_others(also).with_java(game, &*self.procs), None)
    }

    /// Plays a game of another PC: `cmd` starts a program that shows it here, and the game is "running" while that program is.
    /// One that was open before does not count. The session is recorded only with `through.count`.
    pub fn play_through(&self, id: &str, cmd: &LaunchCmd, through: &Through) -> Result<(), LaunchError> {
        let mut m = Matcher::new(Some(&through.dir), Some(&through.exe));
        m.dir_trusted = false; // /usr/bin: only the program itself may be closed
        m.quit_exe = m.hint.clone();
        m.not = self.procs.snapshot().iter().filter(|p| m.matches(p)).map(|p| p.pid).collect();
        self.start(id, cmd, m, Some(through.count))
    }

    /// Whether the last start of this game was [`Self::play_through`]: what is set for the game on this PC is not meant then.
    pub fn is_away(&self, game_id: &str) -> bool {
        lock(&self.away).contains(game_id)
    }

    /// Follows a game that runs already and was started elsewhere: its time counts like any other, but no command is run, the screen
    /// and the mods stay as they are, and Hex never closes it. False: Hex follows it already, or is closing.
    pub fn adopt(&self, id: &str, matcher: Matcher) -> bool {
        if self.shutdown.load(Ordering::SeqCst) || !self.active.begin(id) {
            return false;
        }
        lock(&self.away).remove(id);
        let stop = Arc::new(AtomicBool::new(false));
        lock(&self.outside).insert(id.to_string(), stop.clone());
        let o = &self.opts;
        // nobody waits for it: a look now and then is enough, and what runs for less than a minute was not play
        let opts = LaunchOptions {
            poll: o.poll.mul_f32(2.5),
            exit_grace: o.exit_grace * 2,
            start_timeout: o.start_timeout.min(OTHER_HOLD * 2),
            min_session_secs: o.min_session_secs * 12,
            ..o.clone()
        };
        self.follow(id, matcher, Arc::default(), opts, true, Some(stop)).is_ok()
    }

    /// Whether this active game was started elsewhere.
    pub fn is_outside(&self, game_id: &str) -> bool {
        lock(&self.outside).contains_key(game_id) && self.is_active(game_id)
    }

    /// Ends the watching of every game that was started elsewhere. What was played so far is recorded.
    pub fn release_outside(&self) {
        lock(&self.outside).values().for_each(|stop| stop.store(true, Ordering::SeqCst));
        self.bell.ring();
    }

    /// The running programs that belong to no game Hex follows, now or until a moment ago.
    pub(crate) fn unclaimed(&self) -> Vec<ProcInfo> {
        let (mut procs, me) = (self.procs.snapshot(), std::process::id());
        let taken: Vec<Matcher> = lock(&self.matchers).values().cloned().collect();
        let mut left = lock(&self.left);
        let alive: HashSet<u32> = procs.iter().map(|p| p.pid).collect();
        left.retain(|pid| alive.contains(pid));
        procs.retain(|p| p.pid != me && p.image.is_some() && !left.contains(&p.pid) && !taken.iter().any(|m| m.matches_dir_or_hint(p)));
        procs
    }

    fn start(&self, id: &str, cmd: &LaunchCmd, matcher: Matcher, through: Option<bool>) -> Result<(), LaunchError> {
        if self.shutdown.load(Ordering::SeqCst) {
            return Err(LaunchError::Start("the launcher is closing".into()));
        }
        if !self.active.begin(id) {
            // pressed again although the last start could not be ended: the user waits for that one once more
            if let Some(a) = lock(&self.asks).get(id) {
                a.given_up.store(false, Ordering::SeqCst);
            }
            return Err(LaunchError::AlreadyRunning(id.to_string()));
        }
        if through.is_some() {
            lock(&self.away).insert(id.to_string());
        } else {
            lock(&self.away).remove(id);
        }
        lock(&self.outside).remove(id);
        let pres = Arc::new(Pres::before(&matcher, &self.procs.snapshot()));
        if through.is_none() {
            self.sink.before_start(id, matcher.can_track());
        }
        if let Err(e) = self.execute(cmd) {
            self.active.remove(id);
            if through.is_none() {
                self.sink.not_started(id);
            }
            return Err(e);
        }
        self.sink.state(GameStateEvent { id: id.to_string(), state: GameRunState::Launching, outside: false });
        let mut opts = self.opts.clone();
        if through.is_some() {
            opts.start_timeout = opts.start_timeout.min(THROUGH_START);
        }
        self.follow(id, matcher, pres, opts, through.unwrap_or(true), None)
    }

    fn follow(&self, id: &str, matcher: Matcher, pres: Arc<Pres>, opts: LaunchOptions, count: bool, stop: Option<Arc<AtomicBool>>) -> Result<(), LaunchError> {
        let outside = stop.is_some();
        lock(&self.pres).insert(id.to_string(), pres.clone());
        lock(&self.matchers).insert(id.to_string(), matcher.clone());
        static STARTS: AtomicU64 = AtomicU64::new(1);
        let ask = Arc::new(Ask { no: STARTS.fetch_add(1, Ordering::SeqCst), ..Ask::default() });
        lock(&self.asks).insert(id.to_string(), ask.clone());
        let job = Job {
            id: id.to_string(),
            ask,
            count,
            stop,
            left: self.left.clone(),
            matcher,
            pres,
            sink: self.sink.clone(),
            procs: self.procs.clone(),
            opts,
            active: self.active.clone(),
            matchers: self.matchers.clone(),
            all_pres: self.pres.clone(),
            asks: self.asks.clone(),
            shutdown: self.shutdown.clone(),
            bell: self.bell.clone(),
        };
        let spawned = std::thread::Builder::new().name(format!("hex-track-{id}")).spawn(move || job.run());
        let spawned = spawned.map(|h| {
            let mut t = lock(&self.threads);
            t.retain(|h| !h.is_finished());
            t.push(h);
        });
        if let Err(e) = spawned {
            self.active.remove(id);
            self.sink.state(GameStateEvent { id: id.to_string(), state: GameRunState::Stopped, outside });
            return Err(LaunchError::Start(format!("cannot start tracker thread: {e}")));
        }
        Ok(())
    }

    /// Stops the trackers and waits up to `max` for them, so a running game is recorded before the launcher exits.
    /// Refuses new `play` calls from now on. Returns false when a tracker did not finish in time.
    pub fn shutdown_and_wait(&self, max: Duration) -> bool {
        self.shutdown.store(true, Ordering::SeqCst);
        self.bell.ring();
        let end = Instant::now() + max;
        loop {
            let mut t = lock(&self.threads);
            t.retain(|h| !h.is_finished());
            if t.is_empty() {
                return true;
            }
            drop(t);
            if Instant::now() >= end {
                return false;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Undoes `shutdown_and_wait` when the launcher stays open after all (the update installer could not start).
    pub fn resume(&self) {
        self.shutdown.store(false, Ordering::SeqCst);
    }

    /// Run a command with no tracking (install, open launcher).
    pub fn run_untracked(&self, cmd: &LaunchCmd) -> Result<(), LaunchError> {
        self.execute(cmd)
    }

    /// Whether a program with this name runs (from the same snapshots as the games).
    pub fn program_running(&self, name: &str) -> bool {
        self.procs.snapshot().iter().any(|p| p.name.eq_ignore_ascii_case(name))
    }

    /// Whether a game is currently launching/running.
    pub fn is_active(&self, game_id: &str) -> bool {
        lock(&self.active.games).get(game_id) == Some(&false)
    }

    /// The games that are launching or running.
    pub fn active(&self) -> Vec<String> {
        self.active.ids()
    }

    /// Whether an active game can be followed by its folder (false for a link with no install folder: its processes are unknown).
    pub fn game_tracked(&self, game_id: &str) -> bool {
        lock(&self.matchers).get(game_id).is_some_and(Matcher::can_track)
    }

    /// Whether the end of this game would be seen when it is started like this.
    pub fn can_follow(game: &Game, cmd: &LaunchCmd) -> bool {
        Matcher::for_game(game, cmd).can_track()
    }

    /// Whether this game runs now, whoever started it (an earlier run of the launcher that crashed).
    pub fn seen_running(&self, game: &Game, cmd: &LaunchCmd) -> bool {
        let (m, me) = (Matcher::for_game(game, cmd), std::process::id());
        let own = |p: &ProcInfo| p.pid != me && !is_prelauncher_exe(&p.name) && !is_crash_box(&p.name) && !crate::quit::is_side_process(&p.name);
        m.can_track() && self.procs.snapshot().iter().any(|p| own(p) && m.matches_dir_or_hint(p))
    }

    /// Whether any game is currently launching or running (background work pauses then).
    pub fn any_active(&self) -> bool {
        lock(&self.active.games).values().any(|over| !over)
    }

    /// Whether a launched game's own processes run right now (a launch that still waits for its store is not a running game).
    pub fn any_running(&self) -> bool {
        self.active.ids().iter().any(|id| !self.game_pids(id).is_empty())
    }

    /// Pids of the processes `quit_game` would touch right now (empty when the game is not active).
    pub fn game_pids(&self, game_id: &str) -> Vec<u32> {
        if !self.is_active(game_id) {
            return Vec::new();
        }
        let Some(m) = lock(&self.matchers).get(game_id).cloned() else { return Vec::new() };
        crate::quit::select_pids(&m, &self.procs.snapshot(), std::process::id())
    }

    /// Nothing is really started, so nothing that runs on this PC is a game of ours.
    pub fn is_dry_run(&self) -> bool {
        self.opts.dry_run
    }

    /// [`Self::game_pids`] and [`Self::prelauncher_pids`] from one list the caller has just read, for who asks both several times a
    /// second. The play time does not hang on it: its watcher reads its own list.
    pub fn pids_in(&self, game_id: &str, procs: &[ProcInfo]) -> (Vec<u32>, Vec<u32>) {
        let Some(m) = lock(&self.matchers).get(game_id).cloned() else { return Default::default() };
        let game = if self.is_active(game_id) { crate::quit::select_pids(&m, procs, std::process::id()) } else { Vec::new() };
        let pre = lock(&self.pres).get(game_id).cloned();
        (game, pre.map_or(Vec::new(), |p| p.of(&m, procs)))
    }

    /// Play was pressed while the tracker still waits whether the game only starts itself again. It looks at the processes at once, and
    /// when the game ran and none of it is left, that run ends now, with everything an end brings (the session, the word to everybody),
    /// which is over when this returns. True also when it had ended already. False: it goes on as if nobody had asked.
    /// A start the user gave up ([`Self::give_up`]) whose game never came ends too, so that the store can be asked again.
    pub fn end_now(&self, game_id: &str) -> bool {
        if !self.is_active(game_id) {
            self.active.wait_told(game_id);
            return !self.is_active(game_id);
        }
        let Some(ask) = lock(&self.asks).get(game_id).cloned() else { return false };
        if !self.game_tracked(game_id) && !ask.is_given_up() {
            return false;
        }
        ask.turn(Ask::NO, Ask::NONE);
        ask.turn(Ask::NONE, Ask::ASKED);
        self.bell.ring();
        let end = Instant::now() + ASK_WAIT;
        while ask.is(Ask::ASKED) && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(10));
        }
        if !ask.is(Ask::OVER) {
            ask.turn(Ask::ASKED, Ask::NONE);
            return ask.is(Ask::OVER);
        }
        self.active.wait_told(game_id);
        true
    }

    /// The user stopped waiting for this start. What the store was asked for may still come and is followed then, but nobody asks again.
    pub fn give_up(&self, game_id: &str) {
        if let Some(a) = lock(&self.asks).get(game_id) {
            a.given_up.store(true, Ordering::SeqCst);
        }
    }

    /// The number of the start of this game that somebody still waits for or plays; the next start has another one.
    pub fn waited_for(&self, game_id: &str) -> Option<u64> {
        let no = lock(&self.asks).get(game_id).filter(|a| !a.is_given_up()).map(|a| a.no);
        no.filter(|_| self.is_active(game_id))
    }

    /// Pids of the pre-launchers of an active game, those outside its folder too.
    pub fn prelauncher_pids(&self, game_id: &str) -> Vec<u32> {
        let (Some(m), Some(p)) = (lock(&self.matchers).get(game_id).cloned(), lock(&self.pres).get(game_id).cloned()) else { return Vec::new() };
        p.of(&m, &self.procs.snapshot())
    }

    /// Closes a running game: WM_CLOSE to its windows, or with `force` TerminateProcess on the processes picked by
    /// [`crate::quit::select_pids`]. Returns how many windows or processes were hit. Does nothing in dry-run mode, nor
    /// to a game that was started elsewhere.
    pub fn quit_game(&self, game_id: &str, force: bool) -> usize {
        let pids = self.game_pids(game_id);
        if pids.is_empty() || self.opts.dry_run || self.is_outside(game_id) {
            return 0;
        }
        if force {
            crate::quit::terminate(&pids)
        } else {
            crate::quit::close_windows(&pids)
        }
    }

    fn execute(&self, cmd: &LaunchCmd) -> Result<(), LaunchError> {
        validate(cmd)?;
        if self.opts.dry_run {
            return Ok(());
        }
        match cmd {
            // Windows: rundll32 url.dll,FileProtocolHandler; Linux: xdg-open; macOS: open (hex-platform's ProcessLauncher)
            LaunchCmd::Uri { uri } => hex_platform::Platform::shared().launcher().open_uri(uri).map_err(|e| LaunchError::Start(e.to_string())),
            LaunchCmd::Exe { exe, args, cwd } => {
                // The pid is not kept: tracking never uses a handle to the game.
                hex_platform::Platform::shared()
                    .launcher()
                    .spawn(Path::new(exe), args, cwd.as_deref().map(Path::new))
                    .map(drop)
                    .map_err(|e| LaunchError::Start(format!("{exe}: {e}")))
            }
        }
    }
}

impl Drop for LaunchService {
    /// Trackers stop (reporting a session if a game is running) when the service goes away.
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        self.bell.ring();
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Schemes a launch URI may use: the launchers' own plus plain web links.
pub fn scheme_allowed(uri: &str) -> bool {
    let Some((scheme, _)) = uri.split_once("://") else { return false };
    let s = scheme.to_ascii_lowercase();
    matches!(s.as_str(), "https" | "http" | "epic" | "gog" | "hydralauncher") || crate::custom::GAME_SCHEMES.contains(&s.as_str())
}

fn validate(cmd: &LaunchCmd) -> Result<(), LaunchError> {
    match cmd {
        LaunchCmd::Uri { uri } => {
            let ok = uri
                .split_once("://")
                .is_some_and(|(scheme, rest)| !scheme.is_empty() && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)) && !rest.is_empty());
            // Only protocol URIs: a bare path or `file://` would run arbitrary files through the shell.
            if !ok || uri.to_ascii_lowercase().starts_with("file:") || uri.chars().any(|c| c.is_control()) {
                return Err(LaunchError::Start(format!("not a launcher URI: {uri}")));
            }
            // Defence in depth (audit M3): never ms-msdt:, search-ms:, ms-officecmd: and the like.
            if !scheme_allowed(uri) {
                return Err(LaunchError::Start(format!("scheme not allowed: {uri}")));
            }
        }
        LaunchCmd::Exe { exe, .. } => {
            if exe.trim().is_empty() {
                return Err(LaunchError::Start("empty executable".into()));
            }
        }
    }
    Ok(())
}

/// The program that shows a game of another PC here (Moonlight).
#[derive(Debug, Clone)]
pub struct Through {
    /// Its images lie in this folder and have this file name.
    pub dir: PathBuf,
    pub exe: String,
    /// Record the session here. False when the other PC counts it.
    pub count: bool,
}

/// Such a program is there at once or not at all.
const THROUGH_START: Duration = Duration::from_secs(20);

/// Decides whether a process belongs to the game.
#[derive(Debug, Clone)]
pub struct Matcher {
    /// Windows: lowercase, backslash-separated. Unix: as the kernel reports it (case-sensitive, `/`). No trailing separator.
    dir: Option<String>,
    /// Off Windows: `dir` as a Windows program in a bottle or in Proton is told where it lies ([`windows_forms`]).
    win: Vec<String>,
    /// Off Windows: `dir` is a whole bottle, so any program of its drive C that is not Windows' own.
    prefix: Option<PathBuf>,
    /// Lowercase file name or relative path, with the separator of this OS.
    hint: Option<String>,
    /// May the whole folder be used to pick processes to close? False for a drive root, a shallow or shared folder
    /// (Downloads, Program Files, ...) and for a folder only guessed from the exe path.
    dir_trusted: bool,
    /// With an untrusted folder only processes of this exe (lowercase file name or relative path) are closed.
    quit_exe: Option<String>,
    /// Xbox / Microsoft Store game: lowercase `(identity name + "_", "_" + publisher id)` of its package. Its processes may be
    /// reported under `WindowsApps\<full package name>\` instead of the game folder, and that name changes with every update.
    package: Option<(String, String)>,
    /// Folders of the same game in other stores (`play_with`), normalised like `dir`.
    also: Vec<String>,
    /// Processes that were there before and are something else.
    not: Vec<u32>,
    /// An emulated game: lowercase file names of the emulator's process. Where it lies says nothing (a Flatpak runs from `/app/bin`, an
    /// AppImage from a mount), and the program that was started may only hand over (`flatpak`, `open`).
    names: Vec<String>,
    /// Minecraft: a new Java window is the game too, wherever Java lies. Its launcher starts it from a folder of its own and may close then.
    /// `Some(false)`: only when it stays (see [`Watch`]), as Prism first tries out its Java for a second.
    java: Option<bool>,
    /// The Java of this instance, once it is known which one that is (0: not yet). A Java that comes later, of a second instance or of another
    /// program, is neither counted nor closed. Shared by all copies of the matcher.
    one_java: Arc<AtomicU32>,
    /// A game nobody started here: only a program that can be the game itself counts. Its title and folder, which may explain a name.
    wary: Option<String>,
}

/// Which pre-launchers belong to a launch.
#[derive(Debug, Default)]
struct Pres {
    /// Pre-launchers with a folder of their own that were open before the launch: perhaps for another game.
    old: HashSet<u32>,
    /// One ran from the game's folder. It hands over to the one outside, which may have been open all the time.
    seen: AtomicBool,
}

impl Pres {
    fn before(m: &Matcher, procs: &[ProcInfo]) -> Pres {
        Pres { old: procs.iter().filter(|p| lives_outside(&p.name) && !m.in_folder(p)).map(|p| p.pid).collect(), seen: false.into() }
    }

    fn of(&self, m: &Matcher, procs: &[ProcInfo]) -> Vec<u32> {
        let all: Vec<(&ProcInfo, bool)> = procs.iter().filter(|p| is_prelauncher_exe(&p.name)).map(|p| (p, m.in_folder(p))).collect();
        if all.iter().any(|(_, own)| *own) {
            self.seen.store(true, Ordering::SeqCst);
        }
        let seen = self.seen.load(Ordering::SeqCst);
        all.into_iter().filter(|(p, own)| *own || lives_outside(&p.name) && (seen || !self.old.contains(&p.pid))).map(|(p, _)| p.pid).collect()
    }
}

/// The package of a `shell:AppsFolder\<name>_<publisher>!<app>` launch.
fn package_of(cmd: &LaunchCmd) -> Option<(String, String)> {
    let LaunchCmd::Exe { args, .. } = cmd else { return None };
    package_of_family(args.first()?.strip_prefix("shell:AppsFolder\\")?.split_once('!')?.0)
}

/// The package of a family name, which is also the native id of an Xbox game.
fn package_of_family(family: &str) -> Option<(String, String)> {
    let (name, publisher) = family.split_once('_').filter(|(n, p)| !n.is_empty() && !p.is_empty())?;
    Some((format!("{}_", name.to_lowercase()), format!("_{}", publisher.to_lowercase())))
}

/// The Java that shows windows: `java` is that of macOS and Linux, on Windows `java.exe` is the one of consoles and servers.
pub fn is_java(name: &str) -> bool {
    name.eq_ignore_ascii_case("javaw.exe") || name == "java"
}

/// Path separator of the process image paths on this OS.
#[cfg(windows)]
const SEP: char = '\\';
#[cfg(not(windows))]
const SEP: char = '/';

/// Folders that hold many unrelated programs (normalised with [`norm_path`]).
#[cfg(windows)]
fn is_shared_dir(dir: &str) -> bool {
    let d = dir.strip_prefix("\\\\").unwrap_or(dir);
    let parts: Vec<&str> = d.split('\\').filter(|s| !s.is_empty()).collect();
    // components below the drive (or the UNC share)
    let below = if parts.first().is_some_and(|p| p.ends_with(':')) { parts.len() - 1 } else { parts.len().saturating_sub(2) };
    if below < 2 {
        return true;
    }
    const SHARED: &[&str] = &["downloads", "desktop", "documents", "program files", "program files (x86)", "windows", "temp", "users"];
    if parts.last().is_some_and(|l| SHARED.contains(l)) || parts.get(1) == Some(&"users") && below == 2 {
        return true;
    }
    ["USERPROFILE", "ProgramFiles", "ProgramFiles(x86)", "SystemRoot", "PUBLIC"].iter().any(|v| std::env::var(v).is_ok_and(|p| norm_path(&p) == dir))
}

/// A folder right below a drive's root (`D:\Cyberpunk 2077`) that carries a game's name, not that of a collection. Unix paths never are.
fn is_own_root_folder(dir: &str) -> bool {
    const MANY: &[&str] = &[
        "games",
        "game",
        "my games",
        "gog",
        "gog games",
        "gog galaxy",
        "epic",
        "epic games",
        "epicgames",
        "steam",
        "steamlibrary",
        "itch",
        "ea",
        "ea games",
        "origin",
        "origin games",
        "ubisoft",
        "ubisoft games",
        "battle.net",
        "blizzard",
        "blizzard games",
        "riot games",
        "amazon games",
        "rockstar games",
        "игры",
    ];
    let parts: Vec<&str> = dir.split('\\').filter(|s| !s.is_empty()).collect();
    let system = ["downloads", "desktop", "documents", "program files", "program files (x86)", "programdata", "windows", "temp", "users"];
    parts.len() == 2 && parts[0].ends_with(':') && !MANY.contains(&parts[1]) && !system.contains(&parts[1])
}
/// Unix: a root-level folder, a home folder, a system folder or a collection of downloads / games.
#[cfg(not(windows))]
fn is_shared_dir(dir: &str) -> bool {
    let parts: Vec<&str> = dir.split('/').filter(|s| !s.is_empty()).collect();
    if parts.len() < 2 {
        return true; // "/", "/opt", "/Applications", "/home"
    }
    const SHARED: &[&str] = &["downloads", "desktop", "documents", "tmp", "temp", "share", "common", "games", "applications"];
    // system folders never belong to one game
    const SYSTEM: &[&str] = &["usr", "bin", "sbin", "lib", "lib32", "lib64", "etc", "var", "proc", "sys", "dev", "boot", "System", "Library", "private"];
    let last = parts[parts.len() - 1].to_lowercase();
    if SHARED.contains(&last.as_str()) || SYSTEM.contains(&parts[0]) || (matches!(parts[0], "home" | "Users") && parts.len() == 2) {
        return true;
    }
    std::env::var("HOME").is_ok_and(|h| norm_path(&h) == dir)
}

/// Windows: lowercase, backslashes, no `\\?\` prefix, no trailing separator. Unix: only the trailing `/` goes (names are case-sensitive).
pub(crate) fn norm_path(p: &str) -> String {
    #[cfg(windows)]
    {
        let s = p.replace('/', "\\").to_lowercase();
        let s = s.strip_prefix("\\\\?\\").unwrap_or(&s);
        s.trim_end_matches('\\').to_string()
    }
    #[cfg(not(windows))]
    {
        p.trim_end_matches('/').to_string()
    }
}

/// An exe hint from an adapter (`bin\Game.exe`, `Bin/Game.exe`, `game.exe`): lowercase, with the separator of this OS.
fn norm_hint(h: &str) -> String {
    #[cfg(windows)]
    {
        norm_path(h)
    }
    #[cfg(not(windows))]
    {
        h.replace('\\', "/").to_lowercase().trim_matches('/').to_string()
    }
}

/// Does the (normalised) image path end in the hint (a file name, or a relative path)? Hints are matched case-insensitively on every
/// OS: Wine and macOS volumes do not care about case, and adapters write hints in their own.
fn hint_matches(img: &str, hint: &str) -> bool {
    #[cfg(not(windows))]
    let img = img.to_lowercase();
    if hint.contains(SEP) {
        img.ends_with(&format!("{SEP}{hint}"))
    } else {
        img.rsplit(SEP).next() == Some(hint)
    }
}

/// How a program running under Wine may be named in the list of programs: `dir` in Windows' words, lowercase, with `/`. Drive C of a bottle
/// is its `drive_c`; Proton gives a game the Steam library (or what is in its `steamapps`) as drive S.
fn windows_forms(dir: &str) -> Vec<String> {
    let low = dir.replace('\\', "/").to_lowercase();
    let parts: Vec<&str> = low.split('/').filter(|s| !s.is_empty()).collect();
    let after = |name: &str| parts.iter().rposition(|p| *p == name).map(|i| parts[i + 1..].join("/")).filter(|rest| !rest.is_empty());
    let mut out: Vec<String> = after("drive_c").map(|rest| format!("c:/{rest}")).into_iter().collect();
    if let Some(rest) = after("steamapps") {
        out.extend([format!("s:/steamapps/{rest}"), format!("s:/{rest}")]);
    }
    out
}

/// A Windows path (`C:\Games\x.exe`) with `/`, its case kept.
fn windows_path(img: &str) -> Option<String> {
    let drive = img.as_bytes().first().is_some_and(u8::is_ascii_alphabetic) && img[1..].starts_with(":\\");
    drive.then(|| img.replace('\\', "/"))
}

/// `img` lies inside `dir` (a whole path component, so `/g/Foobar` is not in `/g/Foo`).
fn inside(img: &str, dir: &str) -> bool {
    img.starts_with(dir) && img[dir.len()..].starts_with(SEP)
}

impl Matcher {
    pub fn new(dir: Option<&Path>, hint: Option<&str>) -> Matcher {
        let real = dir.map(hex_platform::gamefiles::process_path);
        let dir = real.as_deref();
        let m = Matcher {
            win: Vec::new(),
            prefix: None,
            dir: dir.map(|d| norm_path(&d.to_string_lossy())).filter(|d| !d.is_empty()),
            hint: hint.map(norm_hint).filter(|h| !h.is_empty()),
            dir_trusted: dir.is_some_and(|d| !is_shared_dir(&norm_path(&d.to_string_lossy()))),
            quit_exe: None,
            package: None,
            also: Vec::new(),
            not: Vec::new(),
            names: Vec::new(),
            java: None,
            one_java: Arc::default(),
            wary: None,
        };
        match dir {
            Some(d) if hex_platform::Os::current() != hex_platform::Os::Windows => m.under_wine(d),
            _ => m,
        }
    }

    fn under_wine(mut self, dir: &Path) -> Matcher {
        self.win = windows_forms(&dir.to_string_lossy());
        self.prefix = dir.join("drive_c").is_dir().then(|| dir.to_path_buf());
        self
    }

    /// The program's path in the form the hints have, when it lies in the game's folder.
    fn in_dir(&self, img: &Path) -> Option<String> {
        let raw = img.to_string_lossy();
        let img = norm_path(&raw);
        if inside(&img, self.dir.as_deref()?) {
            return Some(img);
        }
        if self.win.is_empty() && self.prefix.is_none() {
            return None;
        }
        let path = windows_path(&raw)?;
        let low = path.to_lowercase();
        let named = self.win.iter().any(|d| low.strip_prefix(d.as_str()).is_some_and(|rest| rest.starts_with('/')));
        // every bottle has a drive C, so the file has to be in this one
        let in_bottle = |p: &Path| {
            let rest = low.strip_prefix("c:/").filter(|r| !r.starts_with("windows/"));
            let own = !crate::quit::is_side_process(low.rsplit('/').next().unwrap_or_default());
            rest.is_some() && own && p.join("drive_c").join(&path[3..]).is_file()
        };
        (named || self.prefix.as_deref().is_some_and(in_bottle)).then(|| low.replace('/', std::path::MAIN_SEPARATOR_STR))
    }

    /// A Java that runs before the launch (`procs`) is something else, unless the launcher itself is written in it.
    fn with_java(mut self, game: &Game, procs: &dyn ProcessSource) -> Matcher {
        let java = match game.source {
            hex_core::Source::Prism => false,
            hex_core::Source::Thirdparty if game.native_id() == "minecraft" => true,
            _ => return self,
        };
        self.not = procs.snapshot().iter().filter(|p| is_java(&p.name) && !self.matches(p)).map(|p| p.pid).collect();
        self.java = Some(java);
        self
    }

    /// One look at the Java of an instance: the only new one is the instance's, until it is gone. The Minecraft tile keeps all of them,
    /// as its launcher may be a Java program itself.
    fn settle_java(&self, procs: &[ProcInfo]) {
        if self.java != Some(false) {
            return;
        }
        let one = self.one_java.load(Ordering::SeqCst);
        let mut new = procs.iter().filter(|p| is_java(&p.name) && !self.not.contains(&p.pid)).map(|p| p.pid);
        if one != 0 && new.clone().any(|p| p == one) {
            return;
        }
        let first = new.next().filter(|_| new.next().is_none());
        self.one_java.store(first.unwrap_or(0), Ordering::SeqCst);
    }

    fn in_java(&self, p: &ProcInfo) -> bool {
        self.java.is_some() && is_java(&p.name) && [0, p.pid].contains(&self.one_java.load(Ordering::SeqCst))
    }

    /// For [`LaunchService::adopt`].
    pub(crate) fn wary(mut self, title: &str) -> Matcher {
        let folder = self.dir.as_deref().and_then(|d| d.rsplit(SEP).next()).unwrap_or_default();
        self.wary = Some(format!("{title} {folder}"));
        self
    }

    /// The folder whose every program is this game's.
    pub(crate) fn own_dir(&self) -> Option<&str> {
        self.dir.as_deref().filter(|_| self.dir_trusted)
    }

    pub(crate) fn package(&self) -> Option<&(String, String)> {
        self.package.as_ref()
    }

    /// Can this process be the game at all? Never a launcher, helper, anti-cheat, updater or crash reporter.
    pub(crate) fn can_be_game(&self, p: &ProcInfo) -> bool {
        let side = is_prelauncher_exe(&p.name) || is_crash_box(&p.name) || crate::quit::is_side_process(&p.name);
        !side && self.wary.as_ref().is_none_or(|about| p.image.as_deref().is_some_and(|i| crate::folderscan::is_game_program(i, about)))
    }

    /// The folder a store made for one game. The program its records name is often only a starter (Fall Guys, Fortnite, games with
    /// a pre-launcher) that hands over to another one of the folder, so any program of the folder is the game.
    fn store_dir(dir: &Path, hint: Option<&str>) -> Matcher {
        let hint = hint.filter(|h| !is_prelauncher_exe(h.rsplit(['/', '\\']).next().unwrap_or(h)));
        let mut m = Matcher::new(Some(dir), hint);
        // `D:\Cyberpunk 2077` belongs to the game, `D:\Games` may not
        m.dir_trusted |= m.dir.as_deref().is_some_and(is_own_root_folder);
        if m.dir_trusted {
            m.hint = None;
        }
        m
    }

    fn with_others(mut self, dirs: &[PathBuf]) -> Matcher {
        let own = self.dir.clone();
        self.also =
            dirs.iter().map(|d| Matcher::store_dir(d, None)).filter(|m| m.dir_trusted).filter_map(|m| m.dir).filter(|d| Some(d) != own.as_ref()).collect();
        self
    }

    /// The image lies in the game's folder, or in that of its copy in another store.
    fn in_folder(&self, p: &ProcInfo) -> bool {
        let Some(img) = &p.image else { return false };
        self.in_dir(img).is_some() || self.in_others(p)
    }

    fn in_others(&self, p: &ProcInfo) -> bool {
        !self.also.is_empty() && p.image.as_ref().map(|i| norm_path(&i.to_string_lossy())).is_some_and(|i| self.also.iter().any(|d| inside(&i, d)))
    }

    pub(crate) fn for_game(game: &Game, cmd: &LaunchCmd) -> Matcher {
        if game.source == hex_core::Source::Emulators {
            let names = game.exe_hint.as_deref().unwrap_or_default().split('|').filter(|n| !n.is_empty()).map(str::to_lowercase).collect();
            return Matcher { names, ..Matcher::new(None, None) };
        }
        // started by Explorer, whose own folder (Windows) must never stand for the game
        if game.source == hex_core::Source::Xbox {
            let package = package_of(cmd).or_else(|| package_of_family(game.native_id()));
            return Matcher { package, ..Matcher::new(game.install_dir.as_deref(), game.exe_hint.as_deref()) };
        }
        // started by CrossOver's or Whisky's own program, which lies among all others (`/usr/bin`): its folder says nothing about the game
        if game.source == hex_core::Source::Crossover && game.install_dir.is_none() {
            return Matcher::new(None, None);
        }
        if let (hex_core::Source::Epic | hex_core::Source::Gog, Some(d)) = (game.source, game.install_dir.as_deref()) {
            return Matcher::store_dir(d, game.exe_hint.as_deref());
        }
        if let Some(d) = game.install_dir.as_deref() {
            use hex_core::Source::{Crossover, Custom, Emulators, Heroic, Hydra, Lutris, Thirdparty};
            let mut m = Matcher::new(Some(d), game.exe_hint.as_deref());
            // Battle.net, EA and the others put `D:\Overwatch` there for that one game; a folder the user picked may hold anything
            if !matches!(game.source, Custom | Thirdparty | Hydra | Heroic | Lutris | Crossover | Emulators) {
                m.dir_trusted |= m.dir.as_deref().is_some_and(is_own_root_folder);
            }
            return m;
        }
        // an app of the Microsoft Store (Minecraft's own launcher): Explorer starts it and says nothing about it
        if let Some(package) = package_of(cmd) {
            return Matcher { package: Some(package), ..Matcher::new(None, None) };
        }
        match cmd {
            // the folder is only the exe's parent (it may be C:\Games or Downloads): track by folder, but close only that exe's processes
            LaunchCmd::Exe { exe, .. } => {
                let dir = Path::new(exe).parent().filter(|p| !p.as_os_str().is_empty());
                let mut m = Matcher::new(dir, game.exe_hint.as_deref());
                m.dir_trusted = false;
                m.quit_exe = game
                    .exe_hint
                    .as_deref()
                    .map(norm_hint)
                    .filter(|h| !h.is_empty())
                    .or_else(|| Path::new(exe).file_name().map(|n| norm_hint(&n.to_string_lossy())).filter(|n| !n.is_empty()));
                m
            }
            LaunchCmd::Uri { .. } => Matcher::new(None, game.exe_hint.as_deref()),
        }
    }

    pub fn can_track(&self) -> bool {
        self.dir.is_some() || self.package.is_some() || !self.also.is_empty() || !self.names.is_empty()
    }

    fn in_names(&self, p: &ProcInfo) -> bool {
        let Some(n) = p.image.as_deref().and_then(Path::file_name) else { return false };
        !self.names.is_empty() && self.names.contains(&n.to_string_lossy().to_lowercase())
    }

    /// The process runs from the game's package folder.
    fn in_package(&self, p: &ProcInfo) -> bool {
        let (Some((name, publisher)), Some(img)) = (&self.package, &p.image) else { return false };
        let img = norm_path(&img.to_string_lossy());
        let Some((_, rest)) = img.split_once("\\windowsapps\\") else { return false };
        rest.split_once('\\').is_some_and(|(folder, _)| folder.starts_with(name) && folder.ends_with(publisher))
    }

    /// Like [`Matcher::matches`] but ignores the exe hint: any process of the game folder (used to close a game).
    pub fn matches_dir(&self, p: &ProcInfo) -> bool {
        if self.not.contains(&p.pid) {
            return false;
        }
        if self.in_package(p) || self.in_others(p) || self.in_names(p) || self.in_java(p) {
            return true;
        }
        let Some(img) = p.image.as_deref().and_then(|i| self.in_dir(i)) else { return false };
        if self.dir_trusted {
            return true;
        }
        // untrusted folder: only the game's own exe (the hint, else the launched exe)
        match self.quit_exe.as_ref().or(self.hint.as_ref()) {
            None => false,
            Some(h) => hint_matches(&img, h),
        }
    }

    fn matches_dir_or_hint(&self, p: &ProcInfo) -> bool {
        self.matches_dir(p) || self.matches(p)
    }

    pub fn matches(&self, p: &ProcInfo) -> bool {
        if self.not.contains(&p.pid) {
            return false;
        }
        if self.in_package(p) || self.in_others(p) || self.in_names(p) || self.java == Some(true) && self.in_java(p) {
            return true;
        }
        let Some(img) = p.image.as_deref().and_then(|i| self.in_dir(i)) else { return false };
        match &self.hint {
            None => true,
            Some(h) => hint_matches(&img, h),
        }
    }
}

/// Tells from process snapshots whether the game is up. The adapter's exe hint names the game's own process, but it can be wrong
/// (another DirectX version, a trial, a renamed exe): then any other process of the game's folder that stays is the game. Helpers
/// ([`crate::quit::is_side_process`]) never are, so one left behind does not keep a finished game running.
#[derive(Debug, Default)]
pub struct Watch {
    /// The hinted process was seen: nothing else counts from now on.
    hinted: bool,
    /// Another process of the folder has been there since.
    other: Option<Instant>,
}

/// A bootstrap makes way for the hinted exe sooner than this.
const OTHER_HOLD: Duration = Duration::from_secs(20);

impl Watch {
    pub fn found(&mut self, now: Instant, matcher: &Matcher, procs: &[ProcInfo], me: u32) -> bool {
        let mut other = false;
        for p in procs.iter().filter(|p| p.pid != me && !is_prelauncher_exe(&p.name) && !is_crash_box(&p.name) && matcher.matches_dir_or_hint(p)) {
            if matcher.wary.is_some() && !matcher.can_be_game(p) {
                continue;
            }
            let (side, hit) = (crate::quit::is_side_process(&p.name), matcher.matches(p));
            if side {
                // an anti-cheat bootstrap may be all the adapter knows, so it is not nothing
                other |= hit && matcher.hint.is_some();
                continue;
            }
            if hit {
                self.hinted = true;
                return true;
            }
            other = true;
        }
        if self.hinted || !other {
            self.other = None;
            return false;
        }
        now.duration_since(*self.other.get_or_insert(now)) >= OTHER_HOLD
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tick {
    /// Nothing to report.
    Idle,
    /// First matching process seen.
    Started,
    /// The computer slept for long and the game is still there: the part before is a session of its own (`Some` when long
    /// enough to keep).
    Split(Option<Session>),
    /// Finished. `Some` when a session long enough to keep was played.
    Stopped(Option<Session>),
}

/// Pure launch/run/exit logic, driven with explicit timestamps (unit-testable without threads or sleeps).
pub struct Tracker {
    opts: LaunchOptions,
    t0: Instant,
    running: Option<Running>,
    /// The previous poll: monotonic and wall clock.
    prev: Option<(Instant, i64)>,
    begun: Instant,
    /// A pre-launcher has been up since the start.
    pre: bool,
}

struct Running {
    start_unix: i64,
    /// Time played up to `last_seen`, without sleep.
    played: Duration,
    last_seen: Instant,
}

/// Polls come every few seconds, so a longer gap means the computer slept.
const SLEEP_GAP: Duration = Duration::from_secs(60);
/// After a sleep this long (a night, not a break) playing on is a new session.
const SPLIT_GAP: Duration = Duration::from_secs(30 * 60);
/// A pre-launcher somebody left open does not keep a launch alive for ever.
const PRE_MAX: Duration = Duration::from_secs(2 * 3600);
/// A wall clock step smaller than this (seconds) is ordinary drift.
const CLOCK_STEP: i64 = 120;
/// Windows' monotonic clock keeps running during sleep; the Unix ones stop, so there only the wall clock shows it.
const MONOTONIC_SLEEPS: bool = cfg!(not(windows));

impl Tracker {
    pub fn new(opts: LaunchOptions, now: Instant) -> Tracker {
        Tracker { opts, t0: now, running: None, prev: None, begun: now, pre: false }
    }

    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// The session so far, while the game runs.
    pub fn open_session(&self) -> Option<Session> {
        self.running.as_ref().map(|r| Session { start: r.start_unix, secs: r.played.as_secs() })
    }

    /// How long the computer slept since the previous poll; a corrected wall clock moves the start of an open session.
    fn slept(&mut self, now: Instant, now_unix: i64) -> Duration {
        let Some((at, unix)) = self.prev.replace((now, now_unix)) else { return Duration::ZERO };
        let gap = now.duration_since(at);
        let step = now_unix.saturating_sub(unix).saturating_sub(gap.as_secs() as i64);
        if MONOTONIC_SLEEPS && step >= SLEEP_GAP.as_secs() as i64 {
            return gap + Duration::from_secs(step as u64);
        }
        if step.abs() >= CLOCK_STEP {
            if let Some(r) = &mut self.running {
                r.start_unix = r.start_unix.saturating_add(step);
            }
        }
        if gap < SLEEP_GAP {
            return Duration::ZERO;
        }
        // the gap is not waiting for the game to appear or to come back either
        self.t0 += gap;
        if let Some(r) = &mut self.running {
            r.last_seen += gap;
        }
        gap
    }

    /// A pre-launcher is up and waits for the user: the time to start counts from when it is gone. Call before `tick`.
    pub fn wait_for_user(&mut self, now: Instant) {
        if now.duration_since(self.begun) < PRE_MAX {
            self.t0 = now;
        }
        self.pre = true;
    }

    /// Feed one observation. `now_unix` stamps the session start and shows sleep and clock changes.
    pub fn tick(&mut self, now: Instant, now_unix: i64, found: bool) -> Tick {
        let slept = self.slept(now, now_unix);
        if slept >= SPLIT_GAP && self.running.is_some() {
            let before = self.finish();
            if !found {
                return Tick::Stopped(before);
            }
            self.running = Some(Running { start_unix: now_unix, played: Duration::ZERO, last_seen: now });
            return Tick::Split(before);
        }
        match &mut self.running {
            None => {
                if found {
                    self.running = Some(Running { start_unix: now_unix, played: Duration::ZERO, last_seen: now });
                    Tick::Started
                } else if now.duration_since(self.t0) >= if self.pre { self.opts.after_prelauncher } else { self.opts.start_timeout } {
                    Tick::Stopped(None)
                } else {
                    Tick::Idle
                }
            }
            Some(r) => {
                if found {
                    r.played += now.duration_since(r.last_seen);
                    r.last_seen = now;
                    Tick::Idle
                } else if now.duration_since(r.last_seen) >= self.opts.exit_grace {
                    Tick::Stopped(self.finish())
                } else {
                    Tick::Idle
                }
            }
        }
    }

    /// The service is shutting down: close an open session at the last moment the game was seen.
    pub fn abort(&mut self) -> Option<Session> {
        self.finish()
    }

    fn finish(&mut self) -> Option<Session> {
        let r = self.running.take()?;
        let secs = r.played.as_secs();
        (secs >= self.opts.min_session_secs).then_some(Session { start: r.start_unix, secs })
    }
}

struct Job {
    id: String,
    ask: Arc<Ask>,
    /// False: another PC records this session.
    count: bool,
    /// Somebody else started the game; set when it is to be left alone.
    stop: Option<Arc<AtomicBool>>,
    left: Arc<Mutex<HashSet<u32>>>,
    matcher: Matcher,
    pres: Arc<Pres>,
    sink: Arc<dyn LaunchSink>,
    procs: Arc<dyn ProcessSource>,
    opts: LaunchOptions,
    active: Arc<Active>,
    matchers: Arc<Mutex<HashMap<String, Matcher>>>,
    all_pres: Arc<Mutex<HashMap<String, Arc<Pres>>>>,
    asks: Arc<Mutex<HashMap<String, Arc<Ask>>>>,
    shutdown: Arc<AtomicBool>,
    bell: Arc<Bell>,
}

impl Job {
    fn emit(&self, state: GameRunState) {
        self.sink.state(GameStateEvent { id: self.id.clone(), state, outside: self.stop.is_some() });
    }

    fn session(&self, s: Option<Session>) {
        if let Some(s) = s.filter(|_| self.count) {
            self.sink.session(&self.id, s);
        }
    }

    fn checkpoint(&self, open: Option<Session>) {
        if self.count {
            self.sink.checkpoint(&self.id, open);
        }
    }

    fn finish(&self, session: Option<Session>) {
        struct Told<'a>(&'a Job);
        impl Drop for Told<'_> {
            fn drop(&mut self) {
                self.0.active.remove(&self.0.id);
            }
        }
        self.active.over(&self.id);
        self.ask.state.store(Ask::OVER, Ordering::SeqCst);
        let _told = Told(self); // also when the sink panics
        lock(&self.matchers).remove(&self.id);
        lock(&self.all_pres).remove(&self.id);
        lock(&self.asks).remove(&self.id);
        self.session(session);
        self.checkpoint(None);
        self.emit(GameRunState::Stopped);
    }

    fn ends(&self) -> bool {
        self.shutdown.load(Ordering::SeqCst) || self.stop.as_ref().is_some_and(|s| s.load(Ordering::SeqCst))
    }

    /// Nothing of the game runs: neither the game nor a helper or updater of its folder, which may be about to start it again.
    fn all_gone(&self, procs: &[ProcInfo], me: u32) -> bool {
        !procs.iter().any(|p| p.pid != me && !is_crash_box(&p.name) && self.matcher.matches_dir_or_hint(p)) && self.pres.of(&self.matcher, procs).is_empty()
    }

    /// Sleep `d`, waking early on shutdown and when somebody asks for a look. Returns false when shut down.
    fn nap(&self, d: Duration) -> bool {
        self.bell.pause(d, || self.ends() || self.ask.is(Ask::ASKED));
        !self.ends()
    }

    fn run(self) {
        if !self.matcher.can_track() {
            self.nap(self.opts.untracked_stop_after);
            return self.finish(None);
        }
        let me = std::process::id();
        let mut tr = Tracker::new(self.opts.clone(), Instant::now());
        let mut noted = Instant::now();
        let mut watch = Watch::default();
        loop {
            let asked = self.ask.is(Ask::ASKED); // before the look: an older one is no answer
            let procs = self.procs.snapshot();
            self.matcher.settle_java(&procs);
            let now = Instant::now();
            let found = watch.found(now, &self.matcher, &procs, me);
            if !found && !tr.is_running() && !self.pres.of(&self.matcher, &procs).is_empty() {
                tr.wait_for_user(now);
            }
            match tr.tick(now, now_unix(), found) {
                Tick::Idle => {}
                Tick::Started => {
                    self.checkpoint(tr.open_session());
                    self.emit(GameRunState::Running);
                }
                Tick::Split(s) => {
                    self.session(s);
                    self.checkpoint(tr.open_session());
                }
                Tick::Stopped(s) => {
                    lock(&self.left).extend(procs.iter().filter(|p| self.matcher.matches_dir_or_hint(p)).map(|p| p.pid));
                    return self.finish(s);
                }
            }
            if asked {
                if !found && (tr.is_running() || self.ask.is_given_up()) && self.all_gone(&procs, me) {
                    let s = tr.abort();
                    return self.finish(s);
                }
                self.ask.turn(Ask::ASKED, Ask::NO);
            }
            if tr.is_running() && noted.elapsed() >= self.opts.checkpoint {
                noted = Instant::now();
                self.checkpoint(tr.open_session());
            }
            if !self.nap(self.opts.poll) {
                let s = tr.abort();
                return self.finish(s);
            }
        }
    }
}

type StateFn = Box<dyn Fn(GameStateEvent) + Send + Sync>;
type ChangedFn = Box<dyn Fn(LibraryPayload) + Send + Sync>;

/// `LaunchSink` that records finished sessions in the shared store, then calls back into the app.
pub struct StoreSink {
    store: SharedStore,
    on_state: StateFn,
    on_changed: ChangedFn,
}

impl StoreSink {
    pub fn new(
        store: SharedStore,
        on_state: impl Fn(GameStateEvent) + Send + Sync + 'static,
        on_changed: impl Fn(LibraryPayload) + Send + Sync + 'static,
    ) -> Self {
        StoreSink { store, on_state: Box::new(on_state), on_changed: Box::new(on_changed) }
    }
}

impl LaunchSink for StoreSink {
    fn state(&self, event: GameStateEvent) {
        (self.on_state)(event);
    }

    fn session(&self, game_id: &str, session: Session) {
        let payload = {
            let mut st = lock(&self.store);
            if st.record_session(game_id, session).is_err() {
                return;
            }
            st.library()
        }; // store lock released before calling out
        (self.on_changed)(payload);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_core::{ScannedGame, Source, UserState};
    use std::path::PathBuf;

    #[test]
    fn only_launcher_and_web_schemes_pass_validation() {
        for u in ["steam://run/1", "com.epicgames.launcher://apps/x", "goggalaxy://openGameView/1", "origin2://game/launch", "https://example.com/x"] {
            assert!(validate(&LaunchCmd::Uri { uri: u.into() }).is_ok(), "{u}");
        }
        for u in ["ms-msdt://id", "search-ms://query=x", "ms-officecmd://{}", "file:///C:/a.exe", "vbscript://x", p("C:\\a.exe")] {
            assert!(validate(&LaunchCmd::Uri { uri: u.into() }).is_err(), "{u}");
        }
    }

    fn game(id_native: &str, dir: Option<&str>, hint: Option<&str>) -> Game {
        let mut s = ScannedGame::new(Source::Steam, id_native, "T", true);
        s.install_dir = dir.map(PathBuf::from);
        s.exe_hint = hint.map(String::from);
        Game::merge(s, &UserState::default())
    }

    /// A Windows-style fixture path as this OS writes it: `C:\Games\Foo` stays as is on Windows and becomes `/Games/Foo` elsewhere.
    fn p(s: &'static str) -> &'static str {
        if cfg!(windows) {
            return s;
        }
        let s = s.replace('\\', "/");
        let s = match s.as_bytes() {
            [d, b':', ..] if d.is_ascii_alphabetic() => s[2..].to_string(),
            _ => s,
        };
        Box::leak(s.into_boxed_str())
    }

    fn proc(pid: u32, image: &str) -> ProcInfo {
        ProcInfo { pid, name: image.rsplit(['/', '\\']).next().unwrap().into(), image: Some(PathBuf::from(image)) }
    }

    #[test]
    fn matcher_rules() {
        let m = Matcher::new(Some(Path::new(p("C:\\Games\\Foo"))), None);
        if cfg!(windows) {
            assert!(m.matches(&proc(1, p("c:\\games\\foo\\bin\\Game.EXE"))), "Windows paths ignore case");
        } else {
            assert!(m.matches(&proc(1, p("C:\\Games\\Foo\\bin\\Game.EXE"))));
            assert!(!m.matches(&proc(1, p("c:\\games\\foo\\bin\\Game.EXE"))), "Unix paths are case-sensitive");
        }

        assert!(!m.matches(&proc(1, p("C:\\Games\\Foobar\\x.exe"))), "sibling folder with common prefix");
        assert!(!m.matches(&proc(1, p("C:\\Games\\x.exe"))));
        assert!(!m.matches(&ProcInfo { pid: 1, name: "a".into(), image: None }));
        let m = Matcher::new(Some(Path::new(p("C:\\Games\\Foo\\"))), Some("Bin\\Game.exe"));
        assert!(m.matches(&proc(1, p("C:\\Games\\Foo\\bin\\game.exe"))));
        assert!(!m.matches(&proc(1, p("C:\\Games\\Foo\\launcher.exe"))));
        let m = Matcher::new(Some(Path::new(p("C:\\Games\\Foo"))), Some("game.exe"));
        assert!(m.matches(&proc(1, p("C:\\Games\\Foo\\x64\\GAME.exe"))));
        assert!(!m.matches(&proc(1, p("C:\\Games\\Foo\\x64\\game.exe.bak"))));
        assert!(!Matcher::new(None, Some("game.exe")).can_track());
    }

    #[test]
    fn a_folder_in_the_words_of_a_windows_program() {
        for (dir, forms) in [
            ("/Users/x/Library/Application Support/CrossOver/Bottles/One/drive_c/GOG Games/Hades/", vec!["c:/gog games/hades"]),
            ("/home/x/Games/hades/drive_c/Program Files/Hades", vec!["c:/program files/hades"]),
            ("/home/x/.local/share/Steam/steamapps/common/Hades", vec!["s:/steamapps/common/hades", "s:/common/hades"]),
            ("/home/x/Games/Hades", vec![]),
            ("/home/x/Games/hades/drive_c", vec![]),
        ] {
            assert_eq!(windows_forms(dir), forms, "{dir}");
        }
    }

    #[test]
    fn a_game_in_a_bottle_is_known_by_its_windows_path() {
        let win = |path: &str| proc(1, path);
        let dir = Path::new("/home/x/bottle/drive_c/Games/Hades");
        let m = Matcher::new(Some(dir), None).under_wine(dir);
        for (path, yes) in [
            ("C:\\Games\\Hades\\x64\\Hades.exe", true),
            ("c:\\games\\hades\\Hades.exe", true),
            ("C:\\windows\\system32\\services.exe", false),
            ("C:\\Program Files (x86)\\Steam\\steam.exe", false),
            ("C:\\Games\\Hades II\\Hades2.exe", false),
            ("D:\\Games\\Hades\\Hades.exe", false),
            ("Hades.exe", false),
            ("", false),
            ("\u{416}:\\Games\\Hades\\Hades.exe", false),
        ] {
            assert_eq!((m.matches(&win(path)), m.matches_dir(&win(path)), m.in_folder(&win(path))), (yes, yes, yes), "{path}");
        }
        let hinted = Matcher::new(Some(dir), Some("x64\\Hades.exe")).under_wine(dir);
        assert!(hinted.matches(&win("C:\\Games\\Hades\\x64\\Hades.exe")) && !hinted.matches(&win("C:\\Games\\Hades\\Tool.exe")));
    }

    #[test]
    fn a_whole_bottle_stands_for_the_files_that_are_in_it() {
        let bottle = std::env::temp_dir().join(format!("hex-bottle-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&bottle);
        for f in ["Games/Hades/Hades.exe", "Program Files (x86)/Steam/steam.exe", "windows/system32/services.exe"] {
            let f = bottle.join("drive_c").join(f);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, "").unwrap();
        }
        let mut m = Matcher::new(Some(&bottle), None).under_wine(&bottle);
        m.dir_trusted = true; // the temporary folder of a Mac is in /var, where no game is
        for (path, yes) in [
            ("C:\\Games\\Hades\\Hades.exe", true),
            ("C:\\Games\\Other\\Other.exe", false),
            ("C:\\windows\\system32\\services.exe", false),
            ("C:\\Program Files (x86)\\Steam\\steam.exe", false),
        ] {
            assert_eq!((m.matches(&proc(1, path)), m.matches_dir(&proc(1, path))), (yes, yes), "{path}");
        }
        let _ = std::fs::remove_dir_all(&bottle);
    }

    #[test]
    fn a_bottle_game_without_a_folder_is_not_every_program_beside_its_starter() {
        let g = Game::merge(ScannedGame::new(Source::Crossover, "whisky/one", "Hades", true), &UserState::default());
        let m = Matcher::for_game(&g, &exe_cmd("/usr/bin/open"));
        assert!(!m.can_track() && !m.matches(&proc(7, "/usr/bin/ssh-agent")) && !m.matches_dir(&proc(7, "/usr/bin/open")));
    }

    fn exe_cmd(exe: &str) -> LaunchCmd {
        LaunchCmd::Exe { exe: exe.into(), args: vec![], cwd: None }
    }

    #[test]
    fn shared_and_shallow_folders_are_not_trusted() {
        for d in [
            p("C:\\"),
            p("C:\\Games"),
            p("D:\\Downloads"),
            p("C:\\Users\\Bob"),
            p("C:\\Users\\Bob\\Downloads"),
            p("C:\\Users\\Bob\\Desktop"),
            p("C:\\Program Files"),
            p("C:\\Program Files (x86)"),
            p("C:\\Windows"),
            p("D:\\Share"),
        ] {
            assert!(!Matcher::new(Some(Path::new(d)), None).dir_trusted, "{d}");
        }
        #[cfg(windows)]
        assert!(!Matcher::new(Some(Path::new("\\\\srv\\share")), None).dir_trusted);
        for d in [p("C:\\Games\\Foo"), p("D:\\Steam\\steamapps\\common\\Foo"), p("C:\\Program Files\\Foo\\Bin")] {
            assert!(Matcher::new(Some(Path::new(d)), None).dir_trusted, "{d}");
        }
    }

    #[test]
    fn force_quit_in_shared_folder_touches_only_the_exe() {
        let procs = [proc(1, p("C:\\Games\\foo.exe")), proc(2, p("C:\\Games\\other.exe")), proc(3, p("C:\\Games\\sub\\foo.exe"))];
        // no install dir, exe in C:\Games: only its own processes
        let m = Matcher::for_game(&game("1", None, None), &exe_cmd(p("C:\\Games\\Foo.exe")));
        assert!(m.matches_dir(&procs[0]) && !m.matches_dir(&procs[1]));
        assert!(m.can_track());
        // install dir given and deep: whole folder
        let m = Matcher::for_game(&game("1", Some(p("C:\\Games\\Foo")), None), &exe_cmd(p("C:\\Games\\Foo\\a.exe")));
        assert!(m.matches_dir(&proc(4, p("C:\\Games\\Foo\\any.exe"))));
        // install dir is a shared folder without hint: nothing; with hint: only the hint
        let m = Matcher::for_game(&game("1", Some(p("C:\\Games")), None), &exe_cmd(p("C:\\Games\\foo.exe")));
        assert!(!m.matches_dir(&procs[0]));
        let m = Matcher::for_game(&game("1", Some(p("C:\\Games")), Some("foo.exe")), &exe_cmd(p("C:\\Games\\foo.exe")));
        assert!(m.matches_dir(&procs[0]) && !m.matches_dir(&procs[1]));
    }

    /// A tracked game whose processes are not known can be neither closed nor shown: the launch screen would give up over it.
    #[cfg(windows)]
    #[test]
    fn a_game_right_below_the_root_of_a_drive_is_closed_and_shown_like_any_other() {
        use hex_core::Source::*;
        let of = |source, dir, hint| {
            let mut g = game("1", Some(dir), hint);
            g.source = source;
            Matcher::for_game(&g, &exe_cmd("C:\\Battle.net\\Battle.net.exe"))
        };
        let pids = |m: &Matcher, exe| crate::quit::select_pids(m, &[proc(11, exe)], 1);
        for (source, dir, exe) in [
            (BattleNet, "D:\\Overwatch", "D:\\Overwatch\\Overwatch.exe"),
            (Ea, "D:\\Battlefield 6", "D:\\Battlefield 6\\bf6.exe"),
            (Ubisoft, "D:\\Anno 1800", "D:\\Anno 1800\\Bin\\Win64\\Anno1800.exe"),
            (Wargaming, "D:\\World_of_Tanks_EU", "D:\\World_of_Tanks_EU\\win64\\WorldOfTanks.exe"),
        ] {
            assert_eq!(pids(&of(source, dir, None), exe), [11], "{dir}");
            assert!(pids(&of(source, "D:\\Games", None), "D:\\Games\\Other\\x.exe").is_empty(), "a collection is nobody's own");
        }
        // the hint still says which of the programs is the game
        let m = of(Ea, "D:\\Battlefield 6", Some("bf6.exe"));
        assert!(m.matches(&proc(1, "D:\\Battlefield 6\\bf6.exe")) && !m.matches(&proc(2, "D:\\Battlefield 6\\EAAntiCheat.GameServiceLauncher.exe")));
        assert!(pids(&of(Custom, "D:\\Tools", None), "D:\\Tools\\x.exe").is_empty());
    }

    #[test]
    fn an_emulated_game_is_followed_by_the_name_of_the_emulator() {
        let mut g = game("1", None, Some("pcsx2-qt|pcsx2|pcsx2-v2.appimage"));
        g.source = hex_core::Source::Emulators;
        let m = Matcher::for_game(&g, &exe_cmd("flatpak"));
        assert!(m.can_track());
        for good in [p("C:\\app\\bin\\pcsx2-qt"), p("D:\\x\\PCSX2-v2.AppImage")] {
            assert!(m.matches(&proc(1, good)) && m.matches_dir(&proc(1, good)), "{good}");
        }
        assert!(!m.matches_dir_or_hint(&proc(2, p("C:\\app\\bin\\flatpak"))) && !m.matches_dir_or_hint(&proc(3, p("C:\\pcsx2-qt\\other"))));
        g.exe_hint = None;
        assert!(!Matcher::for_game(&g, &exe_cmd("flatpak")).can_track());
    }

    /// Java lies in the launcher's data folder or in Program Files, never in the folder of an instance: such a game was "launching" for five
    /// minutes and then "did not start", while it was played.
    #[test]
    fn minecraft_is_followed_by_its_java() {
        const JAVA: &str = if cfg!(windows) { "javaw.exe" } else { "java" };
        let java = |pid| ProcInfo { pid, name: JAVA.into(), image: Some(Path::new(p("C:\\Data\\PrismLauncher\\java\\bin")).join(JAVA)) };
        let before = Fake(Mutex::new(vec![java(5)]));
        let mut g = game("1", Some(p("C:\\Data\\PrismLauncher\\instances\\Fab")), None);
        g.source = hex_core::Source::Prism;
        let prism = Path::new(p("C:\\Prism\\prismlauncher.exe")).to_string_lossy().into_owned();
        let m = Matcher::for_game(&g, &exe_cmd(&prism)).with_java(&g, &before);
        let (t0, mut w) = (Instant::now(), Watch::default());
        assert!(!w.found(at(t0, 0), &m, &[java(5)], 1) && crate::quit::select_pids(&m, &[java(5)], 1).is_empty(), "somebody else's Java");
        assert!(!w.found(at(t0, 2), &m, &[java(6)], 1), "Prism tries out its Java");
        assert!(!w.found(at(t0, 4), &m, &[], 1) && !w.found(at(t0, 30), &m, &[java(7)], 1));
        assert!(w.found(at(t0, 50), &m, &[java(5), java(7)], 1));
        assert_eq!(crate::quit::select_pids(&m, &[java(5), java(7)], 1), [7]);
        // a second instance, or any other Java program, is not this one
        for procs in [vec![java(6)], vec![java(7)], vec![java(7), java(8)]] {
            m.settle_java(&procs);
        }
        let of = |m: &Matcher| crate::quit::select_pids(m, &[java(5), java(7), java(8)], 1);
        assert_eq!((of(&m), of(&m.clone())), (vec![7], vec![7]));
        m.settle_java(&[java(5)]);
        assert_eq!(of(&m), [7, 8], "both came at once: nobody can tell yet");
        // the Minecraft tile: the launcher counts, and the game after it when the launcher closes
        let mut g = game("minecraft", None, None);
        (g.id, g.source) = ("thirdparty:minecraft".into(), hex_core::Source::Thirdparty);
        let m = Matcher::for_game(&g, &exe_cmd(&prism)).with_java(&g, &before);
        let mut w = Watch::default();
        assert!(w.found(at(t0, 0), &m, &[proc(8, p("C:\\Prism\\prismlauncher.exe"))], 1));
        assert!(w.found(at(t0, 90), &m, &[java(5), java(9)], 1) && !w.found(at(t0, 99), &m, &[java(5)], 1));
        // another game knows nothing of Java
        let g = game("1", Some(p("C:\\Games\\Foo")), None);
        assert!(!Matcher::for_game(&g, &exe_cmd(&prism)).with_java(&g, &before).matches_dir_or_hint(&java(9)));
    }

    #[cfg(windows)]
    #[test]
    fn minecrafts_own_launcher_from_the_microsoft_store_is_followed_by_its_package() {
        let mut g = game("minecraft", None, None);
        (g.id, g.source) = ("thirdparty:minecraft".into(), hex_core::Source::Thirdparty);
        let cmd =
            LaunchCmd::Exe { exe: "explorer.exe".into(), args: vec!["shell:AppsFolder\\Microsoft.4297127D64EC6_8wekyb3d8bbwe!Minecraft".into()], cwd: None };
        let m = Matcher::for_game(&g, &cmd);
        assert!(m.can_track());
        assert!(m.matches(&proc(1, "C:\\Program Files\\WindowsApps\\Microsoft.4297127D64EC6_2.4.1.0_x64__8wekyb3d8bbwe\\Minecraft.exe")));
        assert!(!m.matches_dir_or_hint(&proc(2, "C:\\Windows\\explorer.exe")));
    }

    #[test]
    fn helpers_are_not_the_game_and_a_wrong_hint_does_not_lose_it() {
        let t0 = Instant::now();
        let dir = Path::new(p("C:\\Games\\Foo"));
        let of = |names: &[&str]| -> Vec<ProcInfo> {
            names.iter().enumerate().map(|(i, n)| ProcInfo { pid: 10 + i as u32, name: n.to_string(), image: Some(dir.join(n)) }).collect()
        };
        let side = of(&["gamelaunchhelper.exe", "EasyAntiCheat_EOS.exe", "Foo_BE.exe", "LeagueCrashHandler64.exe", "steam.exe"]);
        // no hint: whatever is no helper is the game, at once
        let (m, mut w) = (Matcher::new(Some(dir), None), Watch::default());
        assert!(!w.found(at(t0, 0), &m, &side, 1) && !w.found(at(t0, 100), &m, &side, 1));
        assert!(w.found(at(t0, 101), &m, &of(&["LeagueClient.exe", "LeagueCrashHandler64.exe"]), 1));
        // the hint names another exe than the one that runs
        let m = Matcher::new(Some(dir), Some("foo_dx12.exe"));
        let mut w = Watch::default();
        let other = of(&["foo.exe"]);
        assert!(!w.found(at(t0, 0), &m, &other, 1) && !w.found(at(t0, 19), &m, &other, 1));
        assert!(w.found(at(t0, 20), &m, &other, 1) && !w.found(at(t0, 22), &m, &[], 1));
        // the hinted game ran: what it leaves behind is not the game
        let mut w = Watch::default();
        assert!(!w.found(at(t0, 0), &m, &of(&["boot.exe"]), 1));
        assert!(w.found(at(t0, 5), &m, &of(&["boot.exe", "foo_dx12.exe"]), 1));
        assert!(!w.found(at(t0, 60), &m, &of(&["boot.exe"]), 1) && !w.found(at(t0, 600), &m, &of(&["boot.exe"]), 1));
    }

    fn at(t0: Instant, s: u64) -> Instant {
        t0 + Duration::from_secs(s)
    }

    #[test]
    fn tracker_session_lifecycle_with_handoff_grace() {
        let o = LaunchOptions { exit_grace: Duration::from_secs(8), min_session_secs: 5, start_timeout: Duration::from_secs(100), ..Default::default() };
        let t0 = Instant::now();
        let mut t = Tracker::new(o, t0);
        assert_eq!(t.tick(at(t0, 2), 1002, false), Tick::Idle);
        assert_eq!(t.tick(at(t0, 4), 1004, true), Tick::Started);
        assert_eq!(t.tick(at(t0, 6), 1006, true), Tick::Idle);
        // bootstrap exe vanished for 6 s, real exe appears: still one session
        assert_eq!(t.tick(at(t0, 8), 1008, false), Tick::Idle);
        assert_eq!(t.tick(at(t0, 12), 1012, false), Tick::Idle);
        assert_eq!(t.tick(at(t0, 14), 1014, true), Tick::Idle);
        assert_eq!(t.tick(at(t0, 60), 1060, true), Tick::Idle);
        assert_eq!(t.tick(at(t0, 62), 1062, false), Tick::Idle);
        // gone for >= 8 s after the last sighting at t=60: session = 60 - 4 (grace time not counted)
        assert_eq!(t.tick(at(t0, 68), 1068, false), Tick::Stopped(Some(Session { start: 1004, secs: 56 })));
        assert!(!t.is_running());
    }

    #[test]
    fn tracker_timeout_and_short_session() {
        let o = LaunchOptions { start_timeout: Duration::from_secs(10), exit_grace: Duration::from_secs(4), min_session_secs: 5, ..Default::default() };
        let t0 = Instant::now();
        let mut t = Tracker::new(o.clone(), t0);
        assert_eq!(t.tick(at(t0, 9), 0, false), Tick::Idle);
        assert_eq!(t.tick(at(t0, 10), 0, false), Tick::Stopped(None));
        let mut t = Tracker::new(o, t0);
        assert_eq!(t.tick(at(t0, 1), 11, true), Tick::Started);
        assert_eq!(t.tick(at(t0, 3), 13, true), Tick::Idle);
        assert_eq!(t.tick(at(t0, 8), 18, false), Tick::Stopped(None), "2 s session is discarded");
        // shutdown mid-game keeps the played part
        let mut t = Tracker::new(LaunchOptions { min_session_secs: 0, ..Default::default() }, t0);
        t.tick(at(t0, 1), 100, true);
        t.tick(at(t0, 31), 130, true);
        assert_eq!(t.abort(), Some(Session { start: 100, secs: 30 }));
        assert_eq!(t.abort(), None);
    }

    #[cfg(windows)]
    #[test]
    fn an_xbox_game_is_followed_by_its_folder_and_its_package_never_by_explorer() {
        let mut s = ScannedGame::new(Source::Xbox, "Contoso.Racer_8wekyb3d8bbwe", "Racer", true);
        s.install_dir = Some("D:\\XboxGames\\Racer\\Content".into());
        let cmd = LaunchCmd::exe("C:\\Windows\\explorer.exe", vec!["shell:AppsFolder\\Contoso.Racer_8wekyb3d8bbwe!Game".into()]);
        let at = |p: &str| ProcInfo { pid: 1, name: "x.exe".into(), image: Some(p.into()) };
        let (racer, other) = (
            "C:\\Program Files\\WindowsApps\\Contoso.Racer_2.1.0.0_x64__8wekyb3d8bbwe\\bin\\r.exe",
            "C:\\Program Files\\WindowsApps\\Contoso.RacerTool_1.0_x64__8wekyb3d8bbwe\\r.exe",
        );
        let m = Matcher::for_game(&Game::merge(s.clone(), &UserState::default()), &cmd);
        for (p, yes) in [("D:\\XboxGames\\Racer\\Content\\r.exe", true), (racer, true), (other, false), ("C:\\Windows\\explorer.exe", false)] {
            assert_eq!((m.matches(&at(p)), m.matches_dir(&at(p))), (yes, yes), "{p}");
        }
        s.install_dir = None;
        // the native id names the package as well as the command does
        for cmd in [cmd, LaunchCmd::Uri { uri: String::new() }] {
            let m = Matcher::for_game(&Game::merge(s.clone(), &UserState::default()), &cmd);
            assert!(m.can_track() && m.matches(&at(racer)) && !m.matches(&at(other)) && !m.matches_dir(&at("C:\\Windows\\explorer.exe")));
        }
    }

    #[test]
    fn sleep_is_not_play_time_and_a_night_starts_a_new_session() {
        let t0 = Instant::now();
        let mut t = Tracker::new(LaunchOptions::default(), t0);
        // on Unix the monotonic clock stands still during sleep
        let sleep = |s: u64| if MONOTONIC_SLEEPS { 0 } else { s };
        assert_eq!(t.tick(at(t0, 0), 1000, true), Tick::Started);
        assert_eq!(t.tick(at(t0, 50), 1050, true), Tick::Idle);
        // ten minutes of sleep: the same session goes on
        let m = 50 + sleep(600);
        assert_eq!(t.tick(at(t0, m), 1650, true), Tick::Idle);
        assert_eq!(t.tick(at(t0, m + 40), 1690, true), Tick::Idle);
        assert_eq!(t.open_session(), Some(Session { start: 1000, secs: 90 }));
        // eight hours: the evening is one session, the morning another
        let m = m + 40 + sleep(28_800);
        assert_eq!(t.tick(at(t0, m), 30_490, true), Tick::Split(Some(Session { start: 1000, secs: 90 })));
        assert_eq!(t.tick(at(t0, m + 30), 30_520, true), Tick::Idle);
        assert_eq!(t.abort(), Some(Session { start: 30_490, secs: 30 }));
        // the game did not survive the night
        let mut t = Tracker::new(LaunchOptions::default(), t0);
        t.tick(at(t0, 0), 1000, true);
        t.tick(at(t0, 20), 1020, true);
        assert_eq!(t.tick(at(t0, 20 + sleep(28_800)), 29_820, false), Tick::Stopped(Some(Session { start: 1000, secs: 20 })));
    }

    #[test]
    fn a_corrected_clock_moves_the_start_not_the_length() {
        let t0 = Instant::now();
        let mut t = Tracker::new(LaunchOptions::default(), t0);
        t.tick(at(t0, 0), 10_000, true);
        t.tick(at(t0, 30), 10_030, true);
        // set back by an hour
        t.tick(at(t0, 32), 6432, true);
        t.tick(at(t0, 60), 6460, true);
        assert_eq!(t.abort(), Some(Session { start: 6400, secs: 60 }));
    }

    #[test]
    fn a_night_with_the_lid_closed_adds_nothing_at_the_real_poll_rate() {
        let t0 = Instant::now();
        let mut t = Tracker::new(LaunchOptions::default(), t0);
        for s in (0..=600).step_by(2) {
            t.tick(at(t0, s), 1000 + s as i64, true);
        }
        // eight hours asleep with the game open, then an hour is played
        let (night, wake) = (8 * 3600, 1600 + 8 * 3600);
        let m = 600 + if MONOTONIC_SLEEPS { 0 } else { night };
        assert_eq!(t.tick(at(t0, m), wake, true), Tick::Split(Some(Session { start: 1000, secs: 600 })));
        for s in (2..=3600).step_by(2) {
            t.tick(at(t0, m + s), wake + s as i64, true);
        }
        assert_eq!(t.abort(), Some(Session { start: wake, secs: 3600 }));
    }

    // Service with a fake process list: nothing is executed.

    #[derive(Default)]
    struct Rec {
        hooks: Mutex<Vec<String>>,
        events: Mutex<Vec<String>>,
        sessions: Mutex<Vec<(String, Session)>>,
    }
    impl LaunchSink for Rec {
        fn before_start(&self, id: &str, followed: bool) {
            self.hooks.lock().unwrap().push(format!("before {id} {followed}, {} events", self.events.lock().unwrap().len()));
        }
        fn not_started(&self, id: &str) {
            self.hooks.lock().unwrap().push(format!("failed {id}"));
        }
        fn state(&self, e: GameStateEvent) {
            self.events.lock().unwrap().push(format!("{}:{:?}", e.id, e.state));
        }
        fn session(&self, id: &str, s: Session) {
            self.events.lock().unwrap().push("session".into());
            self.sessions.lock().unwrap().push((id.into(), s));
        }
    }

    struct Fake(Mutex<Vec<ProcInfo>>);
    impl ProcessSource for Fake {
        fn snapshot(&self) -> Vec<ProcInfo> {
            self.0.lock().unwrap().clone()
        }
    }

    /// Counts how often somebody looked.
    struct Seen(Mutex<(Vec<ProcInfo>, usize)>);
    impl ProcessSource for Seen {
        fn snapshot(&self) -> Vec<ProcInfo> {
            let mut s = self.0.lock().unwrap();
            s.1 += 1;
            s.0.clone()
        }
    }

    /// Only what never happens takes this long: on a PC that is out of breath all trackers together stood still for more than five seconds.
    const HANGS: Duration = Duration::from_secs(60);

    fn fast() -> LaunchOptions {
        LaunchOptions {
            dry_run: true,
            poll: Duration::from_millis(10),
            start_timeout: HANGS,
            after_prelauncher: Duration::from_millis(80),
            exit_grace: Duration::from_millis(60),
            min_session_secs: 0,
            untracked_stop_after: Duration::from_millis(50),
            checkpoint: Duration::from_millis(10),
        }
    }

    fn wait_for(f: impl Fn() -> bool) {
        let end = Instant::now() + HANGS;
        while !f() {
            assert!(Instant::now() < end, "timed out");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn service_full_cycle_in_dry_run() {
        let rec = Arc::new(Rec::default());
        let procs = Arc::new(Fake(Mutex::new(vec![proc(10, p("C:\\Windows\\explorer.exe"))])));
        let svc = LaunchService::with_options(rec.clone(), fast(), procs.clone());
        let g = game("1", Some(p("C:\\Games\\Foo")), Some("foo.exe"));
        // a command that would fail if it were really executed
        let cmd = LaunchCmd::exe(p("C:\\definitely\\not\\here.exe"), vec![]);
        svc.play(&g, &cmd).unwrap();
        assert!(svc.is_active("steam:1"));
        assert!(matches!(svc.play(&g, &cmd), Err(LaunchError::AlreadyRunning(_))));

        procs.0.lock().unwrap().push(proc(11, p("C:\\Games\\Foo\\foo.exe")));
        wait_for(|| rec.events.lock().unwrap().iter().any(|e| e.ends_with("Running")));
        std::thread::sleep(Duration::from_millis(30));
        procs.0.lock().unwrap().retain(|p| p.pid != 11);
        wait_for(|| !svc.is_active("steam:1"));
        wait_for(|| rec.events.lock().unwrap().iter().any(|e| e.ends_with("Stopped")));

        assert_eq!(*rec.events.lock().unwrap(), ["steam:1:Launching", "steam:1:Running", "session", "steam:1:Stopped"]);
        let s = rec.sessions.lock().unwrap();
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].0, "steam:1");
        drop(s);
        // can be played again afterwards
        svc.play(&g, &cmd).unwrap();
    }

    /// The end of a run is told slowly (a session is written to the disk); somebody presses Play meanwhile.
    #[test]
    fn a_game_started_again_at_once_does_not_get_the_end_of_the_last_run() {
        #[derive(Default)]
        struct Slow(Mutex<Vec<String>>);
        impl LaunchSink for Slow {
            fn before_start(&self, _: &str, _: bool) {
                self.0.lock().unwrap().push("before".into());
            }
            fn state(&self, e: GameStateEvent) {
                self.0.lock().unwrap().push(format!("{:?}", e.state));
            }
            fn session(&self, _: &str, _: Session) {
                std::thread::sleep(Duration::from_millis(150));
                self.0.lock().unwrap().push("session".into());
            }
        }
        let rec = Arc::new(Slow::default());
        let foo = || proc(11, p("C:\\Games\\Foo\\foo.exe"));
        let procs = Arc::new(Fake(Mutex::new(vec![foo()])));
        let svc = LaunchService::with_options(rec.clone(), fast(), procs.clone());
        let g = game("1", Some(p("C:\\Games\\Foo")), Some("foo.exe"));
        let cmd = LaunchCmd::exe(p("C:\\x.exe"), vec![]);
        svc.play(&g, &cmd).unwrap();
        wait_for(|| rec.0.lock().unwrap().iter().any(|e| e == "Running"));
        procs.0.lock().unwrap().clear();
        wait_for(|| !svc.is_active("steam:1"));
        assert!(!svc.any_active(), "over, although not everybody knows yet");
        svc.play(&g, &cmd).unwrap();
        assert!(svc.is_active("steam:1"));
        assert_eq!(*rec.0.lock().unwrap(), ["before", "Launching", "Running", "session", "Stopped", "before", "Launching"]);
    }

    /// A tracker as slow as the real one: only a question makes it look sooner.
    fn slow() -> LaunchOptions {
        LaunchOptions { poll: Duration::from_millis(400), exit_grace: Duration::from_secs(900), ..fast() }
    }

    fn running(opts: LaunchOptions) -> (Arc<Rec>, Arc<Fake>, LaunchService, Game, LaunchCmd) {
        let rec = Arc::new(Rec::default());
        let procs = Arc::new(Fake(Mutex::new(vec![proc(11, p("C:\\Games\\Foo\\foo.exe"))])));
        let svc = LaunchService::with_options(rec.clone(), opts, procs.clone());
        let g = game("1", Some(p("C:\\Games\\Foo")), Some("foo.exe"));
        let cmd = LaunchCmd::exe(p("C:\\x.exe"), vec![]);
        svc.play(&g, &cmd).unwrap();
        wait_for(|| rec.events.lock().unwrap().iter().any(|e| e.ends_with("Running")));
        (rec, procs, svc, g, cmd)
    }

    #[test]
    fn play_pressed_again_ends_a_run_whose_game_is_gone() {
        let (rec, procs, svc, g, cmd) = running(slow());
        procs.0.lock().unwrap().clear();
        let t0 = Instant::now();
        assert!(svc.end_now("steam:1"));
        assert!(t0.elapsed() < HANGS, "one look, not the grace: {:?}", t0.elapsed());
        // everything is told, once, before the next start
        assert_eq!(*rec.events.lock().unwrap(), ["steam:1:Launching", "steam:1:Running", "session", "steam:1:Stopped"]);
        assert!(svc.end_now("steam:1"), "over already");
        svc.play(&g, &cmd).unwrap();
        // the next one has not shown up: a press does not end what a store still brings
        assert!(!svc.end_now("steam:1") && svc.is_active("steam:1"));
        assert_eq!(rec.sessions.lock().unwrap().len(), 1);
        assert_eq!(rec.events.lock().unwrap().len(), 5);
    }

    /// The tracker sleeps from one look to the next, however long that is, and still hears everybody who cannot wait.
    #[test]
    fn a_sleeping_tracker_hears_a_question_the_end_of_hex_and_that_it_is_not_wanted() {
        let sleepy = || LaunchOptions { poll: Duration::from_secs(600), exit_grace: Duration::from_secs(900), ..fast() };
        let quick = |t: Instant| assert!(t.elapsed() < HANGS * 2, "it slept on: {:?}", t.elapsed());
        let (rec, procs, svc, ..) = running(sleepy());
        let t = Instant::now();
        assert!(!svc.end_now("steam:1"), "it runs");
        procs.0.lock().unwrap().clear();
        assert!(svc.end_now("steam:1"));
        quick(t);
        assert_eq!(rec.sessions.lock().unwrap().len(), 1);
        let (rec, _, svc, ..) = running(sleepy());
        let t = Instant::now();
        assert!(svc.shutdown_and_wait(HANGS));
        quick(t);
        assert_eq!(rec.sessions.lock().unwrap().len(), 1);
        let (_, _, svc, ..) = running(sleepy());
        assert!(svc.adopt("epic:9", Matcher::new(Some(Path::new(p("C:\\Games\\Foo"))), None)));
        let t = Instant::now();
        svc.release_outside();
        wait_for(|| !svc.is_active("epic:9"));
        quick(t);
        assert!(svc.is_active("steam:1"), "the other one is followed on");
    }

    #[test]
    fn play_pressed_again_ends_nothing_while_something_of_the_game_runs() {
        let (rec, procs, svc, ..) = running(slow());
        assert!(!svc.end_now("steam:1"), "it runs");
        // an updater or an anti-cheat of the folder may be about to start it again
        for left in [p("C:\\Games\\Foo\\updater.exe"), p("C:\\Games\\Foo\\EasyAntiCheat_EOS.exe"), p("C:\\Games\\Foo\\REDprelauncher.exe")] {
            *procs.0.lock().unwrap() = vec![proc(12, left)];
            assert!(!svc.end_now("steam:1"), "{left}");
        }
        // it came back by itself: still the same session
        *procs.0.lock().unwrap() = vec![proc(13, p("C:\\Games\\Foo\\foo.exe"))];
        assert!(!svc.end_now("steam:1"));
        assert_eq!(*rec.events.lock().unwrap(), ["steam:1:Launching", "steam:1:Running"]);
        // only its crash box is left
        *procs.0.lock().unwrap() = vec![proc(14, p("C:\\Games\\Foo\\CrashReportClient.exe"))];
        assert!(svc.end_now("steam:1"));
    }

    /// "Try again" and "Stop waiting" of a start whose game never came. A tracker of its own waits five minutes for it.
    #[test]
    fn a_start_that_was_given_up_makes_room_for_the_next_one() {
        let rec = Arc::new(Rec::default());
        let pre = proc(12, p("C:\\Games\\Foo\\REDprelauncher.exe"));
        let procs = Arc::new(Fake(Mutex::new(vec![])));
        let svc = LaunchService::with_options(rec.clone(), LaunchOptions { start_timeout: Duration::from_secs(900), ..slow() }, procs.clone());
        let g = game("1", Some(p("C:\\Games\\Foo")), Some("foo.exe"));
        let cmd = LaunchCmd::exe(p("C:\\x.exe"), vec![]);
        svc.play(&g, &cmd).unwrap();
        let first = svc.waited_for("steam:1");
        assert!(first.is_some());
        assert!(!svc.end_now("steam:1"), "still waited for");
        svc.give_up("steam:1");
        assert_eq!(svc.waited_for("steam:1"), None, "nobody asks the client again for it");
        assert!(svc.is_active("steam:1"), "but the store may still bring it");
        // its pre-launcher waits for the user: that one is not started a second time, and the user waits for it again
        procs.0.lock().unwrap().push(pre);
        assert!(!svc.end_now("steam:1"));
        assert!(matches!(svc.play(&g, &cmd), Err(LaunchError::AlreadyRunning(_))));
        assert_eq!(svc.waited_for("steam:1"), first);
        procs.0.lock().unwrap().clear();
        svc.give_up("steam:1");
        let t0 = Instant::now();
        assert!(svc.end_now("steam:1"));
        assert!(t0.elapsed() < HANGS, "{:?}", t0.elapsed());
        svc.play(&g, &cmd).unwrap();
        assert!(svc.waited_for("steam:1") > first, "whoever repeated the first start can tell");
        assert_eq!(*rec.events.lock().unwrap(), ["steam:1:Launching", "steam:1:Stopped", "steam:1:Launching"]);
        assert!(rec.sessions.lock().unwrap().is_empty());
    }

    #[test]
    fn a_start_that_was_given_up_and_still_comes_is_followed_and_not_ended() {
        let rec = Arc::new(Rec::default());
        let procs = Arc::new(Fake(Mutex::new(vec![])));
        let svc = LaunchService::with_options(rec.clone(), fast(), procs.clone());
        svc.play(&game("1", Some(p("C:\\Games\\Foo")), Some("foo.exe")), &LaunchCmd::exe(p("C:\\x.exe"), vec![])).unwrap();
        svc.give_up("steam:1");
        *procs.0.lock().unwrap() = vec![proc(11, p("C:\\Games\\Foo\\foo.exe"))];
        assert!(!svc.end_now("steam:1"), "it came");
        wait_for(|| rec.events.lock().unwrap().iter().any(|e| e.ends_with("Running")));
        assert_eq!(svc.game_pids("steam:1"), [11]);
        // a link nobody can follow is over at once
        let none = game("2", None, None);
        let svc = LaunchService::with_options(rec, LaunchOptions { untracked_stop_after: Duration::from_secs(15), ..fast() }, procs);
        svc.play(&none, &LaunchCmd::Uri { uri: "steam://run/2".into() }).unwrap();
        svc.give_up("steam:2");
        assert!(svc.end_now("steam:2"));
    }

    /// The launch screen asks from a list of its own, which may be a moment old: the play time does not follow it.
    #[test]
    fn a_game_that_ends_between_two_looks_is_counted_once_whatever_an_older_list_says() {
        let (rec, procs, svc, ..) = running(slow());
        let old = vec![proc(11, p("C:\\Games\\Foo\\foo.exe")), proc(12, p("C:\\Games\\Foo\\REDprelauncher.exe")), proc(13, p("C:\\Other\\bar.exe"))];
        *procs.0.lock().unwrap() = old.clone();
        assert_eq!(svc.pids_in("steam:1", &old), (svc.game_pids("steam:1"), svc.prelauncher_pids("steam:1")));
        assert_eq!(svc.pids_in("steam:1", &old).1, [12]);
        procs.0.lock().unwrap().clear();
        assert!(svc.pids_in("steam:1", &old).0.contains(&11), "the run is not over yet");
        assert!(svc.end_now("steam:1"));
        assert!(svc.pids_in("steam:1", &old).0.is_empty(), "over is over");
        assert_eq!(rec.sessions.lock().unwrap().len(), 1);
        assert_eq!(svc.pids_in("steam:9", &old), Default::default());
    }

    #[test]
    fn a_game_that_swaps_its_process_plays_on_when_nobody_asks() {
        let rec = Arc::new(Rec::default());
        let procs = Arc::new(Seen(Mutex::new((vec![proc(11, p("C:\\Games\\Foo\\foo.exe"))], 0))));
        let long = Duration::from_secs(900);
        let svc = LaunchService::with_options(rec.clone(), LaunchOptions { exit_grace: long, untracked_stop_after: long, ..fast() }, procs.clone());
        svc.play(&game("1", Some(p("C:\\Games\\Foo")), Some("foo.exe")), &LaunchCmd::exe(p("C:\\x.exe"), vec![])).unwrap();
        wait_for(|| rec.events.lock().unwrap().iter().any(|e| e.ends_with("Running")));
        // the tracker has looked at both lists and drawn its conclusions
        for list in [vec![], vec![proc(12, p("C:\\Games\\Foo\\foo.exe"))]] {
            let from = {
                let mut s = procs.0.lock().unwrap();
                s.0 = list;
                s.1
            };
            wait_for(|| procs.0.lock().unwrap().1 >= from + 2);
        }
        assert!(svc.is_active("steam:1"));
        assert_eq!(svc.game_pids("steam:1"), [12]);
        assert_eq!(rec.events.lock().unwrap().len(), 2);
        // a link without a folder: nobody can tell, so nothing ends
        let g = game("2", None, None);
        svc.play(&g, &LaunchCmd::Uri { uri: "steam://run/2".into() }).unwrap();
        assert!(!svc.end_now("steam:2") && svc.is_active("steam:2"));
    }

    /// Moonlight stands for the game of the other PC; one that was open before is nobody's game, and only one PC counts.
    #[test]
    fn a_game_of_another_pc_runs_as_long_as_its_window() {
        for count in [true, false] {
            let rec = Arc::new(Rec::default());
            let moon = p("C:\\Program Files\\Moonlight Game Streaming\\Moonlight.exe");
            let procs = Arc::new(Fake(Mutex::new(vec![proc(5, moon)])));
            let svc = LaunchService::with_options(rec.clone(), fast(), procs.clone());
            let through = Through { dir: Path::new(moon).parent().unwrap().into(), exe: "Moonlight.exe".into(), count };
            svc.play_through("steam:1", &LaunchCmd::exe(moon, vec!["stream".into()]), &through).unwrap();
            assert!(svc.is_away("steam:1") && svc.is_active("steam:1"));
            std::thread::sleep(Duration::from_millis(40));
            assert!(svc.game_pids("steam:1").is_empty(), "the window that was open before");
            assert!(!rec.events.lock().unwrap().iter().any(|e| e.ends_with("Running")));
            procs.0.lock().unwrap().push(proc(11, moon));
            wait_for(|| rec.events.lock().unwrap().iter().any(|e| e.ends_with("Running")));
            assert_eq!(svc.game_pids("steam:1"), [11]);
            procs.0.lock().unwrap().retain(|p| p.pid != 11);
            wait_for(|| rec.events.lock().unwrap().iter().any(|e| e.ends_with("Stopped")));
            assert_eq!(rec.sessions.lock().unwrap().len(), usize::from(count));
            svc.play(&game("1", Some(p("C:\\Games\\Foo")), None), &LaunchCmd::exe(p("C:\\x.exe"), vec![])).unwrap();
            assert!(!svc.is_away("steam:1"), "played here again");
        }
    }

    const RED: &str = "C:\\Users\\x\\AppData\\Local\\Programs\\CD Projekt Red\\REDlauncher\\REDlauncher.exe";

    /// Steam starts REDprelauncher.exe of the game folder, that opens REDlauncher (its own folder) and ends; the user reads, presses
    /// Play, and Cyberpunk2077.exe starts. Only that is the game.
    #[test]
    fn redlauncher_next_to_a_steam_copy_is_neither_lost_nor_counted() {
        let rec = Arc::new(Rec::default());
        let procs = Arc::new(Seen(Mutex::new((vec![], 0))));
        let svc = LaunchService::with_options(rec.clone(), fast(), procs.clone());
        // however busy the PC is: the watch has looked at this list and drawn its conclusions, which is so once it looks again
        let set = |v: Vec<ProcInfo>| {
            let from = {
                let mut s = procs.0.lock().unwrap();
                s.0 = v;
                s.1
            };
            wait_for(|| procs.0.lock().unwrap().1 >= from + 2 || svc.active().is_empty());
        };
        // what must not happen gets well over exit_grace and after_prelauncher to happen
        let linger = || std::thread::sleep(Duration::from_millis(200));
        let dir = p("D:\\SteamLibrary\\steamapps\\common\\Cyberpunk 2077");
        let pre = || proc(20, p("D:\\SteamLibrary\\steamapps\\common\\Cyberpunk 2077\\REDprelauncher.exe"));
        let exe = || proc(22, p("D:\\SteamLibrary\\steamapps\\common\\Cyberpunk 2077\\bin\\x64\\Cyberpunk2077.exe"));
        let g = game("1091500", Some(dir), None);
        svc.play(&g, &LaunchCmd::uri("steam://rungameid/1091500")).unwrap();
        set(vec![pre()]);
        linger();
        assert_eq!(svc.prelauncher_pids(&g.id), [20]);
        set(vec![proc(21, p(RED))]);
        linger();
        assert_eq!(svc.prelauncher_pids(&g.id), [21], "outside the game folder, still seen");
        assert_eq!(*rec.events.lock().unwrap(), ["steam:1091500:Launching"], "a pre-launcher is not the game, and the launch is not over");
        set(vec![proc(21, p(RED)), exe()]);
        assert!(rec.events.lock().unwrap().last().unwrap().ends_with("Running"));
        // the game ends, REDlauncher stays open in the tray
        set(vec![proc(21, p(RED))]);
        wait_for(|| !svc.is_active(&g.id));
        assert_eq!(rec.sessions.lock().unwrap().len(), 1);

        // the next start: REDlauncher is still open from before, the one of the game folder hands over to it
        svc.play(&g, &LaunchCmd::uri("steam://rungameid/1091500")).unwrap();
        assert!(svc.prelauncher_pids(&g.id).is_empty(), "it may be open for another game");
        set(vec![proc(21, p(RED)), pre()]);
        set(vec![proc(21, p(RED))]);
        linger();
        assert_eq!(svc.prelauncher_pids(&g.id), [21]);
        // closed without playing: over soon, and nothing was played
        set(vec![]);
        wait_for(|| !svc.is_active(&g.id));
        assert_eq!(rec.sessions.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_pre_launcher_left_open_does_not_hold_a_launch_for_ever() {
        let t0 = Instant::now();
        let mut t = Tracker::new(LaunchOptions::default(), t0);
        for s in (0..7200).step_by(30) {
            t.wait_for_user(at(t0, s));
            assert_eq!(t.tick(at(t0, s), 1000 + s as i64, false), Tick::Idle, "{s}");
        }
        // steps shorter than what counts as a sleeping PC
        let ends = (7200..7300).step_by(10).find(|&s| {
            t.wait_for_user(at(t0, s));
            t.tick(at(t0, s), 1000 + s as i64, false) == Tick::Stopped(None)
        });
        assert!(ends.is_some());
    }

    /// What GOG and Epic name as "the program" is often a starter; the folder is what tells the game.
    #[test]
    fn epic_and_gog_games_are_known_by_their_folder_not_by_the_starter() {
        let of = |source, dir: &'static str, hint: &str| {
            let mut s = ScannedGame::new(source, "1", "T", true);
            (s.install_dir, s.exe_hint) = (Some(dir.into()), Some(hint.into()));
            Matcher::for_game(&Game::merge(s, &UserState::default()), &LaunchCmd::uri("com.epicgames.launcher://apps/x"))
        };
        let m = of(Source::Gog, p("D:\\GOG Games\\The Witcher 3"), p("REDprelauncher.exe"));
        assert!(m.matches(&proc(1, p("D:\\GOG Games\\The Witcher 3\\bin\\x64_dx12\\witcher3.exe"))));
        let m = of(Source::Epic, p("D:\\Epic Games\\FallGuys"), "RunFallGuys.exe");
        assert!(m.matches(&proc(1, p("D:\\Epic Games\\FallGuys\\FallGuys_client_game.exe"))));
        if cfg!(windows) {
            let m = of(Source::Gog, "D:\\Cyberpunk 2077", "REDprelauncher.exe");
            let exe = proc(1, "D:\\Cyberpunk 2077\\bin\\x64\\Cyberpunk2077.exe");
            assert!(m.matches(&exe) && m.matches_dir(&exe), "right below the drive");
            let m = of(Source::Gog, "D:\\Games", "a.exe");
            let other = proc(1, "D:\\Games\\b.exe");
            assert!(!m.matches(&other) && !m.matches_dir(&other), "a folder of many games");
        }
    }

    #[test]
    fn a_game_another_client_runs_from_its_own_folder_is_followed() {
        let mut s = ScannedGame::new(Source::Epic, "Sheep", "T", false);
        s.install_dir = None;
        let g = Game::merge(s, &UserState::default());
        let m = Matcher::for_game(&g, &LaunchCmd::uri("com.epicgames.launcher://apps/Sheep"))
            .with_others(&[p("C:\\Program Files\\EA Games\\Sheep").into(), "/".into()]);
        assert!(m.can_track() && m.matches(&proc(1, p("C:\\Program Files\\EA Games\\Sheep\\sheep.exe"))));
        assert!(!m.matches(&proc(1, p("C:\\Program Files\\EA Games\\Other\\x.exe"))));
    }

    #[test]
    fn untracked_uri_stops_without_session_and_bad_commands_rejected() {
        let rec = Arc::new(Rec::default());
        let svc = LaunchService::with_options(rec.clone(), fast(), Arc::new(Fake(Mutex::new(vec![]))));
        let g = game("2", None, None);
        svc.play(&g, &LaunchCmd::uri("steam://rungameid/2")).unwrap();
        wait_for(|| !svc.is_active("steam:2"));
        wait_for(|| rec.events.lock().unwrap().len() == 2);
        assert_eq!(*rec.events.lock().unwrap(), ["steam:2:Launching", "steam:2:Stopped"]);
        assert_eq!(*rec.hooks.lock().unwrap(), ["before steam:2 false, 0 events"], "nobody will see it end");

        for bad in ["calc.exe", "file:///C:/Windows/system32/calc.exe", "steam://", "://x", "steam://a\nb"] {
            assert!(svc.run_untracked(&LaunchCmd::uri(bad)).is_err(), "{bad}");
        }
        assert!(svc.run_untracked(&LaunchCmd::exe(" ", vec![])).is_err());
        assert!(svc.run_untracked(&LaunchCmd::uri("epic://launcher")).is_ok(), "dry run accepts valid URIs");
        assert!(!svc.is_active("steam:2"));
    }

    #[test]
    fn failed_start_does_not_leave_game_active() {
        let rec = Arc::new(Rec::default());
        let opts = LaunchOptions { dry_run: false, ..fast() };
        let svc = LaunchService::with_options(rec.clone(), opts, Arc::new(Fake(Mutex::new(vec![]))));
        let g = game("3", Some(p("C:\\Games\\Nope")), None);
        let r = svc.play(&g, &LaunchCmd::exe(p("C:\\hex-test-no-such-dir\\no-such.exe"), vec![]));
        assert!(matches!(r, Err(LaunchError::Start(_))));
        assert!(!svc.is_active("steam:3"));
        assert!(rec.events.lock().unwrap().is_empty());
        assert_eq!(*rec.hooks.lock().unwrap(), ["before steam:3 true, 0 events", "failed steam:3"]);
    }

    #[test]
    fn a_game_of_an_earlier_run_is_found() {
        let procs = Arc::new(Fake(Mutex::new(vec![proc(11, p("C:\\Games\\Foo\\foo.exe"))])));
        let svc = LaunchService::with_options(Arc::new(Rec::default()), fast(), procs);
        let uri = LaunchCmd::uri("steam://rungameid/1");
        assert!(svc.seen_running(&game("1", Some(p("C:\\Games\\Foo")), None), &uri));
        assert!(!svc.seen_running(&game("1", Some(p("C:\\Games\\Bar")), None), &uri));
        assert!(!svc.seen_running(&game("1", None, None), &uri));
        assert!(!LaunchService::can_follow(&game("1", None, None), &uri));
    }

    #[test]
    fn dropping_the_service_closes_a_running_session() {
        let rec = Arc::new(Rec::default());
        let procs = Arc::new(Fake(Mutex::new(vec![proc(11, p("C:\\Games\\Foo\\foo.exe"))])));
        let svc = LaunchService::with_options(rec.clone(), fast(), procs);
        svc.play(&game("1", Some(p("C:\\Games\\Foo")), None), &LaunchCmd::uri("steam://rungameid/1")).unwrap();
        wait_for(|| rec.events.lock().unwrap().iter().any(|e| e.ends_with("Running")));
        drop(svc);
        wait_for(|| rec.events.lock().unwrap().iter().any(|e| e.ends_with("Stopped")));
        assert_eq!(rec.sessions.lock().unwrap().len(), 1);
    }

    #[test]
    fn shutdown_and_wait_records_the_session_before_returning() {
        let rec = Arc::new(Rec::default());
        let procs = Arc::new(Fake(Mutex::new(vec![proc(11, p("C:\\Games\\Foo\\foo.exe"))])));
        let svc = LaunchService::with_options(rec.clone(), fast(), procs);
        svc.play(&game("1", Some(p("C:\\Games\\Foo")), None), &LaunchCmd::uri("steam://rungameid/1")).unwrap();
        wait_for(|| rec.events.lock().unwrap().iter().any(|e| e.ends_with("Running")));
        assert!(svc.shutdown_and_wait(HANGS));
        // no waiting here: everything is already recorded
        assert_eq!(rec.sessions.lock().unwrap().len(), 1);
        assert!(rec.events.lock().unwrap().last().unwrap().ends_with("Stopped"));
        assert!(!svc.any_active());
        assert!(matches!(svc.play(&game("2", None, None), &LaunchCmd::uri("steam://rungameid/2")), Err(LaunchError::Start(_))));
        assert!(svc.shutdown_and_wait(Duration::from_millis(10)), "second call is harmless");
        svc.resume();
        svc.play(&game("2", None, None), &LaunchCmd::uri("steam://rungameid/2")).unwrap();
    }

    #[test]
    fn store_sink_records_session_and_notifies() {
        use crate::{Paths, Store};
        let d = std::env::temp_dir().join(format!("hex-test-sink-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let store: SharedStore = Arc::new(Mutex::new(Store::open(Paths::new(&d)).unwrap()));
        store
            .lock()
            .unwrap()
            .apply_scan(vec![hex_sources::ScanReport {
                source: Source::Steam,
                info: Default::default(),
                result: Ok(vec![ScannedGame::new(Source::Steam, "1", "T", true)]),
            }])
            .unwrap();
        let seen = Arc::new(Mutex::new(Vec::<u64>::new()));
        let seen2 = seen.clone();
        let sink = StoreSink::new(store.clone(), |_| {}, move |p| seen2.lock().unwrap().push(p.games[0].playtime_secs));
        sink.session("steam:1", Session { start: 1, secs: 90 });
        sink.session("custom:404", Session { start: 1, secs: 90 });
        assert_eq!(*seen.lock().unwrap(), vec![90]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn service_is_send_sync() {
        fn ss<T: Send + Sync>() {}
        ss::<LaunchService>();
    }
}
