//! Accounts: the sign-in window, background session refresh, sync into the library, install/download actions.
//! Contract: docs/ARCHITECTURE.md ("Accounts"). Pure logic and tests live in the `hex-accounts` crate; this file wires it to Tauri.
//!
//! Hex never reads or types a password. The user signs in on the store's own page, and we only watch navigation and read
//! the session cookie or authorization code the store itself produces.

use crate::state::AppState;
use crate::texts::{say, T};
use hex_accounts::hosts;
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

pub fn steam_root(app: &AppHandle) -> Option<std::path::PathBuf> {
    hex_store::steamart::steam_root_from(&app.state::<AppState>().sources)
}

pub(crate) fn launcher_installed(app: &AppHandle, s: Source) -> bool {
    app.state::<AppState>().sources.iter().find(|x| x.id() == s).is_some_and(|x| x.detect().installed)
}

/// The card of one store, from stored metadata and cheap local facts.
pub fn card(app: &AppHandle, s: Source) -> AccountInfo {
    let local = if s == Source::Steam { steam_root(app).and_then(|r| hex_accounts::steam::local_persona(&r)) } else { None };
    accounts(app).info(s, launcher_installed(app, s), local)
}

pub(crate) fn emit_card(app: &AppHandle, s: Source) -> AccountInfo {
    let c = card(app, s);
    let _ = app.emit(EVENT_ACCOUNT_CHANGED, c.clone());
    c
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
    popup: Arc<Mutex<Option<WebviewWindow>>>,
    /// Set by `close_web`. A pop-up that finishes building after that destroys itself.
    ended: Arc<AtomicBool>,
}

/// A fresh secret for one sign-in window: 32 hex digits from the OS random generator (audit L3). It is an integrity check
/// only. Scripts on the store's own helper pages could read it, but on any other page (a provider's sign-in page, a frame)
/// the init script returns before the nonce is evaluated (`nav::page_script`).
pub(crate) fn new_nonce() -> String {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).expect("OS random generator");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// A foreign page (not the store's, not one of the accounts it offers) was refused inside the sign-in window. The code could
/// never come back from the user's own browser, so nothing is opened there and the window says so instead.
fn show_external_hint(app: &AppHandle, label: &str, url: &str) {
    let host = nav::host_line(url).map(|(h, _)| h).unwrap_or_default();
    let text = say(app, T::sign_foreign, &[("host", &host)]);
    eval_hint(app, label, &text);
}

/// Google refused the embedded window ("disallowed_useragent"): say so, with the other ways in that this store offers.
/// Hex never changes the browser's user agent to get past it.
fn show_google_hint(app: &AppHandle, label: &str, s: Source) {
    let others: Vec<&str> = hosts::social_providers(s).iter().filter(|p| **p != hosts::Provider::Google).map(|p| p.name()).collect();
    let text = if others.is_empty() { say(app, T::sign_google, &[]) } else { say(app, T::sign_google_or, &[("others", &others.join(", "))]) };
    eval_hint(app, label, &text);
}

/// The hint bar at the top of a sign-in page (our own text only, no nonce, nothing from the page).
fn eval_hint(app: &AppHandle, label: &str, text: &str) {
    let js = format!(
        "(function(){{var d=document.getElementById('hex-hint');if(!d){{d=document.createElement('div');d.id='hex-hint';d.style.cssText='position:fixed;left:0;right:0;top:0;z-index:2147483647;background:#1a1a22;color:#fff;font:14px/1.4 Segoe UI,sans-serif;padding:10px 14px;border-bottom:2px solid #f5a623';(document.body||document.documentElement).appendChild(d);}}d.textContent={};}})();",
        serde_json::to_string(text).unwrap_or_default()
    );
    let (app2, label2) = (app.clone(), label.to_string());
    // Off the navigation callback's own stack.
    std::thread::spawn(move || {
        if let Some(w) = app2.get_webview_window(&label2) {
            let _ = w.eval(js);
        }
    });
}

/// Label prefix of the sign-in window's pop-up (one at a time). "Continue with Google / Steam / Discord / Xbox" opens the
/// provider there, and it reports back to its opener (GOG posts a login token, EA reloads it). The pop-up shares the
/// window's profile, navigation gate, capture slot and page helper, and closes with the window.
const POPUP_LABEL: &str = "signin-popup";

/// What both the sign-in window and its pop-up decide with. Cloned into their callbacks.
#[derive(Clone)]
struct Gate {
    app: AppHandle,
    s: Source,
    nonce: String,
    visible: bool,
    offscreen: bool,
    trace: bool,
    capture: Arc<Mutex<Option<Capture>>>,
    popup: Arc<Mutex<Option<WebviewWindow>>>,
    ended: Arc<AtomicBool>,
}

impl Gate {
    /// `on_navigation` of either window.
    fn navigation(&self, label: &str, u: &tauri::Url) -> bool {
        let d = nav::decide_n(self.s, u.as_str(), Some(&self.nonce));
        if self.trace {
            // Host and path only. Codes and tokens travel in the query, which is never printed.
            let tag = match &d {
                NavDecision::Allow => "allow",
                NavDecision::Capture(_) => "capture",
                NavDecision::External => "refused",
                NavDecision::Block => "block",
            };
            eprintln!("[signin] {} {label} {tag} {}{}", self.s.as_str(), u.host_str().unwrap_or(""), u.path());
        }
        match d {
            NavDecision::Allow => true,
            NavDecision::Capture(c) => {
                *lock(&self.capture) = Some(c);
                false
            }
            NavDecision::External => {
                if self.visible {
                    show_external_hint(&self.app, label, u.as_str());
                }
                false
            }
            NavDecision::Block => false,
        }
    }

