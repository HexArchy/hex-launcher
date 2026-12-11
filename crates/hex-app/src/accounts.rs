//! Accounts: the sign-in window, background session refresh, sync into the library, install/download actions.
//! Contract: docs/ARCHITECTURE.md ("Accounts"). Pure logic and tests live in the `hex-accounts` crate; this file only wires it to Tauri.
//! Hex never reads or types a password: the user signs in on the store's own page, we only watch navigation and read the
//! session cookie / authorization code the store itself produces.

use crate::state::AppState;
use hex_accounts::nav::{self, Capture, NavDecision};
use hex_accounts::{AccError, Accounts, Credential, SyncHints, UreqHttp};
use hex_core::{AccountInfo, AccountState, LaunchCmd, Source, EVENT_ACCOUNT_CHANGED};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

const SIGNIN_LABEL: &str = "signin";
const SIGNIN_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const BG_TIMEOUT: Duration = Duration::from_secs(25);
/// After the EA sign-in page, how long the token sniffer may take on the deals page.
const EA_TOKEN_TIMEOUT: Duration = Duration::from_secs(90);

/// The sign-in window that is open right now (one at a time).
pub struct SignInSlot {
    source: Source,
    cancel: Arc<AtomicBool>,
}

pub type SlotCell = Mutex<Option<SignInSlot>>;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn accounts(app: &AppHandle) -> Arc<Accounts> {
    app.state::<AppState>().accounts.clone()
}

fn steam_root(app: &AppHandle) -> Option<std::path::PathBuf> {
    hex_store::steamart::steam_root_from(&app.state::<AppState>().sources)
}

fn launcher_installed(app: &AppHandle, s: Source) -> bool {
    app.state::<AppState>().sources.iter().find(|x| x.id() == s).map(|x| x.detect().installed).unwrap_or(false)
}

/// The card of one store, from stored metadata and cheap local facts.
pub fn card(app: &AppHandle, s: Source) -> AccountInfo {
    let local = if s == Source::Steam { steam_root(app).and_then(|r| hex_accounts::steam::local_persona(&r)) } else { None };
    accounts(app).info(s, launcher_installed(app, s), local)
}

fn emit_card(app: &AppHandle, s: Source) -> AccountInfo {
    let c = card(app, s);
    let _ = app.emit(EVENT_ACCOUNT_CHANGED, c.clone());
    c
}

/// Open an https page in the default browser (the launch service only accepts protocol URIs, https is one).
fn open_external(app: &AppHandle, url: &str) {
    let state = app.state::<AppState>();
    let _ = state.launch.run_untracked(&LaunchCmd::uri(url));
}

// ------------------------------------------------------------------------------------------------
// the web window

