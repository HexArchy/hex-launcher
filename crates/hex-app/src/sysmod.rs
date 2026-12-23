//! System features: caches, diagnostics, backup of settings and wishlist, wallpapers, notification centre, profiles,
//! per-game display settings, tray. Pure (tested) helpers come first, Tauri commands below.

use crate::display::{self, Pref};
use crate::notify::NoteList;
use crate::state::AppState;
use hex_core::Settings;
use hex_shop::ShopBackup;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter, Manager, State};

type CmdResult<T> = Result<T, String>;

fn err<E: std::fmt::Display>(e: E) -> String {
    let s = e.to_string();
    eprintln!("[hex] command error: {s}");
    s
}

/// Shared by every profile: backups, diagnostics, the restore record of the display.
pub fn base_root() -> PathBuf {
    hex_store::Paths::default_root()
}

fn backups_dir() -> PathBuf {
    base_root().join("backups")
}

// ---- sizes and caches ---------------------------------------------------------------------------------------------------------

pub fn dir_size(p: &Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(p) else { return std::fs::metadata(p).map(|m| if m.is_file() { m.len() } else { 0 }).unwrap_or(0) };
    rd.flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => dir_size(&e.path()),
            Ok(t) if t.is_file() => e.metadata().map(|m| m.len()).unwrap_or(0),
            _ => 0, // links are never followed
        })
        .sum()
}

/// The "store cache": downloaded store pages, prices and search answers (`shop`, without the wishlist file) plus the details
/// cache. Never the wishlist, targets, ignored games or notifications.
pub fn store_cache_paths(root: &Path) -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(rd) = std::fs::read_dir(root.join("shop")) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with("wishlist.json") {
                continue;
            }
            v.push(e.path());
        }
    }
    v.push(root.join("store-cache"));
    v
}

fn remove_any(p: &Path) {
    // A link is removed itself, never followed.
    match std::fs::symlink_metadata(p) {
        Ok(m) if m.is_dir() => {
            let _ = std::fs::remove_dir_all(p);
        }
        Ok(_) => {
            let _ = std::fs::remove_file(p);
        }
        Err(_) => {}
    }
}

pub fn store_cache_size(root: &Path) -> u64 {
    store_cache_paths(root).iter().map(|p| dir_size(p)).sum()
}

pub fn clear_store_cache(root: &Path) {
    for p in store_cache_paths(root) {
        remove_any(&p);
    }
}

// ---- backup file ----------------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BackupFile {
    pub app: String,
    pub version: String,
    pub created_at: i64,
    pub settings: Option<Settings>,
    pub shop: Option<ShopBackup>,
    pub display: BTreeMap<String, Pref>,
}

impl Default for BackupFile {
    fn default() -> Self {
        BackupFile { app: "hex-launcher".into(), version: String::new(), created_at: 0, settings: None, shop: None, display: BTreeMap::new() }
    }
}

pub const BACKUP_MAX_BYTES: usize = 4 * 1024 * 1024;

/// Machine-specific parts of the settings are not carried over: the autostart entry and the wallpaper path.
pub fn portable_settings(mut s: Settings) -> Settings {
    s.wallpaper = None;
    s.autostart = false;
    s
}

/// Applies imported settings onto the current ones. The machine-specific parts and the "wizard done" flag stay as they are.
pub fn merge_imported(cur: &Settings, imported: Settings) -> Settings {
    let mut s = imported.clamped();
    s.autostart = cur.autostart;
    s.wallpaper = cur.wallpaper.clone();
    s.setup_done = cur.setup_done;
    s
}

pub fn parse_backup(bytes: &[u8]) -> Result<BackupFile, String> {
    if bytes.len() > BACKUP_MAX_BYTES {
        return Err("backup file too large".into());
    }
    let f: BackupFile = serde_json::from_slice(bytes).map_err(|_| "not a Hex Launcher backup".to_string())?;
    if f.app != "hex-launcher" {
        return Err("not a Hex Launcher backup".into());
    }
    Ok(f)
}

/// A plain file name of ours inside the backups folder: no folders, no tricks.
pub fn valid_backup_name(n: &str) -> bool {
    n.len() <= 80 && n.starts_with("hex-backup-") && n.ends_with(".json") && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.' || c == '_')
}

fn stamp(at: i64) -> String {
    // yyyymmdd-hhmmss in UTC, without a date crate
    let days = at.div_euclid(86400);
    let secs = at.rem_euclid(86400);
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}{m:02}{d:02}-{:02}{:02}{:02}", secs / 3600, secs % 3600 / 60, secs % 60)
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (y + (m <= 2) as i64, m, d)
}

