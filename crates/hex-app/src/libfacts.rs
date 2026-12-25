//! What the library filters need of every Steam game, in one question per hundred games: categories, systems, languages. The full pages
//! ([`crate::details`]) come one by one over minutes and win where they are kept; until then these stand in. Genres are not taken: the
//! only ones in this answer are tags, and they differ from the page's.

use crate::goodfor::{from_ids, GoodFor};
use hex_core::Lang;
use hex_shop::net::{enc, Http, NetError};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

/// In `store-cache`; the clean-up of old files there leaves it alone.
pub(crate) const FILE: &str = "facts.json";
const KEEP: i64 = 30 * 86_400;
/// As many as Steam's own store page asks for.
const CHUNK: usize = 100;
const GAP: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Fact {
    at: i64,
    /// Nothing here is "unknown", never "no".
    pub(crate) cats: Vec<u64>,
    pub(crate) win: bool,
    pub(crate) mac: bool,
    pub(crate) linux: bool,
    /// Steam's numbers of languages.
    langs: Vec<u32>,
}

pub(crate) type Facts = BTreeMap<u32, Fact>;

impl Fact {
    pub(crate) fn good_for(&self, lang: &str) -> GoodFor {
        let speaks = Lang::ALL.into_iter().find(|l| l.steam() == lang).filter(|_| !self.langs.is_empty());
        from_ids(&self.cats, false, speaks.map(|l| numbers(l).iter().any(|n| self.langs.contains(n))))
    }
}

/// Steam's `ELanguage`. Another kind of the language counts, as on the page.
fn numbers(l: Lang) -> &'static [u32] {
    match l {
        Lang::En => &[0],
        Lang::De => &[1],
        Lang::Fr => &[2],
        Lang::Ko => &[4],
        Lang::Es => &[5, 27],
        Lang::ZhCn => &[6],
        Lang::Ru => &[8],
        Lang::Ja => &[10],
        Lang::Pl => &[12],
        Lang::Tr => &[21],
        Lang::PtBr => &[22, 11],
        Lang::Uk => &[26],
    }
}

/// The kept facts; the file is read again only when it changed.
pub(crate) fn kept(dir: &Path) -> Arc<Facts> {
    type Seen = (std::path::PathBuf, SystemTime, u64);
    static MEMO: Mutex<Option<(Seen, Arc<Facts>)>> = Mutex::new(None);
    let path = dir.join(FILE);
    let Some(seen) = std::fs::metadata(&path).ok().and_then(|m| Some((path.clone(), m.modified().ok()?, m.len()))) else { return Default::default() };
    let mut memo = MEMO.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, f)) = memo.as_ref().filter(|(s, _)| *s == seen) {
        return f.clone();
    }
    // held for a moment by another program: looked at again next time
    let Ok(bytes) = std::fs::read(&path) else { return Default::default() };
    let f: Arc<Facts> = Arc::new(crate::details::cache_body(&bytes, 0, true).and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default());
    *memo = Some((seen, f.clone()));
    f
}

fn url(ids: &[u32], country: &str) -> String {
    let ids: Vec<Value> = ids.iter().map(|i| json!({ "appid": i })).collect();
    let ask = json!({
        "ids": ids,
        "context": { "language": "english", "country_code": country },
        "data_request": { "include_platforms": true, "include_supported_languages": true },
    });
    format!("https://api.steampowered.com/IStoreBrowseService/GetItems/v1/?input_json={}", enc(&ask.to_string()))
}

