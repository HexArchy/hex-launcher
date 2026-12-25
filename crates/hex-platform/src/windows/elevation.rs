//! One UAC prompt for one program.

#![allow(unsafe_code, reason = "Win32 elevated ShellExecute")]
use crate::caps::{Elevation, Support};
use crate::error::{PlatformError, Result};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;

pub struct WinElevation;

/// Starts a program whose own manifest asks for administrator rights (`CreateProcess` refuses it with 740): the shell shows Windows'
/// permission box, and only a yes there starts it. Blocks until the box is answered. `args` is one ready line. Returns the pid.
pub(super) fn start_asking(exe: &Path, args: &str, cwd: Option<&Path>) -> std::io::Result<u32> {
    use windows_sys::Win32::System::Threading::GetProcessId;
    // SAFETY: the handle is open as long as `p` lives.
    Ok(ask_shell(exe, args, cwd)?.map_or(0, |p| unsafe { GetProcessId(p.as_raw_handle()) }))
}

/// The same, with the process itself; `None` when the shell did not start a new one.
pub(super) fn ask_shell(exe: &Path, args: &str, cwd: Option<&Path>) -> std::io::Result<Option<OwnedHandle>> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    let wide = |s: &std::ffi::OsStr| s.encode_wide().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let (file, par, dir) = (wide(exe.as_os_str()), wide(args.as_ref()), cwd.map(|d| wide(d.as_os_str())));
    // SAFETY: SHELLEXECUTEINFOW is plain data; all-zero is a valid initial value.
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    // no message box of the shell: a refusal comes back as an error
    info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI;
    info.lpFile = file.as_ptr();
    info.lpParameters = par.as_ptr();
    info.lpDirectory = dir.as_ref().map_or(std::ptr::null(), |d| d.as_ptr());
    info.nShow = 1; // SW_SHOWNORMAL

    // SAFETY: `info` points at NUL-terminated strings that outlive the call; the handle, when there is one, is ours to close.
    unsafe {
        if ShellExecuteExW(&mut info) == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok((!info.hProcess.is_null()).then(|| OwnedHandle::from_raw_handle(info.hProcess)))
    }
}

impl Elevation for WinElevation {
    fn support(&self) -> Support {
        Support::Full
    }

    /// Runs `exe` elevated (`runas`, hidden window) with `args` joined by spaces (callers pass pre-quoted pieces), waits, returns its exit code.
    /// `Err` when the prompt is declined ([`crate::setups::was_refused`]) or not allowed at all.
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
            if ShellExecuteExW(&mut info) == 0 {
                return Err(std::io::Error::last_os_error().into());
            }
            if info.hProcess.is_null() {
                return Err(PlatformError::Other("nothing was started".into()));
            }
            WaitForSingleObject(info.hProcess, INFINITE);
            let mut code = 1u32;
            GetExitCodeProcess(info.hProcess, &mut code);
            CloseHandle(info.hProcess);
            Ok(code as i32)
        }
    }
}
