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

/// Replaces the content of a small file, or makes it. Written beside its place, flushed and moved there, so a power cut or a full disk
/// leaves the old content or the new, never half of it or an empty file. A scanner that holds the old file for a moment is waited for.
/// The folder has to be there; the new file gets the permissions of the old one.
pub fn replace(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    replace_with(path, bytes, &std::thread::sleep)
}

/// `pause`: waits between two tries.
fn replace_with(path: &Path, bytes: &[u8], pause: &dyn Fn(std::time::Duration)) -> std::io::Result<()> {
    use std::io::Write;
    // the name beside is always the same: two at once would write into each other's file
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".hex-tmp");
    let tmp = PathBuf::from(tmp);
    // never through a link that somebody left under this name
    let _ = std::fs::remove_file(&tmp);
    let write = || {
        let mut f = std::fs::File::create_new(&tmp)?;
        if let Some(p) = std::fs::metadata(path).ok().map(|m| m.permissions()).filter(|p| !p.readonly()) {
            f.set_permissions(p)?;
        }
        f.write_all(bytes)?;
        f.sync_all()
    };
    let mut tries = 0;
    let done = write().and_then(|()| loop {
        match std::fs::rename(&tmp, path) {
            Err(_) if tries < 4 => tries += 1,
            r => return r,
        }
        pause(std::time::Duration::from_millis(25 * tries));
    });
    done.inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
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
    fn a_file_is_replaced_whole_or_not_at_all() {
        let d = std::env::temp_dir().join(format!("hexplat-replace-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("folder")).unwrap();
        let f = d.join("a.vdf");
        replace(&f, b"one").unwrap();
        replace(&f, b"2").unwrap();
        assert_eq!(std::fs::read(&f).unwrap(), b"2");
        assert!(replace(&d.join("folder"), b"x").is_err() && replace(&d.join("no/a"), b"x").is_err());
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 2, "nothing half-written stays");
        std::thread::scope(|s| {
            for c in *b"xy" {
                let f = &f;
                s.spawn(move || (0..20).for_each(|_| replace(f, &[c; 3000]).unwrap()));
            }
        });
        let b = std::fs::read(&f).unwrap();
        assert!(b.len() == 3000 && b.iter().all(|c| *c == b[0]), "two at once");
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let hold = std::cell::RefCell::new(Some(std::fs::File::options().read(true).share_mode(1).open(&f).unwrap()));
            // the scanner is done during the second pause
            let pauses = std::cell::Cell::new(0);
            let pause = |_| {
                pauses.set(pauses.get() + 1);
                if pauses.get() == 2 {
                    hold.borrow_mut().take();
                }
            };
            replace_with(&f, b"three", &pause).unwrap();
            assert_eq!((std::fs::read(&f).unwrap().as_slice(), pauses.get()), (b"three".as_slice(), 2));
        }
        let _ = std::fs::remove_dir_all(&d);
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
