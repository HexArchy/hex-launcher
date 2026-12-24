//! The web engine stopped under the window. Nobody else notices: Tauri and wry leave a black or a dead page until Hex is started again.
//!
//! Windows tells it through `ProcessFailed`, macOS and Linux through the end of the page's process. Those two know neither a page that
//! does not answer nor a lost engine.
//!
//! | what stopped | what is done |
//! |---|---|
//! | the page's process | the page loads again |
//! | the page does not answer | the same, but only when WebView2 says it a second time |
//! | the browser process | the web view is lost for good: Hex starts again, once its window is in front and no game or download would suffer |
//! | graphics and other helpers | nothing, WebView2 starts them itself |
//!
//! Games, their time, downloads and a child's clock live on this side and go on. A game is never disturbed: nothing happens before the page
//! is wanted again (`background.rs`). The third stop in five minutes is not repaired any more; a box of the system says so.
#![cfg_attr(not(windows), allow(dead_code, reason = "macOS and Linux only know that the page ended"))]

use crate::state::AppState;
use crate::texts::{say, T};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tauri::{AppHandle, Manager};

/// So many stops within [`WINDOW`] seconds are too many.
const TOO_MANY: usize = 3;
const WINDOW: u64 = 5 * 60;
/// Two reports of a page that does not answer belong together when no more seconds lie between them. WebView2 repeats them every few seconds.
const SLOW_AGAIN: u64 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fail {
    /// The page's process ended.
    Page,
    /// The page does not answer. It may only be slow.
    Slow,
    /// The browser process ended, and every web view with it.
    Engine,
    /// A process WebView2 replaces by itself.
    Helper,
}

/// What has to be done about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Broken {
    Page,
    Engine,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Do {
    /// Nothing is broken.
    Rest,
    /// Not now.
    Wait,
    Reload,
    Restart,
    /// A restart would cost something: ask.
    AskBusy,
    /// It keeps happening: say so.
    GiveUp,
}

/// What decides about the moment.
#[derive(Debug, Clone, Copy, Default)]
pub struct Now {
    /// The page would be drawn: not in the tray, not minimised, not behind a game.
    pub wanted: bool,
    /// Our window is in front, so a restart or a box takes the screen from nobody.
    pub front: bool,
    /// A game runs or something downloads: a restart ends the count of the one and the other itself.
    pub busy: bool,
    /// A child's game runs. Its time is counted here, so Hex stays.
    pub child_plays: bool,
}

#[derive(Debug, Default)]
pub struct Health {
    /// Unix seconds of the last stops.
    fails: Vec<u64>,
    slow: Option<u64>,
    broken: Option<Broken>,
    hopeless: bool,
    /// The box was answered with "Later". It comes again when the user comes back to the window.
    told: bool,
}

impl Health {
    /// `true`: the page is lost, now.
    pub fn failed(&mut self, what: Fail, wanted: bool, at: u64) -> bool {
        let broken = match what {
            Fail::Helper => return false,
            Fail::Page => Broken::Page,
            Fail::Engine => Broken::Engine,
            Fail::Slow => {
                // nobody waits for a hidden page, and it may well be fine when it is seen again
                let again = self.slow.is_some_and(|s| at.saturating_sub(s) <= SLOW_AGAIN);
                self.slow = (wanted && self.broken.is_none()).then_some(at);
                if !again || self.slow.is_none() {
                    return false;
                }
                Broken::Page
            }
        };
        self.slow = None;
        if self.broken.is_some() {
            // the same accident, told twice; the worse half counts
            if broken == Broken::Engine {
                self.broken = Some(broken);
            }
            return false;
        }
        self.broken = Some(broken);
        self.fails.retain(|&t| t <= at && at - t < WINDOW);
        self.fails.push(at);
        self.hopeless = self.fails.len() >= TOO_MANY;
        self.told = false;
        true
    }

    pub fn next(&mut self, now: Now) -> Do {
        if !now.front {
            self.told = false;
        }
        match self.broken {
            None => Do::Rest,
            Some(Broken::Page) if !self.hopeless => {
                if now.wanted {
                    Do::Reload
                } else {
                    Do::Wait
                }
            }
            // everything below takes the window away or puts a box on it
            Some(_) if !now.front || now.child_plays => Do::Wait,
            // "Later" is about this question: when the game has ended there is none any more
            Some(_) if (self.hopeless || now.busy) && self.told => Do::Wait,
            Some(_) if self.hopeless => Do::GiveUp,
            Some(_) if now.busy => Do::AskBusy,
            Some(_) => Do::Restart,
        }
    }

