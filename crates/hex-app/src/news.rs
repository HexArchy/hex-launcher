//! "What changed" on the game page: the official update notes (Steam's public news service, parsed in `hex_shop::news`; for VALORANT and
//! League of Legends their own sites, `riotinfo`) and, from the files on this PC, when Steam last updated an installed game.
//!
//! The notes are asked for only when the user opens the second screen of a game; the disk answers for six hours, and offline for as long as
//! it takes.

use crate::commands::CmdResult;
use crate::extras::{forget_failed, gate, http, mark_failed, recently_failed, Gated};
use crate::state::AppState;
use hex_core::{Game, Lang, Source};
use hex_shop::cache::Cache;
use hex_shop::net::Http;
use hex_shop::news::{updates, Post};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

const FAIL_KEY: &str = "steam-news";

const RIOT_FAIL_KEY: &str = "riot-news";

/// The Riot game this is, also when another store lists it (Epic's VALORANT). Teamfight Tactics runs in League of Legends but has notes of its own.
fn riot_id(app: &AppHandle, id: &str) -> Option<String> {
    if crate::riotinfo::handles(id) {
        return Some(id.into());
    }
    let title = app.state::<AppState>().store.lock().ok()?.game(id)?.title;
    riot_of(&title)
}

fn riot_of(title: &str) -> Option<String> {
    let product = hex_sources::riot::product_for_title(title).filter(|_| !title.to_lowercase().contains("teamfight"))?;
    Some(format!("riot:{product}.live")).filter(|r| crate::riotinfo::handles(r))
}

/// What the network answers for Riot's sites: nobody for a while after they failed.
fn riot_http() -> Option<&'static dyn Http> {
    http().filter(|_| !recently_failed(RIOT_FAIL_KEY)).map(|h| h as &dyn Http)
}

fn news_blocking(app: &AppHandle, id: &str, lang: Lang) -> CmdResult<Vec<Post>> {
    let cache = Cache::new(crate::details::cache_dir(app).ok_or("store unavailable")?);
    if let Some(riot) = riot_id(app, id) {
        let r = crate::riotinfo::updates(riot_http(), &cache, &riot, lang, hex_store::now_unix()).ok_or("not a Riot game")?;
        if r.failed {
            mark_failed(RIOT_FAIL_KEY);
        }
        return r.posts.ok_or_else(|| "news unavailable".into());
    }
    let Some(appid) = crate::details::details_appid(app, id) else { return Ok(vec![]) };
    let gated = http().filter(|_| !recently_failed(FAIL_KEY)).map(|h| Gated { http: h, gate: gate("steam") });
    let r = updates(gated.as_ref().map(|g| g as &dyn Http), &cache, appid, lang, hex_store::now_unix());
    if r.failed {
        mark_failed(FAIL_KEY);
    } else if gated.is_some() {
        forget_failed(FAIL_KEY);
    }
    r.posts.ok_or_else(|| "news unavailable".into())
}

/// The latest official update notes of a game, newest first; empty when there are none or the game has no Steam page. In the language of
/// the interface as far as the studio wrote them in it.
#[tauri::command]
pub async fn get_game_news(app: AppHandle, id: String, lang: String) -> CmdResult<Vec<Post>> {
    let lang = Lang::from_tag(&lang).unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || news_blocking(&app, &id, lang)).await.map_err(|e| e.to_string())?
}

/// One post of `get_game_news` that came without its text (`more`), by its `id` there; `null` when it cannot be read now.
#[tauri::command]
pub async fn get_game_post(app: AppHandle, id: String, post: String, lang: String) -> CmdResult<Option<Post>> {
    let lang = Lang::from_tag(&lang).unwrap_or_default();
    let read = move || {
        let cache = Cache::new(crate::details::cache_dir(&app)?);
        crate::riotinfo::post(riot_http(), &cache, &riot_id(&app, &id)?, &post, lang, hex_store::now_unix())
    };
    tauri::async_runtime::spawn_blocking(read).await.map_err(|e| e.to_string())
}

/// Steam's manifest of an installed game: `<library>/steamapps/appmanifest_<id>.acf`, two folders above the game's own.
fn manifest_of(g: &Game) -> Option<PathBuf> {
    let dir = g.install_dir.as_deref().filter(|d| g.source == Source::Steam && g.is_ready() && !hex_store::is_unc(d))?;
    Some(dir.parent()?.parent()?.join(format!("appmanifest_{}.acf", g.native_id())))
}

/// `"LastUpdated"  "1766500000"` of a manifest.
fn last_updated(text: &str) -> Option<i64> {
    let mut parts = text.lines().find(|l| l.trim_start().to_ascii_lowercase().starts_with("\"lastupdated\""))?.split('"');
    parts.nth(3)?.parse().ok().filter(|t| *t > 0)
}

fn updated_at(manifest: &Path) -> Option<i64> {
    let small = std::fs::metadata(manifest).is_ok_and(|m| m.len() < 4 * 1024 * 1024);
    small.then(|| std::fs::read(manifest).ok()).flatten().and_then(|b| last_updated(&String::from_utf8_lossy(&b)))
}

/// When Steam last updated this installed game, only if that was after the user last played it. Reads one file, asks nobody.
#[tauri::command(async)]
pub fn game_updated_since(app: AppHandle, id: String) -> CmdResult<Option<i64>> {
    let game = app.state::<AppState>().store.lock().map_err(|e| e.to_string())?.game(&id);
    Ok(game.and_then(|g| {
        let played = g.last_played.filter(|t| *t > 0)?;
        updated_at(&manifest_of(&g)?).filter(|at| *at > played)
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_riot_game_of_another_store_is_known_by_its_title() {
        assert_eq!(riot_of("VALORANT").as_deref(), Some("riot:valorant.live"));
        assert_eq!(riot_of("League of Legends").as_deref(), Some("riot:league_of_legends.live"));
        for other in ["Teamfight Tactics", "Legends of Runeterra", "Portal 2"] {
            assert_eq!(riot_of(other), None, "{other}");
        }
    }

    #[test]
    fn reads_the_time_of_a_manifest() {
        let text = "\"AppState\"\n{\n\t\"appid\"\t\t\"730\"\n\t\"LastUpdated\"\t\t\"1766500000\"\n\t\"LastPlayed\"\t\t\"1766400000\"\n}\n";
        assert_eq!(last_updated(text), Some(1_766_500_000));
        assert_eq!(last_updated(&text.replace("LastUpdated", "lastupdated")), Some(1_766_500_000));
        for bad in ["", "\"LastUpdated\"", "\"LastUpdated\"\t\"0\"", "\"LastUpdated\"\t\"soon\"", "\"LastUpdated\" \""] {
            assert_eq!(last_updated(bad), None, "{bad}");
        }
        assert_eq!(updated_at(Path::new("no/such/file.acf")), None);
    }
}
