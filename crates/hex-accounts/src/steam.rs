//! Steam. Sign-in on store.steampowered.com; the window's cookie `steamLoginSecure` = `<steamid64>%7C%7C<access token JWT>`.
//! Owned games: `IPlayerService/GetOwnedGames` with that token (names and playtime in one call, as Playnite does);
//! fallback `store.steampowered.com/dynamicstore/userdata/` with the cookie (appids only).
//! The real credential is the WebView profile folder; the stored token is a cache of it (a day or so).
use crate::error::{AccError, Result};
use crate::http::Http;
use crate::util::{jwt_exp, percent_decode, urlencode, Owned};
use crate::vault::Credential;
use hex_core::{ScannedGame, Source};
use std::collections::BTreeMap;
use std::time::Duration;

pub const COOKIE_NAME: &str = "steamLoginSecure";

/// `steamLoginSecure` cookie value -> credential (steamid + access token JWT).
pub fn credential_from_cookie(value: &str) -> Option<Credential> {
    let v = percent_decode(value);
    let (id, jwt) = v.split_once("||")?;
    if id.len() < 15 || !id.bytes().all(|b| b.is_ascii_digit()) || jwt.split('.').count() != 3 {
        return None;
    }
    Some(Credential { access_token: Some(jwt.to_string()), expires_at: jwt_exp(jwt), user_id: Some(id.to_string()), ..Default::default() })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedApp {
    pub appid: u32,
    pub name: Option<String>,
    pub playtime_secs: u64,
    /// Unix seconds; none when Steam does not know.
    pub last_played: Option<i64>,
    /// Played through the Steam family without owning it.
    pub family: bool,
}

/// `rtime_last_played` holds 0 and 86400 for "unknown": a date counts from the days Steam opened, and not in the future.
fn play_date(t: i64) -> Option<i64> {
    const STEAM_OPENED: i64 = 1_063_000_000;
    (STEAM_OPENED..=crate::util::now_unix() + 86_400).contains(&t).then_some(t)
}

/// `IPlayerService/GetOwnedGames` answer.
pub fn parse_owned_games(json: &str) -> Result<Vec<OwnedApp>> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| AccError::Parse("steam owned games: not json".into()))?;
    let resp = v.get("response").ok_or_else(|| AccError::Parse("steam owned games: no response".into()))?;
    // a private/empty library answers `{"response":{}}`
    let games = resp.get("games").and_then(|g| g.as_array()).cloned().unwrap_or_default();
    Ok(games
        .iter()
        .filter_map(|g| {
            let appid = g.get("appid")?.as_u64()? as u32;
            Some(OwnedApp {
                appid,
                name: g.get("name").and_then(|n| n.as_str()).map(str::to_string).filter(|n| !n.trim().is_empty()),
                playtime_secs: g.get("playtime_forever").and_then(|p| p.as_u64()).unwrap_or(0) * 60,
                last_played: g.get("rtime_last_played").and_then(|t| t.as_i64()).and_then(play_date),
                family: g.get("family_shared").and_then(|f| f.as_bool()).unwrap_or(false),
            })
        })
        .collect())
}

/// `dynamicstore/userdata` answer: `rgOwnedApps`. Empty = signed out or nothing owned.
pub fn parse_userdata(json: &str) -> Result<Vec<u32>> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| AccError::Parse("steam userdata: not json".into()))?;
    Ok(v.get("rgOwnedApps").and_then(|a| a.as_array()).map(|a| a.iter().filter_map(|x| x.as_u64().map(|n| n as u32)).collect()).unwrap_or_default())
}

/// `appdetails` answer for one app -> its name.
pub fn parse_appdetails_name(json: &str, appid: u32) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let e = v.get(appid.to_string())?;
    if e.get("success")?.as_bool()? && e.pointer("/data/type")?.as_str()? == "game" {
        return e.pointer("/data/name")?.as_str().map(str::to_string);
    }
    None
}

/// Public profile XML (`steamcommunity.com/profiles/<id>/?xml=1`) -> persona name.
pub fn parse_profile_xml(xml: &str) -> Option<String> {
    let a = xml.find("<steamID>")? + "<steamID>".len();
    let rest = &xml[a..];
    let b = rest.find("</steamID>")?;
    let s = rest[..b].trim().trim_start_matches("<![CDATA[").trim_end_matches("]]>").trim();
    (!s.is_empty()).then(|| s.to_string())
}

