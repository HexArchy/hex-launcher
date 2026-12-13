//! One UAC prompt for one program (moved from hex-app: Vibepollo's helper and the WebView2 block removal used a copy each).

#![allow(unsafe_code, reason = "Win32 elevated ShellExecute")]
use crate::caps::{Elevation, Support};
use crate::error::{PlatformError, Result};
use std::path::Path;

pub struct WinElevation;

impl Elevation for WinElevation {
    fn support(&self) -> Support {
        Support::Full
    }

    /// Runs `exe` elevated (`runas`, hidden window) with `args` joined by spaces (callers pass pre-quoted pieces), waits, returns its exit code.
    /// `Err` when the prompt is declined or fails.
    fn run_elevated(&self, exe: &Path, args: &[String]) -> Result<i32> {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
        use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
        let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        let (verb, file, par) = (wide("runas"), wide(&exe.display().to_string()), wide(&args.join(" ")));
        // SAFETY: SHELLEXECUTEINFOW is plain data; all-zero is a valid initial value.
        let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
        info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS;
        info.lpVerb = verb.as_ptr();
        info.lpFile = file.as_ptr();
        info.lpParameters = par.as_ptr();
        info.nShow = 0; // SW_HIDE
                        // SAFETY: `info` points at NUL-terminated strings that outlive the call; the process handle is waited on and closed.
        unsafe {
            if ShellExecuteExW(&mut info) == 0 || info.hProcess.is_null() {
                return Err(PlatformError::Other("declined".into())); // UAC refused
            }
            WaitForSingleObject(info.hProcess, INFINITE);
            let mut code = 1u32;
            GetExitCodeProcess(info.hProcess, &mut code);
            CloseHandle(info.hProcess);
            Ok(code as i32)
        }
    }
}
