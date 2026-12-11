//! Things the first-run wizard and the settings need from Windows: environment facts, the autostart entry, Playnite detection.
//! Nothing here depends on one machine; everything is derived from the running PC.

use hex_core::Environment;
use std::path::{Path, PathBuf};

/// Same name as the product, so the NSIS uninstaller (which deletes `Run\<product name>`) cleans it up.
pub const RUN_VALUE: &str = "Hex Launcher";

/// `ru` when the Windows UI language is Russian, else `en`.
pub fn system_language() -> &'static str {
    #[cfg(windows)]
    {
        // primary language id 0x19 = Russian (also Ukrainian-Russian mixes are not treated specially)
        let id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
        if id & 0x3ff == 0x19 {
            return "ru";
        }
    }
    "en"
}

/// The Vulkan loader is present (the optional AI enhancer needs it).
pub fn vulkan_present() -> bool {
    let root = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    root.join("System32").join("vulkan-1.dll").is_file()
}

pub fn environment(data_dir: &Path, installed_game_count: u32) -> Environment {
    let portable = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|p| p.join("data")))
        .is_some_and(|d| d == data_dir);
    Environment {
        version: env!("CARGO_PKG_VERSION").to_string(),
        system_language: system_language().to_string(),
        vulkan: vulkan_present(),
        data_dir: data_dir.to_string_lossy().into_owned(),
        portable,
        installed_game_count,
    }
}

#[cfg(windows)]
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// The exact string that goes into the Run key.
pub fn run_command(exe: &Path) -> String {
    format!("\"{}\" --autostart", exe.display())
}

/// Is the per-user autostart entry present?
pub fn autostart_enabled() -> bool {
    #[cfg(windows)]
    {
        use winreg::{enums::*, RegKey};
        return RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(RUN_KEY, KEY_READ)
            .and_then(|k| k.get_value::<String, _>(RUN_VALUE))
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false);
    }
    #[allow(unreachable_code)]
    false
}

/// Add or remove the autostart entry (`HKCU\...\Run`, no admin rights). Returns the real state afterwards.
pub fn set_autostart(on: bool) -> bool {
    #[cfg(windows)]
    {
        use winreg::{enums::*, RegKey};
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if on {
            if let (Ok(exe), Ok((key, _))) = (std::env::current_exe(), hkcu.create_subkey(RUN_KEY)) {
                let _ = key.set_value(RUN_VALUE, &run_command(&exe));
            }
        } else if let Ok(key) = hkcu.open_subkey_with_flags(RUN_KEY, KEY_SET_VALUE) {
            let _ = key.delete_value(RUN_VALUE);
        }
    }
    autostart_enabled()
}

/// Re-point an existing entry at the current exe (the app was moved or upgraded). Does nothing when autostart is off.
pub fn heal_autostart() {
    #[cfg(windows)]
    if autostart_enabled() {
        set_autostart(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_command_is_quoted() {
        assert_eq!(run_command(Path::new(r"C:\Program Files\Hex Launcher\hex-launcher.exe")), "\"C:\\Program Files\\Hex Launcher\\hex-launcher.exe\" --autostart");
    }

    #[test]
    fn language_is_ru_or_en() {
        assert!(matches!(system_language(), "ru" | "en"));
    }
}

#[cfg(all(test, windows))]
mod registry_tests {
    use super::*;

    /// Touches the real HKCU Run key, so it only runs on request: `cargo test -p hex-app -- --ignored autostart`.
    #[test]
    #[ignore]
    fn autostart_roundtrip() {
        if autostart_enabled() {
            return; // never disturb a real entry
        }
        assert!(set_autostart(true));
        assert!(autostart_enabled());
        assert!(!set_autostart(false));
        assert!(!autostart_enabled());
    }
}
