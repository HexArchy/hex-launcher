//! Steam account switcher: the Tauri side. The logic (loginusers.vdf, order of steps, owners of games) and its tests are in
//! `hex_accounts::steamswitch`; this file gives it the real client ([`hex_platform::SteamClient`] through [`RealEnv`]) and the commands.
//! No password is ever read or typed: if Steam needs one it shows its own sign-in window.
//! Safety: the mutating parts of [`RealEnv`] refuse to run under `cargo test`.

use crate::state::AppState;
use hex_accounts::steamswitch::{self as sw, GameOwner, SteamAccountsView, SteamEnv, Switched};
use hex_core::Source;
use serde::Serialize;
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

type CmdResult<T> = Result<T, String>;

pub const EVENT: &str = "steam-accounts-changed";
/// After the restart: how long Steam may take to sign the account in (it may show a password window instead; then we stop waiting).
const SIGN_IN_WAIT: Duration = Duration::from_secs(120);

static BUSY: AtomicBool = AtomicBool::new(false);

/// Held by whoever closes Steam and starts it again.
pub(crate) struct OnlyOne;

pub(crate) fn only_one() -> CmdResult<OnlyOne> {
    if BUSY.swap(true, Ordering::SeqCst) {
        return Err("busy".into());
    }
    Ok(OnlyOne)
}

impl Drop for OnlyOne {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::SeqCst);
    }
}

pub struct RealEnv {
    root: PathBuf,
}

impl RealEnv {
    pub fn new(root: PathBuf) -> RealEnv {
        RealEnv { root }
    }
}

pub(crate) fn client() -> &'static dyn hex_platform::SteamClient {
    crate::platform::get().steam()
}

impl SteamEnv for RealEnv {
    fn root(&self) -> PathBuf {
        self.root.clone()
    }
    fn auto_login_user(&self) -> Option<String> {
        client().auto_login(&self.root)
    }
    fn active_account_id(&self) -> u32 {
        client().active_user(&self.root)
    }
    fn set_auto_login(&self, account: &str) -> io::Result<()> {
        if cfg!(test) {
            return Err(io::Error::other("the real registry is never written by tests"));
        }
        client().set_auto_login(&self.root, account).map_err(io::Error::other)
    }
    fn running_app_id(&self) -> u32 {
        client().running_app().unwrap_or(0)
    }
    fn running(&self) -> bool {
        client().running(&self.root)
    }
    fn started_silent(&self) -> bool {
        client().started_silent(&self.root)
    }
    fn shutdown(&self) -> io::Result<()> {
        if cfg!(test) {
            return Err(io::Error::other("Steam is never shut down by tests"));
        }
        client().shutdown(&self.root).map_err(io::Error::other)
    }
    fn start(&self, silent: bool) -> io::Result<()> {
        if cfg!(test) {
            return Err(io::Error::other("Steam is never started by tests"));
        }
        client().start(&self.root, silent).map_err(io::Error::other)
    }
    fn pause(&self, d: Duration) {
        std::thread::sleep(d);
    }
}

pub(crate) fn env(app: &AppHandle) -> Option<RealEnv> {
    hex_store::steamart::steam_root_from(&app.state::<AppState>().sources).map(RealEnv::new)
}

/// The account Steam is signed in with (64-bit id).
pub(crate) fn active_steam_id(app: &AppHandle) -> Option<String> {
    let e = env(app)?;
    let users = sw::read_users(&sw::SteamEnv::root(&e));
    sw::active_user(&e, &users).map(|u| u.steam_id.clone())
}

/// The app Steam itself reports as running (0: none), also when it was not started through Hex.
pub(crate) fn steam_running_app(app: &AppHandle) -> u32 {
    env(app).map_or(0, |e| sw::SteamEnv::running_app_id(&e))
}

/// Steam runs and nobody is signed in: the window it shows is the sign-in.
pub(crate) fn nobody_signed_in(app: &AppHandle) -> bool {
    env(app).is_some_and(|e| sw::SteamEnv::running(&e) && sw::SteamEnv::active_account_id(&e) == 0)
}

fn emit_view(app: &AppHandle) {
    if let Some(e) = env(app) {
        let _ = app.emit(EVENT, sw::view(&e));
    }
}