    fn reloaded(&mut self) {
        self.broken = None;
    }
}

static HEALTH: Mutex<Health> = Mutex::new(Health { fails: Vec::new(), slow: None, broken: None, hopeless: false, told: false });
/// Somebody already waits for the right moment.
static WATCHED: AtomicBool = AtomicBool::new(false);
static ENGINE_GONE: AtomicBool = AtomicBool::new(false);

fn health() -> MutexGuard<'static, Health> {
    HEALTH.lock().unwrap_or_else(PoisonError::into_inner)
}

/// There is no page that could be told something.
pub fn page_is_gone() -> bool {
    health().broken.is_some()
}

/// The controller of the web view is dead, calls to it only fail.
pub fn engine_is_gone() -> bool {
    ENGINE_GONE.load(Ordering::SeqCst)
}

/// The stops before a restart: the next run goes on counting, or a runtime that always ends would restart Hex for ever.
fn file() -> PathBuf {
    crate::sysmod::base_root().join("web-crashes.txt")
}

fn read_times(text: &str) -> Vec<u64> {
    text.lines().filter_map(|l| l.trim().parse().ok()).take(TOO_MANY).collect()
}

/// Watches the main window. `true`: Hex has just started itself again, so its window is wanted, whatever the settings say about the start.
pub fn start(app: &AppHandle) -> bool {
    let before = std::fs::read_to_string(file()).ok();
    if let Some(text) = &before {
        let _ = std::fs::remove_file(file());
        health().fails = read_times(text);
    }
    if let Some(w) = app.get_webview_window("main") {
        listen(&w);
    }
    before.is_some()
}

/// macOS: Tauri has a hook of its own, see `main.rs`.
#[cfg(target_os = "macos")]
fn listen(_: &tauri::WebviewWindow) {}

#[cfg(target_os = "linux")]
fn listen(w: &tauri::WebviewWindow) {
    let app = w.app_handle().clone();
    let _ = w.with_webview(move |wv| {
        webkit2gtk::WebViewExt::connect_web_process_terminated(&wv.inner(), move |_, why| {
            failed(&app, Fail::Page, &format!("web process: {why:?}"));
        });
    });
}

#[cfg(windows)]
#[allow(unsafe_code, reason = "WebView2 COM event")]
fn listen(w: &tauri::WebviewWindow) {
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    use webview2_com::ProcessFailedEventHandler;
    use windows_core::Interface;
    let app = w.app_handle().clone();
    // SAFETY: runs on the UI thread with the live controller; every out-pointer is a local that outlives its call; the handler owns what it uses.
    let asked = w.with_webview(move |wv| unsafe {
        let Ok(core) = wv.controller().CoreWebView2() else { return };
        let handler = ProcessFailedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
            args.ProcessFailedKind(&mut kind)?;
            let (mut reason, mut code) = (COREWEBVIEW2_PROCESS_FAILED_REASON::default(), 0);
            if let Ok(more) = args.cast::<ICoreWebView2ProcessFailedEventArgs2>() {
                let _ = more.Reason(&mut reason);
                let _ = more.ExitCode(&mut code);
            }
            failed(&app, fail_of(kind.0), &format!("kind {}, reason {}, code {code:#x}", kind.0, reason.0));
            Ok(())
        }));
        let mut token = 0;
        if let Err(e) = core.add_ProcessFailed(&handler, &mut token) {
            crate::diag::note(&format!("web engine: cannot be watched: {e}"));
        }
    });
    if let Err(e) = asked {
        crate::diag::note(&format!("web engine: cannot be watched: {e}"));
    }
}

/// `COREWEBVIEW2_PROCESS_FAILED_KIND`. A frame of its own process (a trailer's page) is not our page.
fn fail_of(kind: i32) -> Fail {
    match kind {
        0 => Fail::Engine,
        1 => Fail::Page,
        2 => Fail::Slow,
        _ => Fail::Helper,
    }
}

