//! Windows of the store clients on a Mac. The window list of the system gives owner, size and place without any permission; titles
//! and contents would need Screen Recording and are not asked for. Raising one window of another app would need Accessibility, so
//! the whole app is brought forward, as a click on its Dock icon does.

#![allow(unsafe_code, reason = "Core Graphics and AppKit calls: every unsafe block has a SAFETY note")]

use crate::caps::{ProcInfo, Support};
use crate::clientwin::{ClientProc, ClientWindow, ClientWindows, Front, Raised};
use objc2::runtime::AnyObject;
use objc2::{class, msg_send, sel};
use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication, NSWorkspace};
use objc2_core_foundation::{CFArray, CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGRect};
use objc2_core_graphics::{
    kCGWindowAlpha, kCGWindowBounds, kCGWindowIsOnscreen, kCGWindowLayer, kCGWindowNumber, kCGWindowOwnerPID, CGDisplayBounds, CGGetActiveDisplayList,
    CGRectMakeWithDictionaryRepresentation, CGWindowListCopyWindowInfo, CGWindowListOption,
};
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// The last list of programs: `ps` is a program of its own, so who only wonders gets one up to a second old.
static LAST: Mutex<Option<(Instant, Vec<ClientProc>)>> = Mutex::new(None);

pub struct MacWindows;

/// One row of the system's list. `rect`: x, y, width, height in points.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Row {
    id: u64,
    pid: u32,
    layer: i64,
    alpha: f64,
    rect: [f64; 4],
    on_screen: bool,
}

fn num(d: &CFDictionary<CFString, CFType>, key: &CFString) -> Option<f64> {
    d.get(key)?.downcast_ref::<CFNumber>()?.as_f64()
}

fn four(r: CGRect) -> [f64; 4] {
    [r.origin.x, r.origin.y, r.size.width, r.size.height]
}

/// Front to back.
fn rows(only_on_screen: bool) -> Vec<Row> {
    let which = if only_on_screen { CGWindowListOption::OptionOnScreenOnly } else { CGWindowListOption::OptionAll };
    let Some(list) = CGWindowListCopyWindowInfo(which | CGWindowListOption::ExcludeDesktopElements, 0) else { return Vec::new() };
    // SAFETY: the system documents this array as dictionaries with string keys; the values are checked by `downcast_ref`.
    let list: CFRetained<CFArray<CFDictionary<CFString, CFType>>> = unsafe { CFRetained::cast_unchecked(list) };
    // SAFETY: constants of Core Graphics, there from the start.
    let (id, pid, layer, alpha, bounds, shown) =
        unsafe { (kCGWindowNumber, kCGWindowOwnerPID, kCGWindowLayer, kCGWindowAlpha, kCGWindowBounds, kCGWindowIsOnscreen) };
    list.iter()
        .filter_map(|d| {
            let mut r = CGRect::default();
            let b = d.get(bounds)?;
            // SAFETY: a dictionary written by Core Graphics itself, and a rectangle that outlives the call.
            if !unsafe { CGRectMakeWithDictionaryRepresentation(Some(b.downcast_ref::<CFDictionary>()?), &mut r) } {
                return None;
            }
            Some(Row {
                id: num(&d, id)? as u64,
                pid: num(&d, pid)? as u32,
                layer: num(&d, layer)? as i64,
                alpha: num(&d, alpha).unwrap_or(1.0),
                rect: four(r),
                on_screen: d.get(shown).is_some_and(|v| v.downcast_ref::<CFBoolean>().is_some_and(CFBoolean::as_bool)),
            })
        })
        .collect()
}

fn displays() -> Vec<[f64; 4]> {
    let (mut ids, mut n) = ([0u32; 16], 0u32);
    // SAFETY: room for 16 ids, and the call is told so.
    unsafe { CGGetActiveDisplayList(16, ids.as_mut_ptr(), &mut n) };
    ids.iter().take(n as usize).map(|i| four(CGDisplayBounds(*i))).collect()
}

