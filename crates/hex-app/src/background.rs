//! The launcher costs nothing while it is not looked at: window hidden / minimised (tray) or a game running.
//! One light supervisor thread (a wake-up every 2 s, twice a minute while hidden) decides; entering background mode lowers the process priority class, turns on
//! EcoQoS (power throttling), asks WebView2 for its low memory target and trims the working set; leaving restores everything.
//! The UI side pauses its own timers and animations from `document.hidden` and the running-game state.
//!
//! Whether the page draws at all is a second question with one answer for everybody ([`page_wanted`]): not in the tray, not in a minimised
//! window, not behind a running game. A page that stayed hidden after a game would be a dead Hex, so whatever else is true, it is shown
//! while the window is in front, and a guard looks for as long as it is hidden outside of the tray:
//! every 5 s where the window tells of its activation itself, else once a second.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

/// True while the launcher is in background mode (read by workers that should wait: art, shop, friends).
pub static BACKGROUND: AtomicBool = AtomicBool::new(false);

pub fn is_background() -> bool {
    BACKGROUND.load(Ordering::Relaxed)
}

/// Should the launcher be quiet? Pure, so it is tested: hidden or minimised window, or a game running.
pub fn wants_background(visible: bool, minimized: bool, game_running: bool) -> bool {
    !visible || minimized || game_running
}

/// Between two looks, and between two while nobody looks at Hex: then the window, the pad and the games ring (`pulse.rs`).
const LOOK: Duration = Duration::from_secs(2);
const AWAY: Duration = Duration::from_secs(30);
/// Looks at the quick pace after a ring: the window says that it is coming before it is there.
const BRISK: u8 = 4;

pub fn start(app: &AppHandle) {
    start_guard(app);
    let app = app.clone();
    let _ = std::thread::Builder::new().name("background-mode".into()).spawn(move || {
        let mut watch = crate::wake::Watch::new(std::time::SystemTime::now(), crate::platform::get().system().drives_key());
        let mut outside = crate::outside::Ticker::new();
        let mut brisk = BRISK;
        loop {
            // a program that may be a game is looked at again sooner
            let away = if brisk > 0 { LOOK } else { Some(outside.left()).filter(|l| *l + LOOK < AWAY).map_or(AWAY, |l| l.max(LOOK)) };
            let (rung, meant) = crate::pulse::nap(LOOK, away);
            brisk = if rung { BRISK } else { brisk.saturating_sub(1) };
            crate::wake::tick(&app, &mut watch, is_background(), meant);
            outside.tick(&app);
            look(&app);
            let Some(w) = app.get_webview_window("main") else { continue };
            let visible = w.is_visible().unwrap_or(true) && !crate::sysmod::WEBVIEW_HIDDEN.load(Ordering::SeqCst);
            let minimized = w.is_minimized().unwrap_or(false);
            // a game counts only while it is what the user looks at: not while the launch screen is shown (covering a starting
            // game, or coming back: its animation needs full speed) and not while the launcher itself is in front
            let looked_at = crate::stage::is_showing() || w.is_focused().unwrap_or(false);
            let game = !looked_at && app.try_state::<crate::state::AppState>().map(|s| s.launch.any_active()).unwrap_or(false);
            let want = wants_background(visible, minimized, game);
            if want != is_background() {
                apply(&w, want, !visible || minimized);
            }
        }
    });
}

/// Every event of the main window, on the UI thread and before anything else handles it.
pub fn window_event(w: &tauri::WebviewWindow, ev: &tauri::WindowEvent) {
    // minimising and coming back from it are resizes
    if matches!(ev, tauri::WindowEvent::Resized(_) | tauri::WindowEvent::Focused(_)) {
        look(w.app_handle());
    }
    if matches!(ev, tauri::WindowEvent::Focused(true)) {
        crate::stage::came_forward();
        crate::downloads::came_forward();
    }
}

static TOLD: AtomicBool = AtomicBool::new(false);

/// Whether the system tells at once that our window came to the front, also while the page is hidden.
pub fn activation_is_told() -> bool {
    TOLD.load(Ordering::Relaxed)
}

/// Our window was activated: its page is needed, and whoever waits beside a game looks at once. In the middle of a message of the window,
/// perhaps within another one: nothing is done here but to wake the others.
fn activated() {
    page().activated = true;
    CHANGED.notify_all();
    crate::stage::window_came_forward();
}

// ---- whether the page draws

