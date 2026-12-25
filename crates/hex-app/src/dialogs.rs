//! The system's own dialogs and the clipboard of hex-platform, hung on the main window. Call them off the main thread.

use crate::platform;
use hex_platform::desk::{Files, Picture, Window};
use hex_platform::gamefiles;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, MutexGuard, PoisonError};
use tauri::{AppHandle, Emitter};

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

fn has_dialog() -> bool {
    platform::get().dialogs().support().is_usable()
}

/// `None`: cancelled. Without a dialog of the system the page asks, and so it does for a choice made with a controller (`own`), which
/// cannot work the system's.
pub fn pick_folder(app: &AppHandle, title: &str, own: bool) -> Option<PathBuf> {
    if own || !has_dialog() {
        return ask_page(app, title, None);
    }
    with_window(app, |w| answer(platform::get().dialogs().pick_folder(w, title)))
}

pub fn pick_file(app: &AppHandle, title: &str, filter: &str, files: Files, own: bool) -> Option<PathBuf> {
    if own || !has_dialog() {
        return ask_page(app, title, Some(files));
    }
    with_window(app, |w| answer(platform::get().dialogs().pick_file(w, title, filter, files)))
}

pub fn can_copy() -> bool {
    platform::get().clipboard().support().is_usable()
}

pub fn copy_file(app: &AppHandle, path: &Path, picture: &dyn Fn() -> Option<Picture>) -> Result<(), String> {
    with_window(app, |w| platform::get().clipboard().copy_file(w, path, picture)).map_err(|e| e.to_string())
}

pub fn copy_text(app: &AppHandle, text: &str) -> Result<(), String> {
    with_window(app, |w| platform::get().clipboard().copy_text(w, text)).map_err(|e| e.to_string())
}

// ---- a choice in the page -------------------------------------------------------------------------------------------------------------
//
// Where the system has no dialog (Steam Deck's Game Mode, a desktop without portals), the page shows a list of folders that works with a
// controller alone, and so it does for a choice made with a controller (`own`). The callers above do not notice: they wait for
// the answer as they wait for a dialog. The page may look at folders only while such a question is open.

const EVENT_PICK: &str = "pick-path";

struct Question {
    answer: Sender<Option<PathBuf>>,
    /// `None`: a folder is wanted.
    files: Option<Files>,
}

static QUESTION: Mutex<Option<Question>> = Mutex::new(None);

fn question() -> MutexGuard<'static, Option<Question>> {
    QUESTION.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Debug, Clone, Serialize)]
struct Ask {
    title: String,
    folder: bool,
}

fn ask_page(app: &AppHandle, title: &str, files: Option<Files>) -> Option<PathBuf> {
    let (answer, rx) = channel();
    // an older question ends here: its sender goes away, which reads as "cancelled"
    *question() = Some(Question { answer, files });
    app.emit(EVENT_PICK, Ask { title: title.into(), folder: files.is_none() }).ok()?;
    rx.recv().ok().flatten()
}

#[derive(Debug, Default, Clone, Serialize, PartialEq)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
}

#[derive(Debug, Default, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Listing {
    /// `None`: the start list (home folder and drives).
    pub path: Option<PathBuf>,
    pub parent: Option<PathBuf>,
    pub folders: Vec<Entry>,
    pub files: Vec<Entry>,
}

fn entry(path: PathBuf) -> Entry {
    let name = path.file_name().map_or_else(|| path.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned());
    Entry { name, path }
}

fn wanted(p: &Path, files: Files) -> bool {
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
    match files {
        Files::Games => gamefiles::game_kinds().contains(&ext.as_str()) || gamefiles::runnable(p),
        Files::Pictures => matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "ico" | "icns"),
        Files::Addons => ext == "hexaddon",
    }
}

/// One folder, without hidden entries. A folder that cannot be read is an empty one.
fn list(dir: &Path, files: Option<Files>) -> Listing {
    const MOST: usize = 500;
    let mut out = Listing { path: Some(dir.into()), parent: dir.parent().map(Into::into), ..Default::default() };
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if e.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if p.is_dir() {
            out.folders.push(entry(p));
        } else if files.is_some_and(|f| wanted(&p, f)) {
            out.files.push(entry(p));
        }
    }
    for v in [&mut out.folders, &mut out.files] {
        v.sort_by_key(|e| e.name.to_lowercase());
        v.truncate(MOST);
    }
    out
}

fn start() -> Listing {
    let mut folders: Vec<Entry> = platform::get().paths().home_dir().map(entry).into_iter().collect();
    for d in platform::get().system().drives().unwrap_or_default() {
        if let Some(m) = d.mounts.first().filter(|_| d.ready) {
            folders.push(Entry { name: if d.label.is_empty() { d.name.clone() } else { d.label.clone() }, path: m.clone() });
        }
    }
    Listing { folders, ..Default::default() }
}

#[tauri::command(async)]
pub fn path_list(dir: Option<PathBuf>) -> Result<Listing, String> {
    let files = question().as_ref().ok_or("nothing is being chosen")?.files;
    Ok(match dir.filter(|d| d.is_absolute()) {
        Some(d) => list(&d, files),
        None => start(),
    })
}

/// `None`: cancelled.
#[tauri::command]
pub fn path_picked(path: Option<PathBuf>) {
    if let Some(q) = question().take() {
        let _ = q.answer.send(path.filter(|p| p.is_absolute()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_png_for_the_linux_clipboard_is_a_real_one() {
        use hex_platform::desk::{png_of, Picture};
        // more than one block of 65535 bytes
        let (width, height) = (301, 97);
        let rgb: Vec<u8> = (0..width * height * 3).map(|i| (i * 7 % 251) as u8).collect();
        let png = png_of(&Picture { rgb: rgb.clone(), width, height }).unwrap();
        let back = hex_store::images::decode_bytes(&png).unwrap().to_rgb8();
        assert_eq!((back.width() as usize, back.height() as usize), (width, height));
        assert!(back.into_raw() == rgb);
        assert!(png_of(&Picture { rgb: vec![0; 5], width: 2, height: 1 }).is_none() && png_of(&Picture { rgb: vec![], width: 0, height: 0 }).is_none());
    }

    #[test]
    fn a_folder_shows_folders_and_only_the_wanted_files() {
        let d = std::env::temp_dir().join(format!("hex-pathlist-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("Games")).unwrap();
        std::fs::create_dir_all(d.join(".cache")).unwrap();
        for f in ["b.PNG", "notes.txt", "Hades.url", "clock.HexAddon", "clock.zip"] {
            std::fs::write(d.join(f), "x").unwrap();
        }
        let names = |v: &[Entry]| v.iter().map(|e| e.name.clone()).collect::<Vec<_>>();
        let l = list(&d, None);
        assert_eq!((names(&l.folders), l.files.len(), l.parent.as_deref()), (vec!["Games".to_string()], 0, d.parent()));
        assert_eq!(names(&list(&d, Some(Files::Pictures)).files), ["b.PNG"]);
        assert_eq!(names(&list(&d, Some(Files::Games)).files), ["Hades.url"]);
        assert_eq!(names(&list(&d, Some(Files::Addons)).files), ["clock.HexAddon"]);
        assert!(path_list(None).is_err(), "nothing was asked");
        let _ = std::fs::remove_dir_all(&d);
    }
}
