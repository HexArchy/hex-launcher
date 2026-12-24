//! Finding a game's facts when the library has no Steam app id for it (games owned in Epic, EA, Ubisoft, GOG...): the Steam
//! store search by title (trademark signs, punctuation and edition names do not count), then the game's own store catalogue
//! (Epic's store search, GOG's catalogue). Every answer, "nothing found" too, is cached; a failed request is not, and fails quietly.

use crate::details::{read_cache, write_cache, GameDetails, Shot};
use hex_core::Lang;
use hex_shop::net::{enc, Http};
use serde_json::{json, Value};
use std::path::Path;

const HIT_TTL: i64 = 30 * 24 * 3600;
const MISS_TTL: i64 = 3 * 24 * 3600;
const CATALOG_TTL: i64 = 7 * 24 * 3600;

/// Words that name an edition, not the game ("Celebration Edition", "Game of the Year Edition", "GOTY").
const EDITION_WORDS: [&str; 23] = [
    "edition",
    "standard",
    "deluxe",
    "definitive",
    "ultimate",
    "complete",
    "premium",
    "goty",
    "gold",
    "celebration",
    "anniversary",
    "enhanced",
    "digital",
    "special",
    "collector's",
    "collectors",
    "legendary",
    "game",
    "of",
    "the",
    "year",
    "-",
    "–",
];

/// "STAR WARS™ Battlefront™ II: Celebration Edition" -> "STAR WARS Battlefront II": the title without its edition name at the
/// end ("... Edition", "... GOTY", after ":" or " - " too). None when nothing would be cut or nothing would remain.
pub(crate) fn base_title(title: &str) -> Option<String> {
    let t = crate::wikiinfo::clean_title(title);
    let words: Vec<&str> = t.split_whitespace().collect();
    let low: Vec<String> = words.iter().map(|w| w.to_lowercase()).collect();
    if !matches!(low.last().map(String::as_str), Some("edition" | "goty")) {
        return None;
    }
    // the longest tail of edition words; "Edition" alone ("Hollow Knight Edition"?) needs one more edition word before it
    let mut cut = low.len();
    while cut > 1 && EDITION_WORDS.contains(&low[cut - 1].as_str()) {
        cut -= 1;
    }
    // "of the" / "the" must not eat into the game's own name: the tail starts at an edition word proper
    while cut < low.len() && matches!(low[cut].as_str(), "of" | "the" | "-" | "–") {
        cut += 1;
    }
    let tail = &low[cut..];
    let enough = tail.len() >= 2 || tail.first().is_some_and(|w| w == "goty");
    let head = words[..cut].join(" ");
    let head = head.trim_end_matches([':', '-', '–', '—', ',', ' ']).trim().to_string();
    (enough && !head.is_empty()).then_some(head)
}

/// The titles to search with, best first: the cleaned title, then the title without its edition name.
pub(crate) fn title_variants(title: &str) -> Vec<String> {
    let mut v = vec![crate::wikiinfo::clean_title(title)];
    if let Some(b) = base_title(title) {
        if !v.contains(&b) {
            v.push(b);
        }
    }
    v.retain(|s| s.chars().count() >= 2);
    v
}

/// The same game by name: normalised titles equal, with or without the edition name on either side.
pub(crate) fn same_game(a: &str, b: &str) -> bool {
    let keys = |t: &str| {
        let mut k = vec![hex_sources::normalize_title(t)];
        if let Some(b) = base_title(t) {
            k.push(hex_sources::normalize_title(&b));
        }
        k.retain(|s| !s.is_empty());
        k
    };
    let (ka, kb) = (keys(a), keys(b));
    ka.iter().any(|x| kb.contains(x))
}

fn cache_key(prefix: &str, title: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in crate::wikiinfo::clean_title(title).to_lowercase().bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    }
    format!("{prefix}-{h:016x}.json")
}

/// Steam app id of a game that is not on Steam in this library, found by the store search. `Err` only for a failed request.
pub(crate) fn search_steam(http: &dyn Http, title: &str) -> Result<Option<u32>, ()> {
    for q in title_variants(title) {
        let url = format!("https://store.steampowered.com/api/storesearch/?term={}&l=english&cc=us", enc(&q));
        let body = http.get(&url).map_err(|_| ())?;
        // not a store answer (an error page): neither a hit nor a miss
        if serde_json::from_slice::<Value>(&body).ok().and_then(|v| v.get("items").cloned()).is_none() {
            return Err(());
        }
        let hits = hex_shop::providers::steam::parse_storesearch(&body);
        // the exact title first, then the same game without the edition name
        let exact = hits.iter().find(|h| hex_sources::normalize_title(&h.name) == hex_sources::normalize_title(title));
        if let Some(h) = exact.or_else(|| hits.iter().find(|h| same_game(&h.name, title))) {
            return Ok(Some(h.id));
        }
    }
    Ok(None)
}

