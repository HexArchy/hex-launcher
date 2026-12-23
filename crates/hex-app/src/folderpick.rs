//! The system's "choose a folder" dialog. `None` when the user cancels.

use std::path::PathBuf;

/// What the dialog hangs on: the main window's handle on Windows, the app on macOS, nothing on Linux.
#[cfg(target_os = "macos")]
pub type Owner = tauri::AppHandle;
#[cfg(not(target_os = "macos"))]
pub type Owner = isize;

pub fn owner(app: &tauri::AppHandle) -> Owner {
    #[cfg(windows)]
    return tauri::Manager::get_webview_window(app, "main").and_then(|w| w.hwnd().ok()).map_or(0, |h| h.0 as isize);
    #[cfg(target_os = "macos")]
    return app.clone();
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = app;
        0
    }
}

#[cfg(windows)]
#[allow(unsafe_code, reason = "Win32 folder dialog")]
pub fn pick_folder(hwnd: isize, title: &str) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::System::Ole::{OleInitialize, OleUninitialize};
    use windows_sys::Win32::UI::Shell::{SHBrowseForFolderW, SHGetPathFromIDListEx, BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW};
    const LONG: usize = 32768;
    let t: Vec<u16> = title.replace('\0', " ").encode_utf16().chain([0]).collect();
    let mut name = [0u16; 260];
    let mut path = vec![0u16; LONG];
    // SAFETY: BROWSEINFOW is plain data (all-zero is valid); `t`, `name` (MAX_PATH, as the API asks) and `path` (its length is
    // passed) outlive the calls; the returned list is freed once; OLE is released only when its start succeeded on this thread.
    let ok = unsafe {
        let ole = OleInitialize(std::ptr::null()) >= 0;
        let mut b: BROWSEINFOW = std::mem::zeroed();
        b.hwndOwner = hwnd as _;
        b.pszDisplayName = name.as_mut_ptr();
        b.lpszTitle = t.as_ptr();
        b.ulFlags = BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE;
        let list = SHBrowseForFolderW(&b);
        let ok = !list.is_null() && SHGetPathFromIDListEx(list, path.as_mut_ptr(), LONG as u32, 0) != 0;
        CoTaskMemFree(list.cast());
        if ole {
            OleUninitialize();
        }
        ok
    };
    let n = path.iter().position(|c| *c == 0).unwrap_or(0);
    (ok && n > 0).then(|| PathBuf::from(std::ffi::OsString::from_wide(&path[..n])))
}

#[cfg(target_os = "macos")]
pub fn pick_folder(app: Owner, title: &str) -> Option<PathBuf> {
    crate::macui::choose(&app, title, hex_platform::macos_desk::Pick::Folder)
}

/// Linux: the desktop's own dialog helper, GNOME's or KDE's.
#[cfg(not(any(windows, target_os = "macos")))]
pub fn pick_folder(_: isize, title: &str) -> Option<PathBuf> {
    let title = title.replace('\0', " ");
    let has = |p: &str| std::path::Path::new(p).is_file();
    if has("/usr/bin/zenity") {
        return picked(std::process::Command::new("/usr/bin/zenity").args(["--file-selection", "--directory"]).arg(format!("--title={title}")));
    }
    has("/usr/bin/kdialog").then(|| picked(std::process::Command::new("/usr/bin/kdialog").args(["--title", &title, "--getexistingdirectory"]))).flatten()
}

/// The same helpers for one file. `kinds`: patterns with spaces between them.
#[cfg(not(any(windows, target_os = "macos")))]
pub fn pick_file(title: &str, label: &str, kinds: &str) -> Option<PathBuf> {
    let has = |p: &str| std::path::Path::new(p).is_file();
    if has("/usr/bin/zenity") {
        let filter = format!("--file-filter={label} | {kinds}");
        return picked(std::process::Command::new("/usr/bin/zenity").arg("--file-selection").arg(format!("--title={title}")).arg(filter));
    }
    let home = std::env::var_os("HOME").unwrap_or_else(|| "/".into());
    has("/usr/bin/kdialog")
        .then(|| picked(std::process::Command::new("/usr/bin/kdialog").args(["--title", title, "--getopenfilename"]).arg(home).arg(kinds)))
        .flatten()
}

#[cfg(not(any(windows, target_os = "macos")))]
fn picked(c: &mut std::process::Command) -> Option<PathBuf> {
    let out = c.output().ok().filter(|o| o.status.success())?;
    let s = String::from_utf8(out.stdout).ok()?;
    let s = s.trim_end_matches(['\n', '\r']);
    (!s.is_empty()).then(|| PathBuf::from(s))
}
