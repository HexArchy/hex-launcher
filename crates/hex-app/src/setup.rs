//! Things the first-run wizard and the settings need from the OS: environment facts, the autostart entry, Playnite detection.
//! Nothing here depends on one machine; everything is derived from the running PC.

use hex_core::Environment;
use std::path::{Path, PathBuf};

/// `ru` when the system UI language is Russian, else `en` (Windows UI language, `LANG` / `LC_ALL` on Linux and macOS).
pub fn system_language() -> &'static str {
    crate::platform::get().system().language()
}

/// A start-up failure the user must hear about: the release build has no console, so without this the process would just vanish.
/// Shows a native message box (text in the system language) and returns; the caller exits.
#[allow(unsafe_code, reason = "Win32 MessageBox")]
pub fn fatal_error(detail: &str, data_dir: &Path) {
    let ru = system_language() == "ru";
    let (title, body) = if ru {
        ("Hex Launcher", format!("Hex Launcher не удалось запуститься.\n\n{detail}\n\nПапка данных: {}\nФайлы в ней не изменены. Если данные записаны более новой версией, установите её; иначе сообщите об ошибке вместе с этим текстом.", data_dir.display()))
    } else {
        ("Hex Launcher", format!("Hex Launcher could not start.\n\n{detail}\n\nData folder: {}\nNothing in it was changed. If the data was written by a newer version, install that version; otherwise report the problem together with this text.", data_dir.display()))
    };
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK, MB_SETFOREGROUND};
        let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        // SAFETY: both strings are NUL-terminated and live until the call returns; a null owner window is allowed.
        unsafe {
            MessageBoxW(std::ptr::null_mut(), wide(&body).as_ptr(), wide(title).as_ptr(), MB_OK | MB_ICONERROR | MB_SETFOREGROUND);
        }
    }
    #[cfg(not(windows))]
    {
        eprintln!("{title}: {body}");
        crate::platform::get().system().error_box(&body);
    }
}

/// Microsoft's page with the WebView2 Runtime installer (Evergreen bootstrapper).
#[cfg_attr(not(windows), allow(dead_code, reason = "WebView2 is Windows only"))]
pub const WEBVIEW2_URL: &str = "https://developer.microsoft.com/microsoft-edge/webview2/";

#[allow(unsafe_code, reason = "Win32 MessageBox")]
fn message_box(body: &str, flags: u32) -> i32 {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_SETFOREGROUND, MB_TOPMOST};
        let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        // SAFETY: both strings are NUL-terminated and live until the call returns; a null owner window is allowed.
        unsafe { MessageBoxW(std::ptr::null_mut(), wide(body).as_ptr(), wide("Hex Launcher").as_ptr(), flags | MB_SETFOREGROUND | MB_TOPMOST) }
    }
    #[cfg(not(windows))]
    {
        eprintln!("{body}");
        crate::platform::get().system().error_box(body);
        let _ = flags;
        0
    }
}

/// A yes/no question in a native box (the web window does not exist yet).
pub fn ask_yes_no(body: &str) -> bool {
    // the Win32 values, so this compiles everywhere (off Windows `message_box` only prints and answers 0)
    const IDYES: i32 = 6;
    const MB_YESNO: u32 = 0x4;
    const MB_ICONWARNING: u32 = 0x30;
    message_box(body, MB_YESNO | MB_ICONWARNING) == IDYES
}

/// A notice with one OK button.
pub fn show_error(body: &str) {
    const MB_OK: u32 = 0x0;
    const MB_ICONERROR: u32 = 0x10;
    message_box(body, MB_OK | MB_ICONERROR);
}

