//! Custom ("сторонние") games: add from a file, edit, remove, and the picture lookup by title.
//!
//! The file picker is the system "Open" dialog (no plugin); dropping an `.exe`, `.lnk` or `.url` on the window adds it too.
//! Nothing is run here. A custom game starts through the normal launch service (`commands::play_impl`).

use crate::state::AppState;
use hex_store::artlink::{self, Candidate};
use hex_store::custom::{self, Resolved};
use hex_store::steamart::{Fetcher, HttpFetcher};
use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter, Manager};

type CmdResult<T> = Result<T, String>;

fn err<E: std::fmt::Display>(e: E) -> String {
    let s = e.to_string();
    eprintln!("[hex] custom games: {s}");
    s
}

pub const EVENT_CUSTOM_DROP: &str = "custom-drop";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddResult {
    pub id: String,
    pub title: String,
    /// The same file was already in the library: nothing was added.
    pub existing: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DropResult {
    pub added: Vec<AddResult>,
    pub rejected: u32,
    /// Shortcuts with arguments: not added until the user has seen the command (`add_custom_game` with the path adds one).
    pub confirm: Vec<Preview>,
}

/// What a picked file will run: shown before it is added (audit L5).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub path: String,
    pub title: String,
    pub target: String,
    pub args: String,
}

/// Paths the user chose (file picker or a drop that needs a look): `add_custom_game` accepts only these, once (audit M3).
static GRANTED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

pub(crate) fn grant(path: &str) {
    let mut g = GRANTED.lock().unwrap_or_else(|e| e.into_inner());
    g.retain(|p| p != path);
    g.push(path.to_string());
    if g.len() > 64 {
        g.remove(0);
    }
}

/// Is this path granted? `consume` uses the grant up.
pub(crate) fn granted(path: &str, consume: bool) -> bool {
    let mut g = GRANTED.lock().unwrap_or_else(|e| e.into_inner());
    match g.iter().position(|p| p == path) {
        Some(i) => {
            if consume {
                g.remove(i);
            }
            true
        }
        None => false,
    }
}

/// Info for the game's edit screen.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomInfo {
    /// File shown on the edit screen (the picked file).
    pub file: String,
    /// `exe` or `uri`.
    pub kind: String,
}

/// Product name and file description from an exe's version resource.
#[cfg(windows)]
#[allow(unsafe_code, reason = "Win32 file-version query")]
pub(crate) fn version_strings(path: &Path) -> (Option<String>, Option<String>) {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: `wide` is NUL-terminated and outlives the calls; `buf` has the size the API reported.
    unsafe {
        let size = GetFileVersionInfoSizeW(wide.as_ptr(), std::ptr::null_mut());
        if size == 0 || size > 4 * 1024 * 1024 {
            return (None, None);
        }
        let mut buf = vec![0u8; size as usize];
        if GetFileVersionInfoW(wide.as_ptr(), 0, size, buf.as_mut_ptr().cast()) == 0 {
            return (None, None);
        }
        let query = |sub: &str| -> Option<(*const u16, u32)> {
            let q: Vec<u16> = sub.encode_utf16().chain([0]).collect();
            let (mut p, mut n) = (std::ptr::null_mut::<core::ffi::c_void>(), 0u32);
            (VerQueryValueW(buf.as_ptr().cast(), q.as_ptr(), &mut p, &mut n) != 0 && !p.is_null() && n > 0).then_some((p as *const u16, n))
        };
        // The file's own language and code page first, then US English Unicode.
        let lang = query("\\VarFileInfo\\Translation").filter(|(_, n)| *n >= 4).map(|(p, _)| {
            let (l, c) = (*p, *p.add(1));
            format!("{l:04x}{c:04x}")
        });
        let langs: Vec<String> = lang.into_iter().chain(["040904b0".to_string(), "040904e4".to_string(), "000004b0".to_string()]).collect();
        let get = |name: &str| -> Option<String> {
            for l in &langs {
                if let Some((p, n)) = query(&format!("\\StringFileInfo\\{l}\\{name}")) {
                    let s = std::slice::from_raw_parts(p, n as usize);
                    let s = String::from_utf16_lossy(s).trim_end_matches('\0').trim().to_string();
                    if !s.is_empty() {
                        return Some(s);
                    }
                }
            }
            None
        };
        (get("ProductName"), get("FileDescription"))
    }
}
#[cfg(not(windows))]
pub(crate) fn version_strings(_: &Path) -> (Option<String>, Option<String>) {
    (None, None)
}

fn is_game_file(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .is_some_and(|e| matches!(e.as_str(), "exe" | "lnk" | "url") || (cfg!(target_os = "macos") && e == "app"))
}

