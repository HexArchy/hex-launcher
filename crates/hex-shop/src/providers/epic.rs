//! Epic free games (`freeGamesPromotions`). Epic encodes "100 % off" as `discountPercentage: 0`.

use super::{cached_fetch, get_json_with, Ctx};
use crate::cache::{hash_key, Cached, TTL_FREE, TTL_PRICE};
use crate::extras::days_from_civil;
use crate::money::Money;
use crate::net::enc;
use crate::offers::{country as country_code, discount_percent, make_price};
use crate::types::{FreeGame, FreeState, Offer, OfferKind, Ownership, Provider};
use serde_json::Value;

const ELEMENTS: &str = "/data/Catalog/searchStore/elements";

fn url(country: &str, lang: &str) -> String {
    format!("https://store-site-backend-static.ak.epicgames.com/freeGamesPromotions?locale={lang}&country={country}")
}

/// `2026-12-18T16:00:00.000Z` -> unix seconds (UTC).
pub fn parse_iso(s: &str) -> Option<i64> {
    let (d, t) = s.split_once('T')?;
    let mut dp = d.split('-');
    let (y, m, day): (i64, i64, i64) = (dp.next()?.parse().ok()?, dp.next()?.parse().ok()?, dp.next()?.parse().ok()?);
    let t = t.trim_end_matches('Z');
    let t = t.split(['.', '+']).next()?;
    let mut tp = t.split(':');
    let (h, mi, se): (i64, i64, i64) = (tp.next()?.parse().ok()?, tp.next()?.parse().ok()?, tp.next().unwrap_or("0").parse().ok()?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&day) {
        return None;
    }
    Some(days_from_civil(y, m, day) * 86400 + h * 3600 + mi * 60 + se)
}

fn image_ok(u: &str) -> bool {
    u.starts_with("https://cdn1.epicgames.com/") || u.starts_with("https://cdn2.unrealengine.com/")
}

fn pick_image(e: &Value) -> Option<String> {
    let imgs = e.get("keyImages")?.as_array()?;
    for want in ["OfferImageWide", "Thumbnail", "OfferImageTall"] {
        if let Some(u) = imgs.iter().find(|i| i.get("type").and_then(Value::as_str) == Some(want)).and_then(|i| i.get("url")?.as_str()) {
            if image_ok(u) {
                return Some(u.to_string());
            }
        }
    }
    None
}

fn page_url(e: &Value, lang: &str) -> String {
    let slug = e
        .pointer("/offerMappings/0/pageSlug")
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| e.get("productSlug").and_then(Value::as_str).map(|s| s.trim_end_matches("/home").to_string()))
        .filter(|s| !s.is_empty() && s != "[]" && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '/')));
    slug.map_or_else(String::new, |s| format!("https://store.epicgames.com/{lang}/p/{s}"))
}

/// Offers inside `promotions.<field>[].promotionalOffers[]` that are free (percentage to pay == 0).
fn free_windows(e: &Value, field: &str) -> Vec<(Option<i64>, Option<i64>)> {
    let mut out = vec![];
    let Some(groups) = e.pointer(&format!("/promotions/{field}")).and_then(Value::as_array) else { return out };
    for g in groups {
        for o in g.get("promotionalOffers").and_then(Value::as_array).into_iter().flatten() {
            if o.pointer("/discountSetting/discountPercentage").and_then(Value::as_i64) == Some(0) {
                let s = o.get("startDate").and_then(Value::as_str).and_then(parse_iso);
                let en = o.get("endDate").and_then(Value::as_str).and_then(parse_iso);
                out.push((s, en));
            }
        }
    }
    out
}

/// A game Epic has not named although its giveaway began. It keeps its place for a day: Epic is asked again meanwhile (`overdue`).
fn waits(g: &FreeGame, now: i64) -> bool {
    g.mystery && g.starts_at.is_some_and(|s| (s..s + 86400).contains(&now)) && g.ends_at.is_none_or(|e| e > now)
}

/// What is free first, then what has begun without a name, then what is announced.
fn in_order(out: &mut [FreeGame], now: i64) {
    out.sort_by_key(|g| (g.state == FreeState::Upcoming, !waits(g, now), g.starts_at.unwrap_or(0), g.ends_at.unwrap_or(i64::MAX)));
}