/// `<Steam>\config\loginusers.vdf` -> steamid -> (persona or login name, is the most recent account).
pub fn parse_loginusers(text: &str) -> BTreeMap<String, (String, bool)> {
    let mut out = BTreeMap::new();
    let Ok(root) = hex_sources::vdf::parse_text(text) else { return out };
    let users = root.get("users").unwrap_or(&root);
    for (id, u) in users.children() {
        if let Some(name) = u.get_str("PersonaName").or_else(|| u.get_str("AccountName")) {
            out.insert(id.clone(), (name.to_string(), u.get_str("MostRecent") == Some("1")));
        }
    }
    out
}

/// Every sign-in and profile name the Steam client keeps on this PC.
pub fn local_names(steam_root: &std::path::Path) -> Vec<String> {
    let text = std::fs::read_to_string(steam_root.join("config").join("loginusers.vdf")).unwrap_or_default();
    let Ok(root) = hex_sources::vdf::parse_text(&text) else { return Vec::new() };
    let users = root.get("users").unwrap_or(&root);
    users.children().iter().flat_map(|(_, u)| [u.get_str("AccountName"), u.get_str("PersonaName")]).flatten().map(str::to_string).collect()
}

/// Name shown as "в клиенте Steam: <name>": the most recent local account (no sign-in involved).
pub fn local_persona(steam_root: &std::path::Path) -> Option<String> {
    let text = std::fs::read_to_string(steam_root.join("config").join("loginusers.vdf")).ok()?;
    let m = parse_loginusers(&text);
    m.values().find(|(_, recent)| *recent).or_else(|| m.values().next()).map(|(n, _)| n.clone())
}

/// Steamworks test app, redistributables and Wallpaper Engine (431960): never games.
pub fn is_tool_appid(id: u32) -> bool {
    matches!(id, 480 | 228980 | 250820 | 1493710 | 431960)
}

fn to_scanned(a: &OwnedApp, name: &str) -> ScannedGame {
    let mut g = ScannedGame::new(Source::Steam, a.appid.to_string(), name, false);
    g.playtime_secs = a.playtime_secs;
    g.last_played = a.last_played;
    g.family = a.family;
    g
}

pub struct Retry {
    pub attempts: u32,
    pub pause: Duration,
}

impl Default for Retry {
    fn default() -> Self {
        // Playnite: "Steam Web API likes to return 429 even if you don't make a request in several hours" -> 5 tries, 5 s
        Retry { attempts: 5, pause: Duration::from_secs(5) }
    }
}

/// Owned games of the signed-in account. `known_names` (appid -> title from the local scan) is used only by the userdata fallback.
pub fn fetch_owned(http: &dyn Http, cred: &Credential, known_names: &BTreeMap<u32, String>, retry: &Retry) -> Result<Owned> {
    let (Some(token), Some(id)) = (cred.access_token.as_deref(), cred.user_id.as_deref()) else { return Err(AccError::Auth("no steam token".into())) };
    if cred.expires_at.is_some_and(|e| e <= crate::util::now_unix() + 30) {
        return Err(AccError::NeedsSession);
    }
    // Steam leaves out apps it has not reviewed unless it is told not to: a bought game may be one of them
    let url = format!(
        "https://api.steampowered.com/IPlayerService/GetOwnedGames/v1/?format=json&access_token={}&steamid={}&include_appinfo=true&include_played_free_games=true&include_free_sub=false&include_family_licenses=true&skip_unvetted_apps=false&language=english",
        urlencode(token),
        urlencode(id)
    );
    let mut last = 0u16;
    for attempt in 0..retry.attempts.max(1) {
        if attempt > 0 {
            std::thread::sleep(retry.pause);
        }
        let r = http.get(&url, &[])?;
        last = r.status;
        match r.status {
            200 => {
                let apps = parse_owned_games(&r.body)?;
                // `{"response":{}}` (private profile, or Steam hiccup) is not proof of an empty library
                let games: Vec<ScannedGame> = apps
                    .iter()
                    .filter_map(|a| a.name.as_deref().filter(|n| !is_tool_appid(a.appid) && !hex_sources::is_non_game_name(n)).map(|n| to_scanned(a, n)))
                    .collect();
                return Ok(if apps.is_empty() { Owned::partial(games) } else { Owned::full(games) });
            }
            401 | 403 => return Err(AccError::NeedsSession),
            429 => continue,
            _ => break,
        }
    }
    // fallback: appids from the store session
    let cookie = format!("{COOKIE_NAME}={id}%7C%7C{token}");
    let r = http.get("https://store.steampowered.com/dynamicstore/userdata/", &[("Cookie", &cookie)])?;
    if r.status != 200 {
        return if last == 429 { Err(AccError::RateLimited) } else { Err(AccError::Network(format!("steam http {last}/{}", r.status))) };
    }
    let ids = parse_userdata(&r.body)?;
    let mut out = Vec::new();
    let mut lookups = 0;
    for appid in ids {
        let name = match known_names.get(&appid) {
            Some(n) => Some(n.clone()),
            None if lookups < 25 => {
                lookups += 1;
                http.get(&format!("https://store.steampowered.com/api/appdetails?appids={appid}&l=english"), &[])
                    .ok()
                    .filter(|r| r.status == 200)
                    .and_then(|r| parse_appdetails_name(&r.body, appid))
            }
            None => None,
        };
        if let Some(n) = name.filter(|n| !is_tool_appid(appid) && !hex_sources::is_non_game_name(n)) {
            out.push(to_scanned(&OwnedApp { appid, name: Some(n.clone()), playtime_secs: 0, last_played: None, family: false }, &n));
        }
    }
    // appids only, names from the local scan + a few lookups, no playtime: never a basis for removing games
    Ok(Owned::partial(out))
}

