//! Friends of the user's own accounts: who is online and what they play. Pure logic, no UI, no Tauri.
//!
//! Data comes only from the sign-ins the user already made (Steam access token, Epic launcher token, optional Xbox sign-in),
//! so private profiles work and no Web API key is needed. Nothing here sends anything anywhere except the platform's own API host
//! (`hosts`). There is no chat: "Написать" is a deep link that opens the platform's own client (see [`link_for`]).
//! Contract and research notes: docs/ARCHITECTURE.md ("Friends"), docs/ACCOUNTS-RESEARCH.md (section 9).
use crate::error::{AccError, Result};
use crate::http::{Http, Resp};
use crate::util::{now_unix, urlencode, STEAM64_BASE};
use crate::vault::Credential;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Platforms that deliver friends, in name priority order (the merged person is named after the first one that knows them).
pub const PLATFORMS: [&str; 4] = ["steam", "xbox", "epic", "ea"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Presence {
    Online,
    Away,
    Offline,
    /// The platform gave no status (Epic without XMPP, a local fallback list).
    #[default]
    Unknown,
}

impl Presence {
    fn rank(self) -> u8 {
        match self {
            Presence::Online => 3,
            Presence::Away => 2,
            Presence::Offline => 1,
            Presence::Unknown => 0,
        }
    }
    pub fn is_up(self) -> bool {
        matches!(self, Presence::Online | Presence::Away)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FriendGame {
    pub title: String,
    /// Steam appid when the platform says it; other platforms match by title.
    pub appid: Option<u32>,
}

/// One friend on one platform.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Friend {
    pub platform: String,
    pub id: String,
    /// The name of the account; addresses are built from it.
    pub name: String,
    /// What the user calls this friend on the platform (an Epic alias), when that is another name.
    #[serde(default)]
    pub nick: Option<String>,
    pub avatar: Option<String>,
    pub state: Presence,
    pub game: Option<FriendGame>,
    /// When the friend was last online (Steam only).
    #[serde(default)]
    pub last_seen: Option<i64>,
    /// Steam lobby the friend is in and lets friends join. Good for minutes only: never written to the disk or sent to the page.
    #[serde(skip)]
    pub lobby: Option<u64>,
}

impl Friend {
    /// Link that starts the friend's game and joins them, the one behind Steam's own "Join game" button.
    pub fn join_link(&self) -> Option<String> {
        if self.platform != "steam" || !is_digits(&self.id) {
            return None;
        }
        lobby_link(self.game.as_ref()?.appid?, self.lobby?, &self.id)
    }

    pub fn key(&self) -> String {
        account_key(&self.platform, &self.id)
    }
}

pub fn account_key(platform: &str, id: &str) -> String {
    format!("{platform}:{id}")
}

/// `steam://joinlobby/<appid>/<lobby>/<steamid of a member>`.
pub fn lobby_link(appid: u32, lobby: u64, steamid: &str) -> Option<String> {
    (is_digits(steamid) && appid != 0 && lobby != 0).then(|| format!("steam://joinlobby/{appid}/{lobby}/{steamid}"))
}

fn is_digits(s: &str) -> bool {
    !s.is_empty() && s.len() <= 20 && s.bytes().all(|b| b.is_ascii_digit())
}

/// Deep link for "Профиль" / "Написать". The id comes from our own cache, never from the UI; only the platform's own client or
/// site is opened. `None` = no such link (Epic and Xbox have no documented chat link: the UI then hides the item).
pub fn link_for(platform: &str, id: &str, name: &str, action: &str) -> Option<String> {
    match (platform, action) {
        ("steam", "chat") if is_digits(id) => Some(format!("steam://friends/message/{id}")),
        ("steam", "profile") if is_digits(id) => Some(format!("steam://url/SteamIDPage/{id}")),
        ("xbox", "profile") if !name.is_empty() => Some(format!("https://www.xbox.com/play/user/{}", urlencode(name))),
        ("epic", "profile") if !name.is_empty() => Some(format!("https://www.epicgames.com/id/{}", urlencode(name))),
        _ => None,
    }
}

pub fn can_link(platform: &str, action: &str) -> bool {
    link_for(platform, "1", "x", action).is_some()
}

/// Only https pictures are kept (the page's CSP decides which hosts it may load).
fn clean_avatar(url: Option<&str>) -> Option<String> {
    let u = url?.trim();
    let u = if let Some(rest) = u.strip_prefix("http://") { format!("https://{rest}") } else { u.to_string() };
    (u.starts_with("https://") && u.len() < 400 && !u.contains(char::is_whitespace)).then_some(u)
}

fn clean_name(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(64).collect()
}

/// 401 / 403: sign in again; 429: later; 408 and 5xx: the server or the line (worth a retry); any other code is a real failure, not "no connection".
fn status_error(platform: &str, status: u16) -> AccError {
    match status {
        401 | 403 => AccError::Auth(format!("{platform} http {status}")),
        429 => AccError::RateLimited,
        s if s == 408 || s >= 500 => AccError::Network(format!("{platform} http {s}")),
        s => AccError::Parse(format!("{platform} http {s}")),
    }
}

/// Pauses before the second and the third try of a Web API call (none in tests).
const RETRY_WAITS_MS: [u64; 2] = if cfg!(test) { [0, 0] } else { [700, 2000] };

/// GET that rides out short hiccups: a dropped connection or a 408 / 5xx answer is tried again (twice at most); a 4xx never is.
fn get_retry(http: &dyn Http, url: &str) -> Result<Resp> {
    let mut tries = RETRY_WAITS_MS.iter();
    loop {
        let r = http.get(url, &[]);
        let transient = match &r {
            Ok(resp) => resp.status == 408 || resp.status >= 500,
            Err(AccError::Network(_)) => true,
            Err(_) => false,
        };
        match tries.next() {
            Some(ms) if transient => std::thread::sleep(std::time::Duration::from_millis(*ms)),
            _ => return r,
        }
    }
}

// ---- Steam

/// `ISteamUser/GetFriendList` -> steamids.
pub fn parse_steam_friend_ids(json: &str) -> Result<Vec<String>> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| AccError::Parse("steam friends: not json".into()))?;
    let list = v.pointer("/friendslist/friends").and_then(|f| f.as_array()).ok_or_else(|| AccError::Parse("steam friends: no list".into()))?;
    Ok(list.iter().filter_map(|f| f.get("steamid").and_then(|s| s.as_str())).filter(|s| is_digits(s)).map(str::to_string).collect())
}

