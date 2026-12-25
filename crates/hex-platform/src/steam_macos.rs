//! The Steam client on a Mac: found in the process list, its account in its log, the running game by its folder ([`crate::steam::traces`]).

use crate::caps::{ProcInfo, ProcessLauncher};
use crate::error::{PlatformError, Result};
use crate::macos::OpenLauncher;
use crate::steam::{traces, vdf_file, SteamClient};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

pub struct MacSteam;

/// How long Steam may stay after its last word, and how long somebody looks for that word.
const LAST_BREATH: Duration = Duration::from_secs(5);
const LEAVES_BY: Duration = Duration::from_secs(85);

/// Steam on a Mac can hang in its own `exit()`: seen in December 2026, in a handler of its `chromehtml.dylib`, for as long as one waited
/// and deaf to SIGTERM. By then it has written everything, closed its web processes and noted "Shutdown" in `bootstrap_log.txt`, but it
/// still counts as running, and `open` would only bring that shell forward instead of starting Steam. `log`: what the file got since
/// Steam was asked to quit.
fn is_a_shell(log: &str, running: &[ProcInfo]) -> bool {
    let over = log.lines().rfind(|l| !l.trim().is_empty()).is_some_and(|l| l.trim_end().ends_with("] Shutdown"));
    over && !running.iter().any(|p| p.name == "Steam Helper" && p.image.as_deref().is_some_and(|i| i.to_string_lossy().contains("/Steam.AppBundle/")))
}

fn log_from(path: &Path, offset: u64) -> String {
    let read = || -> std::io::Result<String> {
        let mut f = std::fs::File::open(path)?;
        // Steam began a new file
        let from = if f.metadata()?.len() < offset { 0 } else { offset };
        f.seek(SeekFrom::Start(from))?;
        let mut b = Vec::new();
        f.take(1 << 20).read_to_end(&mut b)?;
        Ok(String::from_utf8_lossy(&b).into_owned())
    };
    read().unwrap_or_default()
}

/// Ends what is left of a Steam that was asked to quit and has said that it did ([`is_a_shell`]). One that still works, asks something
/// or takes its time is left alone.
fn see_it_out(pid: u32, log: &Path, offset: u64) {
    let (begin, mut shell_since) = (Instant::now(), None);
    while begin.elapsed() < LEAVES_BY {
        std::thread::sleep(Duration::from_secs(1));
        let all = OpenLauncher.processes().unwrap_or_default();
        if !all.iter().any(|p| p.pid == pid && p.name == "steam_osx") {
            return;
        }
        if !is_a_shell(&log_from(log, offset), &all) {
            shell_since = None;
        } else if shell_since.get_or_insert_with(Instant::now).elapsed() >= LAST_BREATH {
            let _ = OpenLauncher.terminate(&[pid]);
            return;
        }
    }
}

