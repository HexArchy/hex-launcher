//! "Proton version" in the launch options of a Windows game of Steam's, where Steam plays those itself (Linux). The choice is Steam's own
//! setting, so Hex and Steam never say different things and nothing is stored here. The file work is in `hex_accounts::steamcompat`.
//!
//! Another version may change the game's saves for good, so they are copied before the change. In Game Mode Steam cannot be closed: there
//! Hex only shows the choice and opens the page of Steam where it is made.

use crate::state::AppState;
use crate::steamswitch::{self as switcher, client, env};
use hex_accounts::steamcompat;
use hex_accounts::steamswitch::{SteamEnv, SHUTDOWN_WAIT};
use hex_core::Source;
use hex_platform::steam::compat;
use serde::Serialize;
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

type CmdResult<T> = Result<T, String>;

#[derive(Debug, Serialize)]
pub struct Tool {
    name: String,
    label: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProtonInfo {
    tools: Vec<Tool>,
    /// The name of the chosen version, also of one that is gone; `null`: as Steam decides.
    current: Option<String>,
    /// Hex can change it here (Steam may be closed).
    can_set: bool,
    /// Steam runs: a change closes it and starts it again.
    running: bool,
}

struct Ask {
    env: switcher::RealEnv,
    root: PathBuf,
    appid: u32,
    /// Where Steam looks for versions that are not Valve's.
    folders: Vec<PathBuf>,
}

/// `None`: not a game Steam plays through Proton here.
fn ask(app: &AppHandle, id: &str) -> Option<Ask> {
    let env = env(app)?;
    let root = env.root();
    let folders = client().compat_folders(&root)?;
    let game = app.state::<AppState>().store.lock().ok()?.game(id).filter(|g| g.source == Source::Steam && g.is_ready())?;
    let appid = game.native_id().parse().ok()?;
    let steamapps = game.install_dir.as_deref()?.ancestors().find(|a| a.file_name().is_some_and(|n| n == "steamapps"))?;
    let ours = steamcompat::chosen(&root, appid).is_some() || compat::plays_windows(&root, steamapps, appid);
    ours.then_some(Ask { env, root, appid, folders })
}

fn info(a: &Ask) -> Option<ProtonInfo> {
    let tools: Vec<Tool> = compat::installed(&a.root, &a.folders).into_iter().map(|t| Tool { name: t.name, label: t.label }).collect();
    let current = steamcompat::chosen(&a.root, a.appid);
    let nothing = tools.is_empty() && current.is_none();
    (!nothing).then(|| ProtonInfo { tools, current, can_set: !client().is_our_host(), running: a.env.running() })
}

#[tauri::command]
pub async fn proton_info(app: AppHandle, id: String) -> CmdResult<Option<ProtonInfo>> {
    tauri::async_runtime::spawn_blocking(move || ask(&app, &id).and_then(|a| info(&a))).await.map_err(|e| e.to_string())
}

#[derive(Debug, Serialize)]
pub struct Changed {
    info: Option<ProtonInfo>,
    /// The saves were copied before; false: Hex found none.
    saved: bool,
}

fn set(app: &AppHandle, id: &str, tool: Option<&str>, anyway: bool) -> CmdResult<Changed> {
    let a = ask(app, id).ok_or("no-steam")?;
    if client().is_our_host() {
        return Err("no-steam".into());
    }
    if tool.is_some_and(|t| !compat::installed(&a.root, &a.folders).iter().any(|x| x.name == t)) {
        return Err("gone".into());
    }
    if switcher::steam_game_active(app) || a.env.running() && a.env.running_app_id() != 0 {
        return Err("game-running".into());
    }
    let saved = match crate::saves::copy_now(app, id) {
        Ok(found) => found,
        Err(_) if anyway => false,
        Err(code) => return Err(if code == "running" { "game-running".into() } else { "saves".into() }),
    };
    if a.env.running() {
        crate::prompts::expect(app, Source::Steam, None, crate::prompts::watch::Why::Restart);
    }
    steamcompat::choose(&a.env, a.appid, tool, SHUTDOWN_WAIT).map_err(|e| e.code().to_string())?;
    crate::diag::note(&format!("proton {id}: {}", tool.unwrap_or("as Steam decides")));
    Ok(Changed { info: info(&a), saved })
}

/// Chooses a version (`null`: as Steam decides). Closes a running Steam and starts it again: the UI asks before. The error `saves` means
/// that nothing was changed because the saves could not be copied; `anyway` goes on without a copy.
#[tauri::command]
pub async fn proton_set(app: AppHandle, id: String, tool: Option<String>, anyway: bool) -> CmdResult<Changed> {
    if crate::devenv::is_set("HEX_DRY_RUN") {
        return Err("dry-run".into());
    }
    let only = switcher::only_one()?;
    tauri::async_runtime::spawn_blocking(move || {
        let _only = only;
        set(&app, &id, tool.as_deref(), anyway)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The game's properties in Steam, where the version is chosen under "Compatibility".
#[tauri::command]
pub async fn proton_open(app: AppHandle, id: String) -> CmdResult<()> {
    tauri::async_runtime::spawn_blocking(move || {
        let a = ask(&app, &id).ok_or("no-steam")?;
        crate::platform::get().launcher().open_uri(&format!("steam://gameproperties/{}", a.appid)).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}
