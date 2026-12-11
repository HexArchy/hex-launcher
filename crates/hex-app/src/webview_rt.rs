//! Fallback for PCs where the system WebView2 Runtime does not start (seen: 0x80080005 on every profile folder).
//! Microsoft's "Fixed Version" WebView2 Runtime is downloaded on request from Microsoft's own server (pinned URL,
//! checked against a fixed SHA-256 and Microsoft's Authenticode signature is on the files inside), unpacked into
//! `<data>\tools\webview2` and used through `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER`. Licence: Microsoft Software
//! License Terms for the WebView2 Runtime (Fixed Version), which allow distribution with an application.

use hex_store::components::{sha256_hex, Downloader, HttpDownloader};
use std::path::PathBuf;

pub const VERSION: &str = "159.0.4402.55";
const URL: &str = "https://msedge.sf.dl.delivery.mp.microsoft.com/filestreamingservice/files/23187849-6448-4ddb-a795-f73e2e5381e5/Microsoft.WebView2.FixedVersionRuntime.159.0.4402.55.x64.cab";
const SHA256: &str = "959cd7b6a485455e48c4434c8a91d41d35d2f46412ab4c9a75def82320be3fe4";
pub const DOWNLOAD_MB: u64 = 418; // 437 491 712 bytes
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
    std::env::set_var("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER", dir);
}

/// Downloads, verifies and unpacks the runtime (blocking, minutes). `log` receives progress lines.
pub fn install(log: &dyn Fn(&str)) -> Result<PathBuf, String> {
    let b = base();
    std::fs::create_dir_all(&b).map_err(|e| e.to_string())?;
    let cab = b.join("runtime.cab.part");
    let mut last = 0u64;
    HttpDownloader.download(URL, &cab, MAX_BYTES, &mut |got, total| {
        if got >= last + 50 * 1024 * 1024 {
            last = got;
            log(&format!("WebView2 download {} / {} MB", got >> 20, total.map(|t| t >> 20).unwrap_or(0)));
        }
        true
    })?;
    let sum = sha256_hex(&cab).map_err(|e| e.to_string())?;
    if sum != SHA256 {
        let _ = std::fs::remove_file(&cab);
        return Err(format!("WebView2 file check failed (sha256 {sum})"));
    }
    log("WebView2 download verified, unpacking");
    let out = std::process::Command::new("expand.exe")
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
        let _ = std::process::Command::new("icacls.exe")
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