/// `ISteamUser/GetPlayerSummaries` -> friends with status and the game they are in.
pub fn parse_steam_summaries(json: &str) -> Result<Vec<Friend>> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| AccError::Parse("steam summaries: not json".into()))?;
    let players = v.pointer("/response/players").and_then(|p| p.as_array()).ok_or_else(|| AccError::Parse("steam summaries: no players".into()))?;
    Ok(players
        .iter()
        .filter_map(|p| {
            let id = p.get("steamid")?.as_str().filter(|s| is_digits(s))?.to_string();
            let name = clean_name(p.get("personaname").and_then(|n| n.as_str()).unwrap_or(""));
            let appid =
                p.get("gameid").and_then(|g| g.as_str().and_then(|s| s.parse::<u32>().ok()).or_else(|| g.as_u64().map(|n| n as u32))).filter(|a| *a != 0);
            let title = p.get("gameextrainfo").and_then(|g| g.as_str()).map(clean_name).filter(|t| !t.is_empty());
            let game = match (title, appid) {
                (Some(title), appid) => Some(FriendGame { title, appid }),
                (None, Some(a)) => Some(FriendGame { title: format!("Steam {a}"), appid: Some(a) }),
                _ => None,
            };
            let state = match p.get("personastate").and_then(|s| s.as_u64()).unwrap_or(0) {
                0 => Presence::Offline,
                3 | 4 => Presence::Away,
                _ => Presence::Online,
            };
            let state = if game.is_some() && state == Presence::Offline { Presence::Online } else { state };
            Some(Friend {
                platform: "steam".into(),
                id,
                name: if name.is_empty() { "Steam".into() } else { name },
                avatar: clean_avatar(p.get("avatarfull").or_else(|| p.get("avatarmedium")).and_then(|a| a.as_str())),
                state,
                lobby: game.as_ref().and(appid).and_then(|_| p.get("lobbysteamid")?.as_str()?.parse::<u64>().ok()).filter(|l| *l != 0),
                game,
                nick: None,
                last_seen: p.get("lastlogoff").and_then(|t| t.as_u64()).and_then(|t| i64::try_from(t).ok()).filter(|t| *t > 0 && *t <= now_unix()),
            })
        })
        .collect())
}

/// How often is there a session to join at all? (Steam friends in a game with a number, those of them with a lobby.)
pub fn lobby_stats(friends: &[Friend]) -> (usize, usize) {
    let playing = || friends.iter().filter(|f| f.platform == "steam" && f.game.as_ref().is_some_and(|g| g.appid.is_some()));
    (playing().count(), playing().filter(|f| f.lobby.is_some()).count())
}

/// Friend list + persona states with the user's own access token (no Web API key). Batches of 100 ids.
pub fn fetch_steam(http: &dyn Http, cred: &Credential) -> Result<Vec<Friend>> {
    let (Some(token), Some(me)) = (cred.access_token.as_deref(), cred.user_id.as_deref()) else { return Err(AccError::Auth("no steam token".into())) };
    if cred.expires_at.is_some_and(|e| e <= now_unix() + 30) {
        return Err(AccError::NeedsSession);
    }
    fetch_steam_with(http, "access_token", token, me)
}

/// The same two calls with the user's optional Web API key instead of a sign-in: works while the friend list of that profile is public.
pub fn fetch_steam_key(http: &dyn Http, key: &str, steamid: &str) -> Result<Vec<Friend>> {
    fetch_steam_with(http, "key", key, steamid)
}

/// Does the key see this profile's friend list (it is public, and not empty)? One request, nothing is kept.
pub fn steam_key_covers(http: &dyn Http, key: &str, steamid: &str) -> Result<bool> {
    let r = http.get(
        &format!("https://api.steampowered.com/ISteamUser/GetFriendList/v1/?key={}&steamid={}&relationship=friend", urlencode(key), urlencode(steamid)),
        &[],
    )?;
    match r.status {
        200 => Ok(!parse_steam_friend_ids(&r.body)?.is_empty()),
        401 | 403 => Ok(false),
        s => Err(status_error("steam", s)),
    }
}

/// 401 / 403 become `NeedsSession`: with the access token that means the cached sign-in is stale.
fn steam_refused(status: u16) -> AccError {
    match status_error("steam", status) {
        AccError::Auth(_) => AccError::NeedsSession,
        e => e,
    }
}

fn fetch_steam_with(http: &dyn Http, param: &str, token: &str, me: &str) -> Result<Vec<Friend>> {
    let r = get_retry(
        http,
        &format!("https://api.steampowered.com/ISteamUser/GetFriendList/v1/?{param}={}&steamid={}&relationship=friend", urlencode(token), urlencode(me)),
    )?;
    if r.status != 200 {
        return Err(steam_refused(r.status));
    }
    let ids = parse_steam_friend_ids(&r.body)?;
    let mut out = Vec::new();
    for chunk in ids.chunks(100) {
        let r = get_retry(
            http,
            &format!("https://api.steampowered.com/ISteamUser/GetPlayerSummaries/v2/?{param}={}&steamids={}", urlencode(token), chunk.join(",")),
        )?;
        if r.status != 200 {
            return Err(steam_refused(r.status));
        }
        out.extend(parse_steam_summaries(&r.body)?);
    }
    Ok(out)
}

/// One player right now (a friend about to be joined, or the user's own session): one request.
pub fn fetch_steam_one(http: &dyn Http, param: &str, token: &str, steamid: &str) -> Result<Option<Friend>> {
    if !is_digits(steamid) {
        return Ok(None);
    }
    let r = get_retry(http, &format!("https://api.steampowered.com/ISteamUser/GetPlayerSummaries/v2/?{param}={}&steamids={steamid}", urlencode(token)))?;
    if r.status != 200 {
        return Err(steam_refused(r.status));
    }
    Ok(parse_steam_summaries(&r.body)?.into_iter().find(|f| f.id == steamid))
}