/// The facts of an answer, and the games Steam does not show in this country.
fn parse(body: &[u8], now: i64) -> Option<(Facts, Vec<u32>)> {
    let v: Value = serde_json::from_slice(body).ok()?;
    let (mut facts, mut closed) = (Facts::new(), Vec::new());
    for i in v.get("response")?.get("store_items").and_then(Value::as_array).into_iter().flatten() {
        let Some(id) = i.get("appid").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok()) else { continue };
        let flag = |p: &str| i.pointer(p).and_then(Value::as_bool) == Some(true);
        if flag("/unvailable_for_country_restriction") {
            closed.push(id); // Steam spells it this way
        }
        if i.get("success").and_then(Value::as_i64) != Some(1) {
            continue;
        }
        let list = |p: &str| i.pointer(p).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_u64);
        let cats = ["supported_player", "feature", "controller"].iter().flat_map(|k| list(&format!("/categories/{k}_categoryids"))).collect();
        let langs = i.get("supported_languages").and_then(Value::as_array).into_iter().flatten();
        let langs = langs.filter(|l| l.get("supported").and_then(Value::as_bool) == Some(true)).filter_map(|l| l.get("elanguage")?.as_u64()?.try_into().ok());
        let fact = Fact {
            at: now,
            cats,
            win: flag("/platforms/windows"),
            mac: flag("/platforms/mac"),
            linux: flag("/platforms/steamos_linux"),
            langs: langs.collect(),
        };
        facts.insert(id, fact);
    }
    Some((facts, closed))
}

fn pause() {
    std::thread::sleep(if cfg!(test) { Duration::ZERO } else { GAP });
}

pub(crate) fn ask(http: &dyn Http, ids: &[u32], country: &str, now: i64) -> Result<Facts, NetError> {
    let get = |ids: &[u32], country: &str| parse(&http.get(&url(ids, country))?, now).ok_or_else(|| NetError::Net("no list".into()));
    let (mut facts, closed) = get(ids, country)?;
    // What is not sold in this country is the same game everywhere. Without an answer the first one still counts.
    if !closed.is_empty() && country != "US" {
        pause();
        if let Ok((more, _)) = get(&closed, "US") {
            facts.extend(more);
        }
    }
    Ok(facts)
}