/// An ordinary window (menus, the Dock and overlays have other layers) that a user could see.
fn ordinary(r: &Row) -> bool {
    r.layer == 0 && r.alpha > 0.0 && r.rect[2] >= 80.0 && r.rect[3] >= 40.0
}

/// Share of the display with most of the window on it.
fn cover(w: [f64; 4], displays: &[[f64; 4]]) -> f32 {
    let shared = |d: &[f64; 4]| {
        let side = |i: usize| ((w[i] + w[i + 2]).min(d[i] + d[i + 2]) - w[i].max(d[i])).max(0.0);
        side(0) * side(1)
    };
    let best = displays.iter().map(|d| (shared(d), d[2] * d[3])).max_by(|a, b| a.0.total_cmp(&b.0));
    best.filter(|(_, all)| *all > 0.0).map_or(0.0, |(part, all)| (part / all) as f32)
}

pub(crate) fn rect_of(id: u64) -> Option<[f64; 4]> {
    rows(true).iter().find(|r| r.id == id).map(|r| r.rect)
}

fn inside(r: &[f64; 4], x: f64, y: f64) -> bool {
    x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]
}

pub(crate) fn on_a_display(x: f64, y: f64) -> bool {
    displays().iter().any(|d| inside(d, x, y))
}

/// The window a click at this place goes to.
pub(crate) fn row_at(x: f64, y: f64) -> Option<Front> {
    hit(&rows(true), &displays(), x, y)
}

/// Menus and floating panels count like windows. What lies above the ordinary windows over a whole display is a see-through layer of
/// the system (the pointer, the Dock's, screen corners) that lets clicks pass.
fn hit(rows: &[Row], displays: &[[f64; 4]], x: f64, y: f64) -> Option<Front> {
    let veil = |r: &Row| r.layer > 0 && displays.iter().any(|d| r.rect[2] >= d[2] && r.rect[3] >= d[3]);
    rows.iter().find(|r| r.on_screen && r.alpha > 0.0 && inside(&r.rect, x, y) && !veil(r)).map(|r| Front { id: r.id, pid: r.pid })
}

fn windows_of(rows: &[Row], pids: &[u32], displays: &[[f64; 4]]) -> Vec<ClientWindow> {
    let mine = rows.iter().filter(|r| pids.contains(&r.pid) && ordinary(r));
    mine.map(|r| ClientWindow {
        id: r.id,
        pid: r.pid,
        width: r.rect[2].round() as i32,
        height: r.rect[3].round() as i32,
        cover: cover(r.rect, displays),
        minimised: !r.on_screen,
    })
    .collect()
}

/// The active app and its foremost window; `id` 0 when it shows none, as after the user closed its last one: the window that then
/// lies on top belongs to a program nobody turned to.
fn front_of(rows: &[Row], active: Option<u32>) -> Option<Front> {
    let mut shown = rows.iter().filter(|r| ordinary(r) && r.on_screen);
    match active {
        Some(pid) => Some(Front { id: shown.find(|r| r.pid == pid).map_or(0, |r| r.id), pid }),
        None => shown.next().map(|r| Front { id: r.id, pid: r.pid }),
    }
}

fn active_app() -> Option<u32> {
    u32::try_from(NSWorkspace::sharedWorkspace().frontmostApplication()?.processIdentifier()).ok()
}

/// `ps -o pid=,ppid=,comm=`.
fn parse_tree(text: &str) -> Vec<ClientProc> {
    let line = |l: &str| {
        let (pid, rest) = l.trim_start().split_once(char::is_whitespace)?;
        let (parent, cmd) = rest.trim_start().split_once(char::is_whitespace)?;
        let info: ProcInfo = crate::macos::parse_ps(&format!("{pid} {cmd}")).pop()?;
        Some(ClientProc { info, parent: parent.parse().ok()? })
    };
    text.lines().filter_map(line).collect()
}