/// `search_steam` with its cache (`steamsearch-*.json` in the store cache): a hit for a month, a miss for three days.
pub(crate) fn steam_appid(dir: &Path, http: Option<&dyn Http>, title: &str) -> Option<u32> {
    let path = dir.join(cache_key("steamsearch", title));
    if let Some(v) = read_cache(&path, HIT_TTL, false) {
        let id = v.get("appid").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok());
        let fresh_miss = read_cache(&path, MISS_TTL, false).is_some();
        if id.is_some() || fresh_miss {
            return id;
        }
    }
    match search_steam(http?, title) {
        Ok(id) => {
            write_cache(&path, &json!({ "appid": id }));
            id
        }
        // offline or refused: an older answer still counts
        Err(()) => read_cache(&path, i64::MAX / 4, true).and_then(|v| v.get("appid").and_then(Value::as_u64)).and_then(|n| u32::try_from(n).ok()),
    }
}

const EPIC_QUERY: &str = "query($k:String,$c:String,$l:String){Catalog{searchStore(keywords:$k,count:8,country:$c,locale:$l,category:\"games/edition/base|bundles/games|games/edition\"){elements{title description seller{name} keyImages{type url}}}}}";

/// Epic's store search (unofficial graphql, may sit behind a bot check): the short description, the seller and a wide picture.
pub(crate) fn epic_details(http: &dyn Http, title: &str, lang: Lang) -> Option<GameDetails> {
    let vars =
        json!({ "k": crate::wikiinfo::clean_title(title), "c": "US", "l": match lang { Lang::En | Lang::Uk => "en-US", Lang::Es => "es-ES", l => l.code() } })
            .to_string();
    let url = format!("https://store.epicgames.com/graphql?query={}&variables={}", enc(EPIC_QUERY), enc(&vars));
    let v: Value = serde_json::from_slice(&http.get(&url).ok()?).ok()?;
    let list = v.pointer("/data/Catalog/searchStore/elements")?.as_array()?;
    let e = list.iter().find(|e| e.get("title").and_then(Value::as_str).is_some_and(|t| same_game(t, title)));
    let Some(e) = e else { return Some(GameDetails::default()) };
    let description = e.get("description").and_then(Value::as_str).map(str::trim).unwrap_or("").to_string();
    // a description that only repeats the title says nothing
    let description = if same_game(&description, title) { String::new() } else { description };
    let seller: Vec<String> = e.pointer("/seller/name").and_then(Value::as_str).map(|s| vec![s.to_string()]).unwrap_or_default();
    let shots: Vec<Shot> = e
        .get("keyImages")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|i| matches!(i.get("type").and_then(Value::as_str), Some("OfferImageWide" | "DieselStoreFrontWide")))
        .filter_map(|i| i.get("url").and_then(Value::as_str))
        .filter(|u| u.starts_with("https://cdn1.epicgames.com/") && !u.contains(['"', '\'', ' ', '\\']))
        .take(2)
        .map(|u| Shot { thumb: u.to_string(), full: u.to_string() })
        .collect();
    let has_data = !description.is_empty();
    Some(GameDetails {
        has_data,
        short_description: description.clone(),
        about: if description.is_empty() { Vec::new() } else { vec![description] },
        publishers: seller,
        screenshots: if has_data { shots } else { Vec::new() },
        source: if has_data { "epic".into() } else { String::new() },
        ..Default::default()
    })
}

