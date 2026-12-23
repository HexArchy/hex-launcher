//! Extra data for the details screen: PCGamingWiki facts, local Steam screenshots, HowLongToBeat (opt-in, unofficial) and,
//! once the user sets it up, achievements and friends activity.
//!
//! Everything is public data and nothing is needed by default. The optional Steam Web API key is typed in settings and kept
//! in the encrypted account vault (Windows DPAPI, like the sign-in keys). `extras.json` holds only the switches. An older
//! plain-text key is moved into the vault at first start and wiped from the file and its `.bak`. The key never appears in
//! settings, backups or diagnostics, and is sent to api.steampowered.com only.
//!
//! Every fetch goes through the host allow-list of `hex_shop::net`, a courtesy rate gate per service and a disk cache.
//! A failure hides the block (the commands answer `null`) and never shows an error.

use crate::details::{cache_dir, now, read_cache, resolve_appid, safe_lang, write_cache};
use crate::state::AppState;
use hex_core::Source;
use hex_shop::net::{enc, Http, NetError, RateGate, UreqHttp};
use hex_store::persist;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, State};

type CmdResult<T> = Result<T, String>;

const PCGW_TTL: i64 = 7 * 86_400;
const HLTB_TTL: i64 = 30 * 86_400;
const ACH_TTL: i64 = 15 * 60;
const FRIENDS_TTL: i64 = 5 * 60;
const FAIL_PAUSE: Duration = Duration::from_secs(10 * 60);

// ------------------------------------------------------------------ the user's opt-in settings

#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct CfgData {
    /// Achievements and friends activity (needs a profile link / id, or the key).
    pub(crate) enabled: bool,
    /// Optional Steam Web API key. Never sent to the UI, never logged. It lives in the vault; this field is only read from an
    /// old `extras.json` (migration) and never written back.
    #[serde(skip_serializing)]
    pub(crate) key: String,
    /// Steam profile: a link, an id64 or a custom name. Empty = the account Steam is signed in with on this PC.
    pub(crate) profile: String,
    /// HowLongToBeat lookups (unofficial service, off by default).
    hltb: bool,
}

pub struct Cfg {
    path: PathBuf,
    inner: Mutex<CfgData>,
    vault: Arc<hex_accounts::Accounts>,
}

/// Name of the key in the account vault.
const VAULT_KEY: &str = "steam-web-api-key";

/// What the UI may know: whether a key exists, never the key.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CfgView {
    pub enabled: bool,
    pub has_key: bool,
    pub profile: String,
    pub hltb: bool,
}

impl Cfg {
    pub fn open(root: &Path, vault: Arc<hex_accounts::Accounts>) -> Cfg {
        let path = root.join("extras.json");
        let mut d = persist::read_json_lenient::<CfgData>(&path).ok().and_then(|(v, _)| v).unwrap_or_default();
        if !d.key.is_empty() {
            // migration: the key used to be kept in plain text here; wipe it from the files only once the vault has it
            let stored = vault.put_named(VAULT_KEY, key_credential(&d.key)).is_ok();
            if stored {
                let _ = persist::write_json_atomic(&path, &d);
                let _ = std::fs::remove_file(persist::backup_path(&path));
            }
        } else {
            d.key = vault.named_credential(VAULT_KEY).and_then(|c| c.access_token).unwrap_or_default();
        }
        Cfg { path, inner: Mutex::new(d), vault }
    }
    pub(crate) fn data(&self) -> CfgData {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    pub fn view(&self) -> CfgView {
        let d = self.data();
        CfgView { enabled: d.enabled, has_key: !d.key.is_empty(), profile: d.profile, hltb: d.hltb }
    }
    /// Patch: `None` leaves a value as it is; an empty key / profile clears it.
    pub fn patch(&self, enabled: Option<bool>, key: Option<String>, profile: Option<String>, hltb: Option<bool>) -> Result<(), String> {
        let mut d = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(k) = key {
            let k = k.trim().to_string();
            if !k.is_empty() && !(k.len() == 32 && k.chars().all(|c| c.is_ascii_hexdigit())) {
                return Err("that is not a Steam Web API key".into());
            }
            if k.is_empty() {
                self.vault.remove_named(VAULT_KEY).map_err(|e| e.to_string())?;
            } else {
                self.vault.put_named(VAULT_KEY, key_credential(&k)).map_err(|e| e.to_string())?;
            }
            d.key = k;
        }
        if let Some(p) = profile {
            let p = p.trim().to_string();
            if p.chars().count() > 200 || p.chars().any(|c| c.is_control() || c.is_whitespace()) {
                return Err("bad profile".into());
            }
            d.profile = p;
        }
        if let Some(e) = enabled {
            d.enabled = e;
        }
        if let Some(h) = hltb {
            d.hltb = h;
        }
        persist::write_json_atomic(&self.path, &*d).map_err(|e| e.to_string())
    }
}

fn key_credential(key: &str) -> hex_accounts::Credential {
    hex_accounts::Credential { access_token: Some(key.to_string()), ..Default::default() }
}

// ------------------------------------------------------------------ network plumbing

thread_local! {
    /// Set when a call on this thread was refused by our own rate gate: that failure says nothing about the service.
    static CAPPED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(crate) struct Gated<'a> {
    pub(crate) http: &'a dyn Http,
    pub(crate) gate: &'a RateGate,
}

impl Http for Gated<'_> {
    fn get(&self, url: &str) -> Result<Vec<u8>, NetError> {
        self.admit()?;
        self.http.get(url)
    }
    fn post_json(&self, url: &str, headers: &[(&str, &str)], body: &str) -> Result<Vec<u8>, NetError> {
        self.admit()?;
        self.http.post_json(url, headers, body)
    }
}

impl Gated<'_> {
    fn admit(&self) -> Result<(), NetError> {
        if self.gate.acquire() {
            return Ok(());
        }
        CAPPED.with(|c| c.set(true));
        Err(NetError::Capped)
    }
}

pub(crate) fn http() -> Option<&'static UreqHttp> {
    static H: OnceLock<Option<UreqHttp>> = OnceLock::new();
    H.get_or_init(|| UreqHttp::new().ok()).as_ref()
}

pub(crate) fn gate(which: &str) -> &'static RateGate {
    static PCGW: OnceLock<RateGate> = OnceLock::new();
    static HLTB: OnceLock<RateGate> = OnceLock::new();
    static STEAM: OnceLock<RateGate> = OnceLock::new();
    match which {
        "pcgw" => PCGW.get_or_init(|| RateGate::new(Duration::from_millis(1500), 30, Duration::from_secs(300))),
        "hltb" => HLTB.get_or_init(|| RateGate::new(Duration::from_millis(2500), 12, Duration::from_secs(300))),
        _ => STEAM.get_or_init(|| RateGate::new(Duration::from_millis(600), 60, Duration::from_secs(300))),
    }
}

static FAILED: Mutex<std::collections::BTreeMap<String, Instant>> = Mutex::new(std::collections::BTreeMap::new());