/// Fetches the facts of the games in `want` that are not kept yet or are a month old, and forgets the games that are not in `library`.
/// `wait` is called before every question. The first error ends it; what came before is kept. Tells how many games got facts.
pub(crate) fn fill(
    http: &dyn Http,
    dir: &Path,
    want: &[u32],
    library: &std::collections::HashSet<u32>,
    country: &str,
    now: i64,
    mut wait: impl FnMut(),
) -> Result<usize, NetError> {
    let before = kept(dir);
    let mut facts = (*before).clone();
    facts.retain(|id, _| library.contains(id));
    let mut todo: Vec<u32> = want.iter().copied().filter(|id| !facts.get(id).is_some_and(|f| (0..KEEP).contains(&(now - f.at)))).collect();
    todo.sort_unstable();
    todo.dedup();
    let (mut got, mut end) = (0, Ok(()));
    for (n, ids) in todo.chunks(CHUNK).enumerate() {
        if n > 0 {
            pause();
        }
        wait();
        match ask(http, ids, country, now) {
            Ok(new) => {
                got += new.len();
                facts.extend(new);
                // a game Steam says nothing about is not asked for again at every visit of the library
                for id in ids {
                    facts.entry(*id).or_default().at = now;
                }
            }
            Err(e) => {
                end = Err(e);
                break;
            }
        }
    }
    if facts != *before {
        if let Ok(v) = serde_json::to_value(&facts) {
            crate::details::write_cache(&dir.join(FILE), &v);
        }
    }
    end.map(|()| got)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_shop::net::FakeHttp;
    use std::collections::HashSet;

    /// Portal 2 and Hades as Steam answered on 25 December 2026, shortened to what is read, and a number that is no game.
    const BATCH: &str = r#"{"response":{"store_items":[
      {"id":620,"success":1,"appid":620,"categories":{"supported_player_categoryids":[2,1,9,38,39,24],"feature_categoryids":[22,29,13,30,51,23,41,42,43,44,62],"controller_categoryids":[28,55,57]},
       "platforms":{"windows":true,"steamos_linux":true,"vr_support":{}},"supported_languages":[{"elanguage":0,"supported":true},{"elanguage":8,"supported":true},{"elanguage":4,"supported":false}]},
      {"id":1145360,"success":1,"appid":1145360,"categories":{"supported_player_categoryids":[2],"feature_categoryids":[22,29,13,23,41,42,43,62],"controller_categoryids":[28]},
       "platforms":{"windows":true,"mac":true,"vr_support":{}},"supported_languages":[{"elanguage":0,"supported":true},{"elanguage":8,"supported":true}]},
      {"id":77,"success":1,"appid":77},
      {"id":999999999,"success":15,"appid":0},{"id":88,"success":15,"appid":88,"unvailable_for_country_restriction":true}]}}"#;

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("hex-libfacts-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_batch_says_the_same_as_the_pages() {
        let (facts, closed) = parse(BATCH.as_bytes(), 5).unwrap();
        assert_eq!((facts.keys().copied().collect::<Vec<_>>(), closed), (vec![77, 620, 1_145_360], vec![88]));
        let page = |ids: &[u64], langs: &str| {
            let cats: Vec<Value> = ids.iter().map(|i| json!({ "id": i })).collect();
            json!({ "controller_support": "full", "categories": cats, "supported_languages": format!("{langs}<br>footnote") })
        };
        let portal = page(&[2, 1, 9, 38, 39, 24, 22, 28, 29, 13, 51, 30, 55, 57, 23, 41, 42, 43, 44, 62], "английский, русский");
        let hades = page(&[2, 22, 28, 29, 13, 23, 41, 42, 43, 62], "английский, русский");
        assert_eq!(facts[&620].good_for("russian"), crate::goodfor::read(&portal, "russian"));
        assert_eq!(facts[&1_145_360].good_for("russian"), crate::goodfor::read(&hades, "russian"));
        assert_eq!(facts[&620].good_for("koreana").lang, Some(false));
        assert!((facts[&620].win, facts[&620].mac, facts[&620].linux) == (true, false, true) && facts[&1_145_360].mac);
        assert_eq!(facts[&77].good_for("russian"), GoodFor::default(), "says nothing: unknown, not no");
        assert!(parse(b"{}", 5).is_none() && parse(b"<html>", 5).is_none());
    }

    #[test]
    fn hundreds_of_games_are_a_few_questions_and_the_answers_are_kept() {
        let d = dir("fill");
        let ids: Vec<u32> = (1..=250).collect();
        let library: HashSet<u32> = ids.iter().copied().chain([620]).collect();
        let http = FakeHttp::new().with_contains("GetItems", BATCH.replace(r#","unvailable_for_country_restriction":true"#, ""));
        let mut waits = 0;
        assert_eq!(fill(&http, &d, &ids, &library, "KZ", 1000, || waits += 1).unwrap(), 9);
        assert_eq!((http.count(), waits), (3, 3));
        assert_eq!(kept(&d).iter().filter(|(_, f)| !f.cats.is_empty()).map(|(id, _)| *id).collect::<Vec<_>>(), [620, 1_145_360]);
        let http = FakeHttp::new();
        assert_eq!((fill(&http, &d, &ids, &library, "KZ", 2000, || ()).unwrap(), http.count()), (0, 0), "nor are those asked again that Steam does not know");
        // kept for a month, then asked again; what left the library is forgotten
        let left: HashSet<u32> = [620].into();
        let ask = |at: i64| {
            let http = FakeHttp::new().with_contains("GetItems", BATCH);
            fill(&http, &d, &[620], &left, "US", at, || ()).unwrap();
            http.count()
        };
        assert_eq!(ask(1000 + KEEP - 1), 0);
        assert_eq!(kept(&d).keys().copied().collect::<Vec<_>>(), [620]);
        assert_eq!(ask(1000 + KEEP), 1);
        // no network: what is known stays
        assert!(fill(&FakeHttp::new(), &d, &[620], &left, "US", 1000 + 3 * KEEP, || ()).is_err());
        assert!(!kept(&d).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_game_not_sold_here_is_asked_about_once_more() {
        let http =
            FakeHttp::new().with(&url(&[88], "RU"), BATCH).with(&url(&[88], "US"), BATCH.replace(r#""success":15,"appid":88"#, r#""success":1,"appid":88"#));
        assert!(ask(&http, &[88], "RU", 1).unwrap().contains_key(&88));
        assert_eq!(http.count(), 2);
        let http = FakeHttp::new().with(&url(&[88], "RU"), BATCH);
        assert!(ask(&http, &[88], "RU", 1).unwrap().contains_key(&620), "the second question failed, the first answer stays");
    }
}