    /// `on_page_load` of either window: Google's refusal page gets its hint, the pop-up's title follows its page.
    fn page_loaded(&self, w: &WebviewWindow, url: &tauri::Url, finished: bool) {
        if !finished || !self.visible {
            return;
        }
        if w.label().starts_with(POPUP_LABEL) {
            let _ = w.set_title(&window_title(&self.app, self.s, url.as_str()));
        }
        if nav::google_refused(url.as_str()) {
            if self.trace {
                eprintln!("[signin] {} google refused the embedded window", self.s.as_str());
            }
            show_google_hint(&self.app, w.label(), self.s);
        }
    }

    /// `on_new_window` of the sign-in window. Never the user's browser: a store or provider page opens in the pop-up (a
    /// background refresh gets none), a capture is taken and anything else is refused.
    fn new_window(&self, u: tauri::Url, features: tauri::webview::NewWindowFeatures) -> tauri::webview::NewWindowResponse<tauri::Wry> {
        use tauri::webview::NewWindowResponse;
        let d = nav::decide_n(self.s, u.as_str(), Some(&self.nonce));
        if self.trace {
            eprintln!("[signin] {} popup-request {} {}{}", self.s.as_str(), matches!(d, NavDecision::Allow), u.host_str().unwrap_or(""), u.path());
        }
        match d {
            // A real https page only. An empty pop-up (`about:blank`) could be filled by any frame of the page with a form of
            // its own under the Hex title.
            NavDecision::Allow if self.visible && u.scheme() == "https" => {
                // One pop-up at a time. An open one is reused, and the page loads there through the gate.
                if let Some(p) = self.open_popup_window() {
                    let _ = p.navigate(u);
                    if !self.offscreen {
                        let _ = p.set_focus();
                    }
                    return NewWindowResponse::Deny;
                }
                match self.open_popup(&u, features) {
                    Some(window) => NewWindowResponse::Create { window },
                    None => NewWindowResponse::Deny,
                }
            }
            NavDecision::Capture(c) => {
                *lock(&self.capture) = Some(c);
                NewWindowResponse::Deny
            }
            NavDecision::External if self.visible => {
                show_external_hint(&self.app, SIGNIN_LABEL, u.as_str());
                NewWindowResponse::Deny
            }
            _ => NewWindowResponse::Deny,
        }
    }

    /// The pop-up that is open right now. A closed one, including one the page closed itself, is forgotten.
    fn open_popup_window(&self) -> Option<WebviewWindow> {
        let mut slot = lock(&self.popup);
        let alive = slot.as_ref().and_then(|p| self.app.get_webview_window(p.label()));
        if alive.is_none() {
            *slot = None;
        }
        alive
    }

    fn open_popup(&self, u: &tauri::Url, features: tauri::webview::NewWindowFeatures) -> Option<WebviewWindow> {
        static SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let label = format!("{POPUP_LABEL}-{}", SEQ.fetch_add(1, Ordering::SeqCst));
        let blank: tauri::Url = "about:blank".parse().ok()?;
        // `window_features` puts the pop-up into the opener's WebView2 environment (same profile), which Windows requires.
        let mut b = WebviewWindowBuilder::new(&self.app, &label, WebviewUrl::External(blank))
            .window_features(features)
            .title(window_title(&self.app, self.s, u.as_str()))
            .inner_size(520.0, 720.0)
            .min_inner_size(420.0, 520.0)
            .focused(!self.offscreen);
        b = if self.offscreen { b.position(-32000.0, -32000.0).skip_taskbar(true) } else { b.center() };
        let (g, l) = (self.clone(), label.clone());
        b = b.on_navigation(move |u| g.navigation(&l, u));
        let g = self.clone();
        b = b.on_page_load(move |w, p| g.page_loaded(&w, p.url(), matches!(p.event(), tauri::webview::PageLoadEvent::Finished)));
        let g = self.clone();
        b = b.on_new_window(move |u, _| {
            // A pop-up of the pop-up loads in the pop-up itself, through the same gate.
            if let Some(p) = g.open_popup_window() {
                if g.navigation(p.label(), &u) {
                    let _ = p.navigate(u);
                }
            }
            tauri::webview::NewWindowResponse::Deny
        });
        if let Some(js) = nav::page_script(self.s, &self.nonce) {
            b = b.initialization_script(js);
        }
        let w = match b.build() {
            Ok(w) => w,
            Err(e) => {
                if self.trace {
                    eprintln!("[signin] {} popup failed: {e}", self.s.as_str());
                }
                return None;
            }
        };
        *lock(&self.popup) = Some(w.clone());
        // The sign-in window closed while this one was being built, and the pop-up must not outlive it.
        if self.ended.load(Ordering::SeqCst) {
            let late = lock(&self.popup).take();
            if let Some(p) = late {
                let _ = p.destroy();
            }
            return None;
        }
        Some(w)
    }
}

