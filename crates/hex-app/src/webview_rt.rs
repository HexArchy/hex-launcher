//! Fallback for PCs where the system WebView2 Runtime does not start (seen: 0x80080005 on every profile folder).
//! Microsoft's "Fixed Version" WebView2 Runtime is downloaded on request from Microsoft's own server (pinned URL, fixed SHA-256;
//! Microsoft's Authenticode signature is on the files inside the cab), unpacked into `<data>\tools\webview2` and used through
//! `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER`. The Microsoft Software License Terms for the WebView2 Runtime (Fixed Version) allow
//! distribution with an application.

use hex_store::components::{sha256_hex, Downloader, HttpDownloader};
use std::path::PathBuf;

pub const VERSION: &str = "159.0.4402.55";
const URL: &str = "https://msedge.sf.dl.delivery.mp.microsoft.com/filestreamingservice/files/23187849-6448-4ddb-a795-f73e2e5381e5/Microsoft.WebView2.FixedVersionRuntime.159.0.4402.55.x64.cab";
const SHA256: &str = "959cd7b6a485455e48c4434c8a91d41d35d2f46412ab4c9a75def82320be3fe4";
// The real download is 437,491,712 bytes (418 MB).
const MAX_BYTES: u64 = 600 * 1024 * 1024;

fn base() -> PathBuf {
    hex_store::Paths::default_root().join("tools").join("webview2")
}

/// Folder with msedgewebview2.exe of the downloaded runtime, if it is complete.
pub fn fixed_dir() -> Option<PathBuf> {
    let d = base().join(format!("Microsoft.WebView2.FixedVersionRuntime.{VERSION}.x64"));
    d.join("msedgewebview2.exe").is_file().then_some(d)
}

/// The system runtime failed on this PC before: start with the downloaded one.
pub fn preferred() -> bool {
    base().join("use-fixed").is_file()
}

pub fn remember_preferred() {
    let _ = std::fs::write(base().join("use-fixed"), b"system WebView2 failed to start on this PC\n");
}

/// Point WebView2 at the downloaded runtime for this process.
pub fn activate(dir: &std::path::Path) {
    // WebView2 does not accept forward slashes in this path (0x80070002)
    std::env::set_var("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER", dir.to_string_lossy().replace('/', "\\"));
}

fn install_inner(log: &dyn Fn(&str)) -> Result<PathBuf, String> {
    let b = base();
    set_phase(if ru() { "Скачивание…" } else { "Downloading…" });
    std::fs::create_dir_all(&b).map_err(|e| e.to_string())?;
    let cab = b.join("runtime.cab.part");
    let mut last = 0u64;
    HttpDownloader.download(URL, &cab, MAX_BYTES, &mut |got, total| {
        GOT.store(got, Ordering::SeqCst);
        TOTAL.store(total.unwrap_or(0), Ordering::SeqCst);
        if got >= last + 50 * 1024 * 1024 {
            last = got;
            log(&format!("WebView2 download {} / {} MB", got >> 20, total.map(|t| t >> 20).unwrap_or(0)));
        }
        !CANCEL.load(Ordering::SeqCst)
    })?;
    let sum = sha256_hex(&cab).map_err(|e| e.to_string())?;
    if sum != SHA256 {
        let _ = std::fs::remove_file(&cab);
        return Err(format!("WebView2 file check failed (sha256 {sum})"));
    }
    log("WebView2 download verified, unpacking");
    set_phase(if ru() { "Распаковка (около минуты)…" } else { "Unpacking (about a minute)…" });
    TOTAL.store(0, Ordering::SeqCst);
    let out = std::process::Command::new(hex_store::sysdir::sys32("expand.exe"))
        .arg(&cab)
        .arg("-F:*")
        .arg(&b)
        .creation_flags_no_window()
        .output()
        .map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&cab);
    if !out.status.success() {
        return Err(format!("expand.exe failed: {}", String::from_utf8_lossy(&out.stdout)));
    }
    let dir = fixed_dir().ok_or("WebView2 unpacked, but msedgewebview2.exe is missing")?;
    // Microsoft's note for the Fixed Version on Windows 10/11: the sandboxed renderer processes (AppContainer) need
    // read/execute on the runtime folder.
    for sid in ["*S-1-15-2-2", "*S-1-15-2-1"] {
        let _ = std::process::Command::new(hex_store::sysdir::sys32("icacls.exe"))
            .arg(&dir)
            .args(["/grant", &format!("{sid}:(OI)(CI)(RX)"), "/T", "/Q"])
            .creation_flags_no_window()
            .output();
    }
    log("WebView2 runtime ready");
    Ok(dir)
}

