//! Windows' own programs by absolute path (audit L2). The implementation lives in `hex_platform::windows::sysdir`; off Windows
//! these return the same-shaped fallbacks so call sites stay compilable (they are only reached behind `cfg(windows)` features).

use std::path::PathBuf;

/// `<System32>\<name>`. The folder comes from `GetSystemDirectoryW`; the fallback is `C:\Windows\System32`.
pub fn sys32(name: &str) -> PathBuf {
    system_dir().join(name)
}

/// `<System32>\WindowsPowerShell\v1.0\powershell.exe`.
pub fn powershell() -> PathBuf {
    system_dir().join("WindowsPowerShell").join("v1.0").join("powershell.exe")
}

/// `<Windows>\explorer.exe` (Explorer lives in the Windows folder, not in System32).
pub fn explorer() -> PathBuf {
    let sys = system_dir();
    sys.parent().map(|w| w.join("explorer.exe")).unwrap_or_else(|| PathBuf::from("C:\\Windows\\explorer.exe"))
}

#[cfg(windows)]
fn system_dir() -> PathBuf {
    hex_platform::windows::sysdir::system_dir()
}

#[cfg(not(windows))]
fn system_dir() -> PathBuf {
    PathBuf::from("C:\\Windows\\System32")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_absolute_and_in_the_system_folder() {
        for p in [sys32("rundll32.exe"), powershell(), explorer()] {
            assert!(p.is_absolute() || !cfg!(windows), "{p:?}");
        }
        #[cfg(windows)]
        {
            assert!(sys32("expand.exe").is_file(), "{:?}", sys32("expand.exe"));
            assert!(powershell().is_file());
            assert!(explorer().is_file());
        }
    }
}
