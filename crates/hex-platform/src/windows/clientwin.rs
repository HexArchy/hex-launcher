//! Store client and installer windows (Win32). Window facts and the activation of one window; no process is opened.

use crate::caps::Support;
use crate::clientwin::{ClientProc, ClientWindow, ClientWindows, Front, Raised};
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetWindowLongPtrW, GetWindowPlacement, GetWindowRect, GetWindowThreadProcessId, IsHungAppWindow, IsIconic, IsWindow,
    IsWindowVisible, SetForegroundWindow, SetWindowPos, ShowWindowAsync, GWL_EXSTYLE, HWND_TOP, SWP_ASYNCWINDOWPOS, SWP_NOMOVE, SWP_NOSIZE, SW_RESTORE,
    WINDOWPLACEMENT, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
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
