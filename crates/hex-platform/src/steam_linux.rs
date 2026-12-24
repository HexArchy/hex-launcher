//! The Steam client on Linux: a package, a Flatpak or a Snap. It is found in the process list (a sandbox writes the pid it has
//! inside into `registry.vdf`), the running game by the `reaper` Steam wraps around it.

use crate::error::{PlatformError, Result};
use crate::linux::{steam_client, steam_running_app};
use crate::steam::{vdf_file, SteamClient};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

pub struct LinuxSteam;

fn real(root: &Path) -> PathBuf {
    std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf())
}

fn run(root: &Path, arg: Option<&str>) -> Result<()> {
    let cmd = crate::stores::steam_command(root);
    let args: Vec<String> = cmd[1..].iter().map(|a| a.to_string_lossy().into_owned()).chain(arg.map(String::from)).collect();
    crate::unix::spawn_detached(Path::new(&cmd[0]), &args, Some(root)).map(|_| ())
}

impl SteamClient for LinuxSteam {
    fn pid(&self, root: &Path) -> Option<u32> {
        steam_client(&real(root)).map(|(pid, _)| pid)
    }
    fn started_silent(&self, root: &Path) -> bool {
        steam_client(&real(root)).is_some_and(|(_, args)| args.iter().any(|a| a == "-silent"))
    }
    /// Asked several times a second while a game starts, so an answer is kept for a second.
    fn running_app(&self) -> Option<u32> {
        static LAST: Mutex<Option<(Instant, Option<u32>)>> = Mutex::new(None);
        let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, id)) = last.filter(|(at, _)| at.elapsed() < Duration::from_secs(1)) {
            return id;
        }
        let id = steam_running_app();
        *last = Some((Instant::now(), id));
        id
    }
    fn is_our_host(&self) -> bool {
        crate::host::steam_is_our_host()
    }
    fn shutdown(&self, root: &Path) -> Result<()> {
        if self.is_our_host() {
            return Err(PlatformError::Other("Steam runs this session".into()));
        }
        // the command would start a client only to close it
        if !self.running(root) {
            return Ok(());
        }
        run(&real(root), Some("-shutdown"))
    }
    fn start(&self, root: &Path, silent: bool) -> Result<()> {
        run(&real(root), silent.then_some("-silent"))
    }
    fn compat_folders(&self, root: &Path) -> Option<Vec<PathBuf>> {
        const TOOLS: &str = "compatibilitytools.d";
        Some([root, Path::new("/usr/share/steam"), Path::new("/usr/local/share/steam")].map(|d| d.join(TOOLS)).into())
    }
    fn active_user(&self, root: &Path) -> u32 {
        vdf_file::read(root).active_user
    }
    fn auto_login(&self, root: &Path) -> Option<String> {
        vdf_file::read(root).auto_login_user
    }
    fn set_auto_login(&self, root: &Path, account: &str) -> Result<()> {
        vdf_file::write_login(root, account)
    }
}
