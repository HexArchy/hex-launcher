//! GOG catalog prices (public catalog API, fuzzy search: only an exact / prefix title match is accepted).

use super::{Ctx, PriceProvider, Query};
use crate::cache::{hash_key, Cached, TTL_PRICE};
use crate::money::Money;
use crate::net::enc;
use crate::offers::{country, make_price};
use crate::types::{Offer, OfferKind, Provider};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub struct GogProvider;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GogProduct {
    pub slug: String,
    pub title: String,
    pub link: String,
    pub currency: String,
    pub base_minor: i64,
    pub final_minor: i64,
    #[serde(default)]
    pub cover: Option<String>,
}

fn dec_minor(s: &str) -> Option<i64> {
    let f: f64 = s.trim().replace(',', ".").parse().ok()?;
    Some((f * 100.0).round() as i64)
}

pub fn parse_catalog(bytes: &[u8]) -> Vec<GogProduct> {
    let Ok(v) = serde_json::from_slice::<Value>(bytes) else { return vec![] };
    v.get("products")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|p| {
                    let slug = p.get("slug")?.as_str()?.to_string();
                    let fin = p.pointer("/price/finalMoney")?;
                    let currency = fin.get("currency")?.as_str()?.to_ascii_uppercase();
                    let final_minor = dec_minor(fin.get("amount")?.as_str()?)?;
                    let base_minor = p.pointer("/price/baseMoney/amount").and_then(Value::as_str).and_then(dec_minor).unwrap_or(final_minor);
                    let link = p
                        .get("storeLink")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                        .unwrap_or_else(|| format!("https://www.gog.com/game/{slug}"));
                    let cover = p.get("coverHorizontal").and_then(Value::as_str).filter(|u| u.starts_with("https://images.gog-statics.com/")).map(str::to_string);
                    Some(GogProduct { slug, title: p.get("title")?.as_str()?.to_string(), link, currency, base_minor, final_minor, cover })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Search accepts only a product whose normalised title equals the wanted one.
pub fn pick<'a>(products: &'a [GogProduct], title: &str, slug: Option<&str>) -> Option<&'a GogProduct> {
    let want = hex_store::normalize_title(title);
    products.iter().find(|p| slug.is_some_and(|s| s == p.slug) || (!want.is_empty() && hex_store::normalize_title(&p.title) == want))
}

fn safe_link(link: &str, slug: &str) -> String {
    if link.starts_with("https://www.gog.com/") {
        link.to_string()
    } else {
        format!("https://www.gog.com/game/{slug}")
    }
}

pub fn search(ctx: &Ctx, term: &str, region: &str, network: bool) -> Cached<Vec<GogProduct>> {
    // punctuation breaks the catalog's fuzzy query ("Witcher 3: Wild Hunt"): search by the normalised words
    let norm = hex_store::normalize_title(term);
    let term = if norm.is_empty() { term.trim() } else { norm.as_str() };
    let cc = country(region);
    let cur = crate::offers::expected_currency(region).unwrap_or("USD");
    let key = format!("gog/{cc}/{}", hash_key(&term.trim().to_lowercase()));
    let c: Cached<Vec<GogProduct>> = ctx.cache.get(&key, TTL_PRICE, ctx.now);
    if !network || (c.value.is_some() && !c.stale) {
        return c;
    }
    let url = format!(
        "https://catalog.gog.com/v1/catalog?query=like:{}&countryCode={cc}&currencyCode={cur}&productType=in:game&limit=5",
        enc(term)
    );
    match ctx.http.get(&url) {
        Ok(b) if serde_json::from_slice::<Value>(&b).ok().is_some_and(|v| v.get("products").is_some()) => {
            let p = parse_catalog(&b);
            ctx.cache.put(&key, &p, ctx.now);
            Cached { value: Some(p), fetched_at: ctx.now, stale: false }
        }
        _ => c,
    }
}

