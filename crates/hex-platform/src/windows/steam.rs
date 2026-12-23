//! The Steam client on Windows: `HKCU\Software\Valve\Steam` and `steam.exe`.

use crate::error::Result;
use crate::steam::SteamClient;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use winreg::enums::*;
use winreg::RegKey;

const KEY: &str = r"Software\Valve\Steam";

pub struct WinSteam;

fn read_active(name: &str) -> u32 {
    RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(format!(r"{KEY}\ActiveProcess"), KEY_READ).and_then(|k| k.get_value::<u32, _>(name)).unwrap_or(0)
}

/// Is `pid` alive and really `steam.exe` (a stale pid in the registry may belong to anything by now)?
fn is_steam(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};
    if pid == 0 {
        return false;
    }
    // SAFETY: the handle is checked for null, used only for the image-name query and closed; `buf` and `len` match.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return false;
        }
        let mut buf = [0u16; 520];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len) != 0;
        CloseHandle(h);
        ok && String::from_utf16_lossy(&buf[..len as usize]).to_ascii_lowercase().ends_with("steam.exe")
    }
}

/// Command line of a process (read-only query through PowerShell/CIM).
fn command_line(pid: u32) -> Option<String> {
    let out = Command::new(super::sysdir::powershell())
        .args(["-NoProfile", "-NonInteractive", "-Command", &format!("(Get-CimInstance Win32_Process -Filter 'ProcessId={pid}').CommandLine")])
        .creation_flags(super::CREATE_NO_WINDOW)
        .output()
        .ok()?;
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

impl SteamClient for WinSteam {
    fn pid(&self, _: &Path) -> Option<u32> {
        Some(read_active("pid")).filter(|p| is_steam(*p))
    }
    fn started_silent(&self, _: &Path) -> bool {
        command_line(read_active("pid")).is_some_and(|l| l.to_ascii_lowercase().contains("-silent"))
    }
    fn running_app(&self) -> Option<u32> {
        let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(KEY, KEY_READ);
        key.and_then(|k| k.get_value::<u32, _>("RunningAppID")).ok().filter(|a| *a != 0)
    }
    fn shutdown(&self, root: &Path) -> Result<()> {
        Command::new(root.join("steam.exe")).arg("-shutdown").current_dir(root).spawn()?;
        Ok(())
    }
    fn start(&self, root: &Path, silent: bool) -> Result<()> {
        Command::new(root.join("steam.exe")).args(silent.then_some("-silent")).current_dir(root).spawn()?;
        Ok(())
    }
    fn active_user(&self, _: &Path) -> u32 {
        read_active("ActiveUser")
    }
    fn auto_login(&self, _: &Path) -> Option<String> {
        let k = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(KEY, KEY_READ).ok()?;
        k.get_value::<String, _>("AutoLoginUser").ok().filter(|s| !s.is_empty())
    }
    fn set_auto_login(&self, _: &Path, account: &str) -> Result<()> {
        let (k, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(KEY)?;
        k.set_value("AutoLoginUser", &account)?;
        k.set_value("RememberPassword", &1u32)?;
        Ok(())
    }
}
