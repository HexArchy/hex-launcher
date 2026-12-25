//! Steam: appdetails prices (batched), storesearch, featured specials, names (GetItems), public wishlist import.

use super::Ctx;
use crate::cache::{hash_key, Cached, TTL_META, TTL_PRICE};
use crate::money::Money;
use crate::net::enc;
use crate::offers::{country, expected_currency, make_price, steam_cc};
use crate::types::{Offer, OfferKind, Price, Provider};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Raw {
    pub currency: String,
    pub initial: i64,
    pub fin: i64,
    pub discount: u32,
    /// When this discount ends, if Steam said so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ends_at: Option<i64>,
}

/// What the cache holds for one (appid, cc): `price == None` = Steam shows no price (free to play, unreleased, not sold there).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PriceEntry {
    pub price: Option<Raw>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub id: u32,
    pub name: String,
    pub price: Option<Raw>,
    /// Small capsule from the search answer: the only art Steam has for some unreleased games.
    #[serde(default)]
    pub image: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Special {
    pub id: u32,
    pub name: String,
    pub raw: Raw,
    pub ends_at: Option<i64>,
    /// Art addresses Steam itself hands out with the special (hashed asset paths, capsule first): the plain `apps/<id>/header.jpg` 404s for newer apps.
    #[serde(default)]
    pub art: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Meta {
    pub name: String,
    pub description: Option<String>,
}

pub fn store_url(appid: u32) -> String {
    format!("https://store.steampowered.com/app/{appid}/")
}
pub fn header_image(appid: u32) -> String {
    format!("https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/{appid}/header.jpg")
}
pub fn hero_image(appid: u32) -> String {
    format!("https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/{appid}/library_hero.jpg")
}

pub fn num(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)).or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
}

pub fn raw_from(v: &Value, fin_key: &str) -> Option<Raw> {
    let currency = v.get("currency")?.as_str()?.to_ascii_uppercase();
    let fin = num(v.get(fin_key)?)?;
    let initial = v.get("initial").or_else(|| v.get("original_price")).and_then(num).unwrap_or(fin);
    let discount = v.get("discount_percent").and_then(num).map(|d| d.clamp(0, 100) as u32).unwrap_or_else(|| {
        if initial > fin && initial > 0 {
            (100 - fin * 100 / initial) as u32
        } else {
            0
        }
    });
    Some(Raw { currency, initial, fin, discount, ends_at: None })
}

/// `{ "<appid>": {success, data: {price_overview:{..}} | []} }` -> price (or `None` for no price) per appid. Entries with
/// `success:false` are left out (nothing is known about them).
pub fn parse_appdetails(bytes: &[u8]) -> Option<BTreeMap<u32, Option<Raw>>> {
    let v: Value = serde_json::from_slice(bytes).ok()?;
    let obj = v.as_object()?;
    let mut out = BTreeMap::new();
    for (k, e) in obj {
        let Ok(id) = k.parse::<u32>() else { continue };
        if e.get("success").and_then(Value::as_bool) != Some(true) {
            continue;
        }
        let raw = e.get("data").and_then(|d| d.get("price_overview")).and_then(|p| raw_from(p, "final"));
        out.insert(id, raw);
    }
    Some(out)
}

/// Price, percentage and end of the discounts in a `GetItems` answer. It names no currency, so it says nothing about a price by itself.
fn parse_ends(bytes: &[u8]) -> HashMap<u32, (i64, i64, i64)> {
    let v: Value = serde_json::from_slice(bytes).unwrap_or_default();
    let items = v.pointer("/response/store_items").and_then(Value::as_array);
    let end = |i: &Value| {
        let id = u32::try_from(num(i.get("appid").or_else(|| i.get("id"))?)?).ok()?;
        let p = i.get("best_purchase_option")?;
        let ends = p.get("active_discounts")?.as_array()?.iter().filter_map(|d| num(d.get("discount_end_date")?));
        Some((id, (num(p.get("final_price_in_cents")?)?, num(p.get("discount_pct")?)?, ends.filter(|t| *t > 0).min()?)))
    };
    items.into_iter().flatten().filter(|i| i.get("success").and_then(num) == Some(1)).filter_map(end).collect()
}

/// Adds the ends of the discounts to prices just fetched: one call for all of them, none when nothing is discounted. An end counts only for
/// the very same price and percentage. Prices of other regions are shown without one, so nothing is asked for them.
fn add_ends(ctx: &Ctx, prices: &mut BTreeMap<u32, Option<Raw>>, cc: &str) {
    let ids: Vec<u32> = prices.iter().filter(|(_, r)| r.as_ref().is_some_and(|r| r.discount > 0)).map(|(id, _)| *id).collect();
    if ids.is_empty() || cc != steam_cc(&ctx.settings.region) {
        return;
    }
    let Ok(b) = ctx.http.get(&get_items_url(&ids, "english", cc, "")) else { return };
    for (id, (fin, pct, end)) in parse_ends(&b) {
        if let Some(raw) = prices.get_mut(&id).and_then(Option::as_mut) {
            raw.ends_at = Some(end).filter(|t| *t > ctx.now && raw.fin == fin && i64::from(raw.discount) == pct);
        }
    }
}

