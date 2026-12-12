//! plati.ru marketplace listings (public search JSON). Fuzzy and not a price API: titles are matched strictly, accounts / rent /
//! wallet top-ups are dropped, untrusted sellers are hidden (settings), and the user buys on the site.

use super::{Ctx, PriceProvider, Query};
use crate::cache::{hash_key, Cached, TTL_PLATI};
use crate::money::Money;
use crate::net::enc;
use crate::offers::{filter_plati, good_share, make_price, regions_cover, Classified, PlatiItem};
use crate::types::{Offer, OfferKind, PlatiBlock, PlatiNote, Provider, Seller};
use serde_json::Value;

pub struct PlatiProvider;

const MAX_OFFERS: usize = 8;

fn unum(v: Option<&Value>) -> u32 {
    v.and_then(|v| v.as_u64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))).unwrap_or(0).min(u32::MAX as u64) as u32
}

fn rub_minor(v: Option<&Value>) -> Option<i64> {
    let f = v.and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().replace(',', ".").parse().ok())))?;
    (f > 0.0).then(|| (f * 100.0).round() as i64)
}

pub fn parse_search(bytes: &[u8]) -> Option<Vec<PlatiItem>> {
    let v: Value = serde_json::from_slice(bytes).ok()?;
    let items = v.get("items")?.as_array()?;
    Some(
        items
            .iter()
            .filter_map(|i| {
                let id = i.get("id")?.as_u64()?;
                let url = i.get("url").and_then(Value::as_str).filter(|u| u.starts_with("https://plati.market/") || u.starts_with("https://plati.io/"));
                Some(PlatiItem {
                    id,
                    name: i.get("name")?.as_str()?.to_string(),
                    name_eng: i.get("name_eng").and_then(Value::as_str).unwrap_or("").to_string(),
                    price_rub_minor: rub_minor(i.get("price_rur"))?,
                    url: url.map(str::to_string).unwrap_or_else(|| format!("https://plati.market/itm/{id}")),
                    description_eng: i.get("description_eng").and_then(Value::as_str).unwrap_or("").to_string(),
                    seller_name: i.get("seller_name").and_then(Value::as_str).unwrap_or("").to_string(),
                    positive: unum(i.get("count_positiveresponses")),
                    negative: unum(i.get("count_negativeresponses")),
                    sold: unum(i.get("numsold")),
                })
            })
            .collect(),
    )
}

/// `plati.market`, then `plati.io` (same JSON) when the first does not answer. Cached 2 h per title.
pub fn search(ctx: &Ctx, title: &str, network: bool) -> Cached<Vec<PlatiItem>> {
    let key = format!("plati/{}", hash_key(&title.trim().to_lowercase()));
    let c: Cached<Vec<PlatiItem>> = ctx.cache.get(&key, TTL_PLATI, ctx.now);
    if !network || (c.value.is_some() && !c.stale) {
        return c;
    }
    for host in ["plati.market", "plati.io"] {
        let url = format!("https://{host}/api/search.ashx?query={}&response=json&pagesize=20", enc(title.trim()));
        if let Some(items) = ctx.http.get(&url).ok().and_then(|b| parse_search(&b)) {
            ctx.cache.put(&key, &items, ctx.now);
            return Cached { value: Some(items), fetched_at: ctx.now, stale: false };
        }
    }
    c
}

/// Seller titles are decorated with colour emoji ("ELDEN RING 🔑 Steam 0%"): pictographs, variation selectors and joiners are
/// dropped for display, the gaps closed.
pub fn strip_pictographs(s: &str) -> String {
    let pict = |c: char| {
        matches!(c as u32, 0x2190..=0x21FF | 0x2300..=0x23FF | 0x2460..=0x24FF | 0x25A0..=0x27BF | 0x2900..=0x297F | 0x2B00..=0x2BFF | 0x3030 | 0x303D | 0x3297 | 0x3299
            | 0xFE00..=0xFE0F | 0x200D | 0x20E3 | 0x1F000..=0x1FAFF | 0xE0020..=0xE007F)
    };
    let kept: String = s.chars().filter(|c| !pict(*c)).collect();
    let t = kept.split_whitespace().collect::<Vec<_>>().join(" ");
    t.trim_matches(|c: char| c == '|' || c == '-' || c == '\u{2022}' || c.is_whitespace()).to_string()
}