pub fn parse_free(bytes: &[u8], lang: &str, now: i64) -> Vec<FreeGame> {
    let Ok(v) = serde_json::from_slice::<Value>(bytes) else { return vec![] };
    let Some(els) = v.pointer("/data/Catalog/searchStore/elements").and_then(Value::as_array) else { return vec![] };
    let mut out = Vec::new();
    for e in els {
        let (Some(title), Some(id)) = (e.get("title").and_then(Value::as_str), e.get("id").and_then(Value::as_str)) else { continue };
        let mystery = e.get("offerType").and_then(Value::as_str) == Some("OTHERS") && title.to_lowercase().contains("mystery");
        let discount_price = e.pointer("/price/totalPrice/discountPrice").and_then(Value::as_i64);
        let base = |state, starts_at, ends_at| FreeGame {
            key: format!("epic:{id}"),
            title: title.to_string(),
            image: pick_image(e),
            starts_at,
            ends_at,
            state,
            url: if mystery { String::new() } else { page_url(e, lang) },
            store: "epic".into(),
            ownership: Ownership::default(),
            mystery,
            in_wishlist: false,
        };
        // free now: a current offer paying 0 % AND the current price really is 0 (ordinary sales also sit in promotionalOffers)
        let now_win = free_windows(e, "promotionalOffers")
            .into_iter()
            .find(|(s, en)| !mystery && discount_price.is_none_or(|p| p == 0) && s.is_none_or(|s| s <= now) && en.is_none_or(|en| en > now));
        if let Some((s, en)) = now_win {
            out.push(base(FreeState::Now, s, en));
            continue;
        }
        if let Some((s, en)) =
            free_windows(e, "upcomingPromotionalOffers").into_iter().filter(|(s, _)| s.is_none_or(|s| s > now)).min_by_key(|(s, _)| s.unwrap_or(i64::MAX))
        {
            out.push(base(FreeState::Upcoming, s, en));
        } else if mystery {
            let begun = ["promotionalOffers", "upcomingPromotionalOffers"].into_iter().flat_map(|f| free_windows(e, f));
            out.extend(begun.map(|(s, en)| base(FreeState::Upcoming, s, en)).find(|g| waits(g, now)));
        }
    }
    in_order(&mut out, now);
    out
}

/// Re-evaluate cached entries against the clock: finished offers go, an upcoming one that has started is free now, unless nobody knows
/// yet which game it is.
fn rederive(list: Vec<FreeGame>, now: i64) -> Vec<FreeGame> {
    let mut out: Vec<FreeGame> = list
        .into_iter()
        .filter(|g| g.ends_at.is_none_or(|e| e > now) && (!g.mystery || g.starts_at.is_none_or(|s| s > now) || waits(g, now)))
        .map(|mut g| {
            if g.state == FreeState::Upcoming && !g.mystery && g.starts_at.is_none_or(|s| s <= now) {
                g.state = FreeState::Now;
            }
            g
        })
        .collect();
    in_order(&mut out, now);
    out
}

/// The moments a giveaway begins or ends, in the order of the list.
fn edges(list: &[FreeGame]) -> impl Iterator<Item = i64> + '_ {
    list.iter().flat_map(|g| [g.starts_at, g.ends_at]).flatten()
}

/// The latest moment the stored list has no answer to: a giveaway began or ended after it was fetched, or one began without a name.
pub fn overdue(c: &Cached<Vec<FreeGame>>, now: i64) -> Option<i64> {
    let list = c.value.as_deref().unwrap_or_default();
    let unnamed = list.iter().filter(|g| waits(g, now)).filter_map(|g| g.starts_at);
    edges(list).filter(|t| *t > c.fetched_at && *t <= now).chain(unnamed).max()
}

/// The next moment a giveaway of the stored list begins or ends.
pub fn next_edge(c: &Cached<Vec<FreeGame>>, now: i64) -> Option<i64> {
    edges(c.value.as_deref().unwrap_or_default()).filter(|t| *t > now).min()
}

fn free_key(country: &str) -> String {
    format!("free-{country}")
}

/// The list as it is stored, whatever the clock says now.
pub fn free_stored(ctx: &Ctx, country: &str) -> Cached<Vec<FreeGame>> {
    ctx.cache.get(&free_key(&country.to_ascii_uppercase()), TTL_FREE, ctx.now)
}

