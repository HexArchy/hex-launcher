//! Steam account switcher: the Tauri side. The logic (loginusers.vdf, order of steps, owners of games) and its tests are in
//! `hex_accounts::steamswitch`; this file gives it the real registry and processes ([`RealEnv`]) and the commands.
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

pub struct RealEnv {
    root: PathBuf,
}

impl RealEnv {
    pub fn new(root: PathBuf) -> RealEnv {
        RealEnv { root }
    }

    fn exe(&self) -> PathBuf {
        self.root.join("steam.exe")
    }
}

#[cfg(windows)]
mod win {
    use std::os::windows::process::CommandExt;
    use winreg::enums::*;
    use winreg::RegKey;

    const KEY: &str = r"Software\Valve\Steam";
    pub const NO_WINDOW: u32 = 0x0800_0000;

    pub fn read_str(name: &str) -> Option<String> {
        let k = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(KEY, KEY_READ).ok()?;
        k.get_value::<String, _>(name).ok().filter(|s| !s.is_empty())
    }
    pub fn running_app() -> u32 {
        RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(KEY, KEY_READ).and_then(|k| k.get_value::<u32, _>("RunningAppID")).unwrap_or(0)
    }
    pub fn read_active(name: &str) -> u32 {
        RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(format!(r"{KEY}\ActiveProcess"), KEY_READ)
            .and_then(|k| k.get_value::<u32, _>(name))
            .unwrap_or(0)
    }
    pub fn write_login(account: &str) -> std::io::Result<()> {
        let (k, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(KEY)?;
        k.set_value("AutoLoginUser", &account)?;
        k.set_value("RememberPassword", &1u32)
    }

    /// Is `pid` alive and really `steam.exe` (a stale pid in the registry may belong to anything by now)?
    pub fn is_steam(pid: u32) -> bool {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};
        if pid == 0 {
            return false;
        }
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                return false;
            }
            let mut buf = [0u16; 520];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len) != 0;
            CloseHandle(h);
            ok && String::from_utf16_lossy(&buf[..len as usize]).to_ascii_lowercase().ends_with("steam.exe")
        }
    }

    /// Command line of a process (read-only query through PowerShell/CIM).
    pub fn command_line(pid: u32) -> Option<String> {
        let out = std::process::Command::new(hex_store::sysdir::powershell())
            .args(["-NoProfile", "-NonInteractive", "-Command", &format!("(Get-CimInstance Win32_Process -Filter 'ProcessId={pid}').CommandLine")])
            .creation_flags(NO_WINDOW)
            .output()
            .ok()?;
        Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
    }
}

impl SteamEnv for RealEnv {
    fn root(&self) -> PathBuf {
        self.root.clone()
    }
    fn auto_login_user(&self) -> Option<String> {
        #[cfg(windows)]
        return win::read_str("AutoLoginUser");
        #[cfg(not(windows))]
        None
    }
    fn active_account_id(&self) -> u32 {
        #[cfg(windows)]
        return win::read_active("ActiveUser");
        #[cfg(not(windows))]
        0
    }
    fn set_auto_login(&self, account: &str) -> io::Result<()> {
        if cfg!(test) {
            return Err(io::Error::other("the real registry is never written by tests"));
        }
        #[cfg(windows)]
        return win::write_login(account);
        #[cfg(not(windows))]
        Err(io::Error::other(format!("unsupported ({account})")))
    }
    fn running_app_id(&self) -> u32 {
        #[cfg(windows)]
        return win::running_app();
        #[cfg(not(windows))]
        0
    }
    fn running(&self) -> bool {
        #[cfg(windows)]
        return win::is_steam(win::read_active("pid"));
        #[cfg(not(windows))]
        false
    }
    fn started_silent(&self) -> bool {
        #[cfg(windows)]
        return win::command_line(win::read_active("pid")).is_some_and(|l| l.to_ascii_lowercase().contains("-silent"));
        #[cfg(not(windows))]
        false
    }
    fn shutdown(&self) -> io::Result<()> {
        if cfg!(test) {
            return Err(io::Error::other("Steam is never shut down by tests"));
        }
        std::process::Command::new(self.exe()).arg("-shutdown").current_dir(&self.root).spawn().map(|_| ())
    }
    fn start(&self, silent: bool) -> io::Result<()> {
        if cfg!(test) {
            return Err(io::Error::other("Steam is never started by tests"));
        }
        let mut c = std::process::Command::new(self.exe());
        if silent {
            c.arg("-silent");
        }
        c.current_dir(&self.root).spawn().map(|_| ())
    }
    fn pause(&self, d: Duration) {
        std::thread::sleep(d);
    }
}

fn env(app: &AppHandle) -> Option<RealEnv> {
    hex_store::steamart::steam_root_from(&app.state::<AppState>().sources).map(RealEnv::new)
}

fn emit_view(app: &AppHandle) {
    if let Some(e) = env(app) {
        let _ = app.emit(EVENT, sw::view(&e));
    }
}

/// Steam games that are launching or running through Hex: closing Steam under them would end them.
fn steam_game_active(app: &AppHandle) -> bool {
    let st = app.state::<AppState>();
    let games = st.store.lock().map(|s| s.games()).unwrap_or_default();
    games.iter().any(|g| g.source == Source::Steam && st.launch.is_active(&g.id))
}

#[tauri::command]
pub async fn steam_accounts(app: AppHandle) -> CmdResult<SteamAccountsView> {
    tauri::async_runtime::spawn_blocking(move || env(&app).map(|e| sw::view(&e)).unwrap_or_default()).await.map_err(|e| e.to_string())
}

/// The account that owns an installed Steam game; None when unknown (not installed, not Steam, no such local account).
#[tauri::command]
pub async fn steam_game_owner(app: AppHandle, id: String) -> CmdResult<Option<GameOwner>> {
    tauri::async_runtime::spawn_blocking(move || {
        let appid = crate::details::resolve_appid(&app, &id)?;
        let installed = app.state::<AppState>().store.lock().ok()?.game(&id).is_some_and(|g| g.source == Source::Steam && g.installed);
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
    if BUSY.swap(true, Ordering::SeqCst) {
        return Err("busy".into());
    }
    let r = tauri::async_runtime::spawn_blocking(move || run_switch(&app, &steam_id, play_id.as_deref())).await.map_err(|e| e.to_string());
    BUSY.store(false, Ordering::SeqCst);
    r?
}

fn run_switch(app: &AppHandle, steam_id: &str, play_id: Option<&str>) -> CmdResult<SwitchReply> {
    let env = env(app).ok_or("no-steam")?;
    if steam_game_active(app) {
        return Err("game-running".into());
    }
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
            if sw::is_signed_in(&env, steam_id) { "switched" } else { "login" }
        }
    };
    let mut played = false;
    if let (Some(id), true) = (play_id, status != "login") {
        // Steam needs a moment after the sign-in before it takes a launch request
        if status == "switched" {
            std::thread::sleep(Duration::from_secs(3));
        }
        played = crate::commands::play_impl(&app.state::<AppState>(), id).is_ok();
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
