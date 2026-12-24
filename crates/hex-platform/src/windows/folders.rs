//! Known folders and cloud folders from the user's own registry keys. Only read.

use crate::clouds::{self, CloudFolder, CloudFolders, Sources};
use crate::drives::{DriveInfo, DriveKind};
use crate::folders::{self, CaptureFolders, KnownFolders, UserFolders};
use crate::platform::Os;
use crate::reg::{self, Hive};
use std::path::PathBuf;
use winreg::{enums::*, RegKey};

const SHELL: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders";

fn text_env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

fn env(name: &str) -> Option<PathBuf> {
    // `C:` alone means "where the program is on C:"
    if name == "SystemDrive" {
        return text_env(name).map(|d| PathBuf::from(format!("{d}\\")));
    }
    folders::process_env(name)
}

fn shell(value: &str) -> Option<PathBuf> {
    folders::expand_percent(&reg::string(Hive::Cu, SHELL, value)?, &text_env)
}

pub struct WinFolders;

impl UserFolders for WinFolders {
    fn known(&self) -> KnownFolders {
        folders::windows(&env, &shell)
    }

    fn captures(&self) -> CaptureFolders {
        let nvidia = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(r"Software\NVIDIA Corporation\Global\ShadowPlay\NVSPCAPS", KEY_READ)
            .and_then(|k| k.get_raw_value("DefaultPathW"))
            .ok()
            .and_then(|v| utf16_path(&v.bytes));
        // FOLDERID_AppCaptures: written when the user moved the Game Bar folder
        let gamebar = shell("{EDC0FE71-98D8-4F4A-B920-C8DC133CB165}");
        // FOLDERID_Screenshots
        let shots = shell("{B7BEDE81-DF94-4682-A7D8-57A52620B86F}");
        let drive = env("SystemDrive").unwrap_or_else(|| PathBuf::from("C:\\"));
        CaptureFolders { gamebar, nvidia, ..folders::windows_captures(&self.known(), &drive, shots) }
    }
}

fn utf16_path(bytes: &[u8]) -> Option<PathBuf> {
    let w: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
    let p = PathBuf::from(String::from_utf16(&w).ok()?);
    p.is_absolute().then_some(p)
}

pub struct WinClouds;

impl CloudFolders for WinClouds {
    fn system_cloud(&self) -> Option<&'static str> {
        Some("OneDrive")
    }
    fn find(&self) -> Vec<CloudFolder> {
        clouds::find(Os::Windows, &sources())
    }
}

fn sources() -> Sources {
    let known = WinFolders.known();
    Sources { onedrive: onedrive(), google: google(&known), folders: known, ..Default::default() }
}

/// Every signed-in account has a key with its folder; the environment is only right for programs started after the sign-in.
fn onedrive() -> Vec<(PathBuf, Option<String>)> {
    const KEY: &str = r"Software\Microsoft\OneDrive\Accounts";
    let mut names = reg::subkeys(Hive::Cu, KEY);
    names.sort_by_key(|n| (n != "Personal", n.clone()));
    let mut out: Vec<(PathBuf, Option<String>)> = names
        .iter()
        .filter_map(|n| {
            let key = format!(r"{KEY}\{n}");
            let org = (n != "Personal").then(|| reg::string(Hive::Cu, &key, "DisplayName")).flatten();
            Some((PathBuf::from(reg::string(Hive::Cu, &key, "UserFolder")?), org))
        })
        .collect();
    if out.is_empty() {
        out.extend(["OneDriveConsumer", "OneDrive", "OneDriveCommercial"].iter().filter_map(|k| Some((env(k)?, None))));
    }
    out
}

/// Google Drive writes its letter as JSON; without it, the drive that calls itself "Google Drive".
fn google(known: &KnownFolders) -> Vec<PathBuf> {
    const KEY: &str = r"Software\Google\DriveFS";
    if !known.local.as_ref().is_some_and(|l| l.join("Google").join("DriveFS").is_dir()) {
        return Vec::new();
    }
    let mut out = reg::string(Hive::Cu, KEY, "PerAccountPreferences").map(|t| clouds::google_mounts(&t)).unwrap_or_default();
    if out.is_empty() {
        let ours = |d: &DriveInfo| d.ready && d.kind != DriveKind::Network && d.label.starts_with("Google Drive");
        out.extend(crate::drives::win::list().unwrap_or_default().into_iter().filter(ours).filter_map(|d| d.mounts.into_iter().next()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads this computer's own settings: only the shape can be checked.
    #[test]
    fn answers_with_full_paths() {
        let k = WinFolders.known();
        assert!(k.home.is_some() && k.config.is_some() && k.shared().iter().all(|p| p.is_absolute() || p.to_string_lossy().starts_with(r"\\")));
        let _ = WinFolders.captures();
        assert!(WinClouds.find().iter().all(|c| c.path.is_absolute() && !c.name.is_empty()));
        assert_eq!(utf16_path(&"D:\\Clips\0x".encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>()), Some("D:\\Clips".into()));
    }
}
