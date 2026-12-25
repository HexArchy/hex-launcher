//! itch.io through butler: the Tauri side. The work is in `hex_downloads::butler`; this file gives it folders and a browser, and
//! puts the account card, the removal and the game start in front of it.
//!
//! The sign-in uses the application "hexlauncher", registered at itch.io (https://itch.io/user/settings/oauth-apps, callback
//! `http://127.0.0.1/callback`). Its client id is public; a fork sets its own with `HEX_ITCH_CLIENT_ID` at build time. An empty one means no
//! itch.io card, and installs go to the itch app as before.

use crate::state::AppState;
use hex_core::{AccountInfo, AccountState, DownloadIssue, LaunchCmd, Source, EVENT_ACCOUNT_CHANGED};
use hex_downloads::butler::{tool::Butler, Itch};
use hex_downloads::official::Official;
use hex_platform::{DriveKind, Os};
use hex_sources::itch::HexLibrary;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use tauri::{AppHandle, Emitter, Manager};

static ITCH: OnceLock<Arc<Itch>> = OnceLock::new();
static CANCEL: AtomicBool = AtomicBool::new(false);
/// What the card shows besides the account: busy, or what went wrong last.
static CARD: Mutex<(Option<AccountState>, Option<&'static str>)> = Mutex::new((None, None));

/// Public, not a secret: the sign-in is protected by PKCE.
const CLIENT_ID: &str = "057c22e30fedeb42064a804a2ad46a10";

/// `play` answers this when the licence of an itch.io game was not accepted yet; the UI then shows it.
const LICENCE: &str = "licence";

fn client_id() -> String {
    crate::devenv::var("HEX_ITCH_CLIENT_ID").or_else(|| option_env!("HEX_ITCH_CLIENT_ID").map(str::to_string)).unwrap_or_else(|| CLIENT_ID.to_string())
}

fn dir(app: &AppHandle) -> PathBuf {
    let st = app.state::<AppState>();
    let root = st.store.lock().map(|s| s.paths().root.clone()).unwrap_or_else(|_| hex_store::Paths::default_root());
    root.join("itch")
}

/// `<home>/Games/itch.io`, then one folder on every other fixed or removable drive.
fn places(os: Os, home: Option<PathBuf>, drives: &[hex_platform::DriveInfo]) -> Vec<PathBuf> {
    let tail = |p: &Path| p.join("Games").join("itch.io");
    let own = home.as_deref().and_then(|h| hex_platform::drives::drive_for(os, drives, h)).map(|d| d.id.clone());
    let other = drives.iter().filter(|d| d.ready && !matches!(d.kind, DriveKind::Network) && Some(&d.id) != own.as_ref());
    home.iter().map(|h| tail(h)).chain(other.filter_map(|d| d.mounts.first()).map(|m| tail(m))).collect()
}

pub fn get(app: &AppHandle, official: impl FnOnce() -> Official) -> Arc<Itch> {
    ITCH.get_or_init(|| {
        let tools = app.state::<AppState>().components.dir().parent().map(Path::to_path_buf).unwrap_or_default();
        let list = || {
            let p = crate::platform::get();
            let all = places(p.os(), p.paths().home_dir(), &p.system().drives().unwrap_or_default());
            // the system's own drives on Linux (`/` on a Steam Deck) are no place for games
            all.into_iter().enumerate().filter(|(i, d)| *i == 0 || hex_platform::drives::may_make(d)).map(|x| x.1).collect()
        };
        let tool = Butler::new(tools, env!("CARGO_PKG_VERSION"));
        Arc::new(Itch::new(Box::new(tool), dir(app), client_id(), Box::new(list), official()))
    })
    .clone()
}

fn itch(app: &AppHandle) -> Arc<Itch> {
    get(app, || crate::downloads::official(app, Source::Itch))
}

/// Hex is closing.
pub fn shutdown() {
    if let Some(i) = ITCH.get() {
        i.close();
    }
}

// ---- the account card

/// `None`: this build has no client id.
pub fn card(app: &AppHandle) -> Option<AccountInfo> {
    let i = itch(app);
    if !i.available() {
        return None;
    }
    let a = i.account();
    let (busy, error) = *CARD.lock().unwrap_or_else(PoisonError::into_inner);
    let state = busy.unwrap_or(match &a {
        None => AccountState::SignedOut,
        Some(a) if a.expired => AccountState::Expired,
        Some(_) => AccountState::SignedIn,
    });
    Some(AccountInfo {
        source: Source::Itch,
        name: Source::Itch.display_name().to_string(),
        launcher_installed: false,
        can_sign_in: true,
        beta: true,
        state,
        display_name: a.as_ref().map(|a| a.name.clone()),
        owned_count: a.as_ref().filter(|a| a.last_sync.is_some()).map(|_| i.owned_count() as u32),
        last_sync: a.as_ref().and_then(|a| a.last_sync),
        local_name: None,
        error: error.map(str::to_string),
        account_id: a.map(|a| a.id.to_string()),
    })
}

fn show(app: &AppHandle, busy: Option<AccountState>, error: Option<&'static str>) -> Result<AccountInfo, String> {
    *CARD.lock().unwrap_or_else(PoisonError::into_inner) = (busy, error);
    let c = card(app).ok_or("itch.io sign-in is not part of this build")?;
    let _ = app.emit(EVENT_ACCOUNT_CHANGED, c.clone());
    Ok(c)
}

fn is_busy() -> bool {
    CARD.lock().unwrap_or_else(PoisonError::into_inner).0.is_some()
}

/// Reads the games of the account and shows them. Blocking.
fn read_games(app: &AppHandle) -> Option<&'static str> {
    let r = itch(app).sync(hex_store::now_unix());
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let _ = crate::commands::refresh(app).await;
    });
    match r {
        Ok(()) => None,
        Err(DownloadIssue::SignIn) => Some("session-expired"),
        Err(e) => {
            crate::diag::note(&format!("itch.io: reading the games failed ({e:?})"));
            Some("sync-failed")
        }
    }
}

