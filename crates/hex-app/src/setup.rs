//! Things the first-run wizard and the settings need from the OS: environment facts, the autostart entry, Playnite detection.
//! Nothing here depends on one machine; everything is derived from the running PC.

use crate::texts::{say_early, T};
use hex_core::Environment;
use hex_platform::desk::Tone;
use std::path::{Path, PathBuf};

/// The language of the system when Hex speaks it (a code of `hex_core::Lang`), else `en`.
pub fn system_language() -> &'static str {
    crate::platform::get().system().language()
}

/// A start-up failure the user must hear about: the release build has no console, so without this the process would just vanish.
/// Shows a native message box (text in the system language) and returns; the caller exits.
pub fn fatal_error(detail: &str, data_dir: &Path) {
    show_error(&say_early(T::fatal, &[("why", detail), ("dir", &data_dir.display().to_string())]));
}

/// Microsoft's page with the WebView2 Runtime installer (Evergreen bootstrapper).
pub const WEBVIEW2_URL: &str = "https://developer.microsoft.com/microsoft-edge/webview2/";

/// A box of the system: it works before the web window exists. Where nothing can show one, the text goes to the terminal.
fn message(tone: Tone, ask: bool, body: &str) -> bool {
    crate::platform::get().dialogs().message(tone, ask, body).unwrap_or_else(|| {
        eprintln!("Hex Launcher: {body}");
        false
    })
}

/// A yes/no question; `false` when it cannot be asked.
pub fn ask_yes_no(body: &str) -> bool {
    message(Tone::Warning, true, body)
}

/// A notice with one OK button.
pub fn show_error(body: &str) {
    message(Tone::Error, false, body);
}

/// Started from the disk image, or downloaded and never moved: says once per start what to do. Hex works meanwhile.
pub fn say_where_it_belongs() {
    if hex_platform::host::in_passing() {
        crate::diag::step("runs from a disk image or a translocated copy: no updates, no autostart");
        std::thread::spawn(|| message(Tone::Warning, false, &say_early(T::mac_moved, &[])));
    }
}

/// WebView2 refused every profile folder: explain and offer Microsoft's WebView2 page.
pub fn webview_error(detail: &str) {
    let log = crate::diag::log_dir().join("startup.log").display().to_string();
    match crate::platform::get().os() {
        hex_platform::Os::Linux => return show_error(&say_early(T::web_linux, &[("why", detail), ("log", &log)])),
        hex_platform::Os::Macos => return show_error(&say_early(T::web_mac, &[("why", detail), ("log", &log)])),
        hex_platform::Os::Windows => {}
    }
    let av = crate::diag::third_party_antivirus();
    if !av.is_empty() {
        // Every way failed with 0x80080005 on a PC with Kaspersky: the antivirus does not let an unsigned program start
        // WebView2. Only the user can allow it.
        let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
        let how = say_early(if av.to_lowercase().contains("kaspersky") { T::web_kaspersky } else { T::web_trust }, &[]);
        let body = say_early(T::web_antivirus, &[("av", &av), ("how", &how), ("exe", &exe), ("why", detail), ("log", &log)]);
        message(Tone::Warning, false, &body);
        return;
    }
    let body = say_early(T::web_windows, &[("why", detail), ("log", &log)]);
    if message(Tone::Error, true, &body) {
        let _ = std::process::Command::new(hex_store::sysdir::explorer()).arg(WEBVIEW2_URL).spawn();
    }
}

/// The Vulkan loader is present (the optional AI enhancer needs it): `vulkan-1.dll` on Windows, `libvulkan.so.1` on Linux,
/// MoltenVK / the Vulkan loader from the SDK or Homebrew on macOS.
pub fn vulkan_present() -> bool {
    // macOS: the pinned realesrgan-ncnn-vulkan build links MoltenVK statically (straight to Metal), so every Mac with
    // macOS 11+ can run it; no system Vulkan loader is needed
    cfg!(target_os = "macos") || vulkan_candidates().iter().any(|p| p.is_file())
}

fn vulkan_candidates() -> Vec<PathBuf> {
    if cfg!(windows) {
        let root = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        return vec![root.join("System32").join("vulkan-1.dll")];
    }
    if cfg!(target_os = "macos") {
        return [
            "/usr/local/lib/libvulkan.1.dylib",
            "/opt/homebrew/lib/libvulkan.1.dylib",
            "/usr/local/lib/libMoltenVK.dylib",
            "/opt/homebrew/lib/libMoltenVK.dylib",
        ]
        .map(PathBuf::from)
        .to_vec();
    }
    ["/usr/lib", "/usr/lib64", "/lib", "/lib64", "/usr/lib/x86_64-linux-gnu", "/usr/lib/aarch64-linux-gnu", "/lib/x86_64-linux-gnu", "/usr/lib/i386-linux-gnu"]
        .iter()
        .map(|d| Path::new(d).join("libvulkan.so.1"))
        .collect()
}

