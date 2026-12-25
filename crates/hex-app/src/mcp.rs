//! MCP for AI assistants (Claude Desktop, Claude Code, ...): the app side. Off by default, one switch in Settings.
//!
//! The server itself (tools, token handshake, rate limit, audit) lives in the `hex-mcp` crate. This file connects it to the app:
//! the named pipe listener, the data the tools may read, the in-app confirmation for `launch_game` and the Settings commands.
//! Security model: docs/mcp.md. `hex-launcher.exe --mcp` is the other end, a stdio bridge to the pipe (see `run_companion`).

use crate::state::AppState;
#[cfg(windows)]
use hex_mcp::pipe::{self, Listener, SharedToken};
use hex_mcp::{AuditEntry, AuditLog, Backend, Decision, Limits, TokenStore, UserServer};
#[cfg(not(windows))]
use pipe_stub::{self as pipe, Listener, SharedToken};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

type CmdResult<T> = Result<T, String>;

/// The MCP transport is a Windows named pipe. Elsewhere the UI hides the section (`platform_capabilities.features.mcp`)
/// and these stand-ins just keep the file compiling.
#[cfg(not(windows))]
mod pipe_stub {
    use std::sync::{Arc, RwLock};
    pub type SharedToken = Arc<RwLock<String>>;
    pub struct Listener;
    pub fn listen(_name: String, _token: SharedToken, _server: hex_mcp::UserServer) -> std::io::Result<Listener> {
        Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "MCP needs the Windows named pipe"))
    }
    pub async fn bridge(_root: &std::path::Path) -> i32 {
        eprintln!("Hex Launcher: the MCP bridge is only available on Windows.");
        2
    }
}

