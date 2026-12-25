//! What a piece of work costs, for tests of how its cost grows: the clock on the wall also counts what everything else on the PC does.

#![allow(unsafe_code, reason = "the CPU time of a thread")]

use std::time::Duration;

/// How long the calling thread has been at work so far.
pub fn this_thread() -> Duration {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::FILETIME;
        use windows_sys::Win32::System::Threading::{GetCurrentThread, GetThreadTimes};
        let mut t = [FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 }; 4];
        let [born, gone, kernel, user] = &mut t;
        // SAFETY: the pseudo-handle of the calling thread is always valid, the four out-structs are locals.
        unsafe { GetThreadTimes(GetCurrentThread(), born, gone, kernel, user) };
        t[2..].iter().map(|f| Duration::from_nanos(100 * (u64::from(f.dwHighDateTime) << 32 | u64::from(f.dwLowDateTime)))).sum()
    }
    #[cfg(unix)]
    {
        // SAFETY: a zeroed `timespec` is valid, the call fills in the local.
        let t = unsafe {
            let mut t: libc::timespec = std::mem::zeroed();
            libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t);
            t
        };
        Duration::new(t.tv_sec as u64, t.tv_nsec as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_counts_and_sleep_does_not() {
        let from = this_thread();
        std::thread::sleep(Duration::from_millis(300));
        let slept = this_thread() - from;
        assert!(slept < Duration::from_millis(200), "{slept:?}");
        let (from, mut n) = (this_thread(), 0u64);
        while this_thread() - from < Duration::from_millis(50) {
            n = std::hint::black_box(n + 1);
        }
        assert!(n > 0);
    }
}