pub fn environment(data_dir: &Path, installed_game_count: u32) -> Environment {
    let portable = hex_platform::app_exe().ok().and_then(|e| e.parent().map(|p| p.join("data"))).is_some_and(|d| d == data_dir);
    Environment {
        version: env!("CARGO_PKG_VERSION").to_string(),
        system_language: system_language().to_string(),
        clock: crate::platform::get().system().clock(),
        text_scale: crate::platform::get().system().text_scale(),
        high_contrast: crate::platform::get().system().high_contrast(),
        panel_mm: crate::platform::get().system().panel_mm(),
        on_battery: crate::platform::get().status().on_battery(),
        vulkan: vulkan_present(),
        data_dir: data_dir.to_string_lossy().into_owned(),
        portable,
        installed_game_count,
        sandbox_off: crate::webview_rt::SANDBOX_OFF.load(std::sync::atomic::Ordering::SeqCst),
    }
}

/// The answer of a dry run: the real entry is neither read nor written.
static DRY_AUTOSTART: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Is the per-user autostart entry present? (Windows: the `HKCU\...\Run` value "Hex Launcher"; Linux: an XDG autostart file;
/// macOS: a LaunchAgent. Same name as the product, so the NSIS uninstaller, which deletes `Run\<product name>`, cleans it up.)
pub fn autostart_enabled() -> bool {
    if crate::devenv::is_set("HEX_DRY_RUN") {
        return DRY_AUTOSTART.load(std::sync::atomic::Ordering::SeqCst);
    }
    crate::platform::get().autostart().is_enabled().unwrap_or(false)
}

/// Add or remove the autostart entry (no admin rights). Returns the real state afterwards.
pub fn set_autostart(on: bool) -> bool {
    if crate::devenv::is_set("HEX_DRY_RUN") {
        DRY_AUTOSTART.store(on, std::sync::atomic::Ordering::SeqCst);
        return on;
    }
    // an entry for a place that is gone next time would do nothing, or break the one of the installed copy
    let lasting = !on || !hex_platform::host::in_passing();
    if let Some(exe) = hex_platform::app_exe().ok().filter(|_| lasting) {
        let _ = crate::platform::get().autostart().set_enabled(on, &exe);
    }
    autostart_enabled()
}

/// It stays off although Hex asked for it: the person refused it in the settings of the system.
pub fn autostart_blocked() -> bool {
    !crate::devenv::is_set("HEX_DRY_RUN") && refused(crate::platform::get().autostart())
}

fn refused(a: &dyn hex_platform::caps::Autostart) -> bool {
    !a.is_enabled().unwrap_or(false) && a.blocked()
}

/// Shows the page of the system where starting with it is allowed again.
#[tauri::command(async)]
pub fn autostart_open() -> Result<(), String> {
    if crate::devenv::is_set("HEX_DRY_RUN") {
        return Ok(());
    }
    crate::platform::get().autostart().open_settings().map_err(|e| e.to_string())
}

/// Should the autostart entry be rewritten to `current`? Only when the program it names is gone (the app was moved or reinstalled
/// elsewhere), or when it is our own and `outdated`. A copy that merely runs from somewhere else (a portable copy, a development build) must never steal the entry of a
/// working install.
pub fn needs_heal(stored: &Path, current: &Path, outdated: bool, exists: impl Fn(&Path) -> bool) -> bool {
    if stored == current {
        outdated
    } else {
        !exists(stored)
    }
}

/// Repair a stale autostart entry (see [`needs_heal`]). Does nothing when autostart is off, also when it was switched off in Task Manager.
pub fn heal_autostart() {
    if !autostart_enabled() {
        return;
    }
    let Ok(current) = hex_platform::app_exe() else { return };
    let entry = crate::platform::get().autostart();
    if let Ok(Some(stored)) = entry.stored_exe() {
        if needs_heal(&stored, &current, entry.outdated(), |p| p.is_file()) {
            set_autostart(true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autostart_is_only_repaired_when_its_target_is_gone() {
        let cur = Path::new(r"C:\Apps\Hex\hex-launcher.exe");
        let installed = Path::new(r"C:\Users\u\AppData\Local\Hex Launcher\hex-launcher.exe");
        assert!(!needs_heal(installed, cur, true, |_| true), "installed copy still exists: leave it alone, also an old entry");
        assert!(needs_heal(installed, cur, false, |_| false), "installed copy is gone: repair");
        assert!(!needs_heal(cur, cur, false, |_| true), "already points at us");
        assert!(needs_heal(cur, cur, true, |_| true), "ours, but of an older version");
    }

    #[test]
    fn refused_by_the_system_is_off_and_said() {
        struct Fake(bool, bool);
        impl hex_platform::caps::Autostart for Fake {
            fn is_enabled(&self) -> hex_platform::Result<bool> {
                Ok(self.0 && !self.1)
            }
            fn set_enabled(&self, _: bool, _: &Path) -> hex_platform::Result<()> {
                Ok(())
            }
            fn blocked(&self) -> bool {
                self.1
            }
        }
        assert!(refused(&Fake(true, true)));
        assert!(!refused(&Fake(true, false)) && !refused(&Fake(false, false)));
        let said = |blocked| serde_json::to_value(crate::commands::SettingsAnswer { settings: Default::default(), autostart_blocked: blocked }).unwrap();
        assert_eq!((said(true)["autostartBlocked"].as_bool(), said(true)["autostart"].as_bool()), (Some(true), Some(false)));
        assert!(said(false).get("autostartBlocked").is_none());
    }

    #[test]
    fn the_system_language_is_one_hex_speaks() {
        assert!(hex_core::Lang::ALL.iter().any(|l| l.code() == system_language()));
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
