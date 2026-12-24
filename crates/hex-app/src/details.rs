//! Steam store details for the game page's second screen: description, trailers, screenshots, reviews, download size.
//!
//! Fetched lazily through the allow-listed `HttpFetcher` and cached as JSON under `<data>/store-cache/`
//! (24 h, reviews 6 h). HTML from Steam never reaches the UI: descriptions are reduced to plain-text paragraphs.

use crate::state::AppState;
use hex_store::steamart::{appid_for, steam_titles, Fetcher, HttpFetcher};
use hex_store::suggest::With;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter, Manager};

pub(crate) const DETAILS_TTL: i64 = 24 * 3600;
const REVIEWS_TTL: i64 = 6 * 3600;

// ------------------------------------------------------------------ output types

#[derive(Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Movie {
    pub id: u64,
    pub name: String,
    pub thumbnail: Option<String>,
    pub mp4: Option<String>,
    pub webm: Option<String>,
    pub hls: Option<String>,
    /// DASH (H.264) manifest. Steam serves this instead of mp4/webm now.
    pub dash: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Shot {
    pub thumb: String,
    pub full: String,
}

#[derive(Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct GameDetails {
    pub appid: Option<u32>,
    pub has_data: bool,
    pub short_description: String,
    pub about: Vec<String>,
    pub developers: Vec<String>,
    pub publishers: Vec<String>,
    pub release_date: String,
    pub genres: Vec<String>,
    pub movies: Vec<Movie>,
    pub screenshots: Vec<Shot>,
    pub size_bytes: Option<u64>,
    /// Where the facts come from: "steam", "riot", "wikipedia", "epic" or "gog". All but "steam" are shown with a credit line.
    pub source: String,
}

#[derive(Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ReviewItem {
    pub text: String,
    pub up: bool,
    pub hours: u64,
}

#[derive(Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Reviews {
    pub has_data: bool,
    pub score_desc: String,
    /// Steam `review_score` 0-9 (0 = too few reviews to rate); the UI words it in the interface language.
    pub score: u32,
    pub positive_pct: Option<u32>,
    pub total: u64,
    pub items: Vec<ReviewItem>,
}

// ------------------------------------------------------------------ HTML -> text

fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest.find(';').filter(|e| *e <= 10);
        let decoded = end.and_then(|e| {
            let name = &rest[1..e];
            let ch = match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some(' '),
                "mdash" => Some('\u{2014}'),
                "ndash" => Some('\u{2013}'),
                "hellip" => Some('\u{2026}'),
                n if n.starts_with("#x") || n.starts_with("#X") => u32::from_str_radix(&n[2..], 16).ok().and_then(char::from_u32),
                n if n.starts_with('#') => n[1..].parse::<u32>().ok().and_then(char::from_u32),
                _ => None,
            };
            ch.map(|c| (c, e))
        });
        match decoded {
            Some((c, e)) => {
                out.push(c);
                rest = &rest[e + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Steam HTML to plain paragraphs. Block tags and `<br>` become paragraph breaks, `<script>` and `<style>` content is
/// removed, entities are decoded and no other markup survives.
pub fn html_to_paragraphs(html: &str) -> Vec<String> {
    let mut text = String::with_capacity(html.len());
    let mut i = 0;
    let b = html.as_bytes();
    while i < b.len() {
        if b[i] == b'<' {
            let Some(rel) = html[i..].find('>') else { break };
            let raw = html[i + 1..i + rel].trim();
            let closing = raw.starts_with('/');
            let tag = raw.trim_start_matches('/').to_ascii_lowercase();
            let name: String = tag.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
            i += rel + 1;
            if (name == "script" || name == "style") && !html[..i].ends_with("/>") && !closing {
                let close = format!("</{name}");
                let low = html[i..].to_ascii_lowercase();
                i = low.find(&close).map_or(b.len(), |p| i + p);
                continue;
            }
            match name.as_str() {
                "br" | "p" | "div" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "ul" | "ol" | "table" | "tr" | "hr" => text.push('\n'),
                "li" => text.push_str("\n\u{2022} "),
                _ => {}
            }
        } else {
            let next = html[i..].find('<').map(|p| i + p).unwrap_or(b.len());
            text.push_str(&html[i..next]);
            i = next;
        }
    }
    let text = decode_entities(&text);
    text.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|l| !l.is_empty() && l != "\u{2022}").collect()
}

/// Review text with whitespace collapsed and BBCode tags (`[h1]`, `[/b]`, `[url=...]`) dropped, clipped to `max` characters.
pub fn clean_review(s: &str, max: usize) -> String {
    const TAGS: [&str; 14] = ["h1", "h2", "h3", "b", "i", "u", "s", "url", "list", "quote", "spoiler", "code", "olist", "hr"];
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('[') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        if let Some(e) = tail.find(']').filter(|e| *e <= 80) {
            let inner = tail[1..e].trim_start_matches('/').to_lowercase();
            let name = inner.split(['=', ' ']).next().unwrap_or("");
            if TAGS.contains(&name) || tail[1..e] == *"*" || name == "img" {
                out.push(' ');
                rest = &tail[e + 1..];
                continue;
            }
        }
        out.push('[');
        rest = &tail[1..];
    }
    out.push_str(rest);
    let flat = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max {
        return flat;
    }
    let cut: String = flat.chars().take(max).collect();
    let cut = cut.rsplit_once(' ').map(|(a, _)| a.to_string()).unwrap_or(cut);
    format!("{}\u{2026}", cut.trim_end_matches(|c: char| ",.;:!? ".contains(c)))
}

// ------------------------------------------------------------------ size from requirements

fn to_bytes(value: f64, unit: &str) -> Option<u64> {
    let mul = match unit {
        "tb" | "to" | "\u{442}\u{431}" => 1024f64.powi(4),
        "gb" | "go" | "\u{433}\u{431}" => 1024f64.powi(3),
        "mb" | "mo" | "\u{43c}\u{431}" => 1024f64.powi(2),
        _ => return None,
    };
    let v = value * mul;
    (1.0..1e15).contains(&v).then_some(v as u64)
}

/// Number + unit right after a storage label. Handles "50 GB", "50GB", "50,5 ГБ", "1 TB".
pub(crate) fn number_with_unit(s: &str) -> Option<u64> {
    let chars: Vec<char> = s.chars().take(60).collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_digit() {
            let mut j = i;
            while j < chars.len() && (chars[j].is_ascii_digit() || chars[j] == '.' || chars[j] == ',') {
                j += 1;
            }
            let num: String = chars[i..j].iter().collect::<String>().trim_end_matches(['.', ',']).replace(',', ".");
            let mut k = j;
            while k < chars.len() && chars[k] == ' ' {
                k += 1;
            }
            let unit: String = chars[k..].iter().take_while(|c| c.is_alphabetic() && !matches!(c, '\u{3040}'..='\u{9fff}' | '\u{ac00}'..='\u{d7a3}')).collect();
            if let Some(b) = num.parse::<f64>().ok().and_then(|v| to_bytes(v, &unit)) {
                return Some(b);
            }
            i = j.max(i + 1);
        } else {
            i += 1;
        }
    }
    None
}

