//! Our own window comes to the front: told at once by the window itself.
//!
//! On Windows the toolkit takes the focus from the page (WebView2 `GotFocus`), which says nothing while the page is hidden: behind a
//! running game, in a minimised window. So the window is asked for its own `WM_ACTIVATE`. Elsewhere the toolkit's event comes from the
//! window as it is.
#![allow(unsafe_code, reason = "Win32: a subclass of our own window")]

/// Calls `told` on every activation of `window` (a handle of ours, `HWND`), on its thread, on which this has to be called too. True: an
/// activation never goes unnoticed (it may be told twice, and in the middle of another message: only wake somebody). Where the toolkit tells it already, `told` is not used.
pub fn tell(window: isize, told: Box<dyn Fn()>) -> bool {
    #[cfg(windows)]
    return win::subclass(window, told);
    #[cfg(not(windows))]
    {
        let _ = (window, told);
        true
    }
}

#[cfg(windows)]
mod win {
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{WM_ACTIVATE, WM_NCDESTROY};

    type Told = Box<dyn Fn()>;
    const ID: usize = 0x4845_5801;

    pub fn subclass(window: isize, told: Told) -> bool {
        let told = Box::into_raw(Box::new(told));
        // SAFETY: our own window, on its own thread; `told` belongs to the window from here on and is taken back when it ends.
        unsafe {
            if SetWindowSubclass(window as HWND, Some(hear), ID, told as usize) != 0 {
                return true;
            }
            drop(Box::from_raw(told));
        }
        false
    }

    unsafe extern "system" fn hear(w: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, told: usize) -> LRESULT {
        // SAFETY: `told` is the pointer `subclass` gave to this window, valid until the window's last message, which takes it back.
        unsafe {
            let r = DefSubclassProc(w, msg, wp, lp);
            match msg {
                // the low word: 0 is the loss of it
                WM_ACTIVATE if wp & 0xffff != 0 => (*(told as *const Told))(),
                WM_NCDESTROY => {
                    RemoveWindowSubclass(w, Some(hear), ID);
                    drop(Box::from_raw(told as *mut Told));
                }
                _ => {}
            }
            r
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::tell;
    use std::rc::Rc;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, SendMessageW, HWND_MESSAGE, WA_ACTIVE, WA_CLICKACTIVE, WA_INACTIVE, WM_ACTIVATE,
    };

    /// A message-only window: nothing is ever seen.
    #[test]
    fn our_window_tells_each_activation_and_lets_go_at_its_end() {
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        let n = Rc::new(std::cell::Cell::new(0));
        // SAFETY: a window of this thread, made and ended here.
        unsafe {
            let (none, null) = (std::ptr::null_mut(), std::ptr::null());
            let w = CreateWindowExW(0, class.as_ptr(), null, 0, 0, 0, 0, 0, HWND_MESSAGE, none, none, std::ptr::null());
            assert!(!w.is_null());
            let m = n.clone();
            assert!(tell(w as isize, Box::new(move || m.set(m.get() + 1))));
            for (how, told) in [(WA_ACTIVE, true), (WA_INACTIVE, false), (WA_CLICKACTIVE | 0x1_0000, true)] {
                n.set(0);
                // the system answers with an activation of its own: once or twice
                SendMessageW(w, WM_ACTIVATE, how as usize, 0);
                assert_eq!(n.get() > 0, told, "{how}");
            }
            assert_eq!(Rc::strong_count(&n), 2);
            DestroyWindow(w);
        }
        assert_eq!(Rc::strong_count(&n), 1);
        assert!(!tell(0, Box::new(|| ())), "no window");
    }
}
