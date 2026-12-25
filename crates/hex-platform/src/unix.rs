//! Shared by the Linux and macOS adapters: spawning, signals, disk space.

use crate::error::{PlatformError, Result};
use crate::host::host_command;
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

/// Runs a helper (`xdg-open`, `open`, `notify-send`) detached from our stdio and reaps it on a thread, so no zombie stays.
pub(crate) fn run_detached(program: &str, args: &[&std::ffi::OsStr]) -> Result<()> {
    let mut child = host_command(program).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            PlatformError::NotFound(program.to_string())
        } else {
            e.into()
        }
    })?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// Gives a link to the system's opener and stays long enough to hear that no program takes such links: `open` and `xdg-open` say so
/// within moments. `no_program`: the exit codes that mean it; others are ignored, for some desktops pass on whatever the program returned.
/// A web page does not wait: there is no launcher to miss, and `xdg-open` stays for as long as a browser it had to start.
pub(crate) fn open_link(opener: &[&str], uri: &str, no_program: &[i32]) -> Result<()> {
    open_link_in(opener, uri, no_program, Duration::from_millis(700))
}

/// `opener`: the program and what it is told before the link.
fn open_link_in(opener: &[&str], uri: &str, no_program: &[i32], listen: Duration) -> Result<()> {
    let (program, first) = opener.split_first().ok_or_else(|| PlatformError::Invalid("no opener".into()))?;
    let mut child = host_command(program).args(first).arg(uri).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    let web = uri.split_once(':').is_some_and(|s| s.0.eq_ignore_ascii_case("https") || s.0.eq_ignore_ascii_case("http"));
    let end = Instant::now() + if web { Duration::ZERO } else { listen };
    while Instant::now() < end {
        if let Some(st) = child.try_wait()? {
            return match st.code() {
                Some(c) if no_program.contains(&c) => {
                    let scheme = uri.split_once(':').map_or("", |s| s.0);
                    Err(PlatformError::Other(format!("the launcher for {scheme}: links is not installed")))
                }
                _ => Ok(()),
            };
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// Minutes the local clock is ahead of UTC now. `tzset` first: the zone may have changed since the program started.
#[allow(unsafe_code)]
pub(crate) fn utc_offset_min() -> Result<i32> {
    extern "C" {
        fn tzset();
    }
    // SAFETY: `tm` is a plain struct for which zeroes are valid; both pointers are to live values on this stack.
    let tm = unsafe {
        tzset();
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&now, &mut tm).is_null() {
            return Err(std::io::Error::last_os_error().into());
        }
        tm
    };
    Ok((tm.tm_gmtoff / 60) as i32)
}

/// Gives `data` to a command on its stdin and waits until it exits 0 (killed after `timeout`).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn feed(program: &str, args: &[&str], data: &[u8], timeout: Duration) -> Result<()> {
    let mut child = host_command(program).args(args).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    let pipe = child.stdin.take();
    let end = Instant::now() + timeout;
    std::thread::scope(|s| {
        // on its own thread: a program that does not read must not hold us
        s.spawn(move || pipe.map(|mut p| std::io::Write::write_all(&mut p, data)));
        loop {
            match child.try_wait()? {
                Some(st) if st.success() => return Ok(()),
                Some(st) => return Err(PlatformError::Other(format!("{program}: {st}"))),
                None if Instant::now() >= end => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(PlatformError::Other(format!("{program}: no answer")));
                }
                None => std::thread::sleep(Duration::from_millis(15)),
            }
        }
    })
}

/// Runs a command and returns its stdout when it exits 0 within `timeout` (killed otherwise).
pub(crate) fn run_capture(program: &str, args: &[&str], timeout: Duration) -> Option<String> {
    let mut c = host_command(program);
    if cfg!(target_os = "linux") {
        // the output is parsed: with a Russian or German locale `pactl` writes "0,00" where JSON has "0.00"
        c.env("LC_ALL", "C.UTF-8");
    }
    let mut child = c.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut out = child.stdout.take()?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = [0u8; 8192];
        // read to the end also when nobody listens any more: a closed pipe would kill a program that was left running
        loop {
            match std::io::Read::read(&mut out, &mut buf) {
                Ok(0) => break,
                Ok(n) => drop(tx.send(buf[..n].to_vec())),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
    });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                // All it wrote is in the pipe by now. A program it started and left running (a daemon, a wine server) may hold the
                // pipe open for hours: that end is not waited for.
                let end = Instant::now() + Duration::from_millis(500);
                let mut text = Vec::new();
                while let Ok(part) = rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
                    text.extend(part);
                }
                return String::from_utf8(text).ok().filter(|_| status.success());
            }
            Ok(None) if start.elapsed() < timeout => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