/// "Storage: 50 GB available space" and friends (English and Russian labels) -> bytes.
pub fn storage_bytes(html: &str) -> Option<u64> {
    const LABELS: [&str; 23] = [
        "miejsce na dysku",
        "depolama",
        "\u{43c}\u{456}\u{441}\u{446}\u{435} \u{43d}\u{430} \u{434}\u{438}\u{441}\u{43a}\u{443}", // місце на диску
        "speicherplatz",
        "espace disque",
        "almacenamiento",
        "armazenamento",
        "存储空间",
        "ストレージ",
        "저장 공간",
        "저장공간",
        "storage",
        "hard drive",
        "hard disk space",
        "hard disk",
        "disk space",
        "hdd space",
        "hdd",
        "free space",
        "\u{43c}\u{435}\u{441}\u{442}\u{43e} \u{43d}\u{430} \u{434}\u{438}\u{441}\u{43a}\u{435}", // место на диске
        "\u{43d}\u{430} \u{436}\u{435}\u{441}\u{442}\u{43a}\u{43e}\u{43c} \u{434}\u{438}\u{441}\u{43a}\u{435}", // на жестком диске
        "\u{434}\u{438}\u{441}\u{43a}\u{43e}\u{432}\u{43e}\u{435} \u{43f}\u{440}\u{43e}\u{441}\u{442}\u{440}\u{430}\u{43d}\u{441}\u{442}\u{432}\u{43e}", // дисковое пространство
        "\u{441}\u{432}\u{43e}\u{431}\u{43e}\u{434}\u{43d}\u{43e}\u{435} \u{43c}\u{435}\u{441}\u{442}\u{43e}", // свободное место
    ];
    for line in html_to_paragraphs(html) {
        let low = line.to_lowercase().replace('\u{451}', "\u{435}");
        for l in LABELS {
            if let Some(p) = low.find(l) {
                let after = &low[p + l.len()..];
                if let Some(b) = number_with_unit(after) {
                    return Some(b);
                }
            }
        }
    }
    None
}

fn requirements_size(data: &Value) -> Option<u64> {
    let req = data.get("pc_requirements")?;
    ["minimum", "recommended"].iter().find_map(|k| req.get(k).and_then(Value::as_str).and_then(storage_bytes))
}

// ------------------------------------------------------------------ parsing of API answers

fn strs(v: Option<&Value>, key: &str) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|x| if key.is_empty() { x.as_str() } else { x.get(key).and_then(Value::as_str) }).map(str::to_string).collect())
        .unwrap_or_default()
}

/// Only https URLs on Steam's own hosts reach the UI.
fn steam_url(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str).filter(|u| hex_store::steamart::url_allowed(u)).map(str::to_string)
}

fn movie_url(m: &Value, key: &str) -> Option<String> {
    let o = m.get(key)?;
    steam_url(o.get("max")).or_else(|| steam_url(o.get("480"))).or_else(|| steam_url(Some(o)))
}

/// Parses an `appdetails` answer (the whole `{"<appid>": {"success", "data"}}` object).
pub fn parse_details(appid: u32, body: &Value) -> GameDetails {
    let data = body.get(appid.to_string()).filter(|e| e.get("success").and_then(Value::as_bool) == Some(true)).and_then(|e| e.get("data"));
    let Some(d) = data else { return GameDetails { appid: Some(appid), ..Default::default() } };
    let text = |k: &str| d.get(k).and_then(Value::as_str).unwrap_or("");
    let about_html = if text("about_the_game").is_empty() { text("detailed_description") } else { text("about_the_game") };
    let about: Vec<String> = html_to_paragraphs(about_html).into_iter().take(40).collect();
    let movies = d
        .get("movies")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|m| Movie {
                    id: m.get("id").and_then(Value::as_u64).unwrap_or(0),
                    name: m.get("name").and_then(Value::as_str).unwrap_or("").to_string(),
                    thumbnail: steam_url(m.get("thumbnail")),
                    mp4: movie_url(m, "mp4"),
                    webm: movie_url(m, "webm"),
                    hls: steam_url(m.get("hls_h264")),
                    dash: steam_url(m.get("dash_h264")),
                })
                .filter(|m| m.mp4.is_some() || m.webm.is_some() || m.hls.is_some() || m.dash.is_some())
                .take(8)
                .collect()
        })
        .unwrap_or_default();
    let screenshots = d
        .get("screenshots")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|s| {
                    let thumb = steam_url(s.get("path_thumbnail"))?;
                    Some(Shot { full: steam_url(s.get("path_full")).unwrap_or_else(|| thumb.clone()), thumb })
                })
                .take(12)
                .collect()
        })
        .unwrap_or_default();
    GameDetails {
        appid: Some(appid),
        has_data: true,
        short_description: html_to_paragraphs(text("short_description")).join(" "),
        about,
        developers: strs(d.get("developers"), ""),
        publishers: strs(d.get("publishers"), ""),
        release_date: d.get("release_date").and_then(|r| r.get("date")).and_then(Value::as_str).unwrap_or("").to_string(),
        genres: strs(d.get("genres"), "description"),
        movies,
        screenshots,
        size_bytes: requirements_size(d),
        source: "steam".into(),
    }
}

