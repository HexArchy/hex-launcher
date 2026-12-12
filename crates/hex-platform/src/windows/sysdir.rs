//! Windows' own programs by absolute path (audit L2).
//!
//! `Command::new("powershell.exe")` searches the application folder (which the user can write to) before System32, so a planted
//! `powershell.exe` next to the launcher would run instead. Everything the launcher starts from Windows goes through [`sys32`].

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

pub fn system_dir() -> PathBuf {
    use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
    let mut buf = [0u16; 260];
    // SAFETY: the buffer and its length match.
    let n = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if n == 0 || n >= buf.len() {
        return PathBuf::from("C:\\Windows\\System32");
    }
    PathBuf::from(String::from_utf16_lossy(&buf[..n]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_exist_at_their_absolute_paths() {
        for p in [sys32("rundll32.exe"), powershell(), explorer()] {
            assert!(p.is_absolute() && p.is_file(), "{p:?}");
        }
    }
}
