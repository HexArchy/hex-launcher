//! "What to play" (scoring: `hex_store::suggest`). Everything comes from this computer: the library, the play log, and the
//! HowLongToBeat and genre answers already cached for other screens. Nothing is requested from the network here.

use crate::state::AppState;
use hex_core::{Game, PlayedFrom, Source};
use hex_store::suggest::{self, Ask, Candidate, Memory, Mode, Pick, With};
use hex_store::{now_unix, persist};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

/// The screen shows three; the rest fill the places of the ones turned down.
const PICKS: usize = 8;
const SHOWN: usize = 3;

/// `what-to-play.json` in the profile's data folder: the last answers, and what was turned down or shown lately.
/// Only on this PC: it joins neither backup nor sync.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct File {
    minutes: Option<u32>,
    mode: Mode,
    #[serde(flatten)]
    memory: Memory,
}

static LOCK: Mutex<()> = Mutex::new(());

fn path(app: &AppHandle) -> Option<PathBuf> {
    Some(app.state::<AppState>().store.lock().ok()?.paths().root.join("what-to-play.json"))
}

fn read(p: &std::path::Path, now: i64) -> File {
    let mut f = persist::read_json_lenient::<File>(p).ok().and_then(|x| x.0).unwrap_or_default();
    f.memory.tidy(now);
    f
}

fn change(app: &AppHandle, f: impl FnOnce(&mut File)) -> Result<(), String> {
    let p = path(app).ok_or("store lock")?;
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut file = read(&p, now_unix());
    f(&mut file);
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
    /// There are games to play with others, so that can be asked for.
    pub together: bool,
    /// Something was turned down, now or earlier, and can be forgotten.
    pub learned: bool,
    /// There is no network: only installed games that are not known to need one, and here those of the picks that should work without it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offline: Option<Vec<String>>,
}

/// A game that is not here cannot be fetched without a network, and one that is only played over the internet would end in an error.
fn fits_offline(installed: bool, works: Option<bool>) -> bool {
    installed && works != Some(false)
}

/// Is the play time all there is, not only what Hex saw? A game added by hand starts counting here (same rule as `playtimeInfo` in util.js).
fn full_time(g: &Game) -> bool {
    g.playtime_from != PlayedFrom::Hex || matches!(g.source, Source::Steam | Source::Itch | Source::Hydra | Source::Custom)
}

/// Story lengths by title. A library of thousands is thousands of small files, and "another one" asks again within seconds.
fn stories(app: &AppHandle, titles: impl Iterator<Item = String>) -> HashMap<String, Option<f32>> {
    static MEMO: Mutex<Option<(Instant, HashMap<String, Option<f32>>)>> = Mutex::new(None);
    let Some(dir) = crate::extras::hltb_dir(app) else { return HashMap::new() };
    let mut memo = MEMO.lock().unwrap_or_else(|e| e.into_inner());
    let mut known = memo.take().filter(|m| m.0.elapsed() < Duration::from_secs(300)).unwrap_or_else(|| (Instant::now(), HashMap::new()));
    for t in titles {
        known.1.entry(t).or_insert_with_key(|t| crate::extras::hltb_cached_main(&dir, t));
    }
    let out = known.1.clone();
    *memo = Some(known);
    out
}

