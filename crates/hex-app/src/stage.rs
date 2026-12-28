//! Console-style launch: while a game starts, the launcher's own window covers the screen (full screen, topmost for that
//! moment only) and shows the game's art, so no store window (Steam's "launching" box, the Epic or Riot client) is seen.
//! As soon as a window of the game takes the foreground, the launcher steps down to right below it. It is never hidden or
//! minimised, so when the game closes Windows activates the launcher (the next window in the z-order) and neither the
//! desktop nor a store window shows. The page then plays its return animation. Only its page stops drawing behind the game and gives its
//! memory back (`PageRest`, `background.rs`).
//!
//! Anti-cheat safety: only OUR window is moved (topmost, z-order, full screen). Other windows are only looked at
//! (`GetForegroundWindow`, `GetWindowThreadProcessId`, `GetWindowRect`). Processes come from the launch service's snapshot
//! (no handles) and Steam's state from `HKCU\Software\Valve\Steam\RunningAppID`. Nothing touches a game process. During the
//! launch only, a window of the game may be given the foreground (a pre-launcher, the game's window) and a minimised game
//! window restored (`ShowWindowAsync(SW_RESTORE)`, twice at most). These are window messages, no process handle.
//!
//! Pre-launchers (Fallout 4, Skyrim, The Witcher 3, Cyberpunk 2077, Baldur's Gate 3, ...) want the user to press their own
//! Play. Their window is put above the launch screen, which waits right below it as a backdrop until it closes.
//!
//! Stores may ask something before the game starts: an agreement, which version to run, a cloud save conflict, a missing component
//! ([`crate::prompts`]). That window goes above the launch screen in the same way, brought forward once if the store left it
//! behind. It is a window of the store's own client or of an installer the client started, known by path and parent process; what
//! Steam asks is read from its log. Nothing is read, clicked or typed there. While the system asks for administrator rights the launch
//! screen is not topmost and nothing is raised.
//!
//! Events to the page (`stage`) are `{id, phase}` with phase:
//! - `game`: the game is in front, the art stays behind it
//! - `back`: the game is gone or the user came back (also when the launch is given up)
//! - `cover`: covering again
//! - `launcher`: a window that wants the user is above the screen (reason: `game` a pre-launcher, `steam` the launch arguments,
//!   `store` a store window that stays, or a `prompts` kind such as `agreement` or `admin`), or it closed (`gone`)
//! - `wake`: the client of a store is being started in the tray first (reason: which one, or empty when that is over)
//! - `late`: GOG Galaxy was asked for the game and has not started it: the user is asked (`gogstart.rs`)
//! - `front`: the page must not start its return yet: the game's minimised window is being restored, or the display is given back
//!
//! The page calls `stage_end` when its return animation is done or when the user leaves the launch screen.

use crate::commands::CmdResult;
use crate::prompts::watch::Kind;
use crate::prompts::LaunchEyes;
use crate::state::AppState;
use hex_core::Source;
use hex_platform::clientwin::ClientProc;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

pub const EVENT_STAGE: &str = "stage";

/// Generation of the current stage. Every begin and end bumps it, so an old watcher stops by itself.
static GEN: AtomicU64 = AtomicU64::new(0);
/// The launch screen is on screen (covering, or coming back). The launcher must not go into background mode then, since
/// low priority and EcoQoS would make the animation stutter.
static SHOWING: AtomicBool = AtomicBool::new(false);
/// The window was not full screen before the stage: put back when the stage ends.
static WAS_WINDOWED: Mutex<bool> = Mutex::new(false);
/// The game window that took the foreground and has not been handed the screen yet (0 = none or done). Set by the watcher,
/// taken once by whoever steps down first: the page after its fade to black (`stage_handoff`) or the watcher's fallback.
static PENDING_GAME: AtomicIsize = AtomicIsize::new(0);
/// The window above the launch screen now, for `stage_show` (0: none, -1: the system's permission prompt).
static ABOVE: AtomicIsize = AtomicIsize::new(0);
/// The page that opened this launch screen is gone (`webcrash.rs`): the next one knows nothing of it and will not end it.
static LOST: AtomicBool = AtomicBool::new(false);
/// How long the watcher waits for the page's fade to black before it steps down by itself.
const HANDOFF_FALLBACK: Duration = Duration::from_millis(900);
/// The game's window is up behind a store window that keeps the foreground this long: hand over below the game anyway.
const BEHIND_STORE: Duration = Duration::from_secs(3);
/// The same with only our own launch screen in front of it: nobody else wants the screen.
const BEHIND_OURS: Duration = Duration::from_secs(1);
/// So long another program has the foreground before the page behind the game stops drawing.
const PAGE_REST: Duration = Duration::from_secs(1);
/// A pause of the watcher beside the game while something may still move, and the bell that ends it.
const PLAY_LOOK: Duration = Duration::from_millis(150);
/// The same for the hours after that: the game's window is there, and our own tells when it comes to the front. Only the end of a game over
/// another program's window waits for this.
const PLAY_REST: Duration = Duration::from_millis(500);
/// After the bell: Windows also gives us the focus for a moment between two windows of a game that starts.
const SETTLE: Duration = Duration::from_millis(60);
/// And after the window itself has told: it does so while the game plays too, where one that makes its window anew (another resolution) must not
/// count as the user's return.
const SETTLE_WINDOW: Duration = PLAY_LOOK;
/// How long to settle, if it rang.
static CAME: (Mutex<Option<Duration>>, std::sync::Condvar) = (Mutex::new(None), std::sync::Condvar::new());
/// What the display may take of the black before the return: so long for the last process of the game, so long in all.
const LAST_PROCESS: Duration = Duration::from_millis(700);
const DISPLAY_BACK: Duration = Duration::from_millis(1500);
/// So long a game may take to start itself again: a little more than the launch service waits before it tells the end.
const RESTART: Duration = Duration::from_secs(12);

/// How many launch screens there were: a new one tells that another game starts.
static BEGUN: AtomicU64 = AtomicU64::new(0);

pub fn begun() -> u64 {
    BEGUN.load(Ordering::SeqCst)
}

/// Our window got the focus: the watcher beside a game looks at once.
pub fn came_forward() {
    came(SETTLE);
}

/// The same as the window tells it, perhaps in passing.
pub fn window_came_forward() {
    came(SETTLE_WINDOW);
}

fn came(settle: Duration) {
    CAME.0.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert(settle);
    CAME.1.notify_all();
}

/// What rang before the hand-off (the launch screen itself coming to the front) says nothing about the game.
fn forget_bell() {
    *CAME.0.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// `settled`: the last look saw the game's window and another program than Hex in front, `since` the hand-off. In the first minute a
/// store's window may have to make way (`Front`), a minimised game be restored, a splash be followed by the game.
fn play_look(settled: bool, since: Duration, told: bool) -> Duration {
    if settled && told && since > FRONT_PERIOD {
        PLAY_REST
    } else {
        PLAY_LOOK
    }
}

fn play_pause(d: Duration) {
    let g = CAME.0.lock().unwrap_or_else(|e| e.into_inner());
    let (mut g, _) = CAME.1.wait_timeout_while(g, d, |came| came.is_none()).unwrap_or_else(|e| e.into_inner());
    let came = g.take();
    drop(g);
    if let Some(settle) = came {
        std::thread::sleep(settle);
    }
}

/// Our window for [`own_window`]; 0 where the system does not tell.
pub(crate) fn own_handle(w: &tauri::WebviewWindow) -> isize {
    win::hwnd(w)
}

/// Whether our window is on the screen and in front, and whether it is minimised. Any thread, asks only the system.
pub(crate) fn own_window(w: isize) -> (bool, bool) {
    (win::is_foreground(w) && win::shown(w), win::iconic(w))
}

pub fn is_showing() -> bool {
    SHOWING.load(Ordering::SeqCst)
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct StageEvent {
    id: String,
    phase: &'static str,
    /// For `back`: `exit` (the game closed), `focus` (the user switched to the launcher), `stopped` (the launch ended without a
    /// game window), `timeout` / `foreign` (given up: a store window needs the user, or nothing came).
    reason: &'static str,
    /// Whose window it is, when that is not the game's own store: EA's client for a game of Steam.
    #[serde(skip_serializing_if = "Option::is_none")]
    store: Option<&'static str>,
}

/// Tunables of the watcher (tests use small ones).
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// No game window after this long: give up (the Play button keeps its own "waiting / stuck" phases).
    pub total: Duration,
    /// A window of another program (store client, dialog) holds the foreground this long: it probably wants the user.
    pub foreign: Duration,
    /// Steam reports nothing running (`RunningAppID` back to 0) this long while the game was in front: it closed.
    pub gone: Duration,
    /// Other stores: no process of the game in the snapshot this long (a bootstrap exe handing over to the real one leaves
    /// a short gap; anti-cheat bootstraps a longer one).
    pub gone_other: Duration,
}

pub const LIMITS: Limits =
    Limits { total: Duration::from_secs(75), foreign: Duration::from_secs(25), gone: Duration::from_millis(1200), gone_other: Duration::from_secs(6) };

/// What the foreground window is, as far as the stage cares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fg {
    /// Our own window, or nothing (between two windows).
    Ours,
    /// A window of the game.
    Game,
    /// A window of the game's processes that is neither a helper nor big enough to be sure: a windowed game, or a splash
    /// (handed to only when it stays in front for `MAYBE_HOLD`).
    MaybeGame,
    /// A window of the game's processes that is a helper's (anti-cheat or bootstrap launcher, crash reporter) or small (a
    /// launcher box, a splash): the game is still starting, the screen stays up (only the total timeout ends it).
    Helper,
    /// Anything else (a store client, its "launching" box, a dialog).
    Foreign,
}

/// A mid-sized window of the game in front this long is the game played in a window (splash screens go sooner).
const MAYBE_HOLD: Duration = win::MAYBE_HOLD;

/// Anti-cheat, bootstrap, crash-report, overlay and installer helpers that run from a game's folder (or next to it): their
/// windows are never "the game window", they stay under the launch screen like the store windows.
pub fn is_helper_exe(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    is_guard_exe(&n) || n.contains("launcher") || n == hex_store::quit::XBOX_HELPER
}

// anti-cheat boxes, crash reporters, overlays, installers: they never want the user and stay under the launch screen
pub use hex_store::quit::is_guard_exe;

/// A window's size: `(width, height, share of its monitor's area covered, 0..=1)`.
pub type Geometry = (i32, i32, f32);

/// How a window of the game's processes counts: a game window must be big (half the monitor or more: full screen,
/// borderless, a large window); a mid-sized one may be a windowed game; small ones (launcher boxes, splashes) and helpers
/// never are. `geometry` `None`: unknown (Linux), the window counts as big.
pub fn game_window_class(helper: bool, geometry: Option<Geometry>) -> Fg {
    if helper {
        return Fg::Helper;
    }
    match geometry {
        None => Fg::Game,
        Some((_, _, cover)) if cover >= 0.5 => Fg::Game,
        Some((w, h, _)) if w >= 960 && h >= 540 => Fg::MaybeGame,
        Some(_) => Fg::Helper,
    }
}

/// Games' own pre-launchers, the windows with a Play button that come before the game (the launch service knows the same list).
pub use hex_store::prelaunch::is_prelauncher_exe;

/// A window that wants the user before the game can start: it is put above the launch screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreKind {
    /// One of `prelaunch::PRELAUNCHERS`.
    Known,
    /// Another launcher-like window of the game's processes (a `...Launcher.exe` of the game's folder, a settings dialog
    /// with a title bar) that stays in front.
    Generic,
    /// Steam asks whether to start the game with the given arguments (`steam://run/<id>//<args>`).
    SteamAsk,
    /// A question of the store that `prompts::LaunchEyes` has recognised and waited for.
    Store(Kind),
    /// A store client that stays in front so long and no game comes (its update, a sign-in, something Hex does not know).
    StoreStays(Duration),
    /// The client shows the page of a game it cannot be told to start: the user presses Play there.
    StorePlay,
}

/// How long a client stays in front of a launch without a game, and of one whose program is up already: a small starter that waits for the
/// client looks like a game that loads.
const CLIENT_STAYS: Duration = Duration::from_secs(10);
const CLIENT_STAYS_LOADING: Duration = Duration::from_secs(20);
/// The same for a window that opened under the launch screen, where Windows did not give it the foreground.
const CLIENT_UNDER: Duration = Duration::from_secs(20);
const CLIENT_UNDER_LOADING: Duration = Duration::from_secs(40);

/// So long the window of this client stays in front before it is taken for a question. `None`: never. Steam says in its log what it asks,
/// so its window in front of one of its own games is none; the client of a publisher has to start after Steam first. `game`: a program of
/// the game runs.
pub fn client_stays(client: Source, steam_game: bool, game: bool) -> Option<Duration> {
    let own = steam_game && client == Source::Steam;
    (!own).then_some(if game || steam_game { CLIENT_STAYS_LOADING } else { CLIENT_STAYS })
}

/// The client of this launch opens the game's page and waits there for the user.
fn page_only(id: &str) -> bool {
    id.strip_prefix("battlenet:").is_some_and(hex_sources::battlenet::page_only)
}

/// What a client's window means that stays for `hold`. `page`: `page_only`, and no program of the game runs yet.
fn client_kind(client: Source, page: bool, hold: Duration) -> PreKind {
    if page && client == Source::BattleNet {
        PreKind::StorePlay
    } else {
        PreKind::StoreStays(hold)
    }
}

impl PreKind {
    /// How long it stays in front before the launch screen makes way (boxes that close by themselves go sooner).
    fn hold(self) -> Duration {
        match self {
            PreKind::Known => Duration::from_millis(400),
            PreKind::Generic | PreKind::SteamAsk | PreKind::StorePlay => Duration::from_secs(2),
            PreKind::Store(_) => Duration::ZERO,
            PreKind::StoreStays(hold) => hold,
        }
    }
    /// The `launcher` event's reason, which picks the hint under the logo.
    fn label(self) -> &'static str {
        match self {
            PreKind::SteamAsk => "steam",
            PreKind::Store(k) => k.name(),
            PreKind::StoreStays(_) => "store",
            PreKind::StorePlay => "play",
            PreKind::Known | PreKind::Generic => "game",
        }
    }
}

