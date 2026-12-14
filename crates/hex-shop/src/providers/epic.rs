//! Epic free games (`freeGamesPromotions`). Epic encodes "100 % off" as `discountPercentage: 0`.

use super::{Ctx, FreeProvider};
use crate::cache::{Cached, TTL_FREE};
use crate::types::{FreeGame, FreeState, Ownership};
use serde_json::Value;

pub struct EpicFree;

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
    // days from civil (Howard Hinnant)
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some(days * 86400 + h * 3600 + mi * 60 + se)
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
    match slug {
        Some(s) => format!("https://store.epicgames.com/{lang}/p/{s}"),
        None => String::new(),
    }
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
        }
    }
    out.sort_by_key(|g| (g.state == FreeState::Upcoming, g.starts_at.unwrap_or(0), g.ends_at.unwrap_or(i64::MAX)));
    out
}

/// Re-evaluate cached entries against the clock: finished offers go, an upcoming one that has started is free now.
fn rederive(list: Vec<FreeGame>, now: i64) -> Vec<FreeGame> {
    let mut out: Vec<FreeGame> = list
        .into_iter()
        .filter(|g| g.ends_at.is_none_or(|e| e > now))
        .map(|mut g| {
            if g.state == FreeState::Upcoming && g.starts_at.is_none_or(|s| s <= now) {
                g.state = FreeState::Now;
            }
            g
        })
        .collect();
    out.sort_by_key(|g| (g.state == FreeState::Upcoming, g.starts_at.unwrap_or(0), g.ends_at.unwrap_or(i64::MAX)));
    out
}

/// Cached 1 h per country; the state (now / upcoming) is re-derived from the stored windows on every read.
pub fn free_cached(ctx: &Ctx, country: &str, lang: &str, network: bool) -> Cached<Vec<FreeGame>> {
    let mut c = free_cached_raw(ctx, country, lang, network);
    c.value = c.value.map(|v| rederive(v, ctx.now));
    c
}

fn free_cached_raw(ctx: &Ctx, country: &str, lang: &str, network: bool) -> Cached<Vec<FreeGame>> {
    let key = format!("free-{}", country.to_ascii_uppercase());
    let c: Cached<Vec<FreeGame>> = ctx.cache.get(&key, TTL_FREE, ctx.now);
    if !network || (c.value.is_some() && !c.stale) {
        return c;
    }
    match ctx.http.get(&url(&country.to_ascii_uppercase(), lang)) {
        Ok(b) if serde_json::from_slice::<Value>(&b).ok().is_some_and(|v| v.pointer("/data/Catalog/searchStore/elements").is_some()) => {
            let g = parse_free(&b, lang, ctx.now);
            ctx.cache.put(&key, &g, ctx.now);
            Cached { value: Some(g), fetched_at: ctx.now, stale: false }
        }
        _ => c,
    }
}

impl FreeProvider for EpicFree {
    fn free_games(&self, ctx: &Ctx, country: &str, lang: &str) -> Vec<FreeGame> {
        free_cached(ctx, country, lang, true).value.unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}

// ---- catalogue (unofficial graphql `searchStore`; may stop working or sit behind a bot check: then it is simply empty) ----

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

const SEARCH_QUERY: &str = "query($c:String,$l:String){Catalog{searchStore(count:14,country:$c,locale:$l,sortBy:\"currentPrice\",sortDir:\"DESC\",category:\"games/edition/base\",onSale:true){elements{title urlSlug productSlug offerMappings{pageSlug pageType} keyImages{type url} price(country:$c){totalPrice{discountPrice originalPrice currencyCode currencyInfo{decimals}}}}}}}";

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
                .filter(|u| u.starts_with("https://cdn1.epicgames.com/") || u.starts_with("https://cdn2.unrealengine.com/"))
                .map(str::to_string);
            (fin > 0).then_some(EpicProduct { slug, title, image, currency, base_minor: base, final_minor: fin })
        })
        .collect()
}