pub fn parse_reviews(body: &Value) -> Reviews {
    if body.get("success").and_then(Value::as_i64) != Some(1) {
        return Reviews::default();
    }
    let s = body.get("query_summary");
    let n = |k: &str| s.and_then(|s| s.get(k)).and_then(Value::as_u64).unwrap_or(0);
    let (pos, neg) = (n("total_positive"), n("total_negative"));
    let total = if n("total_reviews") > 0 { n("total_reviews") } else { pos + neg };
    let items: Vec<ReviewItem> = body
        .get("reviews")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|r| {
                    let text = clean_review(r.get("review").and_then(Value::as_str)?, 600);
                    if text.is_empty() {
                        return None;
                    }
                    let mins = r.get("author").and_then(|a| a.get("playtime_forever")).and_then(Value::as_u64).unwrap_or(0);
                    Some(ReviewItem { text, up: r.get("voted_up").and_then(Value::as_bool).unwrap_or(false), hours: mins / 60 })
                })
                .take(10)
                .collect()
        })
        .unwrap_or_default();
    Reviews {
        has_data: total > 0 || !items.is_empty(),
        score_desc: s.and_then(|s| s.get("review_score_desc")).and_then(Value::as_str).unwrap_or("").to_string(),
        score: n("review_score").min(9) as u32,
        positive_pct: (pos + neg > 0).then(|| ((pos * 100 + (pos + neg) / 2) / (pos + neg)) as u32),
        total,
        items,
    }
}

// ------------------------------------------------------------------ disk cache + fetch

pub(crate) fn now() -> i64 {
    hex_store::now_unix()
}

pub(crate) fn read_cache(path: &Path, ttl: i64, allow_stale: bool) -> Option<Value> {
    let w: Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    let at = w.get("fetchedAt")?.as_i64()?;
    // A timestamp in the future (clock set ahead, then corrected) is not fresh, or it would freeze the entry for months.
    (allow_stale || (0..ttl).contains(&(now() - at))).then(|| w.get("body").cloned()).flatten()
}

pub(crate) fn write_cache(path: &Path, body: &Value) {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let wrapped = serde_json::json!({ "fetchedAt": now(), "body": body });
    // Unique temp name, so two writers of the same entry never share (and corrupt) one file.
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = path.with_extension(format!("{}-{seq}.tmp", std::process::id()));
    if std::fs::write(&tmp, wrapped.to_string()).is_ok() && std::fs::rename(&tmp, path).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

/// The language of a request in Steam's words; the page sends exactly these.
pub(crate) fn safe_lang(l: &str) -> &'static str {
    hex_core::Lang::from_tag(l).unwrap_or_default().steam()
}

/// One lock per cache file, so a second caller for the same file waits for the first and then reads its result.
fn in_flight(path: &Path) -> std::sync::Arc<std::sync::Mutex<()>> {
    type Map = std::collections::HashMap<PathBuf, std::sync::Arc<std::sync::Mutex<()>>>;
    static MAP: std::sync::Mutex<Option<Map>> = std::sync::Mutex::new(None);
    let mut g = MAP.lock().unwrap_or_else(|e| e.into_inner());
    let m = g.get_or_insert_with(Map::new);
    m.retain(|_, v| std::sync::Arc::strong_count(v) > 1); // entries nobody holds any more
    m.entry(path.to_path_buf()).or_default().clone()
}

pub(crate) fn cached_json(path: PathBuf, ttl: i64, url: &str) -> Result<Value, String> {
    if let Some(v) = read_cache(&path, ttl, false) {
        return Ok(v);
    }
    let slot = in_flight(&path);
    let _turn = slot.lock().unwrap_or_else(|e| e.into_inner());
    // The caller that held the slot before us may have filled the cache.
    if let Some(v) = read_cache(&path, ttl, false) {
        return Ok(v);
    }
    let fetched = HttpFetcher::new().and_then(|f| f.get_url(url).map_err(|e| format!("{e:?}")));
    match fetched.and_then(|b| serde_json::from_slice::<Value>(&b).map_err(|e| e.to_string())) {
        Ok(v) => {
            write_cache(&path, &v);
            Ok(v)
        }
        Err(e) => read_cache(&path, ttl, true).ok_or(e),
    }
}

pub(crate) fn resolve_appid(app: &AppHandle, id: &str) -> Option<u32> {
    let state = app.state::<AppState>();
    let st = state.store.lock().ok()?;
    if let Some(n) = id.strip_prefix("steam:") {
        return n.parse::<u32>().ok().filter(|n| *n > 0);
    }
    // a link of an emulated game is for its pictures: requirements, trophies and updates of the PC version are not about it
    if hex_store::group::own_tile(id) {
        return None;
    }
    let title = st.game(id)?.title;
    appid_of_title(st, id, &title)
}

/// [`details_appid`] for work after a game: the view does not matter, and nobody is asked, so no title leaves this computer.
pub(crate) fn known_appid(app: &AppHandle, id: &str) -> Option<u32> {
    let state = app.state::<AppState>();
    let st = state.store.lock().ok()?;
    if let Some(n) = id.strip_prefix("steam:") {
        return n.parse::<u32>().ok().filter(|n| *n > 0);
    }
    let title = st.any_game(id).filter(|_| !hex_store::group::own_tile(id))?.title;
    appid_of_title(st, id, &title).or_else(|| if on_steam_too(id) { crate::gamelookup::steam_appid(&cache_dir(app)?, None, &title) } else { None })
}

fn appid_of_title(st: std::sync::MutexGuard<'_, hex_store::Store>, id: &str, title: &str) -> Option<u32> {
    // The title map costs O(library), so it is rebuilt only after the library changed.
    static TITLES: std::sync::Mutex<Option<(u64, std::sync::Arc<std::collections::BTreeMap<String, u32>>)>> = std::sync::Mutex::new(None);
    let rev = st.revision();
    let cached = TITLES.lock().ok().and_then(|c| c.as_ref().filter(|(r, _)| *r == rev).map(|(_, m)| m.clone()));
    let titles = match cached {
        Some(m) => m,
        None => {
            let m = std::sync::Arc::new(steam_titles(&st));
            if let Ok(mut c) = TITLES.lock() {
                *c = Some((rev, m.clone()));
            }
            m
        }
    };
    drop(st);
    appid_for(id, title, &titles)
}

