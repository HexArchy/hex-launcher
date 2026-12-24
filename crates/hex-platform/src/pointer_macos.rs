//! Mouse and Escape through Core Graphics events. macOS lets a program post them only after the user has switched it on under Privacy >
//! Accessibility; without that they are dropped in silence, so [`PointerControl::allowed`] is asked first.

#![allow(unsafe_code, reason = "Core Graphics calls: every unsafe block has a SAFETY note")]

use crate::caps::{ProcInfo, Support};
use crate::clientwin::Front;
use crate::clientwin_macos::{rect_of, row_at};
use crate::error::{PlatformError, Result};
use crate::pointer::{Button, PointerControl};
use objc2_app_kit::NSRunningApplication;
use objc2_core_foundation::CGPoint;
use objc2_core_graphics::{
    CGDisplayBounds, CGEvent, CGEventTapLocation, CGEventType, CGMainDisplayID, CGMouseButton, CGPreflightPostEventAccess, CGRequestPostEventAccess,
    CGScrollEventUnit,
};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

pub struct MacPointer;

/// A held button turns moves into drags.
static HELD: AtomicBool = AtomicBool::new(false);
const ESCAPE: u16 = 53;
const SETTINGS: &str = "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";
/// The Keyboard Viewer, by the places it has had.
const KEYBOARDS: [&str; 2] = ["/System/Library/Input Methods/KeyboardViewer.app", "/System/Library/Input Methods/Assistive Control.app"];

fn here() -> Option<CGPoint> {
    let e = CGEvent::new(None)?;
    Some(CGEvent::location(Some(&e)))
}

fn post(e: Option<objc2_core_foundation::CFRetained<CGEvent>>) {
    if let Some(e) = e {
        CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&e));
    }
}

fn keyboard_pids() -> Vec<u32> {
    let procs = crate::caps::ProcessLauncher::processes(&crate::macos::OpenLauncher).unwrap_or_default();
    procs.iter().filter(|p| MacPointer.is_keyboard(p)).map(|p| p.pid).collect()
}

impl PointerControl for MacPointer {
    fn support(&self) -> Support {
        Support::Partial("needs the Accessibility permission")
    }
    fn allowed(&self) -> bool {
        CGPreflightPostEventAccess()
    }
    fn ask(&self) {
        // the system asks once; after a "no" only its settings help
        if !CGRequestPostEventAccess() {
            let _ = crate::unix::run_detached("/usr/bin/open", &[SETTINGS.as_ref()]);
        }
    }

    fn position(&self) -> Option<(i32, i32)> {
        here().map(|p| (p.x.round() as i32, p.y.round() as i32))
    }
    fn screen_height(&self) -> i32 {
        CGDisplayBounds(CGMainDisplayID()).size.height as i32
    }
    fn centre(&self, window: u64) -> Option<(i32, i32)> {
        rect_of(window).map(|r| ((r[0] + r[2] / 2.0) as i32, (r[1] + r[3] / 2.0) as i32))
    }
    fn under(&self) -> Option<Front> {
        let p = here()?;
        row_at(p.x, p.y)
    }

    fn move_to(&self, x: i32, y: i32) {
        // unlike a mouse, an event may put the pointer beside every display
        let at = CGPoint { x: f64::from(x), y: f64::from(y) };
        let kind = if HELD.load(Ordering::Relaxed) { CGEventType::LeftMouseDragged } else { CGEventType::MouseMoved };
        if crate::clientwin_macos::on_a_display(at.x, at.y) {
            post(CGEvent::new_mouse_event(None, kind, at, CGMouseButton::Left));
        }
    }
    fn button(&self, b: Button, down: bool) {
        let Some(at) = here() else { return };
        let (kind, which) = match (b, down) {
            (Button::Left, true) => (CGEventType::LeftMouseDown, CGMouseButton::Left),
            (Button::Left, false) => (CGEventType::LeftMouseUp, CGMouseButton::Left),
            (Button::Right, true) => (CGEventType::RightMouseDown, CGMouseButton::Right),
            (Button::Right, false) => (CGEventType::RightMouseUp, CGMouseButton::Right),
        };
        if b == Button::Left {
            HELD.store(down, Ordering::Relaxed);
        }
        post(CGEvent::new_mouse_event(None, kind, at, which));
    }
    fn scroll(&self, x: i32, y: i32) {
        // three lines are about one notch of a wheel; up and left are positive there
        post(CGEvent::new_scroll_wheel_event2(None, CGScrollEventUnit::Line, 2, -y * 3, -x * 3, 0));
    }
    fn escape(&self) {
        post(CGEvent::new_keyboard_event(None, ESCAPE, true));
        post(CGEvent::new_keyboard_event(None, ESCAPE, false));
    }

    fn is_keyboard(&self, p: &ProcInfo) -> bool {
        p.image.as_deref().is_some_and(|i| KEYBOARDS.iter().any(|k| i.starts_with(k)))
    }
    fn keyboard_shown(&self) -> bool {
        !keyboard_pids().is_empty()
    }
    fn keyboard(&self, show: bool) -> Result<()> {
        if !show {
            for pid in keyboard_pids() {
                if let Some(a) = i32::try_from(pid).ok().and_then(NSRunningApplication::runningApplicationWithProcessIdentifier) {
                    a.terminate();
                }
            }
            return Ok(());
        }
        let app = KEYBOARDS.iter().find(|k| Path::new(k).is_dir()).ok_or_else(|| PlatformError::NotFound("Keyboard Viewer".into()))?;
        crate::unix::run_detached("/usr/bin/open", &["-g".as_ref(), app.as_ref()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_systems_keyboard_counts() {
        let p = |i: &str| ProcInfo { pid: 1, name: "KeyboardViewer".into(), image: Some(i.into()) };
        assert!(MacPointer.is_keyboard(&p("/System/Library/Input Methods/KeyboardViewer.app/Contents/MacOS/KeyboardViewer")));
        assert!(!MacPointer.is_keyboard(&p("/Applications/KeyboardViewer.app/Contents/MacOS/KeyboardViewer")));
    }
}
