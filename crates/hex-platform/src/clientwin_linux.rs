//! Windows of store clients under X11, over the window manager's own lists (EWMH). x11rb and not libX11: a window that closes while
//! it is being asked about is an `Err` there, while Xlib ends the whole process.
//!
//! Wayland tells no program about other programs' windows and lets none of them bring one forward; what XWayland knows is only a part
//! of the desktop. Game Mode shows one window at a time and Steam chooses it. Both are an honest "no": the page then asks the user to
//! switch to the client.

use crate::caps::{ProcInfo, Support};
use crate::clientwin::{ClientProc, ClientWindow, ClientWindows, Front, Raised};
use crate::error::Reason;
use std::path::Path;
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::res::{ClientIdMask, ClientIdSpec, ConnectionExt as _};
use x11rb::protocol::xproto::{Atom, AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask, Window};
use x11rb::rust_connection::RustConnection;

pub struct X11Windows;

pub(crate) fn x11_session() -> bool {
    let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    is_x11(var("XDG_SESSION_TYPE").as_deref(), var("WAYLAND_DISPLAY").is_some(), var("DISPLAY").is_some()) && !crate::host::game_mode()
}

fn is_x11(session: Option<&str>, wayland_display: bool, display: bool) -> bool {
    display && !wayland_display && session != Some("wayland")
}

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        _NET_CLIENT_LIST_STACKING,
        _NET_CLIENT_LIST,
        _NET_ACTIVE_WINDOW,
        _NET_CURRENT_DESKTOP,
        _NET_WM_DESKTOP,
        _NET_WM_PID,
        _NET_WM_STATE,
        _NET_WM_STATE_HIDDEN,
        _NET_WM_STATE_SKIP_TASKBAR,
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_NORMAL,
        _NET_WM_WINDOW_TYPE_DIALOG,
    }
}

/// The process that made this window, as the X server knows it; 0 when it does not.
pub(crate) fn client_pid(c: &RustConnection, w: Window) -> u32 {
    let spec = ClientIdSpec { client: w, mask: ClientIdMask::LOCAL_CLIENT_PID };
    let known = c.res_query_client_ids(&[spec]).ok().and_then(|q| q.reply().ok());
    known.and_then(|r| r.ids.iter().find_map(|i| i.value.first().copied())).unwrap_or(0)
}

struct Desk {
    c: RustConnection,
    root: Window,
    a: Atoms,
}

type Rect = (i32, i32, i32, i32);

impl Desk {
    fn open() -> Option<Desk> {
        if !x11_session() {
            return None;
        }
        let (c, screen) = x11rb::connect(None).ok()?;
        let root = c.setup().roots.get(screen)?.root;
        let a = Atoms::new(&c).ok()?.reply().ok()?;
        Some(Desk { c, root, a })
    }

    /// `None`: no such window. A property that is not set is an empty list.
    fn prop(&self, w: Window, name: Atom) -> Option<Vec<u32>> {
        let r = self.c.get_property(false, w, name, AtomEnum::ANY, 0, 4096).ok()?.reply().ok()?;
        Some(r.value32().map(Iterator::collect).unwrap_or_default())
    }

    fn first(&self, w: Window, name: Atom) -> Option<u32> {
        self.prop(w, name)?.first().copied()
    }

    /// The process as the system numbers it. The X server knows it from the connection, so a client in a Flatpak sandbox is right too;
    /// what the window says about itself is the number inside the sandbox and only the fallback.
    fn pid(&self, w: Window) -> u32 {
        match client_pid(&self.c, w) {
            0 => self.first(w, self.a._NET_WM_PID).unwrap_or(0),
            p => p,
        }
    }

    fn active(&self) -> Option<Window> {
        self.first(self.root, self.a._NET_ACTIVE_WINDOW).filter(|&w| w != 0)
    }