/// The programs that ask for the administrator's password or a finger. They can stay after the answer, so a window counts, not
/// the process.
fn asks_for_rights(procs: &[ClientProc], rows: &[Row]) -> bool {
    let agent = |p: &&ClientProc| {
        let system = p.info.image.as_deref().is_some_and(|i| i.starts_with(Path::new("/System/Library")));
        system && matches!(p.info.name.as_str(), "SecurityAgent" | "coreautha")
    };
    procs.iter().filter(agent).any(|p| rows.iter().any(|r| r.pid == p.info.pid && r.on_screen && r.alpha > 0.0))
}

/// Since macOS 14 an app comes forward only when the one in front lets it. Hex does, on the main thread as AppKit wants.
fn let_go_to(app: &NSRunningApplication) {
    // SAFETY: `sharedApplication` exists in every Mac app and may be asked for from any thread once Tauri made it; the selector is
    // checked first (macOS 14), takes one object, and `performSelectorOnMainThread` keeps that object alive for the call.
    unsafe {
        let me: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let yields = sel!(yieldActivationToApplication:);
        if !me.is_null() && msg_send![me, respondsToSelector: yields] {
            let _: () = msg_send![me, performSelectorOnMainThread: yields, withObject: app, waitUntilDone: true];
        }
    }
}