pub(crate) fn cache_dir(app: &AppHandle) -> Option<PathBuf> {
    let state = app.state::<AppState>();
    let st = state.store.lock().ok()?;
    Some(st.paths().root.join("store-cache"))
}

/// The Steam app id for the game page: the library's own, else a Steam store search by title for Epic, EA, Ubisoft, GOG and Xbox
/// games (cached in `gamelookup`).
pub(crate) fn details_appid(app: &AppHandle, id: &str) -> Option<u32> {
    if let Some(a) = resolve_appid(app, id) {
        return Some(a);
    }
    if !on_steam_too(id) {
        return None;
    }
    let title = game_title(app, id)?;
    let dir = cache_dir(app)?;
    let gated = crate::extras::http().map(|h| crate::extras::Gated { http: h, gate: crate::extras::gate("steam") });
    crate::gamelookup::steam_appid(&dir, gated.as_ref().map(|g| g as &dyn hex_shop::net::Http), &title)
}

/// Only these stores mostly overlap with Steam. Battle.net, Riot and own launchers keep their own pages.
fn on_steam_too(id: &str) -> bool {
    matches!(id.split(':').next(), Some("epic" | "ea" | "ubisoft" | "gog" | "xbox"))
}

/// Steam's own answer about an app, as the game page keeps it.
pub(crate) fn steam_page(app: &AppHandle, appid: u32, lang: &str) -> Result<Value, String> {
    let sl = safe_lang(lang);
    let url = format!("https://store.steampowered.com/api/appdetails?appids={appid}&l={sl}");
    cached_json(cache_dir(app).ok_or("store unavailable")?.join(format!("{appid}-{sl}.json")), DETAILS_TTL, &url)
}

fn game_title(app: &AppHandle, id: &str) -> Option<String> {
    let state = app.try_state::<AppState>()?;
    let st = state.store.lock().ok()?;
    st.game(id).map(|g| g.title)
}

fn details_blocking(app: &AppHandle, id: &str, lang: &str) -> Result<GameDetails, String> {
    // Riot games are not on Steam, so the official site describes them, also when another store lists one (Epic's VALORANT).
    if crate::riotinfo::handles(id) {
        return crate::riotinfo::details(&cache_dir(app).ok_or("store unavailable")?, id, lang);
    }
    let title = game_title(app, id);
    if let Some(p) = title.as_deref().and_then(hex_sources::riot::product_for_title) {
        return crate::riotinfo::details(&cache_dir(app).ok_or("store unavailable")?, &format!("riot:{p}.live"), lang);
    }
    let dir = cache_dir(app).ok_or("store unavailable")?;
    if let Some(appid) = details_appid(app, id) {
        let body = steam_page(app, appid, lang)?;
        let d = parse_details(appid, &body);
        if d.has_data {
            return Ok(d);
        }
    }
    let Some(title) = title else { return Ok(GameDetails::default()) };
    // Not on Steam (or no longer): try Wikipedia and Wikidata by title, also without the edition name
    // ("... Celebration Edition" has no article of its own).
    for t in crate::gamelookup::title_variants(&title) {
        let d = crate::wikiinfo::details(&dir, &t, lang);
        if d.has_data {
            return Ok(d);
        }
    }
    // Last resort: the game's own store catalogue (Epic, GOG).
    let http = crate::extras::http().map(|h| h as &dyn hex_shop::net::Http);
    Ok(crate::gamelookup::store_catalog(&dir, http, id, &title, hex_core::Lang::from_tag(lang).unwrap_or_default()).filter(|d| d.has_data).unwrap_or_default())
}

fn reviews_blocking(app: &AppHandle, id: &str, lang: &str) -> Result<Reviews, String> {
    let Some(appid) = details_appid(app, id) else { return Ok(Reviews::default()) };
    let dir = cache_dir(app).ok_or("store unavailable")?;
    let lang = safe_lang(lang);
    let url = format!("https://store.steampowered.com/appreviews/{appid}?json=1&language={lang}&num_per_page=10&purchase_type=all&filter=summary");
    let body = cached_json(dir.join(format!("{appid}-reviews-{lang}.json")), REVIEWS_TTL, &url)?;
    Ok(parse_reviews(&body))
}

// ------------------------------------------------------------------ library genres (cached appdetails only)

/// A library tile that has a Steam app behind it.
struct LibApp {
    id: String,
    appid: u32,
    installed: bool,
    hidden: bool,
}

fn library_appids(app: &AppHandle) -> Vec<LibApp> {
    let state = app.state::<AppState>();
    let Ok(st) = state.store.lock() else { return Vec::new() };
    apps_of(&st)
}

