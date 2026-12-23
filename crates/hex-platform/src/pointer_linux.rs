//! Mouse and Escape under X11 through the XTEST extension, which needs no rights of its own. Wayland lets no program do this without a
//! portal question at every start, and there Hex cannot see whose window is in front either (`clientwin_linux.rs`): an honest "no".

use crate::caps::{ProcInfo, Support};
use crate::clientwin::Front;
use crate::clientwin_linux::{client_pid, x11_session};
use crate::error::{Capability, PlatformError, Reason, Result};
use crate::pointer::{Button, PointerControl};
use std::sync::{Mutex, PoisonError};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConnectionExt as _, Window};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;

const KEY: (u8, u8) = (2, 3);
const BUTTON: (u8, u8) = (4, 5);
const MOTION: u8 = 6;
const ESCAPE: u32 = 0xFF1B;
/// On-screen keyboards that float above other windows and type into the one in front.
const KEYBOARDS: [&str; 2] = ["onboard", "florence"];

struct Link {
    c: RustConnection,
    root: Window,
    height: i32,
}

pub struct XtestPointer;

static LINK: Mutex<Option<Link>> = Mutex::new(None);
/// The keyboard Hex has started.
static KEYBOARD: Mutex<Option<std::process::Child>> = Mutex::new(None);

fn open() -> Option<Link> {
    if !x11_session() {
        return None;
    }
    let (c, n) = x11rb::connect(None).ok()?;
    let s = c.setup().roots.get(n)?;
    let (root, height) = (s.root, i32::from(s.height_in_pixels));
    c.xtest_get_version(2, 2).ok()?.reply().ok()?;
    Some(Link { c, root, height })
}

/// One connection, kept; a broken one is opened again at the next call.
fn with<T>(f: impl FnOnce(&Link) -> Option<T>) -> Option<T> {
    let mut l = LINK.lock().unwrap_or_else(PoisonError::into_inner);
    if l.is_none() {
        *l = open();
    }
    let r = f(l.as_ref()?);
    if r.is_none() {
        *l = None;
    }
    r
}

fn fake(events: &[(u8, u8)], at: (i16, i16)) {
    with(|l| {
        for (kind, detail) in events {
            l.c.xtest_fake_input(*kind, *detail, 0, l.root, at.0, at.1, 0).ok()?;
        }
        l.c.flush().ok()
    });
}

fn small(v: i32) -> i16 {
    v.clamp(0, i32::from(i16::MAX)) as i16
}

impl PointerControl for XtestPointer {
    fn support(&self) -> Support {
        if !x11_session() {
            return Support::Unsupported(Reason::NotOnThisOs);
        }
        match with(|_| Some(())) {
            Some(()) => Support::Full,
            None => Support::Unsupported(Reason::MissingDependency),
        }
    }

    fn position(&self) -> Option<(i32, i32)> {
        with(|l| l.c.query_pointer(l.root).ok()?.reply().ok()).map(|p| (p.root_x.into(), p.root_y.into()))
    }

    fn screen_height(&self) -> i32 {
        with(|l| Some(l.height)).unwrap_or(1080)
    }

    fn centre(&self, window: u64) -> Option<(i32, i32)> {
        let w = Window::try_from(window).ok()?;
        // a closed window is no broken connection
        with(|l| {
            let place = || {
                let g = l.c.get_geometry(w).ok()?.reply().ok()?;
                let at = l.c.translate_coordinates(w, l.root, 0, 0).ok()?.reply().ok()?;
                Some((i32::from(at.dst_x) + i32::from(g.width) / 2, i32::from(at.dst_y) + i32::from(g.height) / 2))
            };
            Some(place())
        })
        .flatten()
    }

    /// The innermost window under the pointer belongs to the program that drew it; the outermost is often a frame of the window manager.
    fn under(&self) -> Option<Front> {
        with(|l| {
            let mut w = l.root;
            for _ in 0..32 {
                let child = l.c.query_pointer(w).ok()?.reply().ok()?.child;
                if child == 0 {
                    break;
                }
                w = child;
            }
            Some((w != l.root).then(|| Front { id: w.into(), pid: client_pid(&l.c, w) }))
        })
        .flatten()
    }

    fn move_to(&self, x: i32, y: i32) {
        fake(&[(MOTION, 0)], (small(x), small(y)));
    }

    fn button(&self, b: Button, down: bool) {
        let n = if b == Button::Left { 1 } else { 3 };
        fake(&[(if down { BUTTON.0 } else { BUTTON.1 }, n)], (0, 0));
    }

    fn scroll(&self, x: i32, y: i32) {
        // the wheel is four more buttons: up, down, left, right
        for (n, back, on) in [(y, 4, 5), (x, 6, 7)] {
            let b = if n < 0 { back } else { on };
            for _ in 0..n.unsigned_abs().min(20) {
                fake(&[(BUTTON.0, b), (BUTTON.1, b)], (0, 0));
            }
        }
    }

    fn escape(&self) {
        let code = with(|l| {
            let (min, max) = (l.c.setup().min_keycode, l.c.setup().max_keycode);
            let m = l.c.get_keyboard_mapping(min, max - min + 1).ok()?.reply().ok()?;
            let per = usize::from(m.keysyms_per_keycode).max(1);
            m.keysyms.chunks(per).position(|k| k.first() == Some(&ESCAPE)).and_then(|i| u8::try_from(i + usize::from(min)).ok())
        });
        if let Some(code) = code {
            fake(&[(KEY.0, code), (KEY.1, code)], (0, 0));
        }
    }

    fn is_keyboard(&self, p: &ProcInfo) -> bool {
        // a Python program: only the one Hex has started itself is known for sure
        KEYBOARD.lock().unwrap_or_else(PoisonError::into_inner).as_ref().is_some_and(|c| c.id() == p.pid)
    }

    fn keyboard_shown(&self) -> bool {
        let mut k = KEYBOARD.lock().unwrap_or_else(PoisonError::into_inner);
        k.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None)))
    }

    fn keyboard(&self, show: bool) -> Result<()> {
        if self.keyboard_shown() == show {
            return Ok(());
        }
        let mut k = KEYBOARD.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(mut c) = k.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        if show {
            let missing = || PlatformError::unsupported(Capability::Pointer, Reason::MissingDependency);
            let exe = KEYBOARDS.iter().find_map(|n| crate::linux::which(n)).ok_or_else(missing)?;
            *k = Some(
                std::process::Command::new(exe)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn()?,
            );
        }
        Ok(())
    }
}
