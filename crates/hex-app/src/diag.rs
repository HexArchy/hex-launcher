//! Start-up diagnostics for other people's PCs: a step log in `<data>\logs\startup.log`, a panic hook that records the
//! panic and shows it (release builds have no console, so a panic would otherwise end the program silently), a
//! watchdog that explains a start that never reaches the window, and a log for errors from the web UI.

use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

static SHOWN: AtomicBool = AtomicBool::new(false);
static UI_READY: AtomicBool = AtomicBool::new(false);
static BUSY: AtomicBool = AtomicBool::new(false);
static THIRD_PARTY_AV: Mutex<String> = Mutex::new(String::new());
static LAST: Mutex<String> = Mutex::new(String::new());
static START: Mutex<Option<Instant>> = Mutex::new(None);

/// Antivirus products other than Microsoft Defender, as found by [`environment_report`] (empty if none or not run).
pub fn third_party_antivirus() -> String {
    THIRD_PARTY_AV.lock().map(|s| s.clone()).unwrap_or_default()
}

/// A long, expected wait (the WebView2 download): the watchdog does not count it.
pub fn set_busy(on: bool) {
    BUSY.store(on, Ordering::SeqCst);
}

pub fn log_dir() -> PathBuf {
    hex_store::Paths::default_root().join("logs")
}

fn log_file() -> PathBuf {
    log_dir().join("startup.log")
}

fn append(line: &str) {
    let _ = std::fs::create_dir_all(log_dir());
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(log_file()) {
        let ms = START.lock().ok().and_then(|s| s.map(|t| t.elapsed().as_millis())).unwrap_or(0);
        let _ = writeln!(f, "[{ms:>6} ms] {line}");
    }
}

/// Starts a fresh log (the previous one is kept as startup.prev.log), installs the panic hook and the watchdog.
pub fn init() {
    if let Ok(mut s) = START.lock() {
        *s = Some(Instant::now());
    }
    let _ = std::fs::create_dir_all(log_dir());
    let _ = std::fs::rename(log_file(), log_dir().join("startup.prev.log"));
    append(&format!("Hex Launcher {} start; exe {:?}; data {:?}", env!("CARGO_PKG_VERSION"), std::env::current_exe().ok(), hex_store::Paths::default_root()));
    std::panic::set_hook(Box::new(|info| {
        let place = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let msg = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "?".into());
        let thread = std::thread::current().name().unwrap_or("?").to_string();
        append(&format!("PANIC in thread {thread} at {place}: {msg}"));
        crate::state::mend_after_panic();
        // A panic in a background thread is survivable; only the start-up path and the main thread are fatal.
        if !SHOWN.load(Ordering::SeqCst) || thread == "main" {
            crate::setup::fatal_error(&format!("{msg}\n({place})\n\n{}", report_hint()), &hex_store::Paths::default_root());
        }
    }));
    std::thread::spawn(|| {
        let mut waited = 0;
        // a slow disk, antivirus or a first start with a big library can take a while: note it at 25 s, and only a start
        // that still has no window after 90 s gets the blocking box (it opens on top while the start keeps going)
        let mut noted = false;
        while waited < 90 && !SHOWN.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_secs(1));
            if !BUSY.load(Ordering::SeqCst) {
                waited += 1;
            }
            if waited == 25 && !noted {
                noted = true;
                let last = LAST.lock().map(|s| s.clone()).unwrap_or_default();
                append(&format!("WATCHDOG: no window after 25 s, still waiting, last step: {last}"));
            }
        }
        if !SHOWN.load(Ordering::SeqCst) {
            let last = LAST.lock().map(|s| s.clone()).unwrap_or_default();
            append(&format!("WATCHDOG: no window after 90 s, last step: {last}"));
            crate::setup::fatal_error(&format!("Запуск завис / start hangs: {last}\n\n{}", report_hint()), &hex_store::Paths::default_root());
        } else {
            std::thread::sleep(Duration::from_secs(20));
            if !ui_ready() {
                append("WATCHDOG: the window is open but the interface did not report ready 20 s later");
            }
        }
    });
}

