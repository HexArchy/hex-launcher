//! The Steam client on a Mac: found in the process list, its account in its log, the running game by its folder ([`crate::steam::traces`]).

use crate::caps::ProcessLauncher;
use crate::error::{PlatformError, Result};
use crate::macos::OpenLauncher;
use crate::steam::{traces, vdf_file, SteamClient};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

pub struct MacSteam;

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
        match self.pid(root) {
            None => Ok(()),
            Some(p) => match OpenLauncher.close_gracefully(&[p]) {
                Ok(1) => Ok(()),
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
