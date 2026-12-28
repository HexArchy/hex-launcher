//! System features: caches, diagnostics, wallpapers, notification centre, profiles,
//! per-game display settings, tray. Pure (tested) helpers come first, Tauri commands below.

use crate::display::{self, Pref};
use crate::notify::NoteList;
use crate::state::AppState;
use crate::texts::{self, t, T};
use hex_core::lang::{fill, Lang};

use serde::Serialize;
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

/// For file names of backups and reports.
pub fn stamp(at: i64) -> String {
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

// ---- notification text for the Windows toast -----------------------------------------------------------------------------------

pub fn toast_text(lang: Lang, kind: &str, title: &str, body: &str) -> (String, String) {
    if kind == "time" {
        let hint = if body == "evening" { T::note_time_evening } else { T::note_time_today };
        if title == "0" {
            return (t(lang, T::note_time_over).to_string(), t(lang, T::note_time_over_line).to_string());
        }
        return (fill(t(lang, T::note_time), &[("n", title)]), t(lang, hint).to_string());
    }
    if kind == "done" {
        // no title: only games the user hid
        let line = match (title.is_empty(), body.is_empty()) {
            (false, true) => title.to_string(),
            (false, false) => fill(t(lang, T::note_more), &[("title", title), ("n", body)]),
            (true, true) => t(lang, T::note_done_one).to_string(),
            (true, false) => t(lang, T::note_done_many).to_string(),
        };
        return (t(lang, T::note_done).to_string(), line);
    }
    if kind == "stayed" {
        let why = match body {
            "game" => T::stayed_game,
            "step" => T::stayed_step,
            "writing" => T::stayed_writing,
            _ => T::stayed_refused,
        };
        return (t(lang, if title == "sleep" { T::stayed_sleep } else { T::stayed_shutdown }).to_string(), t(lang, why).to_string());
    }
    // never sent (`announce` sends no `signin`, `data` does not come through it): the store's name would do
    if matches!(kind, "signin" | "data") {
        return (title.to_string(), String::new());
    }
    let head = match kind {
        "price" => T::note_price,
        "free" => T::note_free,
        "release" => T::note_release,
        "found" => T::note_found,
        "folder" => T::note_folder,
        _ => T::note_update,
    };
    let line = match kind {
        "price" => format!("{title}: {body}"),
        "free" | "release" => title.to_string(),
        "found" | "folder" if body.is_empty() => title.to_string(),
        "found" | "folder" => fill(t(lang, T::note_more), &[("title", title), ("n", body)]),
        _ => format!("Hex Launcher {title}"),
    };
    (t(lang, head).to_string(), line)
}

// ---- announce ---------------------------------------------------------------------------------------------------------------

/// The user looks at Hex.
pub fn in_front(app: &AppHandle) -> bool {
    app.get_webview_window("main").is_some_and(|w| w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false) && !w.is_minimized().unwrap_or(false))
}

/// Adds a note to the centre, tells the UI, and shows a toast if enabled, the window is not in front and no game runs.
/// `time` (a child's time is nearly over) is for the player of the running game: its toast always comes. `signin` can wait: only the centre.
pub fn announce(app: &AppHandle, kind: &str, key: &str, title: &str, body: &str) {
    if !crate::family::note_allowed(kind) {
        return;
    }
    let st = app.state::<AppState>();
    let Some(note) = st.notes.push(kind, key, title, body, hex_store::now_unix()) else { return };
    let _ = app.emit("notes-changed", st.notes.list().only(crate::family::note_allowed).unread);
    if kind == "signin" {
        return;
    }
    let toast_on = st.shop.settings().notify_toast;
    let playing = st.launch.any_active();
    // a running game is never interrupted, and nothing of a locked profile is told; the note waits in the centre
    if !in_front(app) && (kind == "time" || (toast_on && !playing && !crate::family::is_shut())) {
        let (head, line) = toast_text(texts::lang(app), &note.kind, &note.title, &note.body);
        let notifier = crate::platform::get().notifier();
        let _ = match on_click(note.id, crate::family::is_shut(), playing) {
            Click::Nothing => notifier.notify(&head, &line),
            _ => {
                let (app, id) = (app.clone(), note.id);
                notifier.notify_open(&head, &line, Box::new(move || clicked(&app, id)))
            }
        };
    }
}

