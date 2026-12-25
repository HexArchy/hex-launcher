//! Steam store details for the game page's second screen: description, trailers, screenshots, reviews, download size.
//!
//! Fetched lazily through the allow-listed `HttpFetcher` and cached as JSON under `<data>/store-cache/`
//! (24 h, reviews 6 h). HTML from Steam never reaches the UI: descriptions are reduced to plain-text paragraphs.

use crate::state::AppState;
use hex_store::steamart::{appid_for, steam_titles, FetchError, Fetcher, HttpFetcher, REVIEWS_URL};
use hex_store::suggest::With;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter, Manager};

pub(crate) const DETAILS_TTL: i64 = 24 * 3600;
const REVIEWS_TTL: i64 = 6 * 3600;
/// Up to this age a kept answer is shown at once, and the newer one follows behind it.
const SHOW_MAX: i64 = 30 * 24 * 3600;
/// After a failed look behind a kept answer the store is left alone for so long.
const RETRY_SECS: i64 = 5 * 60;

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
        let end = rest.bytes().take(11).position(|b| b == b';');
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
                let ends = |p: usize| html.get(p + 2..p + 2 + name.len()).is_some_and(|n| n.eq_ignore_ascii_case(&name));
                i = html[i..].match_indices("</").map(|(p, _)| i + p).find(|p| ends(*p)).unwrap_or(b.len());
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

/// Both shapes of [`ask_reviews`]: the documented one has everything inside "response" and no "success". The files kept on disk are either.
pub fn parse_reviews(body: &Value) -> Reviews {
    let body = match body.get("response") {
        Some(r) => r,
        None if body.get("success").and_then(Value::as_i64) == Some(1) => body,
        None => return Reviews::default(),
    };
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
    cache_body(&std::fs::read(path).ok()?, ttl, allow_stale)
}