/// Display name of a signed-in account: the local client's persona for that steamid, else the public profile.
pub fn display_name(http: &dyn Http, steamid: &str, local: &BTreeMap<String, (String, bool)>) -> Option<String> {
    if let Some((n, _)) = local.get(steamid) {
        return Some(n.clone());
    }
    let r = http.get(&format!("https://steamcommunity.com/profiles/{}/?xml=1", urlencode(steamid)), &[]).ok()?;
    (r.status == 200).then(|| parse_profile_xml(&r.body)).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::mock::MockHttp;
    use base64::Engine;

    const OWNED: &str = include_str!("../tests/fixtures/steam_owned_games.json");
    const USERDATA: &str = include_str!("../tests/fixtures/steam_userdata.json");
    const LOGINUSERS: &str = include_str!("../tests/fixtures/steam_loginusers.vdf");

    fn jwt(exp: i64) -> String {
        let p = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(format!(r#"{{"exp":{exp},"sub":"76561198000000001"}}"#));
        format!("eyJhbGciOiJFZERTQSJ9.{p}.c2ln")
    }

    fn cred(exp: i64) -> Credential {
        credential_from_cookie(&format!("76561198000000001%7C%7C{}", jwt(exp))).unwrap()
    }

    #[test]
    fn cookie_to_credential() {
        let c = cred(4_000_000_000);
        assert_eq!(c.user_id.as_deref(), Some("76561198000000001"));
        assert_eq!(c.expires_at, Some(4_000_000_000));
        assert!(credential_from_cookie("garbage").is_none());
        assert!(credential_from_cookie("123%7C%7Cx.y.z").is_none());
    }

    #[test]
    fn owned_games_fixture() {
        let apps = parse_owned_games(OWNED).unwrap();
        assert_eq!(apps.len(), 5);
        assert_eq!(apps[0], OwnedApp { appid: 570, name: Some("Dota 2".into()), playtime_secs: 120 * 60, last_played: Some(1_733_000_000), family: false });
        assert!(apps[1..].iter().all(|a| a.last_played.is_none()), "no date, 0 and 86400 are unknown");
        assert!(apps.iter().any(|a| a.appid == 480 && a.name.as_deref() == Some("Spacewar")));
        assert_eq!(parse_owned_games(r#"{"response":{}}"#).unwrap(), vec![]);
        assert!(parse_owned_games("<html>").is_err());
    }

    #[test]
    fn userdata_fixture() {
        assert_eq!(parse_userdata(USERDATA).unwrap(), vec![570, 730, 1172470]);
        assert_eq!(parse_userdata(r#"{"rgOwnedApps":[],"rgWishlist":[]}"#).unwrap(), Vec::<u32>::new());
    }

    #[test]
    fn loginusers_and_profile() {
        let m = parse_loginusers(LOGINUSERS);
        assert_eq!(m.len(), 2);
        assert_eq!(m["76561198000000001"], ("Рыцарь".to_string(), true));
        assert!(!m["76561198000000002"].1);
        let d = std::env::temp_dir().join(format!("hex-steam-{}", std::process::id()));
        std::fs::create_dir_all(d.join("config")).unwrap();
        std::fs::write(d.join("config").join("loginusers.vdf"), LOGINUSERS).unwrap();
        assert_eq!(local_persona(&d).as_deref(), Some("Рыцарь"));
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(parse_profile_xml("<profile><steamID64>1</steamID64><steamID><![CDATA[Nick]]></steamID></profile>").as_deref(), Some("Nick"));
    }

    #[test]
    fn fetch_owned_filters_tools_and_sets_playtime() {
        let http = MockHttp::default();
        http.on("https://api.steampowered.com/IPlayerService/GetOwnedGames/v1/", 200, OWNED);
        let games = fetch_owned(&http, &cred(4_000_000_000), &BTreeMap::new(), &Retry { attempts: 2, pause: Duration::ZERO }).unwrap();
        let ids: Vec<_> = games.iter().map(|g| g.id()).collect();
        assert!(ids.contains(&"steam:570".to_string()) && ids.contains(&"steam:1172470".to_string()));
        assert!(!ids.contains(&"steam:480".to_string()), "Spacewar is a tool");
        assert!(games.iter().all(|g| !g.installed));
        assert_eq!(games.iter().find(|g| g.native_id == "570").unwrap().playtime_secs, 7200);
        assert_eq!(games.iter().find(|g| g.native_id == "570").unwrap().last_played, Some(1_733_000_000));
        assert!(games.complete);
        assert!(http.full_urls.lock().unwrap()[0].contains("&skip_unvetted_apps=false"));
        // the token travelled only to api.steampowered.com
        assert!(http.log.lock().unwrap().iter().all(|u| u.starts_with("https://api.steampowered.com/")));
    }

    #[test]
    fn a_game_of_the_steam_family_is_told_from_a_bought_one() {
        let http = MockHttp::default();
        let answer = r#"{"response":{"games":[{"appid":11,"name":"Bought"},{"appid":12,"name":"Lent","playtime_forever":7,"family_shared":true},{"appid":13,"name":"Too","family_shared":false}]}}"#;
        http.on("https://api.steampowered.com/", 200, answer);
        let games = fetch_owned(&http, &cred(4_000_000_000), &BTreeMap::new(), &Retry { attempts: 1, pause: Duration::ZERO }).unwrap();
        assert_eq!(games.iter().map(|g| (g.title.as_str(), g.family)).collect::<Vec<_>>(), [("Bought", false), ("Lent", true), ("Too", false)]);
        assert!(http.full_urls.lock().unwrap()[0].contains("&include_family_licenses=true"));
    }

    #[test]
    fn retries_429_then_succeeds() {
        let http = MockHttp::default();
        http.on("https://api.steampowered.com/", 429, "").on("https://api.steampowered.com/", 429, "").on("https://api.steampowered.com/", 200, OWNED);
        let games = fetch_owned(&http, &cred(4_000_000_000), &BTreeMap::new(), &Retry { attempts: 5, pause: Duration::ZERO }).unwrap();
        assert_eq!(games.len(), 4);
        assert_eq!(http.log.lock().unwrap().len(), 3);
    }

    #[test]
    fn rejected_or_expired_token_needs_a_fresh_session() {
        let http = MockHttp::default();
        http.on("https://api.steampowered.com/", 401, "");
        let r = fetch_owned(&http, &cred(4_000_000_000), &BTreeMap::new(), &Retry::default());
        assert!(matches!(r, Err(AccError::NeedsSession)));
        // expired by its own exp claim: no request at all
        let http2 = MockHttp::default();
        assert!(matches!(fetch_owned(&http2, &cred(1_000), &BTreeMap::new(), &Retry::default()), Err(AccError::NeedsSession)));
        assert!(http2.log.lock().unwrap().is_empty());
    }

    #[test]
    fn userdata_fallback_uses_known_names_and_cookie() {
        let http = MockHttp::default();
        http.on("https://api.steampowered.com/", 500, "")
            .on("https://store.steampowered.com/dynamicstore/userdata/", 200, USERDATA)
            .on("https://store.steampowered.com/api/appdetails?appids=730", 200, include_str!("../tests/fixtures/steam_appdetails_730.json"))
            .on("https://store.steampowered.com/api/appdetails?appids=1172470", 200, r#"{"1172470":{"success":false}}"#);
        let mut known = BTreeMap::new();
        known.insert(570u32, "Dota 2".to_string());
        let games = fetch_owned(&http, &cred(4_000_000_000), &known, &Retry { attempts: 1, pause: Duration::ZERO }).unwrap();
        let titles: Vec<_> = games.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(titles, vec!["Dota 2", "Counter-Strike 2"]);
        assert!(!games.complete, "the userdata fallback is a degraded answer: the library must not shrink to it");
        let bodies = http.bodies.lock().unwrap();
        assert!(bodies.iter().any(|b| b.starts_with("Cookie=steamLoginSecure=76561198000000001%7C%7C")));
    }
}