/// Hides the user's name in paths and text of a report.
pub fn redact(s: &str, home: &str, user: &str) -> String {
    let mut out = s.to_string();
    if !home.is_empty() {
        out = out.replace(home, "%USERPROFILE%").replace(&home.replace('\\', "/"), "%USERPROFILE%");
    }
    if user.len() >= 3 {
        out = out.replace(user, "<user>");
    }
    out
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupEntry {
    pub name: String,
    pub at: i64,
    pub size: u64,
}

fn list_backups_in(dir: &Path) -> Vec<BackupEntry> {
    let mut v: Vec<BackupEntry> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let m = e.metadata().ok()?;
            (valid_backup_name(&name) && m.is_file()).then(|| BackupEntry {
                at: m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0),
                size: m.len(),
                name,
            })
        })
        .collect();
    v.sort_by(|a, b| b.at.cmp(&a.at).then(b.name.cmp(&a.name)));
    v.truncate(8);
    v
}

// ---- notification text for the Windows toast -----------------------------------------------------------------------------------

pub fn toast_text(ru: bool, kind: &str, title: &str, body: &str) -> (String, String) {
    match (kind, ru) {
        ("price", true) => ("Цена достигла цели".into(), format!("{title}: {body}")),
        ("price", false) => ("Price target reached".into(), format!("{title}: {body}")),
        ("free", true) => ("Бесплатная игра".into(), title.to_string()),
        ("free", false) => ("Free game".into(), title.to_string()),
        ("found", true) => ("Найдены новые игры".into(), if body.is_empty() { title.to_string() } else { format!("{title} и ещё {body}") }),
        ("found", false) => ("New games found".into(), if body.is_empty() { title.to_string() } else { format!("{title} and {body} more") }),
        ("folder", true) => ("Новые игры в вашей папке".into(), if body.is_empty() { title.to_string() } else { format!("{title} и ещё {body}") }),
        ("folder", false) => ("New games in your folder".into(), if body.is_empty() { title.to_string() } else { format!("{title} and {body} more") }),
        ("update", true) => ("Доступно обновление".into(), format!("Hex Launcher {title}")),
        _ => ("Update available".into(), format!("Hex Launcher {title}")),
    }
}

// ---- announce ---------------------------------------------------------------------------------------------------------------

fn ui_ru(app: &AppHandle) -> bool {
    let lang = app.state::<AppState>().store.lock().map(|s| s.settings().language).unwrap_or_default();
    match lang.as_str() {
        "ru" => true,
        "en" => false,
        _ => crate::setup::system_language() == "ru",
    }
}

/// Adds a note to the centre, tells the UI, and shows a toast if enabled, the window is not in front and no game runs.
pub fn announce(app: &AppHandle, kind: &str, key: &str, title: &str, body: &str) {
    let st = app.state::<AppState>();
    let Some(note) = st.notes.push(kind, key, title, body, hex_store::now_unix()) else { return };
    let _ = app.emit("notes-changed", st.notes.list().unread);
    let toast_on = st.shop.settings().notify_toast;
    let in_front = app
        .get_webview_window("main")
        .map(|w| w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false) && !w.is_minimized().unwrap_or(false))
        .unwrap_or(false);
    // a running game is never interrupted; the note waits in the centre
    if toast_on && !in_front && !st.launch.any_active() {
        let (t, b) = toast_text(ui_ru(app), &note.kind, &note.title, &note.body);
        let _ = crate::platform::get().notifier().notify(&t, &b);
    }
}

// ---- tray / window behaviour ------------------------------------------------------------------------------------------------

/// Mirrors `settings.tray` so the window's close handler never needs the store lock.
pub static TRAY_ON: AtomicBool = AtomicBool::new(false);

const TRAY_ID: &str = "hex-tray";

/// Set by `set_webview_visible`, read by the background-mode supervisor.
pub static WEBVIEW_HIDDEN: AtomicBool = AtomicBool::new(false);

/// WebView2 does not notice that its host window was hidden (tray) and keeps drawing at the monitor's refresh rate.
/// Telling the controller makes the page `hidden`, which stops frames and animation timers.
#[allow(unsafe_code, reason = "WebView2 COM call")]
pub fn set_webview_visible(w: &tauri::WebviewWindow, visible: bool) {
    WEBVIEW_HIDDEN.store(!visible, Ordering::SeqCst);
    #[cfg(windows)]
    // SAFETY: runs on the UI thread with the live WebView2 controller; SetIsVisible takes a plain bool.
    let _ = w.with_webview(move |wv| unsafe {
        let _ = wv.controller().SetIsVisible(visible);
    });
    #[cfg(not(windows))]
    let _ = w;
}