/// Everything that decides it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Look {
    /// Our window is on the screen and in front, as the system says it. Not `is_focused()`: that comes from the page and is silent while it is hidden.
    pub front: bool,
    pub tray: bool,
    pub minimised: bool,
    /// The launch screen has handed over to a game (`stage.rs`), and that game is not in the way of a new launch screen.
    pub behind_game: bool,
    /// Somebody has just asked for the page (the tray icon, Play on a phone, a launch screen) and the window is on its way.
    pub asked: bool,
}

/// The state table: is the page drawn?
pub fn page_wanted(l: Look) -> bool {
    l.front || !l.tray && (l.asked || !l.minimised && !l.behind_game)
}

/// How long [`Look::asked`] holds when the window never gets to the front.
const ASKED: Duration = Duration::from_secs(10);
/// The guard's pause while something is about to change: the page is asked for or has just come back.
const GUARD: Duration = Duration::from_secs(1);
/// And while the page simply stays hidden, behind a game for hours or minimised: every way back tells (activation, size), this is for the
/// one that does not.
const GUARD_HIDDEN: Duration = Duration::from_secs(5);
/// So many looks of the guard at the keyboard after the page came back.
const KEYBOARD: u8 = 3;

struct Page {
    /// Our window as the system knows it. 0: not a system where the page can be told (macOS, Linux); then nothing here does anything.
    window: isize,
    tray: bool,
    behind_game: bool,
    asked: Option<Instant>,
    /// What the page was told last.
    shown: bool,
    keyboard: u8,
    /// Our window came to the front and the guard has not looked yet.
    activated: bool,
}

impl Page {
    fn look(&mut self, front: bool, minimised: bool) -> Look {
        if front || self.asked.is_some_and(|t| t.elapsed() >= ASKED) {
            self.asked = None;
        }
        Look { front, tray: self.tray, minimised, behind_game: self.behind_game, asked: self.asked.is_some() }
    }

    /// Whether the guard gives the page the keyboard once more. What the window says about its focus is no help: `is_focused()` is true
    /// exactly while the window has kept the keyboard and the page has not got it.
    fn keyboard_due(&mut self) -> bool {
        let due = self.shown && self.keyboard > 0;
        self.keyboard = self.keyboard.saturating_sub(1);
        due
    }

    /// When the guard looks next; `None`: not before something changes.
    fn guard(&self) -> Option<Duration> {
        if self.activated {
            Some(Duration::ZERO)
        } else if self.window == 0 || self.tray {
            None
        } else if self.asked.is_some() || self.keyboard > 0 || !self.shown && !activation_is_told() {
            Some(GUARD)
        } else {
            (!self.shown).then_some(GUARD_HIDDEN)
        }
    }
}

static PAGE: Mutex<Page> = Mutex::new(Page { window: 0, tray: false, behind_game: false, asked: None, shown: true, keyboard: 0, activated: false });
static CHANGED: Condvar = Condvar::new();

fn page() -> MutexGuard<'static, Page> {
    PAGE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The window is in the tray or leaves it.
pub fn page_in_tray(app: &AppHandle, tray: bool) {
    {
        let mut p = page();
        p.tray = tray;
        p.asked = (!tray).then(Instant::now);
    }
    CHANGED.notify_all();
    look(app);
}

/// Hides the page behind a running game, without calling that "in the tray", or takes that back.
pub fn page_seen(app: &AppHandle, seen: bool) {
    page().behind_game = !seen;
    look(app);
}

/// The page is needed now, wherever the window is: a hidden one gets no animation frames.
pub fn page_asked(app: &AppHandle) {
    page().asked = Some(Instant::now());
    CHANGED.notify_all();
    look(app);
}

/// Whether the page would be drawn now, and whether our window is in front.
pub fn page_now() -> (bool, bool) {
    let p = page();
    if p.window == 0 {
        return (true, true);
    }
    (p.shown, crate::stage::own_window(p.window).0)
}

/// So long after a start into the tray (with the system, as a rule) the work nobody waits for leaves the disk to the others.
const FIRST_LOOK: Duration = Duration::from_secs(60);

/// Runs `work` now, or after a hidden start once somebody looks at Hex, a minute later at the latest.
pub fn once_seen(app: &AppHandle, hidden: bool, work: fn(&AppHandle)) {
    if !hidden {
        return work(app);
    }
    let app = app.clone();
    std::thread::spawn(move || {
        crate::pulse::rest_until(FIRST_LOOK, || !crate::sysmod::WEBVIEW_HIDDEN.load(Ordering::SeqCst) && page().shown);
        work(&app);
    });
}

