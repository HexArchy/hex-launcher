//! "Guides and maps" of a game: the list of places for a stuck player (`hex_shop::guides` finds them), and the way there: the user's own
//! browser, or a link on the phone. The page never sends an address. It names a place of the list it was given, and the address is
//! checked once more before it leaves. Nothing is looked up before the user opens the list.

use crate::commands::CmdResult;
use crate::extras::{forget_failed, gate, http, mark_failed, recently_failed, Gated};
use crate::state::AppState;
use hex_core::LaunchCmd;
use hex_shop::cache::Cache;
use hex_shop::guides::{self, Facts, Id, Kind, Known, Place};
use hex_shop::net::Http;
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, PoisonError};
use tauri::{AppHandle, Manager};

const WIKIDATA: &str = "wikidata";
const GUIDES: &str = "steam-guides";

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Help {
    places: Vec<Place>,
    /// Somebody did not answer, so there may be more. Not kept: the next opening asks again.
    partial: bool,
}

/// The list on the screen. What was not kept on disk (half an answer) can be opened all the same.
static SHOWN: Mutex<Option<(String, Vec<Place>)>> = Mutex::new(None);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum To {
    Browser,
    Phone,
}

fn service(key: &'static str) -> Option<Gated<'static>> {
    http().filter(|_| !recently_failed(key)).map(|h| Gated { http: h, gate: gate(key) })
}

fn told(key: &str, asked: bool, failed: bool) {
    if failed {
        mark_failed(key);
    } else if asked {
        forget_failed(key);
    }
}

/// The public number of a game. An emulated game has none: "Diablo" of a console is not the one on the PC.
fn id_of(app: &AppHandle, id: &str, title: &str) -> Option<Id> {
    if hex_store::group::own_tile(id) {
        return None;
    }
    let known = if id.starts_with("steam:") { None } else { guides::known_id(title) };
    known.or_else(|| crate::details::details_appid(app, id).map(Id::Steam))
}

/// The website the developer names on the Steam page, from the answer the game page reads too.
fn steam_site(app: &AppHandle, appid: u32, lang: &str) -> Option<String> {
    let body = crate::details::steam_page(app, appid, lang).ok()?;
    body.get(appid.to_string())?.get("data")?.get("website")?.as_str().map(str::to_string)
}

fn title_of(app: &AppHandle, id: &str) -> CmdResult<String> {
    let game = app.state::<AppState>().store.lock().map_err(|e| e.to_string())?.game(id).ok_or("no such game")?;
    Ok(game.original_title.filter(|t| !t.trim().is_empty()).unwrap_or(game.title))
}

fn places_blocking(app: &AppHandle, id: &str, lang: &str) -> CmdResult<Help> {
    let title = title_of(app, id)?;
    let (ru, now) = (lang != "english", hex_store::now_unix());
    let cache = Cache::new(crate::details::cache_dir(app).ok_or("store unavailable")?);
    let mut help = Help::default();
    if let Some(number) = id_of(app, id, &title) {
        let (facts, steam) = std::thread::scope(|s| {
            let facts = s.spawn(|| {
                let web = service(WIKIDATA);
                let (f, failed) = guides::facts(web.as_ref().map(|g| g as &dyn Http), &cache, number, now);
                told(WIKIDATA, web.is_some(), failed);
                f
            });
            let steam = match number {
                Id::Steam(appid) => {
                    let web = service(GUIDES);
                    let (g, failed) = guides::guides(web.as_ref().map(|g| g as &dyn Http), &cache, appid, ru, now);
                    told(GUIDES, web.is_some(), failed);
                    help.partial = failed || g.is_none();
                    Some((appid, g, steam_site(app, appid, lang)))
                }
                Id::Item(_) => None,
            };
            (facts.join().ok().flatten(), steam)
        });
        help.partial |= facts.is_none();
        let known = steam.as_ref().map(|(appid, _, site)| Known { site: site.clone(), fixes: crate::extras::pcgw_cached(app, *appid).map(|p| p.url) });
        let counts = steam.and_then(|(appid, g, _)| Some((appid, g?)));
        help.places = guides::places(counts, &facts.unwrap_or_else(Facts::default), &known.unwrap_or_default(), ru);
    }
    *SHOWN.lock().unwrap_or_else(PoisonError::into_inner) = Some((id.to_string(), help.places.clone()));
    Ok(help)
}

/// The places for this game, best first; empty when nothing certain is known.
#[tauri::command]
pub async fn help_places(app: AppHandle, id: String, lang: String) -> CmdResult<Help> {
    tauri::async_runtime::spawn_blocking(move || places_blocking(&app, &id, &lang)).await.map_err(|e| e.to_string())?
}

/// Opens a place of the list just shown, or (`kind` left out) a search: for the game, or for one achievement of it.
#[tauri::command(async)]
pub fn help_open(app: AppHandle, id: String, kind: Option<Kind>, achievement: Option<String>, to: To, lang: String) -> CmdResult<()> {
    let title = title_of(&app, &id)?;
    let url = match kind {
        None => guides::search_url(&title, achievement.as_deref(), lang != "english"),
        Some(k) => {
            let shown = SHOWN.lock().unwrap_or_else(PoisonError::into_inner);
            let place = shown.as_ref().filter(|(of, _)| *of == id).and_then(|(_, list)| list.iter().find(|p| p.kind == k));
            place.map(|p| p.url.clone()).filter(|u| guides::allowed(k, u)).ok_or("no such place")?
        }
    };
    match to {
        To::Browser => app.state::<AppState>().launch.run_untracked(&LaunchCmd::uri(url)).map_err(|e| e.to_string()),
        To::Phone => {
            let what = kind.and_then(|k| serde_json::to_value(k).ok()).and_then(|v| v.as_str().map(str::to_string)).unwrap_or_else(|| "search".into());
            crate::phone::send_link(&id, &what, &url).then_some(()).ok_or_else(|| "no phone".to_string())
        }
    }
}
