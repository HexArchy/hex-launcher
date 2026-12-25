//! Age ratings on the page "Games for <child>": what the boards said about the games of this library, by the `ratings` block of Steam's
//! public `appdetails` answer. It only helps a parent to choose: nothing here allows a game, neither now nor later.
//!
//! Boards are named in words and only their ages are shown, no letters and no signs of theirs (docs/ARCHITECTURE.md, "Family").

use crate::details;
use crate::state::AppState;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

/// Steam allows about 200 requests in five minutes.
const GAP: Duration = Duration::from_millis(1500);
const MAX_IDS: usize = 5000;
/// Ratings Steam works out itself from a publisher's answers. No board has looked at the game.
const STEAM: &str = "Steam";

struct Board {
    /// Steam's name of it.
    key: &'static str,
    /// Ours, the same in every language.
    name: &'static str,
    /// Store regions it speaks for. All others go by PEGI.
    regions: &'static [&'static str],
    /// The ages it gives, without the last one: up to there everything would be marked.
    steps: &'static [u8],
    age: fn(&str) -> Option<u8>,
}

fn digits(s: &str) -> Option<u8> {
    s.trim_end_matches('+').parse().ok().filter(|a| *a <= 21)
}

/// `words` first, else the digits at the end of a mark ("ma15", "r18+"). A category that only advises to be with the child names no age.
fn mark(s: &str, words: &[(&str, u8)]) -> Option<u8> {
    if let Some((_, a)) = words.iter().find(|(w, _)| *w == s) {
        return Some(*a);
    }
    digits(s.trim_start_matches(|c: char| c.is_ascii_alphabetic()))
}

const PEGI: Board = Board { key: "pegi", name: "PEGI", regions: &[], steps: &[3, 7, 12, 16], age: digits };

const BOARDS: &[Board] = &[
    PEGI,
    Board {
        key: "esrb",
        name: "ESRB",
        regions: &["US", "CA", "MX"],
        steps: &[0, 10, 13, 17],
        age: |s| mark(s, &[("ec", 0), ("e", 0), ("e10", 10), ("t", 13), ("m", 17), ("ao", 18)]),
    },
    Board { key: "usk", name: "USK", regions: &["DE"], steps: &[0, 6, 12, 16], age: digits },
    Board { key: "oflc", name: "Australian Classification", regions: &["AU"], steps: &[0, 15], age: |s| mark(s, &[("g", 0), ("m", 15)]) },
    Board { key: "nzoflc", name: "New Zealand Classification", regions: &["NZ"], steps: &[0, 13, 16], age: |s| mark(s, &[("g", 0), ("m", 16)]) },
    Board { key: "kgrb", name: "GRAC", regions: &["KR"], steps: &[0, 12, 15], age: |s| mark(s, &[("all", 0)]) },
    Board { key: "dejus", name: "ClassInd", regions: &["BR"], steps: &[0, 10, 12, 14, 16], age: |s| mark(s, &[("l", 0)]) },
    Board { key: "cero", name: "CERO", regions: &["JP"], steps: &[0, 12, 15, 17], age: |s| mark(s, &[("a", 0), ("b", 12), ("c", 15), ("d", 17), ("z", 18)]) },
    Board { key: "csrr", name: "GSRR", regions: &["TW"], steps: &[0, 6, 12, 15], age: |s| mark(s, &[("g", 0), ("p", 6), ("pg", 12), ("r", 18)]) },
    Board { key: "mda", name: "IMDA", regions: &["SG"], steps: &[0, 16], age: |s| mark(s, &[("general", 0), ("adv", 16)]) },
    Board { key: "fpb", name: "FPB", regions: &["ZA"], steps: &[0, 13, 16], age: |s| mark(s, &[("a", 0)]) },
];
/// Asked in this order when the board of the region says nothing.
const OTHERS: [&str; 4] = ["pegi", "esrb", "usk", "kgrb"];
/// Where Steam's own answer is written, besides the block of the region's board.
const STEAMS: [&str; 3] = ["steam_germany", "steam_australia", "dejus"];

fn board_of(region: &str) -> &'static Board {
    BOARDS.iter().find(|b| b.regions.contains(&region)).unwrap_or(&BOARDS[0])
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Age {
    age: u8,
    /// Who says so, when it is not the board of the region.
    #[serde(skip_serializing_if = "Option::is_none")]
    by: Option<&'static str>,
}