const CFG_FILE: &str = "mcp.json";
/// How long the user has to answer "start this game?" before it counts as "no".
const CONFIRM_WAIT: Duration = Duration::from_secs(60);
pub const EVENT_CONFIRM: &str = "mcp-confirm";
pub const EVENT_CHANGED: &str = "mcp-changed";

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Cfg {
    enabled: bool,
    /// Assistants (by the name they report) that may start games without asking, for 24 hours after "always".
    always: Vec<Trust>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Trust {
    name: String,
    /// Unix seconds.
    until: i64,
}

const TRUST_SECS: i64 = 24 * 3600;

struct Pending {
    id: u64,
    tx: mpsc::Sender<Decision>,
}

pub struct Mcp {
    root: PathBuf,
    cfg: Mutex<Cfg>,
    token: SharedToken,
    audit: Arc<AuditLog>,
    listener: Mutex<Option<Listener>>,
    last_error: Mutex<Option<String>>,
    pending: Mutex<Option<Pending>>,
    next_id: std::sync::atomic::AtomicU64,
}

/// Waits for a file that is held for a moment. A damaged one is "off", and no older copy with the switch on takes its place.
fn read_cfg(root: &std::path::Path) -> Cfg {
    hex_store::persist::read_json(&root.join(CFG_FILE)).ok().flatten().unwrap_or_default()
}

impl Mcp {
    /// `root` is the base data root shared by profiles: the token, the switch and the log belong to the install.
    pub fn open(root: &std::path::Path) -> Mcp {
        let cfg = read_cfg(root);
        Mcp {
            root: root.to_path_buf(),
            cfg: Mutex::new(cfg),
            token: Arc::new(RwLock::new(String::new())),
            audit: Arc::new(AuditLog::open(root)),
            listener: Mutex::new(None),
            last_error: Mutex::new(None),
            pending: Mutex::new(None),
            next_id: std::sync::atomic::AtomicU64::new(1),
        }
    }

    fn save(&self) {
        let c = self.cfg.lock().unwrap_or_else(|p| p.into_inner()).clone();
        // held at the start and free now: what the user has just chosen counts, or an "off" would be gone at the next start
        let _ = read_cfg(&self.root);
        // whole or not at all: a half-written file would switch the assistant off
        let _ = hex_store::persist::write_json_atomic(&self.root.join(CFG_FILE), &c);
    }

    fn enabled(&self) -> bool {
        self.cfg.lock().unwrap_or_else(|p| p.into_inner()).enabled
    }

    fn running(&self) -> bool {
        self.listener.lock().unwrap_or_else(|p| p.into_inner()).is_some()
    }

    /// Opens the pipe, creating the token on first use. Does nothing when it already runs.
    fn start(&self, app: &AppHandle) -> Result<(), String> {
        if self.running() {
            return Ok(());
        }
        let token = TokenStore::new(&self.root).load_or_create().map_err(|e| e.to_string())?;
        *self.token.write().unwrap_or_else(|p| p.into_inner()) = token;
        let backend: Arc<dyn Backend> = Arc::new(AppBackend { app: app.clone() });
        let server = UserServer::new(backend, self.audit.clone(), Limits::default());
        let name = hex_mcp::pipe_name(&self.root);
        // A pipe closed a moment ago may take a few ms to disappear.
        let mut last = String::new();
        for _ in 0..20 {
            let (n, t, s) = (name.clone(), self.token.clone(), server.clone());
            match tauri::async_runtime::block_on(async move { pipe::listen(n, t, s) }) {
                Ok(l) => {
                    *self.listener.lock().unwrap_or_else(|p| p.into_inner()) = Some(l);
                    *self.last_error.lock().unwrap_or_else(|p| p.into_inner()) = None;
                    return Ok(());
                }
                Err(e) => {
                    last = e.to_string();
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
        }
        Err(format!("cannot open the local pipe: {last}"))
    }

    fn stop(&self) {
        let l = self.listener.lock().unwrap_or_else(|p| p.into_inner()).take();
        #[allow(clippy::drop_non_drop, reason = "the Windows listener closes the pipe on drop; the stub elsewhere has no Drop")]
        drop(l); // closes the pipe and every session

        // A question that is still open counts as "no".
        if let Some(p) = self.pending.lock().unwrap_or_else(|p| p.into_inner()).take() {
            let _ = p.tx.send(Decision::Deny);
        }
    }

    fn trusted(&self, client: &str) -> bool {
        let now = hex_store::now_unix();
        self.cfg.lock().unwrap_or_else(|p| p.into_inner()).always.iter().any(|c| c.name == client && c.until > now)
    }
}

/// Opens the pipe when the switch was left on. Called once the window exists.
pub fn start_if_enabled(app: &AppHandle) {
    if std::env::var("HEX_NO_MCP").as_deref() == Ok("1") {
        return;
    }
    let mcp = app.state::<AppState>().mcp.clone();
    if mcp.enabled() && !crate::family::is_child() {
        if let Err(e) = mcp.start(app) {
            *mcp.last_error.lock().unwrap_or_else(|p| p.into_inner()) = Some(e);
        }
    }
}

// ---- data the tools may read

struct AppBackend {
    app: AppHandle,
}

fn game_json(g: &hex_core::Game) -> Value {
    let mut v = json!({
        "id": g.id, "title": g.title, "launcher": g.source.as_str(), "installed": g.installed, "owned": g.owned,
        "favorite": g.favorite, "status": g.status, "collections": g.collections,
        "playtimeMin": g.playtime_secs / 60, "playtimeFrom": g.playtime_from, "lastPlayed": g.last_played,
    });
    if g.away {
        v["driveOffline"] = json!(true);
    }
    v
}

fn money(m: &hex_shop::money::Money) -> Value {
    json!({ "amount": m.minor as f64 / 100.0, "currency": m.currency })
}

impl AppBackend {
    fn state(&self) -> State<'_, AppState> {
        self.app.state::<AppState>()
    }
    fn games(&self) -> Result<Vec<hex_core::Game>, String> {
        let st = self.state().store.lock().map_err(|_| "library is busy".to_string())?.shown_games();
        Ok(st.into_iter().filter(|g| !g.hidden).collect())
    }
    fn owned(&self) -> hex_shop::Owned {
        let state = self.state();
        let Ok(st) = state.store.lock() else { return hex_shop::Owned::default() };
        owned_of(&st)
    }
}

/// What the store answers call "owned": never a hidden game, an assistant does not hear of those.
fn owned_of(st: &hex_store::Store) -> hex_shop::Owned {
    let hidden = st.hidden_ids();
    let list = st
        .copy_ids()
        .into_iter()
        .filter(|id| !hidden.contains(id))
        .filter_map(|id| st.game(&id))
        .filter(hex_core::Game::is_bought)
        .map(|g| hex_shop::OwnedRef { id: g.id, title: g.title, installed: g.installed })
        .collect();
    hex_shop::Owned::new(list)
}

impl Backend for AppBackend {
    fn closed(&self) -> Option<&'static str> {
        crate::family::is_shut().then_some("Hex Launcher is locked or a child profile is open: assistants get no answers now.")
    }

    fn list_games(&self, q: &hex_mcp::args::ListGames) -> Result<Value, String> {
        let text = q.text.as_deref().map(|t| t.to_lowercase());
        let mut v: Vec<hex_core::Game> = self
            .games()?
            .into_iter()
            .filter(|g| q.installed.is_none_or(|i| g.installed == i))
            .filter(|g| q.favorite.is_none_or(|f| g.favorite == f))
            .filter(|g| q.source.as_deref().is_none_or(|s| g.source.as_str() == s))
            .filter(|g| q.status.is_none_or(|s| g.status.as_deref() == Some(s.as_str())))
            .filter(|g| q.collection.as_deref().is_none_or(|c| g.collections.iter().any(|x| x.eq_ignore_ascii_case(c))))
            .filter(|g| text.as_deref().is_none_or(|t| [Some(&g.title), g.original_title.as_ref()].into_iter().flatten().any(|x| x.to_lowercase().contains(t))))
            .collect();
        use hex_mcp::args::Sort;
        match q.sort.unwrap_or(Sort::Title) {
            Sort::Title => v.sort_by_key(|g| g.title.to_lowercase()),
            Sort::Playtime => v.sort_by(|a, b| b.playtime_secs.cmp(&a.playtime_secs).then(a.title.cmp(&b.title))),
            Sort::LastPlayed => v.sort_by(|a, b| b.last_played.cmp(&a.last_played).then(a.title.cmp(&b.title))),
            Sort::Added => v.sort_by(|a, b| b.added_at.cmp(&a.added_at).then(a.title.cmp(&b.title))),
        }
        let total = v.len();
        let items: Vec<Value> = v.iter().skip(q.offset.unwrap_or(0) as usize).take(q.limit()).map(game_json).collect();
        Ok(json!({ "total": total, "returned": items.len(), "games": items }))
    }

    fn game_info(&self, id: &str) -> Result<Value, String> {
        let state = self.state();
        let st = state.store.lock().map_err(|_| "library is busy".to_string())?;
        let tile = st.tile(id).filter(|g| !g.hidden).ok_or("no such game")?;
        let ids: Vec<String> = st.copies(id).into_iter().map(|g| g.id).collect();
        let mut sessions: Vec<_> = st.all_sessions().into_iter().filter(|(i, _, _)| ids.contains(i)).map(|(_, _, s)| s).collect();
        sessions.sort_by_key(|s| std::cmp::Reverse(s.start));
        let mut v = game_json(&tile);
        v["title"] = json!(st.shown_title(id));
        v["addedAt"] = json!(tile.added_at);
        v["sizeBytes"] = json!(tile.size_bytes);
        v["otherLaunchers"] = json!(st.alternatives(id).iter().map(|g| g.source.as_str()).collect::<Vec<_>>());
        v["sessionCount"] = json!(sessions.len());
        v["lastSessions"] = json!(sessions.iter().take(5).map(|s| json!({ "start": s.start, "minutes": s.secs / 60 })).collect::<Vec<_>>());
        Ok(v)
    }

    fn recently_played(&self, limit: usize) -> Result<Value, String> {
        let mut v: Vec<_> = self.games()?.into_iter().filter(|g| g.last_played.is_some()).collect();
        v.sort_by_key(|g| std::cmp::Reverse(g.last_played));
        Ok(json!({ "games": v.iter().take(limit).map(game_json).collect::<Vec<_>>() }))
    }

    fn not_played_for(&self, days: u32, limit: usize, installed_only: bool) -> Result<Value, String> {
        let cutoff = hex_store::now_unix() - days as i64 * 86_400;
        let mut v: Vec<_> = self
            .games()?
            .into_iter()
            .filter(|g| if installed_only { g.installed } else { g.owned })
            .filter(|g| g.last_played.is_none_or(|t| t < cutoff))
            .collect();
        // Never played first, then the longest idle.
        v.sort_by(|a, b| a.last_played.cmp(&b.last_played).then(a.title.cmp(&b.title)));
        let total = v.len();
        Ok(json!({ "total": total, "games": v.iter().take(limit).map(game_json).collect::<Vec<_>>() }))
    }

    fn stats(&self, year: Option<i32>, tz_offset_min: i32) -> Result<Value, String> {
        let log = self.state().store.lock().map_err(|_| "library is busy".to_string())?.play_log();
        let zone = hex_store::zone::Zone::fixed(tz_offset_min);
        let s = crate::stats::build(&log, hex_store::now_unix(), &zone, None);
        // The per-month breakdown of one year (default: the current one) comes from the monthly views.
        let y = year.unwrap_or_else(|| s.monthly.month.get(..4).and_then(|v| v.parse().ok()).unwrap_or(1970));
        let months = crate::stats::year_months(&log, &zone, y);
        let p = |x: &crate::stats::Period| json!({ "minutes": x.secs / 60, "sessions": x.sessions, "games": x.games });
        let top =
            |t: &[crate::stats::TopGame]| t.iter().map(|g| json!({ "title": g.title, "minutes": g.secs / 60, "sessions": g.sessions })).collect::<Vec<_>>();
        let years: Vec<i32> =
            s.months.iter().filter_map(|m| m.get(..4).and_then(|v| v.parse().ok())).collect::<std::collections::BTreeSet<i32>>().into_iter().rev().collect();
        Ok(json!({
            "totalMinutes": s.total_secs / 60, "totalSessions": s.total_sessions,
            "today": p(&s.today), "week": p(&s.week), "month": p(&s.month),
            "year": { "year": y, "minutes": months.iter().map(|m| m.secs).sum::<u64>() / 60, "sessions": months.iter().map(|m| m.sessions).sum::<u32>(),
                      "minutesByMonth": months.iter().map(|m| m.secs / 60).collect::<Vec<_>>() },
            "topLast30Days": top(&s.top), "yearsWithData": years,
        }))
    }

    fn wishlist_deals(&self) -> Result<Value, String> {
        let list = self.state().shop.wishlist(&self.owned());
        let items: Vec<Value> = list
            .iter()
            .map(|w| {
                json!({
                    "title": w.item.title, "free": w.item.free, "comingSoon": w.item.coming_soon,
                    "price": w.price_now.as_ref().map(|p| money(&p.money)),
                    "regularPrice": w.price_now.as_ref().and_then(|p| p.initial.as_ref().map(money)),
                    "discountPercent": w.price_now.as_ref().map(|p| p.discount_percent).unwrap_or(0),
                    "lowestSeen": w.low.as_ref().map(money), "target": w.target.as_ref().map(money), "targetReached": w.target_hit,
                })
            })
            .collect();
        let mut sorted = items;
        sorted.sort_by(|a, b| b["discountPercent"].as_u64().cmp(&a["discountPercent"].as_u64()));
        Ok(json!({ "count": sorted.len(), "items": sorted }))
    }

    fn search_store(&self, term: &str, limit: usize) -> Result<Value, String> {
        let items = self.state().shop.search(term, &self.owned());
        let v: Vec<Value> = items
            .iter()
            .take(limit)
            .map(|i| {
                json!({
                    "title": i.title, "price": i.price.as_ref().map(|p| money(&p.money)), "discountPercent": i.price.as_ref().map(|p| p.discount_percent).unwrap_or(0),
                    "free": i.free, "owned": serde_json::to_value(i.ownership.clone()).unwrap_or(Value::Null), "inWishlist": i.in_wishlist, "comingSoon": i.coming_soon,
                })
            })
            .collect();
        let mut out = json!({ "items": v });
        if items.first().is_some_and(|i| i.guess) {
            out["note"] = json!("The store has no game of that name. These only have a similar one.");
        }
        Ok(out)
    }

    fn friends_enabled(&self) -> bool {
        self.state().friends.enabled()
    }

    fn friends_online(&self) -> Result<Value, String> {
        let view = self.state().friends.view();
        if !view.enabled {
            return Err("The Friends panel is switched off in Hex.".into());
        }
        if self.state().friends.in_the_dark() {
            return Err("Hex has not read the friends' status recently. Open the Friends panel to refresh it.".into());
        }
        let list: Vec<Value> = view
            .people
            .iter()
            .filter(|p| p.state.is_up() || p.game.is_some())
            // the account's own name: what the user calls a friend is nobody else's business
            .map(|p| json!({ "name": p.accounts.first().map_or(&p.name, |a| &a.name), "status": serde_json::to_value(p.state).unwrap_or(Value::Null), "playing": p.game.as_ref().map(|g| g.title.clone()), "platforms": p.accounts.iter().map(|a| a.platform.clone()).collect::<Vec<_>>() }))
            .collect();
        Ok(json!({ "online": view.online, "inGame": view.in_game, "friends": list }))
    }

    fn game_title(&self, id: &str) -> Option<String> {
        let state = self.state();
        let st = state.store.lock().ok()?;
        st.game(id).filter(|g| !g.hidden && g.is_ready())?;
        st.shown_title(id)
    }

    fn client_trusted(&self, client: &str) -> bool {
        self.state().mcp.trusted(client)
    }

    fn trust_client(&self, client: &str) {
        let mcp = self.state().mcp.clone();
        {
            let mut c = mcp.cfg.lock().unwrap_or_else(|p| p.into_inner());
            let now = hex_store::now_unix();
            c.always.retain(|x| x.until > now && x.name != client);
            if c.always.len() < 16 {
                c.always.push(Trust { name: client.to_string(), until: now + TRUST_SECS });
            }
        }
        mcp.save();
        let _ = self.app.emit(EVENT_CHANGED, ());
    }

    fn confirm_launch(&self, client: &str, id: &str, title: &str) -> Decision {
        let mcp = self.state().mcp.clone();
        let (tx, rx) = mpsc::channel();
        let qid = mcp.next_id.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        *mcp.pending.lock().unwrap_or_else(|p| p.into_inner()) = Some(Pending { id: qid, tx });
        // The question must be seen without stealing the keyboard from a running game: a hidden window is shown without
        // activation and the taskbar button flashes while the launcher is in the background.
        if let Some(w) = self.app.get_webview_window("main") {
            #[cfg(windows)]
            if let Ok(h) = w.hwnd() {
                use windows_sys::Win32::UI::WindowsAndMessaging::{FlashWindowEx, ShowWindow, FLASHWINFO, FLASHW_TIMERNOFG, FLASHW_TRAY, SW_SHOWNOACTIVATE};
                let hw = h.0 as _;
                #[allow(unsafe_code, reason = "Win32 ShowWindow / FlashWindowEx on the main window")]
                // SAFETY: `hw` is the live main window handle from Tauri; FLASHWINFO is fully initialised with its size set.
                unsafe {
                    if !w.is_visible().unwrap_or(true) {
                        // its page sleeps in the tray: without this the window is black, and a click on it does not wake it either
                        crate::sysmod::set_webview_visible(&w, true);
                        ShowWindow(hw, SW_SHOWNOACTIVATE);
                    }
                    let fi = FLASHWINFO {
                        cbSize: std::mem::size_of::<FLASHWINFO>() as u32,
                        hwnd: hw,
                        dwFlags: FLASHW_TRAY | FLASHW_TIMERNOFG,
                        uCount: 8,
                        dwTimeout: 0,
                    };
                    FlashWindowEx(&fi);
                }
            }
            #[cfg(not(windows))]
            if !w.is_visible().unwrap_or(true) {
                crate::sysmod::set_webview_visible(&w, true);
                let _ = w.show();
            }
        }
        let _ = self.app.emit(EVENT_CONFIRM, json!({ "id": qid, "client": client, "gameId": id, "title": title }));
        let d = rx.recv_timeout(CONFIRM_WAIT).unwrap_or(Decision::Timeout);
        let mut p = mcp.pending.lock().unwrap_or_else(|p| p.into_inner());
        if p.as_ref().is_some_and(|x| x.id == qid) {
            *p = None;
        }
        let _ = self.app.emit(EVENT_CHANGED, ());
        d
    }

    fn launch(&self, id: &str) -> Result<(), String> {
        let installed = self.state().store.lock().map_err(|_| "library is busy".to_string())?.game(id).is_some_and(|g| g.installed);
        if !installed {
            return Err("the game is not installed (installing is not something an assistant can start)".into());
        }
        crate::saves::travel::play_asked(&self.app, id)
    }
}

// ---- Settings commands

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    enabled: bool,
    running: bool,
    error: Option<String>,
    protocol: &'static str,
    exe: String,
    claude_desktop: String,
    claude_code: String,
    generic: String,
    trusted: Vec<String>,
}

