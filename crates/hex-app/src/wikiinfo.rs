//! Game page facts for games that are not on Steam (Minecraft, Battle.net, EA, Ubisoft, Xbox games...): Wikidata finds the
//! game by its title (only an item that is a video game, Q7889) and gives developer, publisher, release date, genres and a
//! picture; the intro of its Wikipedia article (interface language, else English) is the description. The page credits
//! Wikipedia. Results (also "nothing found") are cached, so a title is looked up at most once per TTL.

use crate::details::{read_cache, write_cache, GameDetails, Shot};
use hex_core::Lang;
use hex_shop::net::{enc, Http, UreqHttp};
use serde_json::Value;
use std::path::Path;

const TTL: i64 = 14 * 24 * 3600;
const VIDEO_GAME: &str = "Q7889";

/// "Minecraft (TLauncher)" -> "Minecraft", "Overwatch® 2" -> "Overwatch 2".
pub(crate) fn clean_title(t: &str) -> String {
    let t: String = t.chars().filter(|c| !matches!(c, '™' | '®' | '©')).collect();
    let t = match t.find(" (") {
        Some(i) if t.trim_end().ends_with(')') && i > 0 => t[..i].to_string(),
        _ => t,
    };
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn get_json(http: &dyn Http, url: &str) -> Option<Value> {
    serde_json::from_slice(&http.get(url).ok()?).ok()
}

fn claim_values<'a>(e: &'a Value, prop: &str) -> impl Iterator<Item = &'a Value> + 'a {
    e.get("claims").and_then(|c| c.get(prop)).and_then(Value::as_array).into_iter().flatten().filter_map(|c| c.get("mainsnak")?.get("datavalue")?.get("value"))
}

fn claim_ids(e: &Value, prop: &str) -> Vec<String> {
    claim_values(e, prop).filter_map(|v| v.get("id").and_then(Value::as_str)).map(str::to_string).collect()
}

const MONTHS_RU: [&str; 12] = ["янв.", "февр.", "мар.", "апр.", "мая", "июн.", "июл.", "авг.", "сент.", "окт.", "нояб.", "дек."];
const MONTHS_EN: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// Wikidata time `+2011-11-18T00:00:00Z` with its precision (9 year, 10 month, 11 day) -> "18 нояб. 2011 г." / "Nov 18, 2011".
pub(crate) fn format_date(time: &str, precision: u64, lang: Lang) -> String {
    let ru = lang == Lang::Ru;
    let t = time.trim_start_matches('+');
    let mut p = t.split(['-', 'T']);
    let (Some(y), m, d) = (p.next().filter(|y| y.len() == 4 && y.chars().all(|c| c.is_ascii_digit())), p.next(), p.next()) else { return String::new() };
    let m: usize = m.and_then(|m| m.parse().ok()).filter(|m| (1..=12).contains(m)).unwrap_or(0);
    let d: u32 = d.and_then(|d| d.parse().ok()).unwrap_or(0);
    // "18.11.2011" and "18/11/2011" need no names of months
    if matches!(lang, Lang::ZhCn | Lang::Ja | Lang::Ko) {
        return match (precision, m, d) {
            (11.., 1.., 1..) => format!("{y}/{m:02}/{d:02}"),
            (10.., 1.., _) => format!("{y}/{m:02}"),
            _ => y.to_string(),
        };
    }
    if lang.is_newer() {
        let sep = if matches!(lang, Lang::De | Lang::Pl | Lang::Tr | Lang::Uk) { '.' } else { '/' };
        return match (precision, m, d) {
            (11.., 1.., 1..) => format!("{d:02}{sep}{m:02}{sep}{y}"),
            (10.., 1.., _) => format!("{m:02}/{y}"),
            _ => y.to_string(),
        };
    }
    match (precision, m, d) {
        (11.., m, d) if m > 0 && d > 0 => {
            if ru {
                format!("{d} {} {y} г.", MONTHS_RU[m - 1])
            } else {
                format!("{} {d}, {y}", MONTHS_EN[m - 1])
            }
        }
        (10.., m, _) if m > 0 => {
            if ru {
                format!("{} {y} г.", MONTHS_RU[m - 1])
            } else {
                format!("{} {y}", MONTHS_EN[m - 1])
            }
        }
        _ => {
            if ru {
                format!("{y} г.")
            } else {
                y.to_string()
            }
        }
    }
}

