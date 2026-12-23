//! Where the capture programs keep their files on this PC. Registry values are only read.

use super::scan::{Kind, Root};
use std::path::{Path, PathBuf};

/// The capture folders that exist here. `HEX_MEDIA_HOME=<dir>` (test builds only) stands in for the user's profile. An off-screen
/// test run without it finds nothing: tests never look at real pictures.
pub fn known(steam: impl Fn() -> Option<PathBuf>) -> Vec<Root> {
    let (videos, captures, nvidia, steam) = match crate::devenv::var("HEX_MEDIA_HOME").map(PathBuf::from) {
        Some(home) => (Some(home.join("Videos")), None, None, Some(home.join("Steam"))),
        None if crate::devenv::is_set("HEX_WINDOW") => return Vec::new(),
        None => {
            let (v, c, n) = os();
            (v, c, n, steam())
        }
    };
    // Game Bar, AMD and NVIDIA record on Windows only: ~/Movies holds the user's own films
    let v = videos.as_deref().filter(|_| !cfg!(target_os = "macos"));
    let all = [
        (Kind::Steam, steam.map(|s| s.join("userdata"))),
        (Kind::Gamebar, captures.or_else(|| v.map(|v| v.join("Captures")))),
        (Kind::Amd, v.map(|v| v.join("Radeon ReLive"))),
        (Kind::Nvidia, nvidia.or_else(|| v.map(Path::to_path_buf))),
    ];
    all.into_iter().filter_map(|(kind, p)| Some(Root { kind, path: local_dir(&p?)? })).collect()
}

/// The user's videos folder, and the Game Bar and NVIDIA folders when they were moved.
type Found = (Option<PathBuf>, Option<PathBuf>, Option<PathBuf>);

/// The real path of an existing local folder, without the `\\?\` prefix. None for network places.
pub fn local_dir(p: &Path) -> Option<PathBuf> {
    if hex_store::is_unc(p) {
        return None;
    }
    let real = std::fs::canonicalize(p).ok()?;
    if hex_store::is_unc(&real) || !real.is_dir() {
        return None;
    }
    Some(plain(&real))
}

/// `\\?\C:\x` as `C:\x` (Explorer and the shell calls want it that way).
pub fn plain(p: &Path) -> PathBuf {
    match p.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        Some(s) if !s.to_ascii_uppercase().starts_with("UNC\\") => PathBuf::from(s),
        _ => p.to_path_buf(),
    }
}

#[cfg(windows)]
fn os() -> Found {
    use winreg::{enums::*, RegKey};
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let folders = hkcu.open_subkey_with_flags(r"Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders", KEY_READ).ok();
    let get = |name: &str| folders.as_ref()?.get_value::<String, _>(name).ok().and_then(|v| expand(&v));
    let nvidia = hkcu
        .open_subkey_with_flags(r"Software\NVIDIA Corporation\Global\ShadowPlay\NVSPCAPS", KEY_READ)
        .and_then(|k| k.get_raw_value("DefaultPathW"))
        .ok()
        .and_then(|v| utf16_path(&v.bytes));
    let videos = get("My Video").or_else(|| std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join("Videos")));
    // FOLDERID_AppCaptures: written when the user moved the Game Bar folder
    (videos, get("{EDC0FE71-98D8-4F4A-B920-C8DC133CB165}"), nvidia)
}

#[cfg(windows)]
fn utf16_path(bytes: &[u8]) -> Option<PathBuf> {
    let w: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
    let p = PathBuf::from(String::from_utf16(&w).ok()?);
    p.is_absolute().then_some(p)
}

/// `%NAME%` parts of a REG_EXPAND_SZ value.
#[cfg(windows)]
fn expand(v: &str) -> Option<PathBuf> {
    let mut out = String::new();
    for (i, part) in v.split('%').enumerate() {
        if i % 2 == 1 {
            out.push_str(&std::env::var(part).ok()?);
        } else {
            out.push_str(part);
        }
    }
    let p = PathBuf::from(out);
    p.is_absolute().then_some(p)
}

#[cfg(not(windows))]
fn os() -> Found {
    let videos = if cfg!(target_os = "macos") { "Movies" } else { "Videos" };
    (std::env::var_os("HOME").map(|h| PathBuf::from(h).join(videos)), None, None)
}