trait NoWindow {
    fn creation_flags_no_window(&mut self) -> &mut Self;
}
impl NoWindow for std::process::Command {
    fn creation_flags_no_window(&mut self) -> &mut Self {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            self.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        self
    }
}

/// A profile folder whose path has only Latin letters, for PCs with a non-Latin user name:
/// `%ProgramData%\HexLauncher\<user SID>\webview`, readable only by this user. `None` when the data root is plain already.
pub fn latin_profile_dir(dev: bool) -> Option<PathBuf> {
    let root = hex_store::Paths::default_root();
    if root.to_string_lossy().is_ascii() {
        return None;
    }
    let pd = std::env::var_os("ProgramData").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
    if !pd.to_string_lossy().is_ascii() {
        return None;
    }
    let sid = std::process::Command::new(hex_store::sysdir::sys32("whoami.exe"))
        .args(["/user", "/fo", "csv", "/nh"])
        .creation_flags_no_window()
        .output()
        .ok()
        .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().rsplit(',').next().map(|s| s.trim_matches('"').to_string()))
        .filter(|s| s.starts_with("S-1-") && s.is_ascii())?;
    let user_dir = pd.join("HexLauncher").join(&sid);
    if !user_dir.is_dir() {
        std::fs::create_dir_all(&user_dir).ok()?;
        // only this user and SYSTEM
        let _ = std::process::Command::new(hex_store::sysdir::sys32("icacls.exe"))
            .arg(&user_dir)
            .args(["/inheritance:r", "/grant:r", &format!("*{sid}:(OI)(CI)F"), "*S-1-5-18:(OI)(CI)F", "/Q"])
            .creation_flags_no_window()
            .output();
    }
    Some(user_dir.join(if dev { "webview-dev" } else { "webview" }))
}

// ---- download with a native progress window (the web window cannot be shown yet) ----

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;

/// Set when the window had to be created without the Chromium sandbox. Lives for this run only.
pub static SANDBOX_OFF: AtomicBool = AtomicBool::new(false);
static GOT: AtomicU64 = AtomicU64::new(0);
static TOTAL: AtomicU64 = AtomicU64::new(0);
static FINISHED: AtomicBool = AtomicBool::new(false);
static CANCEL: AtomicBool = AtomicBool::new(false);
static PHASE: Mutex<String> = Mutex::new(String::new());

fn ru() -> bool {
    crate::setup::system_language() == "ru"
}

fn set_phase(s: &str) {
    if let Ok(mut p) = PHASE.lock() {
        *p = s.to_string();
    }
}

/// The last guard in front of both installers, whatever the caller decided.
fn may_install() -> Result<(), String> {
    crate::webview_policy::forbidden().map_or(Ok(()), |why| Err(format!("not installing WebView2: {why}")))
}

/// Downloads the Fixed Version runtime with a progress window.
pub fn install_with_progress() -> Result<PathBuf, String> {
    may_install()?;
    with_progress(if ru() { "Загрузка WebView2 от Microsoft" } else { "Downloading WebView2 from Microsoft" }, || {
        install_inner(&|s| crate::diag::step(s))
    })
}

/// Installs or repairs the system (Evergreen) WebView2 Runtime with Microsoft's bootstrapper, with a progress window.
pub fn repair_with_progress() -> Result<(), String> {
    may_install()?;
    with_progress(if ru() { "Установка WebView2 от Microsoft" } else { "Installing WebView2 from Microsoft" }, repair_inner)
}

static TITLE: Mutex<String> = Mutex::new(String::new());

