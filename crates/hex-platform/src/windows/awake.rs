//! A power request of our process (`powercfg /requests` lists it with its reason). Windows drops it with the handle, so also with the
//! process.

#![allow(unsafe_code, reason = "Win32 power request calls")]
use crate::awake::{AwakeHold, KeepAwake};
use crate::caps::Support;
use crate::error::Result;
use std::time::Duration;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Power::{
    PowerClearRequest, PowerCreateRequest, PowerRequestSystemRequired, PowerSetRequest, SetThreadExecutionState, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
};
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::System::Threading::{REASON_CONTEXT, REASON_CONTEXT_0};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

/// `POWER_REQUEST_CONTEXT_VERSION`, `POWER_REQUEST_CONTEXT_SIMPLE_STRING`
const VERSION: u32 = 0;
const SIMPLE_STRING: u32 = 1;

pub struct WinAwake;

struct Request(HANDLE);
// SAFETY: a kernel handle is not tied to a thread.
unsafe impl Send for Request {}
impl AwakeHold for Request {}

impl Drop for Request {
    fn drop(&mut self) {
        // SAFETY: the handle is ours, valid and closed once.
        unsafe {
            PowerClearRequest(self.0, PowerRequestSystemRequired);
            CloseHandle(self.0);
        }
    }
}

impl KeepAwake for WinAwake {
    fn support(&self) -> Support {
        Support::Full
    }

    fn hold(&self, why: &str) -> Result<Box<dyn AwakeHold>> {
        let mut text: Vec<u16> = why.encode_utf16().chain(std::iter::once(0)).collect();
        let context = REASON_CONTEXT { Version: VERSION, Flags: SIMPLE_STRING, Reason: REASON_CONTEXT_0 { SimpleReasonString: text.as_mut_ptr() } };
        // SAFETY: the context and its text outlive the call, which copies them.
        let h = unsafe { PowerCreateRequest(&context) };
        if h.is_null() || h == INVALID_HANDLE_VALUE {
            return Err(std::io::Error::last_os_error().into());
        }
        let r = Request(h);
        // SAFETY: a valid request handle.
        if unsafe { PowerSetRequest(r.0, PowerRequestSystemRequired) } == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        Ok(Box::new(r))
    }

    fn idle(&self) -> Option<Duration> {
        let mut i = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        // SAFETY: a valid struct with its size; GetTickCount takes nothing.
        let now = unsafe { (GetLastInputInfo(&mut i) != 0).then(|| GetTickCount())? };
        // both count milliseconds in 32 bits and start over after 49 days
        Some(Duration::from_millis(u64::from(now.wrapping_sub(i.dwTime))))
    }

    fn touched(&self) {
        // SAFETY: takes flags only. Without ES_CONTINUOUS it sets the idle timers back once and leaves no request behind.
        unsafe { SetThreadExecutionState(ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED) };
    }
}
