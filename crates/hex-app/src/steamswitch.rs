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

    #[cfg_attr(not(windows), allow(dead_code, reason = "steam.exe exists only on Windows"))]
    fn exe(&self) -> PathBuf {
        self.root.join("steam.exe")
    }

    /// Linux / macOS: Steam's `registry.vdf` (the stand-in for the Windows registry key), parsed fresh on every call.
    #[cfg(not(windows))]
    fn registry(&self) -> hex_accounts::registry_vdf::RegistryState {
        unix::registry_path(&self.root).and_then(|p| std::fs::read_to_string(p).ok()).map(|t| hex_accounts::registry_vdf::parse(&t)).unwrap_or_default()
    }
}

/// The Mac client: who is signed in, what runs and how to quit it ([`hex_accounts::steam_client`] says where that is read).
#[cfg(target_os = "macos")]
pub(crate) mod mac {
    use hex_accounts::steam_client as client;
    use std::io::{self, Read, Seek, SeekFrom};
    use std::path::{Path, PathBuf};
    use std::sync::{Mutex, PoisonError};
    use std::time::{Duration, Instant};

    /// Pid of the client, 0 when it does not run. `registry.vdf` keeps the pid of a client that is long gone.
    pub fn pid() -> u32 {
        let all = crate::platform::get().launcher().processes().unwrap_or_default();
        all.iter().find(|p| p.name == "steam_osx").map_or(0, |p| p.pid)
    }

    pub fn active_user(root: &Path) -> u32 {
        let tail = || -> io::Result<String> {
            let mut f = std::fs::File::open(root.join("logs").join("connection_log.txt"))?;
            let len = f.metadata()?.len();
            f.seek(SeekFrom::Start(len.saturating_sub(128 << 10)))?;
            let mut b = Vec::new();
            f.read_to_end(&mut b)?;
            Ok(String::from_utf8_lossy(&b).into_owned())
        };
        tail().map(|t| client::signed_in(&t)).unwrap_or(0)
    }

    /// The Steam game that runs now (0: none), however it was started. Asked several times a second while a game starts.
    pub fn running_app() -> u32 {
        static LAST: Mutex<Option<(Instant, u32)>> = Mutex::new(None);
        let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((at, id)) = *last {
            if at.elapsed() < Duration::from_secs(1) {
                return id;
            }
        }
        let all = crate::platform::get().launcher().processes().unwrap_or_default();
        let id = all.iter().filter_map(|p| client::game_folder(p.image.as_deref()?)).find_map(|(lib, dir)| client::app_of_folder(&lib, &dir)).unwrap_or(0);
        *last = Some((Instant::now(), id));
        id
    }

    /// `open -a Steam` with arguments only brings a running client forward, so quitting goes the way of Cmd+Q.
    pub fn shutdown() -> io::Result<()> {
        match pid() {
            0 => Ok(()),
            p => match crate::platform::get().launcher().close_gracefully(&[p]) {
                Ok(1) => Ok(()),
                _ => Err(io::Error::other("Steam did not take the quit request")),
            },
        }
    }

    /// In the background, without taking the focus. CrossOver makes launchers named Steam as well, so not by name.
    pub fn start(silent: bool) -> io::Result<()> {
        let mut args: Vec<String> = vec!["-g".into()];
        let home = super::unix::home().unwrap_or_default();
        match [PathBuf::from("/Applications/Steam.app"), home.join("Applications/Steam.app")].into_iter().find(|p| p.is_dir()) {
            Some(p) => args.extend(["-a".into(), p.to_string_lossy().into_owned()]),
            None => args.extend(["-b".into(), "com.valvesoftware.steam".into()]),
        }
        if silent {
            args.extend(["-j", "--args", "-silent"].map(String::from));
        }
        let ok = std::process::Command::new("/usr/bin/open").args(args).status()?.success();
        ok.then_some(()).ok_or_else(|| io::Error::other("Steam could not be started"))
    }
}

/// The Linux / macOS side: `registry.vdf`, `/proc` or `ps`, and the `steam` command.
#[cfg(not(windows))]
mod unix {
    use std::path::{Path, PathBuf};

    pub fn home() -> Option<PathBuf> {
        std::env::var_os("HOME").filter(|h| !h.is_empty()).map(PathBuf::from)
    }

    /// The first existing `registry.vdf` of this Steam folder.
    pub fn registry_path(root: &Path) -> Option<PathBuf> {
        let home = home()?;
        hex_accounts::registry_vdf::candidates(root, &home, cfg!(target_os = "macos")).into_iter().find(|p| p.is_file())
    }

    /// Is `pid` alive and really Steam (a stale pid in `registry.vdf` may belong to anything by now)?
    #[cfg(not(target_os = "macos"))]
    pub fn is_steam(pid: u32) -> bool {
        if pid == 0 {
            return false;
        }
        crate::platform::get()
            .launcher()
            .processes()
            .map(|all| all.iter().any(|p| p.pid == pid && p.name.to_ascii_lowercase().contains("steam")))
            .unwrap_or(false)
    }

    /// Command line of a process: `/proc/<pid>/cmdline` on Linux, `ps` on macOS. Read-only.
    pub fn command_line(pid: u32) -> Option<String> {
        if pid == 0 {
            return None;
        }
        if cfg!(target_os = "linux") {
            let raw = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
            return Some(String::from_utf8_lossy(&raw).replace('\0', " "));
        }
        let out = std::process::Command::new("ps").args(["-o", "command=", "-p", &pid.to_string()]).output().ok()?;
        Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
    }

