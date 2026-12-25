//! GOG prices and the "trending" row from the public catalogue API. Its search is fuzzy: only the product with exactly the wanted title
//! (normalised) or slug is taken.

use super::{cached_fetch, get_json_with, Ctx};
use crate::cache::{hash_key, Cached, TTL_PRICE};
use crate::money::Money;
use crate::net::enc;
use crate::offers::{country, discount_percent, expected_currency, make_price};
use crate::types::{Offer, OfferKind, Provider};
use serde::{Deserialize, Serialize};
use serde_json::Value;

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
                    let link = p.get("storeLink").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| format!("https://www.gog.com/game/{slug}"));
                    let cover =
                        p.get("coverHorizontal").and_then(Value::as_str).filter(|u| u.starts_with("https://images.gog-statics.com/")).map(str::to_string);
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
    let cur = expected_currency(region).unwrap_or("USD");
    let key = format!("gog/{cc}/{}", hash_key(&term.trim().to_lowercase()));
    let url = format!("https://catalog.gog.com/v1/catalog?query=like:{}&countryCode={cc}&currencyCode={cur}&productType=in:game&limit=5", enc(term));
    catalog_fetch(ctx, &key, network, &url)
}

fn catalog_fetch(ctx: &Ctx, key: &str, network: bool, url: &str) -> Cached<Vec<GogProduct>> {
    cached_fetch(ctx, key, TTL_PRICE, network, || get_json_with(ctx, url, "/products").map(|b| parse_catalog(&b)))
}

/// The GOG offer for a game page: the catalogue's exact title (or slug) match, if it has a price.
pub fn quote(ctx: &Ctx, title: &str, slug: Option<&str>, region: &str) -> Option<Offer> {
    if title.trim().chars().count() < 2 {
        return None;
    }
    let c = search(ctx, title, region, true);
    let p = c.value.as_ref().and_then(|v| pick(v, title, slug)).filter(|p| p.final_minor > 0)?;
    let initial = (p.base_minor > p.final_minor).then(|| Money::new(p.base_minor, &p.currency));
    Some(Offer {
        provider: Provider::Gog,
        kind: OfferKind::Official,
        title: p.title.clone(),
        url: safe_link(&p.link, &p.slug),
        price: make_price(Money::new(p.final_minor, &p.currency), initial, discount_percent(p.base_minor, p.final_minor), ctx.rates, c.fetched_at, c.stale),
        // the catalogue answered for the user's countryCode: purchasable there
        buyable: true,
        regions: vec![region.to_ascii_uppercase()],
        seller: None,
    })
}

/// "Trending" games of the public catalogue (the catalogue rows of the Store). Cached like prices; `None` value = nothing known.
pub fn trending(ctx: &Ctx, region: &str, network: bool) -> Cached<Vec<GogProduct>> {
    let cc = country(region);
    let cur = expected_currency(region).unwrap_or("USD");
    let url = format!("https://catalog.gog.com/v1/catalog?countryCode={cc}&currencyCode={cur}&productType=in:game&order=desc:trending&limit=14");
    catalog_fetch(ctx, &format!("gog-trending/{cc}"), network, &url)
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
        let http = FakeHttp::new()
            .with("https://catalog.gog.com/v1/catalog?query=like:witcher%203%20wild%20hunt&countryCode=RU&currencyCode=RUB&productType=in:game&limit=5", fx());
        let cache = temp_cache("gog");
        let s = ShopSettings::default();
        let ctx = Ctx { http: &http, cache: &cache, now: 9, rates: None, settings: &s };
        let o = quote(&ctx, "The Witcher 3: Wild Hunt", None, "RU").unwrap();
        assert!(o.buyable && o.price.rub == Some(35650) && o.price.discount_percent == 80);
        assert_eq!(o.kind, OfferKind::Official);
        assert!(o.url.starts_with("https://www.gog.com/"));
        // free product: no price row
        let http2 = FakeHttp::new()
            .with("https://catalog.gog.com/v1/catalog?query=like:free%20thing&countryCode=RU&currencyCode=RUB&productType=in:game&limit=5", fx());
        let ctx2 = Ctx { http: &http2, ..ctx };
        assert!(quote(&ctx2, "Free Thing", None, "RU").is_none());
        // endpoint down: no data, no panic
        let dead = FakeHttp::new();
        let ctx3 = Ctx { http: &dead, ..ctx };
        assert!(quote(&ctx3, "Zzz Zzz", None, "RU").is_none());
        let _ = std::fs::remove_dir_all(&cache.root);
    }
}
