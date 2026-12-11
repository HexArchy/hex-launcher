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

/// A long, expected wait (the WebView2 download): the watchdog does not count it.
pub fn set_busy(on: bool) {
    BUSY.store(on, Ordering::SeqCst);
}
static LAST: Mutex<String> = Mutex::new(String::new());
static START: Mutex<Option<Instant>> = Mutex::new(None);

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
    append(&format!(
        "Hex Launcher {} start; exe {:?}; data {:?}",
        env!("CARGO_PKG_VERSION"),
        std::env::current_exe().ok(),
        hex_store::Paths::default_root()
    ));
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
        // A panic in a background thread is survivable; only the start-up path and the main thread are fatal.
        if !SHOWN.load(Ordering::SeqCst) || thread == "main" {
            crate::setup::fatal_error(&format!("{msg}\n({place})\n\n{}", report_hint()), &hex_store::Paths::default_root());
        }
    }));
    std::thread::spawn(|| {
        let mut waited = 0;
        while waited < 25 {
            std::thread::sleep(Duration::from_secs(1));
            if !BUSY.load(Ordering::SeqCst) {
                waited += 1;
            }
        }
        if !SHOWN.load(Ordering::SeqCst) {
            let last = LAST.lock().map(|s| s.clone()).unwrap_or_default();
            append(&format!("WATCHDOG: no window after 25 s, last step: {last}"));
            crate::setup::fatal_error(&format!("Запуск завис / start hangs: {last}\n\n{}", report_hint()), &hex_store::Paths::default_root());
        } else {
            std::thread::sleep(Duration::from_secs(20));
            if !UI_READY.load(Ordering::SeqCst) {
                append("WATCHDOG: the window is open but the interface did not report ready in 45 s");
            }
        }
    });
}

fn report_hint() -> String {
    format!("Журнал / log: {}", log_file().display())
}

pub fn step(s: &str) {
    if let Ok(mut l) = LAST.lock() {
        *l = s.to_string();
    }
    append(s);
}

pub fn window_shown() {
    SHOWN.store(true, Ordering::SeqCst);
    step("window shown");
}

/// Called by the web UI: `ready` once the first screen is drawn, `error` for uncaught errors.
#[tauri::command]
pub fn ui_log(kind: String, message: String) {
    let message: String = message.chars().take(2000).collect();
    if kind == "ready" {
        UI_READY.store(true, Ordering::SeqCst);
    }
    append(&format!("ui {kind}: {message}"));
}
