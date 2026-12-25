//! Steam catalogue without any key: `IStoreQueryService/Query` pages (filters, sorts), `IStoreService/GetTagList`,
//! `featuredcategories` rows (top sellers / new / coming soon), and per-game facts through `IStoreBrowseService/GetItems`.
//!
//! Everything is cached on disk and falls back to the old answer when the network is down. Filters the service cannot do itself
//! (price cap, discount, rating, languages, Steam Deck) are applied here: a page is filled from a few batches of the service's list
//! and `next_start` points at the first raw item not looked at yet.

use super::steam::{num, raw_from, Raw};
use super::{cached_fetch, Ctx};
use crate::cache::{hash_key, Cached, TTL_PRICE};
use crate::net::enc;
use crate::offers::{country, expected_currency, steam_cc};
use crate::types::{CatalogQuery, CatalogSort, DeckFilter, RuLang, Tag};
use hex_core::Lang;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

// -- the service's undocumented numbers, mapped once --
// Found by requesting the same query with every `sort` value and checking the order of the answer (2026-12-12):
//   10 = best sellers incl. free-to-play (Dota 2, CS2 first), 21 = rating (percent positive, then review count),
//   40 = release date, newest first (41 = oldest first), 50 = discounted games first, popular ones on top.
// The service has no price sort (checked 0..75).
pub const SORT_POPULAR: u32 = 10;
pub const SORT_NEW: u32 = 40;
pub const SORT_DISCOUNT: u32 = 50;
pub const SORT_RATING: u32 = 21;

pub fn sort_code(s: CatalogSort) -> u32 {
    match s {
        CatalogSort::Popular | CatalogSort::Price => SORT_POPULAR,
        CatalogSort::New => SORT_NEW,
        CatalogSort::Discount => SORT_DISCOUNT,
        CatalogSort::Rating => SORT_RATING,
    }
}

/// Tag "Free to Play".
pub const TAG_FREE_TO_PLAY: u32 = 113;
/// Category "Full controller support" (18 = partial).
pub const CAT_FULL_CONTROLLER: u32 = 28;
pub const CAT_PARTIAL_CONTROLLER: u32 = 18;
/// The language whose support is filtered and shown (Steam `elanguage`): that of the interface, Russian in Russian and in English.
pub fn wanted_language(lang: &str) -> i64 {
    match Lang::from_tag(lang) {
        Some(Lang::De) => 1,
        Some(Lang::Fr) => 2,
        Some(Lang::Es) => 5,
        Some(Lang::PtBr) => 22,
        Some(Lang::Pl) => 12,
        Some(Lang::Tr) => 21,
        Some(Lang::Uk) => 26,
        Some(Lang::ZhCn) => 6,
        Some(Lang::Ja) => 10,
        Some(Lang::Ko) => 4,
        _ => 8,
    }
}
/// Adult tags the catalogue never shows (Sexual Content, Hentai, NSFW, Nudity).
pub const HIDDEN_TAGS: [u32; 4] = [12095, 9130, 24904, 6650];
/// Content descriptors dropped as well: 3 = adult-only sexual content, 4 = frequent nudity.
pub const HIDDEN_DESCRIPTORS: [u32; 2] = [3, 4];
/// Genre tags offered first (order = order on screen).
pub const GENRE_IDS: [u32; 16] = [19, 21, 122, 9, 599, 492, 1667, 1774, 699, 701, 1664, 1662, 1695, 1716, 1625, 1743];
/// Tags too broad to describe a game when looking for similar ones.
pub(crate) const GENERIC_TAGS: [u32; 9] = [4182, 3859, 492, 113, 493, 7481, 597, 1685, 4166];

pub const PAGE_SIZE: usize = 24;
const BATCH: u32 = 50;
const MAX_FETCHES: usize = 4;
/// Most tags a query may combine (the filter sheet caps the picker at the same number).
pub const MAX_TAGS: usize = 5;
const TTL_CATALOG: i64 = 3600;
const TTL_TAGS: i64 = 7 * 86400;
const TTL_INFO: i64 = 86400;

// -- parsed game --

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RawGame {
    pub id: u32,
    pub name: String,
    /// Position in the service's list (offset of the page + index).
    pub idx: u32,
    pub price: Option<Raw>,
    pub free: bool,
    pub score: Option<u32>,
    pub score_label: Option<String>,
    pub score_count: u64,
    pub release_at: Option<i64>,
    pub release_text: Option<String>,
    pub release_by: Option<String>,
    pub coming_soon: bool,
    /// Support of [`wanted_language`], Russian unless the interface speaks one of the newer languages.
    pub ru_interface: bool,
    pub ru_voice: bool,
    pub ru_subs: bool,
    /// `elanguage` ids with an interface translation.
    pub languages: Vec<u16>,
    /// Valve's ratings: 0 none, 1 unsupported, 2 playable, 3 verified. SteamOS on other computers has only 1 and 2, there 2 is the best.
    pub deck: u8,
    pub machine: u8,
    pub steam_os: u8,
    /// 0 none, 1 partial, 2 full.
    pub controller: u8,
    pub tags: Vec<u32>,
    pub descriptors: Vec<u32>,
    pub short_description: Option<String>,
    pub developers: Vec<String>,
    pub publishers: Vec<String>,
    pub demos: Vec<u32>,
    /// The base game of a DLC / pack (`related_items.parent_appid`): its art stands in when the add-on has none.
    pub parent_appid: Option<u32>,
    /// Set once parsed from a GetItems answer with store assets requested: an entry without art or parent is then final, not stale.
    pub assets_checked: bool,
    /// Picture URLs from the store assets, best first: header, 616x353 capsule, library hero, page background (empty: use the plain app-id paths).
    pub art: Vec<String>,
}

/// The tile picture of a game: the 616x353 capsule (it carries the logo; some headers are only murky scenery), else the first art.
pub fn tile_image(art: &[String]) -> Option<&String> {
    art.iter().find(|u| u.contains("capsule_616x353")).or_else(|| art.first())
}

const ASSET_HOST: &str = "https://shared.akamai.steamstatic.com/store_item_assets/";

/// Picture URLs of a `store_items[]` element's `assets` block (new apps keep their art under hashed paths that the plain
/// `apps/<id>/header.jpg` addresses do not serve): header, 616x353 capsule, library hero, page background.
pub fn art_urls(i: &Value) -> Vec<String> {
    let Some(a) = i.get("assets") else { return Vec::new() };
    let Some(fmt) = a.get("asset_url_format").and_then(Value::as_str).filter(|f| f.starts_with("steam/apps/") && f.contains("${FILENAME}")) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for k in ["header", "main_capsule", "library_hero", "page_background"] {
        if let Some(f) = a.get(k).and_then(Value::as_str).filter(|f| !f.is_empty() && !f.contains("..") && !f.starts_with('/')) {
            out.push(format!("{ASSET_HOST}{}", fmt.replace("${FILENAME}", f)));
        }
    }
    out
}