/// Where a click on a system notification leads.
#[derive(Debug, PartialEq, Eq)]
enum Click {
    /// Over a game: a slip of the mouse must not bring Hex in front of it.
    Nothing,
    /// A locked profile: only the window with its question.
    Window,
    Note(u64),
}

fn on_click(note: u64, shut: bool, playing: bool) -> Click {
    match (playing, shut) {
        (true, _) => Click::Nothing,
        (_, true) => Click::Window,
        _ => Click::Note(note),
    }
}

/// The profile may have been locked since the notification came, so it is asked again. A game that runs by now is no reason to do nothing:
/// the user went to the notification.
fn clicked(app: &AppHandle, note: u64) {
    let a = app.clone();
    let _ = app.run_on_main_thread(move || {
        show_main(&a);
        if let Click::Note(id) = on_click(note, crate::family::is_shut(), false) {
            let _ = a.emit("note-open", id);
        }
    });
}

/// The note is no longer true: it leaves the centre.
pub fn withdraw(app: &AppHandle, kind: &str, key: &str) {
    let st = app.state::<AppState>();
    if st.notes.remove(kind, key) {
        let _ = app.emit("notes-changed", st.notes.list().only(crate::family::note_allowed).unread);
    }
}

// ---- tray / window behaviour ------------------------------------------------------------------------------------------------

/// Mirrors `settings.tray` so the window's close handler never needs the store lock.
pub static TRAY_ON: AtomicBool = AtomicBool::new(false);

const TRAY_ID: &str = "hex-tray";
static TRAY_LANG: std::sync::Mutex<Lang> = std::sync::Mutex::new(Lang::En);

/// Set by `set_webview_visible`, read by the background-mode supervisor.
pub static WEBVIEW_HIDDEN: AtomicBool = AtomicBool::new(false);

/// The window goes to the tray or comes out of it, and the page with it (`background.rs`).
pub fn set_webview_visible(w: &tauri::WebviewWindow, visible: bool) {
    WEBVIEW_HIDDEN.store(!visible, Ordering::SeqCst);
    crate::background::page_in_tray(w.app_handle(), !visible);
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
        if let Err(e) = hex_store::mended(&st.store).flush() {
            crate::diag::step(&format!("library save on exit failed: {e}"));
        }
        crate::sync::on_exit(app);
        crate::family::flush();
    }
    restore_display();
    crate::haptics::shutdown();
}

pub fn quit(app: &AppHandle) {
    shutdown_cleanup(app);
    app.exit(0);
}

/// Quit as the person at the screen asks for it. In a child profile a running game goes on being counted: Hex only makes room.
pub fn quit_by_hand(app: &AppHandle) {
    if stays_for_the_game(crate::family::is_child(), app.state::<AppState>().launch.any_active()) {
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.minimize();
            return;
        }
    }
    quit(app);
}

fn stays_for_the_game(child: bool, playing: bool) -> bool {
    child && playing
}

/// Started with the desktop, Hex may be up before its panel: look again for a minute, once per run.
fn wait_for_tray(app: &AppHandle) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    if hex_platform::host::game_mode() {
        return;
    }
    let app = app.clone();
    ONCE.call_once(|| {
        std::thread::spawn(move || {
            for _ in 0..20 {
                std::thread::sleep(std::time::Duration::from_secs(3));
                if crate::platform::get().system().tray_ready() {
                    let a = app.clone();
                    let _ = app.run_on_main_thread(move || {
                        let on = a.state::<AppState>().store.lock().is_ok_and(|s| s.settings().tray);
                        sync_tray(&a, on);
                    });
                    return;
                }
            }
        });
    });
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
    let lang = texts::lang(app);
    // in another language the icon is made anew: the entries of a native menu keep their words
    if app.tray_by_id(TRAY_ID).is_some() {
        if TRAY_LANG.lock().is_ok_and(|l| *l == lang) {
            return;
        }
        app.remove_tray_by_id(TRAY_ID);
    }
    if let Ok(mut l) = TRAY_LANG.lock() {
        *l = lang;
    }
    if !crate::platform::get().system().tray_ready() {
        // building an icon would "work" and show nothing: the window must not hide
        TRAY_ON.store(false, Ordering::SeqCst);
        wait_for_tray(app);
        return;
    }
    let (open_l, quit_l) = (t(lang, T::tray_open), t(lang, T::tray_quit));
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
            "quit" => quit_by_hand(app),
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