fn exe_path() -> String {
    std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "hex-launcher.exe".into())
}

fn view(mcp: &Mcp) -> View {
    let exe = exe_path();
    let data = std::env::var("HEX_DATA").ok().filter(|v| !v.is_empty());
    let mut server = json!({ "command": exe, "args": ["--mcp"] });
    if let Some(d) = &data {
        server["env"] = json!({ "HEX_DATA": d });
    }
    let desktop = serde_json::to_string_pretty(&json!({ "mcpServers": { "hex-launcher": server } })).unwrap_or_default();
    let env_flag = data.as_ref().map(|d| format!(" --env HEX_DATA=\"{d}\"")).unwrap_or_default();
    View {
        enabled: mcp.enabled(),
        running: mcp.running(),
        error: mcp.last_error.lock().unwrap_or_else(|p| p.into_inner()).clone(),
        protocol: hex_mcp::PROTOCOL_VERSION,
        claude_code: format!("claude mcp add --scope user hex-launcher{env_flag} -- \"{exe}\" --mcp"),
        generic: format!("command: {exe}\nargs: --mcp\ntransport: stdio"),
        claude_desktop: desktop,
        exe,
        trusted: {
            let now = hex_store::now_unix();
            mcp.cfg.lock().unwrap_or_else(|p| p.into_inner()).always.iter().filter(|x| x.until > now).map(|x| x.name.clone()).collect()
        },
    }
}