fn page(done: &str) -> String {
    format!("<!doctype html><meta charset=utf-8><title>Hex Launcher</title><body style=\"background:#111;color:#eee;font:20px system-ui;text-align:center;padding-top:20vh\">{done}")
}

pub fn sign_in(app: &AppHandle) -> Result<AccountInfo, String> {
    if crate::devenv::is_set("HEX_DRY_RUN") {
        return Err("dry run".into());
    }
    if is_busy() {
        return Err("busy".into());
    }
    CANCEL.store(false, Ordering::SeqCst);
    show(app, Some(AccountState::SigningIn), None)?;
    let open = |url: &str| url.starts_with("https://itch.io/") && crate::platform::get().launcher().open_uri(url).is_ok();
    let r = itch(app).sign_in(&open, &page(crate::texts::t(crate::texts::lang(app), crate::texts::T::sign_done)), &|| CANCEL.load(Ordering::SeqCst));
    crate::diag::note(&format!("itch.io sign-in: {}", r.err().unwrap_or("ok")));
    match r {
        Ok(()) => {
            show(app, Some(AccountState::Syncing), None)?;
            let e = read_games(app);
            show(app, None, e)
        }
        Err("cancelled") => show(app, None, None),
        Err("tool") => show(app, None, Some("butler-failed")),
        Err("sign-in-refused") => show(app, None, Some("sign-in-failed")),
        Err(e) => show(app, None, Some(e)),
    }
}

pub fn cancel_sign_in() {
    CANCEL.store(true, Ordering::SeqCst);
}

pub fn sync(app: &AppHandle) -> Result<AccountInfo, String> {
    if is_busy() {
        return card(app).ok_or_else(|| "busy".into());
    }
    show(app, Some(AccountState::Syncing), None)?;
    let e = read_games(app);
    show(app, None, e)
}

/// Once per start, when somebody is signed in and no game runs.
pub fn sync_at_start(app: &AppHandle) {
    let i = itch(app);
    if i.account().is_some_and(|a| !a.expired) && !app.state::<AppState>().launch.any_active() && !crate::devenv::is_set("HEX_DRY_RUN") {
        let _ = sync(app);
    }
}

pub fn sign_out(app: &AppHandle) -> Result<AccountInfo, String> {
    let r = itch(app).sign_out();
    let a = app.clone();
    tauri::async_runtime::spawn(async move {
        let _ = crate::commands::refresh(a).await;
    });
    show(app, None, r.err().map(|_| "profile-locked"))
}

// ---- games

/// Installed by Hex itself: Hex removes it, too.
pub fn has(app: &AppHandle, game_id: &str) -> bool {
    game_id.strip_prefix("itch:").is_some_and(|n| itch(app).has(n))
}

/// The user has confirmed it.
pub fn uninstall(app: &AppHandle, game_id: &str) -> Result<(), String> {
    let native = game_id.strip_prefix("itch:").ok_or("not an itch.io game")?;
    if app.state::<AppState>().launch.is_active(game_id) {
        return Err("the game is running".into());
    }
    itch(app).uninstall(native).map_err(|e| format!("{e:?}"))?;
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let _ = crate::commands::refresh(app).await;
    });
    Ok(())
}

/// The licence the user has to read before this game can start; `None` when there is nothing to ask. The text is butler's, whole.
#[tauri::command(async)]
pub fn itch_licence(app: AppHandle, id: String) -> Result<Option<String>, String> {
    let Some(native) = id.strip_prefix("itch:") else { return Ok(None) };
    if crate::devenv::is_set("HEX_DRY_RUN") {
        return Ok(None);
    }
    itch(&app).licence(native).map_err(|e| format!("{e:?}"))
}