fn to_offer(c: &Classified, region: &str, title: &str, fetched_at: i64, stale: bool) -> Offer {
    let buyable = !c.regions.is_empty() && regions_cover(&c.regions, region);
    Offer {
        provider: Provider::Plati,
        kind: c.kind,
        title: if c.item.name.is_empty() { title.to_string() } else { strip_pictographs(&c.item.name) },
        url: c.item.url.clone(),
        price: make_price(Money::rub(c.item.price_rub_minor), None, 0, None, fetched_at, stale),
        buyable,
        regions: c.regions.clone(),
        seller: Some(Seller { name: c.item.seller_name.clone(), good_share: good_share(c.item.positive, c.item.negative), sold: c.item.sold }),
    }
}

/// The plati block of a game page: kept offers (buyable ones first, then by price), count of hidden risky listings, note.
pub fn block(ctx: &Ctx, title: &str, region: &str, network: bool) -> PlatiBlock {
    if title.trim().chars().count() < 2 {
        return PlatiBlock { offers: vec![], hidden_count: 0, note: PlatiNote::NoData };
    }
    let c = search(ctx, title, network);
    let Some(items) = c.value.clone() else {
        return PlatiBlock { offers: vec![], hidden_count: 0, note: if network { PlatiNote::Unavailable } else { PlatiNote::NoData } };
    };
    let (kept, hidden) = filter_plati(items, title, ctx.settings.hide_risky_sellers);
    let mut offers: Vec<Offer> = kept.iter().map(|k| to_offer(k, region, title, c.fetched_at, c.stale)).collect();
    offers.sort_by_key(|o| (!o.buyable, o.price.rub.unwrap_or(i64::MAX)));
    offers.truncate(MAX_OFFERS);
    let note = if offers.is_empty() && hidden == 0 { PlatiNote::NoData } else { PlatiNote::Ok };
    PlatiBlock { offers, hidden_count: hidden, note }
}

impl PriceProvider for PlatiProvider {
    fn id(&self) -> &'static str {
        "plati"
    }
    fn quote(&self, ctx: &Ctx, q: &Query, region: &str) -> Vec<Offer> {
        block(ctx, &q.title, region, true).offers
    }
}

