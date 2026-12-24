//! The launcher costs nothing while it is not looked at: window hidden / minimised (tray) or a game running.
//! One light supervisor thread (a wake-up every 2 s, twice a minute while hidden) decides; entering background mode lowers the process priority class, turns on
//! EcoQoS (power throttling), asks WebView2 for its low memory target and trims the working set; leaving restores everything.
//! The UI side pauses its own timers and animations from `document.hidden` and the running-game state.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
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
    let _ = (w, ev);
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
        webview_memory(w, true);
        #[cfg(windows)]
        win::trim();
    } else if !on {
        webview_memory(w, false);
        crate::pulse::ring();
    }
}

#[allow(unsafe_code, reason = "WebView2 COM call")]
fn webview_memory(w: &tauri::WebviewWindow, low: bool) {
    #[cfg(windows)]
    {
        // SAFETY: runs on the UI thread with the live WebView2 controller; the COM calls follow the interface contract.
        let _ = w.with_webview(move |wv| unsafe {
            use webview2_com::Microsoft::Web::WebView2::Win32::*;
            use windows_core::Interface;
            if let Ok(core) = wv.controller().CoreWebView2() {
                if let Ok(c19) = core.cast::<ICoreWebView2_19>() {
                    let _ = c19.SetMemoryUsageTargetLevel(if low {
                        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
                    } else {
                        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
                    });
                }
            }
        });
    }
    #[cfg(not(windows))]
    let _ = (w, low);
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
    use super::wants_background;

    #[test]
    fn quiet_when_hidden_minimised_or_playing() {
        assert!(!wants_background(true, false, false));
        assert!(wants_background(false, false, false));
        assert!(wants_background(true, true, false));
        assert!(wants_background(true, false, true));
    }
}
