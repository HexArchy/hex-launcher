//! Windows Job Object with KILL_ON_JOB_CLOSE: every process this server starts (and their children, e.g. rustc) dies with the server,
//! even if the MCP client hard-kills it. Only processes explicitly assigned here are affected.
use std::process::Child;

#[cfg(windows)]
mod imp {
    #![allow(unsafe_code, reason = "Win32 job object")]
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;
    use std::sync::OnceLock;
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::System::JobObjects::*;

    struct Job(HANDLE);
    // SAFETY: a job HANDLE is an opaque kernel id that is never closed; any thread may use it.
    unsafe impl Send for Job {}
    // SAFETY: as above.
    unsafe impl Sync for Job {}

    fn job() -> Option<&'static Job> {
        static J: OnceLock<Option<Job>> = OnceLock::new();
        // SAFETY: plain Win32 calls; the struct is zeroed with the flag set and its size is passed; the handle is checked.
        J.get_or_init(|| unsafe {
            let h = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if h.is_null() {
                return None;
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let ok = SetInformationJobObject(h, JobObjectExtendedLimitInformation, &info as *const _ as *const _, std::mem::size_of_val(&info) as u32);
            if ok == 0 {
                return None;
            }
            Some(Job(h))
        })
        .as_ref()
    }

    pub fn assign(c: &Child) {
        if let Some(j) = job() {
            // SAFETY: the job handle is valid for the life of the process; the child handle is valid while `c` is borrowed.
            unsafe {
                AssignProcessToJobObject(j.0, c.as_raw_handle() as HANDLE);
            }
        }
    }
}

#[cfg(windows)]
pub fn assign(c: &Child) {
    imp::assign(c);
}
#[cfg(not(windows))]
pub fn assign(_c: &Child) {}
