//! Store client and installer windows (Win32). Window facts and the activation of one window; no process is opened.

use crate::caps::Support;
use crate::clientwin::{ClientProc, ClientWindow, ClientWindows, Front, Placed, Raised};
use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, HMONITOR, MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetWindowLongPtrW, GetWindowPlacement, GetWindowRect, GetWindowThreadProcessId, IsHungAppWindow, IsIconic, IsWindow,
    IsWindowVisible, IsZoomed, SetForegroundWindow, SetWindowPlacement, SetWindowPos, ShowWindowAsync, GWL_EXSTYLE, HWND_TOP, SWP_ASYNCWINDOWPOS,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_MAXIMIZE, SW_RESTORE, SW_SHOWMINNOACTIVE, WINDOWPLACEMENT, WPF_ASYNCWINDOWPLACEMENT,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

pub struct WinClientWindows;

/// Smaller than this at 100 % is no question (a helper or message-only window that forgot to hide).
const MIN_SIDE: i32 = 60;

fn look(w: HWND, pids: &[u32]) -> Option<ClientWindow> {
    // SAFETY: read-only queries on a handle EnumWindows just gave us, into locals of the declared sizes; a stale handle fails them.
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(w, &mut pid);
        if !pids.contains(&pid) || IsWindowVisible(w) == 0 {
            return None;
        }
        if GetWindowLongPtrW(w, GWL_EXSTYLE) as u32 & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) != 0 {
            return None;
        }
        // another virtual desktop, or a window the system hides although it says "visible"
        let mut cloaked = 0u32;
        if DwmGetWindowAttribute(w, DWMWA_CLOAKED as u32, &mut cloaked as *mut u32 as *mut _, 4) == 0 && cloaked != 0 {
            return None;
        }
        let minimised = IsIconic(w) != 0;
        let mut r: RECT = std::mem::zeroed();
        if minimised {
            // a minimised window sits at -32000: its normal place is what counts
            let mut p: WINDOWPLACEMENT = std::mem::zeroed();
            p.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
            if GetWindowPlacement(w, &mut p) == 0 {
                return None;
            }
            r = p.rcNormalPosition;
        } else if GetWindowRect(w, &mut r) == 0 {
            return None;
        }
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        let cover = if GetMonitorInfoW(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST), &mut mi) != 0 { share(&r, &mi.rcMonitor) } else { 0.0 };
        let dpi = GetDpiForWindow(w).max(96) as i32;
        let (width, height) = ((r.right - r.left) * 96 / dpi, (r.bottom - r.top) * 96 / dpi);
        (width >= MIN_SIDE && height >= MIN_SIDE).then_some(ClientWindow { id: w as usize as u64, pid, width, height, cover, minimised })
    }
}

/// The right side of a screen for a chat: left, top, width, height.
fn beside(m: &RECT, dpi: u32, page: bool) -> [i32; 4] {
    let (w, h) = (m.right - m.left, m.bottom - m.top);
    // a chat is a column, a page of the web wants the room it was made for
    let (part, least) = if page { (w * 45 / 100, 1000) } else { (w * 3 / 10, 520) };
    let wide = part.max(least * dpi.max(96) as i32 / 96).min(if page { w * 7 / 10 } else { w / 2 });
    let high = if page { h * 9 / 10 } else { h * 4 / 5 };
    [m.right - wide - w / 50, m.top + (h - high) / 2, wide, high]
}

fn put(w: HWND, [x, y, wide, high]: [i32; 4]) -> bool {
    // SAFETY: one move of a window; asked for and not waited for, so a program that hangs cannot stop Hex.
    unsafe { SetWindowPos(w, HWND_TOP, x, y, wide, high, SWP_NOACTIVATE | SWP_NOZORDER | SWP_ASYNCWINDOWPOS) != 0 }
}

struct Screen {
    whole: RECT,
    work: RECT,
    dpi: i32,
}

fn screen(m: HMONITOR) -> Option<Screen> {
    // SAFETY: questions about a monitor into locals of the declared sizes.
    unsafe {
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        let (mut dpi, mut same) = (96, 96);
        GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
        (GetMonitorInfoW(m, &mut mi) != 0).then(|| Screen { whole: mi.rcMonitor, work: mi.rcWork, dpi: dpi.max(96) as i32 })
    }
}

/// Where a window of `from` goes on `to`: left, top, width, height. Windows itself scales it on the way, so the size is that of before,
/// and the middle is reckoned with the one it will have.
fn onto(r: &RECT, from: &Screen, to: &Screen) -> [i32; 4] {
    if share(r, &from.whole) >= 0.97 {
        let t = &to.whole;
        return [t.left, t.top, t.right - t.left, t.bottom - t.top];
    }
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let (room_w, room_h) = (to.work.right - to.work.left, to.work.bottom - to.work.top);
    let (then_w, then_h) = ((w * to.dpi / from.dpi).min(room_w), (h * to.dpi / from.dpi).min(room_h));
    [to.work.left + (room_w - then_w) / 2, to.work.top + (room_h - then_h) / 2, then_w * from.dpi / to.dpi, then_h * from.dpi / to.dpi]
}