/// What the tray icon says when the mouse is over it.
pub fn tray_tip(app: &AppHandle, line: Option<&str>) {
    if let Some(t) = app.tray_by_id(TRAY_ID) {
        let _ = t.set_tooltip(Some(line.map_or_else(|| "Hex Launcher".to_string(), |l| format!("Hex Launcher: {l}"))));
    }
}

// ---- display ----------------------------------------------------------------------------------------------------------------

fn display_lock() -> std::sync::MutexGuard<'static, display::Controller> {
    display::global(&base_root()).lock().unwrap_or_else(|e| e.into_inner())
}

fn told(what: &str, parts: &[&str]) {
    if !parts.is_empty() {
        crate::diag::step(&format!("screen and sound {what}: {}", parts.join(", ")));
    }
}

/// Hex or the PC goes down: everything goes back now.
pub fn restore_display() {
    told("given back", &display_lock().release_all());
    // it may stay open after all (an update that did not start), and then what could not be given back is still owed
    display_job(DisplayJob::Look);
}

/// The PC did not go down after `restore_display`: the games that run on get their screen again.
pub fn display_again(app: &AppHandle) {
    let state = app.state::<AppState>();
    for id in state.launch.active().into_iter().filter(|id| !state.launch.is_outside(id)) {
        before_game(app, &id, !state.launch.is_away(&id) && state.launch.game_tracked(&id));
    }
}

/// The computer woke up: a display or headset that was away may be back, and waiting on for minutes would show.
pub fn display_look() {
    display_job(DisplayJob::Look);
}

enum DisplayJob {
    Release(String),
    /// Something else changed: look again what is to be done and when.
    Look,
}

