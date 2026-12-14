//! Console-style launch: while a game starts, the launcher's own window covers the screen (full screen, topmost for that
//! moment only) and shows the game's art, so no store window (Steam's "launching" box, the Epic or Riot client) is seen.
//! The moment a window of the game takes the foreground the launcher steps down to right below it: it is never hidden or
//! minimised, so when the game closes Windows activates the launcher (the next window in the z-order) and neither the
//! desktop nor a store window shows. The page then plays its return animation.
//!
//! Anti-cheat safety: only OUR window is moved (topmost, z-order, full screen). Other windows are only looked at
//! (`GetForegroundWindow`, `GetWindowThreadProcessId`, `GetWindowRect`); processes come from the launch service's snapshot
//! (no handles), Steam's state from `HKCU\Software\Valve\Steam\RunningAppID`. Nothing touches a game process.
//!
//! Events to the page (`stage`): `{id, phase}` with phase `game` (the game is in front: the art stays behind it) and `back`
//! (the game is gone or the user came back; also when the launch is given up). The page calls `stage_end` when its return
//! animation is done or when the user leaves the launch screen.

use crate::commands::CmdResult;
use crate::state::AppState;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

pub const EVENT_STAGE: &str = "stage";

/// Generation of the current stage; every begin / end bumps it, so an old watcher stops by itself.
static GEN: AtomicU64 = AtomicU64::new(0);
/// The launch screen is on screen (covering, or coming back): the launcher must not go into background mode then
/// (low priority and EcoQoS would make the animation stutter).
static SHOWING: AtomicBool = AtomicBool::new(false);
/// The window was not full screen before the stage: put back when the stage ends.
static WAS_WINDOWED: Mutex<bool> = Mutex::new(false);
/// The game window that took the foreground and has not been handed the screen yet (0 = none / done). Set by the watcher,
/// taken once by whoever steps down first: the page after its fade to black (`stage_handoff`) or the watcher's fallback.
static PENDING_GAME: AtomicIsize = AtomicIsize::new(0);
/// How long the watcher waits for the page's fade to black before it steps down by itself.
const HANDOFF_FALLBACK: Duration = Duration::from_millis(900);
/// The game's window is up behind a store window that keeps the foreground this long: hand over below the game anyway.
const BEHIND_STORE: Duration = Duration::from_secs(3);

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
}

/// Tunables of the watcher (tests use small ones).
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// No game window after this long: give up (the Play button keeps its own "waiting / stuck" phases).
    pub total: Duration,
    /// A window of another program (store client, dialog) holds the foreground this long: it probably wants the user.
    pub foreign: Duration,
    /// Game processes gone (and Steam says nothing runs) this long while the game was in front: it closed.
    pub gone: Duration,
}

pub const LIMITS: Limits = Limits { total: Duration::from_secs(75), foreign: Duration::from_secs(25), gone: Duration::from_millis(1200) };

/// What the foreground window is, as far as the stage cares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fg {
    /// Our own window, or nothing (between two windows).
    Ours,
    /// A window of the game.
    Game,
    /// Anything else (a store client, its "launching" box, a dialog).
    Foreign,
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
    /// The launch service has reported the game as launching at least once (the page starts the screen just before `play`).
    seen_active: bool,
}

/// `play` is called right after the screen starts; a launch that never shows up as active within this is treated as ended.
const NEVER_ACTIVE: Duration = Duration::from_secs(5);

impl Cover {
    pub fn new(limits: Limits, now: Instant) -> Cover {
        Cover { limits, t0: now, foreign_since: None, seen_active: false }
    }