fn apps_of(st: &hex_store::Store) -> Vec<LibApp> {
    let titles = steam_titles(st);
    st.games()
        .into_iter()
        .filter(|g| !hex_store::group::own_tile(&g.id)) // see `resolve_appid`
        .filter_map(|g| appid_for(&g.id, &g.title, &titles).map(|appid| LibApp { appid, installed: g.installed, hidden: g.hidden, id: g.id }))
        .collect()
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Genre {
    /// Steam store genre id (1 Action, 3 RPG, ...).
    pub id: u32,
    pub name: String,
}

/// What the picker and the filters need of a cached `appdetails` answer.
#[derive(Debug, Clone, PartialEq)]
struct Facts {
    genres: Option<Vec<Genre>>,
    /// Several players and no way to play alone.
    online: bool,
    with: Option<With>,
    good: crate::goodfor::GoodFor,
}

type GenreMemo = std::collections::HashMap<std::path::PathBuf, ((std::time::SystemTime, u64), Option<Facts>)>;
static GENRE_MEMO: std::sync::Mutex<Option<GenreMemo>> = std::sync::Mutex::new(None);

/// Genres from an already cached `appdetails` answer (any age), never from the network. A file is parsed again only when
/// its modification time or size changed.
pub(crate) fn cached_genres(dir: &Path, appid: u32, lang: &str) -> Option<Vec<Genre>> {
    cached_facts(dir, appid, lang)?.genres
}

fn cached_facts(dir: &Path, appid: u32, lang: &str) -> Option<Facts> {
    let path = dir.join(format!("{appid}-{lang}.json"));
    let key = std::fs::metadata(&path).ok().and_then(|m| m.modified().ok().map(|t| (t, m.len())));
    let Some(key) = key else { return parse_facts(dir, appid, lang) };
    if let Ok(g) = GENRE_MEMO.lock() {
        if let Some((k, v)) = g.as_ref().and_then(|m| m.get(&path)) {
            if *k == key {
                return v.clone();
            }
        }
    }
    let v = parse_facts(dir, appid, lang);
    if let Ok(mut g) = GENRE_MEMO.lock() {
        g.get_or_insert_with(Default::default).insert(path, (key, v.clone()));
    }
    v
}

fn parse_facts(dir: &Path, appid: u32, lang: &str) -> Option<Facts> {
    let body = read_cache(&dir.join(format!("{appid}-{lang}.json")), 0, true)?;
    let data = body.get(appid.to_string())?.get("data")?;
    let list = data.get("genres").and_then(Value::as_array);
    let genres = list.map(|l| {
        l.iter()
            .filter_map(|g| {
                let id = g.get("id").and_then(|x| x.as_str().and_then(|s| s.parse().ok()).or_else(|| x.as_u64().map(|n| n as u32)))?;
                let name = g.get("description").and_then(Value::as_str)?.trim().to_string();
                (!name.is_empty()).then_some(Genre { id, name })
            })
            .collect()
    });
    // categories: 1 multiplayer, 20 MMO, 36 and 49 PvP, 47 PvP in the home network; 2 single player; 9, 38 and 48 co-op; 24, 37 and 39 at one screen
    let has = |ids: &[u64]| {
        data.get("categories").and_then(Value::as_array).into_iter().flatten().any(|c| c.get("id").and_then(Value::as_u64).is_some_and(|i| ids.contains(&i)))
    };
    let with = if has(&[24, 37, 39]) {
        Some(With::Local)
    } else if has(&[9, 38, 48]) {
        Some(With::Coop)
    } else {
        has(&[1, 20, 36, 47, 49]).then_some(With::Online)
    };
    Some(Facts { genres, online: has(&[1, 20, 36, 49]) && !has(&[2]), with, good: crate::goodfor::read(data, lang) })
}

/// Genres per game id, from the disk cache only (the library filter). Games without a cache entry are absent.
#[tauri::command]
pub async fn library_genres(app: AppHandle, lang: String) -> Result<std::collections::BTreeMap<String, Vec<Genre>>, String> {
    tauri::async_runtime::spawn_blocking(move || genres_by_id(&app, &lang)).await.map_err(|e| e.to_string())
}

pub(crate) fn genres_by_id(app: &AppHandle, lang: &str) -> std::collections::BTreeMap<String, Vec<Genre>> {
    let mut out = std::collections::BTreeMap::new();
    let Some(dir) = cache_dir(app) else { return out };
    let lang = safe_lang(lang);
    for LibApp { id, appid, .. } in library_appids(app) {
        if let Some(g) = cached_genres(&dir, appid, lang).filter(|g| !g.is_empty()) {
            out.insert(id, g);
        }
    }
    out
}

/// What the library filter "Good for" goes by, from the disk cache only. Games nothing is known about are absent.
pub(crate) fn good_for_by_id(app: &AppHandle, lang: &str) -> std::collections::BTreeMap<String, crate::goodfor::GoodFor> {
    let Some(dir) = cache_dir(app) else { return Default::default() };
    let lang = safe_lang(lang);
    let facts = |a: LibApp| cached_facts(&dir, a.appid, lang).map(|f| (a.id, f.good));
    let mut out: std::collections::BTreeMap<_, _> = library_appids(app).into_iter().filter_map(facts).filter(|(_, g)| *g != Default::default()).collect();
    // no page of Steam says it, and it is known all the same
    for (id, works) in crate::goodfor::by_source(app) {
        out.entry(id).or_default().offline = Some(works);
    }
    out
}

/// Library games that can be played with others, as far as the disk cache tells, and whether that is the only way.
pub(crate) fn with_others(app: &AppHandle, lang: &str) -> std::collections::BTreeMap<String, (With, bool)> {
    let Some(dir) = cache_dir(app) else { return Default::default() };
    let lang = safe_lang(lang);
    let facts = |a: LibApp| cached_facts(&dir, a.appid, lang).and_then(|f| Some((a.id, (f.with?, f.online))));
    library_appids(app).into_iter().filter_map(facts).collect()
}

/// Which systems a Steam app runs on (`appdetails.platforms`), plus how well its Windows build runs under Wine
/// (ProtonDB tier: `platinum`, `gold`, `silver`, `bronze`, `borked`), the best hint for CrossOver.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct Platforms {
    pub windows: bool,
    pub mac: bool,
    pub linux: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wine: Option<String>,
}

const PROTON_TTL: i64 = 7 * 24 * 3600;
const WINE_TIERS: [&str; 5] = ["platinum", "gold", "silver", "bronze", "borked"];

/// ProtonDB tier from a summary (`tier`, or `trendingTier` when that is newer and known).
fn parse_tier(v: &Value) -> Option<String> {
    let t = v.get("trendingTier").or_else(|| v.get("tier")).and_then(Value::as_str)?.to_ascii_lowercase();
    WINE_TIERS.contains(&t.as_str()).then_some(t)
}

/// The cached ProtonDB tier of a Steam app (`<appid>-proton.json`, "no reports" is cached too). With `network`, a missing or
/// week-old entry is fetched from the public summary.
pub(crate) fn proton_tier(dir: &Path, appid: u32, network: bool) -> Option<String> {
    let path = dir.join(format!("{appid}-proton.json"));
    if let Some(v) = read_cache(&path, PROTON_TTL, !network) {
        return parse_tier(&v);
    }
    if !network {
        return None;
    }
    let url = format!("https://www.protondb.com/api/v1/reports/summaries/{appid}.json");
    match HttpFetcher::new().map_err(hex_store::steamart::FetchError::Net).and_then(|f| f.get_url(&url)) {
        Ok(b) => {
            let v: Value = serde_json::from_slice(&b).unwrap_or(Value::Null);
            write_cache(&path, &v);
            parse_tier(&v)
        }
        Err(hex_store::steamart::FetchError::NotFound) => {
            write_cache(&path, &serde_json::json!({}));
            None
        }
        Err(_) => read_cache(&path, PROTON_TTL, true).and_then(|v| parse_tier(&v)),
    }
}