/// Services that failed lately are left alone for a while (offline: no timeout on every opening of a screen).
pub(crate) fn recently_failed(key: &str) -> bool {
    FAILED.lock().unwrap_or_else(|e| e.into_inner()).get(key).is_some_and(|t| t.elapsed() < FAIL_PAUSE)
}
pub(crate) fn mark_failed(key: &str) {
    FAILED.lock().unwrap_or_else(|e| e.into_inner()).insert(key.to_string(), Instant::now());
}
pub(crate) fn forget_failed(key: &str) {
    FAILED.lock().unwrap_or_else(|e| e.into_inner()).remove(key);
}

/// Cache-first fetch shared by all blocks: fresh cache, else the network (when allowed), else a stale copy, else nothing.
pub(crate) fn cached<T: Serialize + for<'d> Deserialize<'d>>(
    path: &Path,
    ttl: i64,
    fail_key: &str,
    fetch: impl FnOnce() -> Result<Option<T>, ()>,
) -> Option<T> {
    let from = |v: Value| serde_json::from_value::<Option<T>>(v).ok().flatten();
    if let Some(v) = read_cache(path, ttl, false) {
        // an entry from an older build that no longer parses (a new field) is a miss, not "nothing" for the whole TTL
        if serde_json::from_value::<Option<T>>(v.clone()).is_ok() {
            return from(v);
        }
    }
    if recently_failed(fail_key) {
        return read_cache(path, 0, true).and_then(from);
    }
    CAPPED.with(|c| c.set(false));
    match fetch() {
        Ok(v) => {
            if let Ok(j) = serde_json::to_value(&v) {
                write_cache(path, &j);
            }
            v
        }
        Err(()) => {
            // only a real failure pauses the service (for every game): running out of our own budget does not
            if !CAPPED.with(|c| c.replace(false)) {
                mark_failed(fail_key);
            }
            read_cache(path, 0, true).and_then(from)
        }
    }
}

// ------------------------------------------------------------------ PCGamingWiki

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pcgw {
    pub title: String,
    pub url: String,
    /// Windows save locations, readable (`%APPDATA%\Game`).
    pub saves: Vec<String>,
    /// Every save location of the page with its "system" column, for the save backup (`saves.rs`). Empty in older cache entries.
    #[serde(default)]
    pub save_rows: Vec<SaveRow>,
    /// Cloud sync services that hold the saves; None = the wiki does not say.
    pub cloud: Option<Vec<String>>,
    /// true | false | hackable | limited (None = unknown).
    pub hdr: Option<String>,
    pub ultrawide: Option<String>,
    /// full | yes | limited | hackable | no.
    pub controller: Option<String>,
    /// Multiplayer facts for "can we play together". None in entries of an older build.
    #[serde(default)]
    pub net: Option<crate::social::together::Net>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveRow {
    /// Lower case: `windows`, `steam`, `os x`, ...
    pub os: String,
    pub path: String,
}

fn norm_key(k: &str) -> String {
    k.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// `|key = value` lines of the page: the first one of each key wins.
pub(crate) fn fields(wt: &str) -> HashMap<String, String> {
    let mut m = HashMap::new();
    for line in wt.lines() {
        let Some(rest) = line.trim_start().strip_prefix('|') else { continue };
        let Some((k, v)) = rest.split_once('=') else { continue };
        let v = v.split("<!--").next().unwrap_or("").trim();
        m.entry(norm_key(k)).or_insert_with(|| v.to_string());
    }
    m
}

fn state_of(v: Option<&String>) -> Option<String> {
    let v = v?.trim().to_lowercase();
    matches!(v.as_str(), "true" | "false" | "hackable" | "limited").then_some(v)
}

/// Inner text of every `{{head ...}}` template, nesting respected.
pub(crate) fn templates<'a>(wt: &'a str, head: &str) -> Vec<&'a str> {
    let b = wt.as_bytes();
    let head = head.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut i = 0;
    while i + 1 < b.len() {
        if b[i] == b'{' && b[i + 1] == b'{' {
            let (mut depth, mut j, mut end) = (0i32, i, None);
            while j + 1 < b.len() {
                if b[j] == b'{' && b[j + 1] == b'{' {
                    depth += 1;
                    j += 2;
                } else if b[j] == b'}' && b[j + 1] == b'}' {
                    depth -= 1;
                    j += 2;
                    if depth == 0 {
                        end = Some(j);
                        break;
                    }
                } else {
                    j += 1;
                }
            }
            let Some(e) = end else { break };
            let inner = &wt[i + 2..e - 2];
            if inner.len() >= head.len() && inner.is_char_boundary(head.len()) && inner[..head.len()].eq_ignore_ascii_case(&head) {
                out.push(inner);
            }
            i += 2;
        } else {
            i += 1;
        }
    }
    out
}