/// WebView2 refused every profile folder: explain and offer Microsoft's WebView2 page.
#[allow(unsafe_code, reason = "Win32 MessageBox")]
pub fn webview_error(detail: &str) {
    let ru = system_language() == "ru";
    if crate::platform::get().os() == hex_platform::Os::Linux {
        let log = crate::diag::log_dir().join("startup.log");
        show_error(&if ru {
            format!("Hex Launcher не смог открыть окно: не запустился компонент WebKitGTK.\n\n{detail}\n\nЧто помогает:\n1. Установить обновления системы (пакет webkit2gtk-4.1).\n2. Запустить с переменной WEBKIT_DISABLE_COMPOSITING_MODE=1.\n\nЖурнал: {}", log.display())
        } else {
            format!("Hex Launcher could not open its window: the WebKitGTK component did not start.\n\n{detail}\n\nWhat helps:\n1. Install the system updates (package webkit2gtk-4.1).\n2. Start it with the variable WEBKIT_DISABLE_COMPOSITING_MODE=1.\n\nLog: {}", log.display())
        });
        return;
    }
    let log = crate::diag::log_dir().join("startup.log");
    let av = crate::diag::third_party_antivirus();
    if !av.is_empty() {
        // Every way failed with 0x80080005 on a PC with Kaspersky: the antivirus does not let an unsigned program start
        // WebView2. Only the user can allow it.
        let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
        let kasp = av.to_lowercase().contains("kaspersky");
        let body = if ru {
            format!(
                "Hex Launcher не смог открыть окно: антивирус «{av}» не даёт ему запустить компонент Windows WebView2 (Hex Launcher пока без цифровой подписи, поэтому антивирус ограничивает его).\n\nКак разрешить:\n{}\n\nПрограмма: {exe}\n\nПодробности: {detail}\n\nЖурнал: {}",
                if kasp {
                    "1. Откройте Kaspersky → Настройки → Безопасность (или «Параметры безопасности»).\n2. «Исключения и действия при обнаружении объектов» → «Указать доверенные программы» → «Добавить».\n3. Выберите файл программы (путь ниже) и отметьте «Не ограничивать активность программы» и «Не проверять открываемые файлы».\n4. Сохраните и запустите Hex Launcher снова."
                } else {
                    "Добавьте файл программы (путь ниже) в доверенные программы / исключения антивируса, разрешите ему запускать другие программы, затем запустите Hex Launcher снова."
                },
                log.display()
            )
        } else {
            format!(
                "Hex Launcher could not open its window: the antivirus \"{av}\" does not let it start the Windows component WebView2 (Hex Launcher has no digital signature yet, so the antivirus restricts it).\n\nHow to allow it:\n{}\n\nProgram: {exe}\n\nDetails: {detail}\n\nLog: {}",
                if kasp {
                    "1. Open Kaspersky → Settings → Security settings.\n2. \"Exclusions and actions on object detection\" → \"Specify trusted applications\" → \"Add\".\n3. Choose the program file (path below), tick \"Do not restrict application activity\" and \"Do not scan opened files\".\n4. Save and start Hex Launcher again."
                } else {
                    "Add the program file (path below) to the antivirus' trusted applications / exclusions, allow it to start other programs, then start Hex Launcher again."
                },
                log.display()
            )
        };
        #[cfg(windows)]
        {
            use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONWARNING, MB_OK};
            message_box(&body, MB_OK | MB_ICONWARNING);
        }
        #[cfg(not(windows))]
        eprintln!("{body}");
        return;
    }
    let body = if ru {
        format!("Hex Launcher не смог открыть окно: компонент Windows «Microsoft Edge WebView2» не запустился.\n\n{detail}\n\nЧто помогает:\n1. Перезагрузить ПК (часто WebView2 как раз обновлялся).\n2. Переустановить WebView2 Runtime с сайта Microsoft (кнопка «Да»).\n3. Не запускать Hex Launcher от имени администратора.\n4. Если стоит антивирус, разрешить msedgewebview2.exe.\n\nЖурнал: {}\n\nОткрыть страницу WebView2 у Microsoft?", log.display())
    } else {
        format!("Hex Launcher could not open its window: the Windows component \"Microsoft Edge WebView2\" did not start.\n\n{detail}\n\nWhat helps:\n1. Restart the PC (WebView2 is often in the middle of an update).\n2. Reinstall the WebView2 Runtime from Microsoft (button \"Yes\").\n3. Do not run Hex Launcher as administrator.\n4. If an antivirus is installed, allow msedgewebview2.exe.\n\nLog: {}\n\nOpen Microsoft's WebView2 page?", log.display())
    };
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, IDYES, MB_ICONERROR, MB_SETFOREGROUND, MB_YESNO};
        let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        // SAFETY: both strings are NUL-terminated and live until the call returns; a null owner window is allowed.
        let r = unsafe { MessageBoxW(std::ptr::null_mut(), wide(&body).as_ptr(), wide("Hex Launcher").as_ptr(), MB_YESNO | MB_ICONERROR | MB_SETFOREGROUND) };
        if r == IDYES {
            let _ = std::process::Command::new(hex_store::sysdir::explorer()).arg(WEBVIEW2_URL).spawn();
        }
    }
    #[cfg(not(windows))]
    eprintln!("{body}");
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
        text_scale: crate::platform::get().system().text_scale(),
        high_contrast: crate::platform::get().system().high_contrast(),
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
    if let Ok(exe) = hex_platform::app_exe() {
        let _ = crate::platform::get().autostart().set_enabled(on, &exe);
    }
    autostart_enabled()
}

/// Should the autostart entry be rewritten to `current`? Only when the program it names is gone (the app was moved or reinstalled
/// elsewhere). A copy that merely runs from somewhere else (a portable copy, a development build) must never steal the entry of a
/// working install.
pub fn needs_heal(stored: &Path, current: &Path, exists: impl Fn(&Path) -> bool) -> bool {
    stored != current && !exists(stored)
}

/// Repair a stale autostart entry (see [`needs_heal`]). Does nothing when autostart is off, also when it was switched off in Task Manager.
pub fn heal_autostart() {
    if !autostart_enabled() {
        return;
    }
    let Ok(current) = hex_platform::app_exe() else { return };
    if let Ok(Some(stored)) = crate::platform::get().autostart().stored_exe() {
        if needs_heal(&stored, &current, |p| p.is_file()) {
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
        assert!(!needs_heal(installed, cur, |_| true), "installed copy still exists: leave it alone");
        assert!(needs_heal(installed, cur, |_| false), "installed copy is gone: repair");
        assert!(!needs_heal(cur, cur, |_| false), "already points at us");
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