impl PriceProvider for GogProvider {
    fn id(&self) -> &'static str {
        "gog"
    }
    fn quote(&self, ctx: &Ctx, q: &Query, region: &str) -> Vec<Offer> {
        if q.title.trim().chars().count() < 2 {
            return vec![];
        }
        let c = search(ctx, &q.title, region, true);
        let Some(p) = c.value.as_ref().and_then(|v| pick(v, &q.title, q.gog_slug.as_deref())) else { return vec![] };
        if p.final_minor <= 0 {
            return vec![];
        }
        let initial = (p.base_minor > p.final_minor).then(|| Money::new(p.base_minor, &p.currency));
        let discount = if p.base_minor > p.final_minor { (100.0 - p.final_minor as f64 * 100.0 / p.base_minor as f64).round() as u32 } else { 0 };
        vec![Offer {
            provider: Provider::Gog,
            kind: OfferKind::Official,
            title: p.title.clone(),
            url: safe_link(&p.link, &p.slug),
            price: make_price(Money::new(p.final_minor, &p.currency), initial, discount, ctx.rates, c.fetched_at, c.stale),
            // the catalog answered for the user's countryCode: purchasable there
            buyable: true,
            regions: vec![region.to_ascii_uppercase()],
            seller: None,
        }]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cache::temp_cache;
    use crate::net::FakeHttp;
    use crate::types::ShopSettings;

    fn fx() -> Vec<u8> {
        std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/gog_catalog.json")).unwrap()
    }

    #[test]
    fn parses_prices() {
        let p = parse_catalog(&fx());
        assert_eq!(p.len(), 3);
        assert_eq!((p[0].final_minor, p[0].base_minor, p[0].currency.as_str()), (13300, 89100, "RUB"));
        assert_eq!(p[1].final_minor, 35650, "decimal amount");
        assert_eq!(p[2].final_minor, 0);
        assert!(parse_catalog(b"x").is_empty());
    }

    #[test]
    fn only_exact_titles_are_accepted() {
        let p = parse_catalog(&fx());
        assert_eq!(pick(&p, "The Witcher 3: Wild Hunt", None).unwrap().slug, "the_witcher_3_wild_hunt");
        assert!(pick(&p, "Witcher", None).is_none(), "prefix is not enough: fuzzy results are wrong editions");
        assert!(pick(&p, "Elden Ring", None).is_none());
        assert_eq!(pick(&p, "whatever", Some("free_thing")).unwrap().title, "Free Thing");
    }

    #[test]
    fn quote_builds_a_buyable_official_offer() {
        let http = FakeHttp::new().with(
            "https://catalog.gog.com/v1/catalog?query=like:witcher%203%20wild%20hunt&countryCode=RU&currencyCode=RUB&productType=in:game&limit=5",
            fx(),
        );
        let cache = temp_cache("gog");
        let s = ShopSettings::default();
        let ctx = Ctx { http: &http, cache: &cache, now: 9, rates: None, settings: &s };
        let q = Query { steam_app_id: None, title: "The Witcher 3: Wild Hunt".into(), gog_slug: None };
        let o = GogProvider.quote(&ctx, &q, "RU");
        assert_eq!(o.len(), 1);
        assert!(o[0].buyable && o[0].price.rub == Some(35650) && o[0].price.discount_percent == 80);
        assert_eq!(o[0].kind, OfferKind::Official);
        assert!(o[0].url.starts_with("https://www.gog.com/"));
        // free product: no price row
        let q2 = Query { steam_app_id: None, title: "Free Thing".into(), gog_slug: None };
        let http2 = FakeHttp::new().with("https://catalog.gog.com/v1/catalog?query=like:free%20thing&countryCode=RU&currencyCode=RUB&productType=in:game&limit=5", fx());
        let ctx2 = Ctx { http: &http2, ..ctx };
        assert!(GogProvider.quote(&ctx2, &q2, "RU").is_empty());
        // endpoint down: no data, no panic
        let dead = FakeHttp::new();
        let ctx3 = Ctx { http: &dead, ..ctx };
        assert!(GogProvider.quote(&ctx3, &Query { title: "Zzz Zzz".into(), ..Default::default() }, "RU").is_empty());
        let _ = std::fs::remove_dir_all(&cache.root);
    }
}

/// "Trending" games of the public catalogue (the catalogue rows of the Store). Cached like prices; `None` value = nothing known.
pub fn trending(ctx: &Ctx, region: &str, network: bool) -> Cached<Vec<GogProduct>> {
    let cc = country(region);
    let cur = crate::offers::expected_currency(region).unwrap_or("USD");
    let key = format!("gog-trending/{cc}");
    let c: Cached<Vec<GogProduct>> = ctx.cache.get(&key, TTL_PRICE, ctx.now);
    if !network || (c.value.is_some() && !c.stale) {
        return c;
    }
    let url = format!("https://catalog.gog.com/v1/catalog?countryCode={cc}&currencyCode={cur}&productType=in:game&order=desc:trending&limit=14");
    match ctx.http.get(&url) {
        Ok(b) if serde_json::from_slice::<Value>(&b).ok().is_some_and(|v| v.get("products").is_some()) => {
            let p = parse_catalog(&b);
            ctx.cache.put(&key, &p, ctx.now);
            Cached { value: Some(p), fetched_at: ctx.now, stale: false }
        }
        _ => c,
    }
}