/// A game, the ids of its copies, and whether it is out of the question: it runs, or it is in "Play next" already.
fn gather(app: &AppHandle, lang: &str, memory: &Memory) -> Result<Vec<(Candidate, Vec<String>, bool)>, String> {
    let state = app.state::<AppState>();
    let (tiles, sessions, named) = {
        let st = state.store.lock().map_err(|e| e.to_string())?;
        let tiles: Vec<_> = st.games_with_copies().into_iter().filter(|(g, _)| !g.hidden && (g.owned || g.family)).collect();
        let mut by: HashMap<String, Vec<u64>> = HashMap::new();
        for (id, _, s) in st.all_sessions() {
            by.entry(id).or_default().push(s.secs);
        }
        (tiles, by, st.shown_titles())
    };
    let genres = crate::details::genres_by_id(app, lang);
    let others = crate::details::with_others(app, lang);
    let story = stories(app, tiles.iter().map(|(g, _)| g.title.clone()));
    Ok(tiles
        .into_iter()
        // its drive is not connected: nothing to install
        .filter(|(g, _)| !g.away && (g.installed || g.source != Source::Emulators))
        .map(|(g, ids)| {
            let busy = g.play_next.is_some() || ids.iter().any(|id| state.launch.is_active(id));
            let (skips, seen) = memory.counts(&ids, g.last_played);
            let with = others.get(&g.id).copied().or((g.source == Source::Riot).then_some((With::Online, true)));
            let c = Candidate {
                sessions: ids.iter().filter_map(|id| sessions.get(id)).flatten().copied().collect(),
                full_time: full_time(&g),
                story_hours: story.get(&g.title).copied().flatten(),
                online: with.is_some_and(|w| w.1),
                with: with.map(|w| w.0),
                added_at: g.added_at.filter(|t| *t > 0),
                rating: g.rating,
                skips,
                seen,
                lent: g.family && !g.installed,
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
        let mut all = gather(&app, &lang, &file.memory)?;
        let library = all.len() as u32;
        let good = crate::online::offline().then(|| crate::details::good_for_by_id(&app, &lang));
        if let Some(good) = &good {
            all.retain(|(c, ..)| fits_offline(c.installed, good.get(&c.id).and_then(|g| g.offline)));
        }
        let state: HashMap<&str, (bool, bool)> =
            all.iter().map(|(c, ids, busy)| (c.id.as_str(), (*busy, file.memory.rests(ids, c.last_played, now)))).collect();
        let games: Vec<Candidate> = all.iter().map(|x| x.0.clone()).collect();
        // the answer may be older than the library: a question that is not offered any more is not answered with nothing
        let together = games.iter().any(|c| c.with.is_some());
        if file.mode == Mode::Together && !together {
            file.mode = Mode::Any;
        }
        let ask = Ask { minutes: file.minutes, mode: file.mode, now };
        let of = |c: &Candidate| state.get(c.id.as_str()).copied().unwrap_or_default();
        let picks = suggest::suggest(&games, |c| of(c) == (false, false), &ask, PICKS);
        let refused = suggest::suggest(&games, |c| of(c) == (false, true), &ask, usize::MAX).len() as u32;
        let on_screen: Vec<String> = picks.iter().take(SHOWN).filter_map(|p| all.iter().find(|x| x.0.id == p.id)).flat_map(|x| x.1.clone()).collect();
        if file.memory.show(&on_screen, now) {
            let _ = change(&app, |f| {
                f.memory.show(&on_screen, now);
            });
        }
        let works = |good: std::collections::BTreeMap<String, crate::goodfor::GoodFor>| {
            picks.iter().filter(|p| good.get(&p.id).is_some_and(|g| g.offline == Some(true))).map(|p| p.id.clone()).collect()
        };
        let offline = good.map(works);
        Ok(Suggestions { picks, minutes: file.minutes, mode: file.mode, refused, library, together, learned: !file.memory.is_empty(), offline })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// "Another one": this game is not suggested again for a few days, longer each time.
#[tauri::command]
pub async fn suggest_refuse(app: AppHandle, id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let ids: Vec<String> = app.state::<AppState>().store.lock().map_err(|e| e.to_string())?.copies(&id).into_iter().map(|g| g.id).collect();
        if ids.is_empty() {
            return Err("unknown game".into());
        }
        change(&app, |f| f.memory.refuse(&ids, now_unix()))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Forgets what was learned: the games turned down and what was shown.
#[tauri::command]
pub async fn suggest_reset(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || change(&app, |f| f.memory.clear())).await.map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_a_network_only_what_is_here_and_may_work() {
        assert!(fits_offline(true, Some(true)) && fits_offline(true, None), "unknown is not left out");
        assert!(!fits_offline(true, Some(false)) && !fits_offline(false, Some(true)));
    }

    #[test]
    fn the_file_of_an_older_hex_is_read_and_stays_readable_for_it() {
        let now = 1_797_076_800;
        let dir = std::env::temp_dir().join(format!("hex-wtp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("what-to-play.json");
        std::fs::write(&p, format!(r#"{{"minutes":120,"mode":"new","refused":{{"steam:1":{}}}}}"#, now - 100)).unwrap();
        let mut f = read(&p, now);
        assert_eq!((f.minutes, f.mode, f.memory.rests(&["steam:1".into()], None, now)), (Some(120), Mode::New, true));
        f.memory.refuse(&["steam:2".into()], now);
        let v = serde_json::to_value(&f).unwrap();
        assert_eq!((v["refused"]["steam:2"].as_i64(), v["skips"]["steam:2"]["n"].as_u64()), (Some(now), Some(1)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