/// Cached 1 h per country, but never across the beginning or the end of a giveaway; the state (now / upcoming) is re-derived from the
/// stored windows on every read.
pub fn free_cached(ctx: &Ctx, country: &str, lang: &str, network: bool) -> Cached<Vec<FreeGame>> {
    let country = country.to_ascii_uppercase();
    let ttl = if network && overdue(&free_stored(ctx, &country), ctx.now).is_some() { -1 } else { TTL_FREE };
    let mut c =
        cached_fetch(ctx, &free_key(&country), ttl, network, || get_json_with(ctx, &url(&country, lang), ELEMENTS).map(|b| parse_free(&b, lang, ctx.now)));
    c.value = c.value.map(|v| rederive(v, ctx.now));
    c
}

// The catalogue and price lookups use Epic's unofficial graphql `searchStore`. It may stop working or sit behind a bot check,
// in which case the answers are simply empty.

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EpicProduct {
    pub slug: String,
    pub title: String,
    pub image: Option<String>,
    pub currency: String,
    pub base_minor: i64,
    pub final_minor: i64,
}

const SEARCH_QUERY: &str = "query($c:String!,$l:String){Catalog{searchStore(count:14,country:$c,locale:$l,sortBy:\"currentPrice\",sortDir:\"DESC\",category:\"games/edition/base\",onSale:true){elements{title urlSlug productSlug offerMappings{pageSlug pageType} keyImages{type url} price(country:$c){totalPrice{discountPrice originalPrice currencyCode currencyInfo{decimals}}}}}}}";

/// Slugs may only contain `[a-z0-9-/]`, which also keeps them safe in links.
fn clean_slug(s: &str) -> Option<String> {
    let s = s.trim().trim_matches('/');
    (!s.is_empty() && s.len() <= 120 && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_'))).then(|| s.to_string())
}

pub fn parse_catalog(bytes: &[u8]) -> Vec<EpicProduct> {
    let Ok(v) = serde_json::from_slice::<Value>(bytes) else { return vec![] };
    let Some(list) = v.pointer("/data/Catalog/searchStore/elements").and_then(Value::as_array) else { return vec![] };
    list.iter()
        .filter_map(|e| {
            let title = e.get("title")?.as_str()?.trim().to_string();
            let slug = e
                .get("offerMappings")
                .and_then(Value::as_array)
                .and_then(|m| m.iter().find(|x| x.get("pageType").and_then(Value::as_str) == Some("productHome")))
                .and_then(|m| m.get("pageSlug"))
                .and_then(Value::as_str)
                .or_else(|| e.get("productSlug").and_then(Value::as_str).filter(|s| !s.is_empty()))
                .or_else(|| e.get("urlSlug").and_then(Value::as_str))
                .and_then(|s| clean_slug(s.split('/').next().unwrap_or(s)))?;
            let tp = e.pointer("/price/totalPrice")?;
            let dec = tp.pointer("/currencyInfo/decimals").and_then(Value::as_i64).unwrap_or(2);
            let scale = |n: i64| if dec == 2 { n } else { (n as f64 * 100.0 / 10f64.powi(dec as i32)).round() as i64 };
            let fin = scale(tp.get("discountPrice")?.as_i64()?);
            let base = scale(tp.get("originalPrice").and_then(Value::as_i64).unwrap_or(0)).max(fin);
            let currency = tp.get("currencyCode")?.as_str()?.to_ascii_uppercase();
            let image = e
                .get("keyImages")
                .and_then(Value::as_array)
                .and_then(|a| {
                    ["OfferImageWide", "DieselStoreFrontWide", "Thumbnail", "OfferImageTall"]
                        .iter()
                        .find_map(|t| a.iter().find(|i| i.get("type").and_then(Value::as_str) == Some(t)))
                })
                .and_then(|i| i.get("url"))
                .and_then(Value::as_str)
                .filter(|u| image_ok(u))
                .map(str::to_string);
            (fin > 0).then_some(EpicProduct { slug, title, image, currency, base_minor: base, final_minor: fin })
        })
        .collect()
}

/// Discounted base games of the Epic store. Cached 6 h; any failure keeps the cache (or nothing).
pub fn catalog(ctx: &Ctx, country: &str, lang: &str, network: bool) -> Cached<Vec<EpicProduct>> {
    let country = country.to_ascii_uppercase();
    let vars = serde_json::json!({ "c": country, "l": lang });
    cached_fetch(ctx, &format!("epic-catalog/{country}"), TTL_PRICE, network, || {
        get_json_with(ctx, &graphql_url(SEARCH_QUERY, &vars), ELEMENTS).map(|b| parse_catalog(&b))
    })
}

fn graphql_url(query: &str, vars: &serde_json::Value) -> String {
    format!("https://store.epicgames.com/graphql?query={}&variables={}", enc(query), enc(&vars.to_string()))
}

const FIND_QUERY: &str = "query($k:String,$c:String!,$l:String){Catalog{searchStore(keywords:$k,count:8,country:$c,locale:$l,category:\"games/edition/base\"){elements{title urlSlug productSlug offerMappings{pageSlug pageType} keyImages{type url} price(country:$c){totalPrice{discountPrice originalPrice currencyCode currencyInfo{decimals}}}}}}}";

/// Search accepts only a product whose normalised title equals the wanted one (like GOG): editions, DLC and sequels never match.
pub fn pick<'a>(products: &'a [EpicProduct], title: &str) -> Option<&'a EpicProduct> {
    let want = hex_store::normalize_title(title);
    if want.is_empty() {
        return None;
    }
    products.iter().find(|p| hex_store::normalize_title(&p.title) == want)
}

