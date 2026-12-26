//! Mouse and Escape through `SendInput`, the touch keyboard through the shell's own switch for it.
//!
//! Windows drops input for a window of a program that runs as administrator (UIPI) and reports nothing about it; the caller notices that
//! the pointer stays where it is.

use super::audio::{com_err, Com};
use crate::caps::{ProcInfo, Support};
use crate::clientwin::Front;
use crate::error::{PlatformError, Result};
use crate::pointer::{Button, PointerControl};
use std::time::{Duration, Instant};
use windows::core::{interface, IUnknown, IUnknown_Vtbl, GUID, HRESULT};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_HANDLER, CLSCTX_INPROC_SERVER, CLSCTX_LOCAL_SERVER};
use windows::Win32::UI::Shell::{FrameworkInputPane, IFrameworkInputPane};
use windows_sys::Win32::Foundation::{POINT, RECT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_WHEEL, MOUSEINPUT, VK_CONTROL,
    VK_ESCAPE, VK_SHIFT, VK_TAB,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetAncestor, GetCursorPos, GetDesktopWindow, GetSystemMetrics, GetWindowRect, GetWindowThreadProcessId, WindowFromPoint, GA_ROOT, SM_CXVIRTUALSCREEN,
    SM_CYSCREEN, SM_CYVIRTUALSCREEN, SM_SWAPBUTTON, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, WHEEL_DELTA,
};

pub struct WinPointer;

fn send(list: &[INPUT]) {
    // SAFETY: the pointer and count describe `list`; the size is that of one element.
    unsafe { SendInput(list.len() as u32, list.as_ptr(), std::mem::size_of::<INPUT>() as i32) };
}

fn mouse(dx: i32, dy: i32, data: i32, flags: u32) -> INPUT {
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx, dy, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}

/// Held for a few frames: a program may only look now and then which keys are down.
pub(super) fn shift_tab() {
    chord((VK_SHIFT, 0x2A), (VK_TAB, 0x0F));
}

pub(super) fn ctrl_v() {
    chord((VK_CONTROL, 0x1D), (0x56, 0x2F));
}

fn chord(with: (u16, u16), key_of: (u16, u16)) {
    let key = |(vk, scan): (u16, u16), flags: u32| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
    };
    send(&[key(with, 0), key(key_of, 0)]);
    std::thread::sleep(Duration::from_millis(80));
    send(&[key(key_of, KEYEVENTF_KEYUP), key(with, KEYEVENTF_KEYUP)]);
}

fn metric(i: i32) -> i32 {
    // SAFETY: takes an index, returns a number.
    unsafe { GetSystemMetrics(i) }
}

fn cursor() -> Option<POINT> {
    let mut p = POINT { x: 0, y: 0 };
    // SAFETY: a valid out-pointer.
    (unsafe { GetCursorPos(&mut p) } != 0).then_some(p)
}

/// A place on the whole desktop in the 0..=65535 grid of absolute mouse input: the middle of the pixel, so rounding cannot leave it.
fn on_grid(v: i32, start: i32, size: i32) -> i32 {
    let size = i64::from(size.max(1));
    let at = i64::from(v - start).clamp(0, size - 1);
    (((at * 2 + 1) * 65536) / (size * 2)) as i32
}

// ---- touch keyboard ----------------------------------------------------------------------------------------------------------------

/// What the keyboard button of the taskbar calls. Not documented, unchanged since Windows 10.
#[interface("37c994e7-432b-4834-a2f7-dce1f13b834b")]
unsafe trait ITipInvocation: IUnknown {
    fn toggle(&self, window: windows::Win32::Foundation::HWND) -> HRESULT;
}
const TIP: GUID = GUID::from_u128(0x4ce576fa_83dc_4f88_951c_9d0782b4e376);

fn toggle() -> windows::core::Result<()> {
    // SAFETY: activation of a system class and one call with the desktop's window handle; the caller holds a `Com`.
    unsafe {
        let t: ITipInvocation = CoCreateInstance(&TIP, None, CLSCTX_INPROC_HANDLER | CLSCTX_LOCAL_SERVER)?;
        t.toggle(windows::Win32::Foundation::HWND(GetDesktopWindow())).ok()
    }
}

