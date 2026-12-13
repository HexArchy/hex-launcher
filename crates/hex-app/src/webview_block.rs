//! "Debloat" tools block Microsoft Edge and WebView2 with an Image File Execution Options `Debugger` value on
//! msedgewebview2.exe / msedge.exe: Windows then refuses to start that file wherever it lives, and WebView2 fails with
//! 0x80080005 for the system runtime and for any downloaded copy alike. This finds such blocks before the window is
//! created and, with the user's consent, removes them through one UAC prompt.

const IFEO: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options";
/// Files whose block stops WebView2 (msedgewebview2) or the browser-mode fallback (msedge).
#[cfg_attr(not(windows), allow(dead_code, reason = "IFEO blocks are a Windows thing"))]
const FILES: [&str; 2] = ["msedgewebview2.exe", "msedge.exe"];

/// `(file, debugger value)` for every blocked file.
pub fn find() -> Vec<(String, String)> {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut out = Vec::new();
    #[cfg(windows)]
    {
        use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY};
        let hklm = winreg::RegKey::predef(HKEY_LOCAL_MACHINE);
        for f in FILES {
            if let Ok(k) = hklm.open_subkey_with_flags(format!(r"{IFEO}\{f}"), KEY_READ | KEY_WOW64_64KEY) {
                if let Ok(d) = k.get_value::<String, _>("Debugger") {
                    if !d.trim().is_empty() {
                        out.push((f.to_string(), d));
                    }
                }
            }
        }
    }
    out
}

/// Asks, then removes the `Debugger` values elevated (one UAC prompt). Returns true when no block is left.
pub fn offer_fix(found: &[(String, String)]) -> bool {
    if found.is_empty() {
        return true;
    }
    let list = found.iter().map(|(f, d)| format!("  {f}  →  {d}")).collect::<Vec<_>>().join("\n");
    let ru = crate::setup::system_language() == "ru";
    let body = if ru {
        format!("Запуск Microsoft Edge WebView2 заблокирован в реестре Windows (так делают программы-«оптимизаторы»):\n\n{list}\n\nИз-за этого Hex Launcher не может открыть окно.\n\nСнять блокировку? Windows спросит разрешение администратора. Будут удалены только эти записи «Debugger»; Edge и WebView2 снова смогут запускаться.")
    } else {
        format!("Starting Microsoft Edge WebView2 is blocked in the Windows registry (\"optimizer\" tools do this):\n\n{list}\n\nBecause of this Hex Launcher cannot open its window.\n\nRemove the block? Windows will ask for administrator permission. Only these \"Debugger\" entries are removed; Edge and WebView2 can start again.")
    };
    crate::diag::set_busy(true);
    let yes = crate::setup::ask_yes_no(&body);
    if !yes {
        crate::diag::set_busy(false);
        crate::diag::step("IFEO block: user declined");
        return false;
    }
    let cmds: Vec<String> = found.iter().map(|(f, _)| format!("reg delete \"HKLM\\{IFEO}\\{f}\" /v Debugger /f /reg:64")).collect();
    let line = format!("/c {}", cmds.join(" & "));
    let ok = run_elevated_wait("cmd.exe", &line);
    crate::diag::set_busy(false);
    let left = find();
    crate::diag::step(&format!("IFEO block removal: elevated run {ok}, blocks left {}", left.len()));
    left.is_empty()
}

/// One elevated run (UAC prompt, hidden window) through the platform; false when it was declined or failed.
fn run_elevated_wait(exe: &str, params: &str) -> bool {
    crate::platform::get().elevation().run_elevated(std::path::Path::new(exe), &[params.to_string()]).is_ok()
}
