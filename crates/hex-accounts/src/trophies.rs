//! Steam achievements as PS5-style trophies: one game at a time, from the account the user signed in with.
//!
//! Sources, best first:
//! 1. the signed-in access token (`access_token=` on ISteamUserStats/GetPlayerAchievements + GetSchemaForGame) - works for private profiles,
//! 2. the optional Web API key of the user (same two calls with `key=`),
//! 3. the public community XML (`steamcommunity.com/profiles/<id>/stats/<appid>/achievements/?xml=1`) - public profiles only. Steam is
//!    moving these pages (December 2026); when the XML goes, [`GONE`] says so and nothing is taken for "no trophies".
//!
//! Names, pictures, what is hidden and how rare it is come from one public call without a key (`fetch_looks`). It is not in Valve's
//! published list, so the older ways stay behind it: GetSchemaForGame (key), the public page of the game ([`crate::trophypage`]) and, for
//! the rarity, GetGlobalAchievementPercentagesForApp.
//!
//! Icons are accepted only as Steam image paths and are rebuilt on one CDN host, so a hostile answer cannot point the UI at another
//! server. Nothing here logs or returns a token.

use crate::error::{AccError, Result};
use crate::http::Http;
use crate::util::urlencode;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

/// Achievements read of one game, from whatever source.
pub(crate) const MAX_ITEMS: usize = 2000;

/// [`AccError::Unsupported`] when the public page of a profile no longer has a list Hex can read.
pub const GONE: &str = "steam does not show this list on a public page";

/// PS5 rarity names. The glyph metal is a UI matter: common = bronze, rare = silver, very rare = gold, ultra rare = platinum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Tier {
    Common,
    Rare,
    VeryRare,
    UltraRare,
}