fn names(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.get("name").and_then(Value::as_str)).map(str::to_string).collect()).unwrap_or_default()
}

fn ids(v: Option<&Value>) -> Vec<u32> {
    v.and_then(Value::as_array).map(|a| a.iter().filter_map(|x| num(x).and_then(|n| u32::try_from(n).ok())).collect()).unwrap_or_default()
}

/// One `store_items[]` element (Query and GetItems share the shape). `None` without an id or a name.
pub fn parse_game(i: &Value, currency: &str, idx: u32, wanted: i64) -> Option<RawGame> {
    let id = u32::try_from(num(i.get("appid").or_else(|| i.get("id"))?)?).ok()?;
    let name = i.get("name")?.as_str()?.trim().to_string();
    if name.is_empty() {
        return None;
    }
    let price = i.get("best_purchase_option").and_then(|p| {
        let fin = num(p.get("final_price_in_cents")?)?;
        let initial = p.get("original_price_in_cents").and_then(num).unwrap_or(fin);
        let discount = p.get("discount_pct").and_then(num).map(|d| d.clamp(0, 100) as u32).unwrap_or(0);
        Some(Raw { currency: currency.to_string(), initial: initial.max(fin), fin, discount, ends_at: None })
    });
    let rev = i.pointer("/reviews/summary_filtered");
    let count = rev.and_then(|r| r.get("review_count")).and_then(num).unwrap_or(0).max(0) as u64;
    let pct = rev.and_then(|r| r.get("percent_positive")).and_then(num).map(|p| p.clamp(0, 100) as u32);
    let coming_soon =
        i.get("is_coming_soon").and_then(Value::as_bool).unwrap_or(false) || i.pointer("/release/is_coming_soon").and_then(Value::as_bool).unwrap_or(false);
    let langs = i.get("supported_languages").and_then(Value::as_array).cloned().unwrap_or_default();
    let ru = langs.iter().find(|l| l.get("elanguage").and_then(num) == Some(wanted));
    let flag = |l: Option<&Value>, k: &str| l.and_then(|l| l.get(k)).and_then(Value::as_bool).unwrap_or(false);
    let rating = |on: &str| i.pointer(&format!("/platforms/{on}_compat_category")).and_then(num).map_or(0, |d| d.clamp(0, 3) as u8);
    let controllers = ids(i.pointer("/categories/controller_categoryids"));
    Some(RawGame {
        id,
        name,
        idx,
        price,
        free: i.get("is_free").and_then(Value::as_bool).unwrap_or(false),
        score: pct.filter(|_| count > 0),
        score_label: rev.and_then(|r| r.get("review_score_label")).and_then(Value::as_str).map(str::to_string).filter(|s| !s.is_empty() && count > 0),
        score_count: count,
        release_at: i.pointer("/release/steam_release_date").and_then(num).filter(|&t| t > 0),
        release_text: i.pointer("/release/custom_release_date_message").and_then(Value::as_str).map(str::to_string).filter(|s| !s.is_empty()),
        release_by: super::steam::release_by(i).filter(|_| coming_soon),
        coming_soon,
        ru_interface: flag(ru, "supported"),
        ru_voice: flag(ru, "full_audio"),
        ru_subs: flag(ru, "subtitles"),
        languages: langs
            .iter()
            .filter(|l| flag(Some(l), "supported"))
            .filter_map(|l| l.get("elanguage").and_then(num).and_then(|n| u16::try_from(n).ok()))
            .collect(),
        deck: rating("steam_deck"),
        machine: rating("steam_machine"),
        steam_os: rating("steam_os"),
        controller: if controllers.contains(&CAT_FULL_CONTROLLER) {
            2
        } else if controllers.contains(&CAT_PARTIAL_CONTROLLER) {
            1
        } else {
            0
        },
        tags: i
            .get("tags")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|t| t.get("tagid").and_then(num).and_then(|n| u32::try_from(n).ok())).collect())
            .unwrap_or_else(|| ids(i.get("tagids"))),
        descriptors: ids(i.get("content_descriptorids")),
        short_description: i
            .pointer("/basic_info/short_description")
            .and_then(Value::as_str)
            .map(|s| s.replace("\r\n", "\n").trim().to_string())
            .filter(|s| !s.is_empty()),
        developers: names(i.pointer("/basic_info/developers")),
        publishers: names(i.pointer("/basic_info/publishers")),
        demos: ids(i.pointer("/related_items/demo_appid")),
        parent_appid: i.pointer("/related_items/parent_appid").and_then(num).and_then(|n| u32::try_from(n).ok()).filter(|&n| n > 0),
        art: art_urls(i),
        assets_checked: true,
    })
}

/// A Query / GetItems answer: the games, the number of raw entries read, the service's total.
pub fn parse_items(bytes: &[u8], currency: &str, base: u32, wanted: i64) -> Option<(Vec<RawGame>, u32, u64)> {
    let v: Value = serde_json::from_slice(bytes).ok()?;
    let r = v.get("response")?;
    let items = r.get("store_items").and_then(Value::as_array).cloned().unwrap_or_default();
    let raw_count = r.get("ids").and_then(Value::as_array).map(Vec::len).unwrap_or(items.len()) as u32;
    let total = r.pointer("/metadata/total_matching_records").and_then(num).unwrap_or(0).max(0) as u64;
    let games = items.iter().enumerate().filter_map(|(n, i)| parse_game(i, currency, base + n as u32, wanted)).collect();
    Some((games, raw_count, total))
}

// -- filtering --

/// The part of the query that is applied here (the rest went to the service).
pub fn passes(g: &RawGame, q: &CatalogQuery, currency: &str, hidden: &dyn Fn(&RawGame) -> bool) -> bool {
    if g.descriptors.iter().any(|d| HIDDEN_DESCRIPTORS.contains(d)) || g.tags.iter().any(|t| HIDDEN_TAGS.contains(t)) {
        return false;
    }
    if hidden(g) {
        return false;
    }
    let discount = g.price.as_ref().map_or(0, |p| p.discount);
    if discount < q.min_discount || (q.sort == CatalogSort::Discount && discount == 0) {
        return false;
    }
    if q.min_rating > 0 && !matches!(g.score, Some(s) if s >= q.min_rating && g.score_count >= 10) {
        return false;
    }
    if let Some(max) = q.max_price {
        if g.coming_soon {
            return false;
        }
        if let Some(p) = g.price.as_ref().filter(|p| p.currency == currency) {
            if p.fin > max {
                return false;
            }
        }
    }
    let ok_ru = match q.ru {
        RuLang::Any => true,
        RuLang::Interface => g.ru_interface,
        RuLang::Voice => g.ru_voice,
        RuLang::Subtitles => g.ru_subs,
    };
    let ok_deck = match q.deck {
        DeckFilter::Any => true,
        DeckFilter::Playable => g.deck >= 2,
        DeckFilter::Verified => g.deck == 3,
    };
    ok_ru && ok_deck && (!q.controller || g.controller == 2) && (!q.coming_soon || g.coming_soon)
}