    /// Front to back.
    fn list(&self) -> Vec<Window> {
        let of = |a| self.prop(self.root, a).unwrap_or_default();
        let mut v = of(self.a._NET_CLIENT_LIST_STACKING);
        if v.is_empty() {
            v = of(self.a._NET_CLIENT_LIST);
        }
        v.reverse();
        v
    }

    fn monitors(&self) -> Vec<Rect> {
        let r = self.c.randr_get_monitors(self.root, true).ok().and_then(|q| q.reply().ok());
        r.map(|r| r.monitors.iter().map(|m| (m.x.into(), m.y.into(), m.width.into(), m.height.into())).collect()).unwrap_or_default()
    }

    /// Text size of the desktop, which is how X11 desktops scale: 96 is 100 %.
    fn scale(&self) -> f32 {
        let db = x11rb::resource_manager::new_from_default(&self.c).ok();
        db.and_then(|d| d.get_value::<f32>("Xft.dpi", "").ok().flatten()).map_or(1.0, |d| (d / 96.0).clamp(1.0, 4.0))
    }

    fn look(&self, w: Window, pids: &[u32], here: Option<u32>, monitors: &[Rect], scale: f32) -> Option<ClientWindow> {
        let pid = self.pid(w);
        if !pids.contains(&pid) {
            return None;
        }
        let a = &self.a;
        let (kind, state) = (self.prop(w, a._NET_WM_WINDOW_TYPE)?, self.prop(w, a._NET_WM_STATE)?);
        let dialog = kind.contains(&a._NET_WM_WINDOW_TYPE_DIALOG);
        let plain = kind.is_empty() || dialog || kind.contains(&a._NET_WM_WINDOW_TYPE_NORMAL);
        // a dialog often stays off the taskbar; another window that does is a panel or a pop-up
        if !plain || (!dialog && state.contains(&a._NET_WM_STATE_SKIP_TASKBAR)) || !on_desktop(self.first(w, a._NET_WM_DESKTOP), here) {
            return None;
        }
        let g = self.c.get_geometry(w).ok()?.reply().ok()?;
        let at = self.c.translate_coordinates(w, self.root, 0, 0).ok()?.reply().ok()?;
        let rect = (at.dst_x.into(), at.dst_y.into(), g.width.into(), g.height.into());
        let size = |v: u16| (f32::from(v) / scale).round() as i32;
        Some(ClientWindow {
            id: w.into(),
            pid,
            width: size(g.width),
            height: size(g.height),
            cover: cover(rect, monitors),
            minimised: state.contains(&a._NET_WM_STATE_HIDDEN),
        })
    }
}

/// On every desktop (`!0`), on this one, or the window manager has no desktops.
fn on_desktop(window: Option<u32>, here: Option<u32>) -> bool {
    match (window, here) {
        (Some(w), Some(h)) => w == h || w == u32::MAX,
        _ => true,
    }
}

/// The largest share of one monitor that `r` covers.
fn cover(r: Rect, monitors: &[Rect]) -> f32 {
    let share = |m: &Rect| {
        let w = (r.0 + r.2).min(m.0 + m.2) - r.0.max(m.0);
        let h = (r.1 + r.3).min(m.1 + m.3) - r.1.max(m.1);
        if w <= 0 || h <= 0 || m.2 <= 0 || m.3 <= 0 {
            return 0.0;
        }
        (w as f32 * h as f32) / (m.2 as f32 * m.3 as f32)
    };
    monitors.iter().map(share).fold(0.0, f32::max).min(1.0)
}

/// The parent from `/proc/<pid>/stat`: `pid (name) state parent ...`. The name may hold spaces and brackets.
fn parent_of(stat: &str) -> u32 {
    stat.rsplit_once(')').and_then(|(_, r)| r.split_whitespace().nth(1)).and_then(|p| p.parse().ok()).unwrap_or(0)
}

