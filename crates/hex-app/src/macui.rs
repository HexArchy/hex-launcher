//! macOS: the open panel of hex-platform, run where AppKit wants it.

use hex_platform::macos_desk::{open_panel, Pick};
use std::path::PathBuf;
use tauri::AppHandle;

/// Shows the panel and waits for it. `None`: cancelled. Never call it on the main thread.
pub fn choose(app: &AppHandle, title: &str, what: Pick) -> Option<PathBuf> {
    let (tx, rx) = std::sync::mpsc::channel();
    let title = title.to_string();
    app.run_on_main_thread(move || {
        let _ = tx.send(open_panel(&title, what));
    })
    .ok()?;
    rx.recv().ok().flatten()
}