/// GOG's public catalogue: developers, publishers, genres and the release date of the product with this title.
pub(crate) fn gog_details(http: &dyn Http, title: &str) -> Option<GameDetails> {
    let q = hex_sources::normalize_title(title);
    let url = format!("https://catalog.gog.com/v1/catalog?query=like:{}&productType=in:game&limit=5", enc(&q));
    let v: Value = serde_json::from_slice(&http.get(&url).ok()?).ok()?;
    let list = v.get("products")?.as_array()?;
    let Some(p) = list.iter().find(|p| p.get("title").and_then(Value::as_str).is_some_and(|t| same_game(t, title))) else {
        return Some(GameDetails::default());
    };
    let strs =
        |k: &str| -> Vec<String> { p.get(k).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_string).take(4).collect() };
    let genres: Vec<String> = p
        .get("genres")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|g| g.get("name").and_then(Value::as_str))
        .map(str::to_string)
        .take(4)
        .collect();
    // "2015.05.18" -> "2015-05-18"
    let release = p.get("releaseDate").and_then(Value::as_str).map(|d| d.replace('.', "-")).unwrap_or_default();
    let (developers, publishers) = (strs("developers"), strs("publishers"));
    let has_data = !developers.is_empty() || !release.is_empty();
    Some(GameDetails {
        has_data,
        developers,
        publishers,
        genres,
        release_date: release,
        source: if has_data { "gog".into() } else { String::new() },
        ..Default::default()
    })
}

