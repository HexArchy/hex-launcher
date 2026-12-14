//! Windows' own programs by absolute path, never found through `PATH`. The lookup lives in `hex_platform::windows::sysdir`;
//! off Windows these return fallback paths so call sites still compile.

use std::path::PathBuf;

/// `<System32>\<name>`.
pub fn sys32(name: &str) -> PathBuf {
    system_dir().join(name)
}

/// `<System32>\WindowsPowerShell\v1.0\powershell.exe`.
pub fn powershell() -> PathBuf {
    system_dir().join("WindowsPowerShell").join("v1.0").join("powershell.exe")
}

/// `<Windows>\explorer.exe` (not in System32).
pub fn explorer() -> PathBuf {
    system_dir().parent().map_or_else(|| PathBuf::from("C:\\Windows\\explorer.exe"), |w| w.join("explorer.exe"))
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