fn report_hint() -> String {
    format!("Журнал / log: {}", log_file().display())
}

fn run_hidden(exe: &str, args: &[&str]) -> String {
    let mut c = std::process::Command::new(exe);
    c.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c.output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_else(|e| format!("({e})"))
}

/// Facts about this PC that are known to stop WebView2 (written once, when the window cannot be created).
pub fn environment_report() -> String {
    let mut out = Vec::new();
    if crate::platform::get().os() != hex_platform::Os::Windows {
        let var = |k: &str| std::env::var(k).unwrap_or_default();
        out.push(format!("system: {}", crate::platform::get().system().os_line()));
        out.push(format!("session: {} {}", var("XDG_SESSION_TYPE"), var("XDG_CURRENT_DESKTOP")));
        out.push(format!("exe: {:?}", std::env::current_exe().ok()));
        for l in &out {
            append(&format!("env {l}"));
        }
        return out.join("\n");
    }
    let user = run_hidden("whoami.exe", &["/user", "/fo", "csv", "/nh"]);
    let sid = user.trim().rsplit(',').next().unwrap_or("").trim_matches('"').to_string();
    let builtin_admin = sid.ends_with("-500");
    let name = std::env::var("USERNAME").unwrap_or_default();
    out.push(format!("user: {name} {sid} (built-in Administrator: {builtin_admin})"));
    let groups = run_hidden("whoami.exe", &["/groups", "/fo", "csv", "/nh"]);
    let level = groups
        .lines()
        .find_map(|l| l.split(',').map(|c| c.trim_matches('"')).find(|c| c.starts_with("S-1-16-")))
        .map(|s| match s {
            "S-1-16-8192" => "medium".to_string(),
            "S-1-16-12288" => "HIGH (elevated)".to_string(),
            "S-1-16-16384" => "SYSTEM".to_string(),
            o => o.to_string(),
        })
        .unwrap_or_default();
    out.push(format!("integrity: {level}"));
    #[cfg(windows)]
    {
        let k = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE);
        if let Ok(p) = k.open_subkey(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System") {
            let lua: u32 = p.get_value("EnableLUA").unwrap_or(1);
            out.push(format!("UAC EnableLUA: {lua}"));
        }
        if let Ok(p) = k.open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion") {
            let b: String = p.get_value("CurrentBuild").unwrap_or_default();
            let n: String = p.get_value("ProductName").unwrap_or_default();
            out.push(format!("windows: {n} build {b}"));
        }
    }
    let av = run_hidden(
        "powershell.exe",
        &[
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Get-CimInstance -Namespace root/SecurityCenter2 -ClassName AntiVirusProduct | ForEach-Object { $_.displayName + '|' + $_.productState }",
        ],
    );
    // productState bits 12..15 = 1: real-time protection on. A product removed badly stays listed but off.
    let products: Vec<(String, bool)> = av
        .lines()
        .filter_map(|l| l.trim().rsplit_once('|'))
        .map(|(n, s)| (n.trim().to_string(), s.trim().parse::<u32>().map(|v| (v >> 12) & 0xF == 1).unwrap_or(false)))
        .collect();
    out.push(format!("antivirus: {}", products.iter().map(|(n, on)| format!("{n} ({})", if *on { "on" } else { "off" })).collect::<Vec<_>>().join(", ")));
    out.push(format!("registry blocks (IFEO): {:?}", crate::webview_block::find()));
    let third: Vec<&str> = products.iter().filter(|(n, on)| *on && !n.is_empty() && !n.contains("Defender")).map(|(n, _)| n.as_str()).collect();
    let mut dedup: Vec<&str> = Vec::new();
    for n in third {
        if !dedup.contains(&n) {
            dedup.push(n);
        }
    }
    if let Ok(mut a) = THIRD_PARTY_AV.lock() {
        *a = dedup.join(", ");
    }
    out.push(format!("exe: {:?}", std::env::current_exe().ok()));
    let s = out.join("\n");
    for l in &out {
        append(&format!("env {l}"));
    }
    s
}