/// Picture of the game on Wikimedia Commons (a file name of the P18 claim) through the Commons redirect, sized.
fn commons(file: &str, width: u32) -> Option<String> {
    let f = file.trim();
    if f.is_empty() || f.contains(['/', '\\', '?', '#']) || f.chars().any(char::is_control) {
        return None;
    }
    Some(format!("https://commons.wikimedia.org/wiki/Special:FilePath/{}?width={width}", enc(&f.replace(' ', "_"))))
}

/// Looks the game up. `None` only when the network failed (then the caller keeps a stale cache); `Some(empty)` when nothing fits.
pub(crate) fn lookup(http: &dyn Http, title: &str, ui: Lang) -> Option<GameDetails> {
    let lang = ui.short();
    let q = clean_title(title);
    if q.is_empty() {
        return Some(GameDetails::default());
    }
    let search = get_json(
        http,
        &format!("https://www.wikidata.org/w/api.php?action=wbsearchentities&search={}&language={lang}&uselang={lang}&type=item&limit=7&format=json", enc(&q)),
    )?;
    let ids: Vec<String> =
        search.get("search").and_then(Value::as_array).into_iter().flatten().filter_map(|x| x.get("id").and_then(Value::as_str)).map(str::to_string).collect();
    if ids.is_empty() {
        return Some(GameDetails::default());
    }
    let ents = get_json(
        http,
        &format!(
            "https://www.wikidata.org/w/api.php?action=wbgetentities&ids={}&props=claims|sitelinks&sitefilter={lang}wiki|enwiki&format=json",
            ids.join("|")
        ),
    )?;
    let ents = ents.get("entities")?;
    // the first search hit that is a video game (not the franchise, the film or a DLC)
    let Some(e) = ids.iter().filter_map(|id| ents.get(id)).find(|e| claim_ids(e, "P31").iter().any(|c| c == VIDEO_GAME)) else {
        return Some(GameDetails::default());
    };

    let (dev, publ, genre) = (claim_ids(e, "P178"), claim_ids(e, "P123"), claim_ids(e, "P136"));
    let mut want: Vec<String> = dev.iter().chain(&publ).chain(genre.iter().take(4)).cloned().collect();
    want.dedup();
    let label_lang = ui.code().to_ascii_lowercase(); // Wikidata has names in "pt-br" next to "pt"
    let labels = if want.is_empty() {
        Value::Null
    } else {
        // a failed call (rate limit) fails the whole lookup: half the facts are never cached for two weeks
        get_json(
            http,
            &format!(
                "https://www.wikidata.org/w/api.php?action=wbgetentities&ids={}&props=labels&languages={label_lang}|{lang}|mul|en&format=json",
                want.join("|")
            ),
        )?
    };
    let label = |id: &String| {
        let l = labels.get("entities")?.get(id)?.get("labels")?;
        // names of companies are often only under "mul" (the same in every language)
        l.get(&label_lang).or_else(|| l.get(lang)).or_else(|| l.get("mul")).or_else(|| l.get("en"))?.get("value")?.as_str().map(str::to_string)
    };
    let names = |ids: &[String], n: usize| -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for s in ids.iter().filter_map(label) {
            if !out.contains(&s) {
                out.push(s);
            }
        }
        out.into_iter().take(n).collect()
    };
    let release = claim_values(e, "P577")
        .filter_map(|v| Some((v.get("time")?.as_str()?.to_string(), v.get("precision").and_then(Value::as_u64).unwrap_or(9))))
        .min_by(|a, b| a.0.cmp(&b.0))
        .map(|(t, p)| format_date(&t, p, ui))
        .unwrap_or_default();
    let shots: Vec<Shot> =
        claim_values(e, "P18").filter_map(Value::as_str).filter_map(|f| Some(Shot { thumb: commons(f, 640)?, full: commons(f, 1920)? })).take(4).collect();

    // the article in the interface language, else the English one
    let links = e.get("sitelinks");
    let article = [lang, "en"].iter().find_map(|l| Some((*l, links?.get(format!("{l}wiki"))?.get("title")?.as_str()?.to_string())));
    let about: Vec<String> = match article {
        Some((l, t)) => {
            let v = get_json(
                http,
                &format!("https://{l}.wikipedia.org/w/api.php?action=query&prop=extracts&exintro=1&explaintext=1&redirects=1&format=json&titles={}", enc(&t)),
            )?;
            let text = v
                .get("query")
                .and_then(|q| q.get("pages"))
                .and_then(Value::as_object)
                .and_then(|p| p.values().next())
                .and_then(|p| p.get("extract"))
                .and_then(Value::as_str)
                .unwrap_or("");
            text.split('\n').map(str::trim).filter(|p| p.chars().count() > 30).map(str::to_string).take(12).collect()
        }
        None => Vec::new(),
    };

    let has_data = !about.is_empty() || !dev.is_empty() || !release.is_empty();
    Some(GameDetails {
        has_data,
        short_description: about.first().cloned().unwrap_or_default(),
        about,
        developers: names(&dev, 4),
        publishers: names(&publ, 4),
        release_date: release,
        genres: names(&genre, 4),
        screenshots: shots,
        source: if has_data { "wikipedia".into() } else { String::new() },
        ..Default::default()
    })
}