/// Starts a game or tool in its own session (survives Hex quitting), stdio detached. Returns the pid.
#[allow(unsafe_code, reason = "setsid in pre_exec")]
pub(crate) fn spawn_detached(exe: &Path, args: &[String], cwd: Option<&Path>) -> Result<u32> {
    use std::os::unix::process::CommandExt;
    let mut c = host_command(exe);
    c.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    if let Some(d) = cwd {
        c.current_dir(d);
    }
    // SAFETY: setsid is async-signal-safe and touches no Rust state between fork and exec.
    unsafe {
        c.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let mut child = c.spawn()?;
    let pid = child.id();
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(pid)
}

/// Sends a signal to each pid, never to pid 0/1 or ourselves. Returns how many were delivered.
#[allow(unsafe_code, reason = "libc syscalls")]
pub(crate) fn signal(pids: &[u32], sig: libc::c_int) -> usize {
    let me = std::process::id();
    pids.iter()
        .filter(|&&p| p > 1 && p != me && p <= i32::MAX as u32)
        // SAFETY: plain syscall with a positive pid; no memory is passed.
        .filter(|&&p| unsafe { libc::kill(p as libc::pid_t, sig) } == 0)
        .count()
}

pub(crate) fn free_bytes(path: &Path) -> Result<u64> {
    space(path).map(|s| s.1)
}

/// May this user make files in the folder? Also no on a file system that is mounted read-only.
#[allow(unsafe_code, reason = "libc syscalls")]
pub(crate) fn writable(dir: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(c) = std::ffi::CString::new(dir.as_os_str().as_bytes()) else { return false };
    // SAFETY: `c` is a valid C string for the whole call.
    unsafe { libc::access(c.as_ptr(), libc::W_OK | libc::X_OK) == 0 }
}

#[allow(unsafe_code, reason = "libc syscalls")]
fn volume(path: &Path) -> Result<libc::statvfs> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(path.as_os_str().as_bytes()).map_err(|_| PlatformError::Invalid("path with NUL".into()))?;
    // SAFETY: statvfs is plain data; all-zero is a valid initial value.
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: `c` is a valid C string and `st` a properly sized out-parameter.
    if unsafe { libc::statvfs(c.as_ptr(), &mut st) } != 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(st)
}

/// Is the volume of `path` mounted read-only (a disk image)?
pub(crate) fn read_only(path: &Path) -> bool {
    volume(path).is_ok_and(|v| v.f_flag & libc::ST_RDONLY != 0)
}

/// Total bytes, and those free for this user.
pub(crate) fn space(path: &Path) -> Result<(u64, u64)> {
    let st = volume(path)?;
    #[allow(clippy::unnecessary_cast)]
    Ok((st.f_blocks as u64 * st.f_frsize as u64, st.f_bavail as u64 * st.f_frsize as u64))
}

/// `en_DE.UTF-8@euro` -> `en-DE`; nothing for `C` and `POSIX`.
pub(crate) fn locale_tag(name: &str) -> String {
    match name.split(['.', '@']).next().unwrap_or_default() {
        "C" | "POSIX" => String::new(),
        l => l.replace('_', "-"),
    }
}