// -- Query --

pub fn lang_name(lang: &str) -> &'static str {
    Lang::from_tag(lang).unwrap_or(Lang::Ru).steam()
}

pub fn currency_of(region: &str) -> &'static str {
    expected_currency(region).unwrap_or("USD")
}

fn data_request() -> Value {
    json!({"include_basic_info": true, "include_release": true, "include_reviews": true, "include_tag_count": 12,
           "include_platforms": true, "include_supported_languages": true, "include_all_purchase_options": true, "include_assets": true})
}

/// The `input_json` of one Query call (what the service itself can filter: tags, types, release state, controller category).
pub fn query_json(q: &CatalogQuery, region: &str, start: u32, count: u32) -> String {
    let mut filters = json!({"type_filters": {"include_games": true}, "tagids_exclude": HIDDEN_TAGS});
    if q.coming_soon {
        filters["coming_soon_only"] = json!(true);
    } else if q.released_only {
        filters["released_only"] = json!(true);
    }
    let mut must: Vec<Value> = q.tags.iter().take(MAX_TAGS).map(|t| json!({"tagids": [t]})).collect();
    if q.free_to_play {
        must.push(json!({"tagids": [TAG_FREE_TO_PLAY]}));
    }
    if !must.is_empty() {
        filters["tagids_must_match"] = Value::Array(must);
    }
    if q.controller {
        filters["categoryids_must_match"] = json!([{"categoryids": [CAT_FULL_CONTROLLER]}]);
    }
    // a discount filter reads the "discounted first" order, so the page fills quickly
    let sort = if q.min_discount > 0 && q.sort == CatalogSort::Popular { SORT_DISCOUNT } else { sort_code(q.sort) };
    json!({
        "query": {"start": start, "count": count, "sort": sort, "filters": filters},
        "context": {"language": lang_name(&q.lang), "country_code": country(region)},
        "data_request": data_request(),
    })
    .to_string()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Batch {
    games: Vec<RawGame>,
    raw_count: u32,
    total: u64,
}

fn batch(ctx: &Ctx, q: &CatalogQuery, region: &str, start: u32, network: bool) -> Cached<Batch> {
    let input = query_json(q, region, start, BATCH);
    let key = format!("catalog/{}", hash_key(&input));
    let c: Cached<Batch> = ctx.cache.get(&key, TTL_CATALOG, ctx.now);
    if !network || (c.value.is_some() && !c.stale) {
        return c;
    }
    let url = format!("https://api.steampowered.com/IStoreQueryService/Query/v1/?input_json={}", enc(&input));
    match ctx.http.get(&url).ok().and_then(|b| parse_items(&b, currency_of(region), start, wanted_language(&q.lang))) {
        Some((games, raw_count, total)) => {
            let b = Batch { games, raw_count, total };
            ctx.cache.put(&key, &b, ctx.now);
            ctx.cache.prune("catalog", 300);
            Cached { value: Some(b), fetched_at: ctx.now, stale: false }
        }
        None => c,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub games: Vec<RawGame>,
    pub next_start: u32,
    pub has_more: bool,
    pub total: u64,
    pub offline: bool,
    pub stale: bool,
    pub fetched_at: i64,
}

/// One page of the catalogue: up to [`PAGE_SIZE`] games that pass the filters, read from at most [`MAX_FETCHES`] batches.
/// `hidden` is the caller's own rule (owned games, "не интересует").
pub fn page(ctx: &Ctx, q: &CatalogQuery, region: &str, network: bool, hidden: &dyn Fn(&RawGame) -> bool) -> Page {
    let currency = currency_of(region);
    let mut games: Vec<RawGame> = Vec::new();
    let (mut next, mut total, mut any, mut stale, mut fetched_at) = (q.start, 0u64, false, false, 0i64);
    for _ in 0..MAX_FETCHES {
        let b = batch(ctx, q, region, next, network);
        let Some(batch) = b.value else { break };
        any = true;
        stale |= b.stale;
        fetched_at = fetched_at.max(b.fetched_at);
        total = batch.total;
        let mut full = false;
        for g in batch.games.iter().filter(|g| passes(g, q, currency, hidden)) {
            games.push(g.clone());
            if games.len() >= PAGE_SIZE {
                next = g.idx + 1;
                full = true;
                break;
            }
        }
        if !full {
            next += batch.raw_count.max(1);
        }
        if full || batch.raw_count == 0 || u64::from(next) >= total {
            break;
        }
    }
    Page { has_more: any && u64::from(next) < total, games, next_start: next, total, offline: !any, stale, fetched_at }
}

// -- tags --

pub fn parse_tags(bytes: &[u8]) -> Vec<Tag> {
    let Ok(v) = serde_json::from_slice::<Value>(bytes) else { return vec![] };
    v.pointer("/response/tags")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|t| Some(Tag { id: u32::try_from(num(t.get("tagid")?)?).ok()?, name: t.get("name")?.as_str()?.trim().to_string() }))
                .filter(|t| !t.name.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// All store tags in the UI language. Cached a week.
pub fn tag_list(ctx: &Ctx, lang: &str, network: bool) -> Cached<Vec<Tag>> {
    let url = format!("https://api.steampowered.com/IStoreService/GetTagList/v1/?language={}", lang_name(lang));
    cached_fetch(ctx, &format!("tags/{}", lang_name(lang)), TTL_TAGS, network, || ctx.http.get(&url).ok().map(|b| parse_tags(&b)).filter(|t| !t.is_empty()))
}

/// Price caps (major units) offered in the filter sheet for a currency.
pub fn price_steps(currency: &str) -> Vec<i64> {
    match currency {
        "RUB" => vec![300, 500, 1000, 2000, 3500],
        "UAH" => vec![150, 300, 600, 1200, 2000],
        "KZT" => vec![2000, 4000, 8000, 15000, 25000],
        "PLN" => vec![20, 40, 80, 150, 250],
        "BRL" | "MYR" | "ILS" | "AED" | "SAR" | "QAR" | "CNY" | "HKD" | "PEN" => vec![20, 50, 100, 150, 250],
        "JPY" => vec![500, 1000, 2000, 4000, 7000],
        "KRW" => vec![5000, 10000, 20000, 40000, 70000],
        "INR" | "PHP" | "THB" | "TWD" | "MXN" | "ZAR" | "NOK" | "UYU" => vec![200, 400, 800, 1500, 2500],
        "IDR" => vec![50000, 100000, 200000, 400000, 700000],
        "VND" => vec![100000, 200000, 400000, 800000, 1200000],
        "CLP" | "CRC" => vec![3000, 6000, 12000, 25000, 40000],
        "COP" => vec![20000, 40000, 80000, 150000, 250000],
        _ => vec![5, 10, 20, 30, 60],
    }
}

// -- featuredcategories rows --

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FeaturedItem {
    #[serde(default)]
    pub free: bool,
    pub id: u32,
    pub name: String,
    pub price: Option<Raw>,
    #[serde(default)]
    pub art: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Featured {
    pub top_sellers: Vec<FeaturedItem>,
    pub new_releases: Vec<FeaturedItem>,
    pub coming_soon: Vec<FeaturedItem>,
}

/// Steam hardware (Steam Frame, Steam Machine, controllers ...) rides in the same lists as games: no platform at all, a zero price that is not "free".
pub fn is_hardware(i: &Value) -> bool {
    let plat = ["windows_available", "mac_available", "linux_available"];
    let all_off = plat.iter().all(|k| i.get(*k).and_then(Value::as_bool) == Some(false));
    let name = i.get("name").and_then(Value::as_str).unwrap_or("").trim().to_ascii_lowercase();
    let named =
        ["steam frame", "steam machine", "steam controller", "steam deck", "steam link"].iter().any(|n| name == *n || name.starts_with(&format!("{n} ")));
    all_off || named
}

fn featured_list(v: &Value, key: &str) -> Vec<FeaturedItem> {
    let mut seen = std::collections::HashSet::new();
    v.pointer(&format!("/{key}/items"))
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter(|i| i.get("type").and_then(num).unwrap_or(0) == 0 && !is_hardware(i))
                .filter(|i| i.get("id").and_then(num).is_none_or(|id| seen.insert(id)))
                .filter_map(|i| {
                    let id = u32::try_from(num(i.get("id")?)?).ok()?;
                    let name = i.get("name")?.as_str()?.trim().to_string();
                    let price = raw_from(i, "final_price").filter(|r| r.fin > 0);
                    let free = i.get("final_price").and_then(num) == Some(0);
                    let art = ["header_image", "large_capsule_image"]
                        .iter()
                        .filter_map(|k| i.get(*k).and_then(Value::as_str))
                        .filter(|u| u.starts_with("https://") && u.contains(".steamstatic.com/"))
                        .map(str::to_string)
                        .collect();
                    (!name.is_empty()).then_some(FeaturedItem { id, name, price, free, art })
                })
                .take(12)
                .collect()
        })
        .unwrap_or_default()
}

/// Steam's Russian data sometimes has a Latin "localised" title unrelated to the game (`featuredcategories?l=russian` gives
/// 'PUKEY GODDESS SHOT TRICK' for 'Drunken Goddess Reflux'). A Latin-only Russian name that differs from the English one is
/// replaced by it.
pub fn prefer_english_name<'a>(local: &'a str, english: Option<&'a str>) -> &'a str {
    let cyr = |s: &str| s.chars().any(|c| ('\u{400}'..='\u{4FF}').contains(&c));
    match english {
        Some(en) if !en.trim().is_empty() && !cyr(local) && !local.trim().eq_ignore_ascii_case(en.trim()) => en,
        _ => local,
    }
}

pub fn parse_featured(bytes: &[u8]) -> Option<Featured> {
    let v: Value = serde_json::from_slice(bytes).ok()?;
    v.as_object()?;
    Some(Featured {
        top_sellers: featured_list(&v, "top_sellers"),
        new_releases: featured_list(&v, "new_releases"),
        coming_soon: featured_list(&v, "coming_soon"),
    })
}

/// Top sellers / new releases / coming soon for the region. Cached 6 h.
pub fn featured(ctx: &Ctx, region: &str, lang: &str, network: bool) -> Cached<Featured> {
    let cc = steam_cc(region);
    let url = format!("https://store.steampowered.com/api/featuredcategories?cc={cc}&l={}", lang_name(lang));
    cached_fetch(ctx, &format!("featured2-{cc}-{}", lang_name(lang)), TTL_PRICE, network, || {
        ctx.http.get(&url).ok().and_then(|b| parse_featured(&b)).filter(|f| !f.top_sellers.is_empty() || !f.new_releases.is_empty())
    })
}

// -- one game --

fn items_url(ids: &[u32], region: &str, lang: &str, prices: bool) -> String {
    let list: Vec<Value> = ids.iter().map(|i| json!({"appid": i})).collect();
    let mut dr = data_request();
    if !prices {
        dr["include_all_purchase_options"] = json!(false);
    }
    let input = json!({"ids": list, "context": {"language": lang_name(lang), "country_code": country(region)}, "data_request": dr}).to_string();
    format!("https://api.steampowered.com/IStoreBrowseService/GetItems/v1/?input_json={}", enc(&input))
}

/// Files kept per game cache. More than a large library or wishlist has: a pass over one must not throw out its own beginning.
const KEPT_GAMES: usize = 4000;

/// Facts of one game (cached a day). Used for the store game page.
pub fn game_info(ctx: &Ctx, appid: u32, region: &str, lang: &str, network: bool) -> Cached<RawGame> {
    let key = format!("info/{}/{appid}", lang_name(lang));
    let c: Cached<RawGame> = ctx.cache.get(&key, TTL_INFO, ctx.now);
    if !network || (c.value.is_some() && !c.stale) {
        return c;
    }
    let ask = |region: &str| {
        let bytes = ctx.http.get(&items_url(&[appid], region, lang, false)).ok()?;
        parse_items(&bytes, currency_of(region), 0, wanted_language(lang))?.0.into_iter().find(|g| g.id == appid)
    };
    let Some(mut g) = ask(region) else { return c };
    // not sold in this country: Steam sends only the name, the facts are the same everywhere
    if g.tags.is_empty() && steam_cc(region) != "US" {
        if let Some(us) = ask("US") {
            g = RawGame { price: None, ..us };
        }
    }
    ctx.cache.put(&key, &g, ctx.now);
    ctx.cache.prune("info", KEPT_GAMES);
    Cached { value: Some(g), fetched_at: ctx.now, stale: false }
}

/// Games by appid with prices (DLC, demos). Cached 6 h each; misses are fetched in one call.
pub fn games_by_id(ctx: &Ctx, wanted: &[u32], region: &str, lang: &str, network: bool) -> Vec<RawGame> {
    let cc = steam_cc(region);
    let mut out: Vec<RawGame> = Vec::new();
    let mut need: Vec<u32> = Vec::new();
    for &id in wanted {
        let c: Cached<RawGame> = ctx.cache.get(&format!("rel/{cc}/{}/{id}", lang_name(lang)), TTL_PRICE, ctx.now);
        match c.value {
            // an entry cached before store assets / parent ids were kept has neither: ask again (the cached one stays as the fallback)
            Some(g) if !c.stale && (g.assets_checked || !g.art.is_empty() || g.parent_appid.is_some()) => out.push(g),
            Some(g) => {
                need.push(id);
                out.push(g);
            }
            None => need.push(id),
        }
    }
    if network && !need.is_empty() {
        need.truncate(40);
        if let Some((games, _, _)) =
            ctx.http.get(&items_url(&need, region, lang, true)).ok().and_then(|b| parse_items(&b, currency_of(region), 0, wanted_language(lang)))
        {
            for g in games {
                ctx.cache.put(&format!("rel/{cc}/{}/{}", lang_name(lang), g.id), &g, ctx.now);
                match out.iter_mut().find(|o| o.id == g.id) {
                    Some(o) => *o = g,
                    None => out.push(g),
                }
            }
            ctx.cache.prune("rel", KEPT_GAMES);
        }
    }
    // keep the caller's order
    wanted.iter().filter_map(|id| out.iter().find(|g| g.id == *id).cloned()).collect()
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelatedIds {
    pub dlc: Vec<u32>,
    pub demos: Vec<u32>,
}

/// `appdetails?filters=basic,demos` -> DLC and demo appids.
pub fn parse_related(bytes: &[u8], appid: u32) -> Option<RelatedIds> {
    let v: Value = serde_json::from_slice(bytes).ok()?;
    let e = v.get(appid.to_string())?;
    if e.get("success").and_then(Value::as_bool) != Some(true) {
        return None;
    }
    let d = e.get("data")?;
    let demos = d
        .get("demos")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|x| num(x.get("appid")?).and_then(|n| u32::try_from(n).ok())).collect())
        .unwrap_or_default();
    Some(RelatedIds { dlc: ids(d.get("dlc")), demos })
}

pub fn related_ids(ctx: &Ctx, appid: u32, region: &str, lang: &str, network: bool) -> Cached<RelatedIds> {
    let url = format!("https://store.steampowered.com/api/appdetails?appids={appid}&cc={}&l={}&filters=basic,demos", steam_cc(region), lang_name(lang));
    cached_fetch(ctx, &format!("related/{appid}"), TTL_INFO, network, || ctx.http.get(&url).ok().and_then(|b| parse_related(&b, appid)))
}

/// Appids in a Steam search answer (`search/results?json=1`): each item has only a name and a capsule picture whose address
/// carries the appid (`.../apps/<appid>/...`). Order kept, no repeats.
pub fn parse_search_ids(bytes: &[u8]) -> Option<Vec<u32>> {
    let v: Value = serde_json::from_slice(bytes).ok()?;
    let items = v.get("items")?.as_array()?;
    let mut out = Vec::new();
    for it in items {
        let logo = it.get("logo").and_then(Value::as_str).unwrap_or("");
        let id = logo.split("/apps/").nth(1).and_then(|r| r.split('/').next()).and_then(|n| n.parse::<u32>().ok());
        if let Some(id) = id.filter(|id| *id > 0 && !out.contains(id)) {
            out.push(id);
        }
    }
    Some(out)
}

/// The games (not add-ons) a developer has on Steam, by Steam's own developer filter (the exact name as the store writes it).
pub fn developer_ids(ctx: &Ctx, developer: &str, region: &str, network: bool) -> Cached<Vec<u32>> {
    let url =
        format!("https://store.steampowered.com/search/results/?developer={}&category1=998&json=1&count=25&cc={}", enc(developer.trim()), steam_cc(region));
    cached_fetch(ctx, &format!("developer/{}", hash_key(developer)), TTL_INFO, network && !developer.trim().is_empty(), || {
        ctx.http.get(&url).ok().and_then(|b| parse_search_ids(&b))
    })
}

/// Tags that say little on their own: half the store has them (Action, Adventure, RPG, Great Soundtrack, 3D, 2D, Story Rich, Fantasy).
const BROAD_TAGS: [u32; 8] = [19, 21, 122, 1756, 4191, 3871, 1742, 1684];

/// The three most telling tags of a game: what everybody has ("Singleplayer") is skipped, broad genres only fill the gaps.
pub fn similar_tags(g: &RawGame) -> Vec<u32> {
    let usable = || g.tags.iter().copied().filter(|t| !GENERIC_TAGS.contains(t) && !HIDDEN_TAGS.contains(t));
    usable().filter(|t| !BROAD_TAGS.contains(t)).chain(usable().filter(|t| BROAD_TAGS.contains(t))).take(3).collect()
}

/// How alike two games are by their tags, 0..=1: Steam lists the most voted first, so an early tag weighs more and a broad one less.
pub fn likeness(a: &RawGame, b: &RawGame) -> f64 {
    let weights = |g: &RawGame| -> Vec<(u32, f64)> {
        let telling = g.tags.iter().filter(|t| !GENERIC_TAGS.contains(t));
        telling.enumerate().map(|(i, t)| (*t, if BROAD_TAGS.contains(t) { 0.3 } else { 1.0 } / (1.0 + i as f64 * 0.2))).collect()
    };
    let (a, b) = (weights(a), weights(b));
    let sum = |v: &[(u32, f64)]| v.iter().map(|x| x.1).sum::<f64>();
    let shared: f64 = a.iter().filter_map(|(t, w)| b.iter().find(|x| x.0 == *t).map(|x| w.min(x.1))).sum();
    let all = sum(&a) + sum(&b) - shared;
    if all > 0.0 {
        shared / all
    } else {
        0.0
    }
}

/// The name without the words of an edition: "Divinity: Original Sin - Enhanced Edition" and "Divinity: Original Sin (Classic)" are one game.
pub fn series_name(name: &str) -> String {
    const NOISE: [&str; 17] = [
        "edition",
        "enhanced",
        "definitive",
        "remastered",
        "remaster",
        "classic",
        "complete",
        "ultimate",
        "deluxe",
        "goty",
        "legacy",
        "anniversary",
        "special",
        "directors",
        "cut",
        "hd",
        "the",
    ];
    let low: String =
        name.to_lowercase().chars().filter(|c| !matches!(c, '\'' | '\u{2019}' | '™' | '®' | '©')).map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    let words: Vec<&str> = low.split_whitespace().filter(|w| !NOISE.contains(w)).collect();
    if words.is_empty() {
        low
    } else {
        words.join(" ")
    }
}

/// Worth a place in a row of suggestions: people played it and most of them liked it.
fn liked(g: &RawGame) -> bool {
    !g.coming_soon && g.score_count >= 100 && g.score.is_some_and(|s| s >= 70)
}

/// The best of `found` for a row "similar games": liked, really alike, one edition of each. Of two equally alike the better known one goes first.
pub fn rank_similar(game: &RawGame, found: Vec<RawGame>) -> Vec<RawGame> {
    let mut seen = std::collections::HashSet::from([series_name(&game.name)]);
    let known = |g: &RawGame| 0.6 + 0.4 * ((g.score_count.max(1) as f64).log10() / 5.0).min(1.0);
    let mut v: Vec<(f64, RawGame)> =
        found.into_iter().filter(liked).map(|g| (likeness(game, &g), g)).filter(|(l, _)| *l >= 0.15).map(|(l, g)| (l * known(&g), g)).collect();
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    v.into_iter().map(|x| x.1).filter(|g| seen.insert(series_name(&g.name))).take(12).collect()
}

/// The makers' other games, best known first, one edition of each. Games hardly anybody reviewed are left out; what is still to come closes the row.
pub fn rank_makers(game: Option<&RawGame>, mut found: Vec<RawGame>) -> Vec<RawGame> {
    let mut seen: std::collections::HashSet<String> = game.map(|g| series_name(&g.name)).into_iter().collect();
    const STEAMVR: u32 = 250_820; // listed as a game, but it is a tool
    found.retain(|g| g.id != STEAMVR && (g.coming_soon || g.score_count >= 50));
    found.sort_by(|a, b| a.coming_soon.cmp(&b.coming_soon).then(b.score_count.cmp(&a.score_count)));
    found.into_iter().filter(|g| seen.insert(series_name(&g.name))).take(12).collect()
}

/// Names of Steam's interface languages (ids as in `elanguage`; only the well known ones), Russian or English: for other languages the
/// page translates them itself (`langs.js`).
pub fn language_name(id: u16, lang: &str) -> Option<&'static str> {
    const NAMES: [(&str, &str); 23] = [
        ("English", "Английский"),
        ("German", "Немецкий"),
        ("French", "Французский"),
        ("Italian", "Итальянский"),
        ("Korean", "Корейский"),
        ("Spanish", "Испанский"),
        ("Chinese (simplified)", "Китайский (упр.)"),
        ("Chinese (traditional)", "Китайский (трад.)"),
        ("Russian", "Русский"),
        ("Thai", "Тайский"),
        ("Japanese", "Японский"),
        ("Portuguese", "Португальский"),
        ("Polish", "Польский"),
        ("Danish", "Датский"),
        ("Dutch", "Нидерландский"),
        ("Finnish", "Финский"),
        ("Norwegian", "Норвежский"),
        ("Swedish", "Шведский"),
        ("Hungarian", "Венгерский"),
        ("Czech", "Чешский"),
        ("Romanian", "Румынский"),
        ("Turkish", "Турецкий"),
        ("Portuguese (Brazil)", "Португальский (Бразилия)"),
    ];
    let (en, ru) = NAMES.get(usize::from(id))?;
    Some(if lang.eq_ignore_ascii_case("ru") { ru } else { en })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(id: u32, name: &str, tags: &[u32], score: u32, count: u64) -> RawGame {
        RawGame { id, name: name.into(), tags: tags.to_vec(), score: Some(score), score_count: count, ..Default::default() }
    }

    #[test]
    fn suggestions_are_alike_liked_and_one_of_a_kind() {
        let me = game(1, "Dark Tale", &[29482, 122, 4604, 1695, 4182], 90, 9000);
        let v = rank_similar(
            &me,
            vec![
                game(2, "Only a genre", &[122, 19, 21, 599, 9], 95, 90_000),
                game(3, "Close", &[29482, 4604, 122], 85, 500),
                game(4, "Close and known", &[29482, 4604, 122], 85, 50_000),
                game(5, "Disliked", &[29482, 4604, 122], 50, 50_000),
                game(6, "Nobody played it", &[29482, 4604, 122], 100, 12),
                game(7, "Dark Tale: Definitive Edition", &[29482, 122, 4604], 90, 900),
                game(8, "Close and Known - Deluxe Edition", &[29482, 4604], 85, 200),
                RawGame { coming_soon: true, ..game(9, "Not out", &[29482, 4604, 122], 90, 500) },
            ],
        );
        assert_eq!(v.iter().map(|g| g.id).collect::<Vec<_>>(), [4, 3]);
        assert!((likeness(&me, &me) - 1.0).abs() < 1e-9 && likeness(&me, &RawGame::default()) == 0.0);
    }

    #[test]
    fn makers_row_starts_with_the_best_known() {
        let v = rank_makers(
            Some(&game(1, "Saga 3", &[], 90, 9000)),
            vec![
                RawGame { coming_soon: true, ..game(2, "Saga 4", &[], 0, 0) },
                game(3, "Mobile port", &[], 100, 7),
                game(4, "Saga (Classic)", &[], 80, 300),
                game(5, "Saga - Enhanced Edition", &[], 90, 8000),
                game(6, "Saga 2", &[], 90, 20_000),
                game(7, "Saga 3: Complete Edition", &[], 90, 8000),
                game(250_820, "SteamVR", &[], 90, 80_000),
            ],
        );
        assert_eq!(v.iter().map(|g| g.id).collect::<Vec<_>>(), [6, 5, 2]);
        assert_eq!(series_name("The Classic"), "the classic", "a name of noise words alone stays");
    }
    use crate::cache::temp_cache;
    use crate::net::FakeHttp;
    use crate::types::ShopSettings;

    fn fx(name: &str) -> Vec<u8> {
        std::fs::read(format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
    }

    fn ctx<'a>(http: &'a FakeHttp, cache: &'a crate::cache::Cache, s: &'a ShopSettings, now: i64) -> Ctx<'a> {
        Ctx { http, cache, now, rates: None, settings: s }
    }

    fn none(_: &RawGame) -> bool {
        false
    }

    #[test]
    fn query_items_parse_with_prices_scores_languages_and_deck() {
        let (games, raw, total) = parse_items(&fx("steam_query.json"), "RUB", 100, 8).unwrap();
        assert_eq!((raw, total), (6, 6));
        // the unnamed entry is dropped, the others keep their raw position
        assert_eq!(games.len(), 5);
        let bg3 = &games[0];
        assert_eq!((bg3.id, bg3.name.as_str(), bg3.idx), (1086940, "Baldur's Gate 3", 100));
        assert_eq!(bg3.price.as_ref().map(|p| (p.fin, p.initial, p.discount)), Some((199900, 199900, 0)));
        assert_eq!((bg3.score, bg3.score_count), (Some(96), 771085));
        assert!(bg3.ru_interface && !bg3.ru_voice && bg3.ru_subs);
        assert_eq!((bg3.deck, bg3.controller), (3, 2));
        assert_eq!(bg3.tags[0], 122);
        let rated = |p: Value| parse_game(&json!({ "id": 7, "name": "X", "platforms": p }), "RUB", 0, 8).map(|g| (g.deck, g.steam_os, g.machine)).unwrap();
        let four =
            json!({ "steam_deck_compat_category": 1, "steam_os_compat_category": 2, "steam_frame_compat_category": 1, "steam_machine_compat_category": 3 });
        assert_eq!((rated(four), rated(json!({ "windows": true }))), ((1, 2, 3), (0, 0, 0)));
        let astro = games.iter().find(|g| g.id == 361420).unwrap();
        assert_eq!(astro.price.as_ref().map(|p| (p.fin, p.initial, p.discount)), Some((11000, 110000, 90)));
        let dota = games.iter().find(|g| g.id == 570).unwrap();
        assert!(dota.free && dota.price.is_none());
        let soon = games.iter().find(|g| g.id == 3665180).unwrap();
        assert!(soon.coming_soon && soon.score.is_none());
        assert_eq!(soon.demos, vec![3730120]);
        assert!(parse_items(b"nope", "RUB", 0, 8).is_none());
    }

    #[test]
    fn filters_apply_to_what_the_service_cannot_do() {
        let (games, _, _) = parse_items(&fx("steam_query.json"), "RUB", 0, 8).unwrap();
        let by = |id| games.iter().find(|g| g.id == id).unwrap();
        let q = |f: &dyn Fn(&mut CatalogQuery)| {
            let mut q = CatalogQuery::default();
            f(&mut q);
            q
        };
        let pass = |q: &CatalogQuery, id| passes(by(id), q, "RUB", &none);
        assert!(pass(&CatalogQuery::default(), 1086940));
        // price cap: free games and games under the cap pass, dearer ones and unreleased ones do not
        let cap = q(&|q| q.max_price = Some(50000));
        assert!(pass(&cap, 570) && pass(&cap, 361420) && !pass(&cap, 1086940) && !pass(&cap, 3665180));
        let disc = q(&|q| q.min_discount = 50);
        assert!(pass(&disc, 361420) && !pass(&disc, 1086940));
        let rate = q(&|q| q.min_rating = 90);
        assert!(pass(&rate, 1086940) && !pass(&rate, 570));
        let ru = q(&|q| q.ru = RuLang::Voice);
        assert!(!pass(&ru, 1086940));
        let subs = q(&|q| q.ru = RuLang::Subtitles);
        assert!(pass(&subs, 1086940));
        let deck = q(&|q| q.deck = DeckFilter::Verified);
        assert!(pass(&deck, 1086940) && !pass(&deck, 570));
        let pad = q(&|q| q.controller = true);
        assert!(pass(&pad, 1086940) && !pass(&pad, 570));
        // Discount sort shows only discounted games
        let d = q(&|q| q.sort = CatalogSort::Discount);
        assert!(pass(&d, 361420) && !pass(&d, 1086940));
        // the caller's own rule (owned / ignored)
        assert!(!passes(by(1086940), &CatalogQuery::default(), "RUB", &|g| g.id == 1086940));
        // adult content never passes
        let mut adult = by(1086940).clone();
        adult.descriptors = vec![3];
        assert!(!passes(&adult, &CatalogQuery::default(), "RUB", &none));
        adult.descriptors.clear();
        adult.tags = vec![12095];
        assert!(!passes(&adult, &CatalogQuery::default(), "RUB", &none));
    }

    #[test]
    fn query_json_maps_filters_and_sort_constants() {
        let mut q = CatalogQuery { tags: vec![19, 122], free_to_play: true, controller: true, sort: CatalogSort::New, ..Default::default() };
        let v: Value = serde_json::from_str(&query_json(&q, "RU", 50, 50)).unwrap();
        assert_eq!(v["query"]["sort"], SORT_NEW);
        assert_eq!(v["query"]["start"], 50);
        assert_eq!(v["query"]["filters"]["released_only"], true);
        assert_eq!(v["query"]["filters"]["tagids_must_match"], json!([{"tagids": [19]}, {"tagids": [122]}, {"tagids": [113]}]));
        assert_eq!(v["query"]["filters"]["categoryids_must_match"], json!([{"categoryids": [28]}]));
        assert_eq!(v["context"]["country_code"], "RU");
        assert_eq!(v["context"]["language"], "russian");
        assert_eq!(sort_code(CatalogSort::Popular), SORT_POPULAR);
        assert_eq!(sort_code(CatalogSort::Price), SORT_POPULAR);
        assert_eq!(sort_code(CatalogSort::Rating), SORT_RATING);
        q.coming_soon = true;
        q.sort = CatalogSort::Popular;
        q.min_discount = 30;
        q.lang = "en".into();
        let v: Value = serde_json::from_str(&query_json(&q, "EU", 0, 50)).unwrap();
        assert_eq!(v["query"]["filters"]["coming_soon_only"], true);
        assert!(v["query"]["filters"].get("released_only").is_none());
        assert_eq!(v["query"]["sort"], SORT_DISCOUNT);
        assert_eq!(v["context"]["country_code"], "DE");
        assert_eq!(v["context"]["language"], "english");
    }

    #[test]
    fn paging_fills_a_page_across_batches_and_keeps_the_cursor() {
        // 30 games per batch of which every other one passes the 50 % discount filter: two batches make 24
        let mk = |base: u32| {
            let items: Vec<Value> = (0..30)
                .map(|n| {
                    let id = base + n;
                    let d = if n % 2 == 0 { 60 } else { 0 };
                    json!({"appid": id, "name": format!("Game {id}"), "best_purchase_option": {"final_price_in_cents": "40000", "original_price_in_cents": "100000", "discount_pct": d}})
                })
                .collect();
            let ids: Vec<Value> = (0..30).map(|n| json!({"appid": base + n})).collect();
            json!({"response": {"metadata": {"total_matching_records": 500}, "ids": ids, "store_items": items}}).to_string().into_bytes()
        };
        let q = CatalogQuery { min_discount: 50, ..Default::default() };
        let http = FakeHttp::new();
        for start in [0u32, 30, 60] {
            let url = format!("https://api.steampowered.com/IStoreQueryService/Query/v1/?input_json={}", enc(&query_json(&q, "RU", start, BATCH)));
            http.map.lock().unwrap().insert(url, mk(1000 + start * 10));
        }
        let cache = temp_cache("catpage");
        let s = ShopSettings::default();
        let c = ctx(&http, &cache, &s, 1000);
        let p = page(&c, &q, "RU", true, &none);
        assert_eq!(p.games.len(), PAGE_SIZE);
        assert_eq!(http.count(), 2);
        // 15 pass in the first batch, 9 more from the second: the 24th is its 18th entry (idx 30 + 16 = 46) -> next start 47
        assert_eq!(p.games.last().unwrap().idx, 46);
        assert_eq!(p.next_start, 47);
        assert!(p.has_more && p.total == 500 && !p.offline);
        // offline with a warm cache: served from disk, marked stale after the TTL
        let c_late = ctx(&http, &cache, &s, 1000 + TTL_CATALOG + 5);
        http.map.lock().unwrap().clear();
        let p3 = page(&c_late, &q, "RU", true, &none);
        assert_eq!(p3.games.len(), PAGE_SIZE);
        assert!(p3.stale && !p3.offline);
        // nothing cached, nothing reachable: offline
        let other = CatalogQuery { tags: vec![1], ..Default::default() };
        let p4 = page(&c, &other, "RU", true, &none);
        assert!(p4.offline && p4.games.is_empty() && !p4.has_more);
        let _ = std::fs::remove_dir_all(&cache.root);
    }

    #[test]
    fn addon_keeps_its_base_game() {
        let i = json!({"appid": 3655690, "name": "ELDEN RING Tarnished Pack", "related_items": {"parent_appid": 1245620}});
        let g = parse_game(&i, "RUB", 0, 8).unwrap();
        assert_eq!((g.parent_appid, g.art.is_empty()), (Some(1245620), true));
        assert_eq!(parse_game(&json!({"appid": 5, "name": "X"}), "RUB", 0, 8).unwrap().parent_appid, None);
    }

    #[test]
    fn latin_russian_alias_gives_way_to_the_english_name() {
        assert_eq!(prefer_english_name("PUKEY GODDESS SHOT TRICK", Some("Drunken Goddess Reflux")), "Drunken Goddess Reflux");
        assert_eq!(prefer_english_name("Ведьмак 3", Some("The Witcher 3")), "Ведьмак 3");
        assert_eq!(prefer_english_name("Hades II", Some("hades ii")), "Hades II");
        assert_eq!(prefer_english_name("Hades II", None), "Hades II");
    }

    #[test]
    fn tags_featured_related_and_languages() {
        let tags = parse_tags(&fx("steam_taglist.json"));
        assert!(tags.iter().any(|t| t.id == 19 && t.name == "Экшен"));
        assert!(parse_tags(b"x").is_empty());
        let f = parse_featured(&fx("steam_featured.json")).unwrap();
        assert_eq!(f.top_sellers.len(), 2);
        assert_eq!(f.top_sellers[1].price.as_ref().map(|p| (p.fin, p.discount)), Some((161900, 40)));
        assert!(f.top_sellers[0].price.is_none(), "free game: no price");
        assert_eq!(f.new_releases.len(), 1);
        assert_eq!(f.coming_soon[0].name, "GEARSMITH");
        assert!(f.coming_soon[0].price.is_none());
        let r = parse_related(&fx("steam_related.json"), 1245620).unwrap();
        assert_eq!((r.dlc.clone(), r.demos.clone()), (vec![3655690, 2778590, 2778580], vec![3730120]));
        assert!(parse_related(&fx("steam_related.json"), 5).is_none());
        assert_eq!(language_name(8, "ru"), Some("Русский"));
        assert_eq!(language_name(8, "en"), Some("Russian"));
        assert_eq!(language_name(40, "en"), None);
        assert_eq!(price_steps("RUB")[0], 300);
        assert_eq!(similar_tags(&RawGame { tags: vec![4182, 122, 4747, 1695], ..Default::default() }), vec![4747, 1695, 122]);
    }
}