/// One worker gives things back, in the order of the events, and looks again later at what could not be given back yet.
fn display_worker() -> &'static std::sync::Mutex<std::sync::mpsc::Sender<DisplayJob>> {
    use std::sync::mpsc::RecvTimeoutError::Disconnected;
    use std::time::Duration;
    static W: std::sync::OnceLock<std::sync::Mutex<std::sync::mpsc::Sender<DisplayJob>>> = std::sync::OnceLock::new();
    W.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<DisplayJob>();
        std::thread::spawn(move || {
            const FIRST: Duration = Duration::from_secs(5);
            let mut pause = FIRST;
            loop {
                let wait = {
                    let c = display_lock();
                    c.trial_left().or_else(|| c.owes().then_some(pause))
                };
                let job = match wait {
                    Some(t) => rx.recv_timeout(t),
                    None => rx.recv().map_err(|_| Disconnected),
                };
                match job {
                    Ok(DisplayJob::Release(id)) => {
                        pause = FIRST;
                        told(&format!("given back after {id}"), &display_lock().release(&id));
                    }
                    Ok(DisplayJob::Look) => pause = FIRST,
                    Err(Disconnected) => return,
                    Err(_) => {
                        let mut c = display_lock();
                        match c.trial_left() {
                            Some(t) if t.is_zero() => drop(c.end_trial(false)),
                            Some(_) => {}
                            None => {
                                told("given back later", &c.settle());
                                // a headset or a monitor that comes back shows within a minute
                                pause = (pause * 2).min(Duration::from_secs(60));
                            }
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

/// The processes of the game are there.
pub fn game_runs(id: &str) {
    display_lock().runs(id);
}

/// Right before the start command of a game runs, on its thread: the game must find the screen as it will stay.
pub fn before_game(app: &AppHandle, id: &str, followed: bool) {
    let state = app.state::<AppState>();
    // The end of a game is told some seconds late, in case it only starts itself again. Another one that starts now must not begin on
    // its screen and then see it change.
    let others = display_lock().others(id);
    for other in others.iter().filter(|g| state.launch.game_pids(g).is_empty()) {
        told(&format!("given back after {other}"), &display_lock().gone(other));
    }
    // nobody would see it end, so nothing could be given back in time
    if followed {
        let pref = wanted_display(app, id);
        told(&format!("set for {id}"), &display_lock().begin(id, &pref));
    }
}

/// What the user chose for this game; without a display of its own it opens where Hex is.
fn wanted_display(app: &AppHandle, id: &str) -> Pref {
    let mut p = app.state::<AppState>().display_prefs.get(id).unwrap_or_default();
    if p.screen.is_none() {
        p.screen = crate::samescreen::main_for_game(app);
    }
    p
}

/// Whether the end of this game would change the screen. A display that is busy right now is not waited for.
pub fn holds_display(id: &str) -> bool {
    display::global(&base_root()).try_lock().is_ok_and(|c| c.holds(id))
}

/// The game is over and Hex is about to return: its screen goes back now, while the picture is still black, not eight seconds later on Home.
/// `None`: this game holds nothing, was never seen running, or the display is busy; then its end does it as always.
/// `then` runs after it, on the same thread.
pub fn give_back_now(id: &str, then: impl FnOnce() + Send + 'static) -> Option<std::sync::mpsc::Receiver<()>> {
    if !holds_display(id) {
        return None;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let id = id.to_string();
    std::thread::spawn(move || {
        // asked again under the lock: its end may have been told meanwhile
        let done = display_lock().gone_early(&id);
        told(&format!("given back after {id}, before the return"), &done);
        let _ = tx.send(());
        then();
    });
    Some(rx)
}

/// It was not the end after all: see [`give_back_now`].
pub fn display_came_back(app: &AppHandle, id: &str) {
    let pref = wanted_display(app, id);
    told(&format!("set again for {id}, which started itself again"), &display_lock().came_back(id, &pref));
}

/// Games that Play was pressed for before their last run was told as over.
static AGAIN: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

fn again<T>(f: impl FnOnce(&mut Vec<String>) -> T) -> T {
    f(&mut AGAIN.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
}

/// The same game is about to start again and its screen is still set: the end of the last run then gives nothing back for a moment, or the
/// display would switch there and back. If the start comes, it holds the settings itself; if not, they go back a little later.
/// False: there is nothing to keep.
pub fn keep_display_for_next(id: &str) -> bool {
    let holds = holds_display(id);
    if holds {
        again(|a| a.push(id.to_string()));
    }
    holds
}

pub fn keep_display_no_more(id: &str) {
    again(|a| a.retain(|g| g != id));
}

/// The game ended, or its start failed.
pub fn after_game(id: &str) {
    let job = DisplayJob::Release(id.to_string());
    let kept = again(|a| {
        let n = a.len();
        a.retain(|g| g != id);
        a.len() < n
    });
    if !kept {
        return display_job(job);
    }
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(3));
        display_job(job);
    });
}

/// At the start: gives back what the last run could not. A game of that run that is still open keeps its screen until it closes.
pub fn recover_display(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let games = display_lock().games();
        let state = app.state::<AppState>();
        for id in games {
            let Some(game) = state.store.lock().ok().and_then(|s| s.any_game(&id)) else { continue };
            let Ok(cmd) = crate::commands::plain_cmd(&state, &game) else { continue };
            if !state.launch.seen_running(&game, &cmd) {
                continue;
            }
            display_lock().adopt(&id);
            let app = app.clone();
            std::thread::spawn(move || {
                let state = app.state::<AppState>();
                while state.launch.seen_running(&game, &cmd) {
                    std::thread::sleep(std::time::Duration::from_secs(5));
                }
                after_game(&id);
            });
        }
        told("given back at the start", &display_lock().settle());
        display_job(DisplayJob::Look);
    });
}

// ---- commands: caches / diagnostics / backup ------------------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheInfo {
    pub store_bytes: u64,
    pub art_bytes: u64,
}

fn cache_info_now(state: &AppState) -> CmdResult<CacheInfo> {
    let (files, root) = {
        let st = state.store.lock().map_err(err)?;
        (st.art_cache_files(), st.paths().root.clone())
    };
    // thousands of files: looked at without the lock
    let art_bytes: u64 = files.iter().map(|p| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0)).sum();
    Ok(CacheInfo { store_bytes: store_cache_size(&root), art_bytes: art_bytes + crate::media::thumbs_size(&root) })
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
                let root = state.store.lock().map_err(err)?.paths().root.clone();
                crate::media::clear_thumbs(&root); // files go without the lock, as above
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

pub fn reveal(path: &Path) {
    let _ = crate::platform::get().launcher().reveal(path);
}

fn open_dir(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    let _ = crate::platform::get().launcher().open_path(dir);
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
    state.notes.list().only(crate::family::note_allowed)
}

#[tauri::command(async)]
pub fn notes_read(app: AppHandle, state: State<'_, AppState>, id: Option<u64>) -> u32 {
    state.notes.mark_read(id, crate::family::note_allowed);
    let n = state.notes.list().only(crate::family::note_allowed).unread;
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
    crate::family::profile_views()
}

#[tauri::command(async)]
pub fn profile_create(name: String) -> CmdResult<Vec<crate::profiles::ProfileView>> {
    crate::family::created_profile(&crate::profiles::create(&base_root(), &name, hex_store::now_unix())?);
    Ok(crate::family::profile_views())
}

#[tauri::command(async)]
pub fn profile_delete(id: String, pin: Option<String>) -> CmdResult<Vec<crate::profiles::ProfileView>> {
    crate::family::delete_profile(&id, pin.as_deref())?;
    Ok(crate::family::profile_views())
}

#[tauri::command(async)]
pub fn profile_rename(id: String, name: String, pin: Option<String>) -> CmdResult<Vec<crate::profiles::ProfileView>> {
    crate::family::rename_profile(&id, &name, pin.as_deref())?;
    Ok(crate::family::profile_views())
}

/// Makes the profile active and restarts the launcher (each profile has its own data folder, opened at start).
/// `pin`: when the profile asks for one (see `family`).
#[tauri::command]
pub async fn profile_switch(app: AppHandle, id: String, pin: Option<String>) -> CmdResult<()> {
    let a = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        crate::family::may_switch(&id, pin.as_deref())?;
        crate::profiles::set_active(&base_root(), &id)?;
        shutdown_cleanup(&a);
        Ok::<_, String>(())
    })
    .await
    .map_err(err)??;
    crate::stream::host::before_restart();
    crate::awake::before_restart();
    app.restart();
}

