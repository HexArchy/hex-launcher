//! What detection may look at: environment, files, the Windows registry. A trait so every rule is tested with a fake PC on any OS.

use crate::reg::{self, Hive, Uninstall};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Windows,
    Linux,
    MacOs,
}

impl Os {
    pub fn current() -> Os {
        if cfg!(windows) {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::MacOs
        } else {
            Os::Linux
        }
    }
}

pub trait Probe {
    fn os(&self) -> Os;
    /// An environment variable (`LOCALAPPDATA`, `APPDATA`, `ProgramFiles`, `ProgramFiles(x86)`, `ProgramData`, `HOME` / `USERPROFILE`, `JAVA_HOME`, `PATH`).
    fn var(&self, name: &str) -> Option<PathBuf>;
    fn is_file(&self, p: &Path) -> bool;
    fn is_dir(&self, p: &Path) -> bool;
    /// Names of the entries of a folder (empty when it is missing).
    fn list(&self, dir: &Path) -> Vec<String>;
    fn read_text(&self, p: &Path) -> Option<String>;
    /// `...\CurrentVersion\Uninstall` entries (Windows only).
    fn uninstalls(&self) -> Vec<Uninstall>;
    /// Program registered for links of this scheme (Windows only).
    fn handler(&self, scheme: &str) -> Option<PathBuf>;
    /// Full names of the installed Microsoft Store packages (Windows only), `Microsoft.4297127D64EC6_1.0_x64__8wekyb3d8bbwe`.
    fn appx_packages(&self) -> Vec<String>;
}

/// The real PC. Read-only.
#[derive(Debug, Default, Clone, Copy)]
pub struct RealProbe;

impl Probe for RealProbe {
    fn os(&self) -> Os {
        Os::current()
    }
    fn var(&self, name: &str) -> Option<PathBuf> {
        let v = std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
        match name {
            "HOME" if cfg!(windows) => std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()).map(PathBuf::from),
            "ProgramFiles" | "ProgramFiles(x86)" if v.is_none() && cfg!(windows) => {
                Some(PathBuf::from(if name == "ProgramFiles" { r"C:\Program Files" } else { r"C:\Program Files (x86)" }))
            }
            _ => v,
        }
    }
    fn is_file(&self, p: &Path) -> bool {
        p.is_file()
    }
    fn is_dir(&self, p: &Path) -> bool {
        p.is_dir()
    }
    fn list(&self, dir: &Path) -> Vec<String> {
        std::fs::read_dir(dir).map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default()
    }
    fn read_text(&self, p: &Path) -> Option<String> {
        // a .desktop file is a few KB; anything bigger is not one
        if std::fs::metadata(p).ok()?.len() > 256 * 1024 {
            return None;
        }
        std::fs::read_to_string(p).ok()
    }
    fn uninstalls(&self) -> Vec<Uninstall> {
        reg::uninstall_entries()
    }
    fn handler(&self, scheme: &str) -> Option<PathBuf> {
        reg::protocol_command(scheme).and_then(|c| crate::util::exe_from_command(&c))
    }
    fn appx_packages(&self) -> Vec<String> {
        reg::subkeys(Hive::Cu, r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages")
    }
}