/// `Common Files\microsoft shared\ink\TabTip.exe` of this Windows.
fn tabtip() -> std::path::PathBuf {
    let sys = super::sysdir::sys32("consent.exe");
    let drive = sys.ancestors().last().map(std::path::Path::to_path_buf).unwrap_or_else(|| r"C:\".into());
    drive.join(r"Program Files\Common Files\microsoft shared\ink\TabTip.exe")
}

impl PointerControl for WinPointer {
    fn support(&self) -> Support {
        Support::Full
    }

    fn position(&self) -> Option<(i32, i32)> {
        cursor().map(|p| (p.x, p.y))
    }

    fn screen_height(&self) -> i32 {
        metric(SM_CYSCREEN).max(1)
    }

    fn centre(&self, window: u64) -> Option<(i32, i32)> {
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        // SAFETY: a valid out-pointer; a stale window handle makes the call fail.
        (unsafe { GetWindowRect(window as usize as _, &mut r) } != 0).then_some(((r.left + r.right) / 2, (r.top + r.bottom) / 2))
    }

    fn under(&self) -> Option<Front> {
        let p = cursor()?;
        // SAFETY: plain queries by value; the out value is a local.
        unsafe {
            let w = WindowFromPoint(p);
            if w.is_null() {
                return None;
            }
            let root = GetAncestor(w, GA_ROOT);
            let root = if root.is_null() { w } else { root };
            let mut pid = 0u32;
            GetWindowThreadProcessId(root, &mut pid);
            Some(Front { id: root as usize as u64, pid })
        }
    }

    fn move_to(&self, x: i32, y: i32) {
        let (gx, gy) = (on_grid(x, metric(SM_XVIRTUALSCREEN), metric(SM_CXVIRTUALSCREEN)), on_grid(y, metric(SM_YVIRTUALSCREEN), metric(SM_CYVIRTUALSCREEN)));
        send(&[mouse(gx, gy, 0, MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK)]);
    }

    fn button(&self, b: Button, down: bool) {
        // for a left-handed mouse Windows swaps what is sent here too
        let left = (b == Button::Left) == (metric(SM_SWAPBUTTON) == 0);
        let flag = match (left, down) {
            (true, true) => MOUSEEVENTF_LEFTDOWN,
            (true, false) => MOUSEEVENTF_LEFTUP,
            (false, true) => MOUSEEVENTF_RIGHTDOWN,
            (false, false) => MOUSEEVENTF_RIGHTUP,
        };
        send(&[mouse(0, 0, 0, flag)]);
    }

    fn scroll(&self, x: i32, y: i32) {
        let step = WHEEL_DELTA as i32;
        if y != 0 {
            send(&[mouse(0, 0, -y * step, MOUSEEVENTF_WHEEL)]);
        }
        if x != 0 {
            send(&[mouse(0, 0, x * step, MOUSEEVENTF_HWHEEL)]);
        }
    }

    fn escape(&self) {
        let key = |flags| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_ESCAPE, wScan: 1, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
        };
        send(&[key(0), key(KEYEVENTF_KEYUP)]);
    }

    fn is_keyboard(&self, p: &ProcInfo) -> bool {
        let Some(image) = p.image.as_deref() else { return false };
        let low = image.to_string_lossy().to_lowercase();
        // Windows 11 and later builds of 10; the older one belongs to TabTip itself
        (matches!(p.name.to_lowercase().as_str(), "textinputhost.exe" | "windowsinternal.composableshell.experiences.textinput.inputapp.exe")
            && low.contains(r"\windows\systemapps\"))
            || image.as_os_str().eq_ignore_ascii_case(tabtip().as_os_str())
    }

    fn keyboard_shown(&self) -> bool {
        let _com = Com::new();
        // SAFETY: activation of a system class and one query; `_com` lives for the whole block.
        unsafe {
            let pane: windows::core::Result<IFrameworkInputPane> = CoCreateInstance(&FrameworkInputPane, None, CLSCTX_INPROC_SERVER);
            pane.and_then(|p| p.Location()).is_ok_and(|r| r.right > r.left && r.bottom > r.top)
        }
    }

    fn keyboard(&self, show: bool) -> Result<()> {
        if self.keyboard_shown() == show {
            return Ok(());
        }
        let _com = Com::new();
        if toggle().is_ok() {
            return Ok(());
        }
        // its process is not running yet: start it as the taskbar would, then ask again
        let exe = tabtip();
        if !exe.is_file() {
            return Err(PlatformError::NotFound("TabTip.exe".into()));
        }
        super::shell_open(&exe)?;
        let end = Instant::now() + Duration::from_secs(2);
        loop {
            std::thread::sleep(Duration::from_millis(150));
            if self.keyboard_shown() == show {
                return Ok(());
            }
            match toggle() {
                Ok(()) => return Ok(()),
                Err(e) if Instant::now() >= end => return Err(com_err(e)),
                Err(_) => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows turns the grid back with `grid * size / 65536`.
    #[test]
    fn the_grid_hits_every_pixel() {
        for (start, size) in [(0, 1920), (-2560, 6400), (0, 7680)] {
            for v in start..start + size {
                let back = (i64::from(on_grid(v, start, size)) * i64::from(size) / 65536) as i32 + start;
                assert_eq!(back, v, "of {size}");
            }
        }
        assert_eq!(on_grid(-50, 0, 1920), on_grid(0, 0, 1920));
        assert_eq!(on_grid(9999, 0, 1920), on_grid(1919, 0, 1920));
    }

    #[test]
    fn only_the_systems_keyboard_counts() {
        let p = |i: &str| ProcInfo { pid: 1, name: i.rsplit('\\').next().unwrap().into(), image: Some(i.into()) };
        assert!(WinPointer.is_keyboard(&p(r"C:\Windows\SystemApps\MicrosoftWindows.Client.CBS_cw5n1h2txyewy\TextInputHost.exe")));
        assert!(WinPointer.is_keyboard(&p(&tabtip().to_string_lossy())));
        assert!(!WinPointer.is_keyboard(&p(r"D:\Games\X\TextInputHost.exe")));
        assert!(!WinPointer.is_keyboard(&p(r"D:\Games\X\TabTip.exe")));
    }
}