pub fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        set_webview_visible(&w, true);
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// Whether `shutdown_cleanup` has run. Held for the whole cleanup, so a second caller (window close racing the Exit event)
/// waits until it is finished.
static CLEANED: std::sync::Mutex<bool> = std::sync::Mutex::new(false);

/// The process stays alive although it was cleaned up to end: the update installer did not start (the user said no to the
/// Windows permission question). Without this no game would start any more, the window and the tray icon would stay gone and
/// the real exit would save nothing.
pub fn undo_shutdown(app: &AppHandle) {
    {
        let mut done = CLEANED.lock().unwrap_or_else(|e| e.into_inner());
        if !std::mem::take(&mut *done) {
            return;
        }
    }
    let Some(st) = app.try_state::<AppState>() else { return };
    st.launch.resume();
    let settings = st.store.lock().map(|s| s.settings()).unwrap_or_default();
    crate::haptics::configure(&settings);
    let a = app.clone();
    let _ = app.run_on_main_thread(move || {
        if settings.tray {
            sync_tray(&a, true);
        }
        show_main(&a);
    });
}

/// Everything that must happen before the process ends, however it ends (quit, `--close`, profile switch, update, window
/// gone): a running game is recorded as a session, unsaved library changes are written, the display and the pad go back.
/// Runs once; later calls do nothing.
pub fn shutdown_cleanup(app: &AppHandle) {
    let mut done = CLEANED.lock().unwrap_or_else(|e| e.into_inner());
    if *done {
        return;
    }
    *done = true;
    crate::saves::wait_for_restore(std::time::Duration::from_secs(20));
    if let Some(st) = app.try_state::<AppState>() {
        if st.launch.any_active() {
            crate::diag::step("closing while a game is running: its session is recorded, the display is given back");
        }
        if !st.launch.shutdown_and_wait(std::time::Duration::from_secs(2)) {
            crate::diag::step("game tracker did not finish in time");
        }
        // clicks the flusher has not written yet
        match st.store.lock().map(|s| s.flush()) {
            Ok(Err(e)) => crate::diag::step(&format!("library save on exit failed: {e}")),
            Err(_) => crate::diag::step("library save on exit skipped: store lock poisoned"),
            Ok(Ok(_)) => {}
        }
    }
    restore_display();
    crate::haptics::shutdown();
}

pub fn quit(app: &AppHandle) {
    shutdown_cleanup(app);
    app.exit(0);
}

pub fn sync_tray(app: &AppHandle, on: bool) {
    TRAY_ON.store(on, Ordering::SeqCst);
    if !on {
        let had = app.remove_tray_by_id(TRAY_ID).is_some();
        // The window may be hidden, so never leave the app without a way to reach it.
        if had {
            show_main(app);
        }
        return;
    }
    if app.tray_by_id(TRAY_ID).is_some() {
        return;
    }
    let ru = ui_ru(app);
    let (open_l, quit_l) = if ru { ("Открыть Hex Launcher", "Выйти") } else { ("Open Hex Launcher", "Quit") };
    let build = || -> tauri::Result<()> {
        use tauri::menu::{Menu, MenuItem};
        use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
        let open = MenuItem::with_id(app, "open", open_l, true, None::<&str>)?;
        let quit_item = MenuItem::with_id(app, "quit", quit_l, true, None::<&str>)?;
        let menu = Menu::with_items(app, &[&open, &quit_item])?;
        let mut b = TrayIconBuilder::with_id(TRAY_ID).tooltip("Hex Launcher").menu(&menu).show_menu_on_left_click(cfg!(target_os = "macos"));
        if let Some(icon) = app.default_window_icon() {
            b = b.icon(icon.clone());
        }
        b.on_menu_event(|app, ev| match ev.id().as_ref() {
            "open" => show_main(app),
            "quit" => quit(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, ev| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                // in the menu bar a click opens the menu
                if !cfg!(target_os = "macos") {
                    show_main(tray.app_handle());
                }
            }
        })
        .build(app)?;
        Ok(())
    };
    if let Err(e) = build() {
        crate::diag::step(&format!("tray icon failed: {e}"));
        // Without an icon the window must not hide, so tray mode is off in effect.
        TRAY_ON.store(false, Ordering::SeqCst);
    }
}

// ---- display ----------------------------------------------------------------------------------------------------------------

pub fn restore_display() {
    if let Ok(mut c) = display::global(&base_root()).lock() {
        if c.restore() {
            crate::diag::step("display restored");
        }
    }
}

enum DisplayJob {
    Apply(String, display::Pref),
    Restore(String),
}