impl ClientWindows for MacWindows {
    fn support(&self) -> Support {
        Support::Partial("the whole app comes forward, not one window; minimised, hidden and other-Space windows look the same")
    }
    /// Asked about three times a second while a store is followed. Each time a `ps` is started, so an answer is kept for a second.
    fn procs(&self) -> Vec<ClientProc> {
        let last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, v)) = last.as_ref().filter(|(at, _)| at.elapsed() < Duration::from_secs(1)) {
            return v.clone();
        }
        drop(last);
        self.procs_now()
    }
    fn procs_now(&self) -> Vec<ClientProc> {
        let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
        let text = crate::unix::run_capture("/bin/ps", &["-axww", "-o", "pid=,ppid=,comm="], Duration::from_secs(5));
        let v = text.map(|t| parse_tree(&t)).unwrap_or_default();
        *last = Some((Instant::now(), v.clone()));
        v
    }
    fn foreground(&self) -> Option<Front> {
        front_of(&rows(true), active_app())
    }
    /// `minimised` also means "on another Space" here: a full-screen Hex has a Space of its own, and leaving those windows out
    /// would hide every question asked behind it. A window the client closed but keeps looks the same, so the caller should
    /// count one that is not on the screen only when it is new.
    fn windows(&self, pids: &[u32]) -> Vec<ClientWindow> {
        if pids.is_empty() {
            return Vec::new();
        }
        windows_of(&rows(false), pids, &displays())
    }
    fn raise(&self, id: u64) -> Raised {
        let Some(pid) = rows(false).iter().find(|r| r.id == id).map(|r| r.pid) else { return Raised::Gone };
        let app = i32::try_from(pid).ok().and_then(NSRunningApplication::runningApplicationWithProcessIdentifier);
        let Some(app) = app else { return Raised::Refused };
        if app.isHidden() {
            app.unhide();
        }
        let_go_to(&app);
        if !app.activateWithOptions(NSApplicationActivationOptions::ActivateAllWindows) {
            return Raised::Refused;
        }
        // the change of Space is animated
        let end = Instant::now() + Duration::from_millis(1500);
        while Instant::now() < end {
            if self.foreground().is_some_and(|f| f.pid == pid) {
                return Raised::Front;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Raised::Refused
    }
    fn permission_asked(&self, procs: &[ClientProc]) -> bool {
        asks_for_rights(procs, &rows(true))
    }
    fn permission_on_top(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DESK: [f64; 4] = [0.0, 0.0, 1000.0, 1000.0];

    fn row(id: u64, pid: u32) -> Row {
        Row { id, pid, layer: 0, alpha: 1.0, rect: [0.0, 0.0, 500.0, 400.0], on_screen: true }
    }

    #[test]
    fn only_ordinary_windows_of_the_client_count() {
        let menu = Row { layer: 25, ..row(1, 7) };
        let unseen = Row { alpha: 0.0, ..row(2, 7) };
        let dot = Row { rect: [0.0, 0.0, 1.0, 1.0], ..row(3, 7) };
        let away = Row { on_screen: false, ..row(5, 7) };
        let all = [menu, unseen, dot, row(4, 8), away, row(6, 7)];
        let w = windows_of(&all, &[7], &[DESK]);
        assert_eq!(w.iter().map(|w| (w.id, w.minimised)).collect::<Vec<_>>(), [(5, true), (6, false)]);
        assert_eq!((w[0].width, w[0].height, w[0].cover), (500, 400, 0.2));
        assert_eq!(front_of(&all, None), Some(Front { id: 4, pid: 8 }));
        assert_eq!(front_of(&all, Some(7)), Some(Front { id: 6, pid: 7 }), "the active app, though another window is above");
        assert_eq!(front_of(&[menu, away, row(4, 8)], Some(7)), Some(Front { id: 0, pid: 7 }), "its last window was closed");
        assert_eq!(front_of(&[menu, away], None), None);
    }

    #[test]
    fn a_click_goes_to_the_topmost_window_there() {
        let veil = Row { layer: 1000, rect: DESK, ..row(1, 1) };
        let panel = Row { layer: 3, rect: [0.0, 0.0, 100.0, 100.0], ..row(2, 9) };
        let all = [veil, panel, row(3, 7), Row { rect: DESK, ..row(4, 8) }];
        let at = |x, y| hit(&all, &[DESK], x, y).map(|f| f.pid);
        assert_eq!((at(50.0, 50.0), at(200.0, 200.0), at(900.0, 900.0), at(2000.0, 0.0)), (Some(9), Some(7), Some(8), None));
    }

    #[test]
    fn cover_is_of_the_display_with_most_of_it() {
        let second = [1000.0, 0.0, 500.0, 500.0];
        assert_eq!(cover([900.0, 0.0, 600.0, 500.0], &[DESK, second]), 1.0);
        assert_eq!(cover([5000.0, 0.0, 10.0, 10.0], &[DESK, second]), 0.0);
        assert_eq!(cover(DESK, &[]), 0.0);
    }

    #[test]
    fn a_waiting_password_window_is_noticed() {
        let p = parse_tree(
            "    1     0 /sbin/launchd\n  412     1 /Applications/Steam App.app/Contents/MacOS/steam_osx\n  50  1 /System/Library/Frameworks/Security.framework/Versions/A/MachServices/SecurityAgent.bundle/Contents/MacOS/SecurityAgent\n 60 1 /tmp/SecurityAgent\n bad\n",
        );
        assert_eq!(p.iter().map(|p| (p.info.pid, p.parent)).collect::<Vec<_>>(), [(1, 0), (412, 1), (50, 1), (60, 1)]);
        assert_eq!(p[1].info.name, "steam_osx");
        assert!(asks_for_rights(&p, &[Row { layer: 1000, ..row(1, 50) }]));
        assert!(!asks_for_rights(&p, &[row(1, 60), row(2, 412), Row { on_screen: false, ..row(3, 50) }]));
        assert!(!asks_for_rights(&p, &[]));
    }

    #[test]
    fn the_real_process_list_has_parents() {
        let me = std::process::id();
        let p = MacWindows.procs();
        assert!(p.iter().any(|p| p.info.pid == me && p.parent > 0));
        assert!(MacWindows.windows(&[]).is_empty());
        assert_eq!(MacWindows.raise(u64::MAX), Raised::Gone);
    }
}
