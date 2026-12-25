//! "Guides and maps" of a game: which places for a stuck player exist for exactly this game. Nothing here is guessed from a title:
//! Steam says how many guides players wrote for an app number, Wikidata (CC0) names the wikis, PCGamingWiki, the Discord server and the
//! site of the item that carries this app number. Every address is built here from such an id and checked by [`allowed`].

use crate::cache::{Cache, Cached};
use crate::net::{enc, Http, NetError};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const DAY: i64 = 86_400;
const TTL_GUIDES: i64 = 14 * DAY;
/// Steam sent a page that is not the list of guides: the app has no community page, or something was wrong for the moment.
const TTL_UNSURE: i64 = DAY;
const TTL_FACTS: i64 = 30 * DAY;
/// The list holds this many places at most, the search not counted.
pub const MAX_PLACES: usize = 6;
/// Fewer guides in Russian than this: the English ones are the better list.
const FEW: u32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// Guides of players in the Steam community.
    Guides,
    Wiki,
    WikiRu,
    /// Steam guides marked "Maps or Levels".
    Maps,
    /// Steam guides marked "Achievements".
    Achievements,
    /// StrategyWiki.
    Walkthrough,
    /// PCGamingWiki.
    Fixes,
    Discord,
    Site,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub kind: Kind,
    pub url: String,
    /// What the user sees of the address.
    pub host: String,
    pub count: Option<u32>,
    /// The guides are in Russian.
    pub ru: bool,
}

// ------------------------------------------------------------------ the rule for addresses

/// Short links and redirectors say nothing about where they lead, and count who follows them.
const REDIRECTORS: [&str; 18] = [
    "bit.ly",
    "t.co",
    "goo.gl",
    "tinyurl.com",
    "ow.ly",
    "is.gd",
    "buff.ly",
    "cutt.ly",
    "rebrand.ly",
    "lnk.to",
    "linktr.ee",
    "beacons.ai",
    "t.ly",
    "adf.ly",
    "l.facebook.com",
    "lm.facebook.com",
    "out.reddit.com",
    "href.li",
];

/// The host of a plain https address of a public site: a name, no number, no port, no user, nothing hidden in the characters.
pub fn host_of(url: &str) -> Option<&str> {
    let rest = url.strip_prefix("https://")?;
    if url.len() > 600 || !url.bytes().all(|b| b.is_ascii_graphic() && !matches!(b, b'\\' | b'"' | b'<' | b'>' | b'^' | b'`' | b'{' | b'|' | b'}')) {
        return None;
    }
    let host = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    let label = |l: &str| {
        !l.is_empty()
            && l.len() <= 63
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    };
    let labels: Vec<&str> = host.split('.').collect();
    // a name written in look-alike letters (xn--) could not be told from the real one in the list
    let named = labels.len() >= 2 && host.len() <= 200 && labels.iter().all(|l| label(l) && !l.starts_with("xn--"));
    (named && labels.last().is_some_and(|t| t.len() >= 2 && t.bytes().all(|b| b.is_ascii_lowercase()))).then_some(host)
}

fn under(host: &str, site: &str) -> bool {
    host.strip_suffix(site).and_then(|h| h.strip_suffix('.')).is_some_and(|sub| !sub.contains('.') && sub != "www")
}

/// The one rule every address passes before it is shown, opened or sent to the phone.
pub fn allowed(kind: Kind, url: &str) -> bool {
    let Some(host) = host_of(url) else { return false };
    let path = &url["https://".len() + host.len()..];
    let redirects = || {
        let low = path.to_ascii_lowercase();
        REDIRECTORS.contains(&host.trim_start_matches("www."))
            || low.contains("http:")
            || low.contains("https:")
            || low.contains("http%3a")
            || low.contains("https%3a")
    };
    match kind {
        Kind::Guides | Kind::Maps | Kind::Achievements => host == "steamcommunity.com" && path.starts_with("/app/"),
        Kind::Walkthrough => host == "strategywiki.org" && path.starts_with("/wiki/"),
        Kind::Fixes => host == "www.pcgamingwiki.com" && path.starts_with("/wiki/"),
        Kind::Discord => host == "discord.com" && path.starts_with("/invite/"),
        Kind::Wiki | Kind::WikiRu => under(host, "fandom.com") || under(host, "wiki.gg") || !redirects(),
        Kind::Site => !redirects() && !(host == "www.playstation.com" && no_country(path)),
    }
}

/// `/games/…` and not `/en-us/games/…`: such addresses of PlayStation, which many store pages name, were all dead when looked at.
fn no_country(path: &str) -> bool {
    !path.split('/').nth(1).is_some_and(|p| p.len() == 5 && p.as_bytes()[2] == b'-')
}