/// macOS: the content process of the page ended.
#[cfg(target_os = "macos")]
pub fn page_ended(app: &AppHandle) {
    failed(app, Fail::Page, "content process ended");
}

/// On the UI thread, so it only takes note. `detail`: numbers of the engine, nothing about the user.
fn failed(app: &AppHandle, what: Fail, detail: &str) {
    let (wanted, _) = crate::background::page_now();
    let lost = health().failed(what, wanted, hex_store::now_unix().unsigned_abs());
    crate::diag::note(&format!("web engine: {what:?} ({detail}), page wanted: {wanted}, lost: {lost}"));
    if what == Fail::Engine {
        ENGINE_GONE.store(true, Ordering::SeqCst);
    }
    if !lost || WATCHED.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    let _ = std::thread::Builder::new().name("web-recover".into()).spawn(move || recover(&app));
}

fn recover(app: &AppHandle) {
    // the moment the page is gone, not when it comes back: a dead page must not stay on top of a game, nor an open profile behind it
    crate::stage::page_lost(app);
    crate::family::page_lost(app);
    loop {
        // the engine tidies up first; a window that comes back rings
        let away = if crate::background::page_now().0 { 1 } else { 30 };
        crate::pulse::nap(Duration::from_secs(1), Duration::from_secs(away));
        let (wanted, front) = crate::background::page_now();
        let plays = app.state::<AppState>().launch.any_active();
        let now = Now { wanted, front, busy: plays || crate::downloads::working(), child_plays: plays && crate::family::is_child() };
        let next = health().next(now);
        match next {
            Do::Rest => {}
            Do::Wait => continue,
            Do::Reload => reload(app),
            Do::Restart => restart(app, true),
            Do::AskBusy | Do::GiveUp => {
                ask(app, next == Do::GiveUp);
                health().told = true;
                continue;
            }
        }
        WATCHED.store(false, Ordering::SeqCst);
        // one that stopped between the two lines found this thread still in charge
        if !page_is_gone() || WATCHED.swap(true, Ordering::SeqCst) {
            return;
        }
        crate::stage::page_lost(app);
        crate::family::page_lost(app);
    }
}

fn reload(app: &AppHandle) {
    crate::diag::note("web engine: the page loads again");
    // before the call: a page that ends at once again is a new stop
    health().reloaded();
    if let Some(w) = app.get_webview_window("main") {
        if let Err(e) = w.reload() {
            crate::diag::note(&format!("web engine: loading again did not work: {e}"));
        }
    }
    crate::background::page_is_new();
}

/// `count`: the next run goes on counting. Not after the user's own word: that is a new beginning.
fn restart(app: &AppHandle, count: bool) {
    crate::diag::note("web engine: Hex starts again");
    let times = if count { health().fails.clone() } else { Vec::new() };
    let text: String = times.iter().map(|t| format!("{t}\n")).collect();
    if let Err(e) = std::fs::write(file(), text) {
        // without the count this could go round for ever
        crate::diag::note(&format!("web engine: the count could not be written: {e}"));
        if count {
            health().hopeless = true;
            return;
        }
    }
    crate::sysmod::shutdown_cleanup(app);
    crate::stream::host::before_restart();
    app.restart();
}

/// The page cannot say it, so the system does.
fn ask(app: &AppHandle, hopeless: bool) {
    let (title, text) = if hopeless { (T::web_lost_title, T::web_lost) } else { (T::web_busy_title, T::web_busy) };
    crate::diag::note(if hopeless { "web engine: stopped too often, the user is asked" } else { "web engine: a restart would disturb, the user is asked" });
    // the report is about the open profile: not for a child, nor before the PIN
    let report = hopeless && !crate::family::is_shut();
    loop {
        match show(app, &say(app, title, &[]), &say(app, text, &[]), report) {
            Answer::Restart => restart(app, false),
            Answer::Report => {
                if let Err(e) = tauri::async_runtime::block_on(crate::bugreport::export_diagnostics(app.clone(), None)) {
                    crate::diag::note(&format!("web engine: no report: {e}"));
                }
                continue;
            }
            Answer::Later => {}
        }
        return;
    }
}

enum Answer {
    Restart,
    Report,
    Later,
}