// ---- display ----------------------------------------------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameDisplay {
    #[serde(flatten)]
    pub pc: display::Info,
    pub pref: Option<Pref>,
    /// The display a game without one of its own opens on; `None`: the main one.
    pub here: Option<String>,
    /// What is chosen for other games of this library, to take over.
    pub others: std::collections::BTreeMap<String, Pref>,
    /// The end of this game is seen, so its screen can be given back.
    pub followed: bool,
    /// PCGamingWiki says the game can do HDR; only from what is on this disk already.
    pub hdr_game: bool,
}

/// What this PC can set for a game, and what is set.
#[tauri::command]
pub async fn display_info(app: AppHandle, id: String) -> CmdResult<GameDisplay> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut others = state.display_prefs.all();
        let game = {
            let st = state.store.lock().map_err(err)?;
            others.retain(|g, _| *g != id && st.game(g).is_some_and(|g| !g.hidden));
            st.game(&id).ok_or("unknown game")?
        };
        let followed = crate::commands::plain_cmd(&state, &game).is_ok_and(|c| hex_store::LaunchService::can_follow(&game, &c));
        let hdr_game =
            crate::details::resolve_appid(&app, &id).and_then(|a| crate::extras::pcgw_cached(&app, a)).and_then(|p| p.hdr).as_deref() == Some("true");
        Ok(GameDisplay {
            pc: display_lock().info(),
            pref: state.display_prefs.get(&id),
            here: crate::samescreen::main_for_game(&app).map(|s| s.id),
            others,
            followed,
            hdr_game,
        })
    })
    .await
    .map_err(err)?
}