/// Top-level `|` split of a template body.
pub(crate) fn split_top(s: &str) -> Vec<&str> {
    let b = s.as_bytes();
    let (mut depth, mut start, mut out, mut i) = (0i32, 0usize, Vec::new(), 0usize);
    while i < b.len() {
        match b[i] {
            b'{' | b'[' if i + 1 < b.len() && b[i + 1] == b[i] => {
                depth += 1;
                i += 1;
            }
            b'}' | b']' if i + 1 < b.len() && b[i + 1] == b[i] => {
                depth -= 1;
                i += 1;
            }
            b'|' if depth == 0 => {
                out.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    out.push(&s[start..]);
    out
}

/// `{{P|appdata}}\Game\{{P|uid}}` -> `%APPDATA%\Game\<user id>`.
fn readable_path(raw: &str) -> String {
    let mut out = String::new();
    let mut rest = raw;
    while let Some(i) = rest.find("{{") {
        out.push_str(&rest[..i]);
        let Some(e) = rest[i..].find("}}") else {
            rest = "";
            break;
        };
        let inner = &rest[i + 2..i + e];
        let mut parts = inner.split('|');
        let name = parts.next().unwrap_or("").trim().to_lowercase();
        let arg = parts.next().unwrap_or("").trim().to_lowercase();
        if name == "p" || name == "path" {
            let known = match arg.as_str() {
                "appdata" => "%APPDATA%",
                "localappdata" => "%LOCALAPPDATA%",
                "localappdatalow" => "%USERPROFILE%\\AppData\\LocalLow",
                "userprofile" => "%USERPROFILE%",
                "userprofile\\documents" => "%USERPROFILE%\\Documents",
                "programdata" => "%PROGRAMDATA%",
                "public" => "%PUBLIC%",
                "game" => "<game folder>",
                "steam" => "<Steam folder>",
                "uid" => "<user id>",
                "username" => "<user name>",
                "hkcu" => "HKEY_CURRENT_USER",
                "hklm" => "HKEY_LOCAL_MACHINE",
                other => {
                    out.push('<');
                    out.push_str(other);
                    out.push('>');
                    ""
                }
            };
            out.push_str(known);
        }
        rest = &rest[i + e + 2..];
    }
    out.push_str(rest);
    out.replace("[[", "").replace("]]", "").replace("<!--", "").trim().to_string()
}

pub fn parse_pcgw(title: &str, wt: &str) -> Pcgw {
    let f = fields(wt);
    let mut saves: Vec<String> = Vec::new();
    let mut save_rows: Vec<SaveRow> = Vec::new();
    for t in templates(wt, "Game data/saves") {
        let parts = split_top(t);
        let os = parts.get(1).map(|s| s.trim().to_lowercase()).unwrap_or_default();
        for path in parts.iter().skip(2).map(|p| readable_path(p)).filter(|p| !p.is_empty() && p.len() < 260) {
            if save_rows.len() < 24 {
                save_rows.push(SaveRow { os: os.clone(), path });
            }
        }
    }
    for t in templates(wt, "Game data/saves") {
        let parts = split_top(t);
        let os = parts.get(1).map(|s| s.trim().to_lowercase()).unwrap_or_default();
        if !(os == "windows" || os == "microsoft windows") {
            continue;
        }
        let p = readable_path(&parts[2.min(parts.len())..].join("|"));
        if !p.is_empty() && p.len() < 260 && !saves.contains(&p) {
            saves.push(p);
        }
        if saves.len() >= 3 {
            break;
        }
    }
    const CLOUDS: [(&str, &str); 6] = [
        ("steam cloud", "Steam"),
        ("epic games launcher", "Epic"),
        ("gog galaxy", "GOG Galaxy"),
        ("ubisoft connect", "Ubisoft Connect"),
        ("origin", "EA app"),
        ("xbox cloud", "Xbox"),
    ];
    let known: Vec<(&str, Option<String>)> = CLOUDS.iter().map(|(k, n)| (*n, state_of(f.get(*k)))).collect();
    let cloud =
        known.iter().any(|(_, s)| s.is_some()).then(|| known.iter().filter(|(_, s)| s.as_deref() == Some("true")).map(|(n, _)| n.to_string()).collect());
    let (cs, full) = (state_of(f.get("controller support")), state_of(f.get("full controller support")));
    let controller = if full.as_deref() == Some("true") {
        Some("full".to_string())
    } else {
        cs.map(|c| match c.as_str() {
            "true" => "yes".to_string(),
            "false" => "no".to_string(),
            other => other.to_string(),
        })
    };
    Pcgw {
        title: title.to_string(),
        url: format!("https://www.pcgamingwiki.com/wiki/{}", enc(&title.replace(' ', "_")).replace("%2F", "/")),
        saves,
        save_rows,
        cloud,
        hdr: state_of(f.get("hdr")),
        ultrawide: state_of(f.get("ultrawidescreen")),
        controller,
        net: Some(crate::social::together::parse(wt)),
    }
}

fn has_pcgw_data(p: &Pcgw) -> bool {
    !p.saves.is_empty()
        || p.cloud.is_some()
        || p.hdr.is_some()
        || p.ultrawide.is_some()
        || p.controller.is_some()
        || p.net.as_ref().is_some_and(|n| n.online.is_some())
}

fn between<'a>(s: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let i = s.find(open)? + open.len();
    let j = s[i..].find(close)?;
    Some(&s[i..i + j])
}

fn wiki_page(http: &dyn Http, page: &str) -> Result<Value, ()> {
    let url = format!("https://www.pcgamingwiki.com/w/api.php?action=parse&page={}&prop=wikitext&format=json&redirects=1", enc(page));
    serde_json::from_slice(&http.get(&url).map_err(|_| ())?).map_err(|_| ())
}

fn wikitext(v: &Value) -> Option<&str> {
    v.pointer("/parse/wikitext/*").or_else(|| v.pointer("/parse/wikitext")).and_then(Value::as_str)
}

/// A game Steam does not have: the page with exactly this title. Only the title is sent.
fn fetch_pcgw_title(http: &dyn Http, title: &str) -> Result<Option<Pcgw>, ()> {
    let name: String = title.chars().filter(|c| !matches!(c, '™' | '®' | '©')).collect();
    let name = name.trim();
    if name.is_empty() || name.len() > 200 || name.contains(['#', '<', '>', '[', ']', '|', '{', '}', '_']) {
        return Ok(None);
    }
    let v = wiki_page(http, name)?;
    if v.pointer("/error/code").and_then(Value::as_str) == Some("missingtitle") {
        return Ok(None);
    }
    let wt = wikitext(&v).ok_or(())?;
    let page = v.pointer("/parse/title").and_then(Value::as_str).ok_or(())?;
    // a redirect to another game of the series is not ours; a page that is no game has no infobox
    if hex_sources::normalize_title(page) != hex_sources::normalize_title(name) || !wt.contains("{{Infobox game") {
        return Ok(None);
    }
    Ok(Some(parse_pcgw(page, wt)).filter(has_pcgw_data))
}

/// Ok(None): the wiki has no page for this appid. Err: the service could not be asked.
fn fetch_pcgw(http: &dyn Http, appid: u32) -> Result<Option<Pcgw>, ()> {
    let html = match http.get(&format!("https://www.pcgamingwiki.com/api/appid.php?appid={appid}")) {
        Ok(b) => String::from_utf8_lossy(&b).into_owned(),
        Err(NetError::NotFound) => return Ok(None),
        Err(_) => return Err(()),
    };
    // an unknown id lands on a list page, which has no article marker
    if !html.contains("\"wgIsArticle\":true") || !html.contains("\"wgNamespaceNumber\":0,") {
        return Ok(None);
    }
    let (Some(page), Some(title)) = (between(&html, "\"wgPageName\":\"", "\""), between(&html, "\"wgTitle\":\"", "\"")) else { return Ok(None) };
    if page.is_empty() || page.len() > 200 || page.contains(['\\', '"', '#', '?', '&']) {
        return Ok(None);
    }
    let v = wiki_page(http, page)?;
    let wt = wikitext(&v).ok_or(())?;
    // a page for another game (shared redirects) is not ours
    let ids = fields(wt);
    let mine = ["steam appid", "steam appid side"].iter().filter_map(|k| ids.get(*k)).any(|v| v.split(',').any(|x| x.trim() == appid.to_string()));
    if !mine {
        return Ok(None);
    }
    Ok(Some(parse_pcgw(&title.replace("\\u0027", "'"), wt)).filter(has_pcgw_data))
}

fn pcgw_blocking(app: &AppHandle, id: &str) -> Option<Pcgw> {
    pcgw_for(app, resolve_appid(app, id)?)
}

pub(crate) fn pcgw_for(app: &AppHandle, appid: u32) -> Option<Pcgw> {
    pcgw_within(app, appid, PCGW_TTL)
}

/// What is on disk already, however old: for a hidden game nothing is asked in the background.
pub(crate) fn pcgw_cached(app: &AppHandle, appid: u32) -> Option<Pcgw> {
    let v = read_cache(&cache_dir(app)?.join(format!("pcgw-{appid}.json")), PCGW_TTL, true)?;
    serde_json::from_value::<Option<Pcgw>>(v).ok().flatten()
}

/// Like `pcgw_for`, but an entry an older build wrote without the multiplayer facts is read again.
pub(crate) fn pcgw_net(app: &AppHandle, appid: u32) -> Option<Pcgw> {
    let p = pcgw_for(app, appid)?;
    if p.net.is_some() {
        return Some(p);
    }
    pcgw_within(app, appid, 0)
}

pub(crate) fn pcgw_by_title(app: &AppHandle, title: &str) -> Option<Pcgw> {
    let name = fold(title);
    if name.is_empty() {
        return None;
    }
    let path = cache_dir(app)?.join(format!("pcgw-t-{}.json", hex_shop::net::enc(&name).replace('%', "").chars().take(120).collect::<String>()));
    cached(&path, PCGW_TTL, "pcgw", || {
        let h = http().ok_or(())?;
        fetch_pcgw_title(&Gated { http: h, gate: gate("pcgw") }, title)
    })
}

fn pcgw_within(app: &AppHandle, appid: u32, ttl: i64) -> Option<Pcgw> {
    let path = cache_dir(app)?.join(format!("pcgw-{appid}.json"));
    cached(&path, ttl, "pcgw", || {
        let h = http().ok_or(())?;
        fetch_pcgw(&Gated { http: h, gate: gate("pcgw") }, appid)
    })
}

#[tauri::command]
pub async fn get_pcgw(app: AppHandle, id: String) -> CmdResult<Option<Pcgw>> {
    tauri::async_runtime::spawn_blocking(move || pcgw_blocking(&app, &id)).await.map_err(|e| e.to_string())
}

// ------------------------------------------------------------------ HowLongToBeat (feature flag, unofficial, quiet)

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hltb {
    pub name: String,
    /// Hours (rounded to half an hour); None = nobody reported it.
    pub main: Option<f32>,
    pub plus: Option<f32>,
    pub full: Option<f32>,
}

fn fold(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

fn hours(v: Option<&Value>) -> Option<f32> {
    let s = v?.as_f64()?;
    (s > 0.0).then(|| ((s / 1800.0).round() / 2.0) as f32).filter(|h| *h > 0.0)
}

pub fn parse_hltb(body: &Value, title: &str) -> Option<Hltb> {
    let list = body.get("data")?.as_array()?;
    let want = fold(title);
    let hit = list.iter().find(|g| g.get("game_name").and_then(Value::as_str).is_some_and(|n| fold(n) == want)).or_else(|| {
        list.first().filter(|g| {
            g.get("game_name").and_then(Value::as_str).is_some_and(|n| {
                let n = fold(n);
                !want.is_empty() && (n.starts_with(&want) || want.starts_with(&n)) && n.len().min(want.len()) * 10 >= n.len().max(want.len()) * 7
            })
        })
    })?;
    let r = Hltb {
        name: hit.get("game_name")?.as_str()?.to_string(),
        main: hours(hit.get("comp_main")),
        plus: hours(hit.get("comp_plus")),
        full: hours(hit.get("comp_100")),
    };
    (r.main.is_some() || r.plus.is_some() || r.full.is_some()).then_some(r)
}

fn fetch_hltb(http: &dyn Http, title: &str) -> Result<Option<Hltb>, ()> {
    let init = http.get(&format!("https://howlongtobeat.com/api/search/init?t={}", now() * 1000)).map_err(|_| ())?;
    let init: Value = serde_json::from_slice(&init).map_err(|_| ())?;
    let s = |k: &str| init.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let (token, hp_key, hp_val) = (s("token"), s("hpKey"), s("hpVal"));
    if token.is_empty() || hp_key.is_empty() {
        return Err(());
    }
    let terms: Vec<&str> = title.split_whitespace().take(8).collect();
    let mut body = json!({
        "searchType": "games", "searchTerms": terms, "searchPage": 1, "size": 5,
        "searchOptions": {
            "games": { "userId": 0, "platform": "", "sortCategory": "popular", "rangeCategory": "main", "rangeTime": { "min": null, "max": null },
                "gameplay": { "perspective": "", "flow": "", "genre": "", "difficulty": "" }, "rangeYear": { "min": "", "max": "" }, "modifier": "" },
            "users": { "sortCategory": "postcount" }, "lists": { "sortCategory": "follows" }, "filter": "", "sort": 0, "randomizer": 0 },
        "useCache": true,
    });
    body[hp_key.as_str()] = Value::String(hp_val.clone());
    let out = match http.post_json(
        "https://howlongtobeat.com/api/search",
        &[("x-auth-token", &token), ("x-hp-key", &hp_key), ("x-hp-val", &hp_val)],
        &body.to_string(),
    ) {
        Ok(b) => b,
        Err(NetError::NotFound) => return Ok(None),
        Err(_) => return Err(()),
    };
    let v: Value = serde_json::from_slice(&out).map_err(|_| ())?;
    Ok(parse_hltb(&v, title))
}

fn hltb_file(dir: &Path, title: &str) -> PathBuf {
    dir.join(format!("hltb-{}.json", fold(title).chars().take(60).collect::<String>()))
}

/// Where cached times to beat are; `None` while the user has HowLongToBeat switched off.
pub(crate) fn hltb_dir(app: &AppHandle) -> Option<PathBuf> {
    app.state::<AppState>().extras.view().hltb.then(|| cache_dir(app)).flatten()
}

/// Hours of the main story from the cache (any age), never from the network.
pub(crate) fn hltb_cached_main(dir: &Path, title: &str) -> Option<f32> {
    serde_json::from_value::<Option<Hltb>>(read_cache(&hltb_file(dir, title.trim()), 0, true)?).ok()??.main
}

fn hltb_blocking(app: &AppHandle, id: &str, title: &str) -> Option<Hltb> {
    let state = app.state::<AppState>();
    if !state.extras.view().hltb {
        return None;
    }
    let title = state.store.lock().ok().and_then(|s| s.game(id)).map(|g| g.title).unwrap_or_else(|| title.to_string());
    let title = title.trim().to_string();
    if title.is_empty() || title.len() > 120 {
        return None;
    }
    let path = hltb_file(&cache_dir(app)?, &title);
    cached(&path, HLTB_TTL, "hltb", || {
        let h = http().ok_or(())?;
        fetch_hltb(&Gated { http: h, gate: gate("hltb") }, &title)
    })
}

#[tauri::command]
pub async fn get_hltb(app: AppHandle, id: String, title: Option<String>) -> CmdResult<Option<Hltb>> {
    tauri::async_runtime::spawn_blocking(move || hltb_blocking(&app, &id, title.as_deref().unwrap_or(""))).await.map_err(|e| e.to_string())
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryHltb {
    /// The "time to beat" switch is on.
    pub enabled: bool,
    /// Game id -> hours for the main story, only what is already on disk.
    pub hours: std::collections::BTreeMap<String, f32>,
}

/// Background lookups: the service is unofficial, so one game in two minutes (which also leaves most of the rate gate's budget
/// to the game page) and a short run per app start.
const HLTB_WARM_MAX: usize = 40;
const HLTB_WARM_GAP: Duration = Duration::from_secs(120);
static HLTB_WARMING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Main-story hours per library game from the disk cache (the library filter). `warm`: also look a few missing games up in the
/// background (once per app start), installed ones first, but only while the user's switch is on.
#[tauri::command]
pub async fn library_hltb(app: AppHandle, warm: bool) -> CmdResult<LibraryHltb> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut out = LibraryHltb { enabled: state.extras.view().hltb, ..Default::default() };
        let mut games = state.store.lock().map_err(|e| e.to_string())?.games();
        games.sort_by_key(|g| !g.installed);
        let Some(dir) = cache_dir(&app) else { return Ok(out) };
        let mut missing = Vec::new();
        for g in games {
            let (id, title) = (g.id, g.title.trim().to_string());
            if title.is_empty() || title.len() > 120 {
                continue;
            }
            match read_cache(&hltb_file(&dir, &title), HLTB_TTL, true) {
                Some(v) => {
                    if let Some(h) = serde_json::from_value::<Option<Hltb>>(v).ok().flatten().and_then(|h| h.main.or(h.plus)) {
                        out.hours.insert(id, h);
                    }
                }
                // the service gets the title: a hidden game or one added by hand is asked about only when its page is opened
                None if g.hidden || g.source == hex_core::Source::Custom => {}
                None => missing.push((id, title)),
            }
        }
        if warm && out.enabled && !missing.is_empty() && !HLTB_WARMING.swap(true, std::sync::atomic::Ordering::SeqCst) {
            let app = app.clone();
            std::thread::spawn(move || {
                for (id, title) in missing.into_iter().take(HLTB_WARM_MAX) {
                    // up to a few hundred lookups: none of them next to a running game
                    while app.state::<AppState>().launch.any_active() {
                        std::thread::sleep(Duration::from_secs(15));
                    }
                    if recently_failed("hltb") {
                        break;
                    }
                    if app.state::<AppState>().store.lock().map_or(true, |s| s.all_hidden(std::slice::from_ref(&id))) {
                        continue; // hidden since the list was made
                    }
                    let _ = hltb_blocking(&app, &id, &title);
                    let _ = tauri::Emitter::emit(&app, "genres-updated", 0);
                    std::thread::sleep(HLTB_WARM_GAP);
                }
            });
        }
        Ok(out)
    })
    .await
    .map_err(|e| e.to_string())?
}

// ------------------------------------------------------------------ Steam account: achievements and friends

fn steam_id64(s: &str) -> bool {
    s.len() == 17 && s.starts_with("7656") && s.chars().all(|c| c.is_ascii_digit())
}

/// Profile text -> `Id(id64)` or `Vanity(name)`: a link, an id64 or a custom name.
#[derive(Debug, PartialEq, Eq)]
enum Profile {
    Id(String),
    Vanity(String),
}

fn parse_profile(s: &str) -> Option<Profile> {
    let s = s.trim().trim_end_matches('/');
    let tail = s.split_once("steamcommunity.com/").map(|x| x.1).unwrap_or(s);
    let tail = tail.split(['?', '#']).next().unwrap_or("");
    let (kind, name) = match tail.split_once('/') {
        Some((k, n)) => (k, n.split('/').next().unwrap_or("")),
        None => ("", tail),
    };
    let name = name.trim();
    if name.is_empty() || name.len() > 64 || !name.chars().all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c)) {
        return None;
    }
    if steam_id64(name) && (kind == "profiles" || kind.is_empty()) {
        return Some(Profile::Id(name.to_string()));
    }
    (kind == "id" || kind.is_empty()).then(|| Profile::Vanity(name.to_string()))
}