/// Is this window a game's pre-launcher (or another window of the game that wants the user)? `in_game`: its process is
/// one of the game's. `dialog`: a fixed dialog (title bar, no minimise / maximise box, no sizing border). Anti-cheat
/// boxes, crash reporters, splashes, small windowed games, tiny boxes and big windows (the game) never are, and neither
/// is a window of unknown size (Linux).
pub fn prelauncher_kind(in_game: bool, name: Option<&str>, geometry: Option<Geometry>, dialog: bool) -> Option<PreKind> {
    let name = name?;
    let (w, h, cover) = geometry?;
    if w < 300 || h < if name.eq_ignore_ascii_case(hex_store::quit::XBOX_HELPER) { 120 } else { 200 } {
        return None;
    }
    // known by name at any size: REDlauncher covers most of a small or scaled screen
    if is_prelauncher_exe(name) {
        return Some(PreKind::Known);
    }
    if cover >= 0.5 {
        return None;
    }
    // the box of a packaged game that cannot start: the subscription ran out, the licence is on another account
    if in_game && name.eq_ignore_ascii_case(hex_store::quit::XBOX_HELPER) {
        return Some(PreKind::Generic);
    }
    if !in_game || is_guard_exe(name) || is_store_or_shell(name) {
        return None;
    }
    let launcher = name.to_ascii_lowercase().contains("launcher");
    let dialog = dialog && game_window_class(false, geometry) == Fg::Helper;
    (w >= 480 && h >= 300 && (launcher || dialog)).then_some(PreKind::Generic)
}