// ------------------------------------------------------------------ Steam: how many guides

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Count {
    pub n: u32,
    pub ru: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Guides {
    pub all: Count,
    pub maps: Count,
    pub achievements: Count,
    /// Steam asks first whether the visitor wants to see this game (its age and content question), so the numbers are not known. That
    /// question is for the user, in the browser; it is never answered from here.
    #[serde(default)]
    pub gate: bool,
    sure: bool,
}

enum Page {
    List(u32),
    Gate,
    Else,
}

fn guides_url(appid: u32, topic: &str, ru: bool) -> String {
    let topic = if topic.is_empty() { String::new() } else { format!("&requiredtags%5B%5D={}", enc(topic)) };
    format!("https://steamcommunity.com/app/{appid}/guides/?browsefilter=toprated{topic}&requiredtags%5B%5D={}", if ru { "russian" } else { "english" })
}

/// "Showing 1-30 of 1,515 entries" of Steam's list.
fn read_page(html: &str) -> Page {
    if let Some(at) = html.find("workshopBrowsePagingInfo") {
        let text = html[at..].split('<').next().unwrap_or_default();
        let n: String =
            text.split(" of ").nth(1).unwrap_or_default().chars().take_while(|c| c.is_ascii_digit() || *c == ',').filter(char::is_ascii_digit).collect();
        return n.parse().map_or(Page::Else, Page::List);
    }
    if html.contains("id=\"AppHubSearch\"") {
        Page::List(0)
    } else if html.contains("contentcheck_header") || html.contains("agegate_") {
        Page::Gate
    } else {
        Page::Else
    }
}

/// One topic, in Russian when there is enough of it. `Err`: no answer; `Ok(Err)`: an answer that is no list.
fn topic(http: &dyn Http, appid: u32, name: &str, ru: bool) -> Result<Result<Count, Page>, NetError> {
    let ask = |ru: bool| -> Result<Result<Count, Page>, NetError> {
        match http.get(&(guides_url(appid, name, ru) + "&l=english")) {
            Ok(b) => Ok(match read_page(&String::from_utf8_lossy(&b)) {
                Page::List(n) => Ok(Count { n, ru }),
                other => Err(other),
            }),
            // the community page of the app leads somewhere else, or is not there
            Err(NetError::Blocked | NetError::NotFound) => Ok(Err(Page::Else)),
            Err(e) => Err(e),
        }
    };
    if !ru {
        return ask(false);
    }
    let own = match ask(true)? {
        Ok(own) if own.n < FEW => own,
        other => return Ok(other),
    };
    Ok(Ok(ask(false)?.ok().filter(|e| e.n > 0).unwrap_or(own)))
}

/// Guides of a Steam app. The disk answers for two weeks, and offline for as long as it takes. The flag: Steam did not answer.
pub fn guides(http: Option<&dyn Http>, cache: &Cache, appid: u32, ru: bool, now: i64) -> (Option<Guides>, bool) {
    let key = format!("guides-{appid}-{}", if ru { "ru" } else { "en" });
    let c: Cached<Guides> = cache.get(&key, TTL_GUIDES, now);
    let old = c.stale || c.value.is_some_and(|v| !v.sure && hex_core::age_secs(now, c.fetched_at) > TTL_UNSURE);
    let Some(http) = http.filter(|_| c.value.is_none() || old) else { return (c.value, false) };
    let all = match topic(http, appid, "", ru) {
        Err(_) => return (c.value, true),
        Ok(Err(page)) => {
            let gate = matches!(page, Page::Gate);
            let none = Guides { gate, sure: gate, ..Guides::default() };
            cache.put(&key, &none, now);
            return (Some(none), false);
        }
        Ok(Ok(all)) => all,
    };
    // no guide at all: no need to ask for kinds of them (a Russian list may be empty while English ones exist, but then `all` is English)
    let (maps, achievements) = if all.n == 0 {
        (Ok(Ok(all)), Ok(Ok(all)))
    } else {
        std::thread::scope(|s| {
            let maps = s.spawn(|| topic(http, appid, "Maps or Levels", ru));
            let achievements = topic(http, appid, "Achievements", ru);
            (maps.join().unwrap_or(Ok(Err(Page::Else))), achievements)
        })
    };
    let (Ok(maps), Ok(achievements)) = (maps, achievements) else {
        return (c.value.or(Some(Guides { all, ..Guides::default() })), true);
    };
    let g = Guides { all, maps: maps.unwrap_or_default(), achievements: achievements.unwrap_or_default(), gate: false, sure: true };
    cache.put(&key, &g, now);
    (Some(g), false)
}

// ------------------------------------------------------------------ Wikidata: which places belong to the game

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Facts {
    pub item: String,
    pub wiki: Option<String>,
    pub wiki_ru: Option<String>,
    pub walkthrough: Option<String>,
    pub fixes: Option<String>,
    pub discord: Option<String>,
    pub site: Option<String>,
}

/// What a game is looked up by: always a public number, never its title.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Id {
    Steam(u32),
    /// Number of the Wikidata item.
    Item(u32),
}

/// Games of other launchers whose number is known, by the exact title those launchers use.
const LAUNCHER_GAMES: &[(&str, Id)] = &[
    ("VALORANT", Id::Item(86_919_275)),
    ("League of Legends", Id::Item(223_341)),
    ("Teamfight Tactics", Id::Item(67_650_639)),
    ("Legends of Runeterra", Id::Item(72_716_423)),
    ("World of Warcraft", Id::Item(131_007)),
    ("World of Warcraft Classic", Id::Item(65_056_983)),
    ("World of Warcraft Classic Era", Id::Item(65_056_983)),
    ("World of Warcraft Classic Anniversary", Id::Item(65_056_983)),
    ("World of Warcraft Classic Titan Reforged", Id::Item(65_056_983)),
    ("Hearthstone", Id::Item(8_262_784)),
    ("StarCraft", Id::Item(165_929)),
    ("StarCraft II", Id::Item(239_288)),
    ("Heroes of the Storm", Id::Item(15_139_655)),
    ("Diablo", Id::Item(220_960)),
    ("Diablo II: Resurrected", Id::Steam(2_536_520)),
    ("Diablo III", Id::Item(244_030)),
    ("Diablo IV", Id::Steam(2_344_520)),
    ("Diablo Immortal", Id::Item(58_217_063)),
    ("Overwatch", Id::Steam(2_357_570)),
    ("Overwatch 2", Id::Steam(2_357_570)),
    ("Warcraft III: Reforged", Id::Item(58_202_883)),
    ("Warcraft Rumble", Id::Item(111_820_912)),
    ("Fortnite", Id::Item(349_375)),
    ("Minecraft", Id::Item(49_740)),
    ("Roblox", Id::Item(692_989)),
    ("Genshin Impact", Id::Item(65_059_474)),
    ("Honkai: Star Rail", Id::Item(108_896_777)),
    ("Zenless Zone Zero", Id::Steam(4_162_040)),
    ("Escape from Tarkov", Id::Steam(3_932_890)),
    ("World of Tanks", Id::Steam(1_407_200)),
    ("Rocket League", Id::Steam(252_950)),
    ("Alan Wake 2", Id::Item(108_417_001)),
];