/// One worker runs display jobs in event order, so a quick Stopped can never overtake its Launching.
fn display_worker() -> &'static std::sync::Mutex<std::sync::mpsc::Sender<DisplayJob>> {
    static W: std::sync::OnceLock<std::sync::Mutex<std::sync::mpsc::Sender<DisplayJob>>> = std::sync::OnceLock::new();
    W.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<DisplayJob>();
        std::thread::spawn(move || {
            for job in rx {
                let Ok(mut c) = display::global(&base_root()).lock() else { continue };
                match job {
                    DisplayJob::Apply(id, pref) => {
                        // Another game's changes are active: leave them, they are given back when it stops.
                        if c.active_game().is_some_and(|g| g != id) {
                            continue;
                        }
                        if c.apply(&id, &pref) {
                            crate::diag::step(&format!("display changed for {id}"));
                        }
                    }
                    DisplayJob::Restore(id) => {
                        // Only the game that changed it gives it back.
                        if c.active_game().as_deref() == Some(id.as_str()) && c.restore() {
                            crate::diag::step(&format!("display restored after {id}"));
                        }
                    }
                }
            }
        });
        std::sync::Mutex::new(tx)
    })
}

fn display_job(job: DisplayJob) {
    if let Ok(tx) = display_worker().lock() {
        let _ = tx.send(job);
    }
}

/// Called with the launcher's game-state events. The display change is applied when the launch starts, so a game can
/// briefly see the old mode before it switches (known, and the feature is opt-in).
pub fn on_game_state(app: &AppHandle, id: &str, state: hex_core::GameRunState) {
    use hex_core::GameRunState::*;
    match state {
        Launching => {
            let pref = app.state::<AppState>().display_prefs.get(id).filter(|p| !p.is_empty());
            if let Some(pref) = pref {
                display_job(DisplayJob::Apply(id.to_string(), pref));
            }
        }
        Stopped => display_job(DisplayJob::Restore(id.to_string())),
        Running => {}
    }
}

// ---- commands: caches / diagnostics / backup ------------------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheInfo {
    pub store_bytes: u64,
    pub art_bytes: u64,
}

fn cache_info_now(state: &AppState) -> CmdResult<CacheInfo> {
    let st = state.store.lock().map_err(err)?;
    let art_bytes = st.art_cache_files().iter().map(|p| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0)).sum();
    let root = st.paths().root.clone();
    drop(st);
    Ok(CacheInfo { store_bytes: store_cache_size(&root), art_bytes })
}

#[tauri::command]
pub async fn cache_info(app: AppHandle) -> CmdResult<CacheInfo> {
    tauri::async_runtime::spawn_blocking(move || cache_info_now(&app.state::<AppState>())).await.map_err(err)?
}

/// `kind` is "store" (prices, store pages, search answers) or "art" (downloaded and enhanced pictures, fetched again
/// afterwards). The wishlist, target prices, collections and other user data stay.
#[tauri::command]
pub async fn clear_cache(app: AppHandle, kind: String) -> CmdResult<CacheInfo> {
    let a = app.clone();
    let is_art = kind == "art";
    let info = tauri::async_runtime::spawn_blocking(move || {
        let state = a.state::<AppState>();
        match kind.as_str() {
            "store" => {
                let root = state.store.lock().map_err(err)?.paths().root.clone();
                clear_store_cache(&root);
            }
            "art" => {
                state.art.stop_and_wait(std::time::Duration::from_secs(10));
                let files = {
                    let mut st = state.store.lock().map_err(err)?;
                    let files = st.art_cache_files();
                    st.clear_art().map_err(err)?;
                    files
                };
                for f in files {
                    let _ = std::fs::remove_file(f);
                }
                state.art.resume();
            }
            _ => return Err("unknown cache".to_string()),
        }
        cache_info_now(&state)
    })
    .await
    .map_err(err)??;
    if is_art {
        // The art passes run once per start, so allow them again to refill the cache.
        let _ = crate::commands::emit_library_changed(&app);
        crate::state::rerun_art_passes(&app);
    }
    Ok(info)
}

fn reveal(path: &Path) {
    let _ = crate::platform::get().launcher().reveal(path);
}

fn open_dir(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    let _ = crate::platform::get().launcher().open_path(dir);
}

