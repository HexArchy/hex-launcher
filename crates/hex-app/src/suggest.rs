//! "What to play" (scoring: `hex_store::suggest`). Everything comes from this computer: the library, the play log, and the
//! HowLongToBeat and genre answers already cached for other screens. Nothing is requested from the network here.

use crate::state::AppState;
use hex_core::{Game, PlayedFrom, Source};
use hex_store::suggest::{self, Ask, Candidate, Mode, Pick};
use hex_store::{now_unix, persist};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

/// A game the user turned down stays away this long.
const REST_SECS: i64 = 3 * 86_400;
const MAX_REFUSED: usize = 300;
/// The screen shows three; the rest fill the places of the ones turned down.
const PICKS: usize = 8;

/// `what-to-play.json` in the profile's data folder: the last answers and the games turned down lately.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct File {
    minutes: Option<u32>,
    mode: Mode,
    /// Game id (every copy) -> when.
    refused: BTreeMap<String, i64>,
}

static LOCK: Mutex<()> = Mutex::new(());

fn path(app: &AppHandle) -> Option<PathBuf> {
    Some(app.state::<AppState>().store.lock().ok()?.paths().root.join("what-to-play.json"))
}

fn read(p: &std::path::Path, now: i64) -> File {
    let mut f = persist::read_json_lenient::<File>(p).ok().and_then(|x| x.0).unwrap_or_default();
    // an entry from the future (the clock was wrong) would never expire
    f.refused.retain(|_, at| (now - REST_SECS..=now + 3600).contains(at));
    f
}

fn change(app: &AppHandle, f: impl FnOnce(&mut File)) -> Result<(), String> {
    let p = path(app).ok_or("store lock")?;
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut file = read(&p, now_unix());
    f(&mut file);
    while file.refused.len() > MAX_REFUSED {
        let Some(oldest) = file.refused.iter().min_by_key(|x| *x.1).map(|x| x.0.clone()) else { break };
        file.refused.remove(&oldest);
    }
    persist::write_json_atomic(&p, &file).map_err(|e| e.to_string())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestions {
    pub picks: Vec<Pick>,
    pub minutes: Option<u32>,
    pub mode: Mode,
    /// Games that would fit but were turned down lately.
    pub refused: u32,
    /// Games in the library (not hidden), so an empty answer can say why.
    pub library: u32,
}

/// Is the play time all there is, not only what Hex saw? A game added by hand starts counting here (same rule as `playtimeInfo` in util.js).
fn full_time(g: &Game) -> bool {
    g.playtime_from != PlayedFrom::Hex || matches!(g.source, Source::Steam | Source::Itch | Source::Hydra | Source::Custom)
}

fn gather(app: &AppHandle, lang: &str) -> Result<Vec<(Candidate, Vec<String>, bool)>, String> {
    let state = app.state::<AppState>();
    let (tiles, sessions, named) = {
        let st = state.store.lock().map_err(|e| e.to_string())?;
        let tiles: Vec<_> = st.games_with_copies().into_iter().filter(|(g, _)| !g.hidden && g.owned).collect();
        let mut by: HashMap<String, Vec<u64>> = HashMap::new();
        for (id, _, s) in st.all_sessions() {
            by.entry(id).or_default().push(s.secs);
        }
        (tiles, by, st.shown_titles())
    };
    let genres = crate::details::genres_by_id(app, lang);
    let dir = crate::extras::hltb_dir(app);
    Ok(tiles
        .into_iter()
        .map(|(g, ids)| {
            let busy = ids.iter().any(|id| state.launch.is_active(id));
            let c = Candidate {
                sessions: ids.iter().filter_map(|id| sessions.get(id)).flatten().copied().collect(),
                full_time: full_time(&g),
                story_hours: dir.as_deref().and_then(|d| crate::extras::hltb_cached_main(d, &g.title)),
                genres: genres.get(&g.id).map(|v| v.iter().map(|x| (x.id, x.name.clone())).collect()).unwrap_or_default(),
                title: named.get(&g.id).cloned().unwrap_or(g.title),
                id: g.id,
                installed: g.installed,
                favorite: g.favorite,
                status: g.status,
                playtime_secs: g.playtime_secs,
                last_played: g.last_played,
            };
            (c, ids, busy)
        })
        .collect())
}

/// Suggestions for `minutes` (null = any) and `mode`; without `mode` the last answers are used again.
#[tauri::command]
pub async fn suggest_games(app: AppHandle, minutes: Option<u32>, mode: Option<Mode>, lang: String) -> Result<Suggestions, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let now = now_unix();
        let p = path(&app).ok_or("store lock")?;
        let mut file = read(&p, now);
        if let Some(mode) = mode {
            let minutes = minutes.map(|m| m.clamp(10, 24 * 60));
            if (file.minutes, file.mode) != (minutes, mode) {
                (file.minutes, file.mode) = (minutes, mode);
                // only a remembered answer: not worth failing the screen for
                let _ = change(&app, |f| (f.minutes, f.mode) = (minutes, mode));
            }
        }
        let all = gather(&app, &lang)?;
        let state: HashMap<&str, (bool, bool)> =
            all.iter().map(|(c, ids, busy)| (c.id.as_str(), (*busy, ids.iter().any(|id| file.refused.contains_key(id))))).collect();
        let games: Vec<Candidate> = all.iter().map(|x| x.0.clone()).collect();
        let ask = Ask { minutes: file.minutes, mode: file.mode, now };
        let of = |c: &Candidate| state.get(c.id.as_str()).copied().unwrap_or_default();
        let picks = suggest::suggest(&games, |c| of(c) == (false, false), &ask, PICKS);
        let refused = suggest::suggest(&games, |c| of(c) == (false, true), &ask, usize::MAX).len() as u32;
        Ok(Suggestions { picks, minutes: file.minutes, mode: file.mode, refused, library: games.len() as u32 })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// "Another one": this game is not suggested again for a few days.
#[tauri::command]
pub async fn suggest_refuse(app: AppHandle, id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let ids: Vec<String> = app.state::<AppState>().store.lock().map_err(|e| e.to_string())?.copies(&id).into_iter().map(|g| g.id).collect();
        if ids.is_empty() {
            return Err("unknown game".into());
        }
        change(&app, |f| f.refused.extend(ids.into_iter().map(|id| (id, now_unix()))))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Forgets which games were turned down.
#[tauri::command]
pub async fn suggest_reset(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || change(&app, |f| f.refused.clear())).await.map_err(|e| e.to_string())?
}
