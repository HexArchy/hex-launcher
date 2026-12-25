//! "Switch Steam's overlay off" in the menu of a game's page. The decision, the text of Steam's file and the way back are in
//! `hex_overlays`; this file brings what Hex knows about the game. Only on a press, only while Steam is closed (Hex does not close it for
//! this), and only for a game where nothing would be missing: whatever is not known keeps the overlay, and then nothing is shown.

use crate::state::AppState;
use crate::steamswitch::{client, env, only_one, RealEnv};
use hex_accounts::steamswitch::{self as sw, SteamEnv};
use hex_core::{Lang, Source};
use hex_overlays::change::{file_of, settings, Book, Place};
use hex_overlays::rules::{both, from_page, Reasons};
use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

/// Decided: not offered. Few games would ever have the row, Steam has to be closed first, no gain was measured, and the player may lose
/// Steam's screenshots and pop-ups. Off: nobody sees it, and `overlay_set` only leads back.
const OFFERED: bool = false;

/// What a page of Steam's store said this long ago may still be counted on: a game can begin to sell things.
const PAGE_AGE: i64 = 30 * 24 * 3600;

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    /// False: there is nothing about it for any game, the page need not ask again.
    offered: bool,
    game: Option<Row>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    /// Hex has switched it off: the row leads back.
    off: bool,
    steam_open: bool,
}

struct Ask {
    env: RealEnv,
    appid: u32,
    account: u32,
    dir: Option<PathBuf>,
    book: Book,
    pages: PathBuf,
}

fn ask(app: &AppHandle, id: &str) -> Option<Ask> {
    // Steam holds the session: it is never closed there, so its file is never Hex's to write
    let env = env(app).filter(|_| !client().is_our_host())?;
    let (game, book) = {
        let state = app.state::<AppState>();
        let st = state.store.lock().ok()?;
        (st.game(id).filter(|g| g.source == Source::Steam && g.is_ready())?, Book::new(&st.paths().root))
    };
    if !OFFERED && book.is_empty() {
        return None;
    }
    let users = sw::read_users(&env.root());
    let user = sw::active_user(&env, &users).or_else(|| users.iter().find(|u| u.most_recent))?;
    let account = sw::account_id(&user.steam_id)?;
    Some(Ask { appid: game.native_id().parse().ok()?, account, dir: game.install_dir, book, pages: crate::details::cache_dir(app)?, env })
}

impl Ask {
    fn with<T>(&self, run: impl FnOnce(&Place) -> T) -> T {
        run(&Place { account: self.account, file: file_of(&self.env.root(), self.account), steam_runs: &|| self.env.running() })
    }

    /// The cheap questions first: looking through the game's folder comes last.
    fn may_go(&self) -> bool {
        let Some(s) = self.with(|p| settings(p, self.appid)) else { return false };
        if s.all_off || s.overlay.as_deref() == Some(hex_overlays::steam::OFF) {
            return false;
        }
        let page = Lang::ALL.iter().find_map(|l| crate::details::read_cache(&self.pages.join(format!("{}-{}.json", self.appid, l.steam())), PAGE_AGE, false));
        let page = page.as_ref().and_then(|b| b.get(self.appid.to_string())?.get("data")).map(from_page).unwrap_or_default();
        // `ask` answers for copies of Steam's only
        Reasons { steam_input: s.input, foreign: Some(false), ..page }.may_go() && self.guarded() == Some(false)
    }

    fn guarded(&self) -> Option<bool> {
        let dir = self.dir.as_deref()?;
        both(hex_store::mods::is_guarded(dir, &|| false), Some(crate::frames::guard_runs() || has_own_launcher(dir)))
    }

    fn row(&self) -> Option<Row> {
        let off = self.with(|p| self.book.is_ours(p, self.appid));
        (off || OFFERED && self.may_go()).then(|| Row { off, steam_open: self.env.running() })
    }
}

/// The launcher of the publisher that comes before the game.
fn has_own_launcher(dir: &Path) -> bool {
    let known = |n: &str| hex_store::prelaunch::is_prelauncher_exe(n);
    crate::launchopts::skip_arg(dir).is_some() || std::fs::read_dir(dir).into_iter().flatten().flatten().any(|e| known(&e.file_name().to_string_lossy()))
}

fn view(app: &AppHandle, id: &str) -> View {
    let offered = OFFERED || app.state::<AppState>().store.lock().is_ok_and(|s| !Book::new(&s.paths().root).is_empty());
    View { offered, game: if offered { ask(app, id).and_then(|a| a.row()) } else { None } }
}

#[tauri::command]
pub async fn overlay_info(app: AppHandle, id: String) -> Result<View, String> {
    tauri::async_runtime::spawn_blocking(move || view(&app, &id)).await.map_err(|e| e.to_string())
}

fn set(app: &AppHandle, id: &str, off: bool) -> Result<View, String> {
    let a = ask(app, id).ok_or("gone")?;
    if off {
        // asked again: the page may have been open for a while
        if !OFFERED || !a.may_go() {
            return Err("gone".into());
        }
        a.with(|p| a.book.switch_off(p, a.appid)).map_err(|e| e.code().to_string())?;
    } else {
        a.with(|p| a.book.undo(p, a.appid)).map_err(|e| e.code().to_string())?;
    }
    crate::diag::note(&format!("Steam's overlay for {id}: {}", if off { "off" } else { "as before" }));
    Ok(view(app, id))
}

/// Switches it off for this game, or puts back what was there before. Errors: `steam-open`, `gone` (not offered for this game any more)
/// and those of `hex_overlays::change::Refused`.
#[tauri::command]
pub async fn overlay_set(app: AppHandle, id: String, off: bool) -> Result<View, String> {
    if crate::devenv::is_set("HEX_DRY_RUN") {
        return Err("dry-run".into());
    }
    let only = only_one()?;
    tauri::async_runtime::spawn_blocking(move || {
        let _only = only;
        set(&app, &id, off)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_launcher_of_the_publisher_is_seen() {
        let d = std::env::temp_dir().join(format!("hex-ovl-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("game.exe"), b"x").unwrap();
        assert!(!has_own_launcher(&d));
        std::fs::write(d.join("REDprelauncher.exe"), b"x").unwrap();
        assert!(has_own_launcher(&d));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