/// Wikis with an address of their own that Wikidata does not name, or names an abandoned copy of. By Wikidata item; every one was looked at
/// in December 2026. A new row needs the same: the right game, and a page that lives.
const OWN_WIKIS: &[(u32, &str)] = &[
    (49_740, "https://minecraft.wiki/"),
    (16_972_008, "https://wiki.factorio.com/"),
    (75_135_732, "https://www.poe2wiki.net/"),
    (1_471_545, "https://wiki.kerbalspaceprogram.com/"),
    (5_449_393, "https://ffxiv.consolegameswiki.com/wiki/FF14_Wiki"),
    (31_602_948, "https://en.uesp.net/wiki/Skyrim:Skyrim"),
    (4_267_401, "https://witcher.fandom.com/wiki/The_Witcher_3:_Wild_Hunt"),
    (22_344_573, "https://dontstarve.wiki.gg/"),
    (20_031_747, "https://ark.wiki.gg/"),
    (118_252_143, "https://ark.wiki.gg/"),
    (20_829_312, "https://stellaris.paradoxwikis.com/"),
    (15_712_701, "https://hoi4.paradoxwikis.com/"),
    (71_701_894, "https://ck3.paradoxwikis.com/"),
    (2_625_075, "https://eu4.paradoxwikis.com/"),
    (116_995_799, "https://cs2.paradoxwikis.com/"),
];

pub fn known_id(title: &str) -> Option<Id> {
    let t = plain(title);
    LAUNCHER_GAMES.iter().find(|(name, _)| plain(name) == t).map(|(_, id)| *id)
}

/// Letters and digits only.
fn plain(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Before the second and last try.
const PAUSE: std::time::Duration = std::time::Duration::from_millis(1500);
const VIDEO_GAME: &str = "Q7889";
const ENGLISH: &str = "Q1860";
const RUSSIAN: &str = "Q7737";
const MANY: &str = "Q20923490";

#[derive(PartialEq, Clone, Copy)]
enum Lang {
    En,
    Ru,
    Other,
}

struct Claim<'a> {
    value: &'a Value,
    all: &'a Value,
}

impl<'a> Claim<'a> {
    fn text(&self) -> Option<&'a str> {
        self.value.as_str().map(str::trim)
    }
    fn qualifiers(&self, p: &str) -> impl Iterator<Item = &'a Value> {
        self.all.get("qualifiers").and_then(|q| q.get(p)).and_then(Value::as_array).into_iter().flatten().filter_map(|q| q.get("datavalue")?.get("value"))
    }
    fn has(&self, p: &str) -> bool {
        self.all.get("qualifiers").and_then(|q| q.get(p)).is_some()
    }
    /// No language said is the same as English here: the property texts ask for a language only when it is another one.
    fn lang(&self) -> Lang {
        let l: Vec<&str> = self.qualifiers("P407").filter_map(|v| v.get("id")?.as_str()).collect();
        if l.is_empty() || l.contains(&ENGLISH) || l.contains(&MANY) {
            Lang::En
        } else if l.contains(&RUSSIAN) {
            Lang::Ru
        } else {
            Lang::Other
        }
    }
}

/// Statements that hold today and for the whole game: not withdrawn, not ended (P582), not about a part of it (P518: its mods, its esports).
fn claims<'a>(e: &'a Value, p: &str) -> Vec<Claim<'a>> {
    let mut v: Vec<(bool, Claim<'a>)> = e
        .get("claims")
        .and_then(|c| c.get(p))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|c| c.get("rank").and_then(Value::as_str) != Some("deprecated"))
        .filter_map(|c| {
            Some((c.get("rank").and_then(Value::as_str) == Some("preferred"), Claim { value: c.get("mainsnak")?.get("datavalue")?.get("value")?, all: c }))
        })
        .filter(|(_, c)| !c.has("P582") && !c.has("P518"))
        .collect();
    v.sort_by_key(|(best, _)| !best);
    v.into_iter().map(|(_, c)| c).collect()
}