/// Opens a window on the store's own page with its own WebView2 profile. `visible = false` is the background session
/// refresh. `nonce` is this window's secret (page helpers append it, GOG gets it as `state`).
fn open_web(app: &AppHandle, s: Source, url: &str, label: &str, visible: bool, nonce: &str) -> Result<WebRun, String> {
    let profile = accounts(app).profile_dir(s);
    std::fs::create_dir_all(&profile).map_err(|e| e.to_string())?;
    let closed = Arc::new(AtomicBool::new(false));
    let parsed: tauri::Url = url.parse().map_err(|_| "bad login url".to_string())?;
    let gate = Gate {
        app: app.clone(),
        s,
        nonce: nonce.to_string(),
        visible,
        // HEX_OFFSCREEN (debug and selftest builds only): sign-in windows open far off every monitor, without focus or taskbar button.
        offscreen: crate::devenv::is_set("HEX_OFFSCREEN"),
        // HEX_SIGNIN_TRACE (debug and selftest builds only): every navigation's decision, host and path on stderr.
        trace: crate::devenv::is_set("HEX_SIGNIN_TRACE"),
        capture: Arc::new(Mutex::new(None)),
        popup: Arc::new(Mutex::new(None)),
        ended: Arc::new(AtomicBool::new(false)),
    };
    let mut b = WebviewWindowBuilder::new(app, label, WebviewUrl::External(parsed))
        .title(window_title(app, s, url))
        .inner_size(520.0, 760.0)
        .min_inner_size(420.0, 560.0)
        .visible(visible)
        .focused(visible && !gate.offscreen)
        .data_directory(profile.clone());
    b = if gate.offscreen { b.position(-32000.0, -32000.0).skip_taskbar(true) } else { b.center() };
    let (g, my_label) = (gate.clone(), label.to_string());
    b = b.on_navigation(move |u| g.navigation(&my_label, u));
    let g = gate.clone();
    b = b.on_page_load(move |w, p| g.page_loaded(&w, p.url(), matches!(p.event(), tauri::webview::PageLoadEvent::Finished)));
    let g = gate.clone();
    b = b.on_new_window(move |u, f| g.new_window(u, f));
    // The page helper runs only on the store's own helper pages (`nav::page_script`), never on a provider's page or in a frame.
    if let Some(js) = nav::page_script(s, nonce) {
        b = b.initialization_script(js);
    }
    // WebKit on macOS ignores `data_directory`, so a named profile (macOS 14+) keeps each store's cookies apart.
    #[cfg(target_os = "macos")]
    {
        b = b.profile_identifier(profile_store_id(&profile));
    }
    let win = b.build().map_err(|e| e.to_string())?;
    let flag = closed.clone();
    win.on_window_event(move |e| {
        if matches!(e, tauri::WindowEvent::Destroyed | tauri::WindowEvent::CloseRequested { .. }) {
            flag.store(true, Ordering::SeqCst);
        }
    });
    Ok(WebRun { win, capture: gate.capture, closed, popup: gate.popup, ended: gate.ended })
}

/// Title of a sign-in window: the real host of the current URL plus whether the connection is secure.
fn window_title(app: &AppHandle, s: Source, url: &str) -> String {
    let line = match nav::host_line(url) {
        Some((host, true)) => say(app, T::sign_secure, &[("host", &host)]),
        Some((host, false)) => say(app, T::sign_insecure, &[("host", &host)]),
        None => String::new(),
    };
    say(app, T::sign_title, &[("store", s.display_name()), ("host", &line)])
}

fn steam_credential(win: &WebviewWindow) -> Option<Credential> {
    let url: tauri::Url = "https://store.steampowered.com/".parse().ok()?;
    let cookies = win.cookies_for_url(url).ok()?;
    let c = cookies.iter().find(|c| c.name() == hex_accounts::steam::COOKIE_NAME)?;
    let cred = hex_accounts::steam::credential_from_cookie(c.value())?;
    // A stale cookie of an earlier session is not a sign-in.
    cred.expires_at.is_none_or(|e| e > hex_accounts::util::now_unix() + 60).then_some(cred)
}

fn current_host(win: &WebviewWindow) -> Option<String> {
    win.url().ok().and_then(|u| u.host_str().map(str::to_string))
}

