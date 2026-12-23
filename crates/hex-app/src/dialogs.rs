//! The system's own dialogs and the clipboard of hex-platform, hung on the main window. Call them off the main thread.

use crate::platform;
use hex_platform::desk::{Files, Picture, Window};
use std::path::{Path, PathBuf};
use tauri::AppHandle;

fn with_window<T>(app: &AppHandle, f: impl FnOnce(&Window) -> T) -> T {
    #[cfg(windows)]
    let handle = tauri::Manager::get_webview_window(app, "main").and_then(|w| w.hwnd().ok()).map_or(0, |h| h.0 as isize);
    #[cfg(not(windows))]
    let handle = 0;
    f(&Window { handle, on_main: &|job| app.run_on_main_thread(job).is_ok() })
}

fn answer(r: hex_platform::Result<Option<PathBuf>>) -> Option<PathBuf> {
    r.unwrap_or_else(|e| {
        crate::diag::step(&format!("system dialog: {e}"));
        None
    })
}

/// `None`: cancelled, or this desktop has no dialog (the page does not offer it then).
pub fn pick_folder(app: &AppHandle, title: &str) -> Option<PathBuf> {
    with_window(app, |w| answer(platform::get().dialogs().pick_folder(w, title)))
}

pub fn pick_file(app: &AppHandle, title: &str, filter: &str, files: Files) -> Option<PathBuf> {
    with_window(app, |w| answer(platform::get().dialogs().pick_file(w, title, filter, files)))
}

pub fn can_copy() -> bool {
    platform::get().clipboard().support().is_usable()
}

pub fn copy_file(app: &AppHandle, path: &Path, picture: &dyn Fn() -> Option<Picture>) -> Result<(), String> {
    with_window(app, |w| platform::get().clipboard().copy_file(w, path, picture)).map_err(|e| e.to_string())
}
