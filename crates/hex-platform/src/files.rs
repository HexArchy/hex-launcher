//! Facts about files that every OS tells in its own way. Free functions, not a trait: they are asked for thousands of files, need no
//! state and have an honest neutral answer where the OS has no such thing.

use crate::platform::Os;
use std::fs::Metadata;
use std::path::{Path, PathBuf};
use unicode_normalization::UnicodeNormalization;

/// The content of the file is in the cloud only (OneDrive Files On-Demand, iCloud Drive "dataless" files): opening it downloads it,
/// and without a network it waits or fails. Linux clients have no such files.
#[cfg(windows)]
pub fn is_offline(m: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const OFFLINE: u32 = 0x1000;
    const RECALL_ON_OPEN: u32 = 0x4_0000;
    const RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;
    m.file_attributes() & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0
}
#[cfg(target_os = "macos")]
pub fn is_offline(m: &Metadata) -> bool {
    use std::os::macos::fs::MetadataExt;
    const SF_DATALESS: u32 = 0x4000_0000;
    m.st_flags() & SF_DATALESS != 0
}
#[cfg(not(any(windows, target_os = "macos")))]
pub fn is_offline(_: &Metadata) -> bool {
    false
}

/// For a file with several names (hard links): what all of them have in common, so it is counted once. `None`: it has one name, or
/// the OS does not say so without opening the file (Windows).
#[cfg(unix)]
pub fn link_id(m: &Metadata) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    (m.nlink() > 1).then(|| (m.dev(), m.ino()))
}
#[cfg(not(unix))]
pub fn link_id(_: &Metadata) -> Option<(u64, u64)> {
    None
}

/// Another program has the file open and does not share it.
pub fn is_busy(e: &std::io::Error) -> bool {
    // ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION
    cfg!(windows) && matches!(e.raw_os_error(), Some(32 | 33)) || e.kind() == std::io::ErrorKind::ResourceBusy
}

/// `\\?\C:\x` as `C:\x`: what `canonicalize` gives on Windows, the way the shell and other programs want it. Shares stay as they are.
pub fn plain(p: &Path) -> PathBuf {
    match p.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        Some(s) if s.as_bytes().get(1) == Some(&b':') => PathBuf::from(s),
        _ => p.to_path_buf(),
    }
}

/// Do two spellings that differ in upper and lower case name the same file? The usual disk of the OS decides.
pub fn ignores_case(os: Os) -> bool {
    os != Os::Linux
}

/// One spelling for a text that people see as the same: macOS programs often write `й` as two characters.
pub fn nfc(s: &str) -> String {
    if s.is_ascii() {
        s.to_string()
    } else {
        s.nfc().collect()
    }
}

/// Is `name` a file or folder name that can exist on `os` and means just itself: no separators, streams, device names, trailing dots?
pub fn safe_name(os: Os, name: &str) -> bool {
    if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\0']) {
        return false;
    }
    if os != Os::Windows {
        return true;
    }
    let stem = name.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.as_bytes()[3].is_ascii_digit());
    !device && !name.ends_with(['.', ' ']) && !name.contains(|c: char| c.is_control() || r#"\:<>"|?*"#.contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_per_system() {
        for n in ["a", "Игра 1", "con1", "x.sav"] {
            assert!(safe_name(Os::Windows, n) && safe_name(Os::Linux, n), "{n}");
        }
        for n in ["NUL.txt", "com1", "a:b", "x.", "a\\b", "x\u{1}"] {
            assert!(!safe_name(Os::Windows, n) && safe_name(Os::Macos, n), "{n:?}");
        }
        for os in [Os::Windows, Os::Linux, Os::Macos] {
            assert!(["", ".", "..", "a/b", "a\0"].iter().all(|n| !safe_name(os, n)));
        }
    }

    #[test]
    fn plain_paths_and_text() {
        assert_eq!(plain(Path::new(r"\\?\C:\x")), Path::new(r"C:\x"));
        assert_eq!(plain(Path::new(r"\\?\UNC\srv\s")), Path::new(r"\\?\UNC\srv\s"));
        assert_eq!(nfc("И\u{306}ога"), "Йога");
        let f = std::env::temp_dir().join(format!("hexplat-files-{}", std::process::id()));
        std::fs::write(&f, b"x").unwrap();
        let m = std::fs::metadata(&f).unwrap();
        assert!(!is_offline(&m) && link_id(&m).is_none());
        let _ = std::fs::remove_file(&f);
    }
}
