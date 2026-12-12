//! Windows Job Object with KILL_ON_JOB_CLOSE: every process this server starts (and their children, e.g. rustc) dies with the server,
//! even if the MCP client hard-kills it. Only processes explicitly assigned here are affected.
use std::process::Child;

#[cfg(windows)]
mod imp {
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;
    use std::sync::OnceLock;
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::System::JobObjects::*;

    struct Job(HANDLE);
    unsafe impl Send for Job {}
    unsafe impl Sync for Job {}

    fn job() -> Option<&'static Job> {
        static J: OnceLock<Option<Job>> = OnceLock::new();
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
            unsafe {
                AssignProcessToJobObject(j.0, c.as_raw_handle() as HANDLE);
            }
        }
    }
}

#[cfg(windows)]
pub fn assign(c: &Child) {
    imp::assign(c)
}
#[cfg(not(windows))]
pub fn assign(_c: &Child) {}