fn title_for(r: &Resolved) -> String {
    let exe = Path::new(&r.def.target);
    let (product, desc) = if r.def.is_exe() { version_strings(exe) } else { (None, None) };
    custom::guess_title(product.as_deref(), desc.as_deref(), if r.def.is_exe() { exe } else { Path::new(&r.name_hint) }, &r.name_hint)
}

/// Add one file. Re-runs the picture pass for a new game.
pub fn add_path(app: &AppHandle, path: &Path) -> CmdResult<AddResult> {
    let state = app.state::<AppState>();
    let resolved = custom::resolve_file(path, |p| p.is_file())?;
    let title = title_for(&resolved);
    let (id, existing) = state.store.lock().map_err(err)?.add_custom(&resolved, &title).map_err(err)?;
    let title = state.store.lock().map_err(err)?.title_of(&id).unwrap_or(title);
    let _ = crate::commands::emit_library_changed(app);
    if !existing {
        crate::state::rerun_art_passes(app);
    }
    Ok(AddResult { id, title, existing })
}

#[tauri::command]
pub async fn add_custom_game(app: AppHandle, path: String) -> CmdResult<AddResult> {
    if hex_store::is_unc(Path::new(&path)) || !granted(&path, true) {
        return Err("pick the file with the file picker or drop it on the window".into());
    }
    tauri::async_runtime::spawn_blocking(move || add_path(&app, Path::new(&path))).await.map_err(err)?
}

/// What a picked file will run (target and arguments), for the "are you sure" step. Only for granted paths.
#[tauri::command(async)]
pub fn preview_custom_game(path: String) -> CmdResult<Preview> {
    if hex_store::is_unc(Path::new(&path)) || !granted(&path, false) {
        return Err("pick the file with the file picker or drop it on the window".into());
    }
    preview_of(Path::new(&path))
}

fn preview_of(path: &Path) -> CmdResult<Preview> {
    let r = custom::resolve_file(path, |p| p.is_file())?;
    Ok(Preview { path: path.to_string_lossy().into_owned(), title: title_for(&r), target: r.def.target.clone(), args: r.def.args.join(" ") })
}

/// Files dropped on the window: every `.exe` / `.lnk` / `.url` becomes a game; the UI is told through [`EVENT_CUSTOM_DROP`].
/// A folder opens the review list of `folderscan` instead (the first one, when several are dropped).
pub fn on_drop(app: &AppHandle, paths: &[PathBuf]) {
    let (app, mut paths) = (app.clone(), paths.to_vec());
    std::thread::spawn(move || {
        if let Some(dir) = paths.iter().find(|p| !hex_store::is_unc(p) && !is_game_file(p) && p.is_dir()).cloned() {
            crate::folderscan::on_folder_drop(&app, &dir);
            paths.retain(|p| *p != dir);
            if paths.is_empty() {
                return;
            }
        }
        let mut out = DropResult { added: Vec::new(), rejected: 0, confirm: Vec::new() };
        for p in paths.iter().take(50) {
            // a shortcut with arguments waits for the user to see them
            if is_game_file(p) && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")) {
                if let Ok(pv) = preview_of(p) {
                    if !pv.args.trim().is_empty() {
                        grant(&pv.path);
                        out.confirm.push(pv);
                        continue;
                    }
                }
            }
            match is_game_file(p).then(|| add_path(&app, p)) {
                Some(Ok(r)) => out.added.push(r),
                _ => out.rejected += 1,
            }
        }
        let _ = app.emit(EVENT_CUSTOM_DROP, out);
    });
}

/// The Windows "Open" dialog for a game file. `None` when the user cancels.
#[tauri::command]
pub async fn pick_game_file(app: AppHandle, title: String, filter: String) -> CmdResult<Option<String>> {
    let picked = pick_file(&app, title, filter, Files::Games).await?;
    if let Some(p) = &picked {
        grant(p);
    }
    Ok(picked)
}

/// What the system dialog offers.
#[derive(Clone, Copy)]
pub(crate) enum Files {
    Games,
    Pictures,
}

pub(crate) async fn pick_file(app: &AppHandle, title: String, filter: String, files: Files) -> CmdResult<Option<String>> {
    #[cfg(windows)]
    let hwnd = app.get_webview_window("main").and_then(|w| w.hwnd().ok()).map(|h| h.0 as isize).unwrap_or(0);
    #[cfg(not(windows))]
    let hwnd = {
        let _ = app;
        0isize
    };
    tauri::async_runtime::spawn_blocking(move || open_dialog(hwnd, &title, &filter, files)).await.map_err(err)
}

