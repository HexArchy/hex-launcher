//! Closing a game's processes on Windows. Polite first ([`close_windows`] posts WM_CLOSE to the top-level windows of the pids,
//! no process handle is opened); only [`terminate`] opens the selected pids (PROCESS_TERMINATE only).

use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows_sys::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, WM_CLOSE};

struct Ctx<'a> {
    pids: &'a [u32],
    sent: usize,
}

// SAFETY: EnumWindows passes back the `Ctx` pointer given in `close_windows`, which is alive for the whole enumeration.
unsafe extern "system" fn each(hwnd: HWND, lp: LPARAM) -> i32 {
    let ctx = &mut *(lp as *mut Ctx);
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if ctx.pids.contains(&pid) && IsWindowVisible(hwnd) != 0 && PostMessageW(hwnd, WM_CLOSE, 0, 0) != 0 {
        ctx.sent += 1;
    }
    1
}

pub fn close_windows(pids: &[u32]) -> usize {
    let mut ctx = Ctx { pids, sent: 0 };
    // SAFETY: `ctx` outlives the synchronous EnumWindows call that uses the pointer.
    unsafe {
        EnumWindows(Some(each), &mut ctx as *mut Ctx as LPARAM);
    }
    ctx.sent
}

pub fn terminate(pids: &[u32]) -> usize {
    let mut n = 0;
    for &pid in pids {
        // SAFETY: the handle is checked for null, used only for TerminateProcess and closed.
        unsafe {
            let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
            if h.is_null() {
                continue;
            }
            if TerminateProcess(h, 1) != 0 {
                n += 1;
            }
            CloseHandle(h);
        }
    }
    n
}