fn changed(app: &AppHandle) {
    let _ = app.emit(EVENT_CHANGED, ());
}

#[tauri::command]
pub fn mcp_get(state: State<'_, AppState>) -> View {
    view(&state.mcp)
}

#[tauri::command]
pub async fn mcp_set_enabled(app: AppHandle, state: State<'_, AppState>, enabled: bool) -> CmdResult<View> {
    let mcp = state.mcp.clone();
    // Opening the pipe can wait a few ms for the old name to disappear, so not on the UI thread.
    tauri::async_runtime::spawn_blocking(move || {
        mcp.cfg.lock().unwrap_or_else(|p| p.into_inner()).enabled = enabled;
        mcp.save();
        if enabled {
            if let Err(e) = mcp.start(&app) {
                *mcp.last_error.lock().unwrap_or_else(|p| p.into_inner()) = Some(e);
            }
        } else {
            mcp.stop();
            *mcp.last_error.lock().unwrap_or_else(|p| p.into_inner()) = None;
        }
        mcp.audit.record("settings", if enabled { "mcp_on" } else { "mcp_off" }, "ok", "");
        changed(&app);
        view(&mcp)
    })
    .await
    .map_err(|e| e.to_string())
}

/// "Revoke access": a new token (old copies and open sessions stop working) and "always allow" is forgotten.
#[tauri::command]
pub async fn mcp_revoke(app: AppHandle, state: State<'_, AppState>) -> CmdResult<View> {
    let mcp = state.mcp.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let was = mcp.running();
        mcp.stop();
        let rotated = TokenStore::new(&mcp.root).rotate();
        if rotated.is_ok() {
            mcp.cfg.lock().unwrap_or_else(|p| p.into_inner()).always.clear();
            mcp.save();
            mcp.audit.record("settings", "revoke", "ok", "");
        }
        // Restart either way: if the new token could not be written the old one stays valid and the pipe must not stay closed.
        if was || mcp.enabled() {
            if let Err(e) = mcp.start(&app) {
                *mcp.last_error.lock().unwrap_or_else(|p| p.into_inner()) = Some(e);
            }
        }
        changed(&app);
        rotated.map(|_| view(&mcp)).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Forgets "always allow" only, the token stays.
#[tauri::command(async)]
pub fn mcp_forget_clients(app: AppHandle, state: State<'_, AppState>) -> View {
    let mcp = state.mcp.clone();
    mcp.cfg.lock().unwrap_or_else(|p| p.into_inner()).always.clear();
    mcp.save();
    changed(&app);
    view(&mcp)
}

#[tauri::command(async)]
pub fn mcp_audit(state: State<'_, AppState>, limit: Option<usize>) -> Vec<AuditEntry> {
    state.mcp.audit.recent(limit.unwrap_or(50).min(300))
}

#[tauri::command(async)]
pub fn mcp_audit_clear(app: AppHandle, state: State<'_, AppState>) {
    state.mcp.audit.clear();
    changed(&app);
}

/// The answer to the confirmation question: `once`, `always` or `deny`. A stale question id is ignored.
#[tauri::command]
pub fn mcp_answer(state: State<'_, AppState>, id: u64, decision: String) {
    let d = match decision.as_str() {
        "once" => Decision::Once,
        "always" => Decision::Always,
        _ => Decision::Deny,
    };
    let mut p = state.mcp.pending.lock().unwrap_or_else(|p| p.into_inner());
    if p.as_ref().is_some_and(|x| x.id == id) {
        if let Some(x) = p.take() {
            let _ = x.tx.send(d);
        }
    }
}

/// `hex-launcher.exe --mcp`: the stdio end of the pipe. Never starts the app, exits with a message when it is not running.
pub fn run_companion() -> i32 {
    let root = hex_store::Paths::default_root();
    let code = tauri::async_runtime::block_on(pipe::bridge(&root));
    // stdin is a blocking read, so exit without waiting for it.
    std::process::exit(code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_core::{LauncherInfo, ScannedGame, Source};

    /// A backup program reads the file while Hex starts.
    #[cfg(windows)]
    #[test]
    fn a_file_in_use_at_the_start_stays_until_the_user_chooses() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = std::env::temp_dir().join(format!("hex-mcp-held-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let file = d.join(CFG_FILE);
        std::fs::write(&file, r#"{"enabled":true}"#).unwrap();
        let hold = std::fs::File::options().read(true).share_mode(0).open(&file).unwrap();
        let mcp = Mcp::open(&d);
        assert!(!mcp.enabled());
        drop(hold);
        assert!(read_cfg(&d).enabled);
        let hold = std::fs::File::options().read(true).share_mode(0).open(&file).unwrap();
        let mcp = Mcp::open(&d);
        drop(hold);
        mcp.save();
        assert!(!read_cfg(&d).enabled, "an off that is chosen is kept");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// docs/mcp.md: an assistant never hears of a hidden game, and the store must not tell it "you own this" either.
    #[test]
    fn the_store_answers_do_not_give_a_hidden_game_away() {
        let d = std::env::temp_dir().join(format!("hex-mcp-owned-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut st = hex_store::Store::open(hex_store::Paths::new(&d)).unwrap();
        let info = || LauncherInfo { installed: true, exe: None };
        let game = |s, id: &str, title: &str| ScannedGame::new(s, id, title, true);
        let steam = vec![game(Source::Steam, "1", "Doom"), game(Source::Steam, "2", "Quake")];
        for (source, games) in [(Source::Steam, steam), (Source::Epic, vec![game(Source::Epic, "a", "Doom")])] {
            st.apply_scan(vec![hex_sources::ScanReport { source, info: info(), result: Ok(games) }]).unwrap();
        }
        let says = |st: &hex_store::Store| ["steam:1", "epic:a", "steam:2"].map(|k| owned_of(st).check(k, "").owned);
        assert_eq!(says(&st), [true, true, true]);
        st.set_hidden("steam:1", true).unwrap();
        assert_eq!(says(&st), [false, false, true], "every copy of the hidden tile");
        assert!(!owned_of(&st).check("steam:999", "Doom").owned, "nor by its title");
        drop(st);
        let _ = std::fs::remove_dir_all(&d);
    }
}
