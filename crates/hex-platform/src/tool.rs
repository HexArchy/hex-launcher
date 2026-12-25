//! A command-line tool of a store that works for Hex for minutes (legendary downloads a game): started without a window, its words go to a
//! file, and it is asked to stop the way Ctrl+C in a terminal does it, so that it can note how far it was. It runs helpers of its own, so
//! where the system has process groups the whole group is asked. None of them outlives Hex ([`end_all`]).
#![allow(unsafe_code, reason = "libc: a signal to a group that was made here")]

use std::ffi::OsStr;
use std::io;
use std::path::Path;
use std::process::{Child, Stdio};
use std::sync::{Mutex, PoisonError};

/// The groups that run now.
static RUNNING: Mutex<Vec<u32>> = Mutex::new(Vec::new());

pub struct Job {
    child: Child,
    over: Option<bool>,
}

pub fn start(program: &Path, args: &[&OsStr], env: &[(&str, &OsStr)], log: &Path) -> io::Result<Job> {
    let out = std::fs::File::create(log)?;
    let mut c = crate::host::host_command(program);
    c.args(args).envs(env.iter().copied()).stdin(Stdio::null()).stdout(out.try_clone()?).stderr(out);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        c.process_group(0);
        // started from a script in the background, Hex ignores Ctrl+C, and a child inherits that
        // SAFETY: between fork and exec; `signal` may be called there and touches no memory of ours.
        unsafe {
            c.pre_exec(|| {
                libc::signal(libc::SIGINT, libc::SIG_DFL);
                Ok(())
            })
        };
    }
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000); // CREATE_NO_WINDOW
    let child = c.spawn()?;
    RUNNING.lock().unwrap_or_else(PoisonError::into_inner).push(child.id());
    Ok(Job { child, over: None })
}

/// `hard`: not asked any more, ended.
fn tell(group: u32, hard: bool) {
    #[cfg(unix)]
    if let Ok(pid) = i32::try_from(group) {
        if pid > 1 {
            // SAFETY: a plain call. The group is that of a child that was not waited for yet, so its number is nobody else's.
            unsafe { libc::kill(-pid, if hard { libc::SIGKILL } else { libc::SIGINT }) };
        }
    }
    #[cfg(not(unix))]
    let _ = (group, hard);
}

impl Job {
    /// `None`: still at work, else whether it ended well.
    pub fn ended(&mut self) -> Option<bool> {
        if self.over.is_none() {
            if let Ok(Some(st)) = self.child.try_wait() {
                self.over = Some(st.success());
                RUNNING.lock().unwrap_or_else(PoisonError::into_inner).retain(|p| *p != self.child.id());
            }
        }
        self.over
    }
    /// Asks it to stop and waits a little; one that does not listen is ended.
    pub fn stop(&mut self) {
        if self.ended().is_some() {
            return;
        }
        tell(self.child.id(), false);
        for _ in 0..50 {
            if self.ended().is_some() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        tell(self.child.id(), true);
        let _ = self.child.kill();
        let _ = self.child.wait();
        RUNNING.lock().unwrap_or_else(PoisonError::into_inner).retain(|p| *p != self.child.id());
        self.over = Some(false);
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Hex ends: every tool is asked to stop. What they had is noted, and the next start goes on.
pub fn end_all() {
    let all = std::mem::take(&mut *RUNNING.lock().unwrap_or_else(PoisonError::into_inner));
    all.iter().for_each(|g| tell(*g, false));
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_is_asked_to_stop_and_its_words_are_kept() {
        let log = std::env::temp_dir().join(format!("hex-tool-{}.log", std::process::id()));
        let sh = Path::new("/bin/sh");
        let run = |script: &str| start(sh, &[OsStr::new("-c"), OsStr::new(script)], &[("HEX_WORD", OsStr::new("hello"))], &log).unwrap();
        let wait = |j: &mut Job| {
            (0..100).find_map(|_| {
                j.ended().or_else(|| {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                    None
                })
            })
        };
        let mut j = run("echo $HEX_WORD");
        assert_eq!(wait(&mut j), Some(true));
        assert_eq!(std::fs::read_to_string(&log).unwrap(), "hello\n");
        assert_eq!(wait(&mut run("exit 3")), Some(false));
        let mut j = run("trap 'echo noted; exit 1' INT; echo up; while :; do sleep 0.05; done");
        while !std::fs::read_to_string(&log).unwrap().contains("up") {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let t = std::time::Instant::now();
        j.stop();
        assert!(t.elapsed() < std::time::Duration::from_secs(4) && std::fs::read_to_string(&log).unwrap().ends_with("noted\n"));
        let _ = std::fs::remove_file(log);
    }
}