/// Games Steam shows of this friend. `None`: the friend keeps them private (Steam then answers with an empty object).
pub fn fetch_steam_games(http: &dyn Http, param: &str, token: &str, steamid: &str) -> Result<Option<Vec<u32>>> {
    if !is_digits(steamid) {
        return Ok(None);
    }
    let r = get_retry(
        http,
        &format!(
            "https://api.steampowered.com/IPlayerService/GetOwnedGames/v1/?{param}={}&steamid={steamid}&include_played_free_games=true&include_appinfo=false",
            urlencode(token)
        ),
    )?;
    if r.status != 200 {
        return Err(steam_refused(r.status));
    }
    parse_steam_games(&r.body)
}

pub fn parse_steam_games(json: &str) -> Result<Option<Vec<u32>>> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| AccError::Parse("steam games: not json".into()))?;
    let r = v.get("response").ok_or_else(|| AccError::Parse("steam games: no response".into()))?;
    let list = r.get("games").and_then(|g| g.as_array());
    Ok(list.map(|l| l.iter().filter_map(|g| u32::try_from(g.get("appid")?.as_u64()?).ok()).collect()))
}

/// `<Steam>\userdata\<id32>\config\localconfig.vdf` of a steamid64.
pub fn steam_localconfig_path(steam_root: &std::path::Path, steamid64: &str) -> Option<std::path::PathBuf> {
    let id32 = steamid64.parse::<u64>().ok()?.checked_sub(STEAM64_BASE)?;
    Some(steam_root.join("userdata").join(id32.to_string()).join("config").join("localconfig.vdf"))
}

/// Local fallback: names (and avatar hashes) the Steam client remembers in `localconfig.vdf` -> "friends". No status.
pub fn parse_local_steam_friends(text: &str) -> Vec<Friend> {
    let Ok(root) = hex_sources::vdf::parse_text(text) else { return Vec::new() };
    let Some(friends) = root.path(&["UserLocalConfigStore", "friends"]).or_else(|| root.get("friends")) else { return Vec::new() };
    friends
        .children()
        .iter()
        .filter_map(|(k, v)| {
            let id32 = k.parse::<u64>().ok().filter(|n| *n > 0 && *n < u32::MAX as u64)?;
            let name = clean_name(v.get_str("name")?);
            if name.is_empty() {
                return None;
            }
            let avatar = v
                .get_str("avatar")
                .filter(|h| h.len() == 40 && h.bytes().all(|b| b.is_ascii_hexdigit()))
                .map(|h| format!("https://avatars.steamstatic.com/{}_full.jpg", h.to_ascii_lowercase()));
            Some(Friend { platform: "steam".into(), id: (STEAM64_BASE + id32).to_string(), name, avatar, ..Friend::default() })
        })
        .collect()
}

// ---- Epic

const EPIC_FRIENDS: &str = "https://friends-public-service-prod.ol.epicgames.com/friends/api/v1";
const EPIC_ACCOUNTS: &str = "https://account-public-service-prod03.ol.epicgames.com/account/api/public/account";

/// `friends/v1/<me>/summary` -> (account id, alias the user gave).
pub fn parse_epic_summary(json: &str) -> Result<Vec<(String, Option<String>)>> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| AccError::Parse("epic friends: not json".into()))?;
    let list = v.get("friends").and_then(|f| f.as_array()).ok_or_else(|| AccError::Parse("epic friends: no list".into()))?;
    Ok(list
        .iter()
        .filter_map(|f| {
            let id = f.get("accountId")?.as_str().filter(|i| !i.is_empty() && i.len() < 64 && i.bytes().all(|b| b.is_ascii_alphanumeric()))?.to_string();
            let alias = f.get("alias").and_then(|a| a.as_str()).map(clean_name).filter(|a| !a.is_empty());
            Some((id, alias))
        })
        .collect())
}

/// `account/api/public/account?accountId=..` -> id -> display name.
pub fn parse_epic_accounts(json: &str) -> Result<BTreeMap<String, String>> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| AccError::Parse("epic accounts: not json".into()))?;
    let list = v.as_array().ok_or_else(|| AccError::Parse("epic accounts: not a list".into()))?;
    Ok(list
        .iter()
        .filter_map(|a| Some((a.get("id")?.as_str()?.to_string(), clean_name(a.get("displayName")?.as_str()?))))
        .filter(|(_, n)| !n.is_empty())
        .collect())
}

/// Friend list and names. Epic has no status over plain REST (it is XMPP): everybody is `Unknown`, nothing is faked.
pub fn fetch_epic(http: &dyn Http, cred: &Credential) -> Result<Vec<Friend>> {
    let (Some(token), Some(me)) = (cred.access_token.as_deref(), cred.user_id.as_deref()) else { return Err(AccError::Auth("no epic token".into())) };
    let bearer = format!("bearer {token}");
    let r = http.get(&format!("{EPIC_FRIENDS}/{}/summary", urlencode(me)), &[("Authorization", &bearer)])?;
    if r.status != 200 {
        return Err(status_error("epic", r.status));
    }
    let list = parse_epic_summary(&r.body)?;
    let mut names = BTreeMap::new();
    for chunk in list.chunks(100) {
        let q = chunk.iter().map(|(id, _)| format!("accountId={}", urlencode(id))).collect::<Vec<_>>().join("&");
        let r = http.get(&format!("{EPIC_ACCOUNTS}?{q}"), &[("Authorization", &bearer)])?;
        if r.status != 200 {
            return Err(status_error("epic", r.status));
        }
        names.extend(parse_epic_accounts(&r.body)?);
    }
    Ok(list
        .into_iter()
        .map(|(id, alias)| {
            let name = names.get(&id).cloned().or(alias.clone()).unwrap_or_else(|| "Epic".to_string());
            let nick = alias.filter(|a| *a != name);
            Friend { platform: "epic".into(), id, name, nick, ..Friend::default() }
        })
        .collect())
}

// ---- EA (beta)