    /// What starts Steam: `steam` on the PATH, else the folder's `steam.sh`.
    #[cfg(not(target_os = "macos"))]
    pub fn steam_command(root: &Path) -> (PathBuf, Vec<String>) {
        let on_path = std::env::var_os("PATH").and_then(|p| std::env::split_paths(&p).map(|d| d.join("steam")).find(|c| c.is_file()));
        (on_path.unwrap_or_else(|| root.join("steam.sh")), Vec::new())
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
    #[allow(unsafe_code, reason = "Win32 process query by pid")]
    pub fn is_steam(pid: u32) -> bool {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};
        if pid == 0 {
            return false;
        }
        // SAFETY: the handle is checked for null, used only for the image-name query and closed; `buf` and `len` match.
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
        self.registry().auto_login_user
    }
    fn active_account_id(&self) -> u32 {
        #[cfg(windows)]
        return win::read_active("ActiveUser");
        #[cfg(target_os = "macos")]
        return mac::active_user(&self.root);
        #[cfg(not(any(windows, target_os = "macos")))]
        self.registry().active_user
    }
    fn set_auto_login(&self, account: &str) -> io::Result<()> {
        if cfg!(test) {
            return Err(io::Error::other("the real registry is never written by tests"));
        }
        #[cfg(windows)]
        return win::write_login(account);
        #[cfg(not(windows))]
        {
            // Steam is shut down by now (the flow waits for it), so the file is ours to edit
            let path = unix::registry_path(&self.root).ok_or_else(|| io::Error::other("registry.vdf not found"))?;
            let text = std::fs::read_to_string(&path)?;
            let edited = hex_accounts::registry_vdf::with_auto_login(&text, account).ok_or_else(|| io::Error::other("registry.vdf has no Steam key"))?;
            let bak = path.with_extension("vdf.hex-bak");
            if !bak.exists() {
                std::fs::write(&bak, &text)?;
            }
            let tmp = path.with_extension("vdf.hex-tmp");
            std::fs::write(&tmp, edited)?;
            std::fs::rename(&tmp, &path).inspect_err(|_| {
                let _ = std::fs::remove_file(&tmp);
            })
        }
    }
    fn running_app_id(&self) -> u32 {
        #[cfg(windows)]
        return win::running_app();
        #[cfg(target_os = "macos")]
        return mac::running_app();
        #[cfg(not(any(windows, target_os = "macos")))]
        self.registry().running_app_id
    }
    fn running(&self) -> bool {
        #[cfg(windows)]
        return win::is_steam(win::read_active("pid"));
        #[cfg(target_os = "macos")]
        return mac::pid() != 0;
        #[cfg(not(any(windows, target_os = "macos")))]
        unix::is_steam(self.registry().pid)
    }
    fn started_silent(&self) -> bool {
        #[cfg(windows)]
        return win::command_line(win::read_active("pid")).is_some_and(|l| l.to_ascii_lowercase().contains("-silent"));
        #[cfg(target_os = "macos")]
        return unix::command_line(mac::pid()).is_some_and(|l| l.contains("-silent"));
        #[cfg(not(any(windows, target_os = "macos")))]
        unix::command_line(self.registry().pid).is_some_and(|l| l.to_ascii_lowercase().contains("-silent"))
    }
    fn shutdown(&self) -> io::Result<()> {
        if cfg!(test) {
            return Err(io::Error::other("Steam is never shut down by tests"));
        }
        #[cfg(windows)]
        return std::process::Command::new(self.exe()).arg("-shutdown").current_dir(&self.root).spawn().map(|_| ());
        #[cfg(target_os = "macos")]
        return mac::shutdown();
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            let (exe, mut args) = unix::steam_command(&self.root);
            args.push("-shutdown".into());
            crate::platform::get().launcher().spawn(&exe, &args, Some(&self.root)).map(|_| ()).map_err(io::Error::other)
        }
    }
    fn start(&self, silent: bool) -> io::Result<()> {
        if cfg!(test) {
            return Err(io::Error::other("Steam is never started by tests"));
        }
        #[cfg(windows)]
        {
            let mut c = std::process::Command::new(self.exe());
            if silent {
                c.arg("-silent");
            }
            c.current_dir(&self.root).spawn().map(|_| ())
        }
        #[cfg(target_os = "macos")]
        return mac::start(silent);
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            let (exe, mut args) = unix::steam_command(&self.root);
            if silent {
                args.push("-silent".into());
            }
            crate::platform::get().launcher().spawn(&exe, &args, Some(&self.root)).map(|_| ()).map_err(io::Error::other)
        }
    }
    fn pause(&self, d: Duration) {
        std::thread::sleep(d);
    }
}

fn env(app: &AppHandle) -> Option<RealEnv> {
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
fn steam_game_active(app: &AppHandle) -> bool {
    let st = app.state::<AppState>();
    // every copy, not only the tiles: a Steam copy runs too when another store's one is the tile
    let ids = st.store.lock().map(|s| s.copy_ids()).unwrap_or_default();
    let steam = format!("{}:", Source::Steam.as_str());
    ids.iter().any(|id| id.starts_with(&steam) && st.launch.is_active(id))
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