/// Another page was loaded into the window: it needs the keyboard like one that came back.
pub fn page_is_new() {
    page().keyboard = KEYBOARD;
    CHANGED.notify_all();
}

/// Looks at the window and tells the page when the answer is another one. Any thread; never waits for the UI thread.
fn look(app: &AppHandle) {
    let seen = {
        let mut p = page();
        if p.window == 0 {
            return;
        }
        let (front, minimised) = crate::stage::own_window(p.window);
        if front && p.tray {
            // it was brought back past `show_main`
            p.tray = false;
            crate::sysmod::WEBVIEW_HIDDEN.store(false, Ordering::SeqCst);
        }
        let l = p.look(front, minimised);
        let seen = page_wanted(l);
        if seen == p.shown {
            return;
        }
        p.shown = seen;
        p.keyboard = if seen { KEYBOARD } else { 0 };
        CHANGED.notify_all();
        crate::diag::note(&format!("page {}: {l:?}", if seen { "shown" } else { "hidden" }));
        seen
    };
    if let Some(w) = app.get_webview_window("main") {
        webview(&w, Tell::Page);
        if seen {
            crate::pulse::ring();
        }
    }
}

/// While the page is hidden outside of the tray, somebody looks whether that is still right: events of the window can be missed, and the page
/// itself tells of the focus only while it is shown.
fn start_guard(app: &AppHandle) {
    let Some(w) = app.get_webview_window("main") else { return };
    let window = crate::stage::own_handle(&w);
    TOLD.store(hex_platform::activation::tell(window, Box::new(activated)), Ordering::Relaxed);
    if window == 0 {
        return;
    }
    page().window = window;
    let app = app.clone();
    let _ = std::thread::Builder::new().name("page-guard".into()).spawn(move || loop {
        let (rung, activated) = {
            let p = page();
            let (mut p, rung) = match p.guard() {
                Some(d) => CHANGED.wait_timeout(p, d).map(|(p, t)| (p, !t.timed_out())).unwrap_or_else(|e| (e.into_inner().0, true)),
                None => (CHANGED.wait(p).unwrap_or_else(PoisonError::into_inner), true),
            };
            (rung, std::mem::take(&mut p.activated))
        };
        if activated {
            look(&app);
        }
        if rung || activated {
            // a change rings at once, and the keyboard needs its moment
            std::thread::sleep(Duration::from_millis(250));
        }
        look_and_check_keyboard(&app);
    });
}

fn look_and_check_keyboard(app: &AppHandle) {
    look(app);
    let due = {
        let mut p = page();
        p.keyboard_due() && crate::stage::own_window(p.window).0
    };
    if let Some(w) = app.get_webview_window("main").filter(|_| due) {
        webview(&w, Tell::Page);
    }
}

/// Leave background mode at once (the launch screen comes back when a game closes): the supervisor would only notice within 2 s.
pub fn leave_now(app: &AppHandle) {
    if !is_background() {
        return;
    }
    if let Some(w) = app.get_webview_window("main") {
        apply(&w, false, false);
    }
}