fn slug(s: &str) -> bool {
    !s.is_empty() && s.len() <= 60 && !s.starts_with('-') && !s.ends_with('-') && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// A page of a wiki by its title, as the wiki itself writes the address.
fn page(title: &str) -> Option<String> {
    let bad = |c: char| c.is_control() || matches!(c, '#' | '<' | '>' | '[' | ']' | '{' | '}' | '|' | '\\' | '?' | '%');
    if title.is_empty() || title.len() > 200 || title.chars().any(bad) || title.split('/').any(|p| p.is_empty() || p == "." || p == "..") {
        return None;
    }
    let mut out = enc(&title.replace(' ', "_"));
    for (from, to) in [("%2F", "/"), ("%3A", ":"), ("%28", "("), ("%29", ")"), ("%2C", ","), ("%21", "!")] {
        out = out.replace(from, to);
    }
    Some(out)
}

/// `eldenring`, `ru.eldenring` (Fandom), `terraria/ru` (wiki.gg): the name of the wiki when it is in `want`.
fn wiki_name(id: &str, want: Lang) -> Option<&str> {
    let (name, lang) = match (id.split_once('.'), id.split_once('/')) {
        (Some((l, n)), None) => (n, l),
        (None, Some((n, l))) => (n, l),
        _ => (id, ""),
    };
    let ok = match want {
        Lang::En => lang.is_empty() || lang == "en",
        Lang::Ru => lang == "ru",
        Lang::Other => false,
    };
    (ok && slug(name)).then_some(name)
}

/// The wiki of a game or of its series: the official one, else wiki.gg (where communities went that left Fandom), else Fandom.
///
/// Anybody can write into Wikidata, and Minecraft once had the wiki of a video blogger: the name has to be one of the game's.
fn wiki_of(e: &Value, want: Lang) -> Option<String> {
    let names = names_of(e);
    let kind = if want == Lang::Ru { Kind::WikiRu } else { Kind::Wiki };
    let tail = if want == Lang::Ru { "ru/" } else { "" };
    let official = claims(e, "P12203").into_iter().filter(|c| c.lang() == want).find_map(|c| c.text().filter(|u| allowed(kind, u)).map(str::to_string));
    let named = |p: &str, site: &str| {
        claims(e, p).into_iter().find_map(|c| {
            let name = wiki_name(c.text()?, want)?;
            names.fit(name).then(|| format!("https://{name}.{site}/{tail}"))
        })
    };
    official.or_else(|| named("P11994", "wiki.gg")).or_else(|| named("P4073", "fandom.com"))
}

/// "Resident Evil 4 (2005)" for the game of 2023: the article of its namesake.
fn other_year(e: &Value, title: &str) -> bool {
    let Some(year) = title.rsplit_once('(').and_then(|(_, t)| t.get(..4)).filter(|y| y.bytes().all(|b| b.is_ascii_digit())) else { return false };
    let mut out = claims(e, "P577").into_iter().filter_map(|c| c.value.get("time")?.as_str()?.get(1..5)).peekable();
    out.peek().is_some() && !out.any(|y| y == year)
}

/// The article about the game in a wiki that is about the game or its series, not in one about all games.
fn article(e: &Value, wiki: Option<&str>) -> Option<String> {
    let names = names_of(e);
    for (p, site) in [("P11988", "wiki.gg"), ("P6262", "fandom.com")] {
        for c in claims(e, p).into_iter().filter(|c| c.lang() == Lang::En) {
            let Some((name, title)) = c.text().and_then(|t| t.split_once(':')).filter(|(n, _)| slug(n)) else { continue };
            let of_game = names.fit(name);
            if other_year(e, title) {
                continue;
            }
            let same = wiki.is_some_and(|w| w == format!("https://{name}.{site}/"));
            // a series wiki without its article would leave the player at the door of ten games
            if (wiki.is_none() && of_game) || same {
                return Some(format!("https://{name}.{site}/wiki/{}", page(title)?));
            }
        }
    }
    None
}

/// Wikis about every game there is. A title may hold such a word ("Game Dev Tycoon").
const GENERAL: [&str; 8] = ["game", "games", "video-games", "videogames", "steam", "indie", "gaming", "gamicus"];

#[derive(Default)]
struct Names {
    labels: Vec<String>,
    aliases: Vec<String>,
}

impl Names {
    /// Is a wiki of this name about the game? `elderscrolls` for "The Elder Scrolls V: Skyrim", `gta` for a game also called GTA.
    fn fit(&self, wiki: &str) -> bool {
        let w = plain(wiki);
        !GENERAL.contains(&wiki)
            && !wiki.contains("fanon")
            && (self.aliases.iter().chain(&self.labels).any(|n| *n == w) && w.len() >= 3
                || w.len() >= 4 && self.labels.iter().any(|n| n.contains(&w) || n.chars().count() >= 4 && w.contains(n.as_str())))
    }
}

fn names_of(e: &Value) -> Names {
    let of = |v: &Value| v.get("value").and_then(Value::as_str).map(plain);
    let each = |k: &str| e.get(k).and_then(Value::as_object).into_iter().flat_map(|m| m.values());
    Names { labels: each("labels").filter_map(of).collect(), aliases: each("aliases").filter_map(Value::as_array).flatten().filter_map(of).collect() }
}

fn ids_of(e: &Value, p: &str) -> Vec<String> {
    claims(e, p).into_iter().filter_map(|c| c.value.get("id")?.as_str().map(str::to_string)).collect()
}

fn api(http: &dyn Http, query: &str) -> Result<Value, NetError> {
    let url = format!("https://www.wikidata.org/w/api.php?format=json&{query}");
    for wait in [Some(PAUSE), None] {
        let v: Value = serde_json::from_slice(&http.get(&url)?).map_err(|e| NetError::Net(e.to_string()))?;
        // a busy search and too many questions come back as 200 with an error in it: once more, a little later
        if v.get("error").is_none() {
            return Ok(v);
        }
        wait.into_iter().for_each(std::thread::sleep);
    }
    Err(NetError::Status(429))
}

fn entities(http: &dyn Http, ids: &[String]) -> Result<Value, NetError> {
    let mut v = api(http, &format!("action=wbgetentities&props=claims%7Clabels%7Caliases&languages=en%7Cmul&ids={}", ids.join("%7C")))?;
    v.get_mut("entities").map(Value::take).ok_or_else(|| NetError::Net("no entities".into()))
}

fn item_id(s: &str) -> bool {
    s.len() <= 12 && s.strip_prefix('Q').is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// The item of the game. Several can carry one app number (a game and its collection): the game with the fewest numbers of its own is it.
fn find(http: &dyn Http, id: Id) -> Result<Option<(String, Value)>, NetError> {
    let ids: Vec<String> = match id {
        Id::Item(q) => vec![format!("Q{q}")],
        Id::Steam(app) => {
            let v = api(http, &format!("action=query&list=search&srlimit=5&srprop=&srsearch=haswbstatement%3AP1733%3D{app}"))?;
            let hits = v.get("query").and_then(|q| q.get("search")).and_then(Value::as_array).ok_or_else(|| NetError::Net("no list".into()))?;
            hits.iter().filter_map(|h| h.get("title")?.as_str()).filter(|t| item_id(t)).map(str::to_string).collect()
        }
    };
    if ids.is_empty() {
        return Ok(None);
    }
    let mut all = entities(http, &ids)?;
    let fits = |e: &Value| match id {
        Id::Item(_) => true,
        Id::Steam(app) => claims(e, "P1733").iter().any(|c| c.text() == Some(app.to_string().as_str())),
    };
    let best = ids
        .iter()
        .filter(|i| all.get(i.as_str()).is_some_and(fits))
        .min_by_key(|i| all.get(i.as_str()).map(|e| (!ids_of(e, "P31").iter().any(|c| c == VIDEO_GAME), claims(e, "P1733").len())))
        .cloned();
    Ok(best.and_then(|i| all.get_mut(&i).map(Value::take).map(|e| (i, e))))
}

/// The Wikidata item of a game (`Q131007`), chosen as for its guides. `Ok(None)`: no item carries the number.
pub fn item_of(http: &dyn Http, id: Id) -> Result<Option<String>, NetError> {
    Ok(find(http, id)?.map(|(item, _)| item))
}

fn read_facts(http: &dyn Http, id: Id) -> Result<Facts, NetError> {
    let Some((item, e)) = find(http, id)? else { return Ok(Facts::default()) };
    let own = OWN_WIKIS.iter().find(|(q, _)| item == format!("Q{q}")).map(|(_, url)| url.to_string());
    let (mut wiki, mut wiki_ru) = (own.or_else(|| wiki_of(&e, Lang::En)), wiki_of(&e, Lang::Ru));
    if wiki.is_none() {
        let mut series = ids_of(&e, "P179");
        series.extend(ids_of(&e, "P8345"));
        series.retain(|s| item_id(s));
        series.dedup();
        series.truncate(3);
        if !series.is_empty() {
            let all = entities(http, &series)?;
            let of = |l: Lang| series.iter().find_map(|s| wiki_of(all.get(s)?, l));
            wiki = of(Lang::En);
            wiki_ru = wiki_ru.or_else(|| of(Lang::Ru));
        }
        wiki = article(&e, wiki.as_deref()).or(wiki);
    }
    let paged = |p: &str, base: &str| claims(&e, p).into_iter().find_map(|c| Some(format!("{base}{}", page(c.text()?)?)));
    let invite = |c: Claim<'_>| {
        let code = c.qualifiers("P9078").last()?.as_str()?;
        ((2..=32).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')).then(|| format!("https://discord.com/invite/{code}"))
    };
    let site =
        |want: Lang| claims(&e, "P856").into_iter().filter(|c| c.lang() == want).find_map(|c| c.text().filter(|u| allowed(Kind::Site, u)).map(str::to_string));
    Ok(Facts {
        wiki,
        wiki_ru,
        walkthrough: paged("P9075", "https://strategywiki.org/wiki/"),
        fixes: paged("P6337", "https://www.pcgamingwiki.com/wiki/"),
        discord: claims(&e, "P9345").into_iter().find_map(invite),
        // addresses there grow old: a few of those looked at were dead or another game's by now. A Steam game has the one its developer
        // keeps on the store page; the fixed list of other launchers' games was checked by hand
        site: if matches!(id, Id::Item(_)) { site(Lang::En) } else { None },
        item,
    })
}

/// The places Wikidata knows for a game. The disk answers for a month, and offline for as long as it takes. The flag: Wikidata did not answer.
pub fn facts(http: Option<&dyn Http>, cache: &Cache, id: Id, now: i64) -> (Option<Facts>, bool) {
    let key = match id {
        Id::Steam(a) => format!("places-{a}"),
        Id::Item(q) => format!("places-q{q}"),
    };
    let c: Cached<Facts> = cache.get(&key, TTL_FACTS, now);
    let Some(http) = http.filter(|_| c.value.is_none() || c.stale) else { return (c.value, false) };
    match read_facts(http, id) {
        Ok(f) => {
            cache.put(&key, &f, now);
            (Some(f), false)
        }
        Err(_) => (c.value, true),
    }
}

// ------------------------------------------------------------------ the list

/// What the app already knows from elsewhere.
#[derive(Debug, Clone, Default)]
pub struct Known {
    /// The website the developer gives on the Steam page.
    pub site: Option<String>,
    /// The PCGamingWiki page the second screen of the game found.
    pub fixes: Option<String>,
}

/// The places in the order a stuck player needs them, [`MAX_PLACES`] at most.
pub fn places(steam: Option<(u32, Guides)>, facts: &Facts, known: &Known, ru: bool) -> Vec<Place> {
    let mut out: Vec<Place> = Vec::new();
    let mut add = |kind: Kind, url: Option<String>, c: Option<Count>| {
        if let Some(url) = url.filter(|u| allowed(kind, u)) {
            let host = host_of(&url).unwrap_or_default().trim_start_matches("www.").to_string();
            out.push(Place { kind, url, host, count: c.map(|c| c.n), ru: c.is_some_and(|c| c.ru) });
        }
    };
    let list = |topic: &str, of: fn(&Guides) -> Count| {
        let (app, g) = steam?;
        let c = of(&g);
        (c.n > 0).then(|| (guides_url(app, topic, c.ru), c))
    };
    let steam_list = |x: Option<(String, Count)>| x.map_or((None, None), |(u, c)| (Some(u), Some(c)));
    let (u, c) = match steam {
        Some((app, g)) if g.gate => (Some(format!("https://steamcommunity.com/app/{app}/guides/")), None),
        _ => steam_list(list("", |g| g.all)),
    };
    let guides = u.is_some();
    add(Kind::Guides, u, c);
    add(Kind::Wiki, facts.wiki.clone(), None);
    if ru {
        add(Kind::WikiRu, facts.wiki_ru.clone(), None);
    }
    let (u, c) = steam_list(list("Maps or Levels", |g| g.maps));
    add(Kind::Maps, u, c);
    let (u, c) = steam_list(list("Achievements", |g| g.achievements));
    add(Kind::Achievements, u, c);
    // many pages there are only begun: worth a row when there is nothing better
    if facts.wiki.is_none() && !guides {
        add(Kind::Walkthrough, facts.walkthrough.clone(), None);
    }
    add(Kind::Fixes, facts.fixes.clone().or_else(|| known.fixes.clone()), None);
    if facts.discord.is_some() {
        add(Kind::Discord, facts.discord.clone(), None);
    } else {
        // the developer keeps the address on the store page up to date; the one of Wikidata is the second choice
        let site = known.site.clone().filter(|u| allowed(Kind::Site, u)).or_else(|| facts.site.clone());
        add(Kind::Site, site, None);
    }
    out.truncate(MAX_PLACES);
    out
}

/// A plain search in the user's browser: for a game, or for one achievement of it.
pub fn search_url(title: &str, achievement: Option<&str>, ru: bool) -> String {
    let short = |s: &str| s.chars().filter(|c| !c.is_control() && !matches!(c, '™' | '®' | '©' | '"')).take(120).collect::<String>().trim().to_string();
    let title = short(title);
    let q = match (achievement.map(short).filter(|a| !a.is_empty()), ru) {
        (Some(a), true) => format!("{title} достижение \"{a}\" как получить"),
        (Some(a), false) => format!("{title} achievement \"{a}\" how to get"),
        (None, true) => format!("{title} прохождение гайд"),
        (None, false) => format!("{title} guide walkthrough"),
    };
    format!("https://duckduckgo.com/?q={}", enc(&q))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::FakeHttp;
    use serde_json::json;

    fn cache(name: &str) -> Cache {
        let d = std::env::temp_dir().join(format!("hex-guides-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        Cache::new(d)
    }
    fn c(v: Value) -> Value {
        json!({ "rank": "normal", "mainsnak": { "datavalue": { "value": v } } })
    }
    fn with(mut v: Value, q: Value) -> Value {
        v["qualifiers"] =
            q.as_object().unwrap().iter().map(|(k, v)| (k.clone(), json!([{ "datavalue": { "value": v } }]))).collect::<serde_json::Map<_, _>>().into();
        v
    }
    fn ranked(mut v: Value, rank: &str) -> Value {
        v["rank"] = rank.into();
        v
    }
    fn item(title: &str, claims: Value) -> Value {
        json!({ "labels": { "en": { "value": title } }, "claims": claims })
    }

    #[test]
    fn addresses_follow_the_rule() {
        for (k, u) in [
            (Kind::Guides, "https://steamcommunity.com/app/10/guides/?browsefilter=toprated"),
            (Kind::Wiki, "https://eldenring.wiki.gg/"),
            (Kind::Wiki, "https://wiki.leagueoflegends.com/en-us/"),
            (Kind::Fixes, "https://www.pcgamingwiki.com/wiki/Elden_Ring"),
            (Kind::Site, "https://www.stardewvalley.net/"),
            (Kind::Discord, "https://discord.com/invite/terraria"),
            (Kind::Site, "https://www.playstation.com/en-us/games/ghost-of-tsushima/pc/"),
        ] {
            assert!(allowed(k, u), "{u}");
        }
        for (k, u) in [
            (Kind::Guides, "https://steamcommunity.com/linkfilter/?url=x"),
            (Kind::Guides, "https://steamcommunity.com.evil.net/app/10/"),
            (Kind::Fixes, "https://www.pcgamingwiki.com.evil.net/wiki/X"),
            (Kind::Discord, "https://discord.gg/terraria"),
            (Kind::Site, "http://www.thewitcher.com"),
            (Kind::Site, "https://bit.ly/abc"),
            (Kind::Site, "https://www.playstation.com/god-of-war/"),
            (Kind::Site, "https://www.google.com/url?q=https://x.com"),
            (Kind::Site, "https://track.example.com/?to=https%3A%2F%2Fx.com"),
            (Kind::Site, "https://user@example.com/"),
            (Kind::Site, "https://example.com:8443/"),
            (Kind::Site, "https://127.0.0.1/"),
            (Kind::Site, "https://localhost/"),
            (Kind::Site, "https://xn--80ak6aa92e.com/"),
            (Kind::Site, "https://exam ple.com/"),
            (Kind::Site, "https://example.com\\@evil.net/"),
            (Kind::Site, "https://пример.рф/"),
            (Kind::Site, "javascript:alert(1)"),
            (Kind::Site, ""),
        ] {
            assert!(!allowed(k, u), "{u}");
        }
    }

    #[test]
    fn counts_are_read_or_not_known() {
        let of = |html: &str| match read_page(html) {
            Page::List(n) => n.to_string(),
            Page::Gate => "gate".into(),
            Page::Else => "else".into(),
        };
        assert_eq!(of(r#"<div class="workshopBrowsePagingInfo">Showing 1-30 of 1,515 entries</div>"#), "1515");
        assert_eq!(of(r#"<form id="AppHubSearch">"#), "0");
        assert_eq!(of(r#"<div class="contentcheck_header">THIS GAME CONTAINS"#), "gate");
        assert_eq!(of("<html>Error</html>"), "else");
        assert_eq!(of(r#"<div class="workshopBrowsePagingInfo">soon</div>"#), "else");
    }

    #[test]
    fn guides_are_asked_once_and_english_ones_stand_in_for_few_russian() {
        let n = |n: u32| format!(r#"<div class="workshopBrowsePagingInfo">Showing 1-30 of {n} entries</div>"#);
        let http = FakeHttp::new()
            .with_contains("toprated&requiredtags%5B%5D=russian", n(40))
            .with_contains("Maps%20or%20Levels&requiredtags%5B%5D=russian", n(1))
            .with_contains("Maps%20or%20Levels&requiredtags%5B%5D=english", n(9))
            .with_contains("Achievements&requiredtags%5B%5D=", r#"<form id="AppHubSearch">"#);
        let cache = cache("count");
        let (g, failed) = guides(Some(&http), &cache, 10, true, 1000);
        let g = g.unwrap();
        assert!(!failed);
        assert_eq!((g.all, g.maps, g.achievements.n), (Count { n: 40, ru: true }, Count { n: 9, ru: false }, 0));
        let asked = http.count();
        assert_eq!(guides(Some(&http), &cache, 10, true, 1000 + TTL_GUIDES).0, Some(g));
        assert_eq!(http.count(), asked, "from the disk");
        assert_eq!(guides(None, &cache, 10, true, 1000 + 90 * DAY), (Some(g), false), "offline, however old");

        let list = places(Some((10, g)), &Facts::default(), &Known::default(), true);
        assert_eq!(list.iter().map(|p| (p.kind, p.count, p.ru)).collect::<Vec<_>>(), [(Kind::Guides, Some(40), true), (Kind::Maps, Some(9), false)]);
        assert!(list[1].url.ends_with("Maps%20or%20Levels&requiredtags%5B%5D=english"));

        // no list: nothing is shown, and it is asked again the next day
        let odd = FakeHttp::new().with_contains("guides", "<html>Error</html>");
        assert_eq!(guides(Some(&odd), &cache, 11, false, 1000).0.map(|g| g.all.n), Some(0));
        assert_eq!(guides(Some(&http), &cache, 11, true, 1000).0.map(|g| g.all.n), Some(40), "the language is part of the key");
        let gated = FakeHttp::new().with_contains("guides", "<div class=\"contentcheck_header\">");
        let g = guides(Some(&gated), &cache, 12, false, 1000).0.unwrap();
        let list = places(Some((12, g)), &Facts { walkthrough: Some("https://strategywiki.org/wiki/A".into()), ..Facts::default() }, &Known::default(), false);
        assert_eq!(list.iter().map(|p| (p.kind, p.count)).collect::<Vec<_>>(), [(Kind::Guides, None)], "the list exists, how long it is is not known");
        let before = odd.count();
        guides(Some(&odd), &cache, 11, false, 1000 + 2 * DAY);
        assert!(odd.count() > before);
    }

    #[test]
    fn facts_come_from_the_item_with_the_number() {
        let game = item(
            "Elden Ring",
            json!({
                "P31": [c(json!({ "id": "Q7889" }))],
                "P1733": [c(json!("10"))],
                "P11994": [with(c(json!("eldenmods")), json!({ "P518": { "id": "Q1" } })), c(json!("eldenring"))],
                "P4073": [c(json!("markiplier")), c(json!("eldenring")), c(json!("ru.eldenring"))],
                "P6337": [c(json!("Elden_Ring"))],
                "P9075": [c(json!("Elden_Ring"))],
                "P856": [with(c(json!("https://old.example.com")), json!({ "P582": { "time": "x" } })), c(json!("http://www.eldenring.com")), c(json!("https://eldenring.com/a"))],
                "P9345": [with(c(json!("1")), json!({ "P9078": "eldenring" }))],
            }),
        );
        let bundle = item("Elden Ring Collection", json!({ "P31": [c(json!({ "id": "Q7889" }))], "P1733": [c(json!("10")), c(json!("11"))] }));
        let other = item("Not it", json!({ "P1733": [ranked(c(json!("10")), "deprecated")] }));
        let http = FakeHttp::new()
            .with_contains(
                "haswbstatement%3AP1733%3D10",
                json!({ "query": { "search": [{ "title": "Q3" }, { "title": "Q2" }, { "title": "Q1" }] } }).to_string(),
            )
            .with_contains("ids=Q3%7CQ2%7CQ1", json!({ "entities": { "Q1": game, "Q2": bundle, "Q3": other } }).to_string());
        let cache = cache("facts");
        let (f, failed) = facts(Some(&http), &cache, Id::Steam(10), 1000);
        let f = f.unwrap();
        assert!(!failed);
        assert_eq!(f.item, "Q1");
        assert_eq!(f.wiki.as_deref(), Some("https://eldenring.wiki.gg/"));
        assert_eq!(f.wiki_ru.as_deref(), Some("https://eldenring.fandom.com/ru/"));
        assert_eq!(f.site, None, "a Steam game has the address of its store page");
        let by_item = facts(
            Some(&FakeHttp::new().with_contains(
                "ids=Q1",
                json!({ "entities": { "Q1": item("A", json!({ "P856": [c(json!("http://a.com")), c(json!("https://a.com/b"))] })) } }).to_string(),
            )),
            &cache,
            Id::Item(1),
            1000,
        )
        .0;
        assert_eq!(by_item.unwrap().site.as_deref(), Some("https://a.com/b"));
        assert_eq!(f.discord.as_deref(), Some("https://discord.com/invite/eldenring"));
        let kinds = |ru| places(None, &f, &Known::default(), ru).iter().map(|p| p.kind).collect::<Vec<_>>();
        assert_eq!(kinds(false), [Kind::Wiki, Kind::Fixes, Kind::Discord], "no walkthrough beside a wiki, no site beside the Discord");
        assert_eq!(kinds(true), [Kind::Wiki, Kind::WikiRu, Kind::Fixes, Kind::Discord]);
        let asked = http.count();
        assert_eq!(facts(Some(&http), &cache, Id::Steam(10), 1000 + TTL_FACTS).0, Some(f));
        assert_eq!(http.count(), asked);
    }

    #[test]
    fn the_wiki_of_the_series_and_its_article() {
        let game = item(
            "The Elder Scrolls V: Skyrim",
            json!({
                "P179": [c(json!({ "id": "Q5" }))],
                "P6262": [c(json!("gamicus:Skyrim")), c(json!("elderscrolls:Skyrim (game)")), c(json!("elderscrolls:../x"))],
            }),
        );
        let series = item("The Elder Scrolls", json!({ "P4073": [c(json!("elderscrolls"))] }));
        let http = FakeHttp::new()
            .with_contains("ids=Q4", json!({ "entities": { "Q4": game } }).to_string())
            .with_contains("ids=Q5", json!({ "entities": { "Q5": series } }).to_string());
        let f = facts(Some(&http), &cache("series"), Id::Item(4), 1).0.unwrap();
        assert_eq!(f.wiki.as_deref(), Some("https://elderscrolls.fandom.com/wiki/Skyrim_(game)"));
        assert!(page("../x").is_none() && page("a|b").is_none() && page("").is_none());
        assert_eq!(page("Fallout: New Vegas/Ой").as_deref(), Some("Fallout:_New_Vegas/%D0%9E%D0%B9"));
    }

    #[test]
    fn a_namesake_of_another_year_and_fan_fiction_are_not_the_game() {
        let game = item(
            "Resident Evil 4",
            json!({
                "P577": [c(json!({ "time": "+2023-03-24T00:00:00Z" }))],
                "P6262": [c(json!("residentevil4fanon:Resident Evil 4")), c(json!("residentevil:Resident_Evil_4_(2005)")), c(json!("residentevil:Resident_Evil_4_(2023_game)"))],
            }),
        );
        assert_eq!(article(&game, None).as_deref(), Some("https://residentevil.fandom.com/wiki/Resident_Evil_4_(2023_game)"));
    }

    #[test]
    fn wikis_of_their_own_pass_the_rule_and_come_first() {
        for (q, url) in OWN_WIKIS {
            assert!(allowed(Kind::Wiki, url), "{url}");
            assert_eq!(OWN_WIKIS.iter().filter(|(o, _)| o == q).count(), 1);
        }
        let http = FakeHttp::new()
            .with_contains("ids=Q49740", json!({ "entities": { "Q49740": item("Minecraft", json!({ "P4073": [c(json!("minecraft"))] })) } }).to_string());
        assert_eq!(facts(Some(&http), &cache("own"), Id::Item(49_740), 1).0.unwrap().wiki.as_deref(), Some("https://minecraft.wiki/"));
    }

    #[test]
    fn a_failure_is_not_kept_and_nothing_found_is() {
        let cache = cache("fail");
        assert_eq!(facts(Some(&FakeHttp::new()), &cache, Id::Steam(10), 1), (None, true));
        let none = FakeHttp::new().with_contains("haswbstatement", r#"{"query":{"search":[]}}"#);
        assert_eq!(facts(Some(&none), &cache, Id::Steam(10), 1), (Some(Facts::default()), false));
        assert_eq!(facts(Some(&FakeHttp::new()), &cache, Id::Steam(10), 2), (Some(Facts::default()), false), "remembered");
        assert!(places(None, &Facts::default(), &Known::default(), true).is_empty());
    }

    #[test]
    fn never_more_than_six_and_the_site_of_the_store_first() {
        let u = |s: &str| Some(format!("https://{s}/"));
        let f = Facts {
            wiki: u("a.wiki.gg"),
            wiki_ru: u("b.wiki.gg"),
            fixes: Some("https://www.pcgamingwiki.com/wiki/A".into()),
            site: u("old.example.com"),
            ..Facts::default()
        };
        let one = Count { n: 5, ru: false };
        let known = Known { site: Some("https://example.com/game".into()), fixes: None };
        let g = Guides { all: one, maps: one, achievements: one, gate: false, sure: true };
        assert_eq!(places(Some((1, g)), &f, &known, true).len(), MAX_PLACES);
        assert_eq!(places(Some((1, g)), &f, &known, false).last().unwrap().url, "https://example.com/game");
        let http_only = Known { site: Some("http://example.com".into()), fixes: None };
        assert_eq!(places(None, &f, &http_only, false).last().unwrap().host, "old.example.com");
    }

    #[test]
    fn titles_of_launchers_and_the_search() {
        assert_eq!(known_id("VALORANT"), known_id("Valorant™"));
        assert_eq!(known_id("Overwatch® 2"), Some(Id::Steam(2_357_570)));
        assert_eq!(known_id("Overwatch"), known_id("Overwatch 2"));
        assert_eq!(known_id("World of Warcraft Classic Anniversary"), known_id("World of Warcraft Classic"));
        assert_eq!(known_id("My own thing"), None);
        assert_eq!(search_url("A & B™", None, false), "https://duckduckgo.com/?q=A%20%26%20B%20guide%20walkthrough");
        assert!(search_url("A", Some("Fin\nal \"boss\""), false).ends_with("A%20achievement%20%22Final%20boss%22%20how%20to%20get"));
        assert!(host_of(&search_url("Ведьмак 3", Some("Охотник"), true)).is_some());
    }
}