pub fn step(s: &str) {
    if let Ok(mut l) = LAST.lock() {
        *l = s.to_string();
    }
    append(s);
}

/// A plain line in the log (no watchdog stage): a background failure worth seeing later. Callers pass text without secrets.
pub fn note(s: &str) {
    append(s);
}

/// The detection report of the last library scan (what each launcher adapter looked at, read and dropped), with a header.
/// With the titles, ids and folders of games, which is what a fault is mostly about: only the user copies it, by hand. The profile
/// folder is written as `%USERPROFILE%`; no account names or tokens.
pub fn detection_report() -> String {
    format!("{}{}", detection_header(), hex_sources::report::render())
}

fn detection_header() -> String {
    let windows = {
        #[cfg(windows)]
        {
            winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
                .open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
                .ok()
                .map(|k| format!("build {}", k.get_value::<String, _>("CurrentBuild").unwrap_or_default()))
                .unwrap_or_default()
        }
        #[cfg(not(windows))]
        {
            std::env::consts::OS.to_string()
        }
    };
    format!("Hex Launcher {} detection report ({windows})\n", env!("CARGO_PKG_VERSION"))
}

/// Write the detection report of the scan that just ran into the log, without the games (one log line per report line).
/// A scan that found exactly what the previous one did writes one short line instead.
pub fn log_detection() {
    static LOGGED: Mutex<String> = Mutex::new(String::new());
    let body = hex_sources::report::render();
    if let Ok(mut last) = LOGGED.lock() {
        if *last == body {
            append("detect: same as the last scan");
            return;
        }
        *last = body;
    }
    for l in format!("{}{}", detection_header(), hex_sources::report::render_log()).lines() {
        append(&format!("detect {l}"));
    }
}

pub fn window_shown() {
    SHOWN.store(true, Ordering::SeqCst);
    step("window shown");
}

/// The page has drawn its first screen.
pub fn ui_ready() -> bool {
    UI_READY.load(Ordering::SeqCst)
}

/// Most the UI may write to the log in one run (a compromised page cannot fill the disk).
const UI_LOG_CAP: usize = 256 * 1024;
static UI_LOGGED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// A log line from the page: `kind` is 16 ASCII letters or digits at most, the message has no line breaks (no forged lines), and the page has a budget (audit L4).
fn ui_line(kind: &str, message: &str) -> String {
    let kind: String = kind.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').take(16).collect();
    let message: String = message.chars().take(2000).map(|c| if c.is_control() { ' ' } else { c }).collect();
    format!("ui {kind}: {message}")
}

/// Called by the web UI: `ready` once the first screen is drawn, `error` for uncaught errors.
#[tauri::command]
pub fn ui_log(kind: String, message: String) {
    if kind == "ready" {
        UI_READY.store(true, Ordering::SeqCst);
    }
    let line = ui_line(&kind, &message);
    if UI_LOGGED.fetch_add(line.len() + 1, Ordering::SeqCst) < UI_LOG_CAP {
        append(&line);
    }
}

#[cfg(test)]
mod ui_log_tests {
    use super::ui_line;
    #[test]
    fn the_page_cannot_forge_lines_or_long_kinds() {
        let l = ui_line("error\r\n[   1 ms] fake", "a\nb\r[  9 ms] x");
        assert!(!l.contains('\n') && !l.contains('\r'), "{l:?}");
        assert!(l.starts_with("ui errorms1fake: ") || l.starts_with("ui "), "{l}");
        let kind = l.trim_start_matches("ui ").split(':').next().unwrap();
        assert!(kind.len() <= 16);
        assert!(ui_line("x", &"y".repeat(5000)).len() < 2100);
    }
}