pub fn kind_label(k: OfferKind) -> &'static str {
    match k {
        OfferKind::Key => "key",
        OfferKind::Gift => "gift",
        OfferKind::Official => "official",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cache::temp_cache;
    use crate::net::FakeHttp;
    use crate::types::ShopSettings;

    #[test]
    fn pictographs_are_stripped_from_titles() {
        assert_eq!(strip_pictographs("ELDEN RING \u{1F511} Steam 0% РФ+СНГ"), "ELDEN RING Steam 0% РФ+СНГ");
        assert_eq!(strip_pictographs("\u{2705} Hades \u{2B50}\u{FE0F} Key \u{1F1F7}\u{1F1FA}"), "Hades Key");
        assert_eq!(strip_pictographs("Plain Game™ (RU)"), "Plain Game™ (RU)");
    }

    fn fx() -> Vec<u8> {
        std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/plati_search.json")).unwrap()
    }

    #[test]
    fn parses_numbers_and_strings() {
        let items = parse_search(&fx()).unwrap();
        assert_eq!(items.len(), 10);
        assert_eq!(items[0].price_rub_minor, 315000);
        assert_eq!(items[1].price_rub_minor, 340050, "decimal price");
        assert_eq!(items[8].price_rub_minor, 299900, "price as a string");
        assert_eq!((items[0].positive, items[0].negative, items[0].sold), (228, 2, 1153));
        assert!(parse_search(b"{}").is_none());
        assert!(parse_search(b"<html>").is_none());
    }

    fn url(host: &str) -> String {
        format!("https://{host}/api/search.ashx?query=Elden%20Ring&response=json&pagesize=20")
    }

    #[test]
    fn block_filters_and_marks_buyable() {
        let http = FakeHttp::new().with(&url("plati.market"), fx());
        let cache = temp_cache("plati");
        let s = ShopSettings::default();
        let ctx = Ctx { http: &http, cache: &cache, now: 100, rates: None, settings: &s };
        let b = block(&ctx, "Elden Ring", "RU", true);
        assert_eq!(b.note, PlatiNote::Ok);
        // kept: 1001 key RU+CIS (3150), 1002 gift RU (3400.50), 1003 key TR (2100, not buyable), 1009 global key (2999)
        let ids: Vec<&str> = b.offers.iter().map(|o| o.url.rsplit('/').next().unwrap()).collect();
        assert_eq!(ids, vec!["1009", "1001", "1002", "1003"], "buyable first, then cheapest; not buyable last");
        assert!(b.offers[0].buyable && b.offers[1].buyable && b.offers[2].buyable && !b.offers[3].buyable);
        assert_eq!(b.offers[2].kind, OfferKind::Gift);
        // hidden: 1006 (3 sales), 1007 (62 % positive)
        assert_eq!(b.hidden_count, 2);
        assert!(b.offers.iter().all(|o| o.price.rub.is_some() && !o.price.approx));
        let seller = b.offers[1].seller.as_ref().unwrap();
        assert_eq!((seller.name.as_str(), seller.sold), ("GoodSeller", 1153));
        assert!((seller.good_share - 228.0 / 230.0).abs() < 1e-9);
        // not dropped silently: accounts, DLC, "Elden Ring 2", wallet top-up
        assert!(!ids.contains(&"1004") && !ids.contains(&"1005") && !ids.contains(&"1010") && !ids.contains(&"1008"));
        let _ = std::fs::remove_dir_all(&cache.root);
    }

    #[test]
    fn risky_sellers_can_be_shown() {
        let http = FakeHttp::new().with(&url("plati.market"), fx());
        let cache = temp_cache("plati2");
        let s = ShopSettings { hide_risky_sellers: false, ..Default::default() };
        let ctx = Ctx { http: &http, cache: &cache, now: 100, rates: None, settings: &s };
        let b = block(&ctx, "Elden Ring", "RU", true);
        assert_eq!(b.hidden_count, 0);
        assert_eq!(b.offers.len(), 6);
        let _ = std::fs::remove_dir_all(&cache.root);
    }

    #[test]
    fn falls_back_to_plati_io_then_reports_unavailable() {
        let cache = temp_cache("plati3");
        let s = ShopSettings::default();
        let http = FakeHttp::new().with(&url("plati.io"), fx());
        let ctx = Ctx { http: &http, cache: &cache, now: 100, rates: None, settings: &s };
        assert_eq!(block(&ctx, "Elden Ring", "RU", true).note, PlatiNote::Ok);
        let dead = FakeHttp::new();
        let cache2 = temp_cache("plati4");
        let ctx2 = Ctx { http: &dead, cache: &cache2, ..ctx };
        let b = block(&ctx2, "Elden Ring", "RU", true);
        assert_eq!((b.note, b.offers.len()), (PlatiNote::Unavailable, 0));
        // answered, but nothing usable
        let none = FakeHttp::new().with(&url("plati.market"), br#"{"items":[]}"#.to_vec());
        let cache3 = temp_cache("plati5");
        let ctx3 = Ctx { http: &none, cache: &cache3, ..ctx };
        assert_eq!(block(&ctx3, "Elden Ring", "RU", true).note, PlatiNote::NoData);
        for c in [&cache, &cache2, &cache3] {
            let _ = std::fs::remove_dir_all(&c.root);
        }
    }

    #[test]
    fn region_from_other_user_region() {
        let http = FakeHttp::new().with(&url("plati.market"), fx());
        let cache = temp_cache("plati6");
        let s = ShopSettings { region: "TR".into(), ..Default::default() };
        let ctx = Ctx { http: &http, cache: &cache, now: 100, rates: None, settings: &s };
        let b = block(&ctx, "Elden Ring", "TR", true);
        let buyable: Vec<&str> = b.offers.iter().filter(|o| o.buyable).map(|o| o.url.rsplit('/').next().unwrap()).collect();
        assert_eq!(buyable, vec!["1003", "1009"]);
        let _ = std::fs::remove_dir_all(&cache.root);
    }
}