fn log_tail(n: usize) -> String {
    let p = base_root().join("logs").join("startup.log");
    let text = std::fs::read_to_string(p).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

fn os_line() -> String {
    crate::platform::get().system().os_line()
}

/// A text file the user can attach to a bug report: versions, counts, settings, the end of the log. No game list, names or
/// account details, and the user name in paths is replaced.
#[tauri::command]
pub async fn export_diagnostics(app: AppHandle) -> CmdResult<String> {
    tauri::async_runtime::spawn_blocking(move || {
        let out = diagnostics_text(&app)?;
        let dir = backups_dir();
        std::fs::create_dir_all(&dir).map_err(err)?;
        let path = dir.join(format!("hex-diagnostics-{}.txt", stamp(hex_store::now_unix())));
        std::fs::write(&path, out).map_err(err)?;
        reveal(&path);
        Ok::<_, String>(path.display().to_string())
    })
    .await
    .map_err(err)?
}

/// The bug report endpoint (HexArchy/vps: cluster/apps/sites/hexlauncher-report.yaml).
const REPORT_URL: &str = "https://hexlauncher.hexarch.me/report";

/// Sends the text the user typed and, if they left it on, the diagnostics report to the developer. Only on the user's own
/// press, never in the background. Returns the report number.
#[tauri::command]
pub async fn send_bug_report(app: AppHandle, text: String, with_diagnostics: bool) -> CmdResult<String> {
    tauri::async_runtime::spawn_blocking(move || {
        let text: String = text.trim().chars().take(4000).collect();
        let diagnostics = if with_diagnostics { diagnostics_text(&app)? } else { String::new() };
        if text.is_empty() && diagnostics.is_empty() {
            return Err("empty report".to_string());
        }
        let body = serde_json::json!({ "version": env!("CARGO_PKG_VERSION"), "os": os_line(), "text": text, "diagnostics": diagnostics });
        let agent = ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(30)).redirects(0).build();
        match agent.post(REPORT_URL).set("Content-Type", "application/json").send_string(&body.to_string()) {
            Ok(r) => {
                let v: serde_json::Value = r.into_json().map_err(err)?;
                let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
                crate::diag::note(&format!("bug report sent: {id}"));
                Ok(id)
            }
            Err(ureq::Error::Status(429, _)) => Err("too many reports".into()),
            Err(e) => Err(format!(
                "report not sent: {}",
                match e {
                    ureq::Error::Status(c, _) => format!("HTTP {c}"),
                    ureq::Error::Transport(t) => t.kind().to_string(),
                }
            )),
        }
    })
    .await
    .map_err(err)?
}

/// The diagnostics report (redacted), as text.
fn diagnostics_text(app: &AppHandle) -> Result<String, String> {
    let state = app.state::<AppState>();
    let (settings, counts, root, warnings, installed) = {
        let st = state.store.lock().map_err(err)?;
        let games = st.games();
        let mut counts: BTreeMap<String, (u32, u32)> = BTreeMap::new();
        for g in &games {
            let e = counts.entry(g.source.as_str().to_string()).or_default();
            e.0 += 1;
            e.1 += g.installed as u32;
        }
        (st.settings(), counts, st.paths().root.clone(), st.open_warnings().to_vec(), games.iter().filter(|g| g.installed).count())
    };
    let mut out = String::new();
    let now = hex_store::now_unix();
    out.push_str(&format!(
        "Hex Launcher diagnostics\nversion: {}\ncreated: {} (UTC)\nos: {}\nwebview2: {}\n",
        env!("CARGO_PKG_VERSION"),
        stamp(now),
        os_line(),
        tauri::webview_version().unwrap_or_else(|e| format!("not found ({e})"))
    ));
    out.push_str(&format!(
        "data dir: {}\nprofile: {}\nportable: {}\n",
        root.display(),
        crate::profiles::load(&base_root()).active,
        std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.join("data"))).is_some_and(|d| d == base_root())
    ));
    out.push_str(&format!("\ngames: {} installed of {}\n", installed, counts.values().map(|c| c.0).sum::<u32>()));
    for (s, (n, i)) in &counts {
        out.push_str(&format!("  {s}: {n} ({i} installed)\n"));
    }
    // A store whose games are missing above is either not found here or found without games.
    out.push_str("\nlaunchers found:\n");
    for src in &state.sources {
        let d = src.detect();
        out.push_str(&format!("  {}: {}\n", src.id().as_str(), if d.installed { "yes" } else { "no" }));
    }
    let mut sj = serde_json::to_value(&settings).unwrap_or_default();
    if let Some(o) = sj.as_object_mut() {
        o.remove("wallpaper");
    }
    out.push_str(&format!("\nsettings:\n{}\n", serde_json::to_string_pretty(&sj).unwrap_or_default()));
    out.push_str(&format!("\nstore settings:\n{}\n", serde_json::to_string_pretty(&state.shop.settings()).unwrap_or_default()));
    out.push_str("\naccounts (state only):\n");
    for a in hex_accounts::card_sources() {
        let c = crate::accounts::card(app, a);
        out.push_str(&format!("  {}: {:?}\n", c.name, c.state));
    }
    let ci = state.components.info();
    out.push_str(&format!("\ncomponent {}: {:?}\n", ci.id, ci.state));
    if !warnings.is_empty() {
        out.push_str("\ndata warnings:\n");
        for w in warnings {
            out.push_str(&format!("  {w}\n"));
        }
    }
    let info = display::global(&base_root()).lock().map(|mut c| c.info(BTreeMap::new())).unwrap_or_default();
    out.push_str(&format!("\ndisplay: hdr supported {}, hdr on {}, current {:?}\n", info.hdr_supported, info.hdr_on, info.current));
    out.push_str(&format!("\nlog (last 300 lines):\n{}\n", log_tail(300)));
    let home = crate::platform::get().paths().home_dir().map(|h| h.display().to_string()).unwrap_or_default();
    let user = std::env::var(if cfg!(windows) { "USERNAME" } else { "USER" }).unwrap_or_default();
    Ok(redact(&out, &home, &user))
}