/// GraphQL document for the signed-in player's friends on the juno gateway (the one the owned-games call already uses).
/// UNVERIFIED against a real account (nobody signs in during development): the parser below is deliberately tolerant and any
/// surprise is a quiet "error" state, never a message on screen. Everything that can break is in these constants.
const EA_FRIENDS_QUERY: &str = "{me{friends{items{player{pd psd displayName avatar{medium{path}}}presence{status game{name}}}}}}";

fn ea_text<'a>(v: &'a serde_json::Value, paths: &[&str]) -> Option<&'a str> {
    paths.iter().find_map(|p| v.pointer(p).and_then(|x| x.as_str())).map(str::trim).filter(|s| !s.is_empty())
}

/// Juno answer -> friends. Tolerant of the exact nesting (`friends.items[]` or a plain list, each item with or without a `player`).
pub fn parse_ea_friends(json: &str) -> Result<Vec<Friend>> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| AccError::Parse("ea friends: not json".into()))?;
    let list = ["/data/me/friends/items", "/data/me/friends", "/data/me/player/friends/items", "/data/me/player/friends"]
        .iter()
        .find_map(|p| v.pointer(p).and_then(|l| l.as_array()))
        .ok_or_else(|| AccError::Parse("ea friends: no list".into()))?;
    Ok(list
        .iter()
        .filter_map(|it| {
            let id = ea_text(it, &["/player/pd", "/player/psd", "/player/id", "/pd", "/psd", "/id"])?;
            if id.len() > 40 || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
                return None;
            }
            let name = clean_name(ea_text(it, &["/player/displayName", "/player/nickname", "/displayName", "/nickname", "/name"]).unwrap_or(""));
            let status = ea_text(it, &["/presence/status", "/presence/onlineStatus", "/status"]).map(|s| s.to_ascii_uppercase());
            let state = match status.as_deref() {
                Some("ONLINE" | "IN_GAME" | "INGAME" | "PLAYING") => Presence::Online,
                Some("AWAY" | "IDLE" | "BUSY") => Presence::Away,
                Some("OFFLINE" | "INVISIBLE") => Presence::Offline,
                _ => Presence::Unknown,
            };
            let title = ea_text(it, &["/presence/game/name", "/presence/gameTitle", "/game/name"]).map(clean_name).filter(|t| !t.is_empty());
            let game = title.filter(|_| state != Presence::Offline).map(|title| FriendGame { title, appid: None });
            let state = if game.is_some() && state == Presence::Unknown { Presence::Online } else { state };
            Some(Friend {
                platform: "ea".into(),
                id: id.to_string(),
                name: if name.is_empty() { "EA".into() } else { name },
                avatar: clean_avatar(ea_text(it, &["/player/avatar/medium/path", "/player/avatar/large/path", "/avatar/medium/path", "/avatar"])),
                state,
                game,
                ..Friend::default()
            })
        })
        .collect())
}

/// Friends over the EA sign-in Hex already holds (the Bearer token of the owned-games call). Beta: the caller keeps it quiet on failure.
pub fn fetch_ea(http: &dyn Http, cred: &Credential) -> Result<Vec<Friend>> {
    let bearer = crate::ea::bearer(cred)?;
    let url = format!("{}?query={}", crate::ea::GATEWAY, urlencode(EA_FRIENDS_QUERY));
    let r = http.get(&url, &[("Authorization", &bearer), ("Accept", "application/json")])?;
    match r.status {
        200 => {}
        401 | 403 => return Err(AccError::NeedsSession),
        400 | 404 => return Err(AccError::Parse(format!("{}: http {}", crate::ea::CHANGED_MESSAGE, r.status))),
        s => return Err(status_error("ea", s)),
    }
    parse_ea_friends(&r.body)
}

// ---- merging

/// One person: the same human seen on one or several platforms.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    /// Key of the first account (`steam:7656...`): stable while the person has the same main account.
    pub key: String,
    pub name: String,
    pub avatar: Option<String>,
    pub state: Presence,
    pub game: Option<FriendGame>,
    /// Platform the shown game was seen on.
    pub game_platform: Option<String>,
    /// The latest time on any account; nothing while they are online.
    #[serde(default)]
    pub last_seen: Option<i64>,
    pub accounts: Vec<PersonAccount>,
    /// Account key of the friend whose session can be joined right now.
    #[serde(default)]
    pub join: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonAccount {
    pub platform: String,
    pub id: String,
    pub name: String,
    pub can_chat: bool,
    pub can_profile: bool,
    /// No link to the chat, but the platform's client is on this PC and has one inside. Filled in by the app.
    #[serde(default)]
    pub can_client: bool,
}

fn norm(name: &str) -> String {
    name.to_lowercase().replace('ё', "е").split_whitespace().collect::<Vec<_>>().join(" ")
}

fn prio(platform: &str) -> usize {
    PLATFORMS.iter().position(|p| *p == platform).unwrap_or(PLATFORMS.len())
}

/// The names a friend can be recognised by on another platform; what the user calls them says more than the name of the account.
fn names(f: &Friend) -> impl Iterator<Item = String> + '_ {
    f.nick.iter().chain([&f.name]).map(|n| norm(n))
}