/// What `ratings` says for a region: its board, else another one, else Steam's own answer. Text from outside: what is not understood
/// is no rating.
fn read(ratings: &Value, own: &Board) -> Option<Age> {
    let said = |key: &str, age: fn(&str) -> Option<u8>| {
        let r = ratings.get(key)?;
        let steams = r.get("rating_generated").is_some_and(|g| g.as_str().map_or(g == true || g == 1, |s| s == "1"));
        let word = r.get("rating")?.as_str().filter(|s| s.len() <= 12)?.trim().to_ascii_lowercase();
        Some((age(&word)?, steams))
    };
    if let Some((age, false)) = said(own.key, own.age) {
        return Some(Age { age, by: None });
    }
    let other = OTHERS.iter().filter_map(|k| BOARDS.iter().find(|b| b.key == *k)).find_map(|b| said(b.key, b.age).filter(|r| !r.1).map(|r| (r.0, b.name)));
    let steams = || {
        let of = |k: &&str| said(k, |s| mark(s, &[("l", 0), ("g", 0), ("m", 15)])).filter(|r| r.1);
        std::iter::once(&own.key).chain(&STEAMS).find_map(of).map(|r| (r.0, STEAM))
    };
    other.or_else(steams).map(|(age, by)| Age { age, by: Some(by) })
}

/// The Steam app an id names by itself. Titles are not compared: another game of the same name has another age.
fn app_in(id: &str) -> Option<u32> {
    let n = match id.split_once(':')? {
        ("steam", n) => n.parse().ok(),
        ("hydra", n) => hex_sources::hydra::steam_appid(n),
        ("crossover", n) => hex_sources::bottles::steam_appid(n),
        _ => None,
    };
    n.filter(|n| *n > 0)
}

/// Steam said something about this app, if only that it has no page. A bare `null` is no answer and must not count as "no rating".
fn answers(page: &Value, appid: u32) -> bool {
    page.get(appid.to_string()).is_some_and(Value::is_object)
}

fn answer(dir: &Path, appid: u32, lang: &str) -> Option<Value> {
    details::any_page(dir, appid, lang).filter(|p| answers(p, appid))
}

fn age_in(page: &Value, appid: u32, own: &Board) -> Option<Age> {
    read(page.get(appid.to_string())?.get("data")?.get("ratings")?, own)
}

#[derive(Debug, Default, Serialize)]
pub struct Ages {
    /// The board of the store region, in words.
    board: &'static str,
    steps: &'static [u8],
    /// Null: no rating. An id that is missing is not known yet.
    ages: BTreeMap<String, Option<Age>>,
}

/// From the pages Hex keeps. `None` for an app nobody has asked about yet.
fn kept(dir: &Path, apps: &[u32], lang: &str, own: &Board) -> Option<Option<Age>> {
    let mut open = false;
    for a in apps {
        match answer(dir, *a, lang) {
            Some(p) => {
                if let Some(age) = age_in(&p, *a, own) {
                    return Some(Some(age));
                }
            }
            None => open = true,
        }
    }
    (!open).then_some(None)
}

/// One request at a time, never closer together than [`GAP`], and none while the library gets its pages: that run has the same limit.
fn ask(app: &AppHandle, dir: &Path, apps: &[u32], lang: &str) -> Result<(), String> {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let Some(appid) = apps.iter().find(|a| answer(dir, **a, lang).is_none()) else { return Ok(()) };
    if crate::shop::switched_off() {
        return Err("store off".into());
    }
    if details::warming() || app.state::<AppState>().launch.any_active() {
        return Ok(());
    }
    if let Some(wait) = last.and_then(|t| GAP.checked_sub(t.elapsed())) {
        std::thread::sleep(wait);
    }
    let r = details::steam_page(app, *appid, lang);
    *last = Some(Instant::now());
    // the page goes on to the next game instead of asking about this one again and again
    r.and_then(|p| answers(&p, *appid).then_some(()).ok_or_else(|| "no answer".into()))
}