#[cfg(windows)]
#[allow(unsafe_code, reason = "Win32 Open dialog")]
fn open_dialog(hwnd: isize, title: &str, filter: &str, files: Files) -> Option<String> {
    use windows_sys::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, OFN_DONTADDTORECENT, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NODEREFERENCELINKS, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };
    let clean = |s: &str| s.replace('\0', " ");
    // "label\0*.exe;*.lnk;*.url\0All files\0*.*\0\0"
    let mut f: Vec<u16> = Vec::new();
    let lbl = clean(filter);
    let kinds = match files {
        Files::Games => "*.exe;*.lnk;*.url",
        Files::Pictures => "*.png;*.jpg;*.jpeg;*.ico;*.icns",
    };
    for part in [lbl.as_str(), kinds, "All files (*.*)", "*.*"] {
        f.extend(part.encode_utf16());
        f.push(0);
    }
    f.push(0);
    let t: Vec<u16> = clean(title).encode_utf16().chain([0]).collect();
    let mut file = vec![0u16; 32768];
    // SAFETY: OPENFILENAMEW is plain data; all-zero is a valid initial value.
    let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = hwnd as _;
    ofn.lpstrFilter = f.as_ptr();
    ofn.nFilterIndex = 1;
    ofn.lpstrFile = file.as_mut_ptr();
    ofn.nMaxFile = file.len() as u32;
    ofn.lpstrTitle = t.as_ptr();
    // NODEREFERENCELINKS: a picked shortcut stays the shortcut (its target, arguments and folder are read by the app)
    ofn.Flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_HIDEREADONLY | OFN_DONTADDTORECENT | OFN_NODEREFERENCELINKS;
    // SAFETY: every pointer in `ofn` (filter, file buffer, title) points into a Vec that outlives the call; lStructSize is set.
    if unsafe { GetOpenFileNameW(&mut ofn) } == 0 {
        return None;
    }
    let n = file.iter().position(|c| *c == 0).unwrap_or(file.len());
    Some(String::from_utf16_lossy(&file[..n]))
}
/// macOS: the system Open panel through AppleScript (`choose file`), starting in /Applications. The title goes in as
/// `argv`, never into the script source. Cancel makes osascript fail: `None`.
#[cfg(target_os = "macos")]
fn open_dialog(_: isize, title: &str, _: &str, files: Files) -> Option<String> {
    let choose = match files {
        Files::Games => "set f to choose file with prompt (item 1 of argv) default location (POSIX file \"/Applications\") of type {\"com.apple.application-bundle\", \"public.unix-executable\", \"com.microsoft.windows-executable\", \"public.item\"}",
        Files::Pictures => "set f to choose file with prompt (item 1 of argv) of type {\"public.png\", \"public.jpeg\", \"com.apple.icns\", \"com.microsoft.ico\"}",
    };
    let out = std::process::Command::new("/usr/bin/osascript")
        .args(["-e", "on run argv", "-e", choose, "-e", "return POSIX path of f", "-e", "end run", &title.replace('\0', " ")])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let p = String::from_utf8_lossy(&out.stdout).trim().trim_end_matches('/').to_string();
    (!p.is_empty()).then_some(p)
}
#[cfg(not(any(windows, target_os = "macos")))]
fn open_dialog(_: isize, title: &str, filter: &str, files: Files) -> Option<String> {
    let kinds = match files {
        Files::Games => "*",
        Files::Pictures => "*.png *.jpg *.jpeg *.ico *.icns *.PNG *.JPG *.JPEG",
    };
    let clean = |s: &str| s.replace(['\0', '|'], " ");
    crate::folderpick::pick_file(&clean(title), &clean(filter), kinds).map(|p| p.to_string_lossy().into_owned())
}

/// Rename a custom game and/or point it at another file.
#[tauri::command(async)]
pub fn update_custom_game(app: AppHandle, id: String, title: Option<String>, path: Option<String>) -> CmdResult<()> {
    let state = app.state::<AppState>();
    let file = match path.as_deref().filter(|p| !p.trim().is_empty()) {
        Some(p) => {
            if hex_store::is_unc(Path::new(p)) || !granted(p, true) {
                return Err("pick the file with the file picker".into());
            }
            Some(custom::resolve_file(Path::new(p), |p| p.is_file())?)
        }
        None => None,
    };
    state.store.lock().map_err(err)?.update_custom(&id, title.as_deref(), file.as_ref()).map_err(err)?;
    crate::commands::emit_library_changed(&app)
}