/// The id64 of the most recent account in `config/loginusers.vdf`.
fn loginusers_id(steam_root: &Path) -> Option<String> {
    let t = std::fs::read_to_string(steam_root.join("config").join("loginusers.vdf")).ok()?;
    let mut cur: Option<String> = None;
    let mut first: Option<String> = None;
    for line in t.lines() {
        let l = line.trim();
        let q: Vec<&str> = l.split('"').collect();
        if q.len() == 3 && steam_id64(q[1]) {
            cur = Some(q[1].to_string());
            first.get_or_insert_with(|| q[1].to_string());
        } else if q.len() >= 4 && q[1].eq_ignore_ascii_case("mostrecent") && q[3] == "1" {
            if let Some(c) = &cur {
                return Some(c.clone());
            }
        }
    }
    first
}

fn xml_tag(s: &str, name: &str) -> Option<String> {
    let open = format!("<{name}>");
    let i = s.find(&open)? + open.len();
    let j = s[i..].find(&format!("</{name}>"))?;
    let v = s[i..i + j].trim();
    let v = v.strip_prefix("<![CDATA[").and_then(|x| x.strip_suffix("]]>")).unwrap_or(v);
    Some(v.trim().to_string())
}

fn resolve_vanity(http: &dyn Http, name: &str) -> Option<String> {
    let b = http.get(&format!("https://steamcommunity.com/id/{}?xml=1", enc(name))).ok()?;
    xml_tag(&String::from_utf8_lossy(&b), "steamID64").filter(|i| steam_id64(i))
}