/// Ages of these tiles, for a parent. `fetch`: Steam is asked about the first one, if its page is not kept. The page asks for one after
/// another while it is open, so nothing goes on without it.
#[tauri::command]
pub async fn family_ages(app: AppHandle, ids: Vec<String>, lang: String, fetch: bool) -> Result<Ages, String> {
    super::get()?.is_parent(Instant::now())?;
    let run = move || {
        let state = app.state::<AppState>();
        let own = board_of(&state.shop.settings().region);
        let dir = details::cache_dir(&app).ok_or("store unavailable")?;
        let lang = details::safe_lang(&lang);
        let (copies, hidden) = {
            let st = state.store.lock().map_err(|e| e.to_string())?;
            let all: HashMap<String, Vec<String>> = st.games_with_copies().into_iter().map(|(g, ids)| (g.id, ids)).collect();
            // a hidden game is looked up only when its page is opened
            (all, fetch && ids.first().is_some_and(|id| st.all_hidden(std::slice::from_ref(id))))
        };
        let mut out = Ages { board: own.name, steps: own.steps, ages: BTreeMap::new() };
        for (i, id) in ids.into_iter().take(if fetch { 1 } else { MAX_IDS }).enumerate() {
            let alone = [id.clone()];
            let mut apps: Vec<u32> = copies.get(&id).map_or(&alone[..], |v| v).iter().filter_map(|c| app_in(c)).collect();
            apps.dedup();
            if fetch && i == 0 && !hidden {
                ask(&app, &dir, &apps, lang)?;
            }
            match kept(&dir, &apps, lang, own) {
                Some(age) => drop(out.ages.insert(id, age)),
                None if hidden => drop(out.ages.insert(id, None)),
                None => {}
            }
        }
        Ok(out)
    };
    tauri::async_runtime::spawn_blocking(run).await.map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn age(ratings: Value, region: &str) -> Option<(u8, Option<&'static str>)> {
        read(&ratings, board_of(region)).map(|a| (a.age, a.by))
    }

    /// As Steam answered on 24 December 2026 (Stardew Valley, Celeste, Red Dead Redemption 2), shortened.
    #[test]
    fn the_board_of_the_region_then_another_then_steam() {
        let farm = json!({ "esrb": { "rating": "e10" }, "pegi": { "rating": "12", "descriptors": "Violence" }, "usk": { "rating": "6" }, "oflc": { "rating": "pg" }, "dejus": { "rating": "12" } });
        for (region, want) in [
            ("RU", (12, None)),
            ("FR", (12, None)),
            ("US", (10, None)),
            ("DE", (6, None)),
            ("BR", (12, None)),
            ("AU", (12, Some("PEGI"))),
            ("JP", (12, Some("PEGI"))),
        ] {
            assert_eq!(age(farm.clone(), region), Some(want), "{region}");
        }
        let steams = |r: &str| json!({ "rating_generated": "1", "rating": r, "required_age": r });
        let climb = json!({ "dejus": steams("6"), "steam_germany": steams("6") });
        for region in ["RU", "BR", "DE", "US"] {
            assert_eq!(age(climb.clone(), region), Some((6, Some("Steam"))), "{region}: no board has seen it");
        }
        let west = json!({ "esrb": { "rating": "m" }, "pegi": { "rating": "18" }, "oflc": { "rating": "ma15" }, "nzoflc": { "rating": "r16" }, "csrr": { "rating": "R" }, "mda": { "rating": "M18" } });
        for (region, want) in [("US", 17), ("GB", 18), ("AU", 15), ("NZ", 16), ("TW", 18), ("SG", 18)] {
            assert_eq!(age(west.clone(), region), Some((want, None)), "{region}");
        }
    }

    #[test]
    fn what_is_not_understood_is_no_rating() {
        let long = "1".repeat(5000);
        for r in [
            json!(null),
            json!([]),
            json!({}),
            json!({ "pegi": {} }),
            json!({ "pegi": { "rating": 12 } }),
            json!({ "pegi": { "rating": "" } }),
            json!({ "pegi": { "rating": "99" } }),
            json!({ "pegi": { "rating": "-3" } }),
            json!({ "pegi": { "rating": long } }),
            json!({ "esrb": { "rating": "rp" } }),
            json!({ "oflc": { "rating": "pg" } }),
            json!({ "crl": { "rating": "18" } }),
        ] {
            assert_eq!(age(r.clone(), "RU"), None, "{r}");
        }
    }

    #[test]
    fn every_board_has_its_steps_in_order() {
        for b in BOARDS {
            assert!(b.steps.windows(2).all(|w| w[0] < w[1]) && b.steps.last().is_some_and(|s| *s < 18), "{}", b.name);
        }
        assert!(OTHERS.iter().all(|k| BOARDS.iter().any(|b| b.key == *k)));
        for r in hex_shop::offers::STEAM_REGIONS {
            assert!(!board_of(r.0).name.is_empty());
        }
    }

    #[test]
    fn only_an_id_that_names_the_app_counts() {
        assert_eq!((app_in("steam:570"), app_in("steam:0"), app_in("gog:570"), app_in("epic:x"), app_in("x")), (Some(570), None, None, None, None));
    }

    #[test]
    fn kept_pages_answer_without_the_network() {
        let d = std::env::temp_dir().join(format!("hex-ages-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let page = |id: u32, data: Value| details::write_cache(&d.join(format!("{id}-german.json")), &json!({ id.to_string(): data }));
        page(1, json!({ "success": true, "data": { "ratings": { "pegi": { "rating": "7" } } } }));
        page(2, json!({ "success": false }));
        page(3, json!({ "success": true, "data": { "ratings": null } }));
        let of = |apps: &[u32]| kept(&d, apps, "russian", board_of("RU"));
        let seven = Some(Some(Age { age: 7, by: None }));
        assert_eq!((of(&[1]), of(&[2]), of(&[3]), of(&[])), (seven.clone(), Some(None), Some(None), Some(None)));
        details::write_cache(&d.join("5-russian.json"), &Value::Null);
        page(6, json!(null));
        assert_eq!((of(&[5]), of(&[6]), of(&[5, 1]).is_some()), (None, None, true), "nothing said is not no rating");
        assert_eq!((of(&[4]), of(&[2, 4]), of(&[4, 1])), (None, None, seven), "nobody has asked about 4 yet");
        let _ = std::fs::remove_dir_all(&d);
    }
}