/// Steam games that are launching or running through Hex: closing Steam under them would end them.
pub(crate) fn steam_game_active(app: &AppHandle) -> bool {
    let st = app.state::<AppState>();
    // every copy, not only the tiles: a Steam copy runs too when another store's one is the tile
    let ids: Vec<String> = st.store.lock().map(|s| s.every_copy().into_iter().map(|g| g.id).collect()).unwrap_or_default();
    let steam = format!("{}:", Source::Steam.as_str());
    ids.iter().any(|id| id.starts_with(&steam) && st.launch.is_active(id))
}

/// `light`: without pictures and numbers of games, which cost a read of every manifest (before a start).
#[tauri::command]
pub async fn steam_accounts(app: AppHandle, light: Option<bool>) -> CmdResult<SteamAccountsView> {
    let read = if light == Some(true) { sw::view_light } else { sw::view };
    tauri::async_runtime::spawn_blocking(move || env(&app).map(|e| read(&e)).unwrap_or_default()).await.map_err(|e| e.to_string())
}

/// The account that owns an installed Steam game; None when unknown (not installed, not Steam, no such local account).
#[tauri::command]
pub async fn steam_game_owner(app: AppHandle, id: String) -> CmdResult<Option<GameOwner>> {
    tauri::async_runtime::spawn_blocking(move || {
        let appid = crate::details::resolve_appid(&app, &id)?;
        let installed = app.state::<AppState>().store.lock().ok()?.game(&id).is_some_and(|g| g.source == Source::Steam && g.is_ready());
        if !installed {
            return None;
        }
        sw::owner_of(&env(&app)?, appid)
    })
    .await
    .map_err(|e| e.to_string())
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SwitchReply {
    /// `already` | `switched` | `login` (Steam is up but waits for the user's own sign-in)
    pub status: &'static str,
    pub played: bool,
}

/// Switch Steam to `steam_id`; with `play_id` start that game once the account is signed in.
#[tauri::command]
pub async fn steam_switch(app: AppHandle, steam_id: String, play_id: Option<String>) -> CmdResult<SwitchReply> {
    if crate::devenv::is_set("HEX_DRY_RUN") {
        return Err("dry-run".into());
    }
    let _only = only_one()?;
    tauri::async_runtime::spawn_blocking(move || run_switch(&app, &steam_id, play_id.as_deref())).await.map_err(|e| e.to_string())?
}

fn run_switch(app: &AppHandle, steam_id: &str, play_id: Option<&str>) -> CmdResult<SwitchReply> {
    let env = env(app).ok_or("no-steam")?;
    if client().is_our_host() {
        return Err("no-steam".into()); // the UI does not offer it there
    }
    if steam_game_active(app) {
        return Err("game-running".into());
    }
    // the other account may have to sign in again, in Steam's window
    crate::prompts::expect(app, Source::Steam, None, crate::prompts::watch::Why::Restart);
    let done = sw::switch(&env, steam_id, sw::SHUTDOWN_WAIT).map_err(|e| e.code().to_string());
    emit_view(app);
    let status = match done? {
        Switched::Already => "already",
        Switched::Done { .. } => {
            let t0 = Instant::now();
            while !sw::is_signed_in(&env, steam_id) && t0.elapsed() < SIGN_IN_WAIT {
                std::thread::sleep(Duration::from_secs(1));
            }
            emit_view(app);
            if sw::is_signed_in(&env, steam_id) {
                "switched"
            } else {
                "login"
            }
        }
    };
    let mut played = false;
    if let (Some(id), true) = (play_id, status != "login") {
        // Steam needs a moment after the sign-in before it takes a launch request
        if status == "switched" {
            std::thread::sleep(Duration::from_secs(3));
        }
        played = crate::saves::travel::play_asked(app, id).is_ok();
    }
    Ok(SwitchReply { status, played })
}

/// Forget a saved Steam sign-in on this PC (the account itself is not touched). Refused while Steam runs and for the active account.
#[tauri::command]
pub async fn steam_forget(app: AppHandle, steam_id: String) -> CmdResult<()> {
    if crate::devenv::is_set("HEX_DRY_RUN") {
        return Err("dry-run".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let e = env(&app).ok_or_else(|| "no-steam".to_string())?;
        let r = sw::forget(&e, &steam_id).map_err(|x| x.code().to_string());
        emit_view(&app);
        r
    })
    .await
    .map_err(|e| e.to_string())?
}