/// One list from all platforms. People are joined by a manual link (`links`: groups of account keys) or by the same name (the account's, or
/// the one the user gave it) on different platforms. An account in `apart` is never joined by name (the user said "это разные люди").
pub fn merge(friends: &[Friend], links: &[Vec<String>], apart: &[String]) -> Vec<Person> {
    let by_key: BTreeMap<String, &Friend> = friends.iter().map(|f| (f.key(), f)).collect();
    let mut groups: Vec<Vec<&Friend>> = Vec::new();
    let mut placed: BTreeMap<String, usize> = BTreeMap::new();
    // manual links first
    for link in links {
        let members: Vec<&Friend> = link.iter().filter_map(|k| by_key.get(k).copied()).filter(|f| !placed.contains_key(&f.key())).collect();
        if members.len() > 1 {
            let gi = groups.len();
            for f in &members {
                placed.insert(f.key(), gi);
            }
            groups.push(members);
        }
    }
    // then by name, never two accounts of one platform in an automatic group
    let mut by_name: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (gi, g) in groups.iter().enumerate() {
        for f in g {
            names(f).for_each(|n| by_name.entry(n).or_default().push(gi));
        }
    }
    let mut order: Vec<&Friend> = friends.iter().filter(|f| !placed.contains_key(&f.key())).collect();
    order.sort_by_key(|f| (prio(&f.platform), f.id.clone()));
    for f in order {
        let open = |gi: &usize| groups[*gi].iter().all(|m| m.platform != f.platform && !apart.contains(&m.key()));
        let target =
            if apart.contains(&f.key()) { None } else { names(f).filter(|n| n.chars().count() >= 2).find_map(|n| by_name.get(&n)?.iter().copied().find(open)) };
        let gi = target.unwrap_or_else(|| {
            groups.push(Vec::new());
            groups.len() - 1
        });
        groups[gi].push(f);
        placed.insert(f.key(), gi);
        names(f).for_each(|n| by_name.entry(n).or_default().push(gi));
    }
    let mut people: Vec<Person> = groups.into_iter().filter(|g| !g.is_empty()).map(person_of).collect();
    people.sort_by(|a, b| {
        let tier = |p: &Person| {
            if p.game.is_some() {
                0
            } else if p.state.is_up() {
                1
            } else {
                2
            }
        };
        tier(a)
            .cmp(&tier(b))
            .then_with(|| if let (Some(ga), Some(gb)) = (&a.game, &b.game) { norm(&ga.title).cmp(&norm(&gb.title)) } else { std::cmp::Ordering::Equal })
            .then_with(|| b.last_seen.cmp(&a.last_seen)) // only people who are not online have one
            .then_with(|| norm(&a.name).cmp(&norm(&b.name)))
    });
    people
}

fn person_of(mut g: Vec<&Friend>) -> Person {
    g.sort_by_key(|f| (prio(&f.platform), f.id.clone()));
    let first = g[0];
    let state = g.iter().map(|f| f.state).max_by_key(|s| s.rank()).unwrap_or_default();
    let shown = g.iter().find(|f| f.game.is_some() && f.state != Presence::Offline);
    Person {
        key: first.key(),
        name: first.nick.as_ref().unwrap_or(&first.name).clone(),
        avatar: g.iter().find_map(|f| f.avatar.clone()),
        state,
        game: shown.and_then(|f| f.game.clone()),
        game_platform: shown.map(|f| f.platform.clone()),
        last_seen: g.iter().filter_map(|f| f.last_seen).max().filter(|_| !state.is_up() && shown.is_none()),
        join: g.iter().find(|f| f.join_link().is_some()).map(|f| f.key()),
        accounts: g
            .iter()
            .map(|f| PersonAccount {
                platform: f.platform.clone(),
                id: f.id.clone(),
                name: f.name.clone(),
                can_chat: can_link(&f.platform, "chat"),
                can_profile: can_link(&f.platform, "profile"),
                can_client: false,
            })
            .collect(),
    }
}

/// `new` (account keys of two people that are the same human) joins the groups it touches into one.
pub fn add_link(links: &[Vec<String>], new: &[String]) -> Vec<Vec<String>> {
    let mut joined: Vec<String> = new.to_vec();
    let mut out: Vec<Vec<String>> = Vec::new();
    for g in links {
        if g.iter().any(|k| new.contains(k)) {
            joined.extend(g.iter().cloned());
        } else {
            out.push(g.clone());
        }
    }
    joined.sort();
    joined.dedup();
    if joined.len() > 1 {
        out.push(joined);
    }
    out
}