#[cfg(not(windows))]
fn show(_: &AppHandle, title: &str, text: &str, _: bool) -> Answer {
    if crate::setup::ask_yes_no(&format!("{title}\n\n{text}")) {
        Answer::Restart
    } else {
        Answer::Later
    }
}

#[cfg(windows)]
#[allow(unsafe_code, reason = "Win32 task dialog")]
fn show(app: &AppHandle, title: &str, text: &str, report: bool) -> Answer {
    use windows_sys::Win32::UI::Controls::*;
    const RESTART: i32 = 101;
    const REPORT: i32 = 102;
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (name, title, text) = (wide("Hex Launcher"), wide(title), wide(text));
    let (again, save, later) = (wide(&say(app, T::web_restart, &[])), wide(&say(app, T::web_report, &[])), wide(&say(app, T::web_later, &[])));
    let mut buttons = vec![TASKDIALOG_BUTTON { nButtonID: RESTART, pszButtonText: again.as_ptr() }];
    if report {
        buttons.push(TASKDIALOG_BUTTON { nButtonID: REPORT, pszButtonText: save.as_ptr() });
    }
    // IDCANCEL: Escape and the cross mean the same
    buttons.push(TASKDIALOG_BUTTON { nButtonID: 2, pszButtonText: later.as_ptr() });
    let mut pressed = 0;
    // SAFETY: TASKDIALOGCONFIG is plain data (all-zero is valid) and gets its size; the strings, the buttons and `pressed` outlive the call,
    // which returns when the box is closed. The owner is our own live window, or null.
    let shown = unsafe {
        let mut cfg: TASKDIALOGCONFIG = std::mem::zeroed();
        cfg.cbSize = std::mem::size_of::<TASKDIALOGCONFIG>() as u32;
        cfg.hwndParent = app.get_webview_window("main").map_or(0, |w| crate::stage::own_handle(&w)) as _;
        cfg.dwFlags = TDF_ALLOW_DIALOG_CANCELLATION | TDF_POSITION_RELATIVE_TO_WINDOW;
        cfg.pszWindowTitle = name.as_ptr();
        cfg.pszMainInstruction = title.as_ptr();
        cfg.pszContent = text.as_ptr();
        cfg.cButtons = buttons.len() as u32;
        cfg.pButtons = buttons.as_ptr();
        cfg.nDefaultButton = RESTART;
        TaskDialogIndirect(&cfg, &mut pressed, std::ptr::null_mut(), std::ptr::null_mut())
    };
    match pressed {
        _ if shown != 0 => Answer::Later,
        RESTART => Answer::Restart,
        REPORT => Answer::Report,
        _ => Answer::Later,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: u64 = 1_800_000_000;
    const FRONT: Now = Now { wanted: true, front: true, busy: false, child_plays: false };
    const PLAYING: Now = Now { wanted: false, front: false, busy: true, child_plays: false };

    fn after(what: Fail) -> Health {
        let mut h = Health::default();
        assert!(h.failed(what, true, AT));
        h
    }

    #[test]
    fn what_is_done_and_when() {
        let beside = Now { front: false, ..FRONT };
        let away = Now { wanted: false, front: false, ..FRONT };
        let switched = Now { busy: true, ..FRONT };
        let child = Now { busy: true, child_plays: true, ..FRONT };
        let rows = [
            (Fail::Page, "in front", FRONT, Do::Reload),
            (Fail::Page, "beside another window", beside, Do::Reload),
            (Fail::Page, "tray, minimised", away, Do::Wait),
            (Fail::Page, "behind a game", PLAYING, Do::Wait),
            (Fail::Page, "the user switched over from a game", switched, Do::Reload),
            (Fail::Page, "a child did", child, Do::Reload),
            (Fail::Engine, "in front", FRONT, Do::Restart),
            (Fail::Engine, "a restart would take the front from another program", beside, Do::Wait),
            (Fail::Engine, "tray, minimised", away, Do::Wait),
            (Fail::Engine, "behind a game", PLAYING, Do::Wait),
            (Fail::Engine, "a game or a download goes on", switched, Do::AskBusy),
            (Fail::Engine, "a child's time is counted here", child, Do::Wait),
        ];
        for (what, when, now, then) in rows {
            assert_eq!(after(what).next(now), then, "{what:?}, {when}");
        }
        assert_eq!(Health::default().next(FRONT), Do::Rest);
    }

    #[test]
    fn helpers_are_left_alone() {
        let mut h = Health::default();
        for kind in [3, 4, 5, 6, 7, 8, 9, 77] {
            assert!(!h.failed(fail_of(kind), true, AT));
        }
        assert_eq!((h.next(FRONT), h.fails.len()), (Do::Rest, 0));
        assert_eq!((fail_of(0), fail_of(1), fail_of(2)), (Fail::Engine, Fail::Page, Fail::Slow));
    }

    #[test]
    fn a_slow_page_is_not_a_dead_one() {
        let mut h = Health::default();
        assert!(!h.failed(Fail::Slow, true, AT));
        assert_eq!(h.next(FRONT), Do::Rest, "once is slow");
        assert!(!h.failed(Fail::Slow, true, AT + SLOW_AGAIN + 1), "it had answered in between");
        assert!(h.failed(Fail::Slow, true, AT + SLOW_AGAIN + 10));
        assert_eq!(h.next(FRONT), Do::Reload);
        h.reloaded();
        assert!(!h.failed(Fail::Slow, true, AT + SLOW_AGAIN + 15), "the new page starts anew");
        // hidden: nobody waits for it
        let mut h = Health::default();
        for s in 0..10 {
            assert!(!h.failed(Fail::Slow, false, AT + s));
        }
        assert!(!h.failed(Fail::Slow, true, AT + 11), "the first one that counts");
    }

    #[test]
    fn the_third_stop_in_five_minutes_is_told_and_not_repaired() {
        let mut h = Health::default();
        for s in [0, 100] {
            assert!(h.failed(Fail::Page, true, AT + s));
            assert_eq!(h.next(FRONT), Do::Reload);
            h.reloaded();
        }
        assert!(h.failed(Fail::Page, true, AT + 200));
        assert_eq!(h.next(PLAYING), Do::Wait, "no box over a game");
        assert_eq!(h.next(FRONT), Do::GiveUp);
        h.told = true;
        assert_eq!(h.next(FRONT), Do::Wait, "Later");
        assert_eq!(h.next(PLAYING), Do::Wait);
        assert_eq!(h.next(FRONT), Do::GiveUp, "the user came back to a dead window");
        // far enough apart they are three accidents
        let mut h = Health::default();
        for n in 0..6 {
            assert!(h.failed(Fail::Page, true, AT + n * WINDOW / 2));
            assert_eq!(h.next(FRONT), Do::Reload, "{n}");
            h.reloaded();
        }
    }

    #[test]
    fn later_holds_until_the_game_has_ended() {
        let playing = Now { busy: true, ..FRONT };
        let mut h = after(Fail::Engine);
        assert_eq!(h.next(playing), Do::AskBusy);
        h.told = true;
        assert_eq!(h.next(playing), Do::Wait);
        assert_eq!(h.next(FRONT), Do::Restart, "nothing is lost any more");
    }

    #[test]
    fn a_restart_goes_on_counting() {
        let mut h = Health { fails: read_times(&format!("{AT}\n{}\nx\n", AT + 60)), ..Health::default() };
        assert!(h.failed(Fail::Engine, true, AT + 90));
        assert_eq!(h.next(FRONT), Do::GiveUp);
        let mut h = Health { fails: read_times(&format!("{AT}\n{}\n", AT + 60)), ..Health::default() };
        assert!(h.failed(Fail::Engine, true, AT + 3600));
        assert_eq!(h.next(FRONT), Do::Restart, "yesterday's do not count");
        // a clock that was set back
        let mut h = Health { fails: vec![AT + 9000, AT + 9001], ..Health::default() };
        assert!(h.failed(Fail::Page, true, AT));
        assert_eq!(h.next(FRONT), Do::Reload);
    }

    #[test]
    fn one_accident_told_twice_counts_once() {
        let mut h = after(Fail::Page);
        assert!(!h.failed(Fail::Engine, true, AT + 1));
        assert_eq!((h.next(FRONT), h.fails.len()), (Do::Restart, 1), "without an engine there is nothing to load");
        assert!(!h.failed(Fail::Page, true, AT + 2));
        assert_eq!((h.next(FRONT), h.fails.len()), (Do::Restart, 1));
    }
}