/// Runs `job` on a worker thread while a Windows progress dialog with "Cancel" is shown.
fn with_progress<T: Send + 'static>(title: &str, job: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    if let Ok(mut t) = TITLE.lock() {
        *t = title.to_string();
    }
    GOT.store(0, Ordering::SeqCst);
    TOTAL.store(0, Ordering::SeqCst);
    FINISHED.store(false, Ordering::SeqCst);
    CANCEL.store(false, Ordering::SeqCst);
    set_phase(if ru() { "Подключение к серверу Microsoft…" } else { "Connecting to Microsoft's server…" });
    let worker = std::thread::spawn(move || {
        let r = job();
        FINISHED.store(true, Ordering::SeqCst);
        r
    });
    show_progress_dialog();
    if !FINISHED.load(Ordering::SeqCst) {
        CANCEL.store(true, Ordering::SeqCst);
    }
    worker.join().unwrap_or_else(|_| Err("download thread failed".into()))
}

#[cfg(windows)]
#[allow(unsafe_code, reason = "Win32 task dialog")]
fn show_progress_dialog() {
    use windows_sys::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows_sys::Win32::UI::Controls::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::{SendMessageW, IDCANCEL};
    let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    unsafe extern "system" fn cb(hwnd: HWND, msg: u32, _w: WPARAM, _l: LPARAM, _d: isize) -> i32 {
        let msg = msg as i32;
        if msg == TDN_CREATED || msg == TDN_TIMER {
            if FINISHED.load(Ordering::SeqCst) {
                SendMessageW(hwnd, TDM_CLICK_BUTTON as u32, IDCANCEL as usize, 0);
                return 0;
            }
            let (got, total) = (GOT.load(Ordering::SeqCst), TOTAL.load(Ordering::SeqCst));
            let pct = (got * 100).checked_div(total).map_or(0, |v| v.min(100));
            SendMessageW(hwnd, TDM_SET_PROGRESS_BAR_POS as u32, pct as usize, 0);
            let phase = PHASE.lock().map(|p| p.clone()).unwrap_or_default();
            let text = if total > 0 && got < total { format!("{phase}\n{} / {} {}", got >> 20, total >> 20, if ru() { "МБ" } else { "MB" }) } else { phase };
            let w: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
            SendMessageW(hwnd, TDM_SET_ELEMENT_TEXT as u32, TDE_CONTENT as usize, w.as_ptr() as isize);
        }
        if msg == TDN_BUTTON_CLICKED && !FINISHED.load(Ordering::SeqCst) {
            CANCEL.store(true, Ordering::SeqCst);
        }
        0
    }
    let title = wide("Hex Launcher");
    let main = wide(&TITLE.lock().map(|t| t.clone()).unwrap_or_default());
    let content = wide(" \n ");
    // SAFETY: TASKDIALOGCONFIG is plain data; all-zero is a valid initial value.
    let mut cfg: TASKDIALOGCONFIG = unsafe { std::mem::zeroed() };
    cfg.cbSize = std::mem::size_of::<TASKDIALOGCONFIG>() as u32;
    cfg.dwFlags = TDF_SHOW_PROGRESS_BAR | TDF_CALLBACK_TIMER;
    cfg.dwCommonButtons = TDCBF_CANCEL_BUTTON;
    cfg.pszWindowTitle = title.as_ptr();
    cfg.pszMainInstruction = main.as_ptr();
    cfg.pszContent = content.as_ptr();
    cfg.pfCallback = Some(cb);
    cfg.cxWidth = 280;
    // SAFETY: `cfg` and the strings it points to outlive the call; the callback is `cb` below.
    unsafe {
        TaskDialogIndirect(&cfg, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
    }
}

#[cfg(not(windows))]
fn show_progress_dialog() {
    while !FINISHED.load(Ordering::SeqCst) {
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
}

/// Microsoft's Evergreen WebView2 bootstrapper (small; it downloads the runtime itself).
const BOOTSTRAPPER_URL: &str = "https://go.microsoft.com/fwlink/p/?LinkId=2124703";
#[cfg_attr(not(windows), allow(dead_code, reason = "WebView2 is Windows only"))]
const WEBVIEW2_APP: &str = "{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";

/// Version of the installed system (Evergreen) runtime, per-machine or per-user.
pub fn system_version() -> Option<String> {
    #[cfg(windows)]
    {
        use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY};
        let keys = [
            (HKEY_LOCAL_MACHINE, format!(r"SOFTWARE\Microsoft\EdgeUpdate\Clients\{WEBVIEW2_APP}")),
            (HKEY_CURRENT_USER, format!(r"Software\Microsoft\EdgeUpdate\Clients\{WEBVIEW2_APP}")),
        ];
        for (hive, path) in keys {
            if let Ok(k) = winreg::RegKey::predef(hive).open_subkey_with_flags(&path, KEY_READ | KEY_WOW64_32KEY) {
                if let Ok(v) = k.get_value::<String, _>("pv") {
                    if !v.is_empty() && v != "0.0.0.0" {
                        return Some(v);
                    }
                }
            }
        }
    }
    None
}

fn repair_inner() -> Result<(), String> {
    let b = base();
    std::fs::create_dir_all(&b).map_err(|e| e.to_string())?;
    set_phase(if ru() { "Скачивание установщика…" } else { "Downloading the installer…" });
    let exe = b.join("MicrosoftEdgeWebview2Setup.exe");
    let _ = std::fs::remove_file(&exe);
    HttpDownloader.download(BOOTSTRAPPER_URL, &exe, 20 * 1024 * 1024, &mut |got, total| {
        GOT.store(got, Ordering::SeqCst);
        TOTAL.store(total.unwrap_or(0), Ordering::SeqCst);
        !CANCEL.load(Ordering::SeqCst)
    })?;
    TOTAL.store(0, Ordering::SeqCst);
    // run only Microsoft-signed code
    let sig = std::process::Command::new(hex_store::sysdir::powershell())
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "$s = Get-AuthenticodeSignature -LiteralPath $env:HEX_SIG_FILE; \"$($s.Status)|$($s.SignerCertificate.Subject)\"",
        ])
        .env("HEX_SIG_FILE", &exe)
        .creation_flags_no_window()
        .output()
        .map_err(|e| e.to_string())?;
    let sig = String::from_utf8_lossy(&sig.stdout).trim().to_string();
    if !signature_ok(&sig) {
        let _ = std::fs::remove_file(&exe);
        return Err(format!("WebView2 installer signature check failed: {sig}"));
    }
    crate::diag::step("WebView2 bootstrapper downloaded and signed by Microsoft, installing");
    set_phase(if ru() { "Установка (1–3 минуты)…" } else { "Installing (1–3 minutes)…" });
    let mut child = std::process::Command::new(&exe).args(["/silent", "/install"]).spawn().map_err(|e| e.to_string())?;
    let start = std::time::Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
            break Some(s);
        }
        if CANCEL.load(Ordering::SeqCst) || start.elapsed() > std::time::Duration::from_secs(600) {
            let _ = child.kill();
            break None;
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
    };
    let _ = std::fs::remove_file(&exe);
    crate::diag::step(&format!("WebView2 bootstrapper exit {:?}, installed version {:?}", status.and_then(|s| s.code()), system_version()));
    match status {
        // 0 = installed; 0x8004xxxx-style codes (e.g. "already installed") still leave a runtime in place
        Some(_) if system_version().is_some() => Ok(()),
        Some(s) => Err(format!("WebView2 installer exit code {:?}", s.code())),
        None => Err("WebView2 installation cancelled or timed out".into()),
    }
}

/// `Valid|<subject>` from Get-AuthenticodeSignature: the status must be Valid and the subject exactly Microsoft's (a substring match
/// would accept any certificate that merely mentions it; audit L1).
fn signature_ok(sig: &str) -> bool {
    const SUBJECT: &str = "CN=Microsoft Corporation, O=Microsoft Corporation, L=Redmond, S=Washington, C=US";
    sig.strip_prefix("Valid|").is_some_and(|s| s.trim() == SUBJECT)
}

#[cfg(test)]
mod sig_tests {
    use super::signature_ok;
    #[test]
    fn only_microsofts_exact_subject_passes() {
        assert!(signature_ok("Valid|CN=Microsoft Corporation, O=Microsoft Corporation, L=Redmond, S=Washington, C=US"));
        assert!(!signature_ok("Valid|CN=Evil, O=Microsoft Corporation"));
        assert!(!signature_ok("Valid|CN=Microsoft Corporation, O=Microsoft Corporation, L=Redmond, S=Washington, C=US, E=x"));
        assert!(!signature_ok("NotSigned|CN=Microsoft Corporation, O=Microsoft Corporation, L=Redmond, S=Washington, C=US"));
        assert!(!signature_ok(""));
    }
}