/// Writes settings + wishlist (+ per-game display choices) to `<data>\backups\hex-backup-<time>.json` and shows it in Explorer.
#[tauri::command]
pub async fn export_settings(app: AppHandle) -> CmdResult<String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut settings = state.store.lock().map_err(err)?.settings();
        settings.autostart = crate::setup::autostart_enabled();
        let now = hex_store::now_unix();
        let file = BackupFile {
            version: env!("CARGO_PKG_VERSION").into(),
            created_at: now,
            settings: Some(portable_settings(settings)),
            shop: Some(state.shop.export_backup()),
            display: state.display_prefs.all(),
            ..Default::default()
        };
        let dir = backups_dir();
        std::fs::create_dir_all(&dir).map_err(err)?;
        let path = dir.join(format!("hex-backup-{}.json", stamp(now)));
        std::fs::write(&path, serde_json::to_vec_pretty(&file).map_err(err)?).map_err(err)?;
        reveal(&path);
        Ok::<_, String>(path.display().to_string())
    })
    .await
    .map_err(err)?
}

#[tauri::command(async)]
pub fn list_backups() -> Vec<BackupEntry> {
    list_backups_in(&backups_dir())
}

#[tauri::command]
pub fn open_backups_folder() {
    open_dir(&backups_dir());
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub settings: Settings,
    pub wishlist_added: u32,
    pub wishlist_updated: u32,
}

/// Restores settings and merges the wishlist from one of the files in the backups folder (by file name only).
#[tauri::command]
pub async fn import_settings(app: AppHandle, name: String) -> CmdResult<ImportReport> {
    if !valid_backup_name(&name) {
        return Err("bad file name".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = std::fs::read(backups_dir().join(&name)).map_err(err)?;
        let file = parse_backup(&bytes)?;
        let state = app.state::<AppState>();
        let mut merged;
        if let Some(s) = file.settings {
            let mut st = state.store.lock().map_err(err)?;
            let cur = st.settings();
            merged = st.set_settings(merge_imported(&cur, s)).map_err(err)?;
        } else {
            merged = state.store.lock().map_err(err)?.settings();
        }
        merged.autostart = crate::setup::autostart_enabled();
        {
            let a = app.clone();
            let on = merged.tray;
            let _ = app.run_on_main_thread(move || sync_tray(&a, on));
        }
        let (mut added, mut updated) = (0, 0);
        if let Some(shop) = &file.shop {
            let r = state.shop.import_backup(shop);
            added = r.added;
            updated = r.updated;
        }
        if !file.display.is_empty() {
            let mut all = state.display_prefs.all();
            all.extend(file.display);
            state.display_prefs.replace(all)?;
        }
        let _ = app.emit("shop-changed", serde_json::json!({ "what": "wishlist" }));
        Ok::<_, String>(ImportReport { settings: merged, wishlist_added: added, wishlist_updated: updated })
    })
    .await
    .map_err(err)?
}

// ---- wallpapers ---------------------------------------------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Wallpaper {
    pub name: String,
    pub path: String,
}

#[tauri::command(async)]
pub fn list_wallpapers(state: State<'_, AppState>) -> CmdResult<Vec<Wallpaper>> {
    let dir = state.store.lock().map_err(err)?.paths().wallpapers();
    let mut v: Vec<Wallpaper> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            let ext = p.extension()?.to_str()?.to_ascii_lowercase();
            (e.metadata().ok()?.is_file() && matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "bmp"))
                .then(|| Wallpaper { name: p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(), path: p.display().to_string() })
        })
        .collect();
    v.sort_by_key(|a| a.name.to_lowercase());
    v.truncate(40);
    Ok(v)
}