enum Outcome {
    Credential(Credential),
    Code(String),
    Cancelled,
    Failed(&'static str),
}

struct WebRun {
    win: WebviewWindow,
    capture: Arc<Mutex<Option<Capture>>>,
    closed: Arc<AtomicBool>,
}

/// Window on the store's own page with its own WebView2 profile. `visible=false` is the background session refresh.
fn open_web(app: &AppHandle, s: Source, url: &str, label: &str, visible: bool) -> Result<WebRun, String> {
    let profile = accounts(app).profile_dir(s);
    std::fs::create_dir_all(&profile).map_err(|e| e.to_string())?;
    let capture: Arc<Mutex<Option<Capture>>> = Arc::new(Mutex::new(None));
    let closed = Arc::new(AtomicBool::new(false));
    let (cap2, app2) = (capture.clone(), app.clone());
    let parsed: tauri::Url = url.parse().map_err(|_| "bad login url".to_string())?;
    let mut b = WebviewWindowBuilder::new(app, label, WebviewUrl::External(parsed))
        .title(window_title(app, s, url))
        .inner_size(520.0, 760.0)
        .min_inner_size(420.0, 560.0)
        .center()
        .visible(visible)
        .focused(visible)
        .data_directory(profile)
        .on_navigation(move |u| match nav::decide(s, u.as_str()) {
            NavDecision::Allow => true,
            NavDecision::Capture(c) => {
                *lock(&cap2) = Some(c);
                false
            }
            NavDecision::External => {
                if visible {
                    open_external(&app2, u.as_str());
                }
                false
            }
            NavDecision::Block => false,
        });
    let (app3, my_label) = (app.clone(), label.to_string());
    b = b.on_new_window(move |u, _| {
        // pop-ups never get their own window: store pages load in place, anything else goes to the browser
        match nav::decide(s, u.as_str()) {
            NavDecision::Allow => {
                if let Some(w) = app3.get_webview_window(&my_label) {
                    let _ = w.navigate(u);
                }
            }
            NavDecision::External => open_external(&app3, u.as_str()),
            _ => {}
        }
        tauri::webview::NewWindowResponse::Deny
    });
    match s {
        Source::Epic => b = b.initialization_script(hex_accounts::epic::CODE_PAGE_SCRIPT),
        Source::Ea => b = b.initialization_script(hex_accounts::ea::TOKEN_SNIFFER_SCRIPT),
        _ => {}
    }
    let win = b.build().map_err(|e| e.to_string())?;
    let flag = closed.clone();
    win.on_window_event(move |e| {
        if matches!(e, tauri::WindowEvent::Destroyed | tauri::WindowEvent::CloseRequested { .. }) {
            flag.store(true, Ordering::SeqCst);
        }
    });
    Ok(WebRun { win, capture, closed })
}

/// "Вход на сайте: host" + connection kind, from the real current URL.
fn window_title(app: &AppHandle, s: Source, url: &str) -> String {
    let lang = app.state::<AppState>().store.lock().map(|st| st.settings().language).unwrap_or_default();
    let ru = lang == "ru" || (lang != "en" && crate::setup::system_language() == "ru");
    let line = match nav::host_line(url) {
        Some((host, true)) => format!("{host}  (HTTPS, {})", if ru { "защищённое соединение" } else { "secure connection" }),
        Some((host, false)) => format!("{host}  ({})", if ru { "НЕ защищено" } else { "NOT secure" }),
        None => String::new(),
    };
    format!("Hex Launcher - {} {}: {}", s.display_name(), if ru { "вход на сайте" } else { "sign in at" }, line)
}

fn steam_credential(win: &WebviewWindow) -> Option<Credential> {
    let url: tauri::Url = "https://store.steampowered.com/".parse().ok()?;
    let cookies = win.cookies_for_url(url).ok()?;
    let c = cookies.iter().find(|c| c.name() == hex_accounts::steam::COOKIE_NAME)?;
    let cred = hex_accounts::steam::credential_from_cookie(c.value())?;
    // a stale cookie of an earlier session is not a sign-in
    cred.expires_at.is_none_or(|e| e > hex_accounts::util::now_unix() + 60).then_some(cred)
}

fn current_host(win: &WebviewWindow) -> Option<String> {
    win.url().ok().and_then(|u| u.host_str().map(str::to_string))
}

/// Waits until the window yields something. `interactive`: a user is signing in (long timeout, title follows the page).
fn wait_outcome(app: &AppHandle, s: Source, run: &WebRun, cancel: &AtomicBool, interactive: bool) -> Outcome {
    let started = Instant::now();
    let limit = if interactive { SIGNIN_TIMEOUT } else { BG_TIMEOUT };
    let mut last_title_url = String::new();
    let mut seen_signin_host = false;
    let mut ea_nav_at: Option<Instant> = None;
    let mut myaccount_since: Option<Instant> = None;
    let mut tick = 0u32;
    loop {
        if let Some(c) = lock(&run.capture).take() {
            return match c {
                Capture::Code(code) => Outcome::Code(code),
                Capture::Token(t) => Outcome::Credential(hex_accounts::ea::credential_from_token(&t)),
            };
        }
        if cancel.load(Ordering::SeqCst) {
            return Outcome::Cancelled;
        }
        if run.closed.load(Ordering::SeqCst) {
            // the user closed the window: a capture that arrived in the same moment still counts (checked above)
            return Outcome::Cancelled;
        }
        let waited = started.elapsed();
        let timed_out = match ea_nav_at {
            Some(at) => at.elapsed() > EA_TOKEN_TIMEOUT,
            None => waited > limit,
        };
        if timed_out {
            return Outcome::Failed(if ea_nav_at.is_some() {
                "ea-token-not-captured"
            } else if interactive {
                "sign-in-timeout"
            } else {
                "session-timeout"
            });
        }
        tick += 1;
        if tick % 4 == 0 {
            // about once a second
            if s == Source::Steam {
                if let Some(c) = steam_credential(&run.win) {
                    return Outcome::Credential(c);
                }
            }
            if let Some(url) = run.win.url().ok().map(|u| u.to_string()) {
                if interactive && url != last_title_url {
                    let _ = run.win.set_title(&window_title(app, s, &url));
                    last_title_url = url.clone();
                }
                if s == Source::Ea && ea_nav_at.is_none() {
                    let host = current_host(&run.win).unwrap_or_default();
                    if host == "signin.ea.com" {
                        seen_signin_host = true;
                        myaccount_since = None;
                    } else if host == "myaccount.ea.com" {
                        let since = *myaccount_since.get_or_insert_with(Instant::now);
                        // signed in = we came from the sign-in page, or the profile already had a session (no redirect for 8 s)
                        if seen_signin_host || since.elapsed() > Duration::from_secs(8) || !interactive {
                            if let Ok(u) = hex_accounts::ea::TOKEN_PAGE.parse::<tauri::Url>() {
                                let _ = run.win.navigate(u);
                                ea_nav_at = Some(Instant::now());
                            }
                        }
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

fn close_web(run: &WebRun) {
    let _ = run.win.destroy();
}

// ------------------------------------------------------------------------------------------------
// sign in / sync / sign out

/// Re-reads the cached key from the store's own WebView profile (Steam cookie, EA token) in a hidden window.
fn refresh_session(app: &AppHandle, s: Source) -> bool {
    if !matches!(s, Source::Steam | Source::Ea) || !accounts(app).profile_dir(s).exists() {
        return false;
    }
    let url = match s {
        Source::Steam => "https://store.steampowered.com/".to_string(),
        _ => "https://myaccount.ea.com/".to_string(),
    };
    let Ok(run) = open_web(app, s, &url, "signin-bg", false) else { return false };
    let cancel = AtomicBool::new(false);
    let out = wait_outcome(app, s, &run, &cancel, false);
    close_web(&run);
    match out {
        Outcome::Credential(c) => accounts(app).store_credential(s, c).is_ok(),
        _ => false,
    }
}

fn steam_known_names(app: &AppHandle) -> BTreeMap<u32, String> {
    let st = app.state::<AppState>();
    let Ok(store) = st.store.lock() else { return BTreeMap::new() };
    store
        .copy_ids()
        .into_iter()
        .filter_map(|id| Some((id.strip_prefix("steam:")?.parse::<u32>().ok()?, store.title_of(&id)?)))
        .collect()
}

/// Fetch the owned games with the stored key (refreshing it first) and merge them into the library. Blocking.
pub fn sync_blocking(app: &AppHandle, s: Source) -> Result<AccountInfo, String> {
    let acc = accounts(app);
    if acc.credential(s).is_none() {
        return Ok(card(app, s));
    }
    let prev = acc.info(s, true, None).state;
    acc.set_busy(s, Some(AccountState::Syncing));
    emit_card(app, s);
    let http = UreqHttp::new(s).map_err(|e| e.to_string())?;
    let hints = SyncHints {
        steam_known_names: if s == Source::Steam { steam_known_names(app) } else { BTreeMap::new() },
        steam_local: steam_root(app)
            .and_then(|r| std::fs::read_to_string(r.join("config").join("loginusers.vdf")).ok())
            .map(|t| hex_accounts::steam::parse_loginusers(&t))
            .unwrap_or_default(),
    };
    let mut res = acc.sync(s, &http, &hints);
    if matches!(res, Err(AccError::NeedsSession)) {
        res = if refresh_session(app, s) { acc.sync(s, &http, &hints) } else { Err(AccError::NeedsSession) };
        if matches!(res, Err(AccError::NeedsSession)) {
            acc.note_failure(s, "session expired", true);
        }
    }
    acc.set_busy(s, None);
    match res {
        Ok(out) => {
            let state = app.state::<AppState>();
            if let Ok(mut st) = state.store.lock() {
                let _ = st.set_owned(s, out.games);
            }
            let _ = crate::commands::emit_library_changed(app);
        }
        Err(e) => eprintln!("[hex] account sync {} failed: {e}", s.as_str()),
    }
    let _ = prev;
    Ok(emit_card(app, s))
}

fn sign_in_blocking(app: &AppHandle, s: Source) -> Result<AccountInfo, String> {
    let acc = accounts(app);
    let url = Accounts::login_url(s).ok_or("unsupported: this store has no sign-in")?;
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let state = app.state::<AppState>();
        let mut slot = lock(&state.signin);
        if slot.is_some() {
            return Err("another sign-in window is already open".into());
        }
        *slot = Some(SignInSlot { source: s, cancel: cancel.clone() });
    }
    let release = |app: &AppHandle| *lock(&app.state::<AppState>().signin) = None;
    acc.set_busy(s, Some(AccountState::SigningIn));
    emit_card(app, s);
    let run = match open_web(app, s, &url, SIGNIN_LABEL, true) {
        Ok(r) => r,
        Err(e) => {
            acc.set_busy(s, None);
            release(app);
            acc.note_failure(s, "window-failed", false);
            emit_card(app, s);
            return Err(format!("could not open the sign-in window: {e}"));
        }
    };
    let out = wait_outcome(app, s, &run, &cancel, true);
    close_web(&run);
    release(app);
    let stored = match out {
        Outcome::Credential(c) => acc.store_credential(s, c).map_err(|e| e.to_string()),
        Outcome::Code(code) => match UreqHttp::new(s) {
            Ok(http) => acc.complete_with_code(s, &code, &http).map_err(|e| e.to_string()),
            Err(e) => Err(e.to_string()),
        },
        Outcome::Cancelled => {
            acc.set_busy(s, None);
            return Ok(emit_card(app, s));
        }
        Outcome::Failed(why) => Err(why.to_string()),
    };
    match stored {
        Ok(()) => {
            acc.set_busy(s, None);
            sync_blocking(app, s)
        }
        Err(e) => {
            acc.set_busy(s, None);
            acc.note_failure(s, &e, false);
            Ok(emit_card(app, s))
        }
    }
}

// ------------------------------------------------------------------------------------------------
// commands

#[tauri::command]
pub fn get_accounts(app: AppHandle) -> Vec<AccountInfo> {
    hex_accounts::card_sources().into_iter().map(|s| card(&app, s)).collect()
}

fn parse_store(s: Source) -> Result<Source, String> {
    if s == Source::Custom {
        Err("unknown source".into())
    } else {
        Ok(s)
    }
}

#[tauri::command]
pub async fn sign_in(app: AppHandle, source: Source) -> Result<AccountInfo, String> {
    let s = parse_store(source)?;
    if !hex_accounts::can_sign_in(s) {
        return Err(format!("unsupported: {} has no public library API", s.as_str()));
    }
    tauri::async_runtime::spawn_blocking(move || sign_in_blocking(&app, s)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn cancel_sign_in(app: AppHandle) -> Result<(), String> {
    if let Some(slot) = lock(&app.state::<AppState>().signin).as_ref() {
        slot.cancel.store(true, Ordering::SeqCst);
    }
    Ok(())
}

#[tauri::command]
pub async fn sync_account(app: AppHandle, source: Source) -> Result<AccountInfo, String> {
    let s = parse_store(source)?;
    tauri::async_runtime::spawn_blocking(move || sync_blocking(&app, s)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn sign_out(app: AppHandle, source: Source) -> Result<AccountInfo, String> {
    let s = parse_store(source)?;
    tauri::async_runtime::spawn_blocking(move || {
        // a sign-in window of this store would hold its profile folder
        if let Some(slot) = lock(&app.state::<AppState>().signin).as_ref() {
            if slot.source == s {
                slot.cancel.store(true, Ordering::SeqCst);
            }
        }
        let acc = accounts(&app);
        let removed = acc.sign_out(s);
        if let Ok(mut st) = app.state::<AppState>().store.lock() {
            let _ = st.clear_owned(s);
        }
        let _ = crate::commands::emit_library_changed(&app);
        if let Err(e) = removed {
            acc.note_failure(s, &e.to_string(), false);
        }
        Ok(emit_card(&app, s))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn open_store_download(app: AppHandle, source: Source) -> Result<(), String> {
    let url = Accounts::download_url(source).ok_or("no download page for this source")?;
    app.state::<AppState>().launch.run_untracked(&LaunchCmd::uri(url)).map_err(|e| e.to_string())
}

/// Opens the store launcher's install dialog for a game (owned or not). `id` is the id of one exact copy.
pub fn install_game_impl(app: &AppHandle, id: &str) -> Result<(), String> {
    let state = app.state::<AppState>();
    let game = state.store.lock().map_err(|e| e.to_string())?.game(id).ok_or("unknown game")?;
    let cmd = match hex_accounts::urls::install_cmd(game.source, game.native_id()) {
        Some(c) => c,
        None => {
            let src = state.sources.iter().find(|x| x.id() == game.source).ok_or("no adapter for this launcher")?;
            src.install_cmd(&game).or_else(|_| src.open_launcher_cmd()).map_err(|e| e.to_string())?
        }
    };
    state.launch.run_untracked(&cmd).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn install_game(app: AppHandle, id: String) -> Result<(), String> {
    install_game_impl(&app, &id)
}

/// Once per start, a little after the window is up: refresh every signed-in account (keys, owned games). Never blocks the UI.
pub fn start_background_sync(app: &AppHandle) {
    if std::env::var("HEX_NO_ACCOUNTS").as_deref() == Ok("1") {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(6));
        for s in hex_accounts::card_sources() {
            if hex_accounts::can_sign_in(s) && accounts(&app).credential(s).is_some() {
                let _ = sync_blocking(&app, s);
            }
        }
    });
}

/// Debug builds only: `HEX_ACCOUNTS_PROBE=steam,epic,gog,ea` opens each store's login page in a hidden window with a throw-away
/// profile (under `HEX_DATA`), prints where it ended up after the redirects, and exits. Nothing is typed, nothing is read.
#[cfg(debug_assertions)]
pub fn probe_from_env(app: &AppHandle) {
    let Ok(list) = std::env::var("HEX_ACCOUNTS_PROBE") else { return };
    let app = app.clone();
    std::thread::spawn(move || {
        for name in list.split(',') {
            let Some(s) = Source::ALL.iter().copied().find(|s| s.as_str() == name.trim()) else { continue };
            let Some(url) = Accounts::login_url(s) else { continue };
            match open_web(&app, s, &url, SIGNIN_LABEL, false) {
                Ok(run) => {
                    std::thread::sleep(Duration::from_secs(14));
                    let now = run.win.url().map(|u| nav::host_line(u.as_str()).map(|(h, https)| format!("{h} https={https} path={}", u.path())).unwrap_or_default());
                    eprintln!("[probe] {} -> {:?}; cookies-visible={}", s.as_str(), now, run.win.cookies().map(|c| c.len()).unwrap_or(0));
                    // navigation gate: a foreign host must not load; the bridge URL must be captured (value never printed)
                    let _ = run.win.eval("location.href='https://example.com/'");
                    std::thread::sleep(Duration::from_secs(3));
                    eprintln!("[probe] {} after foreign navigation: host={:?}", s.as_str(), current_host(&run.win));
                    let kind = if s == Source::Ea { "ea&token=PROBE" } else { "epic&code=PROBE" };
                    let _ = run.win.eval(format!("location.href='https://hex.invalid/capture?kind={kind}'"));
                    std::thread::sleep(Duration::from_secs(2));
                    eprintln!("[probe] {} bridge captured={} (expected {})", s.as_str(), lock(&run.capture).is_some(), matches!(s, Source::Epic | Source::Ea));
                    close_web(&run);
                }
                Err(e) => eprintln!("[probe] {} failed to open: {e}", s.as_str()),
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        eprintln!("[probe] done");
        app.exit(0);
    });
}