#[cfg(test)]
mod art_tests {
    use super::*;

    #[test]
    fn hashed_assets_become_urls_in_order() {
        let i = json!({"assets": {"asset_url_format": "steam/apps/7/${FILENAME}?t=1", "header": "aa/header.jpg", "main_capsule": "bb/capsule_616x353.jpg", "library_hero": "cc/library_hero.jpg", "page_background": "dd/page_bg.jpg"}});
        let a = art_urls(&i);
        assert_eq!(a.len(), 4);
        assert_eq!(a[0], "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/7/aa/header.jpg?t=1");
        assert!(a[2].ends_with("cc/library_hero.jpg?t=1"));
        assert!(art_urls(&json!({"assets": {"asset_url_format": "http://evil/${FILENAME}", "header": "x"}})).is_empty());
        assert!(art_urls(&json!({"assets": {"asset_url_format": "steam/apps/7/${FILENAME}", "header": "../x"}})).is_empty());
        assert!(art_urls(&json!({})).is_empty());
        assert!(tile_image(&a).unwrap().ends_with("bb/capsule_616x353.jpg?t=1"));
        assert!(tile_image(&[]).is_none());
    }
}

#[cfg(test)]
mod hardware_tests {
    use super::*;

    #[test]
    fn hardware_is_dropped_and_rows_are_deduped() {
        let j = br#"{"top_sellers":{"items":[
          {"id":1,"type":0,"name":"Steam Frame","final_price":0,"windows_available":false,"mac_available":false,"linux_available":false},
          {"id":2,"type":0,"name":"Steam Machine","final_price":0},
          {"id":3,"type":0,"name":"Game A","final_price":10000,"windows_available":true,"mac_available":false,"linux_available":false},
          {"id":3,"type":0,"name":"Game A","final_price":10000,"windows_available":true},
          {"id":4,"type":0,"name":"Free Game","final_price":0,"windows_available":true}]}}"#;
        let f = parse_featured(j).unwrap();
        let names: Vec<&str> = f.top_sellers.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["Game A", "Free Game"]);
        assert!(f.top_sellers[1].free && !f.top_sellers[0].free);
    }

    #[test]
    fn developer_search_answer_gives_appids() {
        let j = br#"{"desc":"","items":[{"name":"ELDEN RING","logo":"https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/1245620/capsule_sm_120.jpg?t=1"},
            {"name":"DARK SOULS III","logo":"https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/374320/capsule_sm_120.jpg"},
            {"name":"again","logo":"https://x/apps/374320/a.jpg"},{"name":"no picture"}]}"#;
        assert_eq!(parse_search_ids(j), Some(vec![1245620, 374320]));
        assert_eq!(parse_search_ids(b"{}"), None);
    }
}