/// The game's own store catalogue for a library id (`epic:` / `gog:`), cached a week; anything else, or a failure, is None.
pub(crate) fn store_catalog(dir: &Path, http: Option<&dyn Http>, id: &str, title: &str, lang: Lang) -> Option<GameDetails> {
    let store = id.split(':').next().unwrap_or("");
    if !matches!(store, "epic" | "gog") {
        return None;
    }
    let path = dir.join(cache_key(&format!("{store}cat-{}", lang.code()), title));
    let from = |v: Value| serde_json::from_value::<GameDetails>(v).ok();
    if let Some(v) = read_cache(&path, CATALOG_TTL, false) {
        return from(v);
    }
    let fresh = match store {
        "epic" => epic_details(http?, title, lang),
        _ => gog_details(http?, title),
    };
    match fresh {
        Some(d) => {
            if let Ok(v) = serde_json::to_value(&d) {
                write_cache(&path, &v);
            }
            Some(d)
        }
        None => read_cache(&path, CATALOG_TTL, true).and_then(from),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_shop::net::FakeHttp;

    #[test]
    fn edition_names_and_trademark_signs_do_not_count() {
        assert_eq!(base_title("STAR WARS™ Battlefront™ II: Celebration Edition").as_deref(), Some("STAR WARS Battlefront II"));
        assert_eq!(
            title_variants("STAR WARS™ Battlefront™ II: Celebration Edition"),
            ["STAR WARS Battlefront II: Celebration Edition", "STAR WARS Battlefront II"]
        );
        assert_eq!(base_title("Batman™: Arkham Knight Game of the Year Edition").as_deref(), Some("Batman: Arkham Knight"));
        assert_eq!(base_title("The Witcher 3: Wild Hunt - Complete Edition").as_deref(), Some("The Witcher 3: Wild Hunt"));
        assert_eq!(base_title("Borderlands 3 Ultimate Edition").as_deref(), Some("Borderlands 3"));
        assert_eq!(base_title("Fallout: New Vegas GOTY").as_deref(), Some("Fallout: New Vegas"));
        assert_eq!(base_title("Death Stranding Director's Cut").as_deref(), None, "a cut that is not an edition stays");
        // nothing to cut, or nothing would remain
        assert_eq!(base_title("Assassin's Creed® Odyssey"), None);
        assert_eq!(base_title("Hollow Knight"), None);
        assert_eq!(base_title("Edition"), None);
        assert_eq!(title_variants("Tom Clancy's Rainbow Six® Siege"), ["Tom Clancy's Rainbow Six Siege"]);
        assert!(same_game("STAR WARS™ Battlefront™ II", "STAR WARS™ Battlefront™ II: Celebration Edition"));
        assert!(same_game("Mass Effect™ Legendary Edition", "Mass Effect Legendary Edition"));
        assert!(!same_game("STAR WARS™ Battlefront™", "STAR WARS™ Battlefront™ II: Celebration Edition"), "the sequel is another game");
        assert!(!same_game("Battlefield™ 2042", "Battlefield™ 1"));
    }

    #[test]
    fn steam_search_finds_the_base_game_of_an_edition() {
        let http = FakeHttp::new()
            .with_contains("term=STAR%20WARS%20Battlefront%20II%3A%20Celebration%20Edition", r#"{"total":0,"items":[]}"#)
            .with_contains(
                "term=STAR%20WARS%20Battlefront%20II",
                r#"{"total":2,"items":[{"type":"app","id":1237950,"name":"STAR WARS™ Battlefront™ II"},{"type":"app","id":1237980,"name":"STAR WARS™ Battlefront™"}]}"#,
            );
        assert_eq!(search_steam(&http, "STAR WARS™ Battlefront™ II: Celebration Edition"), Ok(Some(1237950)));
        // trademark signs and case only
        let http = FakeHttp::new().with_contains("storesearch", r#"{"items":[{"type":"app","id":359550,"name":"Tom Clancy's Rainbow Six® Siege"}]}"#);
        assert_eq!(search_steam(&http, "Tom Clancy's Rainbow Six Siege"), Ok(Some(359550)));
        // another game with a similar name is no hit; an error page is no answer
        let http = FakeHttp::new().with_contains("storesearch", r#"{"items":[{"type":"app","id":1,"name":"Battlefield™ 1"}]}"#);
        assert_eq!(search_steam(&http, "Battlefield™ 2042"), Ok(None));
        assert_eq!(search_steam(&FakeHttp::new().with_contains("storesearch", "<html>busy</html>"), "Anything"), Err(()));
        assert_eq!(search_steam(&FakeHttp::new(), "Anything"), Err(()));
    }

    #[test]
    fn steam_search_is_cached_and_offline_keeps_quiet() {
        let dir = std::env::temp_dir().join(format!("hex-lookup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let http = FakeHttp::new().with_contains("storesearch", r#"{"items":[{"type":"app","id":1237950,"name":"STAR WARS™ Battlefront™ II"}]}"#);
        assert_eq!(steam_appid(&dir, Some(&http), "STAR WARS™ Battlefront™ II: Celebration Edition"), Some(1237950));
        let calls = http.count();
        assert_eq!(steam_appid(&dir, Some(&http), "STAR WARS™ Battlefront™ II: Celebration Edition"), Some(1237950));
        assert_eq!(http.count(), calls, "second time from the cache");
        assert_eq!(steam_appid(&dir, None, "STAR WARS Battlefront II: Celebration Edition"), Some(1237950), "the cache key ignores the signs");
        assert_eq!(steam_appid(&dir, Some(&FakeHttp::new()), "Unknown Game"), None, "offline: nothing, quietly");
        assert!(!dir.join(cache_key("steamsearch", "Unknown Game")).exists(), "a failure is not cached");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn store_catalogues() {
        let epic = FakeHttp::new().with_contains(
            "store.epicgames.com/graphql",
            r#"{"data":{"Catalog":{"searchStore":{"elements":[
              {"title":"STAR WARS™ Battlefront™ II: Celebration Edition","description":"Be the hero in the ultimate STAR WARS battle fantasy.","seller":{"name":"Electronic Arts"},
               "keyImages":[{"type":"OfferImageWide","url":"https://cdn1.epicgames.com/x.jpg"},{"type":"Thumbnail","url":"https://evil.example/y.jpg"}]}]}}}}"#,
        );
        let d = epic_details(&epic, "STAR WARS™ Battlefront™ II: Celebration Edition", Lang::En).unwrap();
        assert!(d.has_data);
        assert_eq!(d.source, "epic");
        assert_eq!(d.publishers, ["Electronic Arts"]);
        assert_eq!(d.screenshots.len(), 1, "pictures from Epic's own CDN only");
        assert!(
            !epic_details(&FakeHttp::new().with_contains("graphql", r#"{"data":{"Catalog":{"searchStore":{"elements":[]}}}}"#), "X", Lang::Ru)
                .unwrap()
                .has_data
        );
        assert!(epic_details(&FakeHttp::new().with_contains("graphql", "<html>Just a moment</html>"), "X", Lang::Ru).is_none(), "bot check: no answer");

        let gog = FakeHttp::new().with_contains(
            "catalog.gog.com",
            r#"{"products":[{"title":"The Witcher® 3: Wild Hunt - Game of the Year Edition","developers":["CD PROJEKT RED"],"publishers":["CD PROJEKT RED"],"releaseDate":"2015.05.18","genres":[{"name":"Role-playing"}]}]}"#,
        );
        let d = gog_details(&gog, "The Witcher 3: Wild Hunt").unwrap();
        assert!(d.has_data);
        assert_eq!(
            (d.developers[0].as_str(), d.release_date.as_str(), d.genres[0].as_str(), d.source.as_str()),
            ("CD PROJEKT RED", "2015-05-18", "Role-playing", "gog")
        );
        assert!(store_catalog(Path::new("."), Some(&gog), "ea:Origin.OFR.1", "X", Lang::Ru).is_none(), "EA has no public catalogue here");
    }
}