/// Epic store search for a title in a country. Cached 6 h per country and title (an empty answer too); a failure keeps the cache.
pub fn find(ctx: &Ctx, title: &str, country: &str, lang: &str, network: bool) -> Cached<Vec<EpicProduct>> {
    let country = country.to_ascii_uppercase();
    let term = title.trim();
    let key = format!("epic-find/{country}/{}", hash_key(&term.to_lowercase()));
    let vars = serde_json::json!({ "k": term, "c": country, "l": lang });
    cached_fetch(ctx, &key, TTL_PRICE, network, || get_json_with(ctx, &graphql_url(FIND_QUERY, &vars), ELEMENTS).map(|b| parse_catalog(&b)))
}

/// The Epic offer for the game page: the store's price in the country Epic is asked for (`country`). It is buyable only when that
/// is the user's own country (Russia and Belarus are asked as Kazakhstan: shown, never "best").
pub fn quote(ctx: &Ctx, title: &str, region: &str, country: &str, lang: &str) -> Option<Offer> {
    if title.trim().chars().count() < 2 {
        return None;
    }
    let c = find(ctx, title, country, lang, true);
    let p = c.value.as_ref().and_then(|v| pick(v, title))?;
    let initial = (p.base_minor > p.final_minor).then(|| Money::new(p.base_minor, &p.currency));
    let discount = discount_percent(p.base_minor, p.final_minor);
    let own = country_code(region).eq_ignore_ascii_case(country);
    Some(Offer {
        provider: Provider::Epic,
        kind: OfferKind::Official,
        title: p.title.clone(),
        url: format!("https://store.epicgames.com/{lang}/p/{}", p.slug),
        price: make_price(Money::new(p.final_minor, &p.currency), initial, discount, ctx.rates, c.fetched_at, c.stale),
        buyable: own,
        regions: if own { vec![region.to_ascii_uppercase()] } else { vec![country.to_ascii_uppercase()] },
        seller: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cache::temp_cache;
    use crate::net::FakeHttp;
    use crate::types::ShopSettings;

    #[test]
    fn cached_state_follows_the_clock() {
        let g = |state, s, e| FreeGame {
            key: "epic:x".into(),
            title: "x".into(),
            image: None,
            starts_at: s,
            ends_at: e,
            state,
            url: String::new(),
            store: "epic".into(),
            ownership: Ownership::default(),
            mystery: false,
            in_wishlist: false,
        };
        let v = vec![g(FreeState::Now, Some(0), Some(100)), g(FreeState::Upcoming, Some(150), Some(300))];
        assert_eq!(rederive(v.clone(), 50).len(), 2);
        let at = rederive(v.clone(), 120);
        assert_eq!(at.len(), 1);
        assert_eq!(at[0].state, FreeState::Upcoming);
        let at = rederive(v.clone(), 200);
        assert_eq!((at.len(), at[0].state), (1, FreeState::Now));
        assert!(rederive(v, 300).is_empty());
    }

    fn giveaway(title: &str, start: &str, end: &str) -> String {
        let (kind, field, other) = if title.starts_with("Mystery") {
            ("OTHERS", "upcomingPromotionalOffers", "promotionalOffers")
        } else {
            ("BASE_GAME", "promotionalOffers", "upcomingPromotionalOffers")
        };
        format!(
            r#"{{"title":"{title}","id":"{}","offerType":"{kind}","price":{{"totalPrice":{{"discountPrice":0}}}},"promotions":{{"{other}":[],"{field}":[{{"promotionalOffers":[{{"startDate":"{start}","endDate":"{end}","discountSetting":{{"discountPercentage":0}}}}]}}]}}}}"#,
            title.to_lowercase().replace(' ', "-")
        )
    }
    fn answer(games: &[String]) -> Vec<u8> {
        format!(r#"{{"data":{{"Catalog":{{"searchStore":{{"elements":[{}]}}}}}}}}"#, games.join(",")).into_bytes()
    }

    #[test]
    fn epic_is_asked_again_when_a_giveaway_begins_and_a_nameless_one_is_no_free_game() {
        let at = |t: &str| parse_iso(&format!("2026-12-20T{t}:00Z")).unwrap();
        let today = giveaway("Game Of Today", "2026-12-19T16:00:00Z", "2026-12-20T16:00:00Z");
        let mystery = giveaway("Mystery Game 5", "2026-12-20T16:00:00Z", "2026-12-21T16:00:00Z");
        let later = giveaway("Mystery Game 6", "2026-12-21T16:00:00Z", "2026-12-22T16:00:00Z");
        let http = FakeHttp::new().with(&url("KZ", "ru"), answer(&[later.clone(), mystery.clone(), today]));
        let cache = temp_cache("epic-edge");
        let s = ShopSettings::default();
        let ctx = |now| Ctx { http: &http, cache: &cache, now, rates: None, settings: &s };
        let read = |now, net| {
            let c = free_cached(&ctx(now), "KZ", "ru", net);
            c.value.unwrap().into_iter().map(|g| (g.title, g.state)).collect::<Vec<_>>()
        };
        use FreeState::{Now, Upcoming};
        let (m5, m6) = (("Mystery Game 5".to_string(), Upcoming), ("Mystery Game 6".to_string(), Upcoming));
        assert_eq!(read(at("15:30"), true), [("Game Of Today".to_string(), Now), m5.clone(), m6.clone()]);
        assert_eq!(next_edge(&free_stored(&ctx(at("15:30")), "KZ"), at("15:30")), Some(at("16:00")));
        read(at("15:45"), true);
        assert_eq!(http.count(), 1, "nothing has begun or ended");
        // without a network the game that ended is gone at once, and the next one is not called free
        assert_eq!(read(at("16:01"), false), [m5.clone(), m6.clone()]);
        assert_eq!(overdue(&free_stored(&ctx(at("16:01")), "KZ"), at("16:01")), Some(at("16:00")));
        // no answer: the same
        let good = http.map.lock().unwrap().remove(&url("KZ", "ru")).unwrap();
        assert_eq!(read(at("16:01"), true), [m5.clone(), m6.clone()]);
        assert_eq!(http.count(), 2);
        // Epic itself is late: still no name
        http.set(&url("KZ", "ru"), good);
        assert_eq!(read(at("16:02"), true), [m5, m6.clone()]);
        assert_eq!(overdue(&free_stored(&ctx(at("16:02")), "KZ"), at("16:03")), Some(at("16:00")));
        let named = giveaway("Named At Last", "2026-12-20T16:00:00Z", "2026-12-21T16:00:00Z");
        http.set(&url("KZ", "ru"), answer(&[named, later]));
        assert_eq!(read(at("16:04"), true), [("Named At Last".to_string(), Now), m6]);
        assert_eq!(http.count(), 4);
        let c = free_stored(&ctx(at("16:05")), "KZ");
        assert_eq!((overdue(&c, at("16:05")), next_edge(&c, at("16:05"))), (None, Some(at("16:00") + 86400)));
        read(at("16:05"), true);
        assert_eq!(http.count(), 4);
        assert_eq!(overdue(&Cached::none(), 5), None);
        let _ = std::fs::remove_dir_all(&cache.root);
    }

    fn fx() -> Vec<u8> {
        std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/epic_free.json")).unwrap()
    }

    #[test]
    fn iso_dates() {
        assert_eq!(parse_iso("1970-01-01T00:00:00.000Z"), Some(0));
        assert_eq!(parse_iso("2026-12-18T16:00:00.000Z"), Some(1797609600));
        assert_eq!(parse_iso("2024-02-29T00:00:01Z"), Some(1709164801));
        assert_eq!(parse_iso("garbage"), None);
    }

    #[test]
    fn free_now_upcoming_and_ordinary_sales() {
        let now = parse_iso("2026-12-12T12:00:00Z").unwrap();
        let g = parse_free(&fx(), "ru", now);
        let titles: Vec<&str> = g.iter().map(|x| x.title.as_str()).collect();
        assert_eq!(titles, vec!["Free Now Game", "Soon Free Game", "Mystery Game 2"], "20% sale and no-promotion items are not free");
        let f = &g[0];
        assert_eq!(f.state, FreeState::Now);
        assert_eq!(f.key, "epic:aaa111");
        assert_eq!(f.ends_at, parse_iso("2026-12-18T16:00:00.000Z"));
        assert_eq!(f.url, "https://store.epicgames.com/ru/p/free-now-game-1234", "pageSlug wins");
        assert_eq!(f.image.as_deref(), Some("https://cdn1.epicgames.com/wide.jpg"));
        let s = &g[1];
        assert_eq!(s.state, FreeState::Upcoming);
        assert_eq!(s.url, "https://store.epicgames.com/ru/p/soon-free-game");
        assert_eq!(s.starts_at, parse_iso("2026-12-18T16:00:00.000Z"));
        let m = &g[2];
        assert!(m.mystery && m.url.is_empty() && m.state == FreeState::Upcoming);
    }

    #[test]
    fn expired_window_is_not_free_and_started_upcoming_is_not_upcoming() {
        let late = parse_iso("2026-12-19T00:00:00Z").unwrap();
        let g = parse_free(&fx(), "en", late);
        assert!(g.iter().all(|x| x.title != "Free Now Game"));
        assert!(g.iter().any(|x| x.title == "Mystery Game 2"));
        assert!(parse_free(b"{}", "ru", 0).is_empty());
        assert!(parse_free(b"nope", "ru", 0).is_empty());
    }

    #[test]
    fn cache_ttl_and_broken_answer() {
        use crate::cache::temp_cache;
        use crate::net::FakeHttp;
        let http = FakeHttp::new().with(&url("RU", "ru"), fx());
        let cache = temp_cache("epic");
        let s = crate::types::ShopSettings::default();
        let now = parse_iso("2026-12-12T12:00:00Z").unwrap();
        let ctx = Ctx { http: &http, cache: &cache, now, rates: None, settings: &s };
        assert_eq!(free_cached(&ctx, "RU", "ru", true).value.unwrap().len(), 3);
        assert_eq!(free_cached(&ctx, "RU", "ru", true).value.unwrap().len(), 3);
        assert_eq!(http.count(), 1);
        http.set(&url("RU", "ru"), b"<html>503</html>".to_vec());
        let later = Ctx { now: now + TTL_FREE + 1, ..ctx };
        let c = free_cached(&later, "RU", "ru", true);
        assert!(c.stale && c.value.unwrap().len() == 3, "a broken answer never replaces good data");
        let _ = std::fs::remove_dir_all(&cache.root);
    }

    #[test]
    fn parses_elements_and_ignores_junk() {
        let body = br#"{"data":{"Catalog":{"searchStore":{"elements":[
          {"title":"Game A","offerMappings":[{"pageSlug":"game-a","pageType":"productHome"}],"keyImages":[{"type":"Thumbnail","url":"https://cdn1.epicgames.com/a.jpg"}],
           "price":{"totalPrice":{"discountPrice":79900,"originalPrice":199900,"currencyCode":"RUB","currencyInfo":{"decimals":2}}}},
          {"title":"Free","urlSlug":"free","price":{"totalPrice":{"discountPrice":0,"originalPrice":100,"currencyCode":"RUB"}}},
          {"title":"Bad slug","urlSlug":"../../x","price":{"totalPrice":{"discountPrice":5,"originalPrice":5,"currencyCode":"RUB"}}},
          {"title":"Evil image","urlSlug":"evil","keyImages":[{"type":"Thumbnail","url":"https://evil.example/x.jpg"}],"price":{"totalPrice":{"discountPrice":500,"originalPrice":900,"currencyCode":"USD","currencyInfo":{"decimals":2}}}}
        ]}}}}"#;
        let p = parse_catalog(body);
        assert_eq!(p.len(), 2);
        assert_eq!((p[0].slug.as_str(), p[0].final_minor, p[0].base_minor), ("game-a", 79900, 199900));
        assert_eq!(p[0].image.as_deref(), Some("https://cdn1.epicgames.com/a.jpg"));
        assert_eq!(p[1].slug, "evil");
        assert!(p[1].image.is_none(), "images only from Epic hosts");
        assert!(parse_catalog(b"<html>cloudflare</html>").is_empty());
    }

    const BODY: &[u8] = br#"{"data":{"Catalog":{"searchStore":{"elements":[
      {"title":"Hades II","offerMappings":[{"pageSlug":"hades-ii","pageType":"productHome"}],"price":{"totalPrice":{"discountPrice":2999,"originalPrice":2999,"currencyCode":"USD","currencyInfo":{"decimals":2}}}},
      {"title":"Hades","offerMappings":[{"pageSlug":"hades","pageType":"productHome"}],"price":{"totalPrice":{"discountPrice":1249,"originalPrice":2499,"currencyCode":"USD","currencyInfo":{"decimals":2}}}}
    ]}}}}"#;

    #[test]
    fn title_match_is_exact_and_the_offer_is_parsed() {
        let p = parse_catalog(BODY);
        assert_eq!(pick(&p, "HADES").unwrap().slug, "hades", "the sequel listed first is not the game");
        assert_eq!(pick(&p, "Hades™ II").unwrap().slug, "hades-ii");
        assert!(pick(&p, "Hades Deluxe").is_none() && pick(&p, "™").is_none());

        let http = FakeHttp::new().with_contains("store.epicgames.com/graphql", BODY.to_vec());
        let cache = temp_cache("epic-find");
        let s = ShopSettings { region: "US".into(), ..Default::default() };
        let ctx = Ctx { http: &http, cache: &cache, now: 5, rates: None, settings: &s };
        let o = quote(&ctx, "Hades", "US", "US", "en").unwrap();
        assert_eq!((o.provider, o.kind), (crate::types::Provider::Epic, crate::types::OfferKind::Official));
        assert_eq!((o.price.money.minor, o.price.money.currency.as_str(), o.price.discount_percent), (1249, "USD", 50));
        assert!(o.buyable && o.url == "https://store.epicgames.com/en/p/hades");
        // cached: a second look does not ask again; a game Epic does not sell is no offer
        assert!(quote(&ctx, "Hades", "US", "US", "en").is_some());
        assert_eq!(http.count(), 1);
        assert!(quote(&ctx, "Hollow Knight", "US", "US", "en").is_none());
        // asked as another country (Russia -> Kazakhstan): shown, never buyable
        assert!(!quote(&ctx, "Hades", "RU", "KZ", "ru").unwrap().buyable);
        // a bot check page instead of JSON: no offer, no panic
        let dead = FakeHttp::new().with_contains("store.epicgames.com/graphql", b"<html>Just a moment</html>".to_vec());
        let c2 = temp_cache("epic-find-dead");
        let ctx2 = Ctx { http: &dead, cache: &c2, ..ctx };
        assert!(quote(&ctx2, "Hades", "US", "US", "en").is_none());
        let _ = std::fs::remove_dir_all(&cache.root);
        let _ = std::fs::remove_dir_all(&c2.root);
    }

    /// Epic answers 400 to a query whose country may be missing (`price` wants `String!`): both lists stayed empty for ever.
    #[test]
    fn the_country_is_not_optional() {
        for q in [SEARCH_QUERY, FIND_QUERY] {
            assert!(q.contains("price(country:$c)") && q.contains("$c:String!,"), "{q}");
        }
    }
}