/// Discounted base games of the Epic store. Cached 6 h; any failure keeps the cache (or nothing).
pub fn catalog(ctx: &Ctx, country: &str, lang: &str, network: bool) -> Cached<Vec<EpicProduct>> {
    let key = format!("epic-catalog/{}", country.to_ascii_uppercase());
    let c: Cached<Vec<EpicProduct>> = ctx.cache.get(&key, crate::cache::TTL_PRICE, ctx.now);
    if !network || (c.value.is_some() && !c.stale) {
        return c;
    }
    let vars = format!("{{\"c\":\"{}\",\"l\":\"{}\"}}", country.to_ascii_uppercase(), lang);
    let url = format!("https://store.epicgames.com/graphql?query={}&variables={}", crate::net::enc(SEARCH_QUERY), crate::net::enc(&vars));
    match ctx.http.get(&url) {
        Ok(b) if serde_json::from_slice::<Value>(&b).ok().is_some_and(|v| v.pointer("/data/Catalog/searchStore/elements").is_some()) => {
            let p = parse_catalog(&b);
            ctx.cache.put(&key, &p, ctx.now);
            Cached { value: Some(p), fetched_at: ctx.now, stale: false }
        }
        _ => c,
    }
}

#[cfg(test)]
mod catalog_tests {
    use super::*;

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
}

// ---- price of one game (same unofficial graphql, searched by title; fails quietly to "no data") ----------------------------

const FIND_QUERY: &str = "query($k:String,$c:String,$l:String){Catalog{searchStore(keywords:$k,count:8,country:$c,locale:$l,category:\"games/edition/base\"){elements{title urlSlug productSlug offerMappings{pageSlug pageType} keyImages{type url} price(country:$c){totalPrice{discountPrice originalPrice currencyCode currencyInfo{decimals}}}}}}}";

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
    let cc = country.to_ascii_uppercase();
    let term = title.trim();
    let key = format!("epic-find/{cc}/{}", crate::cache::hash_key(&term.to_lowercase()));
    let c: Cached<Vec<EpicProduct>> = ctx.cache.get(&key, crate::cache::TTL_PRICE, ctx.now);
    if !network || (c.value.is_some() && !c.stale) {
        return c;
    }
    let vars = serde_json::json!({ "k": term, "c": cc, "l": lang }).to_string();
    let url = format!("https://store.epicgames.com/graphql?query={}&variables={}", crate::net::enc(FIND_QUERY), crate::net::enc(&vars));
    match ctx.http.get(&url) {
        Ok(b) if serde_json::from_slice::<Value>(&b).ok().is_some_and(|v| v.pointer("/data/Catalog/searchStore/elements").is_some()) => {
            let p = parse_catalog(&b);
            ctx.cache.put(&key, &p, ctx.now);
            Cached { value: Some(p), fetched_at: ctx.now, stale: false }
        }
        _ => c,
    }
}

/// The Epic offer for the game page: the store's price in the country Epic is asked for (`country`). It is buyable only when that
/// is the user's own country (Russia and Belarus are asked as Kazakhstan: shown, never "best").
pub fn quote(ctx: &Ctx, title: &str, region: &str, country: &str, lang: &str) -> Option<crate::types::Offer> {
    use crate::money::Money;
    use crate::types::{Offer, OfferKind, Provider};
    if title.trim().chars().count() < 2 {
        return None;
    }
    let c = find(ctx, title, country, lang, true);
    let p = c.value.as_ref().and_then(|v| pick(v, title))?;
    let initial = (p.base_minor > p.final_minor).then(|| Money::new(p.base_minor, &p.currency));
    let discount = if p.base_minor > p.final_minor { (100.0 - p.final_minor as f64 * 100.0 / p.base_minor as f64).round() as u32 } else { 0 };
    let own = crate::offers::country(region).eq_ignore_ascii_case(country);
    Some(Offer {
        provider: Provider::Epic,
        kind: OfferKind::Official,
        title: p.title.clone(),
        url: format!("https://store.epicgames.com/{lang}/p/{}", p.slug),
        price: crate::offers::make_price(Money::new(p.final_minor, &p.currency), initial, discount, ctx.rates, c.fetched_at, c.stale),
        buyable: own,
        regions: if own { vec![region.to_ascii_uppercase()] } else { vec![country.to_ascii_uppercase()] },
        seller: None,
    })
}

#[cfg(test)]
mod find_tests {
    use super::*;
    use crate::cache::temp_cache;
    use crate::net::FakeHttp;
    use crate::types::ShopSettings;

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
}