/// Removes these accounts from every manual link (groups left with one account disappear).
pub fn remove_from_links(links: &[Vec<String>], keys: &[String]) -> Vec<Vec<String>> {
    links.iter().map(|g| g.iter().filter(|k| !keys.contains(k)).cloned().collect::<Vec<_>>()).filter(|g| g.len() > 1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::mock::MockHttp;

    const FRIEND_LIST: &str = include_str!("../tests/fixtures/steam_friend_list.json");
    const SUMMARIES: &str = include_str!("../tests/fixtures/steam_player_summaries.json");
    const EPIC_SUMMARY: &str = include_str!("../tests/fixtures/epic_friends_summary.json");
    const EPIC_ACCOUNTS_JSON: &str = include_str!("../tests/fixtures/epic_friends_accounts.json");
    const LOCALCONFIG: &str = include_str!("../tests/fixtures/steam_localconfig.vdf");

    fn cred(exp: i64) -> Credential {
        Credential { access_token: Some("TOKEN-SECRET".into()), user_id: Some("76561198000000001".into()), expires_at: Some(exp), ..Default::default() }
    }

    fn f(platform: &str, id: &str, name: &str, state: Presence, game: Option<&str>) -> Friend {
        Friend {
            platform: platform.into(),
            id: id.into(),
            name: name.into(),
            avatar: None,
            state,
            game: game.map(|t| FriendGame { title: t.into(), appid: None }),
            ..Friend::default()
        }
    }

    #[test]
    fn steam_ids_and_summaries() {
        assert_eq!(parse_steam_friend_ids(FRIEND_LIST).unwrap().len(), 4);
        let p = parse_steam_summaries(SUMMARIES).unwrap();
        assert_eq!(p.len(), 4);
        let anna = p.iter().find(|x| x.name == "Anna").unwrap();
        assert_eq!(anna.state, Presence::Online);
        assert_eq!(anna.game, Some(FriendGame { title: "Dota 2".into(), appid: Some(570) }));
        assert_eq!(p.iter().find(|x| x.name == "Boris").unwrap().state, Presence::Away);
        assert_eq!(p.iter().find(|x| x.name == "Clara").unwrap().state, Presence::Offline);
        assert!(p.iter().find(|x| x.name == "Clara").unwrap().game.is_none());
        // a hostile picture address is dropped, a plain http one is upgraded
        assert!(p.iter().find(|x| x.id == "76561198000000004").unwrap().avatar.is_none());
        assert!(parse_steam_summaries("<html>").is_err());
        assert!(parse_steam_friend_ids(r#"{"x":1}"#).is_err());
    }

    #[test]
    fn last_seen_is_read_and_orders_only_those_who_are_not_there() {
        let read = |x: &str| {
            let j = format!(r#"{{"response":{{"players":[{{"steamid":"76561198000000002","personaname":"Anna","personastate":0{x}}}]}}}}"#);
            parse_steam_summaries(&j).unwrap().remove(0).last_seen
        };
        assert_eq!(read(r#","lastlogoff":1700000000"#), Some(1_700_000_000));
        for none in
            ["", r#","lastlogoff":0"#, r#","lastlogoff":-5"#, r#","lastlogoff":"x""#, r#","lastlogoff":99999999999"#, r#","lastlogoff":18446744073709551615"#]
        {
            assert_eq!(read(none), None, "{none}");
        }
        let at = |mut x: Friend, t: i64| {
            x.last_seen = Some(t);
            x
        };
        let all = [
            f("steam", "1", "Adam", Presence::Offline, None),
            at(f("steam", "2", "Boris", Presence::Offline, None), 100),
            at(f("steam", "3", "Clara", Presence::Offline, None), 300),
            at(f("steam", "4", "Yuri", Presence::Online, None), 5),
            at(f("steam", "5", "Xenia", Presence::Online, None), 900),
            at(f("xbox", "x", "Boris", Presence::Offline, None), 400),
        ];
        let p = merge(&all, &[], &[]);
        assert_eq!(p.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Xenia", "Yuri", "Boris", "Clara", "Adam"]);
        assert_eq!(p.iter().map(|p| p.last_seen).collect::<Vec<_>>(), [None, None, Some(400), Some(300), None], "the latest of two accounts");
    }

    #[test]
    fn a_joinable_lobby_becomes_a_link_and_never_leaves_the_backend() {
        let one = |extra: &str| {
            let j = format!(r#"{{"response":{{"players":[{{"steamid":"76561198000000002","personaname":"Anna","personastate":1{extra}}}]}}}}"#);
            parse_steam_summaries(&j).unwrap().remove(0)
        };
        let a = one(r#","gameid":"548430","gameextrainfo":"Deep Rock Galactic","lobbysteamid":"109775241005993000""#);
        assert_eq!(a.join_link().as_deref(), Some("steam://joinlobby/548430/109775241005993000/76561198000000002"));
        assert!(!serde_json::to_string(&a).unwrap().contains("109775241005993000"));
        let p = merge(std::slice::from_ref(&a), &[], &[]).remove(0);
        assert_eq!(p.join.as_deref(), Some("steam:76561198000000002"));
        let without = one(r#","gameid":"570","gameextrainfo":"Dota 2""#);
        let elsewhere = f("xbox", "x", "Boris", Presence::Online, Some("Halo Infinite"));
        assert_eq!(lobby_stats(&[a.clone(), without, one(""), elsewhere]), (2, 1));
        assert!(!serde_json::to_string(&p).unwrap().contains("109775241005993000"));
        for bad in [
            r#","gameid":"548430","gameextrainfo":"X""#,
            r#","lobbysteamid":"109775241005993000""#,
            r#","gameid":"548430","lobbysteamid":"0""#,
            r#","gameid":"548430","lobbysteamid":"1/../run""#,
            r#","gameid":"0","gameextrainfo":"A mod","lobbysteamid":"5""#,
        ] {
            assert_eq!(one(bad).join_link(), None, "{bad}");
        }
        assert_eq!(lobby_link(1, 2, "3/x"), None);
    }

    #[test]
    fn games_of_a_friend_visible_and_private() {
        assert_eq!(parse_steam_games(r#"{"response":{"game_count":2,"games":[{"appid":570},{"appid":730}]}}"#).unwrap(), Some(vec![570, 730]));
        assert_eq!(parse_steam_games(r#"{"response":{}}"#).unwrap(), None);
        assert!(parse_steam_games("<html>").is_err());
        let http = MockHttp::default();
        http.on("https://api.steampowered.com/IPlayerService/GetOwnedGames/", 401, "");
        assert!(matches!(fetch_steam_games(&http, "key", "K", "76561198000000002"), Err(AccError::NeedsSession)));
        assert_eq!(fetch_steam_games(&http, "key", "K", "x&key=1").unwrap(), None);
        assert_eq!(http.full_urls.lock().unwrap().len(), 1, "an odd id asks nothing");
    }

    #[test]
    fn steam_fetch_uses_the_token_for_api_host_only_and_batches() {
        let http = MockHttp::default();
        http.on("https://api.steampowered.com/ISteamUser/GetFriendList/", 200, FRIEND_LIST).on(
            "https://api.steampowered.com/ISteamUser/GetPlayerSummaries/",
            200,
            SUMMARIES,
        );
        let list = fetch_steam(&http, &cred(4_000_000_000)).unwrap();
        assert_eq!(list.len(), 4);
        assert!(http.log.lock().unwrap().iter().all(|u| u.starts_with("https://api.steampowered.com/")));
        // 150 friends = two batches of at most 100
        let ids: Vec<String> = (0..150).map(|i| format!(r#"{{"steamid":"{}"}}"#, 76561198000001000u64 + i)).collect();
        let http2 = MockHttp::default();
        http2.on("https://api.steampowered.com/ISteamUser/GetFriendList/", 200, &format!(r#"{{"friendslist":{{"friends":[{}]}}}}"#, ids.join(",")));
        http2.on("https://api.steampowered.com/ISteamUser/GetPlayerSummaries/", 200, r#"{"response":{"players":[]}}"#);
        fetch_steam(&http2, &cred(4_000_000_000)).unwrap();
        let urls = http2.full_urls.lock().unwrap();
        assert_eq!(urls.len(), 3);
        assert_eq!(urls[1].split("steamids=").nth(1).unwrap().split(',').count(), 100);
        assert_eq!(urls[2].split("steamids=").nth(1).unwrap().split(',').count(), 50);
    }

    #[test]
    fn steam_key_route_sends_key_not_token() {
        let http = MockHttp::default();
        http.on("https://api.steampowered.com/ISteamUser/GetFriendList/", 200, FRIEND_LIST).on(
            "https://api.steampowered.com/ISteamUser/GetPlayerSummaries/",
            200,
            SUMMARIES,
        );
        assert_eq!(fetch_steam_key(&http, "0123456789abcdef0123456789abcdef", "76561198000000001").unwrap().len(), 4);
        assert!(http.full_urls.lock().unwrap().iter().all(|u| u.contains("key=0123456789abcdef0123456789abcdef") && !u.contains("access_token")));
        let private = MockHttp::default();
        private.on("https://api.steampowered.com/", 401, "");
        assert!(fetch_steam_key(&private, "0123456789abcdef0123456789abcdef", "76561198000000001").is_err(), "a hidden list is a plain failure");
    }

    #[test]
    fn ea_friends_parse_tolerantly_and_fail_quietly() {
        let json = r#"{"data":{"me":{"friends":{"items":[
            {"player":{"pd":"1000123","displayName":"Vik_Storm","avatar":{"medium":{"path":"https://images.ea.example/a.png"}}},"presence":{"status":"ONLINE","game":{"name":"Apex Legends"}}},
            {"player":{"pd":"1000124","displayName":"mara"},"presence":{"status":"OFFLINE"}},
            {"player":{"displayName":"no id"}}]}}}}"#;
        let l = parse_ea_friends(json).unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!((l[0].platform.as_str(), l[0].name.as_str(), l[0].state), ("ea", "Vik_Storm", Presence::Online));
        assert_eq!(l[0].game.as_ref().unwrap().title, "Apex Legends");
        assert!(l[0].avatar.is_some() && l[1].avatar.is_none() && l[1].state == Presence::Offline && l[1].game.is_none());
        assert!(parse_ea_friends("{}").is_err() && parse_ea_friends("<html>").is_err());
        let http = MockHttp::default();
        http.on(crate::ea::GATEWAY, 200, json);
        let ok = Credential { access_token: Some("T".into()), expires_at: Some(4_000_000_000), ..Default::default() };
        assert_eq!(fetch_ea(&http, &ok).unwrap().len(), 2);
        let bad = MockHttp::default();
        bad.on(crate::ea::GATEWAY, 400, "");
        assert!(matches!(fetch_ea(&bad, &ok), Err(AccError::Parse(_))));
        let gone = MockHttp::default();
        gone.on(crate::ea::GATEWAY, 401, "");
        assert!(matches!(fetch_ea(&gone, &ok), Err(AccError::NeedsSession)));
    }

    #[test]
    fn steam_errors_are_quiet_codes() {
        let http = MockHttp::default();
        http.on("https://api.steampowered.com/", 401, "");
        assert!(matches!(fetch_steam(&http, &cred(4_000_000_000)), Err(AccError::NeedsSession)));
        let h2 = MockHttp::default();
        h2.on("https://api.steampowered.com/", 429, "");
        assert!(matches!(fetch_steam(&h2, &cred(4_000_000_000)), Err(AccError::RateLimited)));
        let h3 = MockHttp::default();
        assert!(matches!(fetch_steam(&h3, &cred(1_000)), Err(AccError::NeedsSession)));
        assert!(h3.log.lock().unwrap().is_empty(), "an expired token is never sent");
    }

    #[test]
    fn steam_hiccups_are_retried_and_4xx_is_not_no_connection() {
        let h = MockHttp::default();
        h.on("https://api.steampowered.com/", 502, "");
        assert!(matches!(fetch_steam(&h, &cred(4_000_000_000)), Err(AccError::Network(_))));
        assert_eq!(h.log.lock().unwrap().len(), 3, "a 5xx is tried three times in all");
        let h2 = MockHttp::default();
        h2.on("https://api.steampowered.com/", 400, "");
        assert!(matches!(fetch_steam(&h2, &cred(4_000_000_000)), Err(AccError::Parse(_))), "a 400 is a failure, not a dropped line");
        assert_eq!(h2.log.lock().unwrap().len(), 1, "a 4xx is never retried");
    }

    #[test]
    fn local_fallback_reads_names_and_avatars() {
        let list = parse_local_steam_friends(LOCALCONFIG);
        assert_eq!(list.len(), 2, "PersonaName and other non-numeric keys are not friends");
        assert_eq!(list[0].id, "76561198000000001");
        assert_eq!(list[0].name, "Рыцарь");
        assert!(list[0].avatar.as_deref().unwrap().starts_with("https://avatars.steamstatic.com/"));
        assert!(list[1].avatar.is_none());
        assert!(list.iter().all(|x| x.state == Presence::Unknown));
        let p = steam_localconfig_path(std::path::Path::new("C:/Steam"), "76561198000000001").unwrap();
        assert!(p.ends_with("userdata/39734273/config/localconfig.vdf"), "{p:?}");
        assert!(steam_localconfig_path(std::path::Path::new("C:/Steam"), "1").is_none());
    }

    #[test]
    fn epic_list_has_names_and_no_fake_status() {
        let http = MockHttp::default();
        http.on(&format!("{EPIC_FRIENDS}/acct1/summary"), 200, EPIC_SUMMARY).on(EPIC_ACCOUNTS, 200, EPIC_ACCOUNTS_JSON);
        let c = Credential { access_token: Some("TOKEN-SECRET".into()), user_id: Some("acct1".into()), ..Default::default() };
        let list = fetch_epic(&http, &c).unwrap();
        assert_eq!(list.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), vec!["Anna", "Ded Moroz", "Epic"]);
        assert!(list.iter().all(|x| x.state == Presence::Unknown && x.game.is_none()));
        assert!(http.log.lock().unwrap().iter().all(|u| u.starts_with("https://friends-public-service-prod.ol.epicgames.com/")
            || u.starts_with("https://account-public-service-prod03.ol.epicgames.com/")));
        let h2 = MockHttp::default();
        h2.on(EPIC_FRIENDS, 401, "");
        assert!(matches!(fetch_epic(&h2, &c), Err(AccError::Auth(_))));
    }

    #[test]
    fn an_alias_is_shown_and_recognised_and_never_becomes_an_address() {
        let http = MockHttp::default();
        http.on(&format!("{EPIC_FRIENDS}/acct1/summary"), 200, EPIC_SUMMARY).on(EPIC_ACCOUNTS, 200, EPIC_ACCOUNTS_JSON);
        let c = Credential { access_token: Some("TOKEN-SECRET".into()), user_id: Some("acct1".into()), ..Default::default() };
        let epic = fetch_epic(&http, &c).unwrap();
        assert_eq!(epic.iter().map(|x| x.nick.as_deref()).collect::<Vec<_>>(), [None, Some("Дед"), None]);
        let p = merge(&epic, &[], &[]);
        let ded = p.iter().find(|p| p.name == "Дед").unwrap();
        assert_eq!(ded.accounts[0].name, "Ded Moroz");
        assert_eq!(link_for("epic", &ded.accounts[0].id, &epic[1].name, "profile").as_deref(), Some("https://www.epicgames.com/id/Ded%20Moroz"));

        let called = |mut x: Friend, n: &str| {
            x.nick = Some(n.into());
            x
        };
        let steam = f("steam", "1", "Anna", Presence::Online, None);
        let all = [steam.clone(), called(f("epic", "e1", "xX_a_Xx", Presence::Unknown, None), "anna")];
        let p = merge(&all, &[], &[]);
        assert_eq!((p.len(), p[0].name.as_str(), p[0].accounts[1].name.as_str()), (1, "Anna", "xX_a_Xx"));
        assert_eq!(merge(&all, &[], &["epic:e1".into()]).len(), 2, "the user said that these are two people");
        assert_eq!(merge(&all, &[], &["steam:1".into()]).len(), 2);
        // the account's own name still counts, a single letter does not, and two accounts of one platform stay two people
        assert_eq!(merge(&[steam.clone(), called(f("epic", "e1", "Anna", Presence::Unknown, None), "Sister")], &[], &[]).len(), 1);
        assert_eq!(merge(&[f("steam", "1", "A", Presence::Online, None), called(f("epic", "e1", "Zed", Presence::Unknown, None), "A")], &[], &[]).len(), 2);
        assert_eq!(
            merge(&[f("epic", "e1", "Anna", Presence::Unknown, None), called(f("epic", "e2", "Zed", Presence::Unknown, None), "Anna")], &[], &[]).len(),
            2
        );
        // two people fit: the name the user gave decides
        let two = [
            f("steam", "1", "Alex", Presence::Online, None),
            f("steam", "2", "Maria", Presence::Online, None),
            called(f("epic", "e1", "Alex", Presence::Unknown, None), "Maria"),
        ];
        assert_eq!(merge(&two, &[], &[]).iter().map(|p| (p.name.as_str(), p.accounts.len())).collect::<Vec<_>>(), [("Alex", 1), ("Maria", 2)]);
        // by hand first: the Epic account belongs to Boris, whatever it is called
        let hand = [steam, f("steam", "2", "Boris", Presence::Online, None), all[1].clone()];
        let p = merge(&hand, &[vec!["steam:2".into(), "epic:e1".into()]], &[]);
        assert_eq!(p.iter().map(|p| p.accounts.len()).collect::<Vec<_>>(), [1, 2]);
    }

    #[test]
    fn same_name_on_two_platforms_is_one_person() {
        let all = vec![
            f("steam", "1", "Anna", Presence::Offline, None),
            f("epic", "e1", "anna ", Presence::Unknown, None),
            f("xbox", "x1", "Anna", Presence::Online, Some("Halo Infinite")),
            f("steam", "2", "Boris", Presence::Online, Some("Dota 2")),
            f("steam", "3", "Boris", Presence::Offline, None),
        ];
        let p = merge(&all, &[], &[]);
        assert_eq!(p.len(), 3, "two Boris of one platform stay two people, the three Annas are one");
        let anna = p.iter().find(|x| x.name == "Anna").unwrap();
        assert_eq!(anna.accounts.len(), 3);
        assert_eq!(anna.state, Presence::Online);
        assert_eq!(anna.game.as_ref().unwrap().title, "Halo Infinite");
        assert_eq!(anna.game_platform.as_deref(), Some("xbox"));
        // in-game first, then online, then offline; names inside a group alphabetically
        assert_eq!(p[0].game.as_ref().unwrap().title, "Dota 2");
    }

    #[test]
    fn manual_links_and_apart() {
        let all = vec![
            f("steam", "1", "Rytsar", Presence::Online, None),
            f("xbox", "x1", "KnightX", Presence::Offline, None),
            f("epic", "e1", "Rytsar", Presence::Unknown, None),
        ];
        let links = add_link(&[], &["steam:1".to_string(), "xbox:x1".to_string()]);
        let p = merge(&all, &links, &[]);
        assert_eq!(p.len(), 1, "linked by hand, and the Epic Rytsar joins them by name");
        assert_eq!(p[0].accounts.len(), 3);
        // the user says the Epic one is somebody else
        let p2 = merge(&all, &links, &["epic:e1".to_string()]);
        assert_eq!(p2.len(), 2);
        // links join and split
        let l2 = add_link(&links, &["xbox:x1".to_string(), "epic:e1".to_string()]);
        assert_eq!(l2.len(), 1);
        assert_eq!(l2[0].len(), 3);
        assert!(remove_from_links(&l2, &["epic:e1".to_string()]).iter().all(|g| g.len() == 2));
        assert!(remove_from_links(&links, &["xbox:x1".to_string()]).is_empty());
        // a link to somebody who is no longer a friend does not break anything
        assert_eq!(merge(&all, &[vec!["steam:1".into(), "steam:gone".into()]], &[]).len(), 2);
    }

    #[test]
    fn links_open_only_the_platforms_own_client_or_site() {
        assert_eq!(link_for("steam", "76561198000000001", "x", "chat").as_deref(), Some("steam://friends/message/76561198000000001"));
        assert_eq!(link_for("steam", "76561198000000001", "x", "profile").as_deref(), Some("steam://url/SteamIDPage/76561198000000001"));
        assert!(link_for("steam", "1&evil", "x", "chat").is_none());
        assert_eq!(link_for("xbox", "1", "Major Nelson", "profile").as_deref(), Some("https://www.xbox.com/play/user/Major%20Nelson"));
        assert!(link_for("xbox", "1", "x", "chat").is_none());
        assert!(link_for("epic", "1", "x", "chat").is_none());
        assert!(can_link("steam", "chat") && !can_link("epic", "chat"));
    }
}