pub(crate) fn cache_body(bytes: &[u8], ttl: i64, allow_stale: bool) -> Option<Value> {
    let w: Value = serde_json::from_slice(bytes).ok()?;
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
    if std::fs::write(&tmp, wrapped.to_string()).and_then(|()| std::fs::rename(&tmp, path)).is_err() {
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

/// One connection for all of these small answers: a new one costs a handshake each time.
fn get_url(url: &str) -> Result<Vec<u8>, FetchError> {
    static HTTP: std::sync::OnceLock<HttpFetcher> = std::sync::OnceLock::new();
    let http = match HTTP.get() {
        Some(h) => h,
        None => {
            let h = HttpFetcher::new().map_err(FetchError::Net)?;
            HTTP.get_or_init(|| h)
        }
    };
    http.get_url(url)
}

pub(crate) fn cached_json(path: PathBuf, ttl: i64, url: &str) -> Result<Value, String> {
    cached_with(path, ttl, || get_url(url).map_err(|e| format!("{e:?}")))
}

/// The object of an answer. Every one asked for here is one: a web page (a proxy, a hotel) or the bare `null` Steam sends when it has had
/// enough is no answer, and never takes the place of one on the disk.
fn object(b: &[u8]) -> Result<Value, String> {
    serde_json::from_slice::<Value>(b).ok().filter(Value::is_object).ok_or_else(|| "no answer in it".into())
}

fn cached_with(path: PathBuf, ttl: i64, get: impl FnOnce() -> Result<Vec<u8>, String>) -> Result<Value, String> {
    if let Some(v) = read_cache(&path, ttl, false) {
        return Ok(v);
    }
    let slot = in_flight(&path);
    let _turn = slot.lock().unwrap_or_else(|e| e.into_inner());
    // The caller that held the slot before us may have filled the cache.
    if let Some(v) = read_cache(&path, ttl, false) {
        return Ok(v);
    }
    match get().and_then(|b| object(&b)) {
        Ok(v) => {
            write_cache(&path, &v);
            Ok(v)
        }
        Err(e) => read_cache(&path, ttl, true).ok_or(e),
    }
}

/// The page of a kept answer at once, up to `SHOW_MAX` old. An old one is asked for again behind it, once however many ask, and
/// `changed` runs when the new answer reads differently. Without a kept answer this waits for the store.
/// `read` answers `None` when a body says nothing; such an answer never takes the place of one that does.
fn shown_json<T: PartialEq + Send + 'static>(
    path: PathBuf,
    ttl: i64,
    get: impl FnOnce() -> Result<Vec<u8>, String> + Send + 'static,
    read: impl Fn(&Value) -> Option<T> + Send + 'static,
    changed: impl FnOnce() + Send + 'static,
) -> Result<Option<T>, String> {
    if let Some(v) = read_cache(&path, ttl, false) {
        return Ok(read(&v));
    }
    let Some((old, shown)) = read_cache(&path, SHOW_MAX, false).and_then(|v| read(&v).map(|t| (v, t))) else {
        return cached_with(path, ttl, get).map(|v| read(&v));
    };
    if let Some(turn) = Behind::take(&path) {
        let before = read(&old);
        std::thread::spawn(move || {
            let mut turn = turn;
            let slot = in_flight(&path);
            let _one = slot.lock().unwrap_or_else(|e| e.into_inner());
            // somebody who needs the real answer may have fetched it meanwhile
            let new = match read_cache(&path, ttl, false) {
                Some(v) => v,
                None => match get().and_then(|b| object(&b)) {
                    Ok(v) if read(&v).is_some() => {
                        write_cache(&path, &v);
                        v
                    }
                    // the store has taken the page down, or says nothing just now
                    Ok(_) => return write_cache(&path, &old),
                    Err(_) => return turn.failed = true,
                },
            };
            if read(&new) != before {
                changed();
            }
        });
    }
    Ok(Some(shown))
}

/// The look behind one kept answer: one at a time, and none for a while after it failed.
struct Behind {
    path: PathBuf,
    failed: bool,
}

impl Behind {
    /// Path -> when it may be asked for again; `i64::MAX` while somebody does.
    fn map() -> std::sync::MutexGuard<'static, std::collections::BTreeMap<PathBuf, i64>> {
        static MAP: std::sync::Mutex<std::collections::BTreeMap<PathBuf, i64>> = std::sync::Mutex::new(std::collections::BTreeMap::new());
        MAP.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn take(path: &Path) -> Option<Self> {
        let mut m = Self::map();
        let now = now();
        m.retain(|_, t| *t > now);
        if m.contains_key(path) {
            return None;
        }
        m.insert(path.to_path_buf(), i64::MAX);
        Some(Self { path: path.to_path_buf(), failed: false })
    }
}

impl Drop for Behind {
    fn drop(&mut self) {
        let mut m = Self::map();
        if self.failed {
            m.insert(self.path.clone(), now() + RETRY_SECS);
        } else {
            m.remove(&self.path);
        }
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
    if let Some(a) = battlenet_appid(id) {
        return Some(a);
    }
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

/// The Steam app of a Battle.net game that is sold there too. For its page and facts only: [`resolve_appid`] does not know it, because
/// trophies, accounts and friends are about the copy one has.
pub(crate) fn battlenet_appid(id: &str) -> Option<u32> {
    hex_sources::steamtwin::steam_appid(id.strip_prefix("battlenet:")?)
}

/// The Steam app id for the game page: the library's own, else a Steam store search by title for Epic, EA, Ubisoft, GOG and Xbox
/// games (cached in `gamelookup`).
pub(crate) fn details_appid(app: &AppHandle, id: &str) -> Option<u32> {
    if let Some(a) = battlenet_appid(id).or_else(|| resolve_appid(app, id)) {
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

/// Only these stores mostly overlap with Steam. Riot and own launchers keep their own pages, and so does Battle.net but for
/// [`battlenet_appid`].
fn on_steam_too(id: &str) -> bool {
    matches!(id.split(':').next(), Some("epic" | "ea" | "ubisoft" | "gog" | "xbox"))
}

/// Where Steam's answer about an app is kept, and its address.
fn page_of(dir: &Path, appid: u32, lang: &str) -> (PathBuf, String) {
    let sl = safe_lang(lang);
    (dir.join(format!("{appid}-{sl}.json")), format!("https://store.steampowered.com/api/appdetails?appids={appid}&l={sl}"))
}

/// Steam's own answer about an app, as the game page keeps it.
pub(crate) fn steam_page(app: &AppHandle, appid: u32, lang: &str) -> Result<Value, String> {
    let (path, url) = page_of(&cache_dir(app).ok_or("store unavailable")?, appid, lang);
    cached_json(path, DETAILS_TTL, &url)
}

/// Tells the open page that a newer answer than the one it shows is on disk.
fn tell_updated(app: &AppHandle, id: &str, kind: &'static str) -> impl FnOnce() + Send + 'static {
    let (app, id) = (app.clone(), id.to_string());
    move || {
        let _ = app.emit("details-updated", serde_json::json!({ "id": id, "kind": kind }));
    }
}

pub(crate) fn game_title(app: &AppHandle, id: &str) -> Option<String> {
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
    let appid = details_appid(app, id);
    if let Some(appid) = appid {
        let (path, url) = page_of(&dir, appid, lang);
        let read = move |b: &Value| Some(parse_details(appid, b)).filter(|d| d.has_data);
        if let Some(d) = shown_json(path, DETAILS_TTL, move || get_url(&url).map_err(|e| format!("{e:?}")), read, tell_updated(app, id, "details"))? {
            return Ok(d);
        }
    }
    let Some(title) = title else { return Ok(GameDetails::default()) };
    // Not on Steam (or no longer, or not in this country): Wikipedia and Wikidata by its number, then by title, also without the edition
    // name ("... Celebration Edition" has no article of its own). "Diablo" of a console is not the one whose number is known.
    let known = || if hex_store::group::own_tile(id) { None } else { hex_shop::guides::known_id(&title) };
    let mut number = appid.map(hex_shop::guides::Id::Steam).or_else(known);
    for t in crate::gamelookup::title_variants(&title) {
        let d = crate::wikiinfo::details(&dir, number.take(), &t, lang);
        if d.has_data {
            return Ok(d);
        }
    }
    // Last resort: the game's own store catalogue (Epic, GOG).
    let http = crate::extras::http().map(|h| h as &dyn hex_shop::net::Http);
    Ok(crate::gamelookup::store_catalog(&dir, http, id, &title, hex_core::Lang::from_tag(lang).unwrap_or_default()).filter(|d| d.has_data).unwrap_or_default())
}

/// Steam's documented address first. It needs no key, but whoever asks without one shares a low limit (429); then, and when it says nothing
/// about the game, the address the store's own pages use is asked. Neither answer looks like the other: [`parse_reviews`] reads both.
pub(crate) fn ask_reviews(get: impl Fn(&str) -> Result<Vec<u8>, String>, appid: u32, lang: &str) -> Result<Vec<u8>, String> {
    // purchase_type 1: also from those who did not buy it on Steam. The order is the default one, the most helpful first.
    let input = serde_json::json!({ "appid": appid, "languages": [lang], "purchase_type": 1, "num_per_page": 10, "display_language": lang });
    let official = format!("{REVIEWS_URL}input_json={}", hex_shop::net::enc(&input.to_string()));
    let own = format!("https://store.steampowered.com/ajaxappreviews/{appid}?json=1&language={lang}&num_per_page=10&purchase_type=all&filter=summary");
    // "response" is empty for a game Steam does not know
    let ask = |url: &str, sign: &str| {
        let body = get(url)?;
        let answers = serde_json::from_slice::<Value>(&body).is_ok_and(|v| v.pointer(sign).is_some());
        answers.then_some(body).ok_or_else(|| "no reviews in the answer".to_string())
    };
    ask(&official, "/response/query_summary").or_else(|_| ask(&own, "/success"))
}

fn reviews_blocking(app: &AppHandle, id: &str, lang: &str) -> Result<Reviews, String> {
    let Some(appid) = details_appid(app, id) else { return Ok(Reviews::default()) };
    let dir = cache_dir(app).ok_or("store unavailable")?;
    let lang = safe_lang(lang);
    let path = dir.join(format!("{appid}-reviews-{lang}.json"));
    let read = |b: &Value| Some(parse_reviews(b)).filter(|r| r.has_data);
    Ok(shown_json(
        path,
        REVIEWS_TTL,
        move || ask_reviews(|url| get_url(url).map_err(|e| format!("{e:?}")), appid, lang),
        read,
        tell_updated(app, id, "reviews"),
    )?
    .unwrap_or_default())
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
        .filter_map(|g| battlenet_appid(&g.id).or_else(|| appid_for(&g.id, &g.title, &titles)).map(|appid| LibApp { appid, installed: g.installed, hidden: g.hidden, id: g.id }))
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
    platforms: Option<Platforms>,
}

type GenreMemo = std::collections::HashMap<std::path::PathBuf, ((std::time::SystemTime, u64), Option<Facts>)>;
static GENRE_MEMO: std::sync::Mutex<Option<GenreMemo>> = std::sync::Mutex::new(None);

/// Genres from an already cached `appdetails` answer (any age), never from the network. A file is parsed again only when
/// its modification time or size changed.
pub(crate) fn cached_genres(dir: &Path, appid: u32, lang: &str) -> Option<Vec<Genre>> {
    cached_facts(dir, appid, lang)?.genres
}

/// The game's own page when one is kept, else what the batch said ([`crate::libfacts`]).
fn cached_facts(dir: &Path, appid: u32, lang: &str) -> Option<Facts> {
    page_facts(dir, appid, lang).or_else(|| {
        let f = crate::libfacts::kept(dir).get(&appid)?.clone();
        let (online, with) = together(&f.cats);
        // no system at all is an answer that does not say
        let platforms = (f.win || f.mac || f.linux).then_some(Platforms { windows: f.win, mac: f.mac, linux: f.linux, wine: None });
        Some(Facts { genres: None, online, with, good: f.good_for(lang), platforms })
    })
}

fn page_facts(dir: &Path, appid: u32, lang: &str) -> Option<Facts> {
    let path = dir.join(format!("{appid}-{lang}.json"));
    let key = std::fs::metadata(&path).ok().and_then(|m| m.modified().ok().map(|t| (t, m.len())))?;
    if let Ok(g) = GENRE_MEMO.lock() {
        if let Some((k, v)) = g.as_ref().and_then(|m| m.get(&path)) {
            if *k == key {
                return v.clone();
            }
        }
    }
    // held for a moment by another program: looked at again next time
    let v = parse_facts(&std::fs::read(&path).ok()?, appid, lang);
    if let Ok(mut g) = GENRE_MEMO.lock() {
        g.get_or_insert_with(Default::default).insert(path, (key, v.clone()));
    }
    v
}

fn parse_facts(bytes: &[u8], appid: u32, lang: &str) -> Option<Facts> {
    let body = cache_body(bytes, 0, true)?;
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
    let cats: Vec<u64> = data.get("categories").and_then(Value::as_array).into_iter().flatten().filter_map(|c| c.get("id")?.as_u64()).collect();
    let (online, with) = together(&cats);
    Some(Facts { genres, online, with, good: crate::goodfor::read(data, lang), platforms: parse_platforms(data) })
}

/// Only with others, and with whom. Categories: 1 multiplayer, 20 MMO, 36 and 49 PvP, 47 PvP in the home network; 2 single player; 9, 38 and
/// 48 co-op; 24, 37 and 39 at one screen.
fn together(cats: &[u64]) -> (bool, Option<With>) {
    let has = |ids: &[u64]| cats.iter().any(|i| ids.contains(i));
    let with = if has(&[24, 37, 39]) {
        Some(With::Local)
    } else if has(&[9, 38, 48]) {
        Some(With::Coop)
    } else {
        has(&[1, 20, 36, 47, 49]).then_some(With::Online)
    };
    (has(&[1, 20, 36, 49]) && !has(&[2]), with)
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
    match get_url(&url).and_then(|b| object(&b).map_err(FetchError::Net)) {
        Ok(v) => {
            write_cache(&path, &v);
            parse_tier(&v)
        }
        Err(FetchError::NotFound) => {
            write_cache(&path, &serde_json::json!({}));
            None
        }
        Err(_) => read_cache(&path, PROTON_TTL, true).and_then(|v| parse_tier(&v)),
    }
}

fn parse_platforms(data: &Value) -> Option<Platforms> {
    let p = data.get("platforms")?;
    let b = |k: &str| p.get(k).and_then(Value::as_bool).unwrap_or(false);
    Some(Platforms { windows: b("windows"), mac: b("mac"), linux: b("linux"), wine: None })
}

/// Steam's kept answer about an app in any language and of any age, for what does not depend on the language.
pub(crate) fn any_page(dir: &Path, appid: u32, lang: &str) -> Option<Value> {
    std::iter::once(lang).chain(hex_core::Lang::ALL.map(|l| l.steam())).find_map(|l| read_cache(&dir.join(format!("{appid}-{l}.json")), 0, true))
}

/// The library's pages are being fetched, with all the requests Steam allows.
pub(crate) fn warming() -> bool {
    WARMING.load(std::sync::atomic::Ordering::SeqCst)
}

/// Platforms from an already cached `appdetails` answer (any age, any language), never from the network: from the
/// same reading as the genres.
pub(crate) fn cached_platforms(dir: &Path, appid: u32, lang: &str) -> Option<Platforms> {
    let kept = |l: &&str| dir.join(format!("{appid}-{l}.json")).is_file();
    let lang = std::iter::once(lang).chain(hex_core::Lang::ALL.map(|l| l.steam())).find(kept).unwrap_or(lang);
    cached_facts(dir, appid, lang)?.platforms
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
/// Steam counts over five minutes; after so many rests it is left alone until the next start.
const WARM_REST: std::time::Duration = std::time::Duration::from_secs(5 * 60);
const WARM_RESTS: u32 = 3;

/// Steam says "too many requests".
fn enough(e: &str) -> bool {
    e.contains("http 429")
}
/// Cache files not touched for this long are deleted.
const CACHE_KEEP_SECS: i64 = 60 * 24 * 3600;

/// Removes `store-cache` files older than `CACHE_KEEP_SECS`, except the store data of library games (genres and
/// platforms are read from it even when stale, so it is refreshed, never dropped).
fn prune_cache(dir: &Path, library: &std::collections::HashSet<u32>, now: i64) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let keep = name.split_once('-').and_then(|(a, _)| a.parse::<u32>().ok()).is_some_and(|id| library.contains(&id));
        if keep || name == crate::libfacts::FILE {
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

/// The facts of the filters for every game without a page, before the pages: a few questions for the whole library. After an error not
/// again until the network has come back or an hour is over.
fn warm_facts(app: &AppHandle, dir: &Path, lib: &[LibApp], library: &std::collections::HashSet<u32>, lang: &str, hidden_now: impl Fn(&str) -> bool) {
    /// When it failed, and how often the network had come back by then.
    static FAILED: std::sync::Mutex<Option<(std::time::Instant, u32)>> = std::sync::Mutex::new(None);
    let failed = || FAILED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let back = crate::online::times_back();
    let rests = failed().is_some_and(|(at, b)| b == back && at.elapsed() < std::time::Duration::from_secs(3600));
    let Some(http) = crate::extras::http().filter(|_| !rests) else { return };
    let want: Vec<u32> = lib.iter().filter(|t| !dir.join(format!("{}-{lang}.json", t.appid)).exists() && !hidden_now(&t.id)).map(|t| t.appid).collect();
    let country = hex_shop::offers::country(&crate::shop::shop(app).settings().region);
    let wait = || {
        while app.state::<AppState>().launch.any_active() {
            std::thread::sleep(std::time::Duration::from_secs(15));
        }
    };
    let before = crate::libfacts::kept(dir);
    if hex_shop::net::as_background(|| crate::libfacts::fill(http, dir, &want, library, &country, now(), wait)).is_err() {
        *failed() = Some((std::time::Instant::now(), back));
    }
    if crate::libfacts::kept(dir) != before {
        let _ = app.emit("genres-updated", 0);
    }
}

/// Fetches store data for library games that have none cached yet, in the background and slowly (Steam allows about
/// 200 requests per 5 minutes). Waits while a game runs, and for minutes when Steam has had enough; stops when that does not help
/// (offline) and emits `genres-updated` when new data is on disk.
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
        let library = lib.iter().map(|t| t.appid).collect();
        prune_cache(&dir, &library, now());
        // a hidden game is looked up only when its page is opened
        let lib: Vec<LibApp> = lib.into_iter().filter(|t| !t.hidden).collect();
        let hidden_now = |id: &str| app.state::<AppState>().store.lock().map_or(true, |s| s.all_hidden(&[id.to_string()]));
        warm_facts(&app, &dir, &lib, &library, lang, hidden_now);
        let all: Vec<(String, u32)> = lib.iter().map(|t| (t.id.clone(), t.appid)).collect();
        let mut todo: Vec<(u32, bool, String)> = Vec::new();
        for LibApp { id, appid, installed, .. } in lib {
            if !dir.join(format!("{appid}-{lang}.json")).exists() && !todo.iter().any(|t| t.0 == appid) {
                todo.push((appid, installed, id));
            }
        }
        todo.sort_by_key(|t| !t.1); // installed games first
        let mut got = 0;
        let mut rests = WARM_RESTS;
        'all: for (appid, _, id) in todo.into_iter().take(WARM_MAX) {
            if hidden_now(&id) {
                continue;
            }
            let url = format!("https://store.steampowered.com/api/appdetails?appids={appid}&l={lang}");
            loop {
                while app.state::<AppState>().launch.any_active() {
                    std::thread::sleep(std::time::Duration::from_secs(15)); // none of them next to a running game
                }
                match cached_json(dir.join(format!("{appid}-{lang}.json")), DETAILS_TTL, &url) {
                    Ok(_) => {
                        got += 1;
                        break;
                    }
                    Err(e) if rests > 0 && enough(&e) => {
                        rests -= 1;
                        std::thread::sleep(WARM_REST);
                    }
                    Err(_) => break 'all,
                }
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
#[tauri::command(async)]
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
    fn a_battlenet_game_is_known_by_its_steam_number_without_a_steam_copy() {
        use hex_core::{LauncherInfo, ScannedGame, Source};
        let d = std::env::temp_dir().join(format!("hex-twin-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut st = hex_store::Store::open(hex_store::Paths::new(&d)).unwrap();
        let game = |id: &str, t: &str| ScannedGame::new(Source::BattleNet, id, t, true);
        let result = Ok(vec![game("fen_enus", "Diablo IV"), game("wow", "World of Warcraft")]);
        st.apply_scan(vec![hex_sources::ScanReport { source: Source::BattleNet, info: LauncherInfo { installed: true, exe: None }, result }]).unwrap();
        assert_eq!(apps_of(&st).into_iter().map(|a| (a.id, a.appid)).collect::<Vec<_>>(), [("battlenet:fen_enus".to_string(), 2_344_520)]);
        // what trophies and accounts ask goes on knowing nothing
        assert_eq!(appid_for("battlenet:fen_enus", "Diablo IV", &steam_titles(&st)), None);
        assert_eq!((battlenet_appid("epic:fen"), battlenet_appid("battlenet:wow")), (None, None));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_web_page_or_a_bare_null_never_replaces_a_kept_answer() {
        let d = std::env::temp_dir().join(format!("hex-noanswer-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (kept, new) = (d.join("kept.json"), d.join("new.json"));
        let good = json!({ "9": { "success": true } });
        write_cache(&kept, &good);
        for body in ["<!DOCTYPE html><title>Hotel Wi-Fi</title>", "null", ""] {
            assert_eq!(cached_with(kept.clone(), 0, || Ok(body.into())).as_ref(), Ok(&good), "{body}");
            assert!(cached_with(new.clone(), 0, || Ok(body.into())).is_err() && !new.exists(), "{body}");
        }
        assert_eq!(read_cache(&kept, 0, true), Some(good));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn prune_keeps_library_store_data_and_fresh_files() {
        let d = std::env::temp_dir().join(format!("hex-prune-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        for f in ["10-english.json", "20-english.json", "20-reviews-english.json", "trophy-x.json", crate::libfacts::FILE] {
            std::fs::write(d.join(f), b"{}").unwrap();
        }
        let lib: std::collections::HashSet<u32> = [10].into_iter().collect();
        prune_cache(&d, &lib, now());
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 5, "fresh files stay");
        prune_cache(&d, &lib, now() + CACHE_KEEP_SECS + 3600);
        let mut left: Vec<String> = std::fs::read_dir(&d).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, ["10-english.json", crate::libfacts::FILE]);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A kept answer of yesterday is there at once; the newer one comes behind it, asked for once, and is told only when it reads differently.
    #[test]
    fn an_old_answer_is_shown_while_the_newer_one_is_on_its_way() {
        use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
        use std::sync::{mpsc, Arc};
        use std::time::{Duration, Instant};
        let d = std::env::temp_dir().join(format!("hex-shown-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let keep = |p: &Path, age: i64, text: &str| std::fs::write(p, json!({"fetchedAt": now() - age, "body": {"t": text}}).to_string()).unwrap();
        let read = |b: &Value| b.get("t").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
        let settled = |p: &Path| {
            let end = Instant::now() + Duration::from_secs(5);
            while Behind::map().get(p) == Some(&i64::MAX) {
                assert!(Instant::now() < end);
                std::thread::sleep(Duration::from_millis(2));
            }
        };
        let (asked, told) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicU32::new(0)));
        // the store answers when the sender says so
        let ask = |p: &Path| {
            let (tx, rx) = mpsc::channel::<Result<Vec<u8>, String>>();
            let (a, t) = (asked.clone(), told.clone());
            let get = move || {
                a.fetch_add(1, SeqCst);
                rx.recv().unwrap()
            };
            (tx, shown_json(p.to_path_buf(), 3600, get, read, move || _ = t.fetch_add(1, SeqCst)))
        };
        let body = |t: &str| Ok(json!({ "t": t }).to_string().into_bytes());

        let p = d.join("1.json");
        keep(&p, 25 * 3600, "old");
        // both are back although the store has not said a word yet
        let ((tx, one), (_tx2, two)) = (ask(&p), ask(&p));
        assert_eq!((one.unwrap().as_deref(), two.unwrap().as_deref()), (Some("old"), Some("old")));
        tx.send(body("new")).unwrap();
        settled(&p);
        assert_eq!((asked.load(SeqCst), told.load(SeqCst)), (1, 1), "one look for both");
        assert_eq!(ask(&p).1.unwrap().as_deref(), Some("new"));
        assert_eq!(asked.load(SeqCst), 1, "fresh by now");

        // the same words, then nothing to say: nobody is told, and what was known stays
        for text in ["old", ""] {
            keep(&p, 25 * 3600, "old");
            let (tx, r) = ask(&p);
            assert_eq!(r.unwrap().as_deref(), Some("old"));
            tx.send(body(text)).unwrap();
            settled(&p);
            assert_eq!(told.load(SeqCst), 1);
            assert_eq!(read_cache(&p, 3600, false).and_then(|b| read(&b)).as_deref(), Some("old"));
        }

        // no answer: the store has its peace for a while
        keep(&p, 25 * 3600, "old");
        let n = asked.load(SeqCst);
        let (tx, _) = ask(&p);
        tx.send(Err("http 429".into())).unwrap();
        settled(&p);
        assert_eq!(ask(&p).1.unwrap().as_deref(), Some("old"));
        assert_eq!(asked.load(SeqCst), n + 1);

        // older than a month: the real one is waited for
        let q = d.join("2.json");
        keep(&q, 31 * 24 * 3600, "ancient");
        let r = shown_json(q, 3600, move || Ok(json!({"t": "new"}).to_string().into_bytes()), read, || panic!("nobody shows the old one"));
        assert_eq!(r.unwrap().as_deref(), Some("new"));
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
    fn the_batch_stands_in_until_the_page_is_there() {
        let d = std::env::temp_dir().join(format!("hex-batch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        write_cache(&d.join(crate::libfacts::FILE), &json!({"9": {"at": 1, "cats": [2, 24], "mac": true, "langs": [8]}, "10": {"at": 1}}));
        let f = cached_facts(&d, 9, "russian").unwrap();
        assert_eq!((f.genres, f.with, f.good.sofa, f.good.lang), (None, Some(With::Local), Some(true), Some(true)));
        assert_eq!(cached_genres(&d, 9, "russian"), None);
        assert!(cached_platforms(&d, 9, "russian").unwrap().mac);
        assert_eq!((cached_platforms(&d, 10, "russian"), cached_facts(&d, 10, "russian").unwrap().good), (None, Default::default()));
        assert!(cached_facts(&d, 11, "russian").is_none());
        // the page is the whole truth, also where it says less
        let page = json!({"9": {"success": true, "data": {"categories": [{ "id": 1 }], "platforms": {"windows": true}}}});
        write_cache(&d.join("9-russian.json"), &page);
        let f = cached_facts(&d, 9, "russian").unwrap();
        assert_eq!((f.with, f.good.sofa, f.good.lang, f.platforms.unwrap().mac), (Some(With::Online), Some(false), None, false));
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
            let f = parse_facts(&std::fs::read(d.join("9-english.json")).unwrap(), 9, "english").unwrap();
            assert_eq!((f.genres, f.online, f.with), (None, online, with));
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Another program holds the kept answers for a moment: they are not forgotten until they change.
    #[cfg(windows)]
    #[test]
    fn a_kept_answer_that_is_in_use_is_looked_at_again() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = std::env::temp_dir().join(format!("hex-held-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let (page, batch) = (d.join("9-english.json"), d.join(crate::libfacts::FILE));
        write_cache(&page, &json!({"9": {"success": true, "data": {"genres": [{ "id": "1", "description": "Action" }]}}}));
        write_cache(&batch, &json!({"10": {"at": 1, "cats": [2], "mac": true}}));
        let hold = [&page, &batch].map(|p| std::fs::File::options().read(true).share_mode(0).open(p).unwrap());
        assert!(cached_genres(&d, 9, "english").is_none() && cached_facts(&d, 10, "english").is_none());
        drop(hold);
        assert_eq!(cached_genres(&d, 9, "english").map(|g| g.len()), Some(1), "the page");
        assert!(cached_facts(&d, 10, "english").is_some(), "the batch");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn html_with_non_ascii_case_expansion_does_not_panic() {
        let h = "<p>\u{130}\u{130}\u{130}</p><SCRIPT>var x = 1;</SCRIPT><p>\u{130}ok</p><P>\u{130}</P>";
        let p = html_to_paragraphs(h);
        assert_eq!(p, vec!["\u{130}\u{130}\u{130}", "\u{130}ok", "\u{130}"]);
        assert!(html_to_paragraphs("<script>\u{130}\u{130}</script>tail").join("").contains("tail"));
    }

    /// A publisher writes this text: what is in it must not make the reading slower than its length.
    #[test]
    fn a_text_full_of_scripts_or_signs_is_read_in_one_pass() {
        let from = hex_platform::cputime::this_thread();
        assert_eq!(html_to_paragraphs(&("<script>x</script>".repeat(30_000) + "<STYLE>a</Style>end")), ["end"]);
        assert_eq!(html_to_paragraphs(&"&".repeat(500_000))[0].len(), 500_000);
        let took = hex_platform::cputime::this_thread() - from;
        assert!(took.as_secs() < 2, "{took:?}");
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
    fn reviews_are_asked_at_the_documented_address_first() {
        let ask = |official: Result<&str, &str>, own: Result<&str, &str>| {
            let asked = std::cell::RefCell::new(Vec::new());
            let get = |url: &str| {
                assert!(hex_store::steamart::url_allowed(url), "{url}");
                let first = url.starts_with(REVIEWS_URL);
                assert!(url.contains("russian") && url.contains("42"));
                asked.borrow_mut().push(if first { "official" } else { "own" });
                assert!(first || url.starts_with("https://store.steampowered.com/ajaxappreviews/42?"), "{url}");
                if first { official } else { own }.map(|s| s.as_bytes().to_vec()).map_err(str::to_string)
            };
            let r = ask_reviews(get, 42, "russian").map(|b| parse_reviews(&serde_json::from_slice(&b).unwrap()));
            (r, asked.into_inner())
        };
        let new = r#"{"response":{"query_summary":{"total_positive":9,"total_negative":1,"total_reviews":10},"cursor":"*"}}"#;
        let none = r#"{"response":{"query_summary":{"num_reviews":0,"review_score":0,"total_positive":0,"total_negative":0,"total_reviews":0},"cursor":"*"}}"#;
        let old = r#"{"success":1,"query_summary":{"total_positive":4,"total_negative":1,"total_reviews":5},"reviews":[]}"#;
        let html = "<!DOCTYPE html><html>";
        let (r, asked) = ask(Ok(new), Err("not needed"));
        assert_eq!((r.unwrap().total, asked), (10, vec!["official"]));
        let (r, asked) = ask(Ok(none), Err("not needed"));
        assert_eq!((r.unwrap(), asked), (Reviews::default(), vec!["official"]), "a game without reviews is an answer");
        for broken in [Ok(html), Ok(r#"{"response":{}}"#), Err("429")] {
            let (r, asked) = ask(broken, Ok(old));
            assert_eq!((r.unwrap().total, asked), (5, vec!["official", "own"]), "{broken:?}");
        }
        assert!(ask(Ok(html), Ok(html)).0.is_err() && ask(Err("offline"), Err("offline")).0.is_err());
        assert!(!ask(Ok(r#"{"response":{}}"#), Ok(r#"{"success":42}"#)).0.unwrap().has_data);
    }

    #[test]
    fn reviews_summary_and_cards() {
        let body = json!({"success": 1,
            "query_summary": {"review_score": 8, "review_score_desc": "Very Positive", "total_positive": 90, "total_negative": 10, "total_reviews": 100},
            "reviews": [{"review": "[h1]Great[/h1] game [b]really[/b]", "voted_up": true, "author": {"playtime_forever": 125}},
                        {"review": "   ", "voted_up": false, "author": {}}]});
        let r = parse_reviews(&body);
        assert_eq!(r, parse_reviews(&json!({"response": body})), "the documented address says the same in another wrapping");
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