pub fn parse_storesearch(bytes: &[u8]) -> Vec<SearchHit> {
    let Ok(v) = serde_json::from_slice::<Value>(bytes) else { return vec![] };
    v.get("items")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter(|i| i.get("type").and_then(Value::as_str) == Some("app"))
                .filter_map(|i| {
                    Some(SearchHit {
                        id: u32::try_from(num(i.get("id")?)?).ok()?,
                        name: i.get("name")?.as_str()?.to_string(),
                        price: i.get("price").and_then(|p| raw_from(p, "final")),
                        image: i
                            .get("tiny_image")
                            .and_then(Value::as_str)
                            .filter(|u| u.starts_with("https://shared.akamai.steamstatic.com/"))
                            .map(str::to_string),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Own art of a `featuredcategories` item: the 616x353 capsule, then the header; only Steam asset hosts, https.
fn special_art(i: &Value) -> Vec<String> {
    let ok = |u: &str| {
        u.starts_with("https://")
            && u.split('/').nth(2).is_some_and(|h| h.ends_with(".steamstatic.com"))
            && u.contains("/store_item_assets/")
            && !u.contains("..")
    };
    ["large_capsule_image", "header_image"].iter().filter_map(|k| i.get(*k).and_then(Value::as_str)).filter(|u| ok(u)).map(str::to_string).collect()
}

pub fn parse_specials(bytes: &[u8]) -> Vec<Special> {
    let Ok(v) = serde_json::from_slice::<Value>(bytes) else { return vec![] };
    v.pointer("/specials/items")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter(|i| i.get("discounted").and_then(Value::as_bool) == Some(true))
                .filter_map(|i| {
                    Some(Special {
                        id: u32::try_from(num(i.get("id")?)?).ok()?,
                        name: i.get("name")?.as_str()?.to_string(),
                        raw: raw_from(i, "final_price")?,
                        ends_at: i.get("discount_expiration").and_then(num).filter(|&t| t > 0),
                        art: special_art(i),
                    })
                })
                .filter(|s| s.raw.discount > 0)
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_getitems(bytes: &[u8]) -> Vec<(u32, Meta)> {
    let Ok(v) = serde_json::from_slice::<Value>(bytes) else { return vec![] };
    v.pointer("/response/store_items")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|i| {
                    let id = u32::try_from(num(i.get("appid").or_else(|| i.get("id"))?)?).ok()?;
                    let name = i.get("name")?.as_str()?.to_string();
                    let description = i
                        .pointer("/basic_info/short_description")
                        .and_then(Value::as_str)
                        .map(|s| s.replace("\r\n", "\n").trim().to_string())
                        .filter(|s| !s.is_empty());
                    Some((id, Meta { name, description }))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Release state of an app (for games Steam shows no price for).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    pub coming_soon: bool,
    pub release_at: Option<i64>,
    /// See `StoreItem::release_by`.
    #[serde(default)]
    pub release_by: Option<String>,
}

/// How exact the date of an unreleased game is. Steam sends the last day of the month, quarter or year the studio named.
pub fn release_by(i: &Value) -> Option<String> {
    let by = match i.pointer("/release/coming_soon_display").and_then(Value::as_str)? {
        "date_full" => "day",
        "date_month" => "month",
        "date_quarter" => "quarter",
        "date_year" => "year",
        _ => return None,
    };
    Some(by.to_string())
}

pub fn parse_releases(bytes: &[u8]) -> Vec<(u32, Release)> {
    let Ok(v) = serde_json::from_slice::<Value>(bytes) else { return vec![] };
    v.pointer("/response/store_items")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|i| {
                    let id = u32::try_from(num(i.get("appid").or_else(|| i.get("id"))?)?).ok()?;
                    let coming_soon = i.pointer("/release/is_coming_soon").and_then(Value::as_bool).unwrap_or(false);
                    let release_at = i.pointer("/release/steam_release_date").and_then(num).filter(|&t| t > 0);
                    Some((id, Release { coming_soon, release_at, release_by: release_by(i).filter(|_| coming_soon) }))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// `IStoreBrowseService/GetItems` call for `ids`; `include` names the one `data_request` flag asked for (empty: none).
fn get_items_url(ids: &[u32], language: &str, region: &str, include: &str) -> String {
    let ids = ids.iter().map(|i| format!("{{\"appid\":{i}}}")).collect::<Vec<_>>().join(",");
    let include = if include.is_empty() { String::new() } else { format!("\"{include}\":true") };
    let json =
        format!("{{\"ids\":[{ids}],\"context\":{{\"language\":\"{language}\",\"country_code\":\"{}\"}},\"data_request\":{{{include}}}}}", country(region));
    format!("https://api.steampowered.com/IStoreBrowseService/GetItems/v1/?input_json={}", enc(&json))
}

/// The ids of a `GetItems` answer that Steam does not show in the country asked for (its field is spelled this way).
fn parse_closed(bytes: &[u8]) -> Vec<u32> {
    let v: Value = serde_json::from_slice(bytes).unwrap_or_default();
    let items = v.pointer("/response/store_items").and_then(Value::as_array);
    let closed = |i: &&Value| i.get("unvailable_for_country_restriction").and_then(Value::as_bool) == Some(true);
    items.into_iter().flatten().filter(closed).filter_map(|i| u32::try_from(num(i.get("id")?)?).ok()).collect()
}

/// Release state by appid, cached like prices (6 h); with `network` the missing / stale ones are asked in one `GetItems` call per 100 ids.
pub fn releases(ctx: &Ctx, appids: &[u32], region: &str, network: bool) -> HashMap<u32, Release> {
    let mut out = HashMap::new();
    let mut need = Vec::new();
    for &id in appids {
        let c: Cached<Release> = ctx.cache.get(&format!("steam-rel/{id}"), TTL_PRICE, ctx.now);
        match c.value {
            Some(r) => {
                if c.stale && network {
                    need.push(id); // the old answer stands in until the new one is here
                }
                out.insert(id, r);
            }
            None => need.push(id),
        }
    }
    if network {
        need.sort_unstable();
        need.dedup();
        for chunk in need.chunks(100) {
            let mut chunk = chunk.to_vec();
            let Ok(b) = ctx.http.get(&get_items_url(&chunk, "english", region, "include_release")) else { continue };
            let mut found = parse_releases(&b);
            // a game that is not sold in this country comes with its name only; its date is the same everywhere
            let closed: Vec<u32> = parse_closed(&b);
            if !closed.is_empty() && steam_cc(region) != "US" {
                found.retain(|(id, _)| !closed.contains(id));
                match super::get_json_with(ctx, &get_items_url(&closed, "english", "US", "include_release"), "/response") {
                    Some(us) => found.extend(parse_releases(&us)),
                    // not known now: neither kept as "out" nor put in the place of what was known
                    None => chunk.retain(|id| !closed.contains(id)),
                }
            }
            // ids Steam did not return are remembered too (as "out, no date"), so a search does not repeat the call
            let valid = serde_json::from_slice::<serde_json::Value>(&b).is_ok_and(|v| v.get("response").is_some());
            for id in chunk.iter().filter(|i| valid && !found.iter().any(|(f, _)| f == *i)) {
                let r = Release { coming_soon: false, release_at: None, release_by: None };
                ctx.cache.put(&format!("steam-rel/{id}"), &r, ctx.now);
            }
            for (id, r) in found {
                ctx.cache.put(&format!("steam-rel/{id}"), &r, ctx.now);
                out.insert(id, r);
            }
        }
    }
    out
}

/// Wishlist appids and when each was wished for; empty for a private or empty profile (`{"response":{}}`).
pub fn parse_wishlist(bytes: &[u8]) -> Option<Vec<(u32, Option<i64>)>> {
    let v: Value = serde_json::from_slice(bytes).ok()?;
    let r = v.get("response")?;
    let item = |i: &Value| Some((u32::try_from(num(i.get("appid")?)?).ok()?, i.get("date_added").and_then(num)));
    Some(r.get("items").and_then(Value::as_array).map(|a| a.iter().filter_map(item).collect()).unwrap_or_default())
}

pub fn to_price(raw: &Raw, ctx: &Ctx, fetched_at: i64, stale: bool) -> Price {
    let initial = (raw.discount > 0).then(|| Money::new(raw.initial, &raw.currency));
    let price = make_price(Money::new(raw.fin, &raw.currency), initial, raw.discount, ctx.rates, fetched_at, stale);
    Price { ends_at: raw.ends_at.filter(|t| raw.discount > 0 && *t > ctx.now), ..price }
}

/// Prices for many appids in one region. Cached 6 h per (cc, appid), a discount no longer than it lasts; with `network` the missing / stale ones are fetched in
/// batches of <= 100 ids. A failed refresh returns the old value (stale).
pub fn prices(ctx: &Ctx, appids: &[u32], region: &str, network: bool) -> HashMap<u32, Cached<PriceEntry>> {
    let cc = steam_cc(region);
    let mut out: HashMap<u32, Cached<PriceEntry>> = HashMap::new();
    let mut need: Vec<u32> = Vec::new();
    for &id in appids {
        let mut c: Cached<PriceEntry> = ctx.cache.get(&format!("steam-price/{cc}/{id}"), TTL_PRICE, ctx.now);
        c.stale |= c.value.as_ref().and_then(|v| v.price.as_ref()?.ends_at).is_some_and(|t| t <= ctx.now);
        if c.value.is_none() || c.stale {
            need.push(id);
        }
        out.insert(id, c);
    }
    if network {
        need.sort_unstable();
        need.dedup();
        for chunk in need.chunks(100) {
            let ids = chunk.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
            let url = format!("https://store.steampowered.com/api/appdetails?appids={ids}&cc={cc}&filters=price_overview");
            let Some(mut map) = ctx.http.get(&url).ok().and_then(|b| parse_appdetails(&b)) else { continue };
            add_ends(ctx, &mut map, &cc);
            for (id, raw) in map {
                let e = PriceEntry { price: raw };
                ctx.cache.put(&format!("steam-price/{cc}/{id}"), &e, ctx.now);
                if out.contains_key(&id) {
                    out.insert(id, Cached { value: Some(e), fetched_at: ctx.now, stale: false });
                }
            }
        }
    }
    out
}

pub fn price_of(ctx: &Ctx, appid: u32, region: &str, network: bool) -> Cached<PriceEntry> {
    prices(ctx, &[appid], region, network).remove(&appid).unwrap_or_else(Cached::none)
}

/// The Steam offer (official). `buyable` only when the answer's currency is the region's own.
pub fn offer(ctx: &Ctx, appid: u32, title: &str, region: &str, c: &Cached<PriceEntry>) -> Option<Offer> {
    let raw = c.value.as_ref()?.price.as_ref()?;
    let buyable = expected_currency(region).is_some_and(|e| e == raw.currency);
    Some(Offer {
        provider: Provider::Steam,
        kind: OfferKind::Official,
        title: title.to_string(),
        url: store_url(appid),
        price: to_price(raw, ctx, c.fetched_at, c.stale),
        buyable,
        regions: if buyable { vec![region.to_ascii_uppercase()] } else { vec![] },
        seller: None,
    })
}

/// The language Steam is asked in for names: its word and Hex's code.
fn names_in(ctx: &Ctx) -> (&'static str, &'static str) {
    let l = hex_core::Lang::from_tag(ctx.settings.names_lang()).unwrap_or(hex_core::Lang::Ru);
    (l.steam(), l.code())
}

/// Steam store search in the region (`type == app` only). Cached 6 h by (cc, language, term).
pub fn search(ctx: &Ctx, term: &str, region: &str, network: bool) -> Cached<Vec<SearchHit>> {
    let (cc, (lang, code)) = (steam_cc(region), names_in(ctx));
    let key = search_key(&cc, code, term);
    let c: Cached<Vec<SearchHit>> = ctx.cache.get(&key, TTL_PRICE, ctx.now);
    if !network || (c.value.is_some() && !c.stale) {
        return c;
    }
    let url = format!("https://store.steampowered.com/api/storesearch/?term={}&l={lang}&cc={cc}", enc(term.trim()));
    match super::get_json_with(ctx, &url, "/items") {
        Some(b) => {
            let hits = parse_storesearch(&b);
            ctx.cache.put(&key, &hits, ctx.now);
            ctx.cache.prune("search3", 200);
            ctx.cache.prune("search2", 0); // of older versions, without the language
            Cached { value: Some(hits), fetched_at: ctx.now, stale: false }
        }
        _ => c,
    }
}

fn search_key(cc: &str, code: &str, term: &str) -> String {
    format!("search3/{}", hash_key(&format!("{cc}|{code}|{}", term.trim().to_lowercase())))
}

/// Letters that have to be added, dropped, changed or swapped with their neighbour to make `b` of `a`.
fn slips(a: &[char], b: &[char]) -> usize {
    let (mut before, mut above) = (vec![0; b.len() + 1], (0..=b.len()).collect::<Vec<_>>());
    for i in 1..=a.len() {
        let mut row = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            let change = above[j - 1] + usize::from(a[i - 1] != b[j - 1]);
            row[j] = change.min(above[j] + 1).min(row[j - 1] + 1);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                row[j] = row[j].min(before[j - 2] + 1);
            }
        }
        before = std::mem::replace(&mut above, row);
    }
    above[b.len()]
}

/// Could `term` be a slip of the finger for `name`? Every longer word of it has to be close to a word of the name, or to the beginning of one.
fn close_to(term: &str, name: &str) -> bool {
    let words =
        |s: &str| s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(|w| w.chars().collect()).collect::<Vec<Vec<char>>>();
    let (typed, name) = (words(term), words(name));
    let mut long = typed.iter().filter(|w| w.len() >= 4).peekable();
    // two slips in four letters make any word of any other
    let near = |t: &[char], n: &[char]| slips(t, n) <= if t.len() > 4 { 2 } else { 1 };
    long.peek().is_some() && long.all(|t| name.iter().any(|n| near(t, n) || near(t, &n[..t.len().min(n.len())])))
}

const MAX_GUESSES: usize = 3;

/// What Steam's own search field would offer for a term its search has no game for. Only names that look like the term: Steam fills
/// the list up with others. Cached 6 h, an empty answer too.
pub fn suggest(ctx: &Ctx, term: &str, region: &str) -> Vec<(u32, String)> {
    let term: String = term.trim().chars().take(100).collect();
    if term.chars().count() < 4 {
        return vec![];
    }
    let (cc, (lang, code)) = (steam_cc(region), names_in(ctx));
    let key = search_key(&cc, code, &format!("{term}|s"));
    let ids = super::cached_fetch(ctx, &key, TTL_PRICE, true, || {
        let ask = serde_json::json!({ "query_name": "search", "context": { "language": lang, "country_code": country(region) }, "search_term": term,
            "max_results": 5, "filters": { "type_filters": { "include_games": true } }, "use_spellcheck": true });
        let url = format!("https://api.steampowered.com/IStoreQueryService/SearchSuggestions/v1/?input_json={}", enc(&ask.to_string()));
        let v: Value = serde_json::from_slice(&super::get_json_with(ctx, &url, "/response")?).ok()?;
        let ids = v.pointer("/response/ids").and_then(Value::as_array);
        Some(ids.into_iter().flatten().filter_map(|i| u32::try_from(num(i.get("appid")?)?).ok()).take(5).collect::<Vec<u32>>())
    });
    let ids = ids.value.unwrap_or_default();
    let names = meta(ctx, &ids, region, code, true);
    let named = ids.into_iter().filter_map(|id| Some((id, names.get(&id)?.name.clone())));
    named.filter(|(_, name)| close_to(&term, name)).take(MAX_GUESSES).collect()
}

/// Steam specials for the region (a curated ~10 items). Cached 6 h.
pub fn specials(ctx: &Ctx, region: &str, network: bool) -> Cached<Vec<Special>> {
    let (cc, (lang, code)) = (steam_cc(region), names_in(ctx));
    let key = format!("specials-{cc}-{code}");
    let c: Cached<Vec<Special>> = ctx.cache.get(&key, TTL_PRICE, ctx.now);
    // a cache written before the art addresses were kept has none: fetch again
    let no_art = c.value.as_ref().is_some_and(|v| !v.is_empty() && v.iter().all(|s| s.art.is_empty()));
    if !network || (c.value.is_some() && !c.stale && !no_art) {
        return c;
    }
    let url = format!("https://store.steampowered.com/api/featuredcategories?cc={cc}&l={lang}");
    match super::get_json_with(ctx, &url, "/specials") {
        Some(b) => {
            let s = parse_specials(&b);
            ctx.cache.put(&key, &s, ctx.now);
            Cached { value: Some(s), fetched_at: ctx.now, stale: false }
        }
        _ => c,
    }
}

/// Names (and short descriptions) by appid, cached 30 days. Misses are fetched in one `GetItems` call per 100 ids.
pub fn meta(ctx: &Ctx, appids: &[u32], region: &str, lang: &str, network: bool) -> HashMap<u32, Meta> {
    let l = hex_core::Lang::from_tag(lang).unwrap_or(hex_core::Lang::Ru);
    let (lang, api_lang) = (l.code(), l.steam());
    let mut out = HashMap::new();
    let mut need = Vec::new();
    for &id in appids {
        let c: Cached<Meta> = ctx.cache.get(&format!("steam-meta/{lang}/{id}"), TTL_META, ctx.now);
        // a stale name is still served (and kept if the refresh fails), but it is asked for again once the TTL is over
        if c.value.is_none() || c.stale {
            need.push(id);
        }
        if let Some(m) = c.value {
            out.insert(id, m);
        }
    }
    if network {
        need.sort_unstable();
        need.dedup();
        for chunk in need.chunks(100) {
            let Ok(b) = ctx.http.get(&get_items_url(chunk, api_lang, region, "include_basic_info")) else { continue };
            for (id, m) in parse_getitems(&b) {
                ctx.cache.put(&format!("steam-meta/{lang}/{id}"), &m, ctx.now);
                out.insert(id, m);
            }
        }
    }
    out
}

/// `Ok(what parse_wishlist finds)` (empty: private profile or empty list) or `Err(())` when Steam did not answer.
#[allow(clippy::result_unit_err, reason = "the only failure is \"Steam did not answer\"; callers map it to a status")]
pub fn fetch_wishlist(ctx: &Ctx, steamid: &str) -> Result<Vec<(u32, Option<i64>)>, ()> {
    if steamid.len() != 17 || !steamid.bytes().all(|b| b.is_ascii_digit()) {
        return Err(());
    }
    let url = format!("https://api.steampowered.com/IWishlistService/GetWishlist/v1/?steamid={steamid}");
    let b = ctx.http.get(&url).map_err(|_| ())?;
    parse_wishlist(&b).ok_or(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cache::temp_cache;
    use crate::net::FakeHttp;
    use crate::types::ShopSettings;

    fn fx(name: &str) -> Vec<u8> {
        std::fs::read(format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
    }

    #[test]
    fn release_state_and_search_capsule_are_parsed() {
        let r = parse_releases(br#"{"response":{"store_items":[{"appid":5,"release":{"is_coming_soon":true,"steam_release_date":1900000000,"coming_soon_display":"date_year"}},{"appid":6,"release":{"steam_release_date":1}}]}}"#);
        assert_eq!(r[0], (5, Release { coming_soon: true, release_at: Some(1900000000), release_by: Some("year".into()) }));
        assert_eq!(r[1], (6, Release { coming_soon: false, release_at: Some(1), release_by: None }));
        let h = parse_storesearch(br#"{"items":[{"type":"app","id":9,"name":"X","tiny_image":"https://shared.akamai.steamstatic.com/a.jpg"},{"type":"app","id":10,"name":"Y","tiny_image":"https://evil.example/a.jpg"}]}"#);
        assert_eq!(h[0].image.as_deref(), Some("https://shared.akamai.steamstatic.com/a.jpg"));
        assert!(h[1].image.is_none());
    }

    #[test]
    fn appdetails_parses_prices_and_free() {
        let m = parse_appdetails(&fx("steam_appdetails.json")).unwrap();
        let elden = m[&1245620].as_ref().unwrap();
        assert_eq!((elden.currency.as_str(), elden.fin, elden.initial, elden.discount), ("RUB", 359900, 359900, 0));
        assert!(m[&570].is_none(), "data: [] = no price");
        assert!(parse_appdetails(b"nope").is_none());
        let failed = parse_appdetails(br#"{"5":{"success":false}}"#).unwrap();
        assert!(failed.is_empty());
    }

    #[test]
    fn storesearch_apps_only_with_prices() {
        let hits = parse_storesearch(&fx("steam_storesearch.json"));
        assert!(hits.len() >= 2);
        assert_eq!(hits[0].id, 1245620);
        assert_eq!(hits[0].name, "ELDEN RING");
        assert_eq!(hits[0].price.as_ref().unwrap().fin, 359900);
        let mixed = br#"{"items":[{"type":"bundle","id":1,"name":"B"},{"type":"app","id":2,"name":"Free"}]}"#;
        let h = parse_storesearch(mixed);
        assert_eq!(h.len(), 1);
        assert!(h[0].price.is_none());
    }

    #[test]
    fn specials_only_discounted() {
        let s = parse_specials(&fx("steam_specials.json"));
        assert_eq!(s.len(), 2);
        assert_eq!((s[0].id, s[0].raw.discount, s[0].raw.fin, s[0].raw.initial), (361420, 90, 11000, 110000));
        assert_eq!(s[0].ends_at, Some(1797530400));
        assert_eq!(s[0].raw.currency, "RUB");
    }

    #[test]
    fn getitems_and_wishlist() {
        let m = parse_getitems(&fx("steam_getitems.json"));
        assert_eq!(m[0].0, 1245620);
        assert_eq!(m[0].1.name, "ELDEN RING");
        assert!(m[0].1.description.as_ref().unwrap().contains("ФЭНТЕЗИЙНЫЙ"));
        assert_eq!(parse_wishlist(&fx("steam_wishlist.json")).unwrap(), [(1245620, Some(1700000000)), (1145360, Some(1700000100)), (570, Some(1700000200))]);
        assert_eq!(parse_wishlist(br#"{"response":{"items":[{"appid":5}]}}"#).unwrap(), [(5, None)]);
        assert!(parse_wishlist(&fx("steam_wishlist_private.json")).unwrap().is_empty());
        assert!(parse_wishlist(b"<html>").is_none());
    }

    #[test]
    fn batching_caching_and_stale_fallback() {
        let url = "https://store.steampowered.com/api/appdetails?appids=570,1145360,1245620&cc=ru&filters=price_overview";
        let http = FakeHttp::new().with(url, fx("steam_appdetails.json"));
        let cache = temp_cache("steam");
        let s = ShopSettings::default();
        let ctx = Ctx { http: &http, cache: &cache, now: 1000, rates: None, settings: &s };
        let r = prices(&ctx, &[1245620, 1145360, 570], "RU", true);
        assert_eq!(http.count(), 1, "one batched call");
        assert_eq!(r[&1245620].value.as_ref().unwrap().price.as_ref().unwrap().fin, 359900);
        assert!(r[&570].value.as_ref().unwrap().price.is_none());
        // fresh cache: no new request
        let ctx2 = Ctx { now: 2000, ..ctx };
        prices(&ctx2, &[1245620], "RU", true);
        assert_eq!(http.count(), 1);
        // cache-only mode
        let r = prices(&ctx2, &[999], "RU", false);
        assert!(r[&999].value.is_none());
        assert_eq!(http.count(), 1);
        // stale + endpoint down => old value, stale = true
        http.map.lock().unwrap().clear();
        let ctx3 = Ctx { now: 1000 + TTL_PRICE + 1, ..ctx2 };
        let r = prices(&ctx3, &[1245620], "RU", true);
        assert!(r[&1245620].stale && r[&1245620].value.is_some());
        let _ = std::fs::remove_dir_all(&cache.root);
    }

    #[test]
    fn the_store_is_searched_in_the_language_of_the_interface() {
        let hit = |name: &str| format!(r#"{{"items":[{{"type":"app","id":1,"name":"{name}"}}]}}"#);
        let http = FakeHttp::new().with_contains("storesearch/?term=x&l=german", hit("Deutsch")).with_contains("storesearch/?term=x&l=russian", hit("Русское"));
        let http = http.with_contains("featuredcategories", fx("steam_specials.json"));
        let cache = temp_cache("steam-lang");
        let find = |ui_lang| {
            let s = ShopSettings { ui_lang, ..Default::default() };
            let ctx = Ctx { http: &http, cache: &cache, now: 5, rates: None, settings: &s };
            assert!(specials(&ctx, "RU", true).value.is_some());
            search(&ctx, "x", "RU", true).value.unwrap().remove(0).name
        };
        use hex_core::Lang::{De, En, Ru};
        assert_eq!([find(Some(De)), find(Some(Ru)), find(Some(En)), find(None), find(Some(De))], ["Deutsch", "Русское", "Русское", "Русское", "Deutsch"]);
        let calls = http.calls.lock().unwrap();
        assert_eq!(calls.iter().filter(|u| u.contains("l=german")).count(), 2, "{calls:?}");
        assert_eq!(calls.len(), 4, "each language keeps its own answers: {calls:?}");
        let _ = std::fs::remove_dir_all(&cache.root);
    }

    #[test]
    fn an_answer_that_says_nothing_replaces_nothing() {
        let cache = temp_cache("steam-nothing");
        let s = ShopSettings::default();
        let good = FakeHttp::new()
            .with_contains("storesearch", r#"{"total":1,"items":[{"type":"app","id":1,"name":"Portal"}]}"#)
            .with_contains("featuredcategories", fx("steam_specials.json"))
            .with_contains(
                &enc("\"country_code\":\"US\""),
                r#"{"response":{"store_items":[{"id":7,"appid":7,"release":{"is_coming_soon":true,"steam_release_date":1900000000}}]}}"#,
            )
            .with_contains("GetItems", r#"{"response":{"store_items":[{"id":7,"appid":7,"unvailable_for_country_restriction":true}]}}"#);
        fn at<'a>(old: &Ctx<'a>, http: &'a FakeHttp, now: i64) -> Ctx<'a> {
            Ctx { http, now, ..*old }
        }
        let old = Ctx { http: &good, cache: &cache, now: 1000, rates: None, settings: &s };
        let (found, deals) = (search(&old, "portal", "RU", true).value, specials(&old, "RU", true).value);
        assert!(found.as_ref().is_some_and(|v| v.len() == 1) && deals.as_ref().is_some_and(|v| !v.is_empty()));
        let known = releases(&old, &[7], "RU", true);
        assert!(known[&7].coming_soon);
        let later = 1000 + TTL_PRICE + 5;
        for body in ["null", "{}", "<html>Hotel</html>"] {
            let bad = FakeHttp::new()
                .with_contains("storesearch", body)
                .with_contains("featuredcategories", body)
                .with_contains(&enc("\"country_code\":\"US\""), body)
                .with_contains("GetItems", r#"{"response":{"store_items":[{"id":7,"appid":7,"unvailable_for_country_restriction":true}]}}"#);
            let ctx = at(&old, &bad, later);
            let c = search(&ctx, "portal", "RU", true);
            assert!(c.stale && c.value == found, "{body}");
            let c = specials(&ctx, "RU", true);
            assert!(c.stale && c.value == deals, "{body}");
            assert_eq!(releases(&ctx, &[7], "RU", true), known, "{body}");
            assert_eq!(releases(&ctx, &[7], "RU", false), known, "{body}: on the disk too");
        }
        let _ = std::fs::remove_dir_all(&cache.root);
    }

    #[test]
    fn a_guess_looks_like_what_was_typed() {
        for (term, name) in [
            ("cyberpnk", "Cyberpunk 2077"),
            ("cyberpnk 2077", "Cyberpunk 2077"),
            ("hdaes", "Hades II"),
            ("witchr 3", "The Witcher® 3: Wild Hunt"),
            ("eldn rng", "ELDEN RING"),
            ("baldrus gate", "Baldur's Gate 3"),
            ("ведьмка", "Ведьмак 3: Дикая Охота"),
            ("cybrpu", "Cyberpunk 2077"),
        ] {
            assert!(close_to(term, name), "{term} - {name}");
        }
        for (term, name) in [
            ("cyberpnk", "Keylocker"),
            ("cyberpnk", "Cyber Hook"),
            ("doom", "Dota 2"),
            ("qqqqqq", "Hades"),
            ("witcher slots", "The Witcher 3"),
            ("the of", "The Last of Us"),
            ("abc", "Abc"),
        ] {
            assert!(!close_to(term, name), "{term} - {name}");
        }
    }

    #[test]
    fn a_discount_knows_its_end_only_when_both_answers_agree() {
        let details = br#"{"1":{"success":true,"data":{"price_overview":{"currency":"USD","initial":2000,"final":500,"discount_percent":75}}},
          "2":{"success":true,"data":{"price_overview":{"currency":"USD","initial":2000,"final":1000,"discount_percent":50}}},
          "3":{"success":true,"data":{"price_overview":{"currency":"USD","initial":2000,"final":1000,"discount_percent":50}}},
          "4":{"success":true,"data":{"price_overview":{"currency":"USD","initial":700,"final":700,"discount_percent":0}}}}"#;
        let item = |id, fin: &str, pct, ends: &str| {
            format!(
                r#"{{"id":{id},"appid":{id},"success":1,"best_purchase_option":{{"final_price_in_cents":"{fin}","discount_pct":{pct},"active_discounts":[{ends}]}}}}"#
            )
        };
        let (late, soon) = (r#"{"discount_end_date":90000}"#, r#"{"discount_end_date":50000}"#);
        let items = [item(1, "500", 75, &format!("{late},{soon}")), item(2, "999", 50, soon), item(3, "1000", 51, soon), item(4, "700", 0, "")];
        let items = format!(r#"{{"response":{{"store_items":[{}]}}}}"#, items.join(","));
        let http = FakeHttp::new().with_contains("price_overview", details.as_slice()).with_contains("GetItems", items);
        let cache = temp_cache("steam-ends");
        let s = ShopSettings { region: "US".into(), ..Default::default() };
        let ctx = |now| Ctx { http: &http, cache: &cache, now, rates: None, settings: &s };
        let read = |now, id: u32, net| {
            let c = price_of(&ctx(now), id, "US", net);
            to_price(c.value.unwrap().price.as_ref().unwrap(), &ctx(now), c.fetched_at, c.stale)
        };
        let r = prices(&ctx(1000), &[1, 2, 3, 4], "US", true);
        assert_eq!(http.count(), 2, "one more call for all of them");
        assert!(http.calls.lock().unwrap()[1].contains(&enc(r#""data_request":{}"#)) && !http.calls.lock().unwrap()[1].contains(&enc(r#""appid":4"#)));
        let end = |id| r[&id].value.as_ref().unwrap().price.as_ref().unwrap().ends_at;
        assert_eq!([end(1), end(2), end(3), end(4)], [Some(50000), None, None, None], "the earliest end; another price or percentage has none");
        assert_eq!(read(1001, 1, true).ends_at, Some(50000));
        assert_eq!(http.count(), 2);
        // the sale is over although the price is only an hour old: asked again; without a network it is old and names no end
        cache.put("steam-price/us/1", r[&1].value.as_ref().unwrap(), 49000);
        let old = read(50001, 1, false);
        assert!(old.stale && old.ends_at.is_none() && old.discount_percent == 75);
        read(50001, 1, true);
        assert_eq!(http.count(), 4);
        // a region shown for comparison: no second call
        assert!(price_of(&ctx(1000), 1, "KZ", true).value.is_some());
        assert_eq!(http.count(), 5);
        // nothing discounted: none either
        http.set_contains("price_overview", br#"{"4":{"success":true,"data":{"price_overview":{"currency":"USD","initial":700,"final":700}}}}"#.as_slice());
        read(99999, 4, true);
        assert_eq!(http.count(), 6);
        // the second call fails: the price stays
        let alone = FakeHttp::new().with_contains("price_overview", details.as_slice());
        let p = prices(&Ctx { http: &alone, ..ctx(200_000) }, &[1], "US", true);
        assert!(!p[&1].stale && p[&1].value.as_ref().unwrap().price.as_ref().is_some_and(|r| r.fin == 500 && r.ends_at.is_none()));
        // a price written before ends were kept
        let before: Raw = serde_json::from_str(r#"{"currency":"USD","initial":2,"fin":1,"discount":50}"#).unwrap();
        assert_eq!(before.ends_at, None);
        let _ = std::fs::remove_dir_all(&cache.root);
    }

    #[test]
    fn offer_buyable_only_in_the_regions_currency() {
        let cache = temp_cache("steam2");
        let http = FakeHttp::new();
        let s = ShopSettings::default();
        let ctx = Ctx { http: &http, cache: &cache, now: 5, rates: None, settings: &s };
        let c = Cached {
            value: Some(PriceEntry { price: Some(Raw { currency: "RUB".into(), initial: 359900, fin: 359900, discount: 0, ends_at: None }) }),
            fetched_at: 5,
            stale: false,
        };
        let o = offer(&ctx, 1245620, "ELDEN RING", "RU", &c).unwrap();
        assert!(o.buyable && o.price.rub == Some(359900) && !o.price.approx);
        assert_eq!(o.url, "https://store.steampowered.com/app/1245620/");
        // Turkey is priced in USD by Steam: a real regional price
        let c2 = Cached {
            value: Some(PriceEntry { price: Some(Raw { currency: "USD".into(), initial: 4999, fin: 4999, discount: 0, ends_at: None }) }),
            fetched_at: 5,
            stale: false,
        };
        assert!(offer(&ctx, 1, "X", "TR", &c2).unwrap().buyable);
        // a currency other than the region's: reference only
        assert!(!offer(&ctx, 1, "X", "JP", &c2).unwrap().buyable);
        assert!(!offer(&ctx, 1, "X", "BY", &c).unwrap().buyable);
        assert!(offer(&ctx, 1, "X", "RU", &Cached { value: Some(PriceEntry { price: None }), fetched_at: 0, stale: false }).is_none());
    }

    #[test]
    fn wishlist_fetch_validates_the_id() {
        let cache = temp_cache("steam3");
        let url = "https://api.steampowered.com/IWishlistService/GetWishlist/v1/?steamid=76561198000000000";
        let http = FakeHttp::new().with(url, fx("steam_wishlist.json"));
        let s = ShopSettings::default();
        let ctx = Ctx { http: &http, cache: &cache, now: 5, rates: None, settings: &s };
        assert_eq!(fetch_wishlist(&ctx, "76561198000000000").unwrap().len(), 3);
        assert!(fetch_wishlist(&ctx, "1&x=2").is_err());
        assert!(fetch_wishlist(&ctx, "76561198000000001").is_err(), "unreachable");
        let _ = std::fs::remove_dir_all(&cache.root);
    }
}

#[cfg(test)]
mod special_art_tests {
    use super::*;

    #[test]
    fn specials_keep_the_hashed_art_of_steam() {
        let j = br#"{"specials":{"items":[{"id":5275590,"name":"Dirt Town","discounted":true,"discount_percent":20,"original_price":1000,"final_price":800,"currency":"RUB",
          "large_capsule_image":"https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/5275590/aa/capsule_616x353.jpg?t=1",
          "header_image":"https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/5275590/bb/header.jpg?t=1"},
          {"id":2,"name":"Evil","discounted":true,"discount_percent":20,"original_price":1000,"final_price":800,"currency":"RUB","header_image":"https://evil.example/store_item_assets/x.jpg"}]}}"#;
        let s = parse_specials(j);
        assert_eq!(s[0].art.len(), 2);
        assert!(s[0].art[0].contains("capsule_616x353"));
        assert!(s[1].art.is_empty(), "foreign hosts are not art");
    }
}