fn parse_platforms(body: &Value, appid: u32) -> Option<Platforms> {
    let p = body.get(appid.to_string())?.get("data")?.get("platforms")?;
    let b = |k: &str| p.get(k).and_then(Value::as_bool).unwrap_or(false);
    Some(Platforms { windows: b("windows"), mac: b("mac"), linux: b("linux"), wine: None })
}

type PlatMemo = std::collections::HashMap<std::path::PathBuf, ((std::time::SystemTime, u64), Option<Platforms>)>;
static PLAT_MEMO: std::sync::Mutex<Option<PlatMemo>> = std::sync::Mutex::new(None);

/// Steam's kept answer about an app in any language and of any age, for what does not depend on the language.
pub(crate) fn any_page(dir: &Path, appid: u32, lang: &str) -> Option<Value> {
    std::iter::once(lang).chain(hex_core::Lang::ALL.map(|l| l.steam())).find_map(|l| read_cache(&dir.join(format!("{appid}-{l}.json")), 0, true))
}

/// The library's pages are being fetched, with all the requests Steam allows.
pub(crate) fn warming() -> bool {
    WARMING.load(std::sync::atomic::Ordering::SeqCst)
}

/// Platforms from an already cached `appdetails` answer (any age, any language), never from the network. Memoized like
/// the genres.
pub(crate) fn cached_platforms(dir: &Path, appid: u32, lang: &str) -> Option<Platforms> {
    let path = [lang]
        .into_iter()
        .chain(hex_core::Lang::ALL.map(|l| l.steam()))
        .collect::<Vec<_>>()
        .iter()
        .map(|l| dir.join(format!("{appid}-{l}.json")))
        .find(|p| p.is_file())?;
    let key = std::fs::metadata(&path).ok().and_then(|m| m.modified().ok().map(|t| (t, m.len())))?;
    if let Ok(g) = PLAT_MEMO.lock() {
        if let Some((k, v)) = g.as_ref().and_then(|m| m.get(&path)) {
            if *k == key {
                return v.clone();
            }
        }
    }
    let v = read_cache(&path, 0, true).and_then(|b| parse_platforms(&b, appid));
    if let Ok(mut g) = PLAT_MEMO.lock() {
        g.get_or_insert_with(Default::default).insert(path, (key, v.clone()));
    }
    v
}

/// Platforms per game id, from the disk cache only. Games without a cache entry are absent.
#[tauri::command]
pub async fn library_platforms(app: AppHandle, lang: String) -> Result<std::collections::BTreeMap<String, Platforms>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(dir) = cache_dir(&app) else { return Ok(Default::default()) };
        let lang = safe_lang(&lang);
        Ok(library_appids(&app)
            .into_iter()
            .filter_map(|LibApp { id, appid, .. }| {
                let mut p = cached_platforms(&dir, appid, lang)?;
                if !p.mac {
                    p.wine = proton_tier(&dir, appid, false);
                }
                Some((id, p))
            })
            .collect())
    })
    .await
    .map_err(|e| e.to_string())?
}

static WARMING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Pause between two Steam requests while warming, and the most games one run fetches.
const WARM_GAP: std::time::Duration = std::time::Duration::from_millis(1500);
const WARM_MAX: usize = 200;
/// Cache files not touched for this long are deleted.
const CACHE_KEEP_SECS: i64 = 60 * 24 * 3600;