#[tauri::command(async)]
pub fn open_wallpapers_folder(state: State<'_, AppState>) -> CmdResult<()> {
    let dir = state.store.lock().map_err(err)?.paths().wallpapers();
    open_dir(&dir);
    Ok(())
}

/// The wallpaper must be a file inside this profile's wallpapers folder; anything else is dropped.
pub fn sanitize_wallpaper(dir: &Path, wp: Option<String>) -> Option<String> {
    let p = PathBuf::from(wp?);
    (p.starts_with(dir) && !p.components().any(|c| c.as_os_str() == "..") && p.is_file()).then(|| p.display().to_string())
}

// ---- notifications --------------------------------------------------------------------------------------------------------------

#[tauri::command(async)]
pub fn notes_list(state: State<'_, AppState>) -> NoteList {
    state.notes.list()
}

#[tauri::command(async)]
pub fn notes_read(app: AppHandle, state: State<'_, AppState>, id: Option<u64>) -> u32 {
    state.notes.mark_read(id);
    let n = state.notes.list().unread;
    let _ = app.emit("notes-changed", n);
    n
}

#[tauri::command(async)]
pub fn notes_clear(app: AppHandle, state: State<'_, AppState>) {
    state.notes.clear();
    let _ = app.emit("notes-changed", 0u32);
}

// ---- profiles -----------------------------------------------------------------------------------------------------------------

#[tauri::command(async)]
pub fn profiles_list() -> Vec<crate::profiles::ProfileView> {
    crate::profiles::view(&base_root())
}

#[tauri::command(async)]
pub fn profile_create(name: String) -> CmdResult<Vec<crate::profiles::ProfileView>> {
    crate::profiles::create(&base_root(), &name, hex_store::now_unix())?;
    Ok(crate::profiles::view(&base_root()))
}

#[tauri::command(async)]
pub fn profile_delete(id: String) -> CmdResult<Vec<crate::profiles::ProfileView>> {
    crate::profiles::delete(&base_root(), &id)?;
    Ok(crate::profiles::view(&base_root()))
}

/// Makes the profile active and restarts the launcher (each profile has its own data folder, opened at start).
#[tauri::command]
pub async fn profile_switch(app: AppHandle, id: String) -> CmdResult<()> {
    crate::profiles::set_active(&base_root(), &id)?;
    let a = app.clone();
    tauri::async_runtime::spawn_blocking(move || shutdown_cleanup(&a)).await.map_err(err)?;
    app.restart();
}

// ---- display ----------------------------------------------------------------------------------------------------------------

#[tauri::command]
pub async fn display_info(app: AppHandle) -> CmdResult<display::Info> {
    tauri::async_runtime::spawn_blocking(move || {
        let prefs = app.state::<AppState>().display_prefs.all();
        let info = display::global(&base_root()).lock().map(|mut c| c.info(prefs)).map_err(err)?;
        Ok::<_, String>(info)
    })
    .await
    .map_err(err)?
}

#[tauri::command(async)]
pub fn display_set_pref(state: State<'_, AppState>, id: String, pref: Option<Pref>) -> CmdResult<()> {
    state.display_prefs.set(&id, pref)
}