/// Take a custom game out of the library (its file is never touched).
#[tauri::command(async)]
pub fn remove_custom_game(app: AppHandle, id: String) -> CmdResult<()> {
    let state = app.state::<AppState>();
    if state.launch.is_active(&id) {
        return Err("the game is running".into());
    }
    state.store.lock().map_err(err)?.remove_custom(&id).map_err(err)?;
    let _ = state.launch_opts.set(&id, Default::default());
    crate::commands::emit_library_changed(&app)
}

#[tauri::command(async)]
pub fn get_custom_info(state: tauri::State<'_, AppState>, id: String) -> CmdResult<CustomInfo> {
    let st = state.store.lock().map_err(err)?;
    let d = st.custom_def(&id).ok_or("not a custom game")?;
    Ok(CustomInfo { file: if d.source_file.is_empty() { d.target.clone() } else { d.source_file.clone() }, kind: d.kind.clone() })
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtChoice {
    /// Set when the title matched one Steam app exactly and the game was linked to it right now.
    pub linked: Option<u32>,
    /// The app the game's pictures come from at the moment (a link, or Hydra's own Steam id).
    pub current: Option<u32>,
    pub query: String,
    pub candidates: Vec<Candidate>,
    /// The search could not be made (no network).
    pub offline: bool,
}

/// Look for the game's pictures by title (or by `query`, typed by the user). With `auto`, an exact title match is linked at once;
/// otherwise the candidates (with small pictures) are returned for the pick screen.
#[tauri::command]
pub async fn art_candidates(app: AppHandle, id: String, query: Option<String>, auto: bool) -> CmdResult<ArtChoice> {
    let handle = app.clone();
    let r = tauri::async_runtime::spawn_blocking(move || {
        let state = handle.state::<AppState>();
        let (title, covers, link, g_id) = {
            let st = state.store.lock().map_err(err)?;
            let g = st.game(&id).ok_or("unknown game")?;
            (g.title.clone(), st.paths().covers(), st.art_link(&id), g.id)
        };
        let current = link
            .or_else(|| g_id.strip_prefix("hydra:").and_then(hex_sources::hydra::steam_appid))
            .or_else(|| g_id.strip_prefix("crossover:").and_then(hex_sources::bottles::steam_appid));
        let typed = query.as_deref().map(str::trim).filter(|q| !q.is_empty()).map(str::to_string);
        let q = typed.clone().unwrap_or(title);
        let f = HttpFetcher::new().map_err(err)?;
        let mut out = ArtChoice { linked: None, current, query: q.clone(), candidates: Vec::new(), offline: false };
        match artlink::search(&f, &q) {
            Ok(mut list) => {
                if let (true, None, Some(c)) = (auto, &typed, artlink::pick_exact(&q, &list)) {
                    let appid = c.appid;
                    state.store.lock().map_err(err)?.set_art_link(&id, Some(appid)).map_err(err)?;
                    out.linked = Some(appid);
                    out.current = Some(appid);
                } else {
                    artlink::cache_images(&f as &dyn Fetcher, &covers.join("candidates"), &mut list);
                    out.candidates = list;
                    if auto && typed.is_none() {
                        state.store.lock().map_err(err)?.mark_link_tried(&id);
                    }
                }
            }
            Err(_) => out.offline = true,
        }
        Ok::<_, String>(out)
    })
    .await
    .map_err(err)??;
    if r.linked.is_some() {
        crate::state::rerun_art_passes(&app);
        let _ = crate::commands::emit_library_changed(&app);
    }
    Ok(r)
}

/// Use the pictures of this Steam app for the game (`None`: back to automatic).
#[tauri::command(async)]
pub fn set_art_link(app: AppHandle, id: String, appid: Option<u32>) -> CmdResult<()> {
    let state = app.state::<AppState>();
    state.store.lock().map_err(err)?.set_art_link(&id, appid.filter(|a| *a > 0)).map_err(err)?;
    crate::state::rerun_art_passes(&app);
    crate::commands::emit_library_changed(&app)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_games_files_are_accepted_from_a_drop() {
        assert!(is_game_file(Path::new(r"C:\a\Game.EXE")));
        assert!(is_game_file(Path::new(r"C:\a\Game.lnk")));
        assert!(is_game_file(Path::new(r"C:\a\Game.url")));
        assert!(!is_game_file(Path::new(r"C:\a\Game.zip")));
        assert!(!is_game_file(Path::new(r"C:\a\Game")));
    }

    #[cfg(windows)]
    #[test]
    fn version_info_of_a_system_program() {
        let (product, desc) = version_strings(Path::new(r"C:\Windows\System32\notepad.exe"));
        assert!(product.is_some() || desc.is_some());
        assert_eq!(version_strings(Path::new(r"C:\no\such.exe")), (None, None));
    }
}