fn share(r: &RECT, m: &RECT) -> f32 {
    let area = |l: i32, t: i32, rr: i32, b: i32| i64::from((rr - l).max(0)) * i64::from((b - t).max(0));
    let seen = area(r.left.max(m.left), r.top.max(m.top), r.right.min(m.right), r.bottom.min(m.bottom));
    (seen as f64 / area(m.left, m.top, m.right, m.bottom).max(1) as f64) as f32
}

impl ClientWindows for WinClientWindows {
    fn support(&self) -> Support {
        Support::Full
    }

    fn procs(&self) -> Vec<ClientProc> {
        super::procs::snapshot_with_parents()
    }

    fn foreground(&self) -> Option<Front> {
        // SAFETY: plain queries; the out value is a local.
        unsafe {
            let w = GetForegroundWindow();
            if w.is_null() {
                return None;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(w, &mut pid);
            Some(Front { id: w as usize as u64, pid })
        }
    }

    fn windows(&self, pids: &[u32]) -> Vec<ClientWindow> {
        unsafe extern "system" fn each(w: HWND, l: LPARAM) -> i32 {
            // SAFETY: `l` is the `(pids, out)` pointer handed to EnumWindows below, alive for the whole synchronous call.
            let ctx = unsafe { &mut *(l as *mut (&[u32], Vec<ClientWindow>)) };
            if ctx.1.len() < 64 {
                ctx.1.extend(look(w, ctx.0));
            }
            1
        }
        let mut ctx: (&[u32], Vec<ClientWindow>) = (pids, Vec::new());
        if !pids.is_empty() {
            // SAFETY: `ctx` outlives the synchronous EnumWindows call that uses the pointer.
            unsafe {
                EnumWindows(Some(each), &mut ctx as *mut (&[u32], Vec<ClientWindow>) as LPARAM);
            }
        }
        ctx.1
    }

    fn raise(&self, id: u64) -> Raised {
        let w = id as usize as HWND;
        // SAFETY: activation only, of a window the caller identified as a store client's; a stale handle is refused by the calls.
        // Nothing here waits for the other program, so one that hangs cannot stop Hex.
        unsafe {
            if IsWindow(w) == 0 || IsWindowVisible(w) == 0 {
                return Raised::Gone;
            }
            if IsHungAppWindow(w) != 0 {
                return Raised::Refused;
            }
            if IsIconic(w) != 0 {
                ShowWindowAsync(w, SW_RESTORE);
            }
            SetWindowPos(w, HWND_TOP, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_ASYNCWINDOWPOS);
            if SetForegroundWindow(w) != 0 || GetForegroundWindow() == w {
                Raised::Front
            } else {
                Raised::Refused
            }
        }
    }

    fn place_beside(&self, id: u64, game: u64, wide: bool) -> Option<Placed> {
        let (w, game) = (id as usize as HWND, game as usize as HWND);
        // SAFETY: questions about two windows into locals of the declared sizes; a stale handle fails them.
        unsafe {
            if w == game || IsWindow(w) == 0 || IsWindow(game) == 0 || IsIconic(w) != 0 || IsZoomed(w) != 0 {
                return None;
            }
            let (mut r, mut mi): (RECT, MONITORINFO) = (std::mem::zeroed(), std::mem::zeroed());
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            if GetWindowRect(w, &mut r) == 0 || GetMonitorInfoW(MonitorFromWindow(game, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 {
                return None;
            }
            let was = [r.left, r.top, r.right - r.left, r.bottom - r.top];
            put(w, beside(&mi.rcMonitor, GetDpiForWindow(game), wide)).then_some(Placed { id, was })
        }
    }

    fn moves(&self) -> bool {
        true
    }

    fn bring_to(&self, id: u64, (x, y): (i32, i32)) -> bool {
        let w = id as usize as HWND;
        // SAFETY: questions about a window and two monitors into locals of the declared sizes, then moves that are asked for and not
        // waited for, so a program that hangs cannot stop Hex; a stale handle fails every call.
        unsafe {
            if IsWindow(w) == 0 || IsWindowVisible(w) == 0 || IsHungAppWindow(w) != 0 {
                return false;
            }
            let (now, there) = (MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST), MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL));
            if there.is_null() || now == there {
                return false;
            }
            let mut state = 0;
            if GetForegroundWindow() == w && SHQueryUserNotificationState(&mut state) == 0 && state == QUNS_RUNNING_D3D_FULL_SCREEN {
                return false;
            }
            let (Some(from), Some(to)) = (screen(now), screen(there)) else { return false };
            let mut p: WINDOWPLACEMENT = std::mem::zeroed();
            p.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
            if IsIconic(w) != 0 {
                if GetWindowPlacement(w, &mut p) == 0 {
                    return false;
                }
                let [l, t, wide, high] = onto(&p.rcNormalPosition, &from, &to);
                p.rcNormalPosition = RECT { left: l, top: t, right: l + wide, bottom: t + high };
                // it stays minimised, and maximised after that if it was
                p.flags |= WPF_ASYNCWINDOWPLACEMENT;
                p.showCmd = SW_SHOWMINNOACTIVE as u32;
                return SetWindowPlacement(w, &p) != 0;
            }
            if IsZoomed(w) != 0 {
                if GetWindowPlacement(w, &mut p) == 0 {
                    return false;
                }
                // a maximised window stays on its monitor until it is an ordinary one for a moment
                ShowWindowAsync(w, SW_RESTORE);
                let moved = put(w, onto(&p.rcNormalPosition, &from, &to));
                ShowWindowAsync(w, SW_MAXIMIZE);
                return moved;
            }
            let mut r: RECT = std::mem::zeroed();
            GetWindowRect(w, &mut r) != 0 && put(w, onto(&r, &from, &to))
        }
    }

    fn put_back(&self, p: &Placed) {
        let w = p.id as usize as HWND;
        // SAFETY: questions about a window; one that is gone, minimised or maximised is left alone.
        if unsafe { IsWindow(w) != 0 && IsIconic(w) == 0 && IsZoomed(w) == 0 } {
            put(w, p.was);
        }
    }

    fn permission_asked(&self, procs: &[ClientProc]) -> bool {
        let real = super::sysdir::sys32("consent.exe");
        procs.iter().any(|p| {
            p.info.name.eq_ignore_ascii_case("consent.exe") && p.info.image.as_ref().is_some_and(|i| i.as_os_str().eq_ignore_ascii_case(real.as_os_str()))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn share_of_a_monitor() {
        let m = RECT { left: 1920, top: 0, right: 3840, bottom: 1080 };
        assert_eq!(share(&m, &m), 1.0);
        // a window half on the second monitor
        assert_eq!(share(&RECT { left: 960, top: 0, right: 2880, bottom: 1080 }, &m), 0.5);
        assert_eq!(share(&RECT { left: 0, top: 0, right: 10, bottom: 10 }, &m), 0.0);
    }

    #[test]
    fn a_chat_stands_at_the_right_and_leaves_the_game_to_be_seen() {
        for (w, h, dpi) in [(1920, 1080, 96), (3840, 2160, 144), (3440, 1440, 96), (1280, 800, 96)] {
            let m = RECT { left: -w, top: 40, right: 0, bottom: 40 + h };
            let [x, y, wide, high] = beside(&m, dpi, false);
            assert!(x >= m.left + w / 3 && x + wide < m.right && y > m.top && y + high < m.bottom, "{w}x{h}: {x} {y} {wide} {high}");
            assert!(wide <= w / 2 && wide >= 500, "{wide}");
        }
        assert_eq!(WinClientWindows.place_beside(0, 0, false), None);
    }

    #[test]
    fn a_window_goes_to_the_other_display() {
        let mon = |left: i32, w: i32, h: i32, dpi| {
            let whole = RECT { left, top: 0, right: left + w, bottom: h };
            Screen { whole, work: RECT { bottom: h - 48, ..whole }, dpi }
        };
        let (one, four_k) = (mon(1920, 1920, 1080, 96), mon(-3840, 3840, 2160, 192));
        assert_eq!(onto(&one.whole, &one, &four_k), [-3840, 0, 3840, 2160], "borderless fills the other one");
        // 800 x 600 at 100 % is 1600 x 1200 at 200 %, which Windows makes of it
        let r = RECT { left: 2000, top: 100, right: 2800, bottom: 700 };
        assert_eq!(onto(&r, &one, &four_k), [-3840 + 1120, 456, 800, 600]);
        // larger than the room there
        let big = RECT { left: -3700, top: 50, right: -100, bottom: 2100 };
        let [x, y, w, h] = onto(&big, &four_k, &mon(0, 1280, 720, 96));
        assert!(x >= 0 && y >= 0 && w / 2 <= 1280 && h / 2 <= 672, "{x} {y} {w} {h}");
        assert!(!WinClientWindows.bring_to(0, (0, 0)));
    }

    /// Read-only against the real desktop: nothing is raised.
    #[test]
    fn reads_this_desktop() {
        let ps = WinClientWindows.procs();
        let me = ps.iter().find(|p| p.info.pid == std::process::id()).expect("this process is listed");
        assert!(me.parent != 0);
        assert!(WinClientWindows.windows(&[]).is_empty());
        assert_eq!(WinClientWindows.raise(0), Raised::Gone);
    }
}