#[tauri::command(async)]
pub fn quit_app(app: AppHandle) {
    quit(&app);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hex-test-sys-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn clearing_the_store_cache_keeps_the_wishlist() {
        let d = tmp("cache");
        std::fs::create_dir_all(d.join("shop").join("steam-price")).unwrap();
        std::fs::write(d.join("shop").join("steam-price").join("1.json"), vec![0u8; 1000]).unwrap();
        std::fs::write(d.join("shop").join("rates.json"), vec![0u8; 500]).unwrap();
        std::fs::write(d.join("shop").join("wishlist.json"), b"mine").unwrap();
        std::fs::write(d.join("shop").join("wishlist.json.bak"), b"mine").unwrap();
        std::fs::create_dir_all(d.join("store-cache")).unwrap();
        std::fs::write(d.join("store-cache").join("x.json"), vec![0u8; 250]).unwrap();
        std::fs::write(d.join("library.json"), b"library").unwrap();
        assert_eq!(store_cache_size(&d), 1750);
        clear_store_cache(&d);
        assert_eq!(store_cache_size(&d), 0);
        assert!(d.join("shop").join("wishlist.json").is_file() && d.join("shop").join("wishlist.json.bak").is_file());
        assert!(d.join("library.json").is_file());
        clear_store_cache(&d); // nothing to do is fine
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn backup_names_and_parsing() {
        assert!(valid_backup_name("hex-backup-20261212-101500.json"));
        for bad in ["../hex-backup-1.json", "hex-backup-1.json\\..\\x", "other.json", "hex-backup-1.txt", "hex-backup-/x.json", "C:\\hex-backup-1.json", ""] {
            assert!(!valid_backup_name(bad), "{bad}");
        }
        assert!(parse_backup(b"{}").is_ok(), "the marker defaults to ours: an empty object is an empty backup");
        assert!(parse_backup(br#"{"app":"other"}"#).is_err());
        assert!(parse_backup(b"not json").is_err());
        assert!(parse_backup(&vec![b' '; BACKUP_MAX_BYTES + 1]).is_err());
    }

    #[test]
    fn import_keeps_machine_specific_settings() {
        let cur = Settings { autostart: true, wallpaper: Some("C:\\w\\a.png".into()), setup_done: true, ..Default::default() };
        let theirs = portable_settings(Settings {
            theme: "black".into(),
            accent: "grey".into(),
            tray: true,
            language: "en".into(),
            ui_scale: 120,
            setup_done: false,
            autostart: false,
            ..Default::default()
        });
        let m = merge_imported(&cur, theirs);
        assert_eq!((m.theme.as_str(), m.accent.as_str(), m.tray, m.language.as_str(), m.ui_scale), ("black", "grey", true, "en", 120));
        assert!(m.autostart && m.setup_done);
        assert_eq!(m.wallpaper.as_deref(), Some("C:\\w\\a.png"));
        let bogus = merge_imported(&cur, Settings { theme: "x".into(), ui_scale: 9999, ..Default::default() });
        assert_eq!((bogus.theme.as_str(), bogus.ui_scale), ("dark", Settings::UI_SCALE_MAX), "an imported file is clamped like any setting");
    }

    #[test]
    fn backup_roundtrip_through_json() {
        let mut display = BTreeMap::new();
        display.insert("steam:1".to_string(), Pref { hdr: true, mode: None });
        let f = BackupFile {
            version: "0.3.0".into(),
            created_at: 5,
            settings: Some(Settings::default()),
            shop: Some(ShopBackup::default()),
            display,
            ..Default::default()
        };
        let back = parse_backup(&serde_json::to_vec(&f).unwrap()).unwrap();
        assert_eq!(back.display.len(), 1);
        assert_eq!(back.settings.unwrap().theme, "dark");
    }

    #[test]
    fn timestamp_and_redaction() {
        assert_eq!(stamp(0), "19700101-000000");
        assert_eq!(stamp(1_797_076_800), "20261212-120000");
        let s = redact("C:\\Users\\Ivan\\.hex-launcher\\x and C:/Users/Ivan/y; Ivan", "C:\\Users\\Ivan", "Ivan");
        assert!(!s.contains("Ivan"), "{s}");
        assert!(s.contains("%USERPROFILE%"));
        assert_eq!(redact("ab", "", "ab"), "ab", "short names are not blanked out of ordinary words");
    }

    #[test]
    fn toast_text_both_languages() {
        let (t, b) = toast_text(true, "price", "Elden Ring", "1 999 ₽");
        assert!(t.contains("Цена") && b.starts_with("Elden Ring"));
        let (t, b) = toast_text(false, "found", "Hades", "3");
        assert_eq!((t.as_str(), b.as_str()), ("New games found", "Hades and 3 more"));
        for k in crate::notify::KINDS {
            for ru in [true, false] {
                assert!(!toast_text(ru, k, "x", "").0.is_empty());
            }
        }
    }

    #[test]
    fn wallpaper_must_live_in_the_folder() {
        let d = tmp("wall");
        let dir = d.join("wallpapers");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.png"), b"x").unwrap();
        std::fs::write(d.join("b.png"), b"x").unwrap();
        assert!(sanitize_wallpaper(&dir, Some(dir.join("a.png").display().to_string())).is_some());
        assert!(sanitize_wallpaper(&dir, Some(d.join("b.png").display().to_string())).is_none());
        assert!(sanitize_wallpaper(&dir, Some(dir.join("..").join("b.png").display().to_string())).is_none());
        assert!(sanitize_wallpaper(&dir, Some(dir.join("missing.png").display().to_string())).is_none());
        assert!(sanitize_wallpaper(&dir, None).is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn backup_list_is_newest_first_and_ignores_strangers() {
        let d = tmp("list");
        for n in ["hex-backup-20261201-000000.json", "hex-backup-20261202-000000.json", "notes.txt", "hex-backup-bad name.json"] {
            std::fs::write(d.join(n), b"{}").unwrap();
        }
        let l = list_backups_in(&d);
        assert_eq!(l.len(), 2);
        assert!(l[0].name >= l[1].name || l[0].at >= l[1].at);
        let _ = std::fs::remove_dir_all(&d);
    }
}
