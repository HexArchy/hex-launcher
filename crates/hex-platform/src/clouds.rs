//! Folders another program keeps in the cloud, files whose content is not on this disk, and the computer's name (library sync
//! and the gallery need them). One answer per OS, asked without `cfg` in the callers.

use crate::platform::Os;
use std::path::{Path, PathBuf};

/// Where cloud programs keep their folder, the usual one of the OS first. Only names: the caller checks what exists.
/// `cloud_storage`: what lies in `~/Library/CloudStorage`, where current macOS versions put OneDrive, Dropbox and Google Drive.
pub fn cloud_folders(os: Os, home: &Path, env: &dyn Fn(&str) -> Option<PathBuf>, cloud_storage: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = match os {
        Os::Macos => vec![home.join("Library/Mobile Documents/com~apple~CloudDocs")],
        Os::Windows => ["OneDriveConsumer", "OneDrive", "OneDriveCommercial"].iter().filter_map(|k| env(k)).collect(),
        Os::Linux => Vec::new(),
    };
    out.extend(cloud_storage.into_iter().filter(|p| p.file_name().is_some_and(|n| !n.to_string_lossy().starts_with('.'))));
    // Syncthing makes "Sync"
    out.extend(["OneDrive", "Dropbox", "Google Drive", "Nextcloud", "Syncthing", "Sync"].iter().map(|n| home.join(n)));
    let mut seen = std::collections::HashSet::new();
    out.retain(|p| p.is_absolute() && seen.insert(p.clone()));
    out
}

/// The cloud folders that exist here.
pub fn local_cloud_folders(home: &Path) -> Vec<PathBuf> {
    let storage = if Os::current() == Os::Macos {
        std::fs::read_dir(home.join("Library/CloudStorage")).into_iter().flatten().flatten().map(|e| e.path()).collect()
    } else {
        Vec::new()
    };
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    cloud_folders(Os::current(), home, &env, storage).into_iter().filter(|p| p.is_dir()).collect()
}

/// The content of the file is in the cloud only: opening it would download it.
#[cfg(windows)]
pub fn is_offline(m: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const OFFLINE: u32 = 0x1000;
    const RECALL_ON_OPEN: u32 = 0x4_0000;
    const RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;
    m.file_attributes() & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0
}
#[cfg(target_os = "macos")]
pub fn is_offline(m: &std::fs::Metadata) -> bool {
    use std::os::macos::fs::MetadataExt;
    const SF_DATALESS: u32 = 0x4000_0000;
    m.st_flags() & SF_DATALESS != 0
}
#[cfg(not(any(windows, target_os = "macos")))]
pub fn is_offline(_: &std::fs::Metadata) -> bool {
    false
}

/// The name the user knows this computer by.
pub fn computer_name() -> String {
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    NAME.get_or_init(|| {
        let found = match Os::current() {
            // the host name of a Mac changes with the network; this one is set in System Settings
            Os::Macos => std::process::Command::new("/usr/sbin/scutil")
                .args(["--get", "ComputerName"])
                .output()
                .ok()
                .map(|o| String::from_utf8_lossy(&o.stdout).into_owned()),
            _ => ["COMPUTERNAME", "HOSTNAME"]
                .iter()
                .find_map(|k| std::env::var(k).ok().filter(|s| !s.trim().is_empty()))
                .or_else(|| std::fs::read_to_string("/etc/hostname").ok()),
        };
        let found = found.unwrap_or_default();
        match found.trim() {
            "" => if Os::current() == Os::Macos { "Mac" } else { "PC" }.into(),
            s => s.to_string(),
        }
    })
    .clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_usual_cloud_of_the_system_comes_first() {
        let home = if cfg!(windows) { Path::new(r"C:\Users\me") } else { Path::new("/home/me") };
        let none = |_: &str| None;
        let mac = cloud_folders(Os::Macos, home, &none, vec![home.join("Library/CloudStorage/OneDrive-Personal"), home.join("Library/CloudStorage/.x")]);
        assert_eq!(mac[0], home.join("Library/Mobile Documents/com~apple~CloudDocs"));
        assert_eq!(mac[1], home.join("Library/CloudStorage/OneDrive-Personal"));
        assert!(mac.iter().all(|p| !p.ends_with(".x")));
        let win = cloud_folders(Os::Windows, home, &|k| (k == "OneDrive").then(|| home.join("OneDrive")), vec![]);
        assert_eq!(win.iter().filter(|p| p.ends_with("OneDrive")).count(), 1);
        assert_eq!(cloud_folders(Os::Linux, home, &none, vec![])[0], home.join("OneDrive"));
        assert!(!computer_name().is_empty());
    }
}