fn apply(w: &tauri::WebviewWindow, on: bool, window_gone: bool) {
    BACKGROUND.store(on, Ordering::Relaxed);
    crate::diag::step(match (on, cfg!(windows)) {
        (true, true) => "background mode on: low priority, EcoQoS, trimmed memory",
        (true, false) => "background mode on",
        (false, _) => "background mode off",
    });
    #[cfg(windows)]
    win::process(on);
    if on && window_gone {
        // only while the window is out of sight: a page that is still drawn cannot be told to use less memory
        webview(w, Tell::Low);
    } else if !on {
        webview(w, Tell::Normal);
        crate::pulse::ring();
        crate::friends::nudge(w.app_handle());
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tell {
    /// Use little memory; ours is given back too.
    Low,
    Normal,
    /// Draw or not, as `Page::shown` says when the message arrives: two that overtake each other still end in the same state.
    Page,
}

/// WebView2 does not notice that its window is hidden, minimised or covered and keeps drawing at the monitor's refresh rate. Telling the controller makes
/// the page `hidden`, which stops frames and animation timers.
#[allow(unsafe_code, reason = "WebView2 COM call")]
fn webview(w: &tauri::WebviewWindow, tell: Tell) {
    if crate::webcrash::engine_is_gone() {
        return;
    }
    #[cfg(windows)]
    {
        // SAFETY: runs on the UI thread with the live WebView2 controller; the COM calls follow the interface contract.
        let _ = w.with_webview(move |wv| unsafe {
            use webview2_com::Microsoft::Web::WebView2::Win32::*;
            use windows_core::Interface;
            let controller = wv.controller();
            let memory = |low: bool| {
                if let Ok(c19) = controller.CoreWebView2().and_then(|c| c.cast::<ICoreWebView2_19>()) {
                    let _ = c19.SetMemoryUsageTargetLevel(if low {
                        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
                    } else {
                        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
                    });
                }
            };
            let (seen, window) = {
                let p = page();
                (p.shown, p.window)
            };
            match tell {
                Tell::Low => {
                    memory(true);
                    win::trim();
                }
                // hidden: it stays low until it is shown
                Tell::Normal if !seen => {}
                Tell::Normal => memory(false),
                Tell::Page => {
                    if seen {
                        memory(false);
                    }
                    if let Err(e) = controller.SetIsVisible(seen) {
                        crate::diag::note(&format!("page: {} did not work: {e}", if seen { "showing" } else { "hiding" }));
                        // the guard sees the difference and tries again. A page that goes on drawing does no harm.
                        if seen {
                            page().shown = false;
                            CHANGED.notify_all();
                        }
                    } else if !seen {
                        memory(true);
                        win::trim();
                    } else if crate::stage::own_window(window).0 {
                        // the window got the keyboard while the page was hidden and could not take it. Never while another program is in front.
                        let _ = controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
                    }
                }
            }
        });
    }
    #[cfg(not(windows))]
    let _ = (w, tell);
}

#[cfg(windows)]
mod win {
    #![allow(unsafe_code, reason = "Win32 process / thread priority and working-set calls")]
    use windows_sys::Win32::System::ProcessStatus::K32EmptyWorkingSet;
    use windows_sys::Win32::System::Threading::*;

    /// BELOW_NORMAL priority class plus EcoQoS for the whole process while in the background; back to normal on leaving.
    pub fn process(on: bool) {
        // SAFETY: the current-process pseudo-handle is always valid; `st` outlives the call and its size is passed.
        unsafe {
            let p = GetCurrentProcess();
            SetPriorityClass(p, if on { BELOW_NORMAL_PRIORITY_CLASS } else { NORMAL_PRIORITY_CLASS });
            let mut st = PROCESS_POWER_THROTTLING_STATE {
                Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
                ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
                StateMask: if on { PROCESS_POWER_THROTTLING_EXECUTION_SPEED } else { 0 },
            };
            SetProcessInformation(p, ProcessPowerThrottling, &mut st as *mut _ as *mut _, std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32);
        }
    }

    /// Gives the working set back to the system (pages come back on use).
    pub fn trim() {
        // SAFETY: the current-process pseudo-handle is always valid.
        unsafe {
            K32EmptyWorkingSet(GetCurrentProcess());
        }
    }

    /// Worker threads that must never take a core from a game: lowest priority and background I/O for the calling thread.
    pub fn thread_priority(low: bool) {
        // SAFETY: the current-thread pseudo-handle is always valid.
        unsafe {
            SetThreadPriority(GetCurrentThread(), if low { THREAD_PRIORITY_LOWEST } else { THREAD_PRIORITY_NORMAL });
        }
    }
}

/// For the calling thread: lowest priority while `low` (image work, scans, refreshes), normal again after (pool threads are reused).
pub fn thread_priority(low: bool) {
    #[cfg(windows)]
    win::thread_priority(low);
    #[cfg(not(windows))]
    let _ = low;
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEEN: Look = Look { front: false, tray: false, minimised: false, behind_game: false, asked: false };

    #[test]
    fn when_the_page_draws() {
        let rows = [
            ("beside another window", SEEN, true),
            ("in front", Look { front: true, ..SEEN }, true),
            ("covering a starting game: the hand-over has not come", Look { front: true, behind_game: false, ..SEEN }, true),
            ("a game is in front", Look { behind_game: true, ..SEEN }, false),
            ("a store window over the game: the page is below both", Look { behind_game: true, ..SEEN }, false),
            ("the user switched to Hex, the game runs on", Look { front: true, behind_game: true, ..SEEN }, true),
            ("the game closed and Hex could not get to the front", Look { behind_game: false, ..SEEN }, true),
            ("Play on a phone while the page is behind a game", Look { behind_game: true, asked: true, ..SEEN }, true),
            ("a second game: its launch screen takes the first one's place", Look { asked: true, ..SEEN }, true),
            ("the child's time runs out: the clock is not the page's, and the page comes back with the end of the game", SEEN, true),
            ("minimised", Look { minimised: true, ..SEEN }, false),
            ("minimised during a game, as when a child's Hex is closed", Look { minimised: true, behind_game: true, ..SEEN }, false),
            ("on its way out of the task bar", Look { minimised: true, asked: true, ..SEEN }, true),
            ("in the tray", Look { tray: true, ..SEEN }, false),
            ("in the tray during a game", Look { tray: true, behind_game: true, ..SEEN }, false),
            ("in the tray, and a phone asks: the game starts without the page", Look { tray: true, asked: true, ..SEEN }, false),
        ];
        for (what, l, seen) in rows {
            assert_eq!(page_wanted(l), seen, "{what}");
        }
        // whatever is believed about the rest: a window in front is never without its page
        for n in 0..16u8 {
            let l = Look { front: true, tray: n & 1 > 0, minimised: n & 2 > 0, behind_game: n & 4 > 0, asked: n & 8 > 0 };
            assert!(page_wanted(l), "{l:?}");
        }
    }

    /// The page of a window in the tray sleeps, and no event tells of a window that is only shown: who shows it says so first.
    #[test]
    fn whoever_shows_the_window_wakes_its_page() {
        for (file, text) in [("mcp.rs", include_str!("mcp.rs")), ("sysmod.rs", include_str!("sysmod.rs")), ("vibepollo.rs", include_str!("vibepollo.rs"))] {
            for show in ["w.show()", "ShowWindow(hw"] {
                for (at, _) in text.match_indices(show) {
                    let before: Vec<&str> = text[..at].lines().rev().take(4).collect();
                    assert!(before.iter().any(|l| l.contains("set_webview_visible(&w, true)")), "{file}: {show} at byte {at}");
                }
            }
        }
    }

    #[test]
    fn a_request_ends_when_it_is_met_or_old() {
        let mut p = Page { window: 1, tray: false, behind_game: true, asked: Some(Instant::now()), shown: false, keyboard: 0, activated: false };
        assert!(page_wanted(p.look(false, false)));
        assert!(page_wanted(p.look(true, false)) && p.asked.is_none(), "it came to the front");
        assert!(!page_wanted(p.look(false, false)), "back to the game");
        p.asked = Instant::now().checked_sub(ASKED);
        if p.asked.is_some() {
            assert!(!page_wanted(p.look(false, false)), "nobody came");
        }
    }

    #[test]
    fn the_guard_stands_by_a_hidden_page_only() {
        let p = |tray, shown, keyboard| Page { window: 1, tray, behind_game: false, asked: None, shown, keyboard, activated: false };
        assert_eq!(p(false, false, 0).guard(), Some(if activation_is_told() { GUARD_HIDDEN } else { GUARD }), "behind a game, or minimised");
        assert_eq!(Page { asked: Some(Instant::now()), ..p(false, false, 0) }.guard(), Some(GUARD), "on its way to the front");
        assert_eq!(Page { activated: true, ..p(true, false, 0) }.guard(), Some(Duration::ZERO), "in front: not even a moment, also out of the tray");
        assert_eq!(p(false, true, 0).guard(), None);
        assert_eq!(p(false, true, 2).guard(), Some(GUARD), "just back: does the page have the keyboard?");
        assert_eq!(p(true, false, 0).guard(), None, "the tray has its own way back and stays asleep");
        assert_eq!(Page { window: 0, ..p(false, false, 0) }.guard(), None, "macOS and Linux");
    }

    #[test]
    fn a_page_that_came_back_is_given_the_keyboard_a_few_times() {
        let mut p = Page { window: 1, tray: false, behind_game: false, asked: None, shown: true, keyboard: KEYBOARD, activated: false };
        assert_eq!((0..10).filter(|_| p.keyboard_due()).count(), usize::from(KEYBOARD));
        assert_eq!(p.guard(), None, "then the guard sleeps");
        (p.shown, p.keyboard) = (false, KEYBOARD);
        assert!(!p.keyboard_due(), "hidden again");
    }

    #[test]
    fn quiet_when_hidden_minimised_or_playing() {
        assert!(!wants_background(true, false, false));
        assert!(wants_background(false, false, false));
        assert!(wants_background(true, true, false));
        assert!(wants_background(true, false, true));
    }
}