/// Removes `store-cache` files older than `CACHE_KEEP_SECS`, except the store data of library games (genres and
/// platforms are read from it even when stale, so it is refreshed, never dropped).
fn prune_cache(dir: &Path, library: &std::collections::HashSet<u32>, now: i64) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let keep = name.split_once('-').and_then(|(a, _)| a.parse::<u32>().ok()).is_some_and(|id| library.contains(&id));
        if keep {
            continue;
        }
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .is_none_or(|d| now - d.as_secs() as i64 > CACHE_KEEP_SECS);
        if old && e.file_type().is_ok_and(|t| t.is_file()) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Fetches store data for library games that have none cached yet, in the background and slowly (Steam allows about
/// 200 requests per 5 minutes). Stops at the first failure (offline) and emits `genres-updated` when new data is on disk.
/// Returns at once.
#[tauri::command]
pub fn warm_genres(app: AppHandle, lang: String) -> bool {
    use std::sync::atomic::Ordering;
    if WARMING.swap(true, Ordering::SeqCst) {
        return false;
    }
    std::thread::spawn(move || {
        struct Reset;
        impl Drop for Reset {
            fn drop(&mut self) {
                WARMING.store(false, Ordering::SeqCst);
            }
        }
        let _reset = Reset;
        let Some(dir) = cache_dir(&app) else { return };
        let lang = safe_lang(&lang);
        let lib = library_appids(&app);
        prune_cache(&dir, &lib.iter().map(|t| t.appid).collect(), now());
        // a hidden game is looked up only when its page is opened
        let lib: Vec<LibApp> = lib.into_iter().filter(|t| !t.hidden).collect();
        let hidden_now = |id: &str| app.state::<AppState>().store.lock().map_or(true, |s| s.all_hidden(&[id.to_string()]));
        let all: Vec<(String, u32)> = lib.iter().map(|t| (t.id.clone(), t.appid)).collect();
        let mut todo: Vec<(u32, bool, String)> = Vec::new();
        for LibApp { id, appid, installed, .. } in lib {
            if !dir.join(format!("{appid}-{lang}.json")).exists() && !todo.iter().any(|t| t.0 == appid) {
                todo.push((appid, installed, id));
            }
        }
        todo.sort_by_key(|t| !t.1); // installed games first
        let mut got = 0;
        for (appid, _, id) in todo.into_iter().take(WARM_MAX) {
            if hidden_now(&id) {
                continue;
            }
            let url = format!("https://store.steampowered.com/api/appdetails?appids={appid}&l={lang}");
            match cached_json(dir.join(format!("{appid}-{lang}.json")), DETAILS_TTL, &url) {
                Ok(_) => got += 1,
                Err(_) => break,
            }
            if got > 0 && got % 10 == 0 {
                let _ = app.emit("genres-updated", got);
            }
            std::thread::sleep(WARM_GAP);
        }
        // macOS: Wine tiers for Windows-only games, from ProtonDB (another host, so its own pace).
        if cfg!(target_os = "macos") {
            let mut n = 0;
            for (id, appid) in all {
                if n >= WARM_MAX {
                    break;
                }
                if hidden_now(&id) {
                    continue;
                }
                if cached_platforms(&dir, appid, lang).is_some_and(|p| !p.mac) && !dir.join(format!("{appid}-proton.json")).exists() {
                    let _ = proton_tier(&dir, appid, true);
                    n += 1;
                    got += 1;
                    if n % 20 == 0 {
                        let _ = app.emit("genres-updated", got);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(600));
                }
            }
        }
        if got > 0 {
            let _ = app.emit("genres-updated", got);
        }
    });
    true
}

#[tauri::command]
pub async fn get_game_details(app: AppHandle, id: String, lang: String) -> Result<GameDetails, String> {
    tauri::async_runtime::spawn_blocking(move || details_blocking(&app, &id, &lang)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_game_reviews(app: AppHandle, id: String, lang: String) -> Result<Reviews, String> {
    tauri::async_runtime::spawn_blocking(move || reviews_blocking(&app, &id, &lang)).await.map_err(|e| e.to_string())?
}

/// Download size from the store's system requirements (None: unknown). Shares the cache with `get_game_details`.
#[tauri::command]
pub async fn get_store_size(app: AppHandle, id: String, lang: String) -> Result<Option<u64>, String> {
    tauri::async_runtime::spawn_blocking(move || details_blocking(&app, &id, &lang).map(|d| d.size_bytes)).await.map_err(|e| e.to_string())?
}

/// Open an https link on a Steam host in the default browser (trailers that the webview cannot play).
#[tauri::command]
pub fn open_external(url: String) -> Result<(), String> {
    // Steam's pages and CDNs, or the Riot CDN for a Riot game's trailer.
    let riot = url.starts_with("https://cmsassets.rgpub.io/");
    if !(hex_store::steamart::url_allowed(&url) || riot) || url.chars().any(|c| c.is_control() || c == ' ' || c == '\\') {
        return Err("link not allowed".into());
    }
    crate::platform::get().launcher().open_uri(&url).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The link gives a console game its pictures. "Runs on a Mac", "for several players" and the genres of the PC version are not about it.
    #[test]
    fn a_picture_link_makes_no_steam_game_of_an_emulated_one() {
        use hex_core::{LauncherInfo, ScannedGame, Source};
        let d = std::env::temp_dir().join(format!("hex-libapps-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut st = hex_store::Store::open(hex_store::Paths::new(&d)).unwrap();
        let scan = |source, id: &str, t: &str| hex_sources::ScanReport {
            source,
            info: LauncherInfo { installed: true, exe: None },
            result: Ok(vec![ScannedGame::new(source, id, t, true)]),
        };
        st.apply_scan(vec![scan(Source::Steam, "7", "Doom"), scan(Source::Gog, "9", "Quake"), scan(Source::Emulators, "snes/sonic.sfc", "Sonic")]).unwrap();
        st.set_art_link("gog:9", Some(2310)).unwrap();
        st.set_art_link("emulators:snes/sonic.sfc", Some(71113)).unwrap();
        let mut apps: Vec<(String, u32)> = apps_of(&st).into_iter().map(|a| (a.id, a.appid)).collect();
        apps.sort();
        assert_eq!(apps, [("gog:9".to_string(), 2310), ("steam:7".to_string(), 7)]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn prune_keeps_library_store_data_and_fresh_files() {
        let d = std::env::temp_dir().join(format!("hex-prune-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        for f in ["10-english.json", "20-english.json", "20-reviews-english.json", "trophy-x.json"] {
            std::fs::write(d.join(f), b"{}").unwrap();
        }
        let lib: std::collections::HashSet<u32> = [10].into_iter().collect();
        prune_cache(&d, &lib, now());
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 4, "fresh files stay");
        prune_cache(&d, &lib, now() + CACHE_KEEP_SECS + 3600);
        let left: Vec<String> = std::fs::read_dir(&d).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(left, vec!["10-english.json".to_string()]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn platforms_come_from_any_cached_language() {
        let d = std::env::temp_dir().join(format!("hex-plat-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let body = json!({"9": {"success": true, "data": {"platforms": {"windows": true, "mac": true, "linux": false}}}});
        std::fs::write(d.join("9-english.json"), json!({"fetchedAt": 1, "body": body}).to_string()).unwrap();
        assert_eq!(cached_platforms(&d, 9, "russian"), Some(Platforms { windows: true, mac: true, linux: false, wine: None }));
        assert_eq!(cached_platforms(&d, 10, "russian"), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn genres_come_from_the_cache_even_when_stale_and_never_from_the_network() {
        let d = std::env::temp_dir().join(format!("hex-genres-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let body = json!({"7": {"success": true, "data": {"genres": [{"id": "1", "description": "Action"}, {"id": "3", "description": "RPG"}]}}});
        std::fs::write(d.join("7-english.json"), json!({"fetchedAt": 1, "body": body}).to_string()).unwrap();
        assert_eq!(cached_genres(&d, 7, "english"), Some(vec![Genre { id: 1, name: "Action".into() }, Genre { id: 3, name: "RPG".into() }]));
        assert_eq!(cached_genres(&d, 7, "russian"), None);
        assert_eq!(cached_genres(&d, 8, "english"), None);
        for (cats, online, with) in [
            (json!([{ "id": 1 }, { "id": 36 }]), true, Some(With::Online)),
            (json!([{ "id": 2 }, { "id": 1 }, { "id": 38 }]), false, Some(With::Coop)),
            (json!([{ "id": 2 }, { "id": 9 }, { "id": 24 }]), false, Some(With::Local)),
            (json!([{ "id": 2 }, { "id": 22 }]), false, None),
            (json!([]), false, None),
        ] {
            let body = json!({"9": {"success": true, "data": {"categories": cats}}});
            std::fs::write(d.join("9-english.json"), json!({"fetchedAt": 1, "body": body}).to_string()).unwrap();
            let f = parse_facts(&d, 9, "english").unwrap();
            assert_eq!((f.genres, f.online, f.with), (None, online, with));
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn html_with_non_ascii_case_expansion_does_not_panic() {
        let h = "<p>\u{130}\u{130}\u{130}</p><SCRIPT>var x = 1;</SCRIPT><p>\u{130}ok</p><P>\u{130}</P>";
        let p = html_to_paragraphs(h);
        assert_eq!(p, vec!["\u{130}\u{130}\u{130}", "\u{130}ok", "\u{130}"]);
        assert!(html_to_paragraphs("<script>\u{130}\u{130}</script>tail").join("").contains("tail"));
    }

    #[test]
    fn html_becomes_plain_paragraphs() {
        let h = "<h2 class=\"bb_tag\">Title &amp; more</h2><p>One<br>Two &lt;b&gt; &#1055;&#x43f;</p><script>alert(1)</script><ul><li>a</li><li>b</li></ul><img src=\"x\">";
        let p = html_to_paragraphs(h);
        assert_eq!(p, vec!["Title & more", "One", "Two <b> \u{41f}\u{43f}", "\u{2022} a", "\u{2022} b"]);
        assert!(p.iter().all(|l| !l.contains("alert") && !l.contains("src=")));
    }

    #[test]
    fn storage_labels_en_and_ru() {
        assert_eq!(storage_bytes("<ul><li>OS: Windows 10</li><li>Storage: 50 GB available space</li></ul>"), Some(50 << 30));
        assert_eq!(storage_bytes("<strong>Hard Drive:</strong> 8 GB"), Some(8 << 30));
        assert_eq!(storage_bytes("Hard Disk Space: 700 MB"), Some(700 << 20));
        assert_eq!(storage_bytes("Disk Space: 1.5 TB free"), Some((1.5 * 1024f64.powi(4)) as u64));
        assert_eq!(storage_bytes("<li>Место на диске: 60 ГБ</li>"), Some(60 << 30));
        assert_eq!(storage_bytes("<li>Miejsce na dysku: 60 GB dostępnej przestrzeni</li>"), Some(60 << 30));
        assert_eq!(storage_bytes("<li>Depolama: 60 GB kullanılabilir alan</li>"), Some(60 << 30));
        assert_eq!(storage_bytes("<li>Місце на диску: 60 ГБ доступного місця</li>"), Some(60 << 30));
        assert_eq!(storage_bytes("<li>Место на диске: 12,5 Гб свободного места</li>"), Some((12.5 * 1024f64.powi(3)) as u64));
        assert_eq!(storage_bytes("<li>Memory: 8 GB RAM</li><li>Graphics: GTX</li>"), None);
        assert_eq!(storage_bytes("Storage: lots"), None);
        assert_eq!(storage_bytes("<li>存储空间: 需要 50 GB 可用空间</li>"), Some(50 << 30));
        assert_eq!(storage_bytes("<li>ストレージ: 50 GBの空き容量</li>"), Some(50 << 30));
    }

    #[test]
    fn details_parse_and_size_falls_back_to_recommended() {
        let body = json!({"42": {"success": true, "data": {
            "short_description": "Short &amp; sweet", "about_the_game": "<p>Long</p>",
            "developers": ["Dev"], "publishers": ["Pub"], "release_date": {"date": "1 Jan, 2020"},
            "genres": [{"id": "1", "description": "Action"}],
            "pc_requirements": {"minimum": "<ul><li>OS: 10</li></ul>", "recommended": "<ul><li>Storage: 30 GB</li></ul>"},
            "movies": [{"id": 7, "name": "T", "thumbnail": "https://shared.steamstatic.com/t.jpg",
                "mp4": {"480": "https://video.akamai.steamstatic.com/a_480.mp4", "max": "https://video.akamai.steamstatic.com/a.mp4"},
                "hls_h264": "https://evil.example.com/x.m3u8"},
                {"id": 8, "name": "none", "mp4": {"max": "http://insecure/x.mp4"}}],
            "screenshots": [{"path_thumbnail": "https://shared.steamstatic.com/s_t.jpg", "path_full": "https://shared.steamstatic.com/s.jpg"}]
        }}});
        let d = parse_details(42, &body);
        assert!(d.has_data);
        assert_eq!(d.short_description, "Short & sweet");
        assert_eq!(d.about, vec!["Long"]);
        assert_eq!(d.genres, vec!["Action"]);
        assert_eq!(d.size_bytes, Some(30 << 30));
        assert_eq!(d.movies.len(), 1);
        assert_eq!(d.movies[0].mp4.as_deref(), Some("https://video.akamai.steamstatic.com/a.mp4"));
        assert_eq!(d.movies[0].hls, None);
        assert_eq!(d.movies[0].dash, None);
        assert_eq!(d.screenshots.len(), 1);
    }

    #[test]
    fn missing_or_failed_details_are_empty_not_errors() {
        assert!(!parse_details(1, &json!({"1": {"success": false}})).has_data);
        assert!(!parse_details(1, &json!([])).has_data);
        let d = parse_details(1, &json!({"1": {"success": true, "data": {"pc_requirements": []}}}));
        assert!(d.has_data && d.size_bytes.is_none());
    }

    #[test]
    fn reviews_summary_and_cards() {
        let body = json!({"success": 1,
            "query_summary": {"review_score": 8, "review_score_desc": "Very Positive", "total_positive": 90, "total_negative": 10, "total_reviews": 100},
            "reviews": [{"review": "[h1]Great[/h1] game [b]really[/b]", "voted_up": true, "author": {"playtime_forever": 125}},
                        {"review": "   ", "voted_up": false, "author": {}}]});
        let r = parse_reviews(&body);
        assert!(r.has_data);
        assert_eq!(r.positive_pct, Some(90));
        assert_eq!(r.score, 8);
        assert_eq!(r.total, 100);
        assert_eq!(r.items, vec![ReviewItem { text: "Great game really".into(), up: true, hours: 2 }]);
        assert!(!parse_reviews(&json!({"success": 2})).has_data);
        let long = clean_review(&"word ".repeat(400), 100);
        assert!(long.chars().count() <= 101 && long.ends_with('\u{2026}'));
    }
}