/// Share of players who have it: < 5 % ultra rare, < 15 % very rare, < 50 % rare, otherwise common. Unknown = common.
pub fn tier_of(percent: Option<f32>) -> Tier {
    match percent {
        Some(p) if p < 5.0 => Tier::UltraRare,
        Some(p) if p < 15.0 => Tier::VeryRare,
        Some(p) if p < 50.0 => Tier::Rare,
        _ => Tier::Common,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Trophy {
    pub id: String,
    /// Empty for a hidden trophy that is still locked (the name would be a spoiler).
    pub name: String,
    pub desc: String,
    pub icon: Option<String>,
    pub hidden: bool,
    pub unlocked: bool,
    pub at: Option<i64>,
    /// Global unlock share in percent, one decimal.
    pub rarity: Option<f32>,
    pub tier: Tier,
    /// `tier` is the metal the game's makers gave it (PlayStation 3), not a share of players.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub graded: bool,
    /// The name is kept back here, and known: it can be asked for, one trophy at a time.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub can_show: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameTrophies {
    pub appid: u32,
    pub unlocked: u32,
    pub total: u32,
    /// Whole percent, rounded down (99.9 % is not "100").
    pub percent: u32,
    /// Every trophy earned: the "platinum" badge.
    pub platinum: bool,
    /// Which source answered: "token" | "key" | "public" | "local", "retro" (retroach.rs) or "rpcs3" (ps3trophy.rs).
    pub source: String,
    /// Earned first (latest first), then locked: visible ones, easiest first, hidden ones last.
    pub items: Vec<Trophy>,
}

/// How to ask Steam about the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Auth<'a> {
    Token(&'a str),
    Key(&'a str),
    None,
}

// ---- pure parsing

/// Icons only from Steam's own image path (`.../steamcommunity/public/images/apps/<appid>/<file>.<jpg|png>` or `.../community_assets/images/apps/...`), rebuilt on one host.
/// The file is 40 hex digits, in Valve's oldest games a plain name (`portal_beat_game`).
pub fn icon_url(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let rest = raw.strip_prefix("https://").or_else(|| raw.strip_prefix("http://"))?;
    let (host, path) = rest.split_once('/')?;
    let host = host.to_ascii_lowercase();
    if !(host.ends_with(".steamstatic.com") || host == "steamcdn-a.akamaihd.net" || host == "media.steampowered.com") {
        return None;
    }
    // the older shape and the newer one (`community_assets`, used by recent games); both are rebuilt on the same host and old path
    let path = path.split(['?', '#']).next()?;
    let tail = path.strip_prefix("steamcommunity/public/images/apps/").or_else(|| path.strip_prefix("community_assets/images/apps/"))?;
    let (app, file) = tail.split_once('/')?;
    let (hash, ext) = file.rsplit_once('.')?;
    let ok = !app.is_empty()
        && app.len() <= 10
        && app.bytes().all(|b| b.is_ascii_digit())
        && (1..=80).contains(&hash.len())
        && hash.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        && matches!(ext, "jpg" | "png");
    ok.then(|| format!("https://cdn.akamai.steamstatic.com/steamcommunity/public/images/apps/{app}/{hash}.{ext}"))
}

pub(crate) fn clean(s: &str, max: usize) -> String {
    s.chars().filter(|c| !c.is_control() || *c == '\n').collect::<String>().trim().chars().take(max).collect()
}

/// What one source says about one achievement.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Raw {
    pub id: String,
    pub name: String,
    pub desc: String,
    pub unlocked: bool,
    pub at: Option<i64>,
    /// Icon of the earned / of the locked state, when the source has them.
    pub icon: Option<String>,
    pub icon_locked: Option<String>,
    pub hidden: Option<bool>,
}

/// `ISteamUserStats/GetPlayerAchievements`. `Ok(None)` = the game has none / the profile hides them.
pub fn parse_player(json: &str) -> Result<Option<Vec<Raw>>> {
    let v: Value = serde_json::from_str(json).map_err(|_| AccError::Parse("achievements: not json".into()))?;
    let p = v.get("playerstats").ok_or_else(|| AccError::Parse("achievements: no playerstats".into()))?;
    if p.get("success").and_then(Value::as_bool) == Some(false) {
        return Ok(None);
    }
    let Some(list) = p.get("achievements").and_then(Value::as_array) else { return Ok(None) };
    let out: Vec<Raw> = list
        .iter()
        .filter_map(|a| {
            let id = a.get("apiname").and_then(Value::as_str)?.to_string();
            Some(Raw {
                name: clean(a.get("name").and_then(Value::as_str).unwrap_or(""), 120),
                desc: clean(a.get("description").and_then(Value::as_str).unwrap_or(""), 400),
                unlocked: a.get("achieved").and_then(Value::as_i64) == Some(1),
                at: a.get("unlocktime").and_then(Value::as_i64).filter(|t| *t > 0),
                id,
                ..Default::default()
            })
        })
        .take(MAX_ITEMS)
        .collect();
    Ok((!out.is_empty()).then_some(out))
}

/// `ISteamUserStats/GetSchemaForGame` -> display data by api name.
pub fn parse_schema(json: &str) -> Result<HashMap<String, Raw>> {
    let v: Value = serde_json::from_str(json).map_err(|_| AccError::Parse("schema: not json".into()))?;
    let list = v.pointer("/game/availableGameStats/achievements").and_then(Value::as_array);
    let mut out = HashMap::new();
    for a in list.into_iter().flatten().take(MAX_ITEMS) {
        let Some(id) = a.get("name").and_then(Value::as_str) else { continue };
        out.insert(
            id.to_string(),
            Raw {
                id: id.to_string(),
                name: clean(a.get("displayName").and_then(Value::as_str).unwrap_or(""), 120),
                desc: clean(a.get("description").and_then(Value::as_str).unwrap_or(""), 400),
                icon: a.get("icon").and_then(Value::as_str).and_then(icon_url),
                icon_locked: a.get("icongray").and_then(Value::as_str).and_then(icon_url),
                hidden: Some(a.get("hidden").and_then(Value::as_i64).unwrap_or(0) == 1),
                ..Default::default()
            },
        );
    }
    Ok(out)
}

/// `ISteamUserStats/GetGlobalAchievementPercentagesForApp` -> percent by api name (the number comes as a string or a number).
pub fn parse_global(json: &str) -> Result<HashMap<String, f32>> {
    let v: Value = serde_json::from_str(json).map_err(|_| AccError::Parse("percentages: not json".into()))?;
    let list = v.pointer("/achievementpercentages/achievements").and_then(Value::as_array).ok_or_else(|| AccError::Parse("percentages: no list".into()))?;
    Ok(list
        .iter()
        .filter_map(|a| {
            let n = a.get("name").and_then(Value::as_str)?;
            Some((n.to_string(), a.get("percent").and_then(percent)?))
        })
        .collect())
}

/// What one game's achievements look like and how many players have each, by api name.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Looks {
    pub schema: HashMap<String, SchemaLook>,
    pub global: HashMap<String, f32>,
    /// Steam's mark of this version of the list.
    pub hash: Option<u32>,
}

fn schema_hash(v: &Value) -> Option<u32> {
    v.pointer("/response/schema_hash").and_then(Value::as_u64).and_then(|h| u32::try_from(h).ok())
}

/// `IPlayerService/GetGameAchievements`. No list in the answer is "unknown", never "no trophies". The names of hidden ones are in it:
/// [`assemble`] keeps them back.
pub fn parse_game_achievements(json: &str, appid: u32) -> Result<Looks> {
    let v: Value = serde_json::from_str(json).map_err(|_| AccError::Parse("looks: not json".into()))?;
    let mut out = Looks { hash: schema_hash(&v), ..Default::default() };
    for a in v.pointer("/response/achievements").and_then(Value::as_array).into_iter().flatten().take(MAX_ITEMS) {
        let text = |k: &str| a.get(k).and_then(Value::as_str).unwrap_or("");
        let id = text("internal_name");
        if id.is_empty() || a.get("archived").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        // a bare file name; an address from the answer is never used
        let icon = |k: &str| icon_url(&format!("https://cdn.akamai.steamstatic.com/steamcommunity/public/images/apps/{appid}/{}", text(k)));
        let look = SchemaLook {
            name: clean(text("localized_name"), 120),
            desc: clean(text("localized_desc"), 400),
            icon: icon("icon"),
            icon_locked: icon("icon_gray"),
            hidden: a.get("hidden").and_then(Value::as_bool).unwrap_or(false),
        };
        if let Some(p) = a.get("player_percent_unlocked").and_then(percent) {
            out.global.insert(id.to_string(), p);
        }
        out.schema.insert(id.to_string(), look);
    }
    Ok(out)
}

/// Steam writes a share as a string or as a number.
fn percent(v: &Value) -> Option<f32> {
    v.as_f64().or_else(|| v.as_str()?.parse().ok()).filter(|p| (0.0..=100.0).contains(p)).map(|p| p as f32)
}

fn xml_tag(s: &str, name: &str) -> Option<String> {
    let open = format!("<{name}>");
    let i = s.find(&open)? + open.len();
    let j = s[i..].find(&format!("</{name}>"))?;
    let v = s[i..i + j].trim();
    let v = v.strip_prefix("<![CDATA[").and_then(|x| x.strip_suffix("]]>")).unwrap_or(v);
    Some(v.trim().to_string())
}

/// Public profile XML (`/stats/<appid>/achievements/?xml=1`). `closed="1"` is an earned one.
pub fn parse_xml(xml: &str) -> Option<Vec<Raw>> {
    let mut out = Vec::new();
    for block in xml.split("<achievement ").skip(1).take(MAX_ITEMS) {
        let head = block.split('>').next().unwrap_or("");
        let b = &block[..block.find("</achievement>").unwrap_or(block.len())];
        let Some(name) = xml_tag(b, "name").filter(|n| !n.is_empty()) else { continue };
        let id = xml_tag(b, "apiname").filter(|a| !a.is_empty()).unwrap_or_else(|| name.clone());
        out.push(Raw {
            id,
            name: clean(&name, 120),
            desc: clean(&xml_tag(b, "description").unwrap_or_default(), 400),
            unlocked: head.contains("closed=\"1\""),
            at: xml_tag(b, "unlockTimestamp").and_then(|t| t.parse().ok()).filter(|t| *t > 0),
            icon: xml_tag(b, "iconClosed").as_deref().and_then(icon_url),
            icon_locked: xml_tag(b, "iconOpen").as_deref().and_then(icon_url),
            hidden: None,
        });
    }
    (!out.is_empty()).then_some(out)
}

/// A list that has the names of its hidden ones in itself, as the `schema` of [`assemble`]: so they count as known.
pub fn by_id(raws: &[Raw]) -> HashMap<String, Raw> {
    raws.iter().map(|r| (r.id.clone(), r.clone())).collect()
}

/// Joins what the sources said into the game's trophies (the player's list is the truth for "earned", the schema for the looks).
pub fn assemble(appid: u32, source: &str, player: Vec<Raw>, schema: &HashMap<String, Raw>, global: &HashMap<String, f32>) -> GameTrophies {
    let mut items: Vec<Trophy> = player
        .into_iter()
        .map(|p| {
            let s = schema.get(&p.id);
            let hidden = s.and_then(|s| s.hidden).or(p.hidden).unwrap_or(false);
            let pick = |own: &str, other: Option<&Raw>, f: fn(&Raw) -> &str| {
                if !own.is_empty() {
                    own.to_string()
                } else {
                    other.map(|o| f(o).to_string()).unwrap_or_default()
                }
            };
            let name = pick(&p.name, s, |r| &r.name);
            let desc = pick(&p.desc, s, |r| &r.desc);
            let icon = if p.unlocked {
                p.icon.clone().or_else(|| s.and_then(|s| s.icon.clone()))
            } else {
                p.icon_locked.clone().or_else(|| s.and_then(|s| s.icon_locked.clone())).or_else(|| s.and_then(|s| s.icon.clone()))
            };
            let rarity = global.get(&p.id).map(|r| (r * 10.0).round() / 10.0);
            let secret = hidden && !p.unlocked;
            Trophy {
                id: p.id,
                name: if secret { String::new() } else { name },
                desc: if secret { String::new() } else { desc },
                icon,
                hidden,
                unlocked: p.unlocked,
                at: p.at,
                rarity,
                tier: tier_of(rarity),
                graded: false,
                can_show: secret && s.is_some_and(|s| !s.name.is_empty()),
            }
        })
        .collect();
    items.sort_by(|a, b| {
        b.unlocked
            .cmp(&a.unlocked)
            .then_with(|| {
                if a.unlocked {
                    b.at.cmp(&a.at)
                } else {
                    a.hidden.cmp(&b.hidden).then(b.rarity.unwrap_or(0.0).partial_cmp(&a.rarity.unwrap_or(0.0)).unwrap_or(std::cmp::Ordering::Equal))
                }
            })
            .then_with(|| a.id.cmp(&b.id))
    });
    let total = items.len() as u32;
    let unlocked = items.iter().filter(|t| t.unlocked).count() as u32;
    GameTrophies {
        appid,
        unlocked,
        total,
        percent: (unlocked * 100).checked_div(total).unwrap_or(0),
        platinum: total > 0 && unlocked == total,
        source: source.into(),
        items,
    }
}

// ---- fetching

fn auth_param(a: Auth) -> Option<String> {
    match a {
        Auth::Token(t) => Some(format!("access_token={}", urlencode(t))),
        Auth::Key(k) => Some(format!("key={}", urlencode(k))),
        Auth::None => None,
    }
}

pub(crate) fn lang_ok(l: &str) -> &str {
    hex_core::Lang::from_tag(l).unwrap_or(hex_core::Lang::Ru).steam()
}

/// Rarity of one game (public, no key). Failure = no rarity, never an error for the caller.
pub fn fetch_global(http: &dyn Http, appid: u32) -> Option<HashMap<String, f32>> {
    let r =
        http.get(&format!("https://api.steampowered.com/ISteamUserStats/GetGlobalAchievementPercentagesForApp/v0002/?gameid={appid}&format=json"), &[]).ok()?;
    match r.status {
        // a page instead of the list is no answer: what is known stays, and the question too
        200 => parse_global(&r.body).ok(),
        // Steam's own "this game has no percentages": an answer, not a failure
        400 | 403 | 404 => Some(HashMap::new()),
        _ => None,
    }
}

/// `Err`: Steam could not be asked. `Ok(None)`: it answered without a list.
fn fetch_looks(http: &dyn Http, appid: u32, lang: &str) -> std::result::Result<Option<Looks>, ()> {
    let r = looks_call(http, appid, lang, "")?;
    Ok(r.and_then(|body| parse_game_achievements(&body, appid).ok()).filter(|l| !l.schema.is_empty()))
}

/// The mark alone: a few bytes instead of the whole list.
fn fetch_hash(http: &dyn Http, appid: u32, lang: &str) -> std::result::Result<Option<u32>, ()> {
    let r = looks_call(http, appid, lang, "&hash_only=true")?;
    Ok(r.and_then(|body| schema_hash(&serde_json::from_str(&body).ok()?)))
}

fn looks_call(http: &dyn Http, appid: u32, lang: &str, more: &str) -> std::result::Result<Option<String>, ()> {
    let url = format!("https://api.steampowered.com/IPlayerService/GetGameAchievements/v1/?appid={appid}&language={}{more}", lang_ok(lang));
    match http.get(&url, &[]) {
        Ok(r) if r.status == 200 => Ok(Some(r.body)),
        // the call is gone, or not meant for this game: the older ways answer
        Ok(r) if (400..500).contains(&r.status) && r.status != 429 => Ok(None),
        _ => Err(()),
    }
}

fn fetch_schema(http: &dyn Http, a: Auth, appid: u32, lang: &str) -> Option<HashMap<String, Raw>> {
    let p = auth_param(a)?;
    let r = http.get(&format!("https://api.steampowered.com/ISteamUserStats/GetSchemaForGame/v2/?{p}&appid={appid}&l={}", lang_ok(lang)), &[]).ok()?;
    (r.status == 200).then(|| parse_schema(&r.body).ok()).flatten()
}

/// `Ok(None)`: Steam's own "nothing to show". A page that is no such XML is not an answer about the game.
fn read_xml(body: &str) -> Result<Option<Vec<Raw>>> {
    let known = body.contains("<playerstats") || body.contains("<response");
    match parse_xml(body) {
        None if !known => Err(AccError::Unsupported(GONE)),
        list => Ok(list),
    }
}

/// Some games have their list under a name (`/stats/Portal`): Steam answers the number with a redirect to it, without the `xml=1`.
fn named_xml(from: &str, r: &crate::http::Resp, lang: &str) -> Option<String> {
    let to = url::Url::parse(&crate::trophypage::hop(from, r)?).ok()?;
    let mut parts = to.path_segments()?;
    let (kind, who, stats, name) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    let plain = |s: &str| !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'));
    (matches!(kind, "id" | "profiles") && stats == "stats" && plain(who) && plain(name))
        .then(|| format!("https://steamcommunity.com/{kind}/{who}/stats/{name}/achievements/?xml=1&l={lang}"))
}

/// The public XML. `Ok(None)` = private profile / no achievements.
pub fn fetch_xml(http: &dyn Http, steamid: &str, appid: u32, lang: &str) -> Result<Option<Vec<Raw>>> {
    if !(steamid.len() == 17 && steamid.bytes().all(|b| b.is_ascii_digit())) {
        return Ok(None);
    }
    let lang = lang_ok(lang);
    let url = format!("https://steamcommunity.com/profiles/{steamid}/stats/{appid}/achievements/?xml=1&l={lang}");
    let mut r = http.get(&url, &[])?;
    if let Some(named) = named_xml(&url, &r, lang) {
        r = http.get(&named, &[])?;
    }
    match r.status {
        200 => read_xml(&r.body),
        300..=399 | 410 => Err(AccError::Unsupported(GONE)),
        401 | 403 | 404 => Ok(None),
        429 => Err(AccError::RateLimited),
        s => Err(AccError::Network(format!("steam xml http {s}"))),
    }
}

/// Meta of the game that does not depend on the player (rarity + looks): asked once and cached by the caller.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Meta {
    pub schema: HashMap<String, SchemaLook>,
    pub global: HashMap<String, f32>,
    /// Steam answered the rarity question (possibly with nothing): do not ask again until the meta expires.
    #[serde(default)]
    pub global_asked: bool,
    /// Icons by lower-cased trophy name, from the public achievements page in its old form: used when nothing else gave any.
    #[serde(default)]
    pub page_icons: HashMap<String, String>,
    #[serde(default)]
    pub page_asked: bool,
    /// [`fetch_looks`] was answered, possibly with nothing.
    #[serde(default)]
    pub looks_asked: bool,
    #[serde(default)]
    pub hash: Option<u32>,
    /// When `global` came with the looks.
    #[serde(default)]
    pub global_at: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SchemaLook {
    pub name: String,
    pub desc: String,
    pub icon: Option<String>,
    pub icon_locked: Option<String>,
    pub hidden: bool,
}

/// Shares of players move slowly: this old, they are read again even when the list is the same.
const GLOBAL_KEEP: i64 = 28 * 86_400;

impl Meta {
    /// Names, pictures and rarity in one call, once.
    pub fn look(&mut self, http: &dyn Http, appid: u32, lang: &str) {
        if self.looks_asked || !self.schema.is_empty() {
            return;
        }
        if let Ok(answer) = fetch_looks(http, appid, lang) {
            self.looks_asked = true;
            if let Some(l) = answer {
                (self.schema, self.hash) = (l.schema, l.hash);
                if !l.global.is_empty() {
                    (self.global, self.global_asked, self.global_at) = (l.global, true, crate::util::now_unix());
                }
            }
        }
    }

    /// A kept meta that is due for a look: the same as before when Steam's mark is, else a new one. `false`: Steam could not be asked,
    /// and what was known stays.
    pub fn renewed(self, http: &dyn Http, appid: u32, lang: &str) -> (Meta, bool) {
        let young = (0..GLOBAL_KEEP).contains(&(crate::util::now_unix() - self.global_at));
        if self.hash.is_some() && young {
            match fetch_hash(http, appid, lang) {
                Ok(h) if h == self.hash => return (self, true),
                Ok(_) => {}
                Err(()) => return (self, false),
            }
        }
        let mut new = Meta::default();
        new.look(http, appid, lang);
        if new.looks_asked {
            (new, true)
        } else {
            (self, false)
        }
    }

    pub fn schema_raw(&self) -> HashMap<String, Raw> {
        self.schema
            .iter()
            .map(|(k, s)| {
                (
                    k.clone(),
                    Raw {
                        id: k.clone(),
                        name: s.name.clone(),
                        desc: s.desc.clone(),
                        icon: s.icon.clone(),
                        icon_locked: s.icon_locked.clone(),
                        hidden: Some(s.hidden),
                        ..Default::default()
                    },
                )
            })
            .collect()
    }
}

/// The player's list from the best source that answers. `Ok(None)` = nothing to show (no achievements, private and no other way).
/// The error is the one that matters when everything failed (`NeedsSession` when the token was refused).
pub fn fetch_player(
    http: &dyn Http,
    auth: Auth,
    fallback_key: Option<&str>,
    steamid: &str,
    appid: u32,
    lang: &str,
    meta: &mut Meta,
) -> Result<Option<(Vec<Raw>, &'static str)>> {
    let lang = lang_ok(lang);
    let mut failure: Option<AccError> = None;
    let mut tries: Vec<(Auth, &'static str)> = Vec::new();
    match auth {
        Auth::Token(_) => tries.push((auth, "token")),
        Auth::Key(_) => tries.push((auth, "key")),
        Auth::None => {}
    }
    if let (Some(k), Auth::Token(_)) = (fallback_key, auth) {
        tries.push((Auth::Key(k), "key"));
    }
    for (a, label) in tries {
        let Some(p) = auth_param(a) else { continue };
        let url =
            format!("https://api.steampowered.com/ISteamUserStats/GetPlayerAchievements/v0001/?{p}&steamid={}&appid={appid}&l={lang}", urlencode(steamid));
        match http.get(&url, &[]) {
            Ok(r) if r.status == 200 => match parse_player(&r.body) {
                Ok(Some(list)) => {
                    meta.look(http, appid, lang);
                    if meta.schema.is_empty() {
                        if let Some(s) = fetch_schema(http, a, appid, lang) {
                            meta.schema = s
                                .into_iter()
                                .map(|(k, r)| {
                                    (k, SchemaLook { name: r.name, desc: r.desc, icon: r.icon, icon_locked: r.icon_locked, hidden: r.hidden.unwrap_or(false) })
                                })
                                .collect();
                        }
                    }
                    return Ok(Some((list, label)));
                }
                Ok(None) => return Ok(None),
                Err(e) => failure = Some(e),
            },
            // 400: the game has no stats (or the token was not accepted: the message is the same), 401 / 403: refused. Try the next way.
            // Only "Requested app has no stats" is a real answer; any other 400 from the token path is the token being refused.
            Ok(r) if matches!(r.status, 400 | 401 | 403) => {
                let no_stats = r.status == 400 && r.body.to_ascii_lowercase().contains("no stats");
                let refused = r.status != 400 || label == "token";
                if no_stats {
                    return Ok(None);
                }
                if refused && failure.is_none() {
                    failure = Some(AccError::NeedsSession);
                }
            }
            Ok(r) if r.status == 429 => return Err(AccError::RateLimited),
            Ok(r) => failure = Some(AccError::Network(format!("steam http {}", r.status))),
            Err(e) => failure = Some(e),
        }
    }
    // the public profile
    match fetch_xml(http, steamid, appid, lang) {
        Ok(Some(list)) => Ok(Some((list, "public"))),
        // a refused token with nothing from the public profile is "could not ask", never "no trophies"
        Ok(None) => match failure {
            Some(e) => Err(e),
            None => Ok(None),
        },
        Err(e) => Err(failure.unwrap_or(e)),
    }
}

/// One game, all sources: player list, looks (the XML has icons of its own) and rarity.
pub fn fetch_game(
    http: &dyn Http,
    auth: Auth,
    fallback_key: Option<&str>,
    steamid: &str,
    appid: u32,
    lang: &str,
    meta_in: Option<Meta>,
) -> Result<Option<(GameTrophies, Meta)>> {
    let mut meta = meta_in.unwrap_or_default();
    let Some((mut list, source)) = fetch_player(http, auth, fallback_key, steamid, appid, lang, &mut meta)? else { return Ok(None) };
    meta.look(http, appid, lang); // the public list knows neither what is hidden nor how rare it is
    if !meta.global_asked && meta.global.is_empty() {
        if let Some(g) = fetch_global(http, appid) {
            meta.global = g;
            meta.global_asked = true;
        }
    }
    // No icons yet (the one call gave nothing, and GetSchemaForGame wants a key): the public page has the same.
    if source != "public" && !meta.schema.values().any(|s| s.icon.is_some()) {
        if !meta.page_asked {
            if let Some(p) = crate::trophypage::fetch(http, appid, lang) {
                meta.page_icons = p.icons;
                meta.page_asked = true;
                if !p.looks.is_empty() {
                    meta.schema = p.looks;
                }
            }
        }
        for r in list.iter_mut().filter(|r| r.icon.is_none()) {
            if let Some(u) = meta.page_icons.get(&r.name.to_lowercase()) {
                r.icon = Some(u.clone());
                r.icon_locked = Some(u.clone()); // the UI greys a locked one
            }
        }
    }
    // The schema says which trophies are hidden. When it did not come, a locked one may be a spoiler: keep it secret until it does.
    if source != "public" && meta.schema.is_empty() {
        for r in list.iter_mut().filter(|r| !r.unlocked) {
            r.hidden = Some(true);
        }
    }
    let g = assemble(appid, source, list, &meta.schema_raw(), &meta.global);
    Ok(Some((g, meta)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::mock::MockHttp;

    const HASH: &str = "0123456789abcdef0123456789abcdef01234567";

    fn icon(app: u32, h: &str) -> String {
        format!("https://cdn.cloudflare.steamstatic.com/steamcommunity/public/images/apps/{app}/{h}.jpg")
    }

    fn player_json() -> String {
        r#"{"playerstats":{"steamID":"76561198000000001","success":true,"achievements":[
            {"apiname":"A_FIRST","achieved":1,"unlocktime":1700000000,"name":"First blood","description":"Win once"},
            {"apiname":"A_LATE","achieved":1,"unlocktime":1700009000,"name":"Late","description":"Later"},
            {"apiname":"A_LOCKED","achieved":0,"unlocktime":0,"name":"Locked easy","description":"Do it"},
            {"apiname":"A_SECRET","achieved":0,"unlocktime":0,"name":"Real secret name","description":"Spoiler"}]}}"#
            .to_string()
    }

    fn schema_json() -> String {
        format!(
            r#"{{"game":{{"availableGameStats":{{"achievements":[
            {{"name":"A_FIRST","displayName":"First blood","hidden":0,"description":"Win once","icon":"{}","icongray":"{}"}},
            {{"name":"A_LATE","displayName":"Late","hidden":0,"icon":"{}","icongray":"https://evil.example/x.jpg"}},
            {{"name":"A_LOCKED","displayName":"Locked easy","hidden":0,"icon":"{}","icongray":"{}"}},
            {{"name":"A_SECRET","displayName":"Real secret name","hidden":1,"description":"","icon":"{}","icongray":"{}"}}]}}}}}}"#,
            icon(10, HASH),
            icon(10, HASH),
            icon(10, HASH),
            icon(10, HASH),
            icon(10, HASH),
            icon(10, HASH),
            icon(10, HASH)
        )
    }

    const GLOBAL: &str = r#"{"achievementpercentages":{"achievements":[{"name":"A_FIRST","percent":"61.5"},{"name":"A_LATE","percent":3.04},{"name":"A_LOCKED","percent":"12.26"},{"name":"A_SECRET","percent":"0.9"}]}}"#;

    const LOOKS: &str = "https://api.steampowered.com/IPlayerService/GetGameAchievements/v1/";

    /// The shape of Steam's answers for 400 and 1145360, with other games' words.
    fn looks_json(hash: u32) -> String {
        format!(
            r#"{{"response":{{"schema_version":34,"schema_hash":{hash},"achievements":[
            {{"internal_name":"A_FIRST","localized_name":"First blood","localized_desc":"Win once","icon":"portal_getportalguns.jpg","icon_gray":"{HASH}.jpg","hidden":false,"player_percent_unlocked":"81.7","internal_key":0,"groupid":0,"archived":false,"progress_type":0}},
            {{"internal_name":"A_LATE","localized_name":"Late","localized_desc":"Later","icon":"../x.jpg","icon_gray":"https://evil.example/x.jpg","hidden":false,"player_percent_unlocked":3.04}},
            {{"internal_name":"A_LOCKED","localized_name":"Locked easy","localized_desc":"Do it","icon":"{HASH}.jpg","hidden":false,"player_percent_unlocked":"140"}},
            {{"internal_name":"A_SECRET","localized_name":"Real secret name","localized_desc":"Spoiler","icon":"{HASH}.jpg","icon_gray":"{HASH}.jpg","hidden":true,"player_percent_unlocked":"0.9"}},
            {{"internal_name":"A_GONE","localized_name":"Old","archived":true,"player_percent_unlocked":"1.0"}},
            {{"localized_name":"Nameless"}}]}}}}"#
        )
    }

    #[test]
    fn the_looks_of_a_game_come_from_one_answer() {
        let l = parse_game_achievements(&looks_json(7), 400).unwrap();
        assert_eq!((l.schema.len(), l.hash), (4, Some(7)), "nameless and archived ones are left out");
        let base = "https://cdn.akamai.steamstatic.com/steamcommunity/public/images/apps/400";
        assert_eq!(l.schema["A_FIRST"].icon.as_deref(), Some(format!("{base}/portal_getportalguns.jpg").as_str()));
        assert_eq!(l.schema["A_FIRST"].icon_locked.as_deref(), Some(format!("{base}/{HASH}.jpg").as_str()));
        assert_eq!((&l.schema["A_LATE"].icon, &l.schema["A_LATE"].icon_locked), (&None, &None), "neither a way out nor another server");
        assert_eq!((l.global["A_FIRST"], l.global["A_LATE"], l.global.get("A_LOCKED")), (81.7, 3.04, None));
        for empty in [r#"{"response":{}}"#, r#"{"response":{"achievements":[]}}"#, "{}"] {
            assert!(parse_game_achievements(empty, 400).unwrap().schema.is_empty());
        }
        assert!(parse_game_achievements("<html>", 400).is_err());
    }

    #[test]
    fn without_a_key_one_call_brings_names_pictures_and_rarity() {
        let h = MockHttp::default();
        h.on(LOOKS, 200, &looks_json(7));
        h.on("https://api.steampowered.com/ISteamUserStats/GetPlayerAchievements/", 200, &player_json().replace(r#""name":"First blood","#, ""));
        let (g, meta) = fetch_game(&h, Auth::Token("T"), None, "76561198000000001", 400, "english", None).unwrap().unwrap();
        assert_eq!(h.log.lock().unwrap().len(), 2, "the player's list and the looks: no schema, no page, no percentages");
        assert_eq!(g.items.len(), 4, "what only the looks know is not added");
        let by = |id: &str| g.items.iter().find(|t| t.id == id).unwrap();
        assert_eq!((by("A_FIRST").name.as_str(), by("A_FIRST").rarity), ("First blood", Some(81.7)));
        let secret = by("A_SECRET");
        assert!(secret.hidden && secret.name.is_empty() && secret.desc.is_empty() && secret.icon.is_some());
        assert!(meta.looks_asked && meta.global_asked && meta.hash == Some(7) && meta.global_at > 0);
    }

    #[test]
    fn the_whole_list_is_read_again_only_when_it_changed() {
        let read = |h: &MockHttp| {
            let mut m = Meta::default();
            m.look(h, 400, "english");
            m
        };
        let first = MockHttp::default();
        first.on(LOOKS, 200, &looks_json(7));
        let meta = read(&first);
        let hash = |n: u32| format!(r#"{{"response":{{"schema_version":1,"schema_hash":{n}}}}}"#);
        let ask = |answers: &[(u16, String)], meta: &Meta| {
            let h = MockHttp::default();
            answers.iter().for_each(|(s, b)| _ = h.on(LOOKS, *s, b));
            let (m, ok) = meta.clone().renewed(&h, 400, "english");
            let urls = h.full_urls.lock().unwrap().clone();
            (m, ok, urls.iter().map(|u| u.contains("hash_only=true")).collect::<Vec<_>>())
        };
        let (m, ok, asked) = ask(&[(200, hash(7))], &meta);
        assert!(ok && m.schema == meta.schema && asked == [true], "the same mark");
        let (m, ok, asked) = ask(&[(200, hash(8)), (200, looks_json(8))], &meta);
        assert!(ok && m.hash == Some(8) && asked == [true, false], "another mark");
        let old = Meta { global_at: meta.global_at - GLOBAL_KEEP, ..meta.clone() };
        assert_eq!(ask(&[(200, looks_json(7))], &old).2, [false], "the shares are a month old");
        for answers in [&[(500, String::new())][..], &[(200, hash(8)), (500, String::new())]] {
            let (m, ok, _) = ask(answers, &meta);
            assert!(!ok && m.schema == meta.schema && m.global == meta.global, "no answer: what was known stays");
        }
        // a meta of an older version has none of the new fields
        let before: Meta = serde_json::from_str(r#"{"schema":{},"global":{"A":1.0}}"#).unwrap();
        assert!(!before.looks_asked && before.hash.is_none() && before.global_at == 0);
    }

    #[test]
    fn tiers_follow_the_ps5_thresholds() {
        assert_eq!(tier_of(Some(0.0)), Tier::UltraRare);
        assert_eq!(tier_of(Some(4.99)), Tier::UltraRare);
        assert_eq!(tier_of(Some(5.0)), Tier::VeryRare);
        assert_eq!(tier_of(Some(14.9)), Tier::VeryRare);
        assert_eq!(tier_of(Some(15.0)), Tier::Rare);
        assert_eq!(tier_of(Some(49.9)), Tier::Rare);
        assert_eq!(tier_of(Some(50.0)), Tier::Common);
        assert_eq!(tier_of(None), Tier::Common);
    }

    #[test]
    fn the_newer_asset_path_is_accepted_and_the_page_gives_icons_by_name() {
        let new = format!("https://shared.fastly.steamstatic.com/community_assets/images/apps/10/{HASH}.jpg");
        assert_eq!(icon_url(&new).unwrap(), format!("https://cdn.akamai.steamstatic.com/steamcommunity/public/images/apps/10/{HASH}.jpg"));
        let html = format!("<div class=\"achieveRow \"><div class=\"achieveImgHolder\"><img src=\"{}\" width=\"64\"></div><div class=\"achieveTxtHolder\"><div class=\"achieveTxt\"><h3>First &amp; blood</h3><h5>Win</h5></div></div></div><div class=\"achieveRow \"><img src=\"https://evil.example/x.jpg\"><h3>Evil</h3></div>", icon(10, HASH));
        let m = crate::trophypage::parse_rows(&html);
        assert_eq!(m.len(), 1);
        assert!(m.get("first & blood").unwrap().contains(HASH));
    }

    #[test]
    fn without_schema_icons_the_trophies_get_them_from_the_public_page() {
        let h = MockHttp::default();
        h.on("https://api.steampowered.com/ISteamUserStats/GetPlayerAchievements/", 200, &player_json());
        h.on("https://api.steampowered.com/ISteamUserStats/GetSchemaForGame/", 403, "Forbidden");
        h.on("https://api.steampowered.com/ISteamUserStats/GetGlobalAchievementPercentagesForApp/", 200, GLOBAL);
        let page = format!(
            "<div class=\"achieveRow\"><img src=\"{}\"><h3>First blood</h3></div><div class=\"achieveRow\"><img src=\"{}\"><h3>Late</h3></div>",
            icon(10, HASH),
            icon(10, HASH)
        );
        h.on("https://steamcommunity.com/stats/10/achievements/", 200, &page);
        let (g, meta) = fetch_game(&h, Auth::Token("T"), None, "76561198000000001", 10, "english", None).unwrap().unwrap();
        assert!(meta.page_asked);
        let first = g.items.iter().find(|t| t.name == "First blood").unwrap();
        assert!(first.icon.as_deref().is_some_and(|u| u.contains(HASH)));
    }

    #[test]
    fn the_new_page_stands_in_for_the_schema() {
        let h = MockHttp::default();
        let player = player_json().replace("A_SECRET", "TheFool").replace("A_LOCKED", "TheWorld");
        h.on("https://api.steampowered.com/ISteamUserStats/GetPlayerAchievements/", 200, &player);
        h.on("https://api.steampowered.com/ISteamUserStats/GetSchemaForGame/", 403, "Forbidden");
        h.on("https://api.steampowered.com/ISteamUserStats/GetGlobalAchievementPercentagesForApp/", 200, GLOBAL);
        h.on("https://steamcommunity.com/achievements/1091500", 200, include_str!("../tests/fixtures/steam_achievements_page.html"));
        let (g, meta) = fetch_game(&h, Auth::Token("T"), None, "76561198000000001", 1_091_500, "english", None).unwrap().unwrap();
        let by = |id: &str| g.items.iter().find(|t| t.id == id).unwrap();
        assert!(by("TheWorld").icon.is_some() && !by("TheWorld").hidden && !by("TheWorld").name.is_empty(), "known to be open: not kept secret any more");
        let secret = by("TheFool");
        assert!(secret.hidden && secret.name.is_empty() && secret.desc.is_empty() && secret.icon.is_some());
        assert!(!h.full_urls.lock().unwrap().iter().any(|u| u.contains("steamcommunity.com") && u.contains("access_token")));
        assert_eq!(meta.schema.len(), 2);
    }

    #[test]
    fn a_public_list_that_moved_is_never_no_trophies() {
        let xml = "<playerstats><achievements><achievement closed=\"1\"><name>N</name><apiname>A_FIRST</apiname></achievement></achievements></playerstats>";
        let at = "https://steamcommunity.com/profiles/76561198000000001/stats/400/achievements/";
        // a list under a name
        let h = MockHttp::default();
        h.on(at, 302, "https://steamcommunity.com/id/somebody/stats/Portal?tab=achievements");
        h.on("https://steamcommunity.com/id/somebody/stats/Portal/achievements/?xml=1", 200, xml);
        assert_eq!(fetch_xml(&h, "76561198000000001", 400, "english").unwrap().unwrap().len(), 1);
        // moved away, or an ordinary page where the XML was
        for (status, body) in [
            (302, "https://steamcommunity.com/id/somebody/achievements/400"),
            (302, "https://evil.example/id/a/stats/b"),
            (302, "https://steamcommunity.com/login/home"),
            (410, ""),
            (200, "<!DOCTYPE html><html></html>"),
        ] {
            let h = MockHttp::default();
            h.on(at, status, body);
            assert!(matches!(fetch_xml(&h, "76561198000000001", 400, "english"), Err(AccError::Unsupported(GONE))), "{status} {body}");
            assert_eq!(h.log.lock().unwrap().len(), 1);
        }
        let h = MockHttp::default();
        h.on(at, 200, "<?xml version=\"1.0\"?><playerstats><privacyState>private</privacyState></playerstats>");
        assert!(fetch_xml(&h, "76561198000000001", 400, "english").unwrap().is_none());
    }

    #[test]
    fn icons_only_from_steam_image_paths() {
        let good = icon(10, HASH);
        assert_eq!(icon_url(&good).unwrap(), format!("https://cdn.akamai.steamstatic.com/steamcommunity/public/images/apps/10/{HASH}.jpg"));
        assert!(icon_url(&format!("http://steamcdn-a.akamaihd.net/steamcommunity/public/images/apps/10/{HASH}.jpg")).is_some());
        assert!(icon_url(&format!("https://evil.example/steamcommunity/public/images/apps/10/{HASH}.jpg")).is_none());
        assert!(icon_url(&format!("https://x.steamstatic.com.evil.io/steamcommunity/public/images/apps/10/{HASH}.jpg")).is_none());
        assert!(icon_url("https://cdn.cloudflare.steamstatic.com/other/path.jpg").is_none());
        assert!(icon_url(&format!("https://cdn.cloudflare.steamstatic.com/steamcommunity/public/images/apps/10/{HASH}.gif")).is_none());
        assert!(icon_url("https://shared.fastly.steamstatic.com/community_assets/images/apps/400/portal_beat_game_bw.jpg").is_some(), "Valve's oldest games");
        for odd in ["a/b.jpg", "a%2fb.jpg", "..\\b.jpg", ".jpg", "a b.jpg", "a.jpg.jpg", "a\"b.jpg"] {
            assert!(icon_url(&format!("https://cdn.cloudflare.steamstatic.com/steamcommunity/public/images/apps/10/{odd}")).is_none(), "{odd}");
        }
        assert!(icon_url("javascript:alert(1)").is_none());
    }

    #[test]
    fn assemble_orders_blurs_and_grades() {
        let player = parse_player(&player_json()).unwrap().unwrap();
        let g = assemble(10, "token", player, &parse_schema(&schema_json()).unwrap(), &parse_global(GLOBAL).unwrap());
        assert_eq!((g.unlocked, g.total, g.percent, g.platinum), (2, 4, 50, false));
        let ids: Vec<&str> = g.items.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["A_LATE", "A_FIRST", "A_LOCKED", "A_SECRET"], "earned latest first, then easy locked, hidden last");
        assert_eq!(g.items[0].tier, Tier::UltraRare);
        assert_eq!(g.items[0].rarity, Some(3.0));
        assert_eq!(g.items[1].tier, Tier::Common);
        assert_eq!(g.items[2].tier, Tier::VeryRare);
        let secret = &g.items[3];
        assert!(secret.hidden && secret.name.is_empty() && secret.desc.is_empty(), "a locked hidden trophy leaks nothing");
        assert!(secret.can_show && g.items.iter().filter(|t| t.can_show).count() == 1, "only a secret has something to ask for");
        let guess = Raw { id: "x".into(), name: "Y".into(), hidden: Some(true), ..Default::default() };
        assert!(!assemble(10, "token", vec![guess.clone()], &HashMap::new(), &HashMap::new()).items[0].can_show, "no list to look it up in");
        let own = by_id(std::slice::from_ref(&guess));
        let t = assemble(10, "local", vec![guess], &own, &HashMap::new()).items.remove(0);
        assert!(t.can_show && t.name.is_empty());
        assert!(secret.icon.is_some());
        // a hostile locked icon was dropped, the earned icon is used instead of nothing
        assert!(g.items[0].icon.is_some());
    }

    #[test]
    fn full_completion_is_platinum() {
        let p = vec![Raw { id: "a".into(), name: "A".into(), unlocked: true, at: Some(5), ..Default::default() }];
        let g = assemble(1, "public", p, &HashMap::new(), &HashMap::new());
        assert!(g.platinum && g.percent == 100);
        let none = assemble(1, "public", vec![], &HashMap::new(), &HashMap::new());
        assert!(!none.platinum && none.percent == 0);
        // 99.x % stays 99
        let many: Vec<Raw> = (0..200).map(|i| Raw { id: i.to_string(), name: "n".into(), unlocked: i != 0, ..Default::default() }).collect();
        assert_eq!(assemble(1, "x", many, &HashMap::new(), &HashMap::new()).percent, 99);
    }

    #[test]
    fn xml_has_icons_and_unlock_times() {
        let xml = format!(
            "<playerstats><achievements><achievement closed=\"1\"><iconClosed><![CDATA[{}]]></iconClosed><iconOpen>{}</iconOpen><name><![CDATA[First blood]]></name><description>Win once</description><apiname>A_FIRST</apiname><unlockTimestamp>1700000000</unlockTimestamp></achievement>\
<achievement closed=\"0\"><iconClosed>{}</iconClosed><iconOpen>{}</iconOpen><name>Locked</name><description>Later</description><apiname>A_LOCKED</apiname></achievement></achievements></playerstats>",
            icon(10, HASH), icon(10, HASH), icon(10, HASH), icon(10, HASH)
        );
        let l = parse_xml(&xml).unwrap();
        assert_eq!(l.len(), 2);
        assert!(l[0].unlocked && l[0].at == Some(1_700_000_000) && l[0].icon.is_some());
        assert!(!l[1].unlocked && l[1].at.is_none() && l[1].icon_locked.is_some());
        assert!(parse_xml("<response><error>profile is private</error></response>").is_none());
    }

    #[test]
    fn token_path_sends_the_token_to_the_api_only_and_assembles() {
        let h = MockHttp::default();
        h.on(LOOKS, 200, r#"{"response":{}}"#);
        h.on("https://api.steampowered.com/ISteamUserStats/GetPlayerAchievements/", 200, &player_json());
        h.on("https://api.steampowered.com/ISteamUserStats/GetSchemaForGame/", 200, &schema_json());
        h.on("https://api.steampowered.com/ISteamUserStats/GetGlobalAchievementPercentagesForApp/", 200, GLOBAL);
        let (g, meta) = fetch_game(&h, Auth::Token("TOKEN-SECRET"), None, "76561198000000001", 10, "english", None).unwrap().unwrap();
        assert_eq!((g.source.as_str(), g.unlocked, g.total), ("token", 2, 4));
        assert!(!meta.global.is_empty() && !meta.schema.is_empty());
        let urls = h.full_urls.lock().unwrap().clone();
        assert_eq!(urls.len(), 4);
        assert!(urls[1].contains("GetGameAchievements") && !urls[1].contains("TOKEN-SECRET"));
        assert!(urls[0].contains("access_token=TOKEN-SECRET") && urls[0].contains("steamid=76561198000000001") && urls[0].contains("appid=10"));
        assert!(urls[2].contains("GetSchemaForGame") && urls[2].contains("access_token=TOKEN-SECRET"));
        assert!(!urls[3].contains("TOKEN-SECRET") && !urls[3].contains("key="), "the rarity call is public");
        // the logged form never has the query
        assert!(h.log.lock().unwrap().iter().all(|u| !u.contains("TOKEN-SECRET")));
        // with the meta already known, only the player's list is asked
        let h2 = MockHttp::default();
        h2.on("https://api.steampowered.com/ISteamUserStats/GetPlayerAchievements/", 200, &player_json());
        let (g2, _) = fetch_game(&h2, Auth::Token("T"), None, "76561198000000001", 10, "english", Some(meta)).unwrap().unwrap();
        assert_eq!(g2.items.len(), 4);
        assert_eq!(h2.log.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_refused_token_falls_back_to_the_key_then_the_public_profile() {
        let xml = "<playerstats><achievements><achievement closed=\"1\"><name>N</name><apiname>A_FIRST</apiname></achievement></achievements></playerstats>";
        // token refused, no key: public XML
        let h = MockHttp::default();
        h.on("https://api.steampowered.com/ISteamUserStats/GetPlayerAchievements/", 403, "Forbidden");
        h.on("https://steamcommunity.com/profiles/76561198000000001/stats/10/achievements/", 200, xml);
        h.on("https://api.steampowered.com/ISteamUserStats/GetGlobalAchievementPercentagesForApp/", 200, GLOBAL);
        let (g, _) = fetch_game(&h, Auth::Token("T"), None, "76561198000000001", 10, "russian", None).unwrap().unwrap();
        assert_eq!(g.source, "public");
        // token refused, a key set: the key answers
        let h = MockHttp::default();
        h.on("https://api.steampowered.com/ISteamUserStats/GetPlayerAchievements/", 400, "Required parameter 'key' is missing");
        h.on("https://api.steampowered.com/ISteamUserStats/GetPlayerAchievements/", 200, &player_json());
        let key = "0123456789ABCDEF0123456789ABCDEF";
        let (g, _) = fetch_game(&h, Auth::Token("T"), Some(key), "76561198000000001", 10, "russian", None).unwrap().unwrap();
        assert_eq!(g.source, "key");
        // everything refused and the profile is private: "could not ask" (NeedsSession), never "no trophies"
        let h = MockHttp::default();
        h.on("https://api.steampowered.com/ISteamUserStats/GetPlayerAchievements/", 403, "Forbidden");
        h.on("https://steamcommunity.com/profiles/", 200, "<response><error>private</error></response>");
        assert!(matches!(fetch_game(&h, Auth::Token("T"), None, "76561198000000001", 10, "russian", None), Err(AccError::NeedsSession)));
        // a 400 that is not "no stats" from the token path is the same
        let h = MockHttp::default();
        h.on("https://api.steampowered.com/ISteamUserStats/GetPlayerAchievements/", 400, "Required parameter 'key' is missing");
        h.on("https://steamcommunity.com/profiles/", 200, "<response><error>private</error></response>");
        assert!(matches!(fetch_game(&h, Auth::Token("T"), None, "76561198000000001", 10, "russian", None), Err(AccError::NeedsSession)));
        // "no stats" is a real answer: the game has no trophies
        let h = MockHttp::default();
        h.on(
            "https://api.steampowered.com/ISteamUserStats/GetPlayerAchievements/",
            400,
            r#"{"playerstats":{"error":"Requested app has no stats","success":false}}"#,
        );
        assert!(fetch_game(&h, Auth::Token("T"), None, "76561198000000001", 10, "russian", None).unwrap().is_none());
        // a network failure is an error (the caller keeps the old cache)
        let h = MockHttp::default();
        assert!(fetch_game(&h, Auth::Token("T"), None, "76561198000000001", 10, "russian", None).is_err());
    }

    #[test]
    fn a_missing_schema_keeps_locked_trophies_secret_and_empty_rarity_is_asked_once() {
        let h = MockHttp::default();
        h.on("https://api.steampowered.com/ISteamUserStats/GetPlayerAchievements/", 200, &player_json());
        h.on("https://api.steampowered.com/ISteamUserStats/GetSchemaForGame/", 500, "x");
        h.on("https://api.steampowered.com/ISteamUserStats/GetGlobalAchievementPercentagesForApp/", 403, "Forbidden");
        let (g, meta) = fetch_game(&h, Auth::Token("T"), None, "76561198000000001", 10, "english", None).unwrap().unwrap();
        assert!(meta.schema.is_empty() && meta.global_asked && meta.global.is_empty());
        for t in g.items.iter().filter(|t| !t.unlocked) {
            assert!(t.hidden && t.name.is_empty() && t.desc.is_empty(), "no schema: a locked trophy may be a spoiler");
        }
        assert!(g.items.iter().filter(|t| t.unlocked).all(|t| !t.name.is_empty()));
        // the next read does not ask for the rarity again
        let h2 = MockHttp::default();
        h2.on("https://api.steampowered.com/ISteamUserStats/GetPlayerAchievements/", 200, &player_json());
        fetch_game(&h2, Auth::Token("T"), None, "76561198000000001", 10, "english", Some(meta)).unwrap().unwrap();
        assert!(h2.log.lock().unwrap().iter().all(|u| !u.contains("GlobalAchievementPercentages")));
    }

    #[test]
    fn bad_ids_never_reach_the_network() {
        let h = MockHttp::default();
        assert!(fetch_xml(&h, "../x", 10, "english").unwrap().is_none());
        assert!(h.log.lock().unwrap().is_empty());
    }
}