fn procs_in(root: &Path) -> Vec<ClientProc> {
    let with_parent = |info: ProcInfo| {
        let parent = std::fs::read_to_string(root.join(info.pid.to_string()).join("stat")).map_or(0, |s| parent_of(&s));
        ClientProc { info, parent }
    };
    crate::linux::proc_snapshot(root).into_iter().map(with_parent).collect()
}

impl ClientWindows for X11Windows {
    fn support(&self) -> Support {
        if !x11_session() {
            return Support::Unsupported(Reason::NotOnThisOs);
        }
        // a bare window manager without the lists cannot be asked
        match Desk::open().and_then(|d| d.prop(d.root, d.a._NET_CLIENT_LIST)) {
            Some(l) if !l.is_empty() => Support::Full,
            Some(_) => Support::Partial("this window manager has not listed any window"),
            None => Support::Unsupported(Reason::MissingDependency),
        }
    }

    fn procs(&self) -> Vec<ClientProc> {
        procs_in(Path::new("/proc"))
    }

    fn foreground(&self) -> Option<Front> {
        let d = Desk::open()?;
        let w = d.active()?;
        Some(Front { id: w.into(), pid: d.pid(w) })
    }

    fn windows(&self, pids: &[u32]) -> Vec<ClientWindow> {
        if pids.is_empty() {
            return Vec::new();
        }
        let Some(d) = Desk::open() else { return Vec::new() };
        let (here, monitors, scale) = (d.first(d.root, d.a._NET_CURRENT_DESKTOP), d.monitors(), d.scale());
        d.list().into_iter().filter_map(|w| d.look(w, pids, here, &monitors, scale)).take(64).collect()
    }

    fn raise(&self, id: u64) -> Raised {
        // the window manager is asked the way a taskbar asks (source 2); it restores a minimised window by itself
        const TASKBAR: u32 = 2;
        const WAIT: Duration = Duration::from_millis(600);
        let Ok(w) = Window::try_from(id) else { return Raised::Gone };
        let Some(d) = Desk::open() else { return Raised::Refused };
        if !d.list().contains(&w) {
            return Raised::Gone;
        }
        let msg = ClientMessageEvent::new(32, w, d.a._NET_ACTIVE_WINDOW, [TASKBAR, x11rb::CURRENT_TIME, 0, 0, 0]);
        let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        if d.c.send_event(false, d.root, mask, msg).is_err() || d.c.flush().is_err() {
            return Raised::Refused;
        }
        let end = Instant::now() + WAIT;
        while Instant::now() < end {
            if d.active() == Some(w) {
                return Raised::Front;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        Raised::Refused
    }

    /// `pkexec` becomes the program it was asked for once the user agrees, so while it has its own name it is waiting.
    fn permission_asked(&self, procs: &[ClientProc]) -> bool {
        procs.iter().any(|p| p.info.name == "pkexec")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_plain_x11_session_counts() {
        assert!(is_x11(Some("x11"), false, true) && is_x11(None, false, true));
        assert!(!is_x11(Some("wayland"), false, true), "an AppImage still runs in a Wayland session");
        assert!(!is_x11(Some("x11"), true, true) && !is_x11(Some("tty"), false, false));
    }

    #[test]
    fn parents_desktops_and_cover() {
        assert_eq!(parent_of("812 (steam (web) helper) S 640 812 812 0"), 640);
        assert_eq!(parent_of("nonsense"), 0);
        assert!(on_desktop(Some(1), Some(1)) && on_desktop(Some(u32::MAX), Some(0)) && on_desktop(None, Some(0)));
        assert!(!on_desktop(Some(2), Some(1)));
        let two = [(0, 0, 1920, 1080), (1920, 0, 1000, 1000)];
        assert_eq!(cover((1920, 0, 500, 1000), &two), 0.5);
        assert_eq!(cover((-10, -10, 4000, 4000), &two), 1.0);
        assert_eq!(cover((9000, 0, 10, 10), &two), 0.0);
    }
}