pub(crate) fn steam_account(app: &AppHandle, http: &dyn Http) -> Option<String> {
    let state = app.state::<AppState>();
    let p = state.extras.data().profile;
    if !p.is_empty() {
        return match parse_profile(&p)? {
            Profile::Id(i) => Some(i),
            Profile::Vanity(v) => resolve_vanity(http, &v),
        };
    }
    if let Some(i) = state.accounts.credential(Source::Steam).and_then(|c| c.user_id).filter(|i| steam_id64(i)) {
        return Some(i);
    }
    loginusers_id(&hex_store::steamart::steam_root_from(&state.sources)?)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ach {
    pub name: String,
    pub desc: String,
    pub unlocked: bool,
    pub at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Achievements {
    pub unlocked: u32,
    pub total: u32,
    /// The latest unlocked ones, then a few still locked.
    pub items: Vec<Ach>,
}

fn summarize(mut all: Vec<Ach>) -> Option<Achievements> {
    if all.is_empty() {
        return None;
    }
    let (total, unlocked) = (all.len() as u32, all.iter().filter(|a| a.unlocked).count() as u32);
    all.sort_by(|a, b| b.unlocked.cmp(&a.unlocked).then(b.at.cmp(&a.at)));
    let mut items: Vec<Ach> = all.iter().filter(|a| a.unlocked).take(8).cloned().collect();
    items.extend(all.iter().filter(|a| !a.unlocked).take(4).cloned());
    Some(Achievements { unlocked, total, items })
}

/// Public profile XML (`/stats/<appid>?xml=1`).
pub fn parse_ach_xml(xml: &str) -> Option<Achievements> {
    let mut all = Vec::new();
    for block in xml.split("<achievement ").skip(1).take(1000) {
        let head = block.split('>').next().unwrap_or("");
        let end = block.find("</achievement>").unwrap_or(block.len());
        let b = &block[..end];
        let name = xml_tag(b, "name").filter(|n| !n.is_empty());
        let Some(name) = name else { continue };
        all.push(Ach {
            name,
            desc: xml_tag(b, "description").unwrap_or_default(),
            unlocked: head.contains("closed=\"1\""),
            at: xml_tag(b, "unlockTimestamp").and_then(|t| t.parse().ok()).filter(|t| *t > 0),
        });
    }
    summarize(all)
}

/// Web API answer of GetPlayerAchievements.
pub fn parse_ach_json(v: &Value) -> Option<Achievements> {
    let p = v.get("playerstats")?;
    if p.get("success").and_then(Value::as_bool) == Some(false) {
        return None;
    }
    let all = p
        .get("achievements")?
        .as_array()?
        .iter()
        .map(|a| Ach {
            name: a.get("name").and_then(Value::as_str).or_else(|| a.get("apiname").and_then(Value::as_str)).unwrap_or("").to_string(),
            desc: a.get("description").and_then(Value::as_str).unwrap_or("").to_string(),
            unlocked: a.get("achieved").and_then(Value::as_i64) == Some(1),
            at: a.get("unlocktime").and_then(Value::as_i64).filter(|t| *t > 0),
        })
        .filter(|a| !a.name.is_empty())
        .collect();
    summarize(all)
}

fn fetch_ach(http: &dyn Http, key: &str, steamid: &str, appid: u32, lang: &str) -> Result<Option<Achievements>, ()> {
    let res = if key.is_empty() {
        http.get(&format!("https://steamcommunity.com/profiles/{steamid}/stats/{appid}?xml=1&l={lang}")).map(|b| parse_ach_xml(&String::from_utf8_lossy(&b)))
    } else {
        http.get(&format!("https://api.steampowered.com/ISteamUserStats/GetPlayerAchievements/v0001/?appid={appid}&key={key}&steamid={steamid}&l={lang}"))
            .map(|b| serde_json::from_slice::<Value>(&b).ok().and_then(|v| parse_ach_json(&v)))
    };
    match res {
        Ok(v) => Ok(v),
        Err(NetError::NotFound | NetError::Forbidden) => Ok(None), // private profile / game without achievements
        Err(_) => Err(()),
    }
}

#[tauri::command]
pub async fn get_achievements(app: AppHandle, id: String, lang: String) -> CmdResult<Option<Achievements>> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let cfg = state.extras.data();
        if !cfg.enabled {
            return None;
        }
        let appid = resolve_appid(&app, &id)?;
        let h = http()?;
        let g = Gated { http: h, gate: gate("steam") };
        let steamid = steam_account(&app, &g)?;
        let lang = safe_lang(&lang);
        let path = cache_dir(&app)?.join(format!("ach-{appid}-{steamid}-{lang}.json"));
        cached(&path, ACH_TTL, "ach", || fetch_ach(&g, &cfg.key, &steamid, appid, lang))
    })
    .await
    .map_err(|e| e.to_string())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Friend {
    pub name: String,
    pub game: String,
    pub same_game: bool,
    pub avatar: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Friends {
    pub total: u32,
    pub online: u32,
    /// Friends in a game right now, the ones in this game first.
    pub playing: Vec<Friend>,
}

pub fn parse_friends(players: &Value, total: u32, appid: u32) -> Friends {
    let list = players.pointer("/response/players").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut online = 0;
    let mut playing = Vec::new();
    for p in &list {
        if p.get("personastate").and_then(Value::as_u64).unwrap_or(0) > 0 {
            online += 1;
        }
        let gid = p.get("gameid").and_then(|g| g.as_str().map(str::to_string).or_else(|| g.as_u64().map(|n| n.to_string())));
        let Some(gid) = gid else { continue };
        let name = p.get("personaname").and_then(Value::as_str).unwrap_or("").to_string();
        if name.is_empty() {
            continue;
        }
        let avatar = p.get("avatarmedium").and_then(Value::as_str).filter(|u| u.starts_with("https://") && u.contains(".steamstatic.com/")).map(str::to_string);
        playing.push(Friend {
            name,
            game: p.get("gameextrainfo").and_then(Value::as_str).unwrap_or("").to_string(),
            same_game: gid == appid.to_string(),
            avatar,
        });
    }
    playing.sort_by(|a, b| b.same_game.cmp(&a.same_game).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    playing.truncate(8);
    Friends { total, online, playing }
}

fn fetch_friends(http: &dyn Http, key: &str, steamid: &str, appid: u32) -> Result<Option<Friends>, ()> {
    let list = match http.get(&format!("https://api.steampowered.com/ISteamUser/GetFriendList/v1/?key={key}&steamid={steamid}&relationship=friend")) {
        Ok(b) => b,
        Err(NetError::NotFound | NetError::Forbidden) => return Ok(None), // private friend list
        Err(_) => return Err(()),
    };
    let v: Value = serde_json::from_slice(&list).map_err(|_| ())?;
    let ids: Vec<String> = v
        .pointer("/friendslist/friends")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|f| f.get("steamid").and_then(Value::as_str)).filter(|i| steam_id64(i)).take(300).map(str::to_string).collect())
        .unwrap_or_default();
    if ids.is_empty() {
        return Ok(None);
    }
    let mut players = json!({ "response": { "players": [] } });
    for chunk in ids.chunks(100) {
        let Ok(b) = http.get(&format!("https://api.steampowered.com/ISteamUser/GetPlayerSummaries/v2/?key={key}&steamids={}", chunk.join(","))) else {
            return Err(());
        };
        let part: Value = serde_json::from_slice(&b).map_err(|_| ())?;
        if let (Some(dst), Some(src)) =
            (players.pointer_mut("/response/players").and_then(Value::as_array_mut), part.pointer("/response/players").and_then(Value::as_array))
        {
            dst.extend(src.iter().cloned());
        }
    }
    Ok(Some(parse_friends(&players, ids.len() as u32, appid)))
}