/// Passes the user's own choice on to butler. True: accepted, the game can start.
#[tauri::command(async)]
pub fn itch_licence_answer(app: AppHandle, id: String, accept: bool) -> Result<bool, String> {
    let native = id.strip_prefix("itch:").ok_or("not an itch.io game")?;
    itch(&app).answer_licence(native, accept).map_err(|e| format!("{e:?}"))
}

fn library(state: &AppState) -> HexLibrary {
    let root = state.store.lock().map(|s| s.paths().root.clone()).unwrap_or_else(|_| hex_store::Paths::default_root());
    HexLibrary::read(&root.join("itch").join("library.json"))
}

/// Ids of the games Hex installed (`itch:123`).
pub fn installed(state: &AppState) -> Vec<String> {
    library(state).caves.iter().map(|c| Source::Itch.make_id(&c.game_id.to_string())).collect()
}

/// The UI offers "uninstall" for these and says that Hex does it: Hex's itch.io games, and on a Mac the Epic games of its tool there.
#[tauri::command(async)]
pub fn itch_games(app: AppHandle) -> Vec<String> {
    removed_by_hex(&app.state::<AppState>())
}

/// Installed by Hex itself or by its tool, so no launcher takes part in the removal.
pub fn removed_by_hex(state: &AppState) -> Vec<String> {
    let mut ids = installed(state);
    ids.extend(hex_sources::heroic::own_games().iter().map(|id| Source::Epic.make_id(id)));
    ids
}

/// The last look before a game starts through butler: only the checked program, and never with the user's arguments
/// (they belong to the game, so then it is started directly).
pub fn prepare_launch(state: &AppState, game: &hex_core::Game, cmd: LaunchCmd, own_args: bool) -> Result<LaunchCmd, String> {
    let lib = library(state);
    // started directly the game would skip butler's question, so nothing starts before it is answered
    if lib.cave(game.native_id()).is_some_and(|c| hex_downloads::butler::licence::pending(&c.dir)) {
        return Err(LICENCE.into());
    }
    if !lib.is_butler(&cmd) {
        return Ok(cmd);
    }
    let direct = lib.cave(game.native_id()).and_then(|c| lib.direct(c));
    choose(cmd, direct, ITCH.get().and_then(|i| i.checked_exe()), own_args)
}

/// `cmd` comes from `library.json`: the program in it must be the very file that was checked, not just any butler.
fn choose(cmd: LaunchCmd, direct: Option<LaunchCmd>, butler: Option<PathBuf>, own_args: bool) -> Result<LaunchCmd, String> {
    let checked = matches!((&cmd, butler), (LaunchCmd::Exe { exe, .. }, Some(b)) if Path::new(exe) == b);
    match (own_args || !checked, direct) {
        (true, Some(d)) => Ok(d),
        (false, _) => Ok(cmd),
        (true, None) if checked => Ok(cmd),
        (true, None) => Err("butler is missing or was changed".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_checked_butler_is_started() {
        let run = |p: &str| LaunchCmd::exe(p, vec!["launch".into()]);
        let (ours, game) = (run("D:/t/butler/butler.exe"), run("D:/g/x.exe"));
        let checked = || Some(PathBuf::from("D:/t/butler/butler.exe"));
        assert_eq!(choose(ours.clone(), Some(game.clone()), checked(), false), Ok(ours.clone()));
        assert_eq!(choose(run("D:/evil/butler.exe"), Some(game.clone()), checked(), false), Ok(game.clone()));
        assert!(choose(run("D:/evil/butler.exe"), None, checked(), false).is_err());
        assert!(choose(ours.clone(), None, None, false).is_err());
        assert_eq!(choose(ours, Some(game.clone()), checked(), true), Ok(game));
    }

    #[test]
    fn a_folder_on_every_drive_the_own_one_first() {
        let d = |id: &str, kind, ready| hex_platform::DriveInfo {
            id: id.into(),
            name: id[..2].into(),
            label: String::new(),
            kind,
            ready,
            total: 1,
            free: 1,
            mounts: vec![id.into()],
        };
        let all =
            [d(r"C:\", DriveKind::Fixed, true), d(r"D:\", DriveKind::Fixed, true), d(r"E:\", DriveKind::Fixed, false), d(r"Z:\", DriveKind::Network, true)];
        let v = places(Os::Windows, Some(r"C:\Users\x".into()), &all);
        assert_eq!(v, [Path::new(r"C:\Users\x").join("Games").join("itch.io"), Path::new(r"D:\").join("Games").join("itch.io")]);
    }
}