/// Waits until the window yields something. `interactive` means a user is signing in (long timeout, title follows the page).
fn wait_outcome(app: &AppHandle, s: Source, run: &WebRun, cancel: &AtomicBool, interactive: bool, stale: &dyn Fn() -> bool) -> Outcome {
    let started = Instant::now();
    let limit = if interactive { SIGNIN_TIMEOUT } else { BG_TIMEOUT };
    let mut last_title_url = String::new();
    let mut seen_signin_host = false;
    let mut ea_nav_at: Option<Instant> = None;
    let mut myaccount_since: Option<Instant> = None;
    let mut tick = 0u32;
    let mut popup_alive: Option<String> = None;
    loop {
        if let Some(c) = lock(&run.capture).take() {
            return match c {
                Capture::Code(code) => Outcome::Code(code),
                Capture::Token(t) => Outcome::Credential(hex_accounts::ea::credential_from_token(&t)),
            };
        }
        // The capture check above runs first, so one that arrived as the user closed the window still counts.
        if cancel.load(Ordering::SeqCst) || stale() || run.closed.load(Ordering::SeqCst) {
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
        // The pop-up's page closed itself (GOG and EA do after handing the sign-in to the opener), so the empty window goes too.
        // Only a pop-up whose webview was seen alive before counts, so one still being built is not mistaken for a closed one.
        let popup = lock(&run.popup).clone();
        if let Some(p) = popup {
            if !webview_gone(&p) {
                popup_alive = Some(p.label().to_string());
            } else if popup_alive.as_deref() == Some(p.label()) {
                {
                    let mut slot = lock(&run.popup);
                    if slot.as_ref().is_some_and(|q| q.label() == p.label()) {
                        *slot = None;
                    }
                }
                popup_alive = None;
                let _ = p.destroy();
            }
        }
        tick += 1;
        if tick.is_multiple_of(4) {
            // about once a second
            if s == Source::Steam {
                if let Some(c) = steam_credential(&run.win) {
                    return Outcome::Credential(c);
                }
            }
            if let Some(url) = run.win.url().ok().map(|u| u.to_string()) {
                if interactive && url != last_title_url {
                    let _ = run.win.set_title(&window_title(app, s, &url));
                    last_title_url = url;
                }
                if s == Source::Ea && ea_nav_at.is_none() {
                    let host = current_host(&run.win).unwrap_or_default();
                    if host == "signin.ea.com" {
                        seen_signin_host = true;
                        myaccount_since = None;
                    } else if host == "myaccount.ea.com" {
                        let since = *myaccount_since.get_or_insert_with(Instant::now);
                        // Signed in means we came from the sign-in page, or the profile already had a session (no redirect for 8 s).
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

/// After a page's `window.close()` WebView2 destroys only the webview inside its window, so the Tauri window stays open and empty.
#[cfg(windows)]
fn webview_gone(w: &WebviewWindow) -> bool {
    let Ok(h) = w.hwnd() else { return false };
    #[allow(unsafe_code, reason = "Win32 GetWindow on our own pop-up window")]
    // SAFETY: `h` is the live top-level handle Tauri gives for our own pop-up; GetWindow only reads the window tree.
    let child = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetWindow(h.0 as _, windows_sys::Win32::UI::WindowsAndMessaging::GW_CHILD) };
    child.is_null()
}

#[cfg(not(windows))]
fn webview_gone(_: &WebviewWindow) -> bool {
    false
}

fn close_web(run: &WebRun) {
    // The pop-up goes first. It shares the window's profile and must not outlive it.
    run.ended.store(true, Ordering::SeqCst);
    let popup = lock(&run.popup).take();
    if let Some(p) = popup {
        let _ = p.destroy();
    }
    let _ = run.win.destroy();
}

// ------------------------------------------------------------------------------------------------
// sign in / sync / sign out

/// Background window label of one store. Two stores may refresh at once, one store never twice (`sync_lock`).
fn bg_label(s: Source) -> String {
    format!("signin-bg-{}", s.as_str())
}

/// Result of re-reading the session in the hidden window.
enum Refresh {
    Done,
    /// The store loaded and there is no session in the profile: the user really has to sign in again.
    NoSession,
    /// The store could not be reached (offline, VPN, outage) or the window could not be built. Says nothing about the account.
    Offline,
    /// Signed out while this ran.
    Stale,
}

/// A plain TCP connect to the store's web host, to tell "offline" from "signed out". Nothing is sent.
fn store_reachable(s: Source) -> bool {
    use std::net::{TcpStream, ToSocketAddrs};
    let host = match s {
        Source::Steam => "store.steampowered.com",
        Source::Ea => "myaccount.ea.com",
        _ => return true,
    };
    (host, 443).to_socket_addrs().ok().is_some_and(|mut a| a.any(|addr| TcpStream::connect_timeout(&addr, Duration::from_secs(5)).is_ok()))
}

/// Re-reads the cached key from the store's own WebView profile (Steam cookie, EA token) in a hidden window.
fn refresh_session(app: &AppHandle, s: Source, epoch: u64) -> Refresh {
    let acc = accounts(app);
    if !matches!(s, Source::Steam | Source::Ea) || !acc.profile_dir(s).exists() {
        return Refresh::NoSession;
    }
    let url = match s {
        Source::Steam => "https://store.steampowered.com/".to_string(),
        _ => "https://myaccount.ea.com/".to_string(),
    };
    let label = bg_label(s);
    if let Some(w) = app.get_webview_window(&label) {
        let _ = w.destroy(); // a leftover of an earlier run would hold the profile and label
    }
    let Ok(run) = open_web(app, s, &url, &label, false, &new_nonce()) else { return Refresh::Offline };
    let cancel = AtomicBool::new(false);
    let a2 = acc.clone();
    let out = wait_outcome(app, s, &run, &cancel, false, &move || a2.epoch(s) != epoch);
    close_web(&run);
    match out {
        Outcome::Credential(c) => match acc.store_credential_at(s, c, Some(epoch)) {
            Ok(()) => Refresh::Done,
            Err(AccError::Cancelled) => Refresh::Stale,
            Err(_) => Refresh::Offline,
        },
        Outcome::Cancelled => Refresh::Stale,
        Outcome::Failed(_) | Outcome::Code(_) => {
            if store_reachable(s) {
                Refresh::NoSession
            } else {
                Refresh::Offline
            }
        }
    }
}

/// A code for one more session of the account the store's web profile is signed in to, from a window nobody sees. None when the
/// store wants something typed. The caller holds the sync lock of the store (sign-in transfer, `signins.rs`).
pub(crate) fn second_code(app: &AppHandle, s: Source) -> Option<String> {
    let acc = accounts(app);
    if s != Source::Gog || !acc.profile_dir(s).exists() {
        return None;
    }
    let nonce = new_nonce();
    let url = nav::login_url_n(s, &nonce)?;
    if let Some(w) = app.get_webview_window(&bg_label(s)) {
        let _ = w.destroy();
    }
    let run = open_web(app, s, &url, &bg_label(s), false, &nonce).ok()?;
    let epoch = acc.epoch(s);
    let a2 = acc.clone();
    let out = wait_outcome(app, s, &run, &AtomicBool::new(false), false, &move || a2.epoch(s) != epoch);
    close_web(&run);
    match out {
        Outcome::Code(c) => Some(c),
        _ => None,
    }
}

/// Steam key for a read-only call (friends). If the cached token is dead and `reread` is allowed, it is re-read from the
/// store's own web profile.
pub fn steam_key_for_friends(app: &AppHandle, reread: bool) -> Option<Credential> {
    let acc = accounts(app);
    let c = acc.credential(Source::Steam)?;
    let dead = c.expires_at.is_some_and(|e| e <= hex_accounts::util::now_unix() + 60);
    if !dead || !reread {
        return Some(c);
    }
    let gate = acc.sync_lock(Source::Steam);
    let Ok(_g) = gate.try_lock() else { return Some(c) };
    let epoch = acc.epoch(Source::Steam);
    match refresh_session(app, Source::Steam, epoch) {
        Refresh::Done => acc.credential(Source::Steam),
        _ => Some(c),
    }
}

fn steam_known_names(app: &AppHandle) -> BTreeMap<u32, String> {
    let st = app.state::<AppState>();
    let Ok(store) = st.store.lock() else { return BTreeMap::new() };
    store.copy_ids().into_iter().filter_map(|id| Some((id.strip_prefix("steam:")?.parse::<u32>().ok()?, store.title_of(&id)?))).collect()
}

/// The store wants a new sign-in. Asked while nothing runs for it: a busy card says something else.
fn expired(acc: &Accounts, s: Source) -> bool {
    acc.info(s, false, None).state == AccountState::Expired
}

const SIGNIN_NOTE: &str = "signin";

/// The note about an ended sign-in after a sync: `Some(true)` told now, `Some(false)` taken back, `None` already told.
fn signin_note(was: bool, now: bool) -> Option<bool> {
    match (was, now) {
        (false, true) => Some(true),
        (true, true) => None,
        (_, false) => Some(false),
    }
}

/// Fetches the owned games with the stored key (refreshing it first) and merges them into the library. Blocking.
/// One sync per store at a time: a second request while one runs just returns the card, and sign-out waits for it and
/// then clears what it may have stored.
pub fn sync_blocking(app: &AppHandle, s: Source) -> Result<AccountInfo, String> {
    let acc = accounts(app);
    if acc.credential(s).is_none() {
        return Ok(card(app, s));
    }
    let gate = acc.sync_lock(s);
    let _guard = match gate.try_lock() {
        Ok(g) => g,
        Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => return Ok(card(app, s)),
    };
    let epoch = acc.epoch(s);
    let was = expired(&acc, s);
    acc.set_busy(s, Some(AccountState::Syncing));
    emit_card(app, s);
    let http = match UreqHttp::new(s) {
        Ok(h) => h,
        Err(e) => {
            acc.set_busy(s, None);
            emit_card(app, s);
            return Err(e.to_string());
        }
    };
    let hints = SyncHints {
        steam_known_names: if s == Source::Steam { steam_known_names(app) } else { BTreeMap::new() },
        steam_local: steam_root(app)
            .and_then(|r| std::fs::read_to_string(r.join("config").join("loginusers.vdf")).ok())
            .map(|t| hex_accounts::steam::parse_loginusers(&t))
            .unwrap_or_default(),
        recent: if matches!(s, Source::Gog | Source::Ea) { recent_ids(app, s) } else { Default::default() },
        hidden: hidden_ids(app, s),
        local_times: if s == Source::Gog { hex_sources::gog::galaxy_times().as_ref().clone() } else { BTreeMap::new() },
    };
    let mut res = acc.sync(s, &http, &hints);
    if matches!(res, Err(AccError::NeedsSession)) {
        match refresh_session(app, s, epoch) {
            Refresh::Done => {
                res = acc.sync(s, &http, &hints);
                if matches!(res, Err(AccError::NeedsSession)) {
                    acc.note_failure(s, "session-expired", true);
                }
            }
            Refresh::NoSession => acc.note_failure(s, "session-expired", true),
            Refresh::Offline => {
                // Not the account's fault: it stays signed in and the card says the store could not be reached.
                acc.note_soft_failure(s, "network");
                res = Err(AccError::Network("store not reachable".into()));
            }
            Refresh::Stale => res = Err(AccError::Cancelled),
        }
    }
    acc.set_busy(s, None);
    // a sign-out in the meantime takes the note back itself
    if acc.epoch(s) == epoch {
        match signin_note(was, expired(&acc, s)) {
            Some(true) => crate::sysmod::announce(app, SIGNIN_NOTE, s.as_str(), s.display_name(), ""),
            Some(false) => crate::sysmod::withdraw(app, SIGNIN_NOTE, s.as_str()),
            None => {}
        }
    }
    match res {
        // Checked under the sync lock: a sign-out bumps the epoch first and only then waits for this lock.
        Ok(out) if acc.epoch(s) == epoch => {
            let state = app.state::<AppState>();
            let save = state
                .store
                .lock()
                .ok()
                .and_then(|mut st| st.save_later(|st| if out.complete { st.set_owned(s, out.games) } else { st.merge_owned(s, out.games) }).1);
            if let Some(save) = save {
                let _ = save.write();
            }
            crate::commands::emit_library_if_changed(app);
        }
        Ok(_) | Err(AccError::Cancelled) => {}
        Err(e) => crate::diag::step(&format!("account sync {} failed: {} ({e})", s.as_str(), e.code())),
    }
    Ok(emit_card(app, s))
}

/// Why a sign-in could not finish, as a card code. A rejected code or key is "sign-in-failed", not "session-expired".
fn signin_code(e: &AccError) -> String {
    match e {
        AccError::Auth(_) => "sign-in-failed".into(),
        e => e.code().to_string(),
    }
}

/// Frees the one sign-in slot when dropped.
struct SlotGuard(AppHandle);
impl Drop for SlotGuard {
    fn drop(&mut self) {
        *lock(&self.0.state::<AppState>().signin) = None;
    }
}

fn sign_in_blocking(app: &AppHandle, s: Source) -> Result<AccountInfo, String> {
    let acc = accounts(app);
    // A profile left behind by an earlier sign-out would sign the old account straight back in.
    if !acc.purge_stale_profile(s) {
        acc.note_failure(s, "profile-locked", false);
        return Ok(emit_card(app, s));
    }
    let epoch = acc.epoch(s);
    let nonce = new_nonce();
    let url = nav::login_url_n(s, &nonce).ok_or("unsupported: this store has no sign-in")?;
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let state = app.state::<AppState>();
        let mut slot = lock(&state.signin);
        if slot.is_some() {
            return Err("another sign-in window is already open".into());
        }
        *slot = Some(SignInSlot { source: s, cancel: cancel.clone() });
    }
    // The slot is freed on every way out, including early returns and panics.
    let guard = SlotGuard(app.clone());
    acc.set_busy(s, Some(AccountState::SigningIn));
    emit_card(app, s);
    let run = match open_web(app, s, &url, SIGNIN_LABEL, true, &nonce) {
        Ok(r) => r,
        Err(e) => {
            acc.set_busy(s, None);
            drop(guard);
            acc.note_failure(s, "window-failed", false);
            emit_card(app, s);
            return Err(format!("could not open the sign-in window: {e}"));
        }
    };
    let a2 = acc.clone();
    let out = wait_outcome(app, s, &run, &cancel, true, &move || a2.epoch(s) != epoch);
    close_web(&run);
    drop(guard);
    let stored: Result<(), AccError> = match out {
        Outcome::Credential(c) => acc.store_credential_at(s, c, Some(epoch)),
        Outcome::Code(code) => match UreqHttp::new(s) {
            Ok(http) => acc.complete_with_code_at(s, &code, &http, Some(epoch)),
            Err(e) => Err(e),
        },
        Outcome::Cancelled => {
            acc.set_busy(s, None);
            return Ok(emit_card(app, s));
        }
        Outcome::Failed(why) => {
            acc.set_busy(s, None);
            acc.note_failure(s, why, false);
            return Ok(emit_card(app, s));
        }
    };
    match stored {
        Ok(()) => {
            acc.set_busy(s, None);
            crate::sysmod::withdraw(app, SIGNIN_NOTE, s.as_str());
            sync_blocking(app, s)
        }
        // Signed out while the window was open, so nothing was stored.
        Err(AccError::Cancelled) => {
            acc.set_busy(s, None);
            Ok(emit_card(app, s))
        }
        Err(e) => {
            acc.set_busy(s, None);
            acc.note_failure(s, &signin_code(&e), false);
            Ok(emit_card(app, s))
        }
    }
}

// ------------------------------------------------------------------------------------------------
// commands

#[tauri::command(async)]
pub fn get_accounts(app: AppHandle) -> Vec<AccountInfo> {
    // itch.io signs in through its own tool, not through this file
    hex_accounts::card_sources().into_iter().map(|s| card(&app, s)).chain(crate::itch::card(&app)).collect()
}

fn parse_store(s: Source) -> Result<Source, String> {
    if s.is_small()
        || matches!(
            s,
            Source::Custom
                | Source::Xbox
                | Source::Hydra
                | Source::Thirdparty
                | Source::Emulators
                | Source::Heroic
                | Source::Lutris
                | Source::Rockstar
                | Source::Amazon
                | Source::Itch
                | Source::Crossover
        )
    {
        Err("unknown source".into())
    } else {
        Ok(s)
    }
}

#[tauri::command]
pub async fn sign_in(app: AppHandle, source: Source) -> Result<AccountInfo, String> {
    if source == Source::Itch {
        return tauri::async_runtime::spawn_blocking(move || crate::itch::sign_in(&app)).await.map_err(|e| e.to_string())?;
    }
    let s = parse_store(source)?;
    if !hex_accounts::can_sign_in(s) {
        return Err(format!("unsupported: {} has no public library API", s.as_str()));
    }
    tauri::async_runtime::spawn_blocking(move || sign_in_blocking(&app, s)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn cancel_sign_in(app: AppHandle) -> Result<(), String> {
    crate::itch::cancel_sign_in();
    if let Some(slot) = lock(&app.state::<AppState>().signin).as_ref() {
        slot.cancel.store(true, Ordering::SeqCst);
    }
    Ok(())
}

#[tauri::command]
pub async fn sync_account(app: AppHandle, source: Source) -> Result<AccountInfo, String> {
    if source == Source::Itch {
        return tauri::async_runtime::spawn_blocking(move || crate::itch::sync(&app)).await.map_err(|e| e.to_string())?;
    }
    let s = parse_store(source)?;
    tauri::async_runtime::spawn_blocking(move || sync_blocking(&app, s)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn sign_out(app: AppHandle, source: Source) -> Result<AccountInfo, String> {
    if source == Source::Itch {
        return tauri::async_runtime::spawn_blocking(move || crate::itch::sign_out(&app)).await.map_err(|e| e.to_string())?;
    }
    let s = parse_store(source)?;
    tauri::async_runtime::spawn_blocking(move || {
        // A sign-in window of this store would hold its profile folder, and so would the hidden refresh window.
        if let Some(slot) = lock(&app.state::<AppState>().signin).as_ref() {
            if slot.source == s {
                slot.cancel.store(true, Ordering::SeqCst);
            }
        }
        if let Some(w) = app.get_webview_window(&bg_label(s)) {
            let _ = w.destroy();
        }
        let acc = accounts(&app);
        // 1. The key and card go and the sign-out generation moves on, so a running sync or sign-in stores nothing from now on.
        let old = acc.sign_out_keys(s);
        // Epic: end the access token on the server too (best effort, in the background, never logged).
        if let (Ok(Some(c)), Source::Epic) = (&old, s) {
            let c = c.clone();
            std::thread::spawn(move || {
                if let Ok(http) = UreqHttp::new(Source::Epic) {
                    hex_accounts::epic::revoke(&http, &c);
                }
            });
        }
        // 2. Wait for a running sync of this store to finish, then drop what it (or an earlier sync) put in the library.
        let gate = acc.sync_lock(s);
        let _guard = gate.lock().unwrap_or_else(|e| e.into_inner());
        if let Ok(mut st) = app.state::<AppState>().store.lock() {
            let _ = st.clear_owned(s);
        }
        let _ = crate::commands::emit_library_changed(&app);
        crate::friends::on_sign_out(&app, s);
        crate::sysmod::withdraw(&app, SIGNIN_NOTE, s.as_str());
        // 3. The session itself (WebView profile).
        let removed = acc.remove_profile(s);
        if removed.is_err() || old.is_err() {
            // Still there: the next sign-in refuses to start on it and says why.
            acc.note_failure(s, "profile-locked", false);
        }
        Ok(emit_card(&app, s))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command(async)]
pub fn open_store_download(app: AppHandle, source: Source) -> Result<(), String> {
    let url = crate::getlauncher::page(&app, source).ok_or("no download page for this source")?;
    app.state::<AppState>().launch.run_untracked(&LaunchCmd::uri(url)).map_err(|e| e.to_string())
}

/// Opens the store launcher's install dialog for a game (owned or not). `id` is the id of one exact copy.
/// Answers "installer" (the install dialog was asked for) or "launcher" (the store has no install link, so only its
/// launcher was opened), so the UI never claims more than happened.
pub fn install_game_impl(app: &AppHandle, id: &str) -> Result<&'static str, String> {
    let state = app.state::<AppState>();
    let game = state.store.lock().map_err(|e| e.to_string())?.game(id).ok_or("unknown game")?;
    if game.away {
        return Err("the game is installed on a drive that is not connected".into());
    }
    // its links would open nothing
    if state.sources.iter().find(|x| x.id() == game.source).is_some_and(|s| !s.detect().installed) {
        return Err("the launcher is not installed".into());
    }
    let (cmd, kind) = match hex_accounts::urls::install_cmd(game.source, game.native_id()) {
        Some(c) => (c, "installer"),
        None => {
            let src = state.sources.iter().find(|x| x.id() == game.source).ok_or("no adapter for this launcher")?;
            match src.install_cmd(&game) {
                Ok(c) => (c, "installer"),
                Err(_) => (src.open_launcher_cmd().map_err(|e| e.to_string())?, "launcher"),
            }
        }
    };
    if crate::commands::client_missing(&state, game.source, &cmd) {
        return Err(hex_core::SourceError::NotInstalled.to_string());
    }
    let galaxy = crate::gogstart::Install::new(app, &game, &cmd);
    crate::prompts::expect(app, game.source, Some(id), crate::prompts::watch::Why::Install);
    state.launch.run_untracked(&cmd).map_err(|e| e.to_string())?;
    if let Some(g) = galaxy {
        g.follow(app);
    }
    Ok(kind)
}

/// Native ids of a store's games the user hid.
fn hidden_ids(app: &AppHandle, s: Source) -> std::collections::BTreeSet<String> {
    let state = app.state::<AppState>();
    let ids = state.store.lock().map(|st| st.hidden_ids()).unwrap_or_default();
    ids.iter().filter_map(|id| id.strip_prefix(s.as_str())?.strip_prefix(':').map(str::to_string)).collect()
}

/// Native ids of a store's games that are installed or were played in the last two weeks.
fn recent_ids(app: &AppHandle, s: Source) -> std::collections::BTreeSet<String> {
    let since = hex_store::now_unix() - 14 * 86_400;
    let state = app.state::<AppState>();
    let Ok(st) = state.store.lock() else { return Default::default() };
    let tiles = st.games_with_copies();
    let hot = |g: &hex_core::Game| g.installed || g.last_played.is_some_and(|t| t > since);
    // every copy of such a tile: EA lists the installed game and the bought offer under two ids
    let ids = tiles.iter().filter(|(g, _)| hot(g)).flat_map(|(_, ids)| ids);
    ids.filter_map(|id| id.strip_prefix(s.as_str())?.strip_prefix(':').map(str::to_string)).collect()
}

/// Once per start, shortly after the window is up: refreshes every signed-in account (keys, owned games). Never blocks the UI.
pub fn start_background_sync(app: &AppHandle) {
    if std::env::var("HEX_NO_ACCOUNTS").as_deref() == Ok("1") {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        // A failed sign-out may have left a session folder behind. Clean it before it can sign anybody in.
        for s in hex_accounts::card_sources() {
            if hex_accounts::can_sign_in(s) {
                let _ = accounts(&app).purge_stale_profile(s);
            }
        }
        std::thread::sleep(Duration::from_secs(6));
        for s in hex_accounts::card_sources() {
            if hex_accounts::can_sign_in(s) && accounts(&app).credential(s).is_some() {
                let _ = sync_blocking(&app, s);
            }
        }
        crate::itch::sync_at_start(&app);
    });
}

/// Debug builds only: `HEX_ACCOUNTS_PROBE=steam,epic,gog,ea` opens each store's login page in a hidden window with a throw-away
/// profile (under `HEX_DATA`), prints where it ended up after the redirects, and exits. Nothing is typed, nothing is read.
#[cfg(debug_assertions)]
pub fn probe_from_env(app: &AppHandle) {
    let Some(list) = crate::devenv::var("HEX_ACCOUNTS_PROBE") else { return };
    let app = app.clone();
    std::thread::spawn(move || {
        for name in list.split(',') {
            let Some(s) = Source::ALL.iter().copied().find(|s| s.as_str() == name.trim()) else { continue };
            let Some(url) = Accounts::login_url(s) else { continue };
            match open_web(&app, s, &url, SIGNIN_LABEL, false, "probe") {
                Ok(run) => {
                    std::thread::sleep(Duration::from_secs(14));
                    let now =
                        run.win.url().map(|u| nav::host_line(u.as_str()).map(|(h, https)| format!("{h} https={https} path={}", u.path())).unwrap_or_default());
                    eprintln!("[probe] {} -> {:?}; cookies-visible={}", s.as_str(), now, run.win.cookies().map(|c| c.len()).unwrap_or(0));
                    // Navigation gate: a foreign host must not load, and the bridge URL must be captured (value never printed).
                    let _ = run.win.eval("location.href='https://example.com/'");
                    std::thread::sleep(Duration::from_secs(3));
                    eprintln!("[probe] {} after foreign navigation: host={:?}", s.as_str(), current_host(&run.win));
                    let kind = if s == Source::Ea { "ea&token=PROBE" } else { "epic&code=PROBE" };
                    let _ = run.win.eval(format!("location.href='https://hex.invalid/capture?kind={kind}&n=probe'"));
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

/// A stable 16-byte WebKit profile id from the profile folder name (FNV-1a, two lanes), so each store keeps its own
/// cookies on macOS.
#[cfg(target_os = "macos")]
fn profile_store_id(profile: &std::path::Path) -> [u8; 16] {
    let name = profile.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let (mut a, mut b) = (0xcbf2_9ce4_8422_2325_u64, 0x8422_2325_cbf2_9ce4_u64);
    for byte in format!("hex-launcher/{name}").bytes() {
        a = (a ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        b = (b ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3).rotate_left(5);
    }
    let mut id = [0u8; 16];
    id[..8].copy_from_slice(&a.to_le_bytes());
    id[8..].copy_from_slice(&b.to_le_bytes());
    id
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Plain;
    impl hex_platform::Sealer for Plain {
        fn seal(&self, plain: &[u8]) -> hex_platform::Result<Vec<u8>> {
            Ok(plain.to_vec())
        }
        fn open(&self, sealed: &[u8]) -> hex_platform::Result<Vec<u8>> {
            Ok(sealed.to_vec())
        }
    }

    /// What a sync does to the card between the two looks, and what the bell hears of it.
    #[test]
    fn the_bell_hears_once_that_a_sign_in_has_ended() {
        let d = std::env::temp_dir().join(format!("hex-test-signin-note-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let acc = Accounts::open_with(&d, Arc::new(Plain));
        let s = Source::Epic;
        let sign_in = || acc.store_credential(s, Credential { refresh_token: Some("made-up".into()), ..Default::default() }).unwrap();
        let sync = |what: &dyn Fn()| {
            let was = expired(&acc, s);
            what();
            signin_note(was, expired(&acc, s))
        };
        sign_in();
        assert_eq!(sync(&|| {}), Some(false), "a good sync: no note may stand");
        assert_eq!(sync(&|| acc.note_soft_failure(s, "network")), Some(false), "no connection says nothing about the account");
        assert_eq!(sync(&|| acc.note_failure(s, "session-expired", true)), Some(true));
        assert_eq!(sync(&|| acc.note_failure(s, "session-expired", true)), None, "told already, also when the list was cleared since");
        assert_eq!(sync(&|| acc.note_soft_failure(s, "network")), None, "still ended: the note stays");
        assert_eq!(sync(&sign_in), Some(false));
        assert_eq!(sync(&|| acc.note_failure(s, "session-expired", true)), Some(true), "ended again");
        let _ = std::fs::remove_dir_all(&d);
    }
}