fn cache_name(title: &str, lang: &str) -> String {
    // a short stable name: FNV-1a of the cleaned title
    let mut h: u64 = 0xcbf29ce484222325;
    for b in clean_title(title).to_lowercase().bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    }
    format!("wiki-{h:016x}-{lang}.json")
}

/// Details from Wikipedia / Wikidata for a game title (cache first; offline falls back to a stale copy, else nothing).
pub(crate) fn details(dir: &Path, title: &str, lang: &str) -> GameDetails {
    let lang = Lang::from_tag(lang).unwrap_or_default();
    let path = dir.join(cache_name(title, lang.short()));
    let from = |v: Value| serde_json::from_value::<GameDetails>(v).unwrap_or_default();
    if let Some(v) = read_cache(&path, TTL, false) {
        return from(v);
    }
    match UreqHttp::new().ok().and_then(|h| lookup(&h, title, lang)) {
        Some(d) => {
            if let Ok(v) = serde_json::to_value(&d) {
                write_cache(&path, &v);
            }
            d
        }
        None => read_cache(&path, TTL, true).map(from).unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_shop::net::FakeHttp;

    #[test]
    fn titles_and_dates() {
        assert_eq!(clean_title("Minecraft (TLauncher)"), "Minecraft");
        assert_eq!(clean_title("Overwatch®  2"), "Overwatch 2");
        assert_eq!(clean_title("(Test)"), "(Test)");
        assert_eq!(format_date("+2009-05-17T00:00:00Z", 11, Lang::Ru), "17 мая 2009 г.");
        assert_eq!(format_date("+2009-05-17T00:00:00Z", 11, Lang::En), "May 17, 2009");
        assert_eq!(format_date("+2019-02-00T00:00:00Z", 10, Lang::Ru), "февр. 2019 г.");
        assert_eq!(format_date("+2019-00-00T00:00:00Z", 9, Lang::En), "2019");
        assert_eq!(format_date("+2009-05-17T00:00:00Z", 11, Lang::De), "17.05.2009");
        assert_eq!(format_date("+2019-02-00T00:00:00Z", 10, Lang::Fr), "02/2019");
        assert_eq!(format_date("+2009-05-17T00:00:00Z", 11, Lang::Ja), "2009/05/17");
        assert_eq!(format_date("garbage", 11, Lang::Ru), "");
        assert_eq!(cache_name("Minecraft (TLauncher)", "ru"), cache_name("minecraft", "ru"));
        assert!(commons("a/b.png", 640).is_none());
        assert_eq!(
            commons("Minecraft - Block.png", 640).as_deref(),
            Some("https://commons.wikimedia.org/wiki/Special:FilePath/Minecraft_-_Block.png?width=640")
        );
    }

    #[test]
    fn finds_the_video_game_and_reads_its_facts() {
        let http = FakeHttp::new()
            .with_contains("wbsearchentities", r#"{"search":[{"id":"Q2"},{"id":"Q1"}]}"#)
            .with_contains(
                "props=claims",
                r#"{"entities":{
                  "Q2":{"claims":{"P31":[{"mainsnak":{"datavalue":{"value":{"id":"Q196600"}}}}]}},
                  "Q1":{"claims":{
                    "P31":[{"mainsnak":{"datavalue":{"value":{"id":"Q7889"}}}}],
                    "P178":[{"mainsnak":{"datavalue":{"value":{"id":"Q10"}}}}],
                    "P123":[{"mainsnak":{"datavalue":{"value":{"id":"Q10"}}}}],
                    "P136":[{"mainsnak":{"datavalue":{"value":{"id":"Q20"}}}}],
                    "P577":[{"mainsnak":{"datavalue":{"value":{"time":"+2011-11-18T00:00:00Z","precision":11}}}},{"mainsnak":{"datavalue":{"value":{"time":"+2009-05-17T00:00:00Z","precision":11}}}}],
                    "P18":[{"mainsnak":{"datavalue":{"value":"Shot one.png"}}}]},
                   "sitelinks":{"ruwiki":{"title":"Игра"}}}}}"#,
            )
            .with_contains("props=labels", r#"{"entities":{"Q10":{"labels":{"ru":{"value":"Студия"}}},"Q20":{"labels":{"en":{"value":"Sandbox"}}}}}"#)
            .with_contains("ru.wikipedia.org", r#"{"query":{"pages":{"1":{"extract":"Игра — компьютерная игра в жанре песочницы, первый абзац.\n\nВторой абзац статьи, тоже достаточно длинный.\nКоротко"}}}}"#);
        let d = lookup(&http, "Игра (Launcher)", Lang::Ru).unwrap();
        assert!(d.has_data);
        assert_eq!(d.source, "wikipedia");
        assert_eq!(d.developers, ["Студия"]);
        assert_eq!(d.publishers, ["Студия"]);
        assert_eq!(d.genres, ["Sandbox"], "English label when there is no Russian one");
        assert_eq!(d.release_date, "17 мая 2009 г.", "the earliest release");
        assert_eq!(d.about.len(), 2, "short lines are dropped");
        assert_eq!(d.short_description, d.about[0]);
        assert_eq!(d.screenshots.len(), 1);
    }

    #[test]
    fn no_video_game_means_no_data_and_offline_means_none() {
        let http = FakeHttp::new()
            .with_contains("wbsearchentities", r#"{"search":[{"id":"Q2"}]}"#)
            .with_contains("props=claims", r#"{"entities":{"Q2":{"claims":{"P31":[{"mainsnak":{"datavalue":{"value":{"id":"Q11424"}}}}]}}}}"#);
        let d = lookup(&http, "Some film", Lang::Ru).unwrap();
        assert!(!d.has_data);
        assert!(lookup(&FakeHttp::new(), "Anything", Lang::Ru).is_none(), "network failure is not cached as nothing");
        // the labels call fails (rate limit): no half answer
        let half = FakeHttp::new()
            .with_contains("wbsearchentities", r#"{"search":[{"id":"Q1"}]}"#)
            .with_contains("props=claims", r#"{"entities":{"Q1":{"claims":{"P31":[{"mainsnak":{"datavalue":{"value":{"id":"Q7889"}}}}],"P178":[{"mainsnak":{"datavalue":{"value":{"id":"Q10"}}}}]}}}}"#);
        assert!(lookup(&half, "Game", Lang::Ru).is_none());
    }
}