impl SteamClient for MacSteam {
    /// `registry.vdf` keeps the pid of a client that is long gone, so the processes are asked.
    fn pid(&self, _: &Path) -> Option<u32> {
        OpenLauncher.processes().unwrap_or_default().iter().find(|p| p.name == "steam_osx").map(|p| p.pid)
    }
    fn started_silent(&self, root: &Path) -> bool {
        let Some(pid) = self.pid(root) else { return false };
        let out = Command::new("ps").args(["-o", "command=", "-p", &pid.to_string()]).output();
        out.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("-silent"))
    }
    /// Asked several times a second while a game starts, so an answer is kept for a second.
    fn running_app(&self) -> Option<u32> {
        static LAST: Mutex<Option<(Instant, Option<u32>)>> = Mutex::new(None);
        let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((at, id)) = *last {
            if at.elapsed() < Duration::from_secs(1) {
                return id;
            }
        }
        let all = OpenLauncher.processes().unwrap_or_default();
        let id = all.iter().filter_map(|p| traces::game_folder(p.image.as_deref()?)).find_map(|(lib, dir)| traces::app_of_folder(&lib, &dir));
        *last = Some((Instant::now(), id));
        id
    }
    /// `open -a Steam` with arguments only brings a running client forward, so quitting goes the way of Cmd+Q.
    fn shutdown(&self, root: &Path) -> Result<()> {
        let log = root.join("logs").join("bootstrap_log.txt");
        let offset = std::fs::metadata(&log).map_or(0, |m| m.len());
        match self.pid(root) {
            None => Ok(()),
            Some(p) => match OpenLauncher.close_gracefully(&[p]) {
                Ok(1) => {
                    std::thread::spawn(move || see_it_out(p, &log, offset));
                    Ok(())
                }
                _ => Err(PlatformError::Other("Steam did not take the quit request".into())),
            },
        }
    }
    /// In the background, without taking the focus. CrossOver makes launchers named Steam as well, so not by name.
    fn start(&self, _: &Path, silent: bool) -> Result<()> {
        let mut args: Vec<String> = vec!["-g".into()];
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        match [PathBuf::from("/Applications/Steam.app"), home.join("Applications/Steam.app")].into_iter().find(|p| p.is_dir()) {
            Some(p) => args.extend(["-a".into(), p.to_string_lossy().into_owned()]),
            None => args.extend(["-b".into(), "com.valvesoftware.steam".into()]),
        }
        if silent {
            args.extend(["-j", "--args", "-silent"].map(String::from));
        }
        let ok = Command::new("/usr/bin/open").args(args).status()?.success();
        ok.then_some(()).ok_or_else(|| PlatformError::Other("Steam could not be started".into()))
    }
    fn active_user(&self, root: &Path) -> u32 {
        let tail = || -> std::io::Result<String> {
            let mut f = std::fs::File::open(root.join("logs").join("connection_log.txt"))?;
            let len = f.metadata()?.len();
            f.seek(SeekFrom::Start(len.saturating_sub(128 << 10)))?;
            let mut b = Vec::new();
            f.read_to_end(&mut b)?;
            Ok(String::from_utf8_lossy(&b).into_owned())
        };
        tail().map(|t| traces::signed_in(&t)).unwrap_or(0)
    }
    fn auto_login(&self, root: &Path) -> Option<String> {
        vdf_file::read(root).auto_login_user
    }
    fn set_auto_login(&self, root: &Path, account: &str) -> Result<()> {
        vdf_file::write_login(root, account)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_steam_that_said_it_is_done_is_a_shell() {
        let run = |name: &str, image: &str| ProcInfo { pid: 7, name: name.into(), image: Some(image.into()) };
        let steam = run("steam_osx", "/Users/x/Library/Application Support/Steam/Steam.AppBundle/Steam/Contents/MacOS/steam_osx");
        let web = run(
            "Steam Helper",
            "/Users/x/Library/Application Support/Steam/Steam.AppBundle/Steam/Contents/Frameworks/Steam Helper.app/Contents/MacOS/Steam Helper",
        );
        let done = "[2026-12-25 18:57:46] Nothing to do\n[2026-12-25 18:58:45] Shutdown\n\n";
        assert!(is_a_shell(done, std::slice::from_ref(&steam)));
        assert!(!is_a_shell(done, &[steam.clone(), web]), "its pages are still open");
        assert!(!is_a_shell("", std::slice::from_ref(&steam)), "it has said nothing since it was asked");
        assert!(!is_a_shell("[x] Shutdown\n[y] Startup - updater built Dec 10 2026\n", &[steam]), "it began anew");
    }

    #[test]
    fn only_what_is_new_in_the_log_counts() {
        let f = std::env::temp_dir().join(format!("hex-steam-boot-{}", std::process::id()));
        std::fs::write(&f, "old\nnew\n").unwrap();
        assert_eq!((log_from(&f, 4).as_str(), log_from(&f, 99).as_str()), ("new\n", "old\nnew\n"));
        std::fs::remove_file(&f).unwrap();
        assert_eq!(log_from(&f, 0), "");
    }
}