/// Steam's "start with these arguments?" question: a Steam window in front while a Steam game launched with arguments
/// (`steam://run/<id>//<args>`, which Steam always confirms) is not running yet.
pub fn steam_asks(name: Option<&str>, geometry: Option<Geometry>, with_args: bool, steam_running: bool) -> bool {
    with_args
        && !steam_running
        && name.is_some_and(|n| ["steamwebhelper.exe", "steam.exe", "steam_osx", "steam helper"].iter().any(|s| n.eq_ignore_ascii_case(s)))
        && geometry.is_some_and(|(w, h, cover)| cover < 0.5 && w >= 300 && h >= 150)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreStep {
    Wait,
    /// Put the launch screen right below this window and give it the foreground (once).
    Lift(isize, PreKind),
    /// The window is still up: keep the launch screen right below it.
    Keep(isize),
    /// It is gone (the user pressed Play, or closed it) or the game's window is up: cover again.
    Drop,
}

/// At most this many pre-launcher windows are put above the launch screen per launch.
const PRE_LIFTS: u8 = 4;

/// Pre-launcher phase, pure: a window that wants the user (see `prelauncher_kind`) is put above the launch screen, which
/// stays below it as a calm backdrop until the window goes; then it covers again until the game's window is in front.
#[derive(Debug, Default)]
pub struct Pre {
    seen: Option<(isize, Instant)>,
    up: Option<isize>,
    lifts: u8,
    /// One was up since the last hand-off.
    recent: bool,
    steam_done: bool,
}

impl Pre {
    pub fn new() -> Pre {
        Pre::default()
    }

    /// A pre-launcher window is above the launch screen now.
    pub fn is_up(&self) -> bool {
        self.up.is_some()
    }

    /// One had been above the launch screen since the last hand-off (`forget`).
    pub fn was_up(&self) -> bool {
        self.recent
    }

    /// The window above the launch screen, if any.
    pub fn up(&self) -> Option<isize> {
        self.up
    }

    /// The game's window took over (hand-off): whatever was up no longer counts.
    pub fn forget(&mut self) {
        self.up = None;
        self.seen = None;
        self.recent = false;
    }

    /// `cand`: a window that wants the user (in front, or a known pre-launcher anywhere). `up_shown`: the window put above
    /// the screen is still shown. `game_up`: a big window of the game is up.
    pub fn step(&mut self, now: Instant, cand: Option<(isize, PreKind)>, up_shown: bool, game_up: bool) -> PreStep {
        if let Some(h) = self.up {
            if game_up || !up_shown {
                self.up = None;
                self.seen = None;
                return PreStep::Drop;
            }
            return PreStep::Keep(h);
        }
        let Some((h, kind)) = cand.filter(|_| !game_up) else {
            self.seen = None;
            return PreStep::Wait;
        };
        if self.lifts >= PRE_LIFTS || kind == PreKind::SteamAsk && self.steam_done {
            return PreStep::Wait;
        }
        let since = match self.seen {
            Some((w, t)) if w == h => t,
            _ => {
                self.seen = Some((h, now));
                now
            }
        };
        if now.duration_since(since) < kind.hold() {
            return PreStep::Wait;
        }
        self.up = Some(h);
        self.lifts += 1;
        self.recent = true;
        self.steam_done |= kind == PreKind::SteamAsk;
        PreStep::Lift(h, kind)
    }
}

/// The game's window came up minimised (or minimised itself as an exclusive full-screen game does when it loses the focus
/// right after the start): it is restored and given the foreground, at most twice per launch, 2 s apart.
#[derive(Debug, Default)]
pub struct Unminimize {
    tries: u8,
    last: Option<Instant>,
}

const UNMIN_TRIES: u8 = 2;
const UNMIN_GAP: Duration = Duration::from_secs(2);
/// After the hand-off a minimised game window is only restored this long (later it is the user's doing).
pub const UNMIN_PERIOD: Duration = Duration::from_secs(20);

impl Unminimize {
    pub fn left(&self) -> bool {
        self.tries < UNMIN_TRIES
    }

    pub fn should(&mut self, now: Instant, minimised: bool) -> bool {
        let ok = minimised && self.tries < UNMIN_TRIES && self.last.is_none_or(|l| now.duration_since(l) >= UNMIN_GAP);
        if ok {
            self.tries += 1;
            self.last = Some(now);
        }
        ok
    }
}

/// The game's window under the launch screen, pure: when is it given the screen although it never took the foreground?
#[derive(Debug, Default)]
pub struct Behind {
    seen: Option<(isize, Instant)>,
    /// Since when only our own window is in front of it.
    ours: Option<Instant>,
}

impl Behind {
    /// `window`: the game's big window as the last scan found it.
    pub fn step(&mut self, now: Instant, fg: Fg, window: Option<isize>) -> bool {
        let Some(w) = window else {
            *self = Behind::default();
            return false;
        };
        // another window (a splash made way for the game) starts anew
        if self.seen.is_none_or(|(h, _)| h != w) {
            *self = Behind { seen: Some((w, now)), ours: None };
        }
        if fg == Fg::Ours {
            self.ours.get_or_insert(now);
        } else {
            self.ours = None;
        }
        let since = |t: Option<Instant>, hold| t.is_some_and(|t| now.duration_since(t) >= hold);
        since(self.ours, BEHIND_OURS) || since(self.seen.map(|s| s.1), BEHIND_STORE)
    }
}

/// A store that comes forward by itself while it prepares a game, where that takes the whole screen from us (`win::SWEPT_AWAY`). Hex takes
/// it back, a few times and not at once: a store that insists has something to show, and then its window stays.
#[derive(Debug, Default)]
pub struct Retake {
    since: Option<Instant>,
    last: Option<Instant>,
    tries: u8,
}

const RETAKES: u8 = 3;
const RETAKE_AFTER: Duration = Duration::from_millis(300);
const RETAKE_GAP: Duration = Duration::from_millis(1500);

impl Retake {
    /// `idle_store`: a store's window is in front and nothing is known that it asks.
    pub fn step(&mut self, now: Instant, idle_store: bool) -> bool {
        if !idle_store {
            self.since = None;
            return false;
        }
        let held = now.duration_since(*self.since.get_or_insert(now)) >= RETAKE_AFTER;
        let ok = held && self.tries < RETAKES && self.last.is_none_or(|l| now.duration_since(l) >= RETAKE_GAP);
        if ok {
            self.tries += 1;
            self.last = Some(now);
        }
        ok
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoverStep {
    Wait,
    HandOff,
    GiveUp(&'static str),
}

/// Covering phase, pure: one observation -> what to do.
#[derive(Debug)]
pub struct Cover {
    limits: Limits,
    t0: Instant,
    foreign_since: Option<Instant>,
    maybe_since: Option<Instant>,
    /// The launch service has reported the game as launching at least once (the page starts the screen just before `play`).
    seen_active: bool,
}

/// `play` is called right after the screen starts; a launch that never shows up as active within this is treated as ended.
const NEVER_ACTIVE: Duration = Duration::from_secs(5);

impl Cover {
    pub fn new(limits: Limits, now: Instant) -> Cover {
        Cover { limits, t0: now, foreign_since: None, maybe_since: None, seen_active: false }
    }

    /// The user is busy in a pre-launcher: no timeout runs meanwhile (the stop of the launch still counts).
    pub fn rest(&mut self, now: Instant) {
        self.t0 = now;
        self.foreign_since = None;
        self.maybe_since = None;
    }

    pub fn step(&mut self, now: Instant, fg: Fg, launch_active: bool) -> CoverStep {
        if fg == Fg::Game {
            return CoverStep::HandOff;
        }
        if fg == Fg::MaybeGame {
            if now.duration_since(*self.maybe_since.get_or_insert(now)) >= MAYBE_HOLD {
                return CoverStep::HandOff;
            }
        } else {
            self.maybe_since = None;
        }
        self.seen_active |= launch_active;
        if !launch_active && (self.seen_active || now.duration_since(self.t0) >= NEVER_ACTIVE) {
            return CoverStep::GiveUp("stopped");
        }
        if fg == Fg::Foreign {
            let since = *self.foreign_since.get_or_insert(now);
            if now.duration_since(since) >= self.limits.foreign {
                return CoverStep::GiveUp("foreign");
            }
        } else {
            self.foreign_since = None;
        }
        if now.duration_since(self.t0) >= self.limits.total {
            return CoverStep::GiveUp("timeout");
        }
        CoverStep::Wait
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayStep {
    Stay,
    /// Back to the launcher (`exit` / `focus`).
    Back(&'static str),
    /// The window handed to is gone while the game still runs, soon after the hand-off: a bootstrap or splash window made
    /// way for the real game window. The launch screen covers again until that one is in front.
    Cover,
}

/// The window handed to closing this soon after the hand-off while the game runs is a hand-over, not an exit.
pub const RECOVER_PERIOD: Duration = Duration::from_secs(45);
/// At most this many re-covers per launch.
pub const RECOVER_TRIES: u8 = 3;

/// Playing phase, pure: has the game ended (or the user come back)?
#[derive(Debug)]
pub struct Play {
    limits: Limits,
    /// Steam game: the exit is Steam's `RunningAppID` going back to 0 (`alive` is Steam's word), else the game's processes.
    steam: bool,
    gone_since: Option<Instant>,
}

impl Play {
    pub fn new(limits: Limits, steam: bool) -> Play {
        Play { limits, steam, gone_since: None }
    }

    /// `alive`: the game runs (Steam's word for a Steam game, else its processes). `window_gone`: the window handed to (and
    /// every other window of the game) is gone. `may_recover`: still within `RECOVER_PERIOD` / `RECOVER_TRIES`.
    /// A closed window alone is never an exit: anti-cheat and bootstrap launchers swap windows and processes while the
    /// game starts; only Steam's word, or no process of the game for `gone_other`, ends the game.
    pub fn step(&mut self, now: Instant, fg: Fg, alive: bool, window_gone: bool, may_recover: bool) -> PlayStep {
        if fg == Fg::Ours {
            if alive && window_gone && may_recover {
                return PlayStep::Cover;
            }
            return PlayStep::Back(if alive && !window_gone { "focus" } else { "exit" });
        }
        if alive {
            self.gone_since = None;
            return PlayStep::Stay;
        }
        let since = *self.gone_since.get_or_insert(now);
        let gap = if self.steam { self.limits.gone } else { self.limits.gone_other };
        if now.duration_since(since) >= gap {
            PlayStep::Back("exit")
        } else {
            PlayStep::Stay
        }
    }
}

/// Store clients and system windows that are never "the game" when the game cannot be tracked by its folder.
const NOT_GAMES: &[&str] = &[
    "steam.exe",
    "steamwebhelper.exe",
    "epicgameslauncher.exe",
    "epicwebhelper.exe",
    "riotclientservices.exe",
    "riotclientux.exe",
    "riot client.exe",
    "riotclientuxrender.exe",
    "eadesktop.exe",
    "ealauncher.exe",
    "ealaunchhelper.exe",
    "link2ea.exe",
    "origin.exe",
    "eabackgroundservice.exe",
    "galaxyclient.exe",
    "upc.exe",
    "ubisoftconnect.exe",
    "uplaywebcore.exe",
    "ubisoftgamelauncher.exe",
    "ubisoftgamelauncher64.exe",
    "battle.net.exe",
    "xboxpcapp.exe",
    "xboxpcappce.exe",
    "xboxpcappft.exe",
    "itch.exe",
    "amazon games.exe",
    "amazon games ui.exe",
    "socialclubhelper.exe",
    "explorer.exe",
    "searchhost.exe",
    "startmenuexperiencehost.exe",
    "shellexperiencehost.exe",
    "applicationframehost.exe",
    "textinputhost.exe",
    "discord.exe",
    // shell replacements whose full-screen overlay takes the foreground for a moment
    "seelen-ui.exe",
    // macOS and Linux process names
    "steam",
    "steam_osx",
    "steamwebhelper",
    "steam helper",
    "epicgameslauncher",
    "epicgameslauncher-mac-shipping",
    "epic games launcher",
    "epicwebhelper",
    "gog galaxy",
    "gog galaxy helper",
    "battle.net",
    "battle.net helper",
    "riotclientservices",
    "riot client",
    "riotclientux",
    "ea app",
    "itch",
    "crossover",
    "heroic",
    "heroic helper",
    "lutris",
    "finder",
    "dock",
    "loginwindow",
    "systemuiserver",
    "windowserver",
    "discord",
    "gnome-shell",
    "plasmashell",
];

/// The store clients among them (Windows, then macOS).
const STORE_CLIENTS: &[&str] = &[
    "steam.exe",
    "steamwebhelper.exe",
    "epicgameslauncher.exe",
    "epicwebhelper.exe",
    "riotclientservices.exe",
    "riotclientux.exe",
    "riot client.exe",
    "riotclientuxrender.exe",
    "eadesktop.exe",
    "ealauncher.exe",
    "ealaunchhelper.exe",
    "link2ea.exe",
    "origin.exe",
    "galaxyclient.exe",
    "upc.exe",
    "ubisoftconnect.exe",
    "uplaywebcore.exe",
    "ubisoftgamelauncher.exe",
    "ubisoftgamelauncher64.exe",
    "battle.net.exe",
    "xboxpcapp.exe",
    "xboxpcappce.exe",
    "xboxpcappft.exe",
    "itch.exe",
    "amazon games.exe",
    "amazon games ui.exe",
    "socialclubhelper.exe",
    "steam_osx",
    "steam helper",
    "epicgameslauncher",
    "epicgameslauncher-mac-shipping",
    "epicwebhelper",
    "gog galaxy",
    "gog galaxy helper",
    "battle.net",
    "battle.net helper",
    "riotclientservices",
    "riot client",
    "riotclientux",
    "ea app",
    "itch",
    "heroic",
    "heroic helper",
];

pub fn is_store_client(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    STORE_CLIENTS.contains(&n.as_str())
}

/// The game's window is brought to the front (as Alt+Tab does) when a store client's window sits over it right after
/// the hand-off: at most twice, 2 s apart, within the first minute of play; never later, never anything else.
pub struct Front {
    since: Instant,
    tries: u8,
    last: Option<Instant>,
}

const FRONT_PERIOD: Duration = Duration::from_secs(60);
const FRONT_TRIES: u8 = 2;
const FRONT_GAP: Duration = Duration::from_secs(2);
/// The store gets a moment to step back by itself (Steam's "launching" box closes on its own).
const FRONT_GRACE: Duration = Duration::from_millis(1500);

impl Front {
    pub fn new(now: Instant) -> Front {
        Front { since: now, tries: 0, last: None }
    }
    /// `store_over_game`: a store client's window holds the foreground while the game's window is shown.
    pub fn should(&mut self, now: Instant, store_over_game: bool) -> bool {
        let t = now.duration_since(self.since);
        let ok = store_over_game
            && self.tries < FRONT_TRIES
            && t >= FRONT_GRACE
            && t <= FRONT_PERIOD
            && self.last.is_none_or(|l| now.duration_since(l) >= FRONT_GAP);
        if ok {
            self.tries += 1;
            self.last = Some(now);
        }
        ok
    }
}

/// A store client, a helper or a part of the system: its name says nothing about the games here.
pub fn is_known_program(name: &str) -> bool {
    is_store_or_shell(name) || is_guard_exe(&name.to_ascii_lowercase()) || is_store_client(name)
}

pub fn is_store_or_shell(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    NOT_GAMES.contains(&n.as_str())
}

pub(crate) fn emit(app: &AppHandle, id: &str, phase: &'static str, reason: &'static str) {
    emit_of(app, id, phase, reason, None);
}

/// `client`: whose window it is about.
fn emit_of(app: &AppHandle, id: &str, phase: &'static str, reason: &'static str, client: Option<Source>) {
    let store = client.filter(|s| crate::prompts::source_of(id) != Some(*s)).map(Source::as_str);
    let _ = app.emit(EVENT_STAGE, StageEvent { id: id.to_string(), phase, reason, store });
}

/// The window is off screen (selftest, e2e): the stage runs its logic but never moves the window.
pub(crate) fn window_ops_allowed() -> bool {
    !crate::devenv::is_set("HEX_OFFSCREEN")
}

/// Start the launch screen for `id`: full screen, topmost, in front. Returns at once; the watcher thread does the rest.
/// `away`: the game runs on another PC, so what its own store does here says nothing about it.
#[tauri::command]
pub fn stage_begin(app: AppHandle, id: String, away: Option<bool>) -> CmdResult<()> {
    let my = GEN.fetch_add(1, Ordering::SeqCst) + 1;
    BEGUN.fetch_add(1, Ordering::SeqCst);
    SHOWING.store(true, Ordering::SeqCst);
    LOST.store(false, Ordering::SeqCst);
    // Play on a phone can press it on a page that is hidden behind another game
    crate::background::page_asked(&app);
    crate::background::page_seen(&app, true);
    if window_ops_allowed() {
        if let Some(w) = app.get_webview_window("main") {
            let full = crate::fullscreen::is_full(&w);
            *WAS_WINDOWED.lock().unwrap_or_else(|e| e.into_inner()) = !full;
            if !full {
                crate::fullscreen::cover(&w);
            }
            let _ = w.unminimize();
            win::topmost(&w, true);
            let _ = w.set_focus();
        }
    }
    let _ = std::thread::Builder::new().name("hex-stage".into()).spawn(move || watch(app, id, away == Some(true), my, LIMITS));
    Ok(())
}

/// The page is done with the launch screen (return animation finished, or the user left it): drop topmost, put the window
/// back to windowed if it was, stop the watcher.
#[tauri::command]
pub fn stage_end(app: AppHandle) -> CmdResult<()> {
    // left before the store was asked for the game: then it is not asked
    crate::wakeup::cancel();
    end(&app);
    Ok(())
}

fn end(app: &AppHandle) {
    GEN.fetch_add(1, Ordering::SeqCst);
    PENDING_GAME.store(0, Ordering::SeqCst);
    ABOVE.store(0, Ordering::SeqCst);
    crate::background::page_seen(app, true);
    step_down(app, None);
    restore_window(app);
    SHOWING.store(false, Ordering::SeqCst);
}

/// The page is gone. A launch screen is taken down, or it would stay black on top of everything; the start of the game goes on. Beside a
/// running game the watcher stays, for the way back.
pub fn page_lost(app: &AppHandle) {
    if is_showing() {
        end(app);
    } else {
        LOST.store(true, Ordering::SeqCst);
    }
}

/// The user looks for the window that waits for them: to the front again.
#[tauri::command(async)]
pub fn stage_show(app: AppHandle) -> CmdResult<()> {
    match ABOVE.load(Ordering::SeqCst) {
        0 => {}
        -1 => crate::prompts::make_way(&app),
        w => bring(&app, w),
    }
    Ok(())
}

/// A store's or a pre-launcher's window to the front.
fn bring(app: &AppHandle, w: isize) {
    let by_system = window_ops_allowed() && crate::platform::get().client_windows().raise(w as u64) == hex_platform::clientwin::Raised::Front;
    if !by_system {
        activate_on_main(app, w);
    }
}

/// The page has faded to black: step down below the game window now (the game is the next thing the user sees).
#[tauri::command]
pub fn stage_handoff(app: AppHandle) -> CmdResult<()> {
    hand_off(&app);
    Ok(())
}

/// Puts the launcher right below the pending game window, once.
fn hand_off(app: &AppHandle) -> bool {
    let h = PENDING_GAME.swap(0, Ordering::SeqCst);
    if h == 0 {
        return false;
    }
    step_down(app, Some(h));
    SHOWING.store(false, Ordering::SeqCst);
    true
}

/// No longer topmost. `below`: a foreign window that should stay visible above us (a store dialog that wants the user).
fn step_down(app: &AppHandle, below: Option<isize>) {
    if !window_ops_allowed() {
        return;
    }
    if let Some(w) = app.get_webview_window("main") {
        match below {
            Some(h) => win::place_below(&w, h),
            None => win::topmost(&w, false),
        }
    }
}

/// Topmost again: the game is loading. The front too, when the store's own window got it.
fn cover_again(app: &AppHandle) {
    if !window_ops_allowed() {
        return;
    }
    if let Some(w) = app.get_webview_window("main") {
        win::topmost(&w, true);
    }
}

fn restore_window(app: &AppHandle) {
    let was = std::mem::take(&mut *WAS_WINDOWED.lock().unwrap_or_else(|e| e.into_inner()));
    if was && window_ops_allowed() {
        if let Some(w) = app.get_webview_window("main") {
            let _ = crate::fullscreen::leave(&w);
        }
    }
}

/// Brings the game's window to the front from the main (UI) thread, which has the input queue the activation needs.
fn activate_on_main(app: &AppHandle, w: isize) -> bool {
    if !window_ops_allowed() || app.run_on_main_thread(move || win::activate(w)).is_err() {
        return false;
    }
    // the switch completes asynchronously; a full-screen game takes up to a second to accept it
    let until = Instant::now() + Duration::from_millis(1500);
    while Instant::now() < until {
        std::thread::sleep(Duration::from_millis(100));
        if win::is_foreground(w) {
            return true;
        }
    }
    false
}

/// The page is hidden behind the game for as long as this lives and says so; however the watcher ends, it is shown again.
struct PageRest<'a> {
    app: &'a AppHandle,
    /// Since when another program is in front.
    away: Option<Instant>,
}

impl PageRest<'_> {
    fn look(&mut self, ours: bool, live: impl Fn() -> bool) {
        if ours {
            self.away = None;
            crate::background::page_seen(self.app, true);
            return;
        }
        if self.away.get_or_insert_with(Instant::now).elapsed() < PAGE_REST || !window_ops_allowed() {
            return;
        }
        crate::background::page_seen(self.app, false);
        // a new launch screen came between the look and this
        if !live() {
            crate::background::page_seen(self.app, true);
        }
    }
}

impl Drop for PageRest<'_> {
    fn drop(&mut self) {
        crate::background::page_seen(self.app, true);
    }
}

/// A game in full screen takes its Space with it, and the system then shows the desktop, though Hex is the active program already. It
/// listens only when it is done with that, so our window is asked for until it is seen. Ends when the user turns to another program.
fn come_home(app: &AppHandle, my: u64) {
    if !win::SWEPT_AWAY || !window_ops_allowed() {
        return;
    }
    let app = app.clone();
    let _ = std::thread::Builder::new().name("hex-home".into()).spawn(move || {
        let (from, mut seen, mut asked) = (Instant::now(), 0, 0);
        while from.elapsed() < Duration::from_secs(6) && GEN.load(Ordering::SeqCst) == my {
            seen = if win::ours_seen() { seen + 1 } else { 0 };
            if seen == 4 {
                break;
            }
            // the first moments belong to the animation
            if seen == 0 && from.elapsed() > Duration::from_millis(600) && win::foreground(&app).0 == 0 {
                asked += 1;
                let _ = app.run_on_main_thread(win::show_ours);
            }
            std::thread::sleep(Duration::from_millis(300));
        }
        if asked > 0 {
            crate::diag::note(&format!("stage: our Space asked for {asked} times, seen: {} after {} ms", seen > 0, from.elapsed().as_millis()));
        }
    });
}

/// The game is over: its screen mode goes back while the picture is black. The `front` event keeps the page from starting its return by itself.
fn display_back(app: &AppHandle, id: &str, launch: &hex_store::launch::LaunchService) {
    let from = Instant::now();
    while !launch.game_pids(id).is_empty() {
        if from.elapsed() >= LAST_PROCESS {
            return;
        }
        emit(app, id, "front", "");
        std::thread::sleep(Duration::from_millis(100));
    }
    let (a, game) = (app.clone(), id.to_string());
    let Some(done) = crate::sysmod::give_back_now(id, move || set_again_if_restarted(&a, &game)) else { return };
    while from.elapsed() < DISPLAY_BACK {
        emit(app, id, "front", "");
        if done.recv_timeout(Duration::from_millis(100)) != Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
            break;
        }
    }
    crate::diag::note(&format!("stage {id}: waited {} ms for the display", from.elapsed().as_millis()));
}

/// A game that closed to start itself again (new settings, an update) would play on without its screen mode. Ends with the launch
/// service's word that the game is over.
fn set_again_if_restarted(app: &AppHandle, id: &str) {
    let launch = app.state::<AppState>().launch.clone();
    let from = Instant::now();
    while from.elapsed() < RESTART && launch.is_active(id) {
        let pids = launch.game_pids(id);
        if !pids.is_empty() {
            let all = hex_platform::Platform::shared().launcher().processes().unwrap_or_default();
            if all.iter().any(|p| pids.contains(&p.pid) && plays(&p.name)) {
                return crate::sysmod::display_came_back(app, id);
            }
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Of the processes in a game's folder: the game, not what is left or comes after it (its launcher, a crash box, an anti-cheat service).
fn plays(name: &str) -> bool {
    !is_helper_exe(name) && !is_prelauncher_exe(name) && !hex_store::prelaunch::is_crash_box(name)
}

/// `pid` is one of the game's processes, and not a pre-launcher or crash box left open.
fn known_game(pids: &[u32], pid: u32, name: Option<&str>) -> bool {
    pids.contains(&pid) && !name.is_some_and(|n| is_prelauncher_exe(n) || hex_store::prelaunch::is_crash_box(n))
}

fn steam_appid(id: &str) -> Option<u32> {
    id.strip_prefix("steam:").and_then(|n| n.parse().ok())
}

fn watch(app: AppHandle, id: String, away: bool, my: u64, limits: Limits) {
    let live = || GEN.load(Ordering::SeqCst) == my;
    let launch = app.state::<AppState>().launch.clone();
    let ours = app.get_webview_window("main").map(|w| win::hwnd(&w)).unwrap_or(0);
    let me = std::process::id();
    let steam = steam_appid(&id).filter(|_| !away);
    let page_only = page_only(&id);
    let snapshot = || hex_platform::Platform::shared().launcher().processes().unwrap_or_default();

    // exe names by pid; a fresh snapshot is taken only for a pid not seen yet
    let names = std::cell::RefCell::new(std::collections::HashMap::<u32, String>::new());
    let mut name_of = |pid: u32| -> Option<String> {
        if !names.borrow().contains_key(&pid) {
            names.replace(snapshot().into_iter().map(|p| (p.pid, p.name)).collect());
        }
        names.borrow().get(&pid).cloned()
    };

    // pids of the game (refreshed a few times a second) and those of them that are not
    // helpers (anti-cheat, bootstrap launchers, crash reporters); only those own "the game window"
    let mut pids: Vec<u32> = Vec::new();
    let mut real: Vec<u32> = Vec::new();
    // the pre-launchers of the game, and the programs that ran at the last look, for `eyes`: one list answers all three
    let mut pres: Vec<u32> = Vec::new();
    let mut programs = None;
    let mut pids_at = Instant::now() - Duration::from_secs(10);
    let mut refresh = |every: Duration,
                       pids: &mut Vec<u32>,
                       real: &mut Vec<u32>,
                       name_of: &mut dyn FnMut(u32) -> Option<String>,
                       also: Option<(&mut Vec<u32>, &mut Option<Vec<ClientProc>>)>| {
        if pids_at.elapsed() >= every {
            if let Some((pres, programs)) = also {
                let all = crate::platform::get().client_windows().procs_now();
                let plain: Vec<_> = all.iter().map(|p| p.info.clone()).collect();
                (*pids, *pres) = if launch.is_dry_run() { Default::default() } else { launch.pids_in(&id, &plain) };
                names.replace(plain.into_iter().map(|p| (p.pid, p.name)).collect());
                *programs = Some(all);
            } else {
                *pids = launch.game_pids(&id);
            }
            *real = pids.iter().copied().filter(|&p| !name_of(p).is_some_and(|n| is_helper_exe(&n))).collect();
            pids_at = Instant::now();
        }
    };

    // the page starts the screen just before `play`, so the launch service may not know the game yet (asked again below)
    let mut tracked = launch.game_tracked(&id);
    // a Steam game started with arguments goes through `steam://run/<id>//<args>`, which Steam asks the user to confirm
    let steam_args = steam.is_some() && {
        let st = app.state::<AppState>();
        let game = st.store.lock().ok().and_then(|s| s.game(&id));
        game.zip(st.launch_opts.get(&id)).is_some_and(|(g, o)| crate::launchopts::asks_steam(&g, &o))
    };
    let mut recovers: u8 = 0;
    let mut steam_seen = false;
    let mut pre = Pre::new();
    let mut eyes = LaunchEyes::new(&app, if away { "" } else { &id });
    let mut asks_admin = false;
    // the window above the screen is a question of the store (`LaunchEyes` knows when it is over)
    let mut up_store = false;
    let mut up_label = "";
    // the store whose window that is, when it is a client's
    let mut up_client = None;
    let mut unmin = Unminimize::default();
    let mut retake = Retake::default();
    let mut woken = None;
    // everything opens where Hex is, unless the user chose a display for this game
    let mut follow = (!crate::samescreen::has_its_own(&app, &id)).then(crate::samescreen::Follow::default);
    // the same for what comes before the game: its launcher, a dialog
    let mut follow_pre = crate::samescreen::Follow::default();
    loop {
        // ---- covering: wait for a window of the game to take the foreground
        let mut cover = Cover::new(limits, Instant::now());
        let t0 = Instant::now();
        let (game_hwnd, game_owner);
        // the game's window is up while the launch screen or a store window (Riot Client) keeps the foreground
        let mut waits = Behind::default();
        let (mut behind_at, mut behind_last) = (Instant::now() - Duration::from_secs(1), None);
        // a pre-launcher window (a known or a `*launcher*` exe) anywhere in the z-order, since it may never have had the
        // foreground, and a minimised game window
        let (mut known_last, mut iconic_last): (Option<(isize, PreKind)>, Option<isize>) = (None, None);
        let mut keep_at = Instant::now();
        // a pre-launcher runs, seen at the last scan
        let mut pre_runs = false;
        let mut last_kind = None;
        let mut last_real: Vec<u32> = Vec::new();
        let mut activate_after = false;
        loop {
            if !live() {
                return;
            }
            // the store's client starts in the tray first (20 s at most): the game's own time begins after it
            let waking = crate::wakeup::waking(&id);
            if waking != woken {
                woken = waking;
                emit(&app, &id, "wake", waking.map_or("", |s| s.as_str()));
            }
            if waking.is_some() {
                cover.rest(Instant::now());
            }
            refresh(Duration::from_millis(250), &mut pids, &mut real, &mut name_of, Some((&mut pres, &mut programs)));
            // until the game is tracked, any full-screen window of another program (a shell overlay) would count as the game's
            if !tracked {
                tracked = launch.game_tracked(&id);
            }
            let (fg, owner) = win::foreground(&app);
            let steam_on = steam.is_some_and(|a| crate::platform::get().steam().running_app() == Some(a));
            // REDlauncher's folder is not the game's: where nobody says whose window is in front, it needs the screen like the game
            let running_hint = !pids.is_empty() || steam_on || pre_runs;
            let kind = classify(fg, owner, ours, me, &pids, tracked, running_hint, &mut name_of);
            if last_kind != Some((kind, owner)) {
                // log only: which window kept the screen up (an anti-cheat launcher, a splash, ours)
                if kind != Fg::Game && last_kind.is_some() || kind != Fg::Ours && kind != Fg::Game {
                    let what = if kind == Fg::Ours { "launcher".to_string() } else { name_of(owner).unwrap_or_default() };
                    let size = win::geometry(fg).map(|(w, h, c)| format!("{w}x{h} {:.0}%", c * 100.0)).unwrap_or_default();
                    crate::diag::note(&format!("stage {id}: {kind:?} window in front: {what} {size} at {} ms", t0.elapsed().as_millis()));
                }
                last_kind = Some((kind, owner));
            }
            if real != last_real {
                let list: Vec<String> = pids.iter().map(|&p| name_of(p).unwrap_or_else(|| p.to_string())).collect();
                crate::diag::note(&format!("stage {id}: game processes: [{}] at {} ms", list.join(", "), t0.elapsed().as_millis()));
                last_real = real.clone();
            }
            // the game's big window may be up under the launch screen while nobody else has the foreground (a bootstrap
            // started it and never had the foreground), so look for it whatever is in front
            let scan = kind != Fg::Game && behind_at.elapsed() >= Duration::from_millis(250);
            let behind = if scan {
                behind_at = Instant::now();
                let found = win::game_window(&real);
                // also look for a pre-launcher up under the launch screen and for a game window that came up minimised
                known_last = None;
                if !pre.is_up() {
                    // REDlauncher and Paradox's launcher run from a folder of their own
                    let mut all = pres.clone();
                    pre_runs = !all.is_empty();
                    all.extend(&pids);
                    for (w, pid) in win::windows_of(&all) {
                        let name = name_of(pid);
                        // only a known or a `*launcher*` exe counts here, so a splash screen does not
                        if let Some(k) = prelauncher_kind(true, name.as_deref(), win::geometry(w), false) {
                            known_last = Some((w, k));
                            break;
                        }
                    }
                }
                iconic_last = if found.is_none() { win::iconic_game_window(&real).map(|(w, _)| w) } else { None };
                found
            } else if kind != Fg::Game {
                behind_last
            } else {
                None
            };
            behind_last = behind;
            let give_way = waits.step(Instant::now(), kind, behind.map(|(w, _)| w));
            // the system asks for administrator rights (a component, an anti-cheat service): out of its way, and nothing else happens
            let seen = if kind == Fg::Game { crate::prompts::Seen::default() } else { eyes.look(Instant::now(), programs.take().as_deref()) };
            for w in eyes.fresh.drain(..) {
                crate::samescreen::bring(&app, w);
            }
            if let Some(w) = behind.map(|(w, _)| w).or((kind == Fg::Game).then_some(fg)) {
                if let Some(f) = &mut follow {
                    f.step(Instant::now(), w, || crate::samescreen::bring(&app, w as u64));
                }
            }
            if follow.is_some() && matches!(kind, Fg::Foreign | Fg::Helper) && (pids.contains(&owner) || pres.contains(&owner)) {
                follow_pre.step(Instant::now(), fg, || crate::samescreen::bring(&app, fg as u64));
            }
            if seen.permission != asks_admin {
                asks_admin = seen.permission;
                crate::diag::note(&format!("stage {id}: permission prompt: {asks_admin} at {} ms", t0.elapsed().as_millis()));
                // a window that was above the screen before is so again
                let up = pre.up();
                ABOVE.store(if asks_admin { -1 } else { up.unwrap_or(0) }, Ordering::SeqCst);
                if asks_admin {
                    step_down(&app, None);
                    emit(&app, &id, "launcher", Kind::Admin.name());
                } else {
                    crate::prompts::come_back(&app);
                    if up.is_none() && behind.is_none() {
                        cover_again(&app);
                    }
                    emit_of(&app, &id, "launcher", if up.is_some() { up_label } else { "gone" }, up_client.filter(|_| up.is_some()));
                }
            }
            if asks_admin {
                cover.rest(Instant::now());
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
            // a window that wants the user before the game starts (a pre-launcher with its Play button, Steam's question
            // about the launch arguments): the launch screen makes way and waits below it as a backdrop
            let mut cand = None;
            let mut cand_client = None;
            if kind != Fg::Ours && kind != Fg::Game {
                let name = name_of(owner);
                let geo = win::geometry(fg);
                cand = prelauncher_kind(pids.contains(&owner), name.as_deref(), geo, win::dialog(fg)).map(|k| (fg, k));
                if cand.is_none() && steam_asks(name.as_deref(), geo, steam_args, steam_on) {
                    cand = Some((fg, PreKind::SteamAsk));
                }
                // what Steam asks is known from its log; the others say nothing, so a window that stays is taken for a question
                if cand.is_none() && !pids.contains(&owner) {
                    let client = eyes.client(owner).or_else(|| crate::prompts::source_of(&id).filter(|_| name.as_deref().is_some_and(is_store_client)));
                    if let Some((s, hold)) = client.and_then(|s| Some((s, client_stays(s, steam.is_some(), !pids.is_empty())?))) {
                        cand = Some((fg, client_kind(s, page_only && pids.is_empty(), hold)));
                        cand_client = Some(s);
                    }
                }
            }
            let mut cand = seen.window.map(|(w, k)| (w as isize, PreKind::Store(k))).or(cand).or(known_last);
            // a client's window that never got the foreground, up under the launch screen for long
            if cand.is_none() && kind == Fg::Ours {
                let hold = if pids.is_empty() { CLIENT_UNDER } else { CLIENT_UNDER_LOADING };
                if let Some((w, s)) = eyes.stays(Instant::now(), hold) {
                    cand = Some((w as isize, client_kind(s, page_only && pids.is_empty(), Duration::ZERO)));
                    cand_client = Some(s);
                }
            }
            let up_shown = pre.up().is_some_and(|w| if up_store { eyes.still(w as u64) } else { win::shown(w) });
            match pre.step(Instant::now(), cand, up_shown, kind == Fg::Game || behind.is_some()) {
                PreStep::Wait => {}
                PreStep::Lift(w, k) => {
                    let what = name_of(win::owner(w)).unwrap_or_default();
                    crate::diag::note(&format!(
                        "stage {id}: {k:?} window wants the user ({what}): the launch screen goes below it at {} ms",
                        t0.elapsed().as_millis()
                    ));
                    cover.rest(Instant::now());
                    up_store = matches!(k, PreKind::Store(_));
                    up_label = k.label();
                    up_client = cand_client.filter(|_| matches!(k, PreKind::StoreStays(_) | PreKind::StorePlay));
                    ABOVE.store(w, Ordering::SeqCst);
                    emit_of(&app, &id, "launcher", k.label(), up_client);
                    // screen right below it, then the window to the top of the normal windows (over a store window that may
                    // sit above it), then the screen below it again, so nothing else ends up between
                    crate::samescreen::bring(&app, w as u64);
                    step_down(&app, Some(w));
                    if !win::is_foreground(w) {
                        bring(&app, w);
                        crate::diag::note(&format!("stage {id}: that window brought to the front: {}", win::is_foreground(w)));
                    }
                    step_down(&app, Some(w));
                    // the store's own question can be answered with the pad; a pre-launcher belongs to the game and is left alone
                    if !matches!(k, PreKind::Known | PreKind::Generic) && win::is_foreground(w) {
                        if let Some(s) = up_client.or_else(|| crate::prompts::source_of(&id)) {
                            crate::padmouse::allow(&app, s);
                        }
                    }
                    keep_at = Instant::now();
                }
                PreStep::Keep(w) => {
                    cover.rest(Instant::now());
                    // the user clicked the backdrop: the pre-launcher stays above it
                    if keep_at.elapsed() >= Duration::from_millis(500) {
                        step_down(&app, Some(w));
                        keep_at = Instant::now();
                    }
                }
                PreStep::Drop => {
                    ABOVE.store(0, Ordering::SeqCst);
                    crate::diag::note(&format!("stage {id}: the pre-launcher window is gone at {} ms", t0.elapsed().as_millis()));
                    // the game is loading: cover again (not over a game window that is already up)
                    if kind != Fg::Game && behind.is_none() {
                        cover_again(&app);
                    }
                    emit(&app, &id, "launcher", "gone");
                }
            }
            let idle_store = win::SWEPT_AWAY && kind == Fg::Foreign && !pre.is_up() && seen.window.is_none() && behind.is_none();
            if retake.step(Instant::now(), idle_store && name_of(owner).is_some_and(|n| is_store_client(&n))) && window_ops_allowed() {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.set_focus();
                }
                crate::diag::note(&format!("stage {id}: the store came forward with nothing to ask: Hex takes the screen back"));
            }
            // the game's window came up minimised: restore it and give it the foreground (twice at most)
            if let Some(w) = iconic_last.filter(|_| behind.is_none() && kind != Fg::Game) {
                if unmin.should(Instant::now(), true) {
                    win::restore(w);
                    let ok = activate_on_main(&app, w);
                    crate::diag::note(&format!("stage {id}: the game window was minimised: restored, in front: {ok}"));
                    iconic_last = None;
                }
            }
            // the store keeps its window in front of the running game: go behind the game rather than hide it (the store's
            // window stays where the store put it)
            if let Some((w, pid)) = behind {
                if give_way {
                    let whose = if kind == Fg::Ours { "the launch screen" } else { "another program's window" };
                    crate::diag::note(&format!("stage {id}: game window behind {whose} after {} ms", t0.elapsed().as_millis()));
                    (game_hwnd, game_owner) = (w, pid);
                    // after a pre-launcher the game gets the foreground too (the pre-launcher's leftover window has it)
                    activate_after = kind == Fg::Ours || pre.was_up();
                    pre.forget();
                    break;
                }
            }
            // an untracked launch "stops" after a short grace while the game may still be loading, so only the timeouts end
            // it; a Steam game that Steam reports running is still launching (its window may not be up yet)
            let active = launch.is_active(&id) || !tracked || steam_on;
            match cover.step(Instant::now(), kind, active) {
                CoverStep::Wait => {}
                CoverStep::HandOff => {
                    (game_hwnd, game_owner) = (fg, owner);
                    pre.forget();
                    break;
                }
                CoverStep::GiveUp(reason) => {
                    crate::diag::note(&format!("stage {id}: given up after {} ms ({reason})", t0.elapsed().as_millis()));
                    // a store window in front (sign-in, update, a question): it stays visible above us
                    step_down(&app, (kind != Fg::Ours).then_some(fg));
                    restore_window(&app);
                    emit(&app, &id, "back", reason);
                    // the store still wants something: the wait goes on in the launcher
                    if reason != "stopped" {
                        let client = eyes.client(owner).filter(|_| kind != Fg::Ours);
                        crate::prompts::after_launch(&app, &id, client);
                    }
                    return;
                }
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        let what = name_of(game_owner).unwrap_or_default();
        crate::diag::note(&format!("stage {id}: game window in front after {} ms ({what})", t0.elapsed().as_millis()));
        // the page fades to black first (the last frame before the game) and then calls `stage_handoff`; without an answer
        // the watcher steps down by itself
        PENDING_GAME.store(game_hwnd, Ordering::SeqCst);
        emit(&app, &id, "game", "");
        let asked = Instant::now();
        while PENDING_GAME.load(Ordering::SeqCst) != 0 && asked.elapsed() < HANDOFF_FALLBACK && live() {
            std::thread::sleep(Duration::from_millis(15));
        }
        if !live() {
            PENDING_GAME.store(0, Ordering::SeqCst);
            return;
        }
        if hand_off(&app) {
            crate::diag::note(&format!("stage {id}: stepped down without the page"));
        }
        // the game's window was under the launch screen, which still has the foreground: give it to the game (once)
        if activate_after && !win::is_foreground(game_hwnd) {
            let ok = activate_on_main(&app, game_hwnd);
            crate::diag::note(&format!("stage {id}: game window brought to the front: {ok}"));
        }

        // ---- playing: wait for the game to close (or the user to switch back to the launcher)
        // a game that cannot be followed by its folder is followed by the exe name of its window's process (snapshot, no handle)
        if !away {
            eyes.known.extend(crate::prompts::windows_now(&id));
        }
        let game_exe = if tracked { None } else { name_of(game_owner).map(|n| n.to_ascii_lowercase()) };
        let mut exe_alive = true;
        let mut exe_at = Instant::now();
        let handed_at = Instant::now();
        let mut play = Play::new(limits, steam.is_some());
        let mut front = Front::new(Instant::now());
        let mut front_owner: (u32, bool) = (0, false);
        // Linux: the screen was given to a window nobody could name, perhaps a pre-launcher's. The user is busy there: no return yet
        let unnamed = game_hwnd == -1;
        let (mut pre_at, mut pre_runs) = (Instant::now(), unnamed && !launch.prelauncher_pids(&id).is_empty());
        let mut rest = PageRest { app: &app, away: None };
        forget_bell();
        let mut settled = false;
        let recover = loop {
            play_pause(play_look(settled, handed_at.elapsed(), crate::background::activation_is_told()));
            if !live() {
                return;
            }
            // while its window is on the screen the game runs: the list of all programs is read again only when it is not
            let there = win::shown(game_hwnd) && win::owner(game_hwnd) == game_owner;
            if !(there && known_game(&pids, game_owner, name_of(game_owner).as_deref())) {
                refresh(Duration::from_millis(1000), &mut pids, &mut real, &mut name_of, None);
            }
            if there {
                exe_alive = true;
            } else if let Some(exe) = game_exe.as_deref() {
                if exe_at.elapsed() >= Duration::from_millis(1000) {
                    exe_alive = snapshot().iter().any(|p| p.name.eq_ignore_ascii_case(exe));
                    exe_at = Instant::now();
                }
            }
            let steam_alive = steam.map(|a| {
                let r = crate::platform::get().steam().running_app() == Some(a);
                steam_seen |= r;
                r
            });
            if unnamed && pre_at.elapsed() >= Duration::from_millis(1000) {
                pre_runs = !launch.prelauncher_pids(&id).is_empty();
                pre_at = Instant::now();
            }
            // Steam: RunningAppID once it has been seen; others: the game's processes (by folder), else its exe
            let alive = match steam_alive {
                Some(r) if steam_seen => r,
                // a pre-launcher or crash box left open is not the game
                _ if tracked => pre_runs || pids.iter().any(|&p| known_game(&[p], p, name_of(p).as_deref())),
                _ => game_exe.is_some() && exe_alive || game_exe.is_none() && launch.is_active(&id),
            };
            let (fg, owner) = win::foreground(&app);
            let kind = if fg == ours || fg == 0 || owner == me { Fg::Ours } else { Fg::Foreign };
            rest.look(kind == Fg::Ours, live);
            settled = there && alive && kind == Fg::Foreign;
            if let Some(f) = follow.as_mut().filter(|_| there) {
                f.step(Instant::now(), game_hwnd, || crate::samescreen::bring(&app, game_hwnd as u64));
            }
            // right after the hand-off a store client's window (the Riot Client) may sit over the game's window: the game's
            // window is brought to the front, once or twice in the first minute (`Front`), and nothing else is done
            if kind == Fg::Foreign && owner != front_owner.0 {
                front_owner = (owner, name_of(owner).is_some_and(|n| is_store_client(&n)));
                // the user looks at the store beside the game: that window is no news after it
                if front_owner.1 && !away {
                    eyes.known.extend(crate::prompts::windows_now(&id));
                }
            }
            let store_front = kind == Fg::Foreign && front_owner.0 == owner && front_owner.1;
            // the game's window minimised right after the start (an exclusive full-screen game does when the focus moves
            // while it starts) and Windows activated the launcher or a store: restore it and put it in front, twice at most
            // in the first seconds; later, or when the user went to another program, leave it alone
            if handed_at.elapsed() < UNMIN_PERIOD && (kind == Fg::Ours || store_front) && unmin.left() && win::iconic(game_hwnd) {
                // the page holds its return (its focus handler) while this goes on
                emit(&app, &id, "front", "");
                if unmin.should(Instant::now(), true) {
                    win::restore(game_hwnd);
                    let ok = activate_on_main(&app, game_hwnd);
                    crate::diag::note(&format!("stage {id}: the game window was minimised after the hand-off: restored, in front: {ok}"));
                }
                continue;
            }
            let target = if !store_front {
                None
            } else if win::shown(game_hwnd) {
                Some(game_hwnd)
            } else if tracked {
                win::game_window(&real).map(|(w, _)| w)
            } else {
                None
            };
            if front.should(Instant::now(), target.is_some_and(|t| t != fg)) {
                if let Some(t) = target {
                    let ok = activate_on_main(&app, t);
                    crate::diag::note(&format!("stage {id}: a store window was over the game, game window brought to the front: {ok}"));
                }
            }
            // the window handed to is gone and so is every other window of the game (a minimised one counts as there);
            // an untracked game has only the one window known
            let window_gone = win::window_alive(game_hwnd) == Some(false) && (!tracked || win::any_window(&real) != Some(true));
            let may_recover = handed_at.elapsed() < RECOVER_PERIOD && recovers < RECOVER_TRIES;
            match play.step(Instant::now(), kind, alive, window_gone, may_recover) {
                PlayStep::Stay => {}
                PlayStep::Cover => break true,
                PlayStep::Back(reason) => {
                    SHOWING.store(true, Ordering::SeqCst);
                    crate::background::page_seen(&app, true);
                    crate::background::leave_now(&app);
                    if kind != Fg::Ours && window_ops_allowed() {
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.set_focus();
                        }
                    }
                    come_home(&app, my);
                    step_down(&app, None);
                    // not within the time in which a game swaps its processes: it would play on without its screen mode
                    if reason == "exit"
                        && tracked
                        && !away
                        && handed_at.elapsed() >= RECOVER_PERIOD
                        && !launch.is_outside(&id)
                        && crate::sysmod::holds_display(&id)
                    {
                        display_back(&app, &id, &launch);
                        if !live() {
                            return;
                        }
                    }
                    restore_window(&app);
                    crate::diag::note(&format!("stage {id}: back ({reason})"));
                    emit(&app, &id, "back", reason);
                    if LOST.load(Ordering::SeqCst) {
                        SHOWING.store(false, Ordering::SeqCst);
                    }
                    // the store may put its own window in front now
                    if reason == "exit" && !away {
                        crate::prompts::after_play(&app, &id, &eyes.known);
                    }
                    break false;
                }
            }
        };
        if !recover {
            return;
        }
        if LOST.load(Ordering::SeqCst) {
            // no page to cover with
            return;
        }
        // the window handed to closed while the game runs (a bootstrap or splash window made way for the game's own): the
        // launch screen covers again, on top, until the real game window is in front
        recovers += 1;
        crate::diag::note(&format!("stage {id}: the window handed to closed while the game runs: covering again"));
        SHOWING.store(true, Ordering::SeqCst);
        drop(rest);
        crate::background::leave_now(&app);
        if window_ops_allowed() {
            if let Some(w) = app.get_webview_window("main") {
                win::topmost(&w, true);
            }
        }
        come_home(&app, my);
        emit(&app, &id, "cover", "");
    }
}

/// `fg` / `owner` as `win::foreground` gives them (`fg == -1` with owner 0: another program, which one cannot be told).
/// `running_hint`: the game's processes are up or Steam reports it running. `name_of`: a process's exe name.
#[allow(clippy::too_many_arguments)]
fn classify(
    fg: isize,
    owner: u32,
    ours: isize,
    me: u32,
    pids: &[u32],
    tracked: bool,
    running_hint: bool,
    name_of: &mut dyn FnMut(u32) -> Option<String>,
) -> Fg {
    if fg == 0 || fg == ours || owner == me {
        return Fg::Ours;
    }
    if owner == 0 {
        // Linux: the window system does not say which program is in front; the game took it if it runs
        return if running_hint { Fg::Game } else { Fg::Foreign };
    }
    let in_game = pids.contains(&owner);
    if !in_game && tracked {
        return Fg::Foreign;
    }
    classify_window(in_game, name_of(owner).as_deref(), win::geometry(fg))
}

/// Pure part of `classify` for another program's window. `in_game`: its process is one of the game's (followed by its
/// folder); otherwise the game cannot be followed and only a window filling its monitor, of a program that is no store,
/// shell or helper, counts.
pub fn classify_window(in_game: bool, name: Option<&str>, geometry: Option<Geometry>) -> Fg {
    let helper = name.is_some_and(is_helper_exe);
    if in_game {
        // Minecraft begins in 854 x 480, whatever the screen
        let small = geometry.is_some_and(|(w, h, _)| w >= 800 && h >= 450) && name.is_some_and(hex_store::launch::is_java);
        return match game_window_class(helper, geometry) {
            Fg::Helper if small => Fg::MaybeGame,
            k => k,
        };
    }
    let full = geometry.is_none_or(|(_, _, cover)| cover >= 0.9);
    if full && name.is_some_and(|n| !is_store_or_shell(n)) && game_window_class(helper, geometry) == Fg::Game {
        Fg::Game
    } else {
        Fg::Foreign
    }
}

#[cfg(windows)]
#[allow(unsafe_code, reason = "Win32: our own window's z-order; read-only foreground facts; the game window's activation and restore; Steam's registry value")]
mod win {
    /// Our window lies on top of a store that takes the foreground.
    pub const SWEPT_AWAY: bool = false;
    pub const MAYBE_HOLD: std::time::Duration = std::time::Duration::from_secs(12);

    pub fn ours_seen() -> bool {
        true
    }

    pub fn show_ours() {}

    use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, EnumWindows, GetForegroundWindow, GetWindowLongPtrW, GetWindowPlacement, GetWindowRect, GetWindowThreadProcessId, IsHungAppWindow,
        IsIconic, IsWindow, IsWindowVisible, SetForegroundWindow, SetWindowPos, ShowWindowAsync, GWL_STYLE, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE,
        SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SW_RESTORE, WINDOWPLACEMENT, WS_CAPTION, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_THICKFRAME,
    };

    pub fn hwnd(w: &tauri::WebviewWindow) -> isize {
        w.hwnd().map(|h| h.0 as isize).unwrap_or(0)
    }

    /// Our window topmost (launch screen) or back among normal windows.
    pub fn topmost(w: &tauri::WebviewWindow, on: bool) {
        let h = hwnd(w);
        if h == 0 {
            return;
        }
        // SAFETY: `h` is our own live top-level window; only its z-order changes.
        unsafe {
            SetWindowPos(h as HWND, if on { HWND_TOPMOST } else { HWND_NOTOPMOST }, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
        }
    }

    /// Our window right below `other` in the z-order (it loses topmost unless `other` is topmost). `other` is not changed.
    pub fn place_below(w: &tauri::WebviewWindow, other: isize) {
        let h = hwnd(w);
        if h == 0 || other == 0 {
            return;
        }
        // SAFETY: only our own window is repositioned; `other` is just the insert-after reference.
        unsafe {
            SetWindowPos(h as HWND, other as HWND, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
        }
    }

    /// The foreground window and the pid that owns it (0, 0 when there is none). Read-only.
    pub fn foreground(_: &tauri::AppHandle) -> (isize, u32) {
        // SAFETY: plain queries; the out value is a local.
        unsafe {
            let w = GetForegroundWindow();
            if w.is_null() {
                return (0, 0);
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(w, &mut pid);
            (w as isize, pid)
        }
    }

    /// The window's size and the share of its monitor it covers. Read-only.
    pub fn geometry(w: isize) -> Option<super::Geometry> {
        // SAFETY: read-only queries into locals sized for the calls.
        unsafe {
            let mut r: RECT = std::mem::zeroed();
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            if GetWindowRect(w as HWND, &mut r) == 0 || GetMonitorInfoW(MonitorFromWindow(w as HWND, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 {
                return None;
            }
            let m = mi.rcMonitor;
            let area = |l: i32, t: i32, rr: i32, b: i32| ((rr - l).max(0) as i64) * ((b - t).max(0) as i64);
            let (l, t, rr, b) = (r.left.max(m.left), r.top.max(m.top), r.right.min(m.right), r.bottom.min(m.bottom));
            let total = area(m.left, m.top, m.right, m.bottom).max(1);
            Some((r.right - r.left, r.bottom - r.top, area(l, t, rr, b) as f32 / total as f32))
        }
    }

    /// A visible, not minimised top-level window of one of `pids` (helpers left out by the caller) covering half its monitor
    /// or more (the game's own window, wherever it is in the z-order). Read-only enumeration.
    pub fn game_window(pids: &[u32]) -> Option<(isize, u32)> {
        struct Ctx<'a> {
            pids: &'a [u32],
            found: Option<(isize, u32)>,
        }
        unsafe extern "system" fn each(w: HWND, l: LPARAM) -> i32 {
            // SAFETY: `l` is the `Ctx` pointer handed to EnumWindows below, alive for the whole synchronous call.
            let ctx = unsafe { &mut *(l as *mut Ctx) };
            let mut pid = 0u32;
            // SAFETY: plain queries on a window handle the enumeration just gave us.
            unsafe {
                GetWindowThreadProcessId(w, &mut pid);
                if ctx.pids.contains(&pid) && IsWindowVisible(w) != 0 && IsIconic(w) == 0 && geometry(w as isize).is_some_and(|(_, _, c)| c >= 0.5) {
                    ctx.found = Some((w as isize, pid));
                    return 0;
                }
            }
            1
        }
        if pids.is_empty() {
            return None;
        }
        let mut ctx = Ctx { pids, found: None };
        // SAFETY: `ctx` outlives the synchronous EnumWindows call that uses the pointer.
        unsafe {
            EnumWindows(Some(each), &mut ctx as *mut Ctx as LPARAM);
        }
        ctx.found
    }
    /// The pid that owns the window (0 for a stale handle). Read-only.
    pub fn owner(w: isize) -> u32 {
        let mut pid = 0u32;
        // SAFETY: a plain query into a local.
        unsafe {
            GetWindowThreadProcessId(w as HWND, &mut pid);
        }
        pid
    }

    /// The window is a fixed dialog: a title bar, no minimise or maximise box, no sizing border (a settings dialog; splash
    /// screens have no title bar, games a minimise box or a border). Read-only.
    pub fn dialog(w: isize) -> bool {
        // SAFETY: a plain query; a stale handle answers 0.
        let style = unsafe { GetWindowLongPtrW(w as HWND, GWL_STYLE) } as u32;
        style & WS_CAPTION == WS_CAPTION && style & (WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_THICKFRAME) == 0
    }

    /// Visible, not minimised top-level windows of these processes, front to back. Read-only enumeration.
    pub fn windows_of(pids: &[u32]) -> Vec<(isize, u32)> {
        unsafe extern "system" fn each(w: HWND, l: LPARAM) -> i32 {
            // SAFETY: `l` is the `(pids, out)` pointer handed to EnumWindows below, alive for the whole synchronous call.
            let ctx = unsafe { &mut *(l as *mut (&[u32], Vec<(isize, u32)>)) };
            let mut pid = 0u32;
            // SAFETY: plain queries on a window handle the enumeration just gave us.
            unsafe {
                GetWindowThreadProcessId(w, &mut pid);
                if ctx.0.contains(&pid) && IsWindowVisible(w) != 0 && IsIconic(w) == 0 && ctx.1.len() < 64 {
                    ctx.1.push((w as isize, pid));
                }
            }
            1
        }
        if pids.is_empty() {
            return Vec::new();
        }
        let mut ctx: (&[u32], Vec<(isize, u32)>) = (pids, Vec::new());
        // SAFETY: `ctx` outlives the synchronous EnumWindows call that uses the pointer.
        unsafe {
            EnumWindows(Some(each), &mut ctx as *mut (&[u32], Vec<(isize, u32)>) as LPARAM);
        }
        ctx.1
    }

    /// A visible but minimised top-level window of one of `pids` whose restored size covers half its monitor or more (the
    /// game's own window, minimised). Read-only enumeration.
    pub fn iconic_game_window(pids: &[u32]) -> Option<(isize, u32)> {
        unsafe extern "system" fn each(w: HWND, l: LPARAM) -> i32 {
            // SAFETY: `l` is the `(pids, found)` pointer handed to EnumWindows below, alive for the whole synchronous call.
            let ctx = unsafe { &mut *(l as *mut (&[u32], Option<(isize, u32)>)) };
            let mut pid = 0u32;
            // SAFETY: plain queries on a window handle the enumeration just gave us; the placement goes into a local.
            unsafe {
                GetWindowThreadProcessId(w, &mut pid);
                if !ctx.0.contains(&pid) || IsWindowVisible(w) == 0 || IsIconic(w) == 0 {
                    return 1;
                }
                let mut wp: WINDOWPLACEMENT = std::mem::zeroed();
                wp.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
                let mut mi: MONITORINFO = std::mem::zeroed();
                mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
                if GetWindowPlacement(w, &mut wp) == 0 || GetMonitorInfoW(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 {
                    return 1;
                }
                // the restored rectangle is in work-area coordinates: compare it with the work area
                let (r, m) = (wp.rcNormalPosition, mi.rcWork);
                let area = |a: &RECT| ((a.right - a.left).max(0) as i64) * ((a.bottom - a.top).max(0) as i64);
                if area(&r) * 2 >= area(&m).max(1) {
                    ctx.1 = Some((w as isize, pid));
                    return 0;
                }
            }
            1
        }
        if pids.is_empty() {
            return None;
        }
        let mut ctx: (&[u32], Option<(isize, u32)>) = (pids, None);
        // SAFETY: `ctx` outlives the synchronous EnumWindows call that uses the pointer.
        unsafe {
            EnumWindows(Some(each), &mut ctx as *mut (&[u32], Option<(isize, u32)>) as LPARAM);
        }
        ctx.1
    }

    /// The window exists and is minimised. Read-only.
    pub fn iconic(w: isize) -> bool {
        // SAFETY: plain queries; a stale handle answers false.
        w != 0 && unsafe { IsWindow(w as HWND) != 0 && IsIconic(w as HWND) != 0 }
    }

    /// The game's minimised window back to its size (as a click on its taskbar button does). Window-only: asynchronous, so
    /// a busy game never blocks us; no process is opened.
    pub fn restore(w: isize) {
        // SAFETY: a window message posted to a window the enumeration identified as the game's.
        unsafe {
            ShowWindowAsync(w as HWND, SW_RESTORE);
        }
    }

    /// The window exists, is visible and not minimised. Read-only.
    pub fn shown(w: isize) -> bool {
        // SAFETY: plain queries; a stale handle just answers false.
        w != 0 && unsafe { IsWindow(w as HWND) != 0 && IsWindowVisible(w as HWND) != 0 && IsIconic(w as HWND) == 0 }
    }

    /// The game's window to the front, the way Alt+Tab does it: with the foreground window's input shared with ours for the
    /// moment (Windows lets only the foreground's input owner hand the foreground over), `BringWindowToTop` then
    /// `SetForegroundWindow`; neither alone is accepted. No window is moved, resized, restyled or sent input; no process is
    /// opened. Runs on the UI thread.
    pub fn activate(w: isize) {
        // SAFETY: thread and window queries plus the activation of a window the enumeration identified as the game's; the
        // input attachment is undone right away.
        unsafe {
            // shared input and the change of order both wait for the other program, and this is the UI thread
            if IsHungAppWindow(w as HWND) != 0 || IsHungAppWindow(GetForegroundWindow()) != 0 {
                return;
            }
            let fg = GetForegroundWindow();
            let fg_thread = GetWindowThreadProcessId(fg, std::ptr::null_mut());
            let me = GetCurrentThreadId();
            let attached = fg_thread != 0 && fg_thread != me && AttachThreadInput(me, fg_thread, 1) != 0;
            BringWindowToTop(w as HWND);
            SetForegroundWindow(w as HWND);
            if attached {
                AttachThreadInput(me, fg_thread, 0);
            }
        }
    }

    /// The window holds the foreground. Read-only.
    pub fn is_foreground(w: isize) -> bool {
        // SAFETY: a plain query.
        unsafe { GetForegroundWindow() as isize == w }
    }

    /// Any visible top-level window (minimised too) of these processes; `None` without processes. Read-only.
    pub fn any_window(pids: &[u32]) -> Option<bool> {
        unsafe extern "system" fn each(w: HWND, l: LPARAM) -> i32 {
            // SAFETY: `l` is the `(pids, found)` pointer handed to EnumWindows below, alive for the whole synchronous call.
            let ctx = unsafe { &mut *(l as *mut (&[u32], bool)) };
            let mut pid = 0u32;
            // SAFETY: plain queries on a window handle the enumeration just gave us.
            unsafe {
                GetWindowThreadProcessId(w, &mut pid);
                if ctx.0.contains(&pid) && IsWindowVisible(w) != 0 {
                    ctx.1 = true;
                    return 0;
                }
            }
            1
        }
        if pids.is_empty() {
            return None;
        }
        let mut ctx: (&[u32], bool) = (pids, false);
        // SAFETY: `ctx` outlives the synchronous EnumWindows call that uses the pointer.
        unsafe {
            EnumWindows(Some(each), &mut ctx as *mut (&[u32], bool) as LPARAM);
        }
        Some(ctx.1)
    }

    /// The window still exists and is visible (the game closed when it is gone). Read-only.
    pub fn window_alive(w: isize) -> Option<bool> {
        if w == 0 {
            return None;
        }
        // SAFETY: plain queries; a stale handle just answers false.
        Some(unsafe { IsWindow(w as HWND) != 0 && IsWindowVisible(w as HWND) != 0 })
    }
}

/// macOS: our window goes on top through Tauri; the windows of others are read from the system's list (owner, size and place, which
/// needs no permission) and brought forward as a click on their Dock icon does it. A window on another Space cannot be told from a
/// minimised or a hidden one, so none is called minimised, and a game's window counts wherever it is: Hex in full screen has a Space of
/// its own, on which no other window ever shows.
#[cfg(target_os = "macos")]
mod win {
    use hex_platform::clientwin_macos as desk;
    use tauri::Manager;

    /// The Space of whoever comes forward is shown, and ours with the launch screen is gone.
    pub const SWEPT_AWAY: bool = true;
    /// Many games play in a window here, and a splash of that size is rare.
    pub const MAYBE_HOLD: std::time::Duration = std::time::Duration::from_secs(3);
    /// Another program is in front and shows no window (yet).
    const NO_WINDOW: isize = -2;

    pub fn hwnd(_: &tauri::WebviewWindow) -> isize {
        0
    }

    pub fn topmost(w: &tauri::WebviewWindow, on: bool) {
        let _ = w.set_always_on_top(on);
    }

    /// Our window cannot be ordered below another program's: it just stops being on top.
    pub fn place_below(w: &tauri::WebviewWindow, _: isize) {
        let _ = w.set_always_on_top(false);
    }

    /// `(0, 0)`: our window is in front, or nothing is.
    pub fn foreground(app: &tauri::AppHandle) -> (isize, u32) {
        if app.get_webview_window("main").and_then(|w| w.is_focused().ok()).unwrap_or(false) {
            return (0, 0);
        }
        match desk::game_front() {
            None => (0, 0),
            Some(f) if f.pid == std::process::id() => (0, 0),
            Some(f) if f.id == 0 => (NO_WINDOW, f.pid),
            Some(f) => (f.id as isize, f.pid),
        }
    }

    fn window(w: isize) -> Option<desk::GameWindow> {
        u64::try_from(w).ok().filter(|w| *w != 0).and_then(desk::game_window)
    }

    /// Of a program without a window: nothing. It is no game yet, whatever it is.
    pub fn geometry(w: isize) -> Option<super::Geometry> {
        if w == NO_WINDOW {
            return Some((0, 0, 0.0));
        }
        window(w).map(|w| (w.width, w.height, w.cover))
    }

    pub fn game_window(pids: &[u32]) -> Option<(isize, u32)> {
        desk::game_windows(pids).iter().find(|w| w.cover >= 0.5).map(|w| (w.id as isize, w.pid))
    }

    pub fn window_alive(w: isize) -> Option<bool> {
        (w > 0).then(|| window(w).is_some())
    }

    pub fn any_window(pids: &[u32]) -> Option<bool> {
        (!pids.is_empty()).then(|| !desk::game_windows(pids).is_empty())
    }

    pub fn shown(w: isize) -> bool {
        window(w).is_some()
    }

    pub fn owner(w: isize) -> u32 {
        window(w).map_or(0, |w| w.pid)
    }

    /// Our big window is on the Space the user looks at.
    pub fn ours_seen() -> bool {
        desk::seen_big(std::process::id())
    }

    /// Main thread.
    pub fn show_ours() {
        desk::show_own_space();
    }

    /// The buttons of another program's window are not told.
    pub fn dialog(_: isize) -> bool {
        false
    }

    pub fn windows_of(pids: &[u32]) -> Vec<(isize, u32)> {
        desk::game_windows(pids).iter().map(|w| (w.id as isize, w.pid)).collect()
    }

    pub fn iconic_game_window(_: &[u32]) -> Option<(isize, u32)> {
        None
    }

    pub fn iconic(_: isize) -> bool {
        false
    }

    pub fn restore(_: isize) {}

    pub fn activate(w: isize) {
        if let Ok(id) = u64::try_from(w) {
            desk::ask_forward(id);
        }
    }

    /// The whole program comes forward, so any window of it will do.
    pub fn is_foreground(w: isize) -> bool {
        let pid = owner(w);
        pid != 0 && desk::game_front().is_some_and(|f| f.pid == pid)
    }
}

/// Linux: the window is put on top through Tauri (always on top, full screen); which program is in front shows only from our own
/// window's focus (X11 and Wayland do not tell a sandboxed app reliably); Steam's running game from its `registry.vdf`.
#[cfg(not(any(windows, target_os = "macos")))]
mod win {
    use tauri::Manager;

    pub const SWEPT_AWAY: bool = false;
    pub const MAYBE_HOLD: std::time::Duration = std::time::Duration::from_secs(12);

    pub fn ours_seen() -> bool {
        true
    }

    pub fn show_ours() {}

    pub fn hwnd(_: &tauri::WebviewWindow) -> isize {
        0
    }

    pub fn topmost(w: &tauri::WebviewWindow, on: bool) {
        let _ = w.set_always_on_top(on);
    }

    /// Other windows cannot be ordered against here: we just stop being on top (the game is in front already).
    pub fn place_below(w: &tauri::WebviewWindow, _: isize) {
        let _ = w.set_always_on_top(false);
    }

    /// `(0, 0)`: our window is in front. `(-1, 0)`: another program (unknown which) has the focus.
    pub fn foreground(app: &tauri::AppHandle) -> (isize, u32) {
        let ours = app.get_webview_window("main").and_then(|w| w.is_focused().ok()).unwrap_or(false);
        if ours {
            (0, 0)
        } else {
            (-1, 0)
        }
    }

    /// No way to measure another app's window here: unknown.
    pub fn geometry(_: isize) -> Option<super::Geometry> {
        None
    }

    pub fn game_window(_: &[u32]) -> Option<(isize, u32)> {
        None
    }

    pub fn window_alive(_: isize) -> Option<bool> {
        None
    }

    pub fn any_window(_: &[u32]) -> Option<bool> {
        None
    }

    pub fn shown(_: isize) -> bool {
        false
    }

    pub fn owner(_: isize) -> u32 {
        0
    }

    pub fn dialog(_: isize) -> bool {
        false
    }

    pub fn windows_of(_: &[u32]) -> Vec<(isize, u32)> {
        Vec::new()
    }

    pub fn iconic_game_window(_: &[u32]) -> Option<(isize, u32)> {
        None
    }

    pub fn iconic(_: isize) -> bool {
        false
    }

    pub fn restore(_: isize) {}

    pub fn activate(_: isize) {}

    pub fn is_foreground(_: isize) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const L: Limits =
        Limits { total: Duration::from_secs(60), foreign: Duration::from_secs(10), gone: Duration::from_secs(1), gone_other: Duration::from_secs(5) };

    fn at(t0: Instant, ms: u64) -> Instant {
        t0 + Duration::from_millis(ms)
    }

    #[test]
    fn a_store_without_a_question_gives_the_screen_back_and_one_that_insists_keeps_it() {
        let (t0, mut r) = (Instant::now(), Retake::default());
        let at = |ms| t0 + Duration::from_millis(ms);
        assert!(!r.step(at(0), true) && !r.step(at(200), true), "a moment is no matter");
        assert!(r.step(at(300), true) && !r.step(at(400), true));
        assert!(!r.step(at(500), false) && !r.step(at(1900), true));
        assert!(r.step(at(2200), true) && r.step(at(3700), true));
        assert!(!r.step(at(20_000), true), "then its window stays");
    }

    #[test]
    fn cover_hands_off_to_the_game_window() {
        let t0 = Instant::now();
        let mut c = Cover::new(L, t0);
        assert_eq!(c.step(at(t0, 100), Fg::Ours, true), CoverStep::Wait);
        // Steam's "launching" box in front for 3 s: still covered
        assert_eq!(c.step(at(t0, 1300), Fg::Foreign, true), CoverStep::Wait);
        assert_eq!(c.step(at(t0, 4300), Fg::Foreign, true), CoverStep::Wait);
        assert_eq!(c.step(at(t0, 4800), Fg::Game, true), CoverStep::HandOff);
    }

    #[test]
    fn cover_gives_up_on_a_store_window_that_stays_or_on_timeout_or_stop() {
        let t0 = Instant::now();
        let mut c = Cover::new(L, t0);
        assert_eq!(c.step(at(t0, 1000), Fg::Foreign, true), CoverStep::Wait);
        assert_eq!(c.step(at(t0, 10_999), Fg::Foreign, true), CoverStep::Wait);
        assert_eq!(c.step(at(t0, 11_000), Fg::Foreign, true), CoverStep::GiveUp("foreign"));
        // the foreign time restarts when the window goes away
        let mut c = Cover::new(L, t0);
        assert_eq!(c.step(at(t0, 1000), Fg::Foreign, true), CoverStep::Wait);
        assert_eq!(c.step(at(t0, 9000), Fg::Ours, true), CoverStep::Wait);
        assert_eq!(c.step(at(t0, 15_000), Fg::Foreign, true), CoverStep::Wait);
        assert_eq!(c.step(at(t0, 60_000), Fg::Ours, true), CoverStep::GiveUp("timeout"));
        // the screen starts a moment before `play`: not active yet is no stop, active and then not is
        let mut c = Cover::new(L, t0);
        assert_eq!(c.step(at(t0, 10), Fg::Ours, false), CoverStep::Wait);
        assert_eq!(c.step(at(t0, 300), Fg::Ours, true), CoverStep::Wait);
        assert_eq!(c.step(at(t0, 500), Fg::Ours, false), CoverStep::GiveUp("stopped"));
        let mut c = Cover::new(L, t0);
        assert_eq!(c.step(at(t0, 5000), Fg::Ours, false), CoverStep::GiveUp("stopped"), "play never started");
        // a game window wins even when the launch already ended (an untracked launch stops after 15 s)
        assert_eq!(Cover::new(L, t0).step(at(t0, 500), Fg::Game, false), CoverStep::HandOff);
    }

    #[test]
    fn a_game_window_under_the_launch_screen_is_let_through() {
        let t0 = Instant::now();
        let mut b = Behind::default();
        assert!(!b.step(at(t0, 0), Fg::Ours, Some(1)));
        assert!(!b.step(at(t0, 900), Fg::Ours, Some(1)));
        assert!(b.step(at(t0, 1000), Fg::Ours, Some(1)), "only our own window is in the way");
        // a splash that makes way for the game's window starts the clock again
        let mut b = Behind::default();
        assert!(!b.step(at(t0, 0), Fg::Ours, Some(1)));
        assert!(!b.step(at(t0, 900), Fg::Ours, Some(2)));
        assert!(!b.step(at(t0, 1800), Fg::Ours, Some(2)));
        assert!(b.step(at(t0, 1900), Fg::Ours, Some(2)));
        // a store window in front: three seconds as before, and one of ours after it has gone
        let mut b = Behind::default();
        assert!(!b.step(at(t0, 0), Fg::Foreign, Some(1)));
        assert!(!b.step(at(t0, 2900), Fg::Foreign, Some(1)));
        assert!(b.step(at(t0, 3000), Fg::Foreign, Some(1)));
        let mut b = Behind::default();
        assert!(!b.step(at(t0, 0), Fg::Foreign, Some(1)));
        assert!(!b.step(at(t0, 1500), Fg::Ours, Some(1)));
        assert!(!b.step(at(t0, 2000), Fg::Foreign, Some(1)), "it came again");
        assert!(!b.step(at(t0, 2100), Fg::Ours, Some(1)));
        assert!(b.step(at(t0, 3000), Fg::Ours, Some(1)), "never later than before");
        // the window went away
        assert!(!b.step(at(t0, 3100), Fg::Ours, None));
        assert!(!b.step(at(t0, 3200), Fg::Ours, Some(1)));
    }

    #[test]
    fn the_bell_does_not_take_the_first_moment_for_a_return() {
        // the only test that rings it: the bell is one for the program
        came_forward();
        forget_bell();
        let from = Instant::now();
        play_pause(PLAY_LOOK);
        assert!(from.elapsed() >= PLAY_LOOK, "the focus of the launch screen itself: {:?}", from.elapsed());
        came_forward();
        let from = Instant::now();
        play_pause(Duration::from_secs(60));
        assert!(from.elapsed() >= SETTLE, "one window of the game made way for the next: {:?}", from.elapsed());
        assert!(from.elapsed() < Duration::from_secs(20), "however long the pause: {:?}", from.elapsed());
        window_came_forward();
        let from = Instant::now();
        play_pause(Duration::from_secs(60));
        assert!(from.elapsed() >= SETTLE_WINDOW, "a game that makes its window anew: {:?}", from.elapsed());
    }

    #[test]
    fn beside_a_game_that_plays_there_is_little_to_look_at() {
        let hour = Duration::from_secs(3600);
        assert_eq!(play_look(true, hour, true), PLAY_REST);
        for (settled, since, told, why) in [
            (false, hour, true, "its window is gone or minimised, or Hex is in front: the end may be near"),
            (true, FRONT_PERIOD, true, "a store's window may still sit over it"),
            (true, hour, false, "nobody tells when Hex comes to the front"),
        ] {
            assert_eq!(play_look(settled, since, told), PLAY_LOOK, "{why}");
        }
        assert!(FRONT_PERIOD >= RECOVER_PERIOD && FRONT_PERIOD >= UNMIN_PERIOD, "all of the first minute's work is over then");
    }

    #[test]
    fn what_comes_after_a_game_is_not_its_restart() {
        assert!(plays("eldenring.exe") && plays("Cyberpunk2077.exe"));
        for left in ["REDprelauncher.exe", "GameLauncher.exe", "UnityCrashHandler64.exe", "EasyAntiCheat_EOS.exe"] {
            assert!(!plays(left), "{left}");
        }
    }

    #[test]
    fn play_ends_on_exit_or_when_the_user_comes_back() {
        let t0 = Instant::now();
        // Steam: RunningAppID back to 0 for `gone`
        let mut p = Play::new(L, true);
        assert_eq!(p.step(at(t0, 0), Fg::Foreign, true, false, true), PlayStep::Stay);
        assert_eq!(p.step(at(t0, 100), Fg::Foreign, false, false, true), PlayStep::Stay);
        assert_eq!(p.step(at(t0, 600), Fg::Foreign, true, true, true), PlayStep::Stay, "window gone, Steam still runs it: no exit");
        assert_eq!(p.step(at(t0, 700), Fg::Foreign, false, true, true), PlayStep::Stay);
        assert_eq!(p.step(at(t0, 1700), Fg::Foreign, false, true, true), PlayStep::Back("exit"));
        // other stores: no game process for `gone_other`; a gap from a bootstrap exe handing over is no exit
        let mut p = Play::new(L, false);
        assert_eq!(p.step(at(t0, 0), Fg::Foreign, false, true, true), PlayStep::Stay);
        assert_eq!(p.step(at(t0, 3000), Fg::Foreign, true, false, true), PlayStep::Stay, "the real exe is up");
        assert_eq!(p.step(at(t0, 4000), Fg::Foreign, false, true, true), PlayStep::Stay);
        assert_eq!(p.step(at(t0, 8900), Fg::Foreign, false, true, true), PlayStep::Stay);
        assert_eq!(p.step(at(t0, 9000), Fg::Foreign, false, true, true), PlayStep::Back("exit"));
        // the launcher came to the front: the game closed (Windows activated us) or the user switched over
        assert_eq!(Play::new(L, true).step(at(t0, 0), Fg::Ours, false, true, true), PlayStep::Back("exit"));
        assert_eq!(Play::new(L, true).step(at(t0, 0), Fg::Ours, true, false, true), PlayStep::Back("focus"));
        assert_eq!(Play::new(L, true).step(at(t0, 0), Fg::Ours, true, true, false), PlayStep::Back("exit"), "late: the store still lists it");
        // soon after the hand-off the window handed to closed while the game runs: cover again, not back
        assert_eq!(Play::new(L, true).step(at(t0, 0), Fg::Ours, true, true, true), PlayStep::Cover);
    }

    #[test]
    fn helpers_and_small_windows_are_not_the_game_window() {
        for n in [
            "Marathon_BE.exe",
            "BEService.exe",
            "BEService_x64.exe",
            "EasyAntiCheat_EOS.exe",
            "start_protected_game.exe",
            "FortniteClient-Win64-Shipping_EAC_EOS.exe",
            "FortniteLauncher.exe",
            "CrashReportClient.exe",
            "vgtray.exe",
            "UnrealCEFSubProcess.exe",
            "VC_redist.x64.exe",
        ] {
            assert!(is_helper_exe(n), "{n}");
        }
        for n in ["Marathon.exe", "Remnant2-Win64-Shipping.exe", "FortniteClient-Win64-Shipping.exe", "VALORANT-Win64-Shipping.exe", "bf.exe"] {
            assert!(!is_helper_exe(n), "{n}");
        }
        let full = Some((3840, 2160, 1.0));
        // the "BattlEye Launcher" box (~400x170) of a game followed by its folder: kept under the screen by size and by name
        assert_eq!(classify_window(true, Some("Marathon_BE.exe"), Some((400, 170, 0.008))), Fg::Helper);
        assert_eq!(classify_window(true, Some("Marathon.exe"), Some((400, 170, 0.008))), Fg::Helper);
        assert_eq!(classify_window(true, Some("Marathon_BE.exe"), full), Fg::Helper);
        assert_eq!(classify_window(true, Some("Marathon.exe"), full), Fg::Game);
        // a 1200x675 EAC splash on a 4K monitor; a windowed game on 1080p
        assert_eq!(classify_window(true, Some("FortniteClient-Win64-Shipping.exe"), Some((1200, 675, 0.098))), Fg::MaybeGame);
        assert_eq!(classify_window(true, Some("Game.exe"), Some((1280, 720, 0.44))), Fg::MaybeGame);
        assert_eq!(classify_window(true, Some("Game.exe"), Some((2560, 1440, 0.44))), Fg::MaybeGame);
        assert_eq!(classify_window(true, Some("Game.exe"), Some((2560, 1440, 0.6))), Fg::Game);
        // a game not followed by its folder: only a full-screen window of a program that is no store, shell or helper
        assert_eq!(classify_window(false, Some("Game.exe"), full), Fg::Game);
        assert_eq!(classify_window(false, Some("Game.exe"), Some((2560, 1440, 0.6))), Fg::Foreign);
        assert_eq!(classify_window(false, Some("steamwebhelper.exe"), full), Fg::Foreign);
        assert_eq!(classify_window(false, Some("start_protected_game.exe"), full), Fg::Foreign);
        // macOS / Linux: the size is unknown
        assert_eq!(classify_window(true, Some("Game"), None), Fg::Game);
    }

    /// The owner's Marathon log on 0.4.7: the BattlEye Launcher box was handed to, it closed when the game started, and the
    /// launcher came back over the starting game. Now the box keeps the screen up and the game window gets the hand-off.
    #[test]
    fn marathon_battleye_launcher_then_game() {
        let t0 = Instant::now();
        let be = classify_window(true, Some("Marathon_BE.exe"), Some((400, 170, 0.008)));
        let mut c = Cover::new(L, t0);
        assert_eq!(c.step(at(t0, 500), Fg::Ours, true), CoverStep::Wait);
        assert_eq!(c.step(at(t0, 1800), Fg::Foreign, true), CoverStep::Wait, "Steam's launching box");
        assert_eq!(c.step(at(t0, 3076), be, true), CoverStep::Wait, "the BattlEye Launcher box");
        assert_eq!(c.step(at(t0, 15_000), be, true), CoverStep::Wait, "a slow BattlEye update is no foreign window to give up on");
        assert_eq!(c.step(at(t0, 16_000), Fg::Ours, true), CoverStep::Wait, "the box closed: RunningAppID says the game starts");
        assert_eq!(c.step(at(t0, 18_000), classify_window(true, Some("Marathon.exe"), Some((3840, 2160, 1.0))), true), CoverStep::HandOff);
        // had a bootstrap window been handed to after all: it closes, Windows activates the launcher, Steam still runs the
        // game -> cover again instead of "back (exit)"
        let mut p = Play::new(L, true);
        assert_eq!(p.step(at(t0, 3000), Fg::Foreign, true, false, true), PlayStep::Stay);
        assert_eq!(p.step(at(t0, 6061), Fg::Ours, true, true, true), PlayStep::Cover);
    }

    /// Fortnite-like: an EAC splash (mid-sized, ~8 s; two thirds of the hold of this system) of the game's processes, then the
    /// full-screen game window.
    #[test]
    fn eac_splash_then_game() {
        let t0 = Instant::now();
        let hold = MAYBE_HOLD.as_millis() as u64;
        let splash = classify_window(true, Some("FortniteClient-Win64-Shipping.exe"), Some((1200, 675, 0.098)));
        let mut c = Cover::new(L, t0);
        assert_eq!(c.step(at(t0, 2000), Fg::Foreign, true), CoverStep::Wait, "the Epic launcher");
        assert_eq!(c.step(at(t0, 4000), splash, true), CoverStep::Wait);
        assert_eq!(c.step(at(t0, 4000 + hold * 2 / 3), splash, true), CoverStep::Wait, "8 s of 12 of splash: still covered");
        assert_eq!(c.step(at(t0, 4500 + hold * 2 / 3), Fg::Game, true), CoverStep::HandOff);
        // a mid-sized window that stays in front is a windowed game
        let mut c = Cover::new(L, t0);
        assert_eq!(c.step(at(t0, 1000), Fg::MaybeGame, true), CoverStep::Wait);
        assert_eq!(c.step(at(t0, 1000 + hold), Fg::MaybeGame, true), CoverStep::HandOff);
        // ... the splash's game exe swap leaves no process gap long enough to count as an exit (non-Steam)
        let mut p = Play::new(L, false);
        assert_eq!(p.step(at(t0, 0), Fg::Foreign, false, true, true), PlayStep::Stay);
        assert_eq!(p.step(at(t0, 2000), Fg::Foreign, true, false, true), PlayStep::Stay);
    }

    /// Fallout 4 from Steam: Fallout4Launcher.exe shows its window with Play; the launch screen goes below it (no timeout while
    /// the user is in it); Play closes it, the screen covers again, Fallout4.exe's window gets the hand-off.
    #[test]
    fn fallout4_prelauncher_then_game() {
        let t0 = Instant::now();
        let geo = Some((1024, 640, 0.08));
        let launcher = prelauncher_kind(true, Some("Fallout4Launcher.exe"), geo, false);
        assert_eq!(launcher, Some(PreKind::Known));
        assert_eq!(classify_window(true, Some("Fallout4Launcher.exe"), geo), Fg::Helper, "never the game window");
        let (mut c, mut p) = (Cover::new(L, t0), Pre::new());
        let w = 0x1234;
        assert_eq!(c.step(at(t0, 1500), Fg::Foreign, true), CoverStep::Wait, "Steam's launching box");
        assert_eq!(p.step(at(t0, 2000), launcher.map(|k| (w, k)), false, false), PreStep::Wait);
        assert_eq!(p.step(at(t0, 2400), launcher.map(|k| (w, k)), false, false), PreStep::Lift(w, PreKind::Known));
        assert!(p.is_up());
        // the user takes their time in the launcher's settings: no timeout
        for s in [10_000, 100_000, 200_000] {
            assert_eq!(p.step(at(t0, s), None, true, false), PreStep::Keep(w));
            c.rest(at(t0, s));
            assert_eq!(c.step(at(t0, s + 50), Fg::Helper, true), CoverStep::Wait);
        }
        // Play: the launcher window closes, the game loads under the launch screen, then its window takes the foreground
        assert_eq!(p.step(at(t0, 201_000), None, false, false), PreStep::Drop);
        assert_eq!(c.step(at(t0, 201_000), Fg::Ours, true), CoverStep::Wait);
        let game = classify_window(true, Some("Fallout4.exe"), Some((2560, 1440, 1.0)));
        assert_eq!(c.step(at(t0, 206_000), game, true), CoverStep::HandOff);
        // closing the launcher without Play stops the launch (Steam no longer runs it): back
        let (mut c, mut p) = (Cover::new(L, t0), Pre::new());
        assert_eq!(c.step(at(t0, 300), Fg::Helper, true), CoverStep::Wait);
        p.step(at(t0, 300), Some((w, PreKind::Known)), false, false);
        assert!(matches!(p.step(at(t0, 800), Some((w, PreKind::Known)), false, false), PreStep::Lift(..)));
        assert_eq!(p.step(at(t0, 5000), None, false, false), PreStep::Drop);
        assert_eq!(c.step(at(t0, 6000), Fg::Ours, false), CoverStep::GiveUp("stopped"));
    }

    #[test]
    fn a_window_vouches_only_for_the_game_itself() {
        assert!(known_game(&[7, 8], 7, Some("Game.exe")) && known_game(&[7], 7, None));
        // what is left or opens before it, and a program that is not the game's
        assert!(!known_game(&[7], 7, Some("REDprelauncher.exe")) && !known_game(&[7], 7, Some("CrashReportClient.exe")));
        assert!(!known_game(&[7], 9, Some("Game.exe")) && !known_game(&[], 7, Some("Game.exe")));
    }

    /// Cyberpunk 2077 / The Witcher 3: REDprelauncher.exe, then the game's window; and a big game window that is up already
    /// drops the pre-launcher phase at once.
    #[test]
    fn red_prelauncher_then_game() {
        let t0 = Instant::now();
        for n in ["REDprelauncher.exe", "SkyrimSELauncher.exe", "LariLauncher.exe", "Morrowind Launcher.exe", "dowser.exe"] {
            assert_eq!(prelauncher_kind(true, Some(n), Some((1280, 720, 0.11)), false), Some(PreKind::Known), "{n}");
        }
        // REDlauncher on a small or scaled screen covers most of it, and lives outside the game folder like Paradox's
        assert_eq!(prelauncher_kind(false, Some("REDlauncher.exe"), Some((1280, 760, 0.93)), false), Some(PreKind::Known));
        assert_eq!(classify_window(true, Some("REDprelauncher.exe"), Some((1280, 760, 0.93))), Fg::Helper, "never the game window");
        assert_eq!(prelauncher_kind(false, Some("dowser.exe"), Some((1280, 720, 0.11)), true), Some(PreKind::Known));
        let mut p = Pre::new();
        let w = 7;
        assert_eq!(p.step(at(t0, 100), Some((w, PreKind::Known)), false, false), PreStep::Wait);
        assert_eq!(p.step(at(t0, 600), Some((w, PreKind::Known)), false, false), PreStep::Lift(w, PreKind::Known));
        assert_eq!(p.step(at(t0, 9000), Some((w, PreKind::Known)), true, true), PreStep::Drop, "Cyberpunk2077.exe's window is up");
        assert!(!p.is_up() && p.was_up());
        p.forget();
        assert!(!p.was_up(), "only until the hand-off");
        assert_eq!(p.step(at(t0, 9100), None, false, true), PreStep::Wait);
        // another launcher-like window of the game's folder (no known name) waits 2 s in front first
        let g = prelauncher_kind(true, Some("TaleWorlds.MountAndBlade.Launcher.exe"), Some((1100, 650, 0.1)), false);
        assert_eq!(g, Some(PreKind::Generic));
        let mut p = Pre::new();
        assert_eq!(p.step(at(t0, 0), g.map(|k| (9, k)), false, false), PreStep::Wait);
        assert_eq!(p.step(at(t0, 1900), g.map(|k| (9, k)), false, false), PreStep::Wait);
        assert_eq!(p.step(at(t0, 2000), g.map(|k| (9, k)), false, false), PreStep::Lift(9, PreKind::Generic));
        // a settings dialog of the game's own exe (title bar); a windowed game is no pre-launcher
        assert_eq!(prelauncher_kind(true, Some("Game.exe"), Some((640, 480, 0.05)), true), Some(PreKind::Generic));
        assert_eq!(prelauncher_kind(true, Some("Game.exe"), Some((1280, 720, 0.44)), true), None);
        assert_eq!(prelauncher_kind(true, Some("Game.exe"), Some((800, 600, 0.06)), false), None, "a small windowed game (minimise box) is no dialog");
        assert_eq!(prelauncher_kind(true, Some("Game.exe"), Some((2560, 1440, 1.0)), true), None);
    }

    /// The BattlEye / EAC boxes and splash screens never make the screen jump: they stay under it.
    #[test]
    fn anticheat_boxes_and_splashes_stay_under() {
        for (n, geo, cap) in [
            ("Marathon_BE.exe", (400, 170, 0.008), false),
            ("Marathon_BE.exe", (800, 500, 0.05), true),
            ("BEService.exe", (800, 500, 0.05), true),
            ("start_protected_game.exe", (800, 500, 0.05), true),
            ("EasyAntiCheat_EOS_Setup.exe", (700, 500, 0.05), true),
            ("CrashReportClient.exe", (900, 600, 0.06), true),
            // a splash of the game's own exe (no title bar), a tiny bootstrap box
            ("Game.exe", (800, 450, 0.05), false),
            ("FortniteLauncher.exe", (240, 120, 0.003), false),
            // Steam's own windows are no pre-launcher (without launch arguments)
            ("steamwebhelper.exe", (900, 600, 0.06), true),
        ] {
            assert_eq!(prelauncher_kind(true, Some(n), Some(geo), cap), None, "{n}");
        }
        assert_eq!(prelauncher_kind(true, Some("Fallout4Launcher.exe"), None, true), None, "macOS / Linux: never");
        // the Marathon flow is as before: the box keeps the screen up, the game window gets the hand-off
        let t0 = Instant::now();
        let (mut c, mut p) = (Cover::new(L, t0), Pre::new());
        let be = classify_window(true, Some("Marathon_BE.exe"), Some((400, 170, 0.008)));
        for s in [3076, 9000, 15_000] {
            assert_eq!(
                p.step(at(t0, s), prelauncher_kind(true, Some("Marathon_BE.exe"), Some((400, 170, 0.008)), false).map(|k| (1, k)), false, false),
                PreStep::Wait
            );
            assert_eq!(c.step(at(t0, s), be, true), CoverStep::Wait);
        }
        assert!(!p.was_up());
        assert_eq!(c.step(at(t0, 18_000), classify_window(true, Some("Marathon.exe"), Some((3840, 2160, 1.0))), true), CoverStep::HandOff);
    }

    /// Steam asks about launch arguments (`steam://run`): its window goes above the screen once, then the game starts.
    #[test]
    fn a_packaged_game_that_cannot_start_shows_its_question() {
        let boxed = Some((420, 180, 0.03));
        // the subscription ran out: Windows' own box comes from the game's folder and wants the user
        assert_eq!(prelauncher_kind(true, Some("GameLaunchHelper.exe"), boxed, true), Some(PreKind::Generic));
        assert_eq!(prelauncher_kind(false, Some("GameLaunchHelper.exe"), boxed, true), None, "another game's");
        assert_eq!(prelauncher_kind(true, Some("EasyAntiCheat_EOS.exe"), boxed, true), None);
        assert_eq!(classify_window(true, Some("gamelaunchhelper.exe"), Some((1920, 1080, 1.0))), Fg::Helper, "never the game");
    }

    #[test]
    fn minecrafts_small_window_is_a_game_that_stays() {
        const JAVA: &str = if cfg!(windows) { "javaw.exe" } else { "java" };
        assert_eq!(classify_window(true, Some(JAVA), Some((870, 519, 0.21))), Fg::MaybeGame);
        assert_eq!(classify_window(true, Some(JAVA), Some((500, 300, 0.07))), Fg::Helper, "a loader's note");
        assert_eq!(classify_window(true, Some("game.exe"), Some((870, 519, 0.21))), Fg::Helper);
        assert_eq!(classify_window(false, Some(JAVA), Some((870, 519, 0.21))), Fg::Foreign);
    }

    /// Rockstar's, EA's and the smaller clients were not known here, and a Steam game that starts through one of them kept its question covered.
    #[test]
    fn any_client_that_stays_in_front_gets_the_screen() {
        let secs = |s| Some(Duration::from_secs(s));
        assert_eq!(client_stays(Source::Rockstar, false, false), secs(10));
        assert_eq!(client_stays(Source::Ea, true, false), secs(20));
        assert_eq!(client_stays(Source::Rockstar, true, true), secs(20), "GTA's starter runs and waits for the launcher");
        assert_eq!(client_stays(Source::Steam, true, false), None, "its questions come from its log");
        assert_eq!(client_stays(Source::Steam, false, false), secs(10));
        let (t0, k) = (Instant::now(), PreKind::StoreStays(Duration::from_secs(20)));
        let mut p = Pre::new();
        assert_eq!(p.step(at(t0, 0), Some((5, k)), false, false), PreStep::Wait);
        assert_eq!(p.step(at(t0, 19_000), Some((5, k)), false, false), PreStep::Wait);
        assert_eq!(p.step(at(t0, 20_000), Some((5, k)), false, false), PreStep::Lift(5, k));
        // before the launch screen gives up on it
        assert!([10, 20].iter().all(|s| Duration::from_secs(*s) < LIMITS.foreign));
        assert_eq!(p.step(at(t0, 25_000), None, true, true), PreStep::Drop, "the game is there");
    }

    /// WoW Classic: the client opens the page and nothing more, so the screen makes way soon and says what to press.
    #[test]
    fn a_page_with_a_play_button_gets_the_screen_soon() {
        assert!(page_only("battlenet:wow_classic") && page_only("battlenet:prometheus_ptr"));
        assert!(!page_only("battlenet:wow") && !page_only("battlenet:fen") && !page_only("steam:10"));
        let hold = Duration::from_secs(10);
        let k = client_kind(Source::BattleNet, true, hold);
        assert_eq!((k, k.hold(), k.label()), (PreKind::StorePlay, Duration::from_secs(2), "play"));
        assert_eq!(client_kind(Source::BattleNet, false, hold), PreKind::StoreStays(hold));
        assert_eq!(client_kind(Source::Steam, true, hold), PreKind::StoreStays(hold), "another client in front of it");
        let (t0, mut p) = (Instant::now(), Pre::new());
        assert_eq!(p.step(at(t0, 0), Some((5, k)), false, false), PreStep::Wait);
        assert_eq!(p.step(at(t0, 2000), Some((5, k)), false, false), PreStep::Lift(5, k));
        assert_eq!(p.step(at(t0, 200_000), Some((5, k)), true, false), PreStep::Keep(5), "the user may take the time to read");
        assert_eq!(p.step(at(t0, 201_000), None, true, true), PreStep::Drop);
    }

    #[test]
    fn steam_question_about_arguments() {
        let geo = Some((520, 260, 0.02));
        assert!(steam_asks(Some("steamwebhelper.exe"), geo, true, false));
        assert!(!steam_asks(Some("steamwebhelper.exe"), geo, false, false), "no arguments: no question");
        assert!(!steam_asks(Some("steamwebhelper.exe"), geo, true, true), "the game runs already");
        assert!(!steam_asks(Some("Game.exe"), geo, true, false));
        let t0 = Instant::now();
        let mut p = Pre::new();
        assert_eq!(p.step(at(t0, 0), Some((3, PreKind::SteamAsk)), false, false), PreStep::Wait);
        assert_eq!(p.step(at(t0, 2000), Some((3, PreKind::SteamAsk)), false, false), PreStep::Lift(3, PreKind::SteamAsk));
        assert_eq!(p.step(at(t0, 4000), None, false, false), PreStep::Drop);
        // Steam's "launching" box afterwards is not asked about again
        assert_eq!(p.step(at(t0, 4100), Some((4, PreKind::SteamAsk)), false, false), PreStep::Wait);
        assert_eq!(p.step(at(t0, 9000), Some((4, PreKind::SteamAsk)), false, false), PreStep::Wait);
    }

    #[test]
    fn minimised_game_window_is_restored_twice_at_most() {
        let t0 = Instant::now();
        let mut u = Unminimize::default();
        assert!(!u.should(at(t0, 0), false), "only a minimised window");
        assert!(u.left());
        assert!(u.should(at(t0, 100), true));
        assert!(!u.should(at(t0, 1000), true), "2 s apart");
        assert!(u.should(at(t0, 2100), true));
        assert!(!u.left());
        assert!(!u.should(at(t0, 9000), true), "twice at most");
    }

    #[test]
    fn game_window_is_brought_forward_at_most_twice_in_the_first_minute() {
        let t0 = Instant::now();
        let mut f = Front::new(t0);
        assert!(!f.should(at(t0, 1000), true), "the store gets a moment first");
        assert!(!f.should(at(t0, 1600), false), "only over the game");
        assert!(f.should(at(t0, 1700), true));
        assert!(!f.should(at(t0, 2500), true), "2 s apart");
        assert!(f.should(at(t0, 3700), true));
        assert!(!f.should(at(t0, 9000), true), "twice at most");
        assert!(!Front::new(t0).should(at(t0, 61_000), true), "never later than the first minute");
        assert!(is_store_client("Riot Client.exe") && is_store_client("steamwebhelper.exe") && is_store_client("EpicGamesLauncher.exe"));
        assert!(!is_store_client("explorer.exe") && !is_store_client("VALORANT-Win64-Shipping.exe"));
    }

    #[test]
    fn store_clients_are_never_the_game() {
        assert!(is_store_or_shell("steamwebhelper.exe"));
        assert!(is_store_or_shell("RiotClientServices.exe"));
        assert!(is_store_or_shell("EpicGamesLauncher.exe"));
        assert!(is_store_or_shell("seelen-ui.exe"), "a shell overlay is never an untracked game's window");
        assert!(!is_store_or_shell("Remnant2-Win64-Shipping.exe"));
        assert_eq!(steam_appid("steam:1282100"), Some(1_282_100));
        assert_eq!(steam_appid("epic:Fortnite"), None);
        // macOS / Linux names
        assert!(is_store_or_shell("steam_osx"));
        assert!(is_store_or_shell("Finder"));
    }
}