#[tauri::command]
pub async fn get_friends(app: AppHandle, id: String) -> CmdResult<Option<Friends>> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let cfg = state.extras.data();
        if !cfg.enabled || cfg.key.is_empty() {
            return None; // friends need the key; without one the block stays hidden
        }
        let appid = resolve_appid(&app, &id)?;
        let h = http()?;
        let g = Gated { http: h, gate: gate("steam") };
        let steamid = steam_account(&app, &g)?;
        let path = cache_dir(&app)?.join(format!("friends-{steamid}-{appid}.json"));
        cached(&path, FRIENDS_TTL, "friends", || fetch_friends(&g, &cfg.key, &steamid, appid)).filter(|f| !f.playing.is_empty())
    })
    .await
    .map_err(|e| e.to_string())
}

// ------------------------------------------------------------------ settings commands

#[tauri::command(async)]
pub fn get_extras_settings(state: State<'_, AppState>) -> CfgView {
    state.extras.view()
}

#[tauri::command(async)]
pub fn set_extras_settings(
    state: State<'_, AppState>,
    enabled: Option<bool>,
    key: Option<String>,
    profile: Option<String>,
    hltb: Option<bool>,
) -> CmdResult<CfgView> {
    state.extras.patch(enabled, key, profile, hltb)?;
    Ok(state.extras.view())
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_shop::net::FakeHttp;

    const WIKI: &str = "{{Infobox game\n|steam appid  = 1245620\n|steam appid side = 2778580, 2778590\n}}\n\
{{Video\n|ultrawidescreen            = hackable\n|ultrawidescreen notes      = See [[#Modifications|Modifications]].\n|hdr                        = true <!-- tested -->\n}}\n\
{{Input\n|controller support        = true\n|full controller support   = true\n}}\n\
{{Save game cloud syncing\n|discord                   = \n|epic games launcher       = false\n|gog galaxy                = n/a\n|origin                    = \n|steam cloud               = true\n}}\n\
===Save game data location===\n{{Game data|\n{{Game data/saves|Windows|{{P|appdata}}\\EldenRing\\{{P|uid}}}}\n{{Game data/saves|Linux|{{P|steam}}/x}}\n{{Game data/saves|Microsoft Windows|{{P|userprofile\\documents}}\\Saves}}\n}}\n";

    #[test]
    fn pcgw_facts_from_wikitext() {
        let p = parse_pcgw("Elden Ring", WIKI);
        assert_eq!(p.hdr.as_deref(), Some("true"));
        assert_eq!(p.ultrawide.as_deref(), Some("hackable"));
        assert_eq!(p.controller.as_deref(), Some("full"));
        assert_eq!(p.cloud, Some(vec!["Steam".to_string()]));
        assert_eq!(p.saves, vec!["%APPDATA%\\EldenRing\\<user id>", "%USERPROFILE%\\Documents\\Saves"]);
        assert_eq!(p.url, "https://www.pcgamingwiki.com/wiki/Elden_Ring");
        assert!(has_pcgw_data(&p));
        assert!(!has_pcgw_data(&parse_pcgw("X", "{{Infobox game}}")));
    }

    #[test]
    fn pcgw_fetch_follows_the_appid_page_and_checks_the_id() {
        let page = r#"<script>RLCONF={"wgNamespaceNumber":0,"wgPageName":"Elden_Ring","wgTitle":"Elden Ring","wgIsArticle":true};</script>"#;
        let api = serde_json::to_string(&json!({ "parse": { "title": "Elden Ring", "wikitext": { "*": WIKI } } })).unwrap();
        let http = FakeHttp::new().with_contains("/api/appid.php?appid=1245620", page).with_contains("action=parse&page=Elden_Ring", api);
        let p = fetch_pcgw(&http, 1245620).unwrap().unwrap();
        assert_eq!(p.title, "Elden Ring");
        assert_eq!(fetch_pcgw(&http, 999).unwrap(), None, "unknown id: no page");
        let other = FakeHttp::new().with_contains("appid.php", page).with_contains(
            "action=parse",
            serde_json::to_string(&json!({ "parse": { "wikitext": { "*": "{{Infobox game\n|steam appid = 5\n}}\n|hdr = true" } } })).unwrap(),
        );
        assert_eq!(fetch_pcgw(&other, 1245620).unwrap(), None, "a page that lists another appid is not used");
        let down = FakeHttp::new();
        assert_eq!(fetch_pcgw(&down, 1), Ok(None), "NotFound is no page, not an outage");
    }

    #[test]
    fn hltb_matches_the_title_and_rounds_hours() {
        let v = json!({ "data": [
            { "game_name": "Elden Ring: Shadow of the Erdtree", "comp_main": 72000, "comp_plus": 0, "comp_100": 0 },
            { "game_name": "Elden Ring", "comp_main": 197_000, "comp_plus": 330_000, "comp_100": 576_000 } ] });
        let r = parse_hltb(&v, "ELDEN RING").unwrap();
        assert_eq!((r.name.as_str(), r.main, r.plus, r.full), ("Elden Ring", Some(54.5), Some(91.5), Some(160.0)));
        assert_eq!(parse_hltb(&json!({ "data": [] }), "x"), None);
        assert_eq!(parse_hltb(&json!({ "data": [{ "game_name": "Totally Different", "comp_main": 3600 }] }), "Hades"), None);
        assert_eq!(parse_hltb(&json!({ "data": [{ "game_name": "Hades", "comp_main": 0 }] }), "Hades"), None);
    }

    #[test]
    fn hltb_fetch_fails_quietly() {
        let http = FakeHttp::new();
        assert_eq!(fetch_hltb(&http, "Hades"), Err(()));
        let init = FakeHttp::new().with_contains("/api/search/init", r#"{"token":"t","hpKey":"k","hpVal":"v"}"#);
        // the transport cannot POST: still no panic, no data
        assert_eq!(fetch_hltb(&init, "Hades"), Err(()));
    }

    #[test]
    fn profile_forms() {
        assert_eq!(parse_profile("76561198000000000"), Some(Profile::Id("76561198000000000".into())));
        assert_eq!(parse_profile("https://steamcommunity.com/profiles/76561198000000000/"), Some(Profile::Id("76561198000000000".into())));
        assert_eq!(parse_profile("https://steamcommunity.com/id/some_name/games"), Some(Profile::Vanity("some_name".into())));
        assert_eq!(parse_profile("some_name"), Some(Profile::Vanity("some_name".into())));
        assert_eq!(parse_profile("https://example.com/id/x"), None);
        assert_eq!(parse_profile("bad name!"), None);
    }

    #[test]
    fn loginusers_picks_the_most_recent() {
        let d = std::env::temp_dir().join(format!("hex-test-lu-{}", std::process::id()));
        std::fs::create_dir_all(d.join("config")).unwrap();
        std::fs::write(d.join("config").join("loginusers.vdf"), "\"users\"\n{\n\t\"76561198000000001\"\n\t{\n\t\t\"AccountName\"\t\t\"a\"\n\t\t\"MostRecent\"\t\t\"0\"\n\t}\n\t\"76561198000000002\"\n\t{\n\t\t\"AccountName\"\t\t\"b\"\n\t\t\"MostRecent\"\t\t\"1\"\n\t}\n}\n").unwrap();
        assert_eq!(loginusers_id(&d).as_deref(), Some("76561198000000002"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn achievements_from_public_xml_and_the_api() {
        let xml = "<playerstats><achievements>\
<achievement closed=\"1\"><name><![CDATA[First blood]]></name><description>Win once</description><unlockTimestamp>1700000000</unlockTimestamp></achievement>\
<achievement closed=\"1\"><name>Second</name><description></description><unlockTimestamp>1700005000</unlockTimestamp></achievement>\
<achievement closed=\"0\"><name>Locked</name><description>Later</description></achievement></achievements></playerstats>";
        let a = parse_ach_xml(xml).unwrap();
        assert_eq!((a.unlocked, a.total), (2, 3));
        assert_eq!(a.items[0].name, "Second", "latest unlock first");
        assert!(!a.items[2].unlocked);
        assert_eq!(parse_ach_xml("<playerstats><error>private</error></playerstats>"), None);
        let j = json!({ "playerstats": { "success": true, "achievements": [
            { "apiname": "A", "achieved": 1, "unlocktime": 5, "name": "Alpha", "description": "d" },
            { "apiname": "B", "achieved": 0, "unlocktime": 0, "name": "Beta", "description": "" } ] } });
        let a = parse_ach_json(&j).unwrap();
        assert_eq!((a.unlocked, a.total, a.items.len()), (1, 2, 2));
        assert_eq!(parse_ach_json(&json!({ "playerstats": { "success": false } })), None);
    }

    #[test]
    fn achievements_fetch_uses_xml_without_a_key_and_the_api_with_one() {
        let xml = "<playerstats><achievements><achievement closed=\"1\"><name>N</name></achievement></achievements></playerstats>";
        let http = FakeHttp::new().with_contains("steamcommunity.com/profiles/76561198000000000/stats/7?xml=1", xml);
        assert_eq!(fetch_ach(&http, "", "76561198000000000", 7, "english").unwrap().unwrap().total, 1);
        assert!(http.calls.lock().unwrap().iter().all(|u| !u.contains("key=")));
        let api = FakeHttp::new()
            .with_contains("GetPlayerAchievements", r#"{"playerstats":{"success":true,"achievements":[{"apiname":"A","achieved":1,"name":"A"}]}}"#);
        assert_eq!(fetch_ach(&api, "00000000000000000000000000000000", "76561198000000000", 7, "english").unwrap().unwrap().unlocked, 1);
        assert_eq!(fetch_ach(&FakeHttp::new(), "", "76561198000000000", 7, "english"), Ok(None), "private profile: nothing, not an error");
    }

    #[test]
    fn friends_in_this_game_come_first() {
        let players = json!({ "response": { "players": [
            { "personaname": "zed", "personastate": 1, "gameid": "99", "gameextrainfo": "Other", "avatarmedium": "https://avatars.fastly.steamstatic.com/a.jpg" },
            { "personaname": "amy", "personastate": 3, "gameid": "7", "gameextrainfo": "This" },
            { "personaname": "bob", "personastate": 1 },
            { "personaname": "off", "personastate": 0 } ] } });
        let f = parse_friends(&players, 4, 7);
        assert_eq!((f.total, f.online), (4, 3));
        assert_eq!(f.playing.iter().map(|p| (p.name.as_str(), p.same_game)).collect::<Vec<_>>(), vec![("amy", true), ("zed", false)]);
        assert!(f.playing[1].avatar.is_some());
    }

    #[test]
    fn friends_fetch_batches_and_hides_a_private_list() {
        let http = FakeHttp::new()
            .with_contains("GetFriendList", r#"{"friendslist":{"friends":[{"steamid":"76561198000000010"},{"steamid":"bad"}]}}"#)
            .with_contains("GetPlayerSummaries", r#"{"response":{"players":[{"personaname":"amy","personastate":1,"gameid":"7","gameextrainfo":"G"}]}}"#);
        let f = fetch_friends(&http, "k", "76561198000000000", 7).unwrap().unwrap();
        assert_eq!((f.total, f.playing.len()), (1, 1));
        assert_eq!(fetch_friends(&FakeHttp::new(), "k", "76561198000000000", 7), Ok(None));
    }

    /// A vault sealed with an in-memory key: the same on every OS and never the real key store.
    fn test_vault(d: &Path) -> hex_accounts::Accounts {
        let sealer = hex_platform::secret::KeySealer::new(Arc::new(hex_platform::secret::MemoryStore::default()));
        hex_accounts::Accounts::open_with(d, Arc::new(sealer))
    }

    #[test]
    fn an_old_plain_text_key_moves_into_the_vault() {
        let d = std::env::temp_dir().join(format!("hex-test-extras-mig-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let old = r#"{"schemaVersion":1,"enabled":true,"key":"fedcba9876543210fedcba9876543210","profile":"x","hltb":false}"#;
        std::fs::write(d.join("extras.json"), old).unwrap();
        std::fs::write(d.join("extras.json.bak"), old).unwrap();
        let vault = Arc::new(test_vault(&d));
        let c = Cfg::open(&d, vault.clone());
        assert!(c.view().has_key && c.view().enabled);
        assert_eq!(c.data().key, "fedcba9876543210fedcba9876543210");
        assert!(!std::fs::read_to_string(d.join("extras.json")).unwrap().contains("fedcba98"));
        assert!(!d.join("extras.json.bak").exists(), "the copy with the key is gone too");
        // next start: the key comes from the vault
        assert_eq!(Cfg::open(&d, vault).data().key, "fedcba9876543210fedcba9876543210");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn settings_never_expose_the_key_and_reject_junk() {
        let d = std::env::temp_dir().join(format!("hex-test-extras-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let vault = Arc::new(test_vault(&d));
        let c = Cfg::open(&d, vault.clone());
        assert!(!c.view().enabled && !c.view().has_key && !c.view().hltb);
        assert!(c.patch(None, Some("nope".into()), None, None).is_err());
        c.patch(Some(true), Some("0123456789abcdef0123456789ABCDEF".into()), Some("some_name".into()), Some(true)).unwrap();
        let v = serde_json::to_string(&c.view()).unwrap();
        assert!(v.contains("\"hasKey\":true") && !v.contains("0123456789abcdef"));
        assert!(Cfg::open(&d, vault).view().has_key);
        let disk = std::fs::read_to_string(d.join("extras.json")).unwrap();
        assert!(!disk.contains("0123456789abcdef"), "the key is not in the file");
        c.patch(None, Some(String::new()), None, None).unwrap();
        assert!(!c.view().has_key && c.view().enabled);
        assert!(c.patch(None, None, Some("has space".into()), None).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_page_is_found_by_its_exact_title_only() {
        let page = |title: &str, wt: &str| serde_json::json!({ "parse": { "title": title, "wikitext": { "*": wt } } }).to_string();
        let url = |t: &str| format!("https://www.pcgamingwiki.com/w/api.php?action=parse&page={}&prop=wikitext&format=json&redirects=1", enc(t));
        let wt = "{{Infobox game\n|title = Fortnite\n}}\n{{Network/Multiplayer\n|online play = true\n|crossplay = true\n}}";
        let h = FakeHttp::new()
            .with(&url("Fortnite"), page("Fortnite", wt))
            .with(&url("Rogue"), page("Rogue Legacy", wt))
            .with(&url("Epic"), page("Epic", "A list of things"))
            .with(&url("Nope"), r#"{"error":{"code":"missingtitle","info":"x"}}"#);
        let p = fetch_pcgw_title(&h, "Fortnite®").unwrap().unwrap();
        assert_eq!(p.net.unwrap().online, Some(true));
        for t in ["Rogue", "Epic", "Nope", "a|b", ""] {
            assert_eq!(fetch_pcgw_title(&h, t), Ok(None), "{t}");
        }
        assert_eq!(fetch_pcgw_title(&h, "Offline"), Err(()));
    }
}