/// `ru` when the locale says Russian, else `en` (LC_ALL > LC_MESSAGES > LANG > LANGUAGE).
pub(crate) fn language_from_env(get: impl Fn(&str) -> Option<String>) -> &'static str {
    let v = ["LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE"].iter().find_map(|k| get(k).filter(|v| !v.is_empty() && v != "C" && v != "POSIX"));
    v.and_then(|v| hex_core::Lang::from_tag(&v)).unwrap_or_default().code()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_nobody_takes_is_an_error_and_a_slow_or_odd_opener_is_not() {
        let dir = std::env::temp_dir().join(format!("hex-openers-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let opener = |name: &str, body: &str| {
            use std::os::unix::fs::PermissionsExt;
            let p = dir.join(name);
            std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
            p.to_string_lossy().into_owned()
        };
        // time enough for a busy PC to start a program
        let long = Duration::from_secs(60);
        let e = open_link_in(&[&opener("none", "exit 3")], "heroic://x", &[3, 4], long).unwrap_err().to_string();
        assert!(e.contains("launcher") && e.contains("not installed") && e.contains("heroic"), "the page knows these words (actions.js): {e}");
        assert!(open_link_in(&[&opener("odd", "exit 77")], "heroic://x", &[3, 4], long).is_ok());
        assert!(open_link(&[&opener("slow", "sleep 2; exit 3")], "heroic://x", &[3, 4]).is_ok());
        assert!(
            open_link_in(&[&opener("browser", "sleep 2; exit 3")], "https://example.org", &[3, 4], long).is_ok(),
            "pages are opened from the main thread too"
        );
        assert!(open_link(&["/nowhere/opener"], "heroic://x", &[1]).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn locale_names() {
        assert_eq!(locale_tag("en_DE.UTF-8@euro"), "en-DE");
        assert_eq!(locale_tag("en_US@rg=dezzzz"), "en-US");
        assert_eq!(locale_tag("C.UTF-8"), "");
        assert_eq!(locale_tag(""), "");
    }

    #[test]
    fn locale_order() {
        let env = |pairs: &'static [(&'static str, &'static str)]| move |k: &str| pairs.iter().find(|p| p.0 == k).map(|p| p.1.to_string());
        assert_eq!(language_from_env(env(&[("LANG", "ru_RU.UTF-8")])), "ru");
        assert_eq!(language_from_env(env(&[("LC_ALL", "en_US.UTF-8"), ("LANG", "ru_RU.UTF-8")])), "en");
        assert_eq!(language_from_env(env(&[("LC_ALL", "C"), ("LANG", "ru_RU.UTF-8")])), "ru");
        assert_eq!(language_from_env(env(&[])), "en");
    }

    #[test]
    fn capture_and_signals_are_safe() {
        assert_eq!(run_capture("sh", &["-c", "echo hi"], Duration::from_secs(5)).as_deref(), Some("hi\n"));
        assert_eq!(run_capture("sh", &["-c", "head -c 300000 /dev/zero | tr '\\0' x"], Duration::from_secs(5)).map(|t| t.len()), Some(300_000));
        // a program left running keeps the output open
        let start = Instant::now();
        assert_eq!(run_capture("sh", &["-c", "sleep 20 & echo hi"], Duration::from_secs(5)).as_deref(), Some("hi\n"));
        assert!(start.elapsed() < Duration::from_secs(5));
        assert_eq!(run_capture("sh", &["-c", "exit 3"], Duration::from_secs(5)), None);
        assert_eq!(run_capture("sh", &["-c", "sleep 5"], Duration::from_millis(200)), None);
        assert_eq!(run_capture("definitely-not-a-program-hex", &[], Duration::from_secs(1)), None);
        assert_eq!(signal(&[0, 1, std::process::id()], libc::SIGTERM), 0);
        assert!(free_bytes(Path::new("/")).unwrap() > 0);
    }

    #[test]
    fn data_reaches_a_program_and_a_deaf_one_does_not_hold_us() {
        let big = vec![b'x'; 300_000];
        assert!(feed("sh", &["-c", "test $(wc -c) -eq 300000"], &big, Duration::from_secs(5)).is_ok());
        assert!(feed("sh", &["-c", "exit 1"], b"", Duration::from_secs(5)).is_err());
        assert!(feed("sleep", &["20"], &big, Duration::from_millis(200)).is_err());
    }

    #[test]
    fn spawned_child_can_be_terminated() {
        let pid = spawn_detached(Path::new("/bin/sleep"), &["30".into()], None).unwrap();
        assert_eq!(signal(&[pid], libc::SIGKILL), 1);
    }
}