    pub fn step(&mut self, now: Instant, fg: Fg, launch_active: bool) -> CoverStep {
        if fg == Fg::Game {
            return CoverStep::HandOff;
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

/// Playing phase, pure: has the game ended (or the user come back)? `alive`: a game process is in the snapshot (or Steam
/// still reports the game as running).
#[derive(Debug)]
pub struct Play {
    limits: Limits,
    gone_since: Option<Instant>,
    unseen_since: Option<Instant>,
}

impl Play {
    pub fn new(limits: Limits) -> Play {
        Play { limits, gone_since: None, unseen_since: None }
    }

    /// `alive`: the game runs (its processes, or Steam's word). `shown`: the game still has a window (`None`: unknown). A
    /// game whose windows are all gone has closed even while its processes still shut down (VALORANT takes ~5 s) and while
    /// another program keeps the foreground (Windows then does not activate the launcher); the wait is twice the
    /// process gap, for games that swap a splash window for the game window.
    pub fn step(&mut self, now: Instant, fg: Fg, alive: bool, shown: Option<bool>) -> Option<&'static str> {
        if fg == Fg::Ours {
            return Some(if alive && shown != Some(false) { "focus" } else { "exit" });
        }
        if shown == Some(false) {
            let since = *self.unseen_since.get_or_insert(now);
            if now.duration_since(since) >= self.limits.gone * 2 {
                return Some("exit");
            }
        } else {
            self.unseen_since = None;
        }
        if alive {
            self.gone_since = None;
            return None;
        }
        let since = *self.gone_since.get_or_insert(now);
        (now.duration_since(since) >= self.limits.gone).then_some("exit")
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
    "eabackgroundservice.exe",
    "galaxyclient.exe",
    "upc.exe",
    "ubisoftconnect.exe",
    "battle.net.exe",
    "explorer.exe",
    "searchhost.exe",
    "startmenuexperiencehost.exe",
    "shellexperiencehost.exe",
    "applicationframehost.exe",
    "textinputhost.exe",
    "discord.exe",
    // macOS and Linux process names
    "steam",
    "steam_osx",
    "steamwebhelper",
    "epic games launcher",
    "heroic",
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

/// The store clients among them (Windows).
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
    "galaxyclient.exe",
    "upc.exe",
    "ubisoftconnect.exe",
    "battle.net.exe",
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

pub fn is_store_or_shell(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    NOT_GAMES.contains(&n.as_str())
}

fn emit(app: &AppHandle, id: &str, phase: &'static str, reason: &'static str) {
    let _ = app.emit(EVENT_STAGE, StageEvent { id: id.to_string(), phase, reason });
}

/// The window is off screen (selftest, e2e): the stage runs its logic but never moves the window.
fn window_ops_allowed() -> bool {
    !crate::devenv::is_set("HEX_OFFSCREEN")
}

/// Start the launch screen for `id`: full screen, topmost, in front. Returns at once; the watcher thread does the rest.
#[tauri::command]
pub fn stage_begin(app: AppHandle, id: String) -> CmdResult<()> {
    let my = GEN.fetch_add(1, Ordering::SeqCst) + 1;
    SHOWING.store(true, Ordering::SeqCst);
    if window_ops_allowed() {
        if let Some(w) = app.get_webview_window("main") {
            let full = w.is_fullscreen().unwrap_or(false);
            *WAS_WINDOWED.lock().unwrap_or_else(|e| e.into_inner()) = !full;
            if !full {
                let _ = w.set_fullscreen(true);
            }
            let _ = w.unminimize();
            win::topmost(&w, true);
            let _ = w.set_focus();
        }
    }
    let _ = std::thread::Builder::new().name("hex-stage".into()).spawn(move || watch(app, id, my, LIMITS));
    Ok(())
}

/// The page is done with the launch screen (return animation finished, or the user left it): drop topmost, put the window
/// back to windowed if it was, stop the watcher.
#[tauri::command]
pub fn stage_end(app: AppHandle) -> CmdResult<()> {
    GEN.fetch_add(1, Ordering::SeqCst);
    PENDING_GAME.store(0, Ordering::SeqCst);
    step_down(&app, None);
    restore_window(&app);
    SHOWING.store(false, Ordering::SeqCst);
    Ok(())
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

fn restore_window(app: &AppHandle) {
    let was = std::mem::take(&mut *WAS_WINDOWED.lock().unwrap_or_else(|e| e.into_inner()));
    if was && window_ops_allowed() {
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.set_fullscreen(false);
        }
    }
}

/// Brings the game's window to the front from the main (UI) thread, which has the input queue the activation needs.
fn activate_on_main(app: &AppHandle, w: isize) -> bool {
    if !window_ops_allowed() || app.run_on_main_thread(move || win::activate(w)).is_err() {
        return false;
    }
    // the switch completes asynchronously (a full-screen game takes up to a second to accept it)
    let until = Instant::now() + Duration::from_millis(1500);
    while Instant::now() < until {
        std::thread::sleep(Duration::from_millis(100));
        if win::is_foreground(w) {
            return true;
        }
    }
    false
}

fn steam_appid(id: &str) -> Option<u32> {
    id.strip_prefix("steam:").and_then(|n| n.parse().ok())
}

fn watch(app: AppHandle, id: String, my: u64, limits: Limits) {
    let live = || GEN.load(Ordering::SeqCst) == my;
    let launch = app.state::<AppState>().launch.clone();
    let ours = app.get_webview_window("main").map(|w| win::hwnd(&w)).unwrap_or(0);
    let me = std::process::id();
    let steam = steam_appid(&id);

    // pids of the game (from the launch service's snapshot, refreshed a few times a second)
    let mut pids: Vec<u32> = Vec::new();
    let mut pids_at = Instant::now() - Duration::from_secs(10);
    let mut refresh = |every: Duration, pids: &mut Vec<u32>| {
        if pids_at.elapsed() >= every {
            *pids = launch.game_pids(&id);
            pids_at = Instant::now();
        }
    };

    // ---- covering: wait for a window of the game to take the foreground
    let mut cover = Cover::new(limits, Instant::now());
    let t0 = Instant::now();
    let (game_hwnd, game_owner);
    // the game's window is up but a store window keeps the foreground (Riot Client): since when
    let mut behind_since: Option<Instant> = None;
    let (mut behind_at, mut behind_last) = (Instant::now() - Duration::from_secs(1), None);
    loop {
        if !live() {
            return;
        }
        refresh(Duration::from_millis(250), &mut pids);
        let (fg, owner) = win::foreground(&app);
        let running_hint = !pids.is_empty() || steam.is_some_and(|a| win::steam_running_appid() == Some(a));
        let kind = classify(fg, owner, ours, me, &pids, launch.game_tracked(&id), running_hint);
        let behind = if kind == Fg::Foreign && behind_at.elapsed() >= Duration::from_millis(250) {
            behind_at = Instant::now();
            win::game_window(&pids)
        } else if kind == Fg::Foreign {
            behind_last
        } else {
            None
        };
        behind_last = behind;
        if behind.is_none() {
            behind_since = None;
        }
        // the store keeps its window in front of the running game: go behind the game rather than stay above it (the
        // store's window stays where the store put it; ours must not end up hiding the game)
        if let Some((w, pid)) = behind {
            if behind_since.get_or_insert_with(Instant::now).elapsed() >= BEHIND_STORE {
                crate::diag::note(&format!("stage {id}: game window behind another program's window after {} ms", t0.elapsed().as_millis()));
                (game_hwnd, game_owner) = (w, pid);
                break;
            }
        }
        // an untracked launch "stops" after a short grace while the game may still be loading: only the timeouts end it
        match cover.step(Instant::now(), kind, launch.is_active(&id) || !launch.game_tracked(&id)) {
            CoverStep::Wait => {}
            CoverStep::HandOff => {
                (game_hwnd, game_owner) = (fg, owner);
                break;
            }
            CoverStep::GiveUp(reason) => {
                crate::diag::note(&format!("stage {id}: given up after {} ms ({reason})", t0.elapsed().as_millis()));
                // a store window in front (sign-in, update, a question): it stays visible above us
                step_down(&app, (kind == Fg::Foreign).then_some(fg));
                restore_window(&app);
                emit(&app, &id, "back", reason);
                return;
            }
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    crate::diag::note(&format!("stage {id}: game window in front after {} ms", t0.elapsed().as_millis()));
    // the page fades to black first (the last frame before the game) and then calls `stage_handoff`; without an answer the
    // watcher steps down by itself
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

    // ---- playing: wait for the game to close (or the user to switch back to the launcher)
    // a game that cannot be followed by its folder is followed by the exe name of its window's process (snapshot, no handle)
    let tracked = launch.game_tracked(&id);
    let snapshot = || hex_platform::Platform::shared().launcher().processes().unwrap_or_default();
    let game_exe = if tracked { None } else { snapshot().into_iter().find(|p| p.pid == game_owner).map(|p| p.name.to_ascii_lowercase()) };
    let mut exe_alive = true;
    let mut exe_at = Instant::now();
    let mut play = Play::new(limits);
    let mut front = Front::new(Instant::now());
    let mut front_owner: (u32, bool) = (0, false);
    let mut steam_seen = false;
    loop {
        std::thread::sleep(Duration::from_millis(150));
        if !live() {
            return;
        }
        refresh(Duration::from_millis(1000), &mut pids);
        if let Some(exe) = game_exe.as_deref() {
            if exe_at.elapsed() >= Duration::from_millis(1000) {
                exe_alive = snapshot().iter().any(|p| p.name.eq_ignore_ascii_case(exe));
                exe_at = Instant::now();
            }
        }
        let steam_alive = steam.map(|a| {
            let r = win::steam_running_appid() == Some(a);
            steam_seen |= r;
            r
        });
        // Steam: RunningAppID is the signal once it has been seen; others: the game's processes (folder), else its exe name
        let alive = match steam_alive {
            Some(r) if steam_seen => r,
            _ if tracked => !pids.is_empty(),
            _ => game_exe.is_some() && exe_alive || game_exe.is_none() && launch.is_active(&id),
        };
        let (fg, owner) = win::foreground(&app);
        let kind = if fg == ours || fg == 0 || owner == me { Fg::Ours } else { Fg::Foreign };
        // right after the hand-off a store client's window (the Riot Client) may sit over the game's window: the game's
        // window is brought to the front, once or twice in the first minute (`Front`); nothing else is done to any window
        if kind == Fg::Foreign && owner != front_owner.0 {
            front_owner = (owner, snapshot().iter().any(|p| p.pid == owner && is_store_client(&p.name)));
        }
        let store_front = kind == Fg::Foreign && front_owner.0 == owner && front_owner.1;
        let target = if !store_front {
            None
        } else if win::shown(game_hwnd) {
            Some(game_hwnd)
        } else if tracked {
            win::game_window(&pids).map(|(w, _)| w)
        } else {
            None
        };
        if front.should(Instant::now(), target.is_some_and(|t| t != fg)) {
            if let Some(t) = target {
                let ok = activate_on_main(&app, t);
                crate::diag::note(&format!("stage {id}: a store window was over the game, game window brought to the front: {ok}"));
            }
        }
        // the window handed to, or any other window of the game's processes (a minimised one too); only for a game followed
        // by its folder (an untracked one may swap its window for one of another process)
        let shown = match win::window_alive(game_hwnd) {
            Some(true) => Some(true),
            Some(false) if tracked => win::any_window(&pids),
            // the launcher came back while the store still lists the game (Steam keeps RunningAppID for a few seconds):
            // the window it handed to is gone, so the game has closed
            Some(false) if kind == Fg::Ours => Some(false),
            _ => None,
        };
        if let Some(reason) = play.step(Instant::now(), kind, alive, shown) {
            SHOWING.store(true, Ordering::SeqCst);
            crate::background::leave_now(&app);
            if kind != Fg::Ours && window_ops_allowed() {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.set_focus();
                }
            }
            step_down(&app, None);
            restore_window(&app);
            crate::diag::note(&format!("stage {id}: back ({reason})"));
            emit(&app, &id, "back", reason);
            return;
        }
    }
}

/// `fg` / `owner` as `win::foreground` gives them (`fg == -1` with owner 0: another program, which one cannot be told).
/// `running_hint`: the game's processes are up or Steam reports it running.
fn classify(fg: isize, owner: u32, ours: isize, me: u32, pids: &[u32], tracked: bool, running_hint: bool) -> Fg {
    if fg == 0 || fg == ours || owner == me {
        return Fg::Ours;
    }
    if owner == 0 {
        // Linux: the window system does not say which program is in front; the game took it if it runs
        return if running_hint { Fg::Game } else { Fg::Foreign };
    }
    if pids.contains(&owner) {
        return Fg::Game;
    }
    // a game that cannot be followed by its folder: a big window of a program that is no store client or shell part
    if !tracked && win::covers_monitor(fg) {
        let name = hex_platform::Platform::shared().launcher().processes().unwrap_or_default().into_iter().find(|p| p.pid == owner).map(|p| p.name);
        if name.is_some_and(|n| !is_store_or_shell(&n)) {
            return Fg::Game;
        }
    }
    Fg::Foreign
}

#[cfg(windows)]
#[allow(unsafe_code, reason = "Win32: our own window's z-order; read-only foreground facts; the game window's activation; Steam's registry value")]
mod win {
    use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, EnumWindows, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, SetForegroundWindow, SetWindowPos, HWND_NOTOPMOST,
        HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOOWNERZORDER, SWP_NOSIZE,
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

    /// The window fills (at least 90 % of) its monitor. Read-only.
    pub fn covers_monitor(w: isize) -> bool {
        // SAFETY: read-only queries into locals sized for the calls.
        unsafe {
            let mut r: RECT = std::mem::zeroed();
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            if GetWindowRect(w as HWND, &mut r) == 0 || GetMonitorInfoW(MonitorFromWindow(w as HWND, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 {
                return false;
            }
            let m = mi.rcMonitor;
            let area = |l: i32, t: i32, rr: i32, b: i32| ((rr - l).max(0) as i64) * ((b - t).max(0) as i64);
            let (l, t, rr, b) = (r.left.max(m.left), r.top.max(m.top), r.right.min(m.right), r.bottom.min(m.bottom));
            area(l, t, rr, b) * 10 >= area(m.left, m.top, m.right, m.bottom) * 9
        }
    }


    /// A visible, not minimised top-level window of one of `pids` that fills its monitor (the game's own window, wherever it
    /// is in the z-order). Read-only enumeration.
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
                if ctx.pids.contains(&pid) && IsWindowVisible(w) != 0 && IsIconic(w) == 0 && covers_monitor(w as isize) {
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

    /// `HKCU\Software\Valve\Steam\RunningAppID` (0 = nothing running). None without Steam.
    pub fn steam_running_appid() -> Option<u32> {
        let key: Vec<u16> = "Software\\Valve\\Steam\0".encode_utf16().collect();
        let val: Vec<u16> = "RunningAppID\0".encode_utf16().collect();
        let mut data = 0u32;
        let mut size = std::mem::size_of::<u32>() as u32;
        // SAFETY: null-terminated UTF-16 strings; `data` / `size` are locals of the declared size.
        let r = unsafe {
            RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), val.as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), &mut data as *mut u32 as *mut _, &mut size)
        };
        (r == 0).then_some(data)
    }
}

/// Linux and macOS: the window is put on top through Tauri (always on top, full screen); which program is in front comes
/// from NSWorkspace on macOS (frontmost application's pid) and, on Linux, only from our own window's focus (X11 and Wayland
/// do not tell a sandboxed app reliably); Steam's running game from its `registry.vdf`.
#[cfg(not(windows))]
mod win {
    use tauri::Manager;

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

    /// `(0, 0)`: our window is in front. macOS: `(pid, pid)` of the frontmost application. Linux: `(-1, 0)`, another program
    /// (unknown which) has the focus.
    pub fn foreground(app: &tauri::AppHandle) -> (isize, u32) {
        let ours = app.get_webview_window("main").and_then(|w| w.is_focused().ok()).unwrap_or(false);
        if ours {
            return (0, 0);
        }
        #[cfg(target_os = "macos")]
        let front = mac::frontmost_pid();
        #[cfg(not(target_os = "macos"))]
        let front: Option<u32> = None;
        match front {
            Some(pid) => (pid as isize, pid),
            None => (-1, 0),
        }
    }

    /// No way to measure another app's window here: a frontmost app that is not a store or the shell counts as full screen.
    pub fn covers_monitor(_: isize) -> bool {
        true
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

    pub fn activate(_: isize) {}

    pub fn is_foreground(_: isize) -> bool {
        false
    }

    pub fn steam_running_appid() -> Option<u32> {
        let home = std::env::var_os("HOME")?;
        let home = std::path::Path::new(&home);
        let files = if cfg!(target_os = "macos") {
            vec![home.join("Library/Application Support/Steam/registry.vdf")]
        } else {
            vec![home.join(".steam/registry.vdf"), home.join(".var/app/com.valvesoftware.Steam/.steam/registry.vdf")]
        };
        files.iter().find_map(|p| std::fs::read_to_string(p).ok()).and_then(|t| super::running_appid_in_vdf(&t))
    }

    #[cfg(target_os = "macos")]
    mod mac {
        /// pid of the frontmost application (NSWorkspace; read-only).
        pub fn frontmost_pid() -> Option<u32> {
            let ws = objc2_app_kit::NSWorkspace::sharedWorkspace();
            let app = ws.frontmostApplication()?;
            u32::try_from(app.processIdentifier()).ok()
        }
    }
}

/// `"RunningAppID"  "1282100"` in Steam's `registry.vdf` (Linux, macOS). 0 = nothing runs.
#[cfg_attr(windows, allow(dead_code))]
fn running_appid_in_vdf(text: &str) -> Option<u32> {
    let i = text.find("\"RunningAppID\"")? + "\"RunningAppID\"".len();
    let rest = &text[i..];
    let a = rest.find('"')? + 1;
    let b = rest[a..].find('"')? + a;
    rest[a..b].trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const L: Limits = Limits { total: Duration::from_secs(60), foreign: Duration::from_secs(10), gone: Duration::from_secs(1) };

    fn at(t0: Instant, ms: u64) -> Instant {
        t0 + Duration::from_millis(ms)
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
    fn play_ends_on_exit_or_when_the_user_comes_back() {
        let t0 = Instant::now();
        let mut p = Play::new(L);
        assert_eq!(p.step(at(t0, 0), Fg::Foreign, true, Some(true)), None);
        // a short gap (bootstrap exe -> game exe) is not an exit
        assert_eq!(p.step(at(t0, 100), Fg::Foreign, false, None), None);
        assert_eq!(p.step(at(t0, 600), Fg::Foreign, true, None), None);
        assert_eq!(p.step(at(t0, 700), Fg::Foreign, false, None), None);
        assert_eq!(p.step(at(t0, 1700), Fg::Foreign, false, None), Some("exit"));
        // the launcher came to the front: the game closed (Windows activated us) or the user switched over
        assert_eq!(Play::new(L).step(at(t0, 0), Fg::Ours, false, None), Some("exit"));
        assert_eq!(Play::new(L).step(at(t0, 0), Fg::Ours, true, Some(true)), Some("focus"));
        assert_eq!(Play::new(L).step(at(t0, 0), Fg::Ours, true, Some(false)), Some("exit"), "the store still lists it, its window is gone");
        // all windows gone while the processes shut down and another program (the Riot Client) keeps the foreground
        let mut p = Play::new(L);
        assert_eq!(p.step(at(t0, 0), Fg::Foreign, true, Some(false)), None);
        assert_eq!(p.step(at(t0, 500), Fg::Foreign, true, Some(true)), None, "a splash window swapped for the game window");
        assert_eq!(p.step(at(t0, 1000), Fg::Foreign, true, Some(false)), None);
        assert_eq!(p.step(at(t0, 2900), Fg::Foreign, true, Some(false)), None);
        assert_eq!(p.step(at(t0, 3000), Fg::Foreign, true, Some(false)), Some("exit"));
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
        assert!(!is_store_or_shell("Remnant2-Win64-Shipping.exe"));
        assert_eq!(steam_appid("steam:1282100"), Some(1_282_100));
        assert_eq!(steam_appid("epic:Fortnite"), None);
        // macOS / Linux names
        assert!(is_store_or_shell("steam_osx"));
        assert!(is_store_or_shell("Finder"));
    }

    #[test]
    fn steam_running_game_from_registry_vdf() {
        let vdf = "\"Registry\"\n{\n\t\"HKCU\"\n\t{\n\t\t\"Software\"\n\t\t{\n\t\t\t\"Valve\"\n\t\t\t{\n\t\t\t\t\"Steam\"\n\t\t\t\t{\n\t\t\t\t\t\"RunningAppID\"\t\t\"1282100\"\n\t\t\t\t}\n\t\t\t}\n\t\t}\n\t}\n}\n";
        assert_eq!(running_appid_in_vdf(vdf), Some(1_282_100));
        assert_eq!(running_appid_in_vdf(&vdf.replace("1282100", "0")), Some(0));
        assert_eq!(running_appid_in_vdf("\"Registry\" { }"), None);
    }
}