/// Refused with "untried" for a resolution nobody has seen on that display yet (see `display_try`).
#[tauri::command(async)]
pub fn display_set_pref(app: AppHandle, state: State<'_, AppState>, id: String, pref: Option<Pref>) -> CmdResult<()> {
    let known = state.display_prefs.all();
    let here = crate::samescreen::main_for_game(&app);
    let check = |p: Pref| {
        let c = display_lock();
        // without a display of its own the game opens where Hex is, so its resolution is one of that display
        let there = here.clone().filter(|_| p.screen.is_none()).and_then(|s| c.checked(Pref { screen: Some(s), ..p.clone() }, known.values()));
        there.map(|t| Pref { screen: None, ..t }).or_else(|| c.checked(p, known.values()))
    };
    let pref = pref.map(|p| check(p).ok_or("untried")).transpose()?;
    state.display_prefs.set(&id, pref)
}

/// Shows a resolution for 15 seconds; the old one comes back by itself. Answers the seconds, or the error "busy", "streaming", "gone", "failed".
#[tauri::command(async)]
pub fn display_try(screen: String, mode: display::Mode) -> CmdResult<u64> {
    let r = display_lock().try_mode(&screen, mode);
    display_job(DisplayJob::Look);
    r.map(|()| display::TRY_FOR.as_secs()).map_err(String::from)
}

/// The answer to `display_try`. The old resolution comes back either way; true: the new one may be saved for a game.
#[tauri::command(async)]
pub fn display_try_end(keep: bool) -> bool {
    let ok = display_lock().end_trial(keep);
    display_job(DisplayJob::Look);
    ok
}

#[tauri::command(async)]
pub fn quit_app(app: AppHandle) {
    quit_by_hand(&app);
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
    fn only_a_child_cannot_quit_away_from_a_running_game() {
        assert!(stays_for_the_game(true, true));
        assert!(!stays_for_the_game(true, false) && !stays_for_the_game(false, true) && !stays_for_the_game(false, false));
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
    fn timestamp() {
        assert_eq!(stamp(0), "19700101-000000");
        assert_eq!(stamp(1_797_076_800), "20261212-120000");
    }

    #[test]
    fn a_click_leads_to_the_note_unless_a_game_runs_or_the_profile_is_locked() {
        assert_eq!(on_click(7, false, false), Click::Note(7));
        assert_eq!(on_click(7, true, false), Click::Window);
        assert_eq!(on_click(7, false, true), Click::Nothing);
        assert_eq!(on_click(7, true, true), Click::Nothing);
    }

    #[test]
    fn toast_text_in_every_language() {
        let (t, b) = toast_text(Lang::Ru, "price", "Elden Ring", "1 999 ₽");
        assert!(t.contains("Цена") && b.starts_with("Elden Ring"));
        let (t, b) = toast_text(Lang::En, "found", "Hades", "3");
        assert_eq!((t.as_str(), b.as_str()), ("New games found", "Hades and 3 more"));
        for k in crate::notify::KINDS {
            for l in Lang::ALL {
                assert!(!toast_text(l, k, "x", "").0.is_empty());
            }
        }
        let done = |title, body| toast_text(Lang::En, "done", title, body).1;
        assert_eq!((done("Hades", "").as_str(), done("Hades", "2").as_str()), ("Hades", "Hades and 2 more"));
        assert_eq!((done("", "").as_str(), done("", "2").as_str()), ("A game is ready to play", "Several games are ready to play"));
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
}
