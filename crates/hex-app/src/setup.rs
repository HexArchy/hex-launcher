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

/// A start-up failure the user must hear about: the release build has no console, so without this the process would just vanish.
/// Shows a native message box (text in the system language) and returns; the caller exits.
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
        unsafe {
            MessageBoxW(std::ptr::null_mut(), wide(&body).as_ptr(), wide(title).as_ptr(), MB_OK | MB_ICONERROR | MB_SETFOREGROUND);
        }
    }
    #[cfg(not(windows))]
    eprintln!("{title}: {body}");
}

/// Microsoft's page with the WebView2 Runtime installer (Evergreen bootstrapper).
pub const WEBVIEW2_URL: &str = "https://developer.microsoft.com/microsoft-edge/webview2/";

fn message_box(body: &str, flags: u32) -> i32 {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_SETFOREGROUND};
        let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        unsafe { MessageBoxW(std::ptr::null_mut(), wide(body).as_ptr(), wide("Hex Launcher").as_ptr(), flags | MB_SETFOREGROUND) }
    }
    #[cfg(not(windows))]
    {
        eprintln!("{body}");
        let _ = flags;
        0
    }
}

/// A yes/no question in a native box (the web window does not exist yet).
pub fn ask_yes_no(body: &str) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{IDYES, MB_ICONWARNING, MB_YESNO};
    message_box(body, MB_YESNO | MB_ICONWARNING) == IDYES
}

/// The system WebView2 does not start: ask to download Microsoft's Fixed Version runtime.
pub fn ask_webview_download(detail: &str) -> bool {
    crate::diag::set_busy(true); // the question may stay open for a while; set back by the caller
    if std::env::var_os("HEX_WEBVIEW_AUTO_DOWNLOAD").is_some() {
        return true; // test hook: answer yes without a question
    }
    use windows_sys::Win32::UI::WindowsAndMessaging::{IDYES, MB_ICONWARNING, MB_YESNO};
    let mb = crate::webview_rt::DOWNLOAD_MB;
    let body = if system_language() == "ru" {
        format!("Компонент Windows «Microsoft Edge WebView2», на котором работает окно Hex Launcher, не запускается на этом ПК.\n\n{detail}\n\nHex Launcher может скачать собственную копию WebView2 с сервера Microsoft ({mb} МБ, один раз) и работать с ней. Это займёт несколько минут; окно откроется само, когда всё будет готово.\n\nСкачать?")
    } else {
        format!("The Windows component \"Microsoft Edge WebView2\" that Hex Launcher's window runs on does not start on this PC.\n\n{detail}\n\nHex Launcher can download its own copy of WebView2 from Microsoft's server ({mb} MB, once) and use it. This takes a few minutes; the window opens by itself when it is ready.\n\nDownload it?")
    };
    message_box(&body, MB_YESNO | MB_ICONWARNING) == IDYES
}

/// WebView2 refused every profile folder: explain and offer Microsoft's WebView2 page.
pub fn webview_error(detail: &str) {
    let ru = system_language() == "ru";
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
        let r = unsafe { MessageBoxW(std::ptr::null_mut(), wide(&body).as_ptr(), wide("Hex Launcher").as_ptr(), MB_YESNO | MB_ICONERROR | MB_SETFOREGROUND) };
        if r == IDYES {
            let _ = std::process::Command::new("explorer.exe").arg(WEBVIEW2_URL).spawn();
        }
    }
    #[cfg(not(windows))]
    eprintln!("{body}");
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

/// The exe path inside a Run value written by [`run_command`] (`"C:\\x\\hex-launcher.exe" --autostart`).
pub fn exe_in_run_value(value: &str) -> Option<PathBuf> {
    let v = value.trim();
    let path = if let Some(rest) = v.strip_prefix('"') { rest.split('"').next()? } else { v.split(" --").next()?.trim() };
    (!path.is_empty()).then(|| PathBuf::from(path))
}

/// Should the Run entry be rewritten to `current`? Only when the program it names is gone (the app was moved or reinstalled elsewhere).
/// A copy that merely runs from somewhere else (a portable copy, a development build) must never steal the entry of a working install.
pub fn needs_heal(stored: &str, current: &Path, exists: impl Fn(&Path) -> bool) -> bool {
    match exe_in_run_value(stored) {
        Some(p) => p != current && !exists(&p),
        None => true,
    }
}

/// Repair a stale autostart entry (see [`needs_heal`]). Does nothing when autostart is off.
pub fn heal_autostart() {
    #[cfg(windows)]
    {
        use winreg::{enums::*, RegKey};
        let Ok(current) = std::env::current_exe() else { return };
        let stored = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(RUN_KEY, KEY_READ).and_then(|k| k.get_value::<String, _>(RUN_VALUE));
        if let Ok(stored) = stored {
            if !stored.trim().is_empty() && needs_heal(&stored, &current, |p| p.is_file()) {
                set_autostart(true);
            }
        }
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
    fn autostart_is_only_repaired_when_its_target_is_gone() {
        let cur = Path::new(r"C:\Apps\Hex\hex-launcher.exe");
        let installed = "\"C:\\Users\\u\\AppData\\Local\\Hex Launcher\\hex-launcher.exe\" --autostart";
        assert_eq!(exe_in_run_value(installed).unwrap(), PathBuf::from(r"C:\Users\u\AppData\Local\Hex Launcher\hex-launcher.exe"));
        assert!(!needs_heal(installed, cur, |_| true), "installed copy still exists: leave it alone");
        assert!(needs_heal(installed, cur, |_| false), "installed copy is gone: repair");
        assert!(!needs_heal(&run_command(cur), cur, |_| false), "already points at us");
        assert_eq!(exe_in_run_value(r"C:\a\b.exe --autostart").unwrap(), PathBuf::from(r"C:\a\b.exe"));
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
