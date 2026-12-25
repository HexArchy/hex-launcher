//! Xbox / Microsoft sign-in for the friends panel only (Hex has no Xbox game library). Optional, off by default.
//!
//! Same public-client approach as Epic: the user signs in on login.live.com in a separate window, the redirect to
//! `oauth20_desktop.srf` carries an authorization code, the code becomes a Microsoft token, that becomes an Xbox Live user token and
//! an XSTS token, and `peoplehub.xboxlive.com` answers with friends, presence and the title they are playing.
//! Hex never sees the password. Everything that can break (client id, scope, response shapes) lives in this file.
//! NOT verified against a real account: the response shapes follow public descriptions (see docs/ACCOUNTS-RESEARCH.md, section 9);
//! the fixtures in the tests are hand-written.
use crate::error::{AccError, Result};
use crate::friends::{Friend, FriendGame, Presence};
use crate::http::Http;
use crate::util::{now_unix, urlencode};
use crate::vault::Credential;
use url::Url;

/// Key of the Xbox credential in the vault (it is not a library store).
pub const VAULT_KEY: &str = "xbox";
/// Microsoft's public "Xbox / Minecraft launcher" application id, as used by open-source launchers; not a Hex secret.
pub const CLIENT_ID: &str = "00000000402b5328";
pub const REDIRECT_URI: &str = "https://login.live.com/oauth20_desktop.srf";
pub const SCOPE: &str = "service::user.auth.xboxlive.com::MBI_SSL";
const TOKEN_URL: &str = "https://login.live.com/oauth20_token.srf";
const XBL_URL: &str = "https://user.auth.xboxlive.com/user/authenticate";
const XSTS_URL: &str = "https://xsts.auth.xboxlive.com/xsts/authorize";
const PEOPLE_URL: &str = "https://peoplehub.xboxlive.com/users/me/people/social/decoration/detail,presenceDetail";

/// Hosts Hex may call (exact, HTTPS only).
pub const API_HOSTS: &[&str] = &["login.live.com", "user.auth.xboxlive.com", "xsts.auth.xboxlive.com", "peoplehub.xboxlive.com"];

/// The same page without the choice of an account: a browser that is signed in passes through.
pub fn silent_url(state: &str) -> String {
    login_url(state).replace("&prompt=select_account", "")
}

pub fn login_url(state: &str) -> String {
    format!(
        "https://login.live.com/oauth20_authorize.srf?client_id={CLIENT_ID}&response_type=code&redirect_uri={}&scope={}&prompt=select_account&state={}",
        urlencode(REDIRECT_URI),
        urlencode(SCOPE),
        urlencode(state)
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Nav {
    Allow,
    /// Cancel the navigation, finish the sign-in with this code. Never log it.
    Code(String),
    Block,
}

fn suffix_ok(host: &str, suffixes: &[&str]) -> bool {
    suffixes.iter().any(|s| host == &s[1..] || host.ends_with(s))
}

/// What the sign-in window may do with a navigation: only Microsoft's own sign-in pages load; the redirect with the code is captured.
pub fn nav_decide(url: &str, state: &str) -> Nav {
    if url == "about:blank" {
        return Nav::Allow;
    }
    let Ok(u) = Url::parse(url) else { return Nav::Block };
    let host = u.host_str().unwrap_or("").to_ascii_lowercase();
    if u.scheme() != "https" {
        return Nav::Block;
    }
    if host == "login.live.com" && u.path() == "/oauth20_desktop.srf" {
        let pair = |k: &str| u.query_pairs().find(|(a, _)| a == k).map(|(_, v)| v.into_owned()).filter(|v| !v.is_empty());
        // `state` is echoed back: a different value is somebody else's code
        return match pair("code") {
            Some(c) if pair("state").as_deref() == Some(state) => Nav::Code(c),
            _ => Nav::Block,
        };
    }
    if suffix_ok(&host, &[".live.com", ".microsoft.com", ".microsoftonline.com", ".msauth.net", ".msftauth.net", ".xboxlive.com", ".xbox.com"]) {
        Nav::Allow
    } else {
        Nav::Block
    }
}

/// Microsoft token answer -> credential (access + refresh token, lifetime).
pub fn parse_ms_token(json: &str) -> Result<Credential> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| AccError::Parse("xbox token: not json".into()))?;
    if let Some(e) = v.get("error").and_then(|e| e.as_str()) {
        return Err(if e.contains("invalid_grant") || e.contains("invalid_request") || e.contains("expired") {
            AccError::Auth(e.to_string())
        } else {
            AccError::Parse(format!("xbox token error {e}"))
        });
    }
    let access = v.get("access_token").and_then(|a| a.as_str()).ok_or_else(|| AccError::Parse("xbox token: no access_token".into()))?;
    Ok(Credential {
        access_token: Some(access.to_string()),
        refresh_token: v.get("refresh_token").and_then(|a| a.as_str()).map(str::to_string),
        expires_at: v.get("expires_in").and_then(|n| n.as_i64()).map(|n| now_unix() + n),
        ..Default::default()
    })
}

fn token_answer(status: u16, body: &str) -> Result<Credential> {
    match status {
        200 => parse_ms_token(body),
        400 | 401 | 403 => match parse_ms_token(body) {
            Err(e @ AccError::Auth(_)) => Err(e),
            _ => Err(AccError::Auth(format!("xbox http {status}"))),
        },
        429 => Err(AccError::RateLimited),
        s => Err(AccError::Network(format!("xbox http {s}"))),
    }
}

pub fn exchange_code(http: &dyn Http, code: &str) -> Result<Credential> {
    let r = http.post_form(
        TOKEN_URL,
        &[],
        &[("client_id", CLIENT_ID), ("code", code), ("grant_type", "authorization_code"), ("redirect_uri", REDIRECT_URI), ("scope", SCOPE)],
    )?;
    token_answer(r.status, &r.body)
}

pub fn refresh(http: &dyn Http, cred: &Credential) -> Result<Credential> {
    let Some(rt) = cred.refresh_token.as_deref() else { return Err(AccError::Auth("no xbox refresh token".into())) };
    let r = http.post_form(
        TOKEN_URL,
        &[],
        &[("client_id", CLIENT_ID), ("refresh_token", rt), ("grant_type", "refresh_token"), ("redirect_uri", REDIRECT_URI), ("scope", SCOPE)],
    )?;
    let mut c = token_answer(r.status, &r.body)?;
    c.refresh_token = c.refresh_token.or_else(|| cred.refresh_token.clone());
    c.user_id = cred.user_id.clone();
    c.display_name = cred.display_name.clone();
    Ok(c)
}

/// XSTS token (about 16 hours): what peoplehub wants. Kept in memory only.
#[derive(Clone, PartialEq, Eq)]
pub struct Xsts {
    pub token: String,
    pub uhs: String,
    pub xuid: Option<String>,
    pub gamertag: Option<String>,
    pub expires_at: i64,
}

impl std::fmt::Debug for Xsts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Xsts").field("token", &"<redacted>").field("expires_at", &self.expires_at).finish()
    }
}

impl Xsts {
    pub fn header(&self) -> String {
        format!("XBL3.0 x={};{}", self.uhs, self.token)
    }
    pub fn valid(&self) -> bool {
        self.expires_at > now_unix() + 300
    }
}

fn xui(v: &serde_json::Value) -> Option<&serde_json::Value> {
    v.pointer("/DisplayClaims/xui/0")
}

/// Xbox answers 401 with `XErr`; two of them have a plain meaning for the user.
fn xerr(body: &str) -> Option<&'static str> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    match v.get("XErr").and_then(|x| x.as_u64())? {
        2148916233 => Some("xbox-no-account"),
        2148916236..=2148916238 => Some("xbox-child"),
        _ => Some("xbox-denied"),
    }
}

pub fn parse_xbl(json: &str) -> Result<(String, String)> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| AccError::Parse("xbox xbl: not json".into()))?;
    let token = v.get("Token").and_then(|t| t.as_str()).ok_or_else(|| AccError::Parse("xbox xbl: no token".into()))?;
    let uhs = xui(&v).and_then(|x| x.get("uhs")).and_then(|u| u.as_str()).ok_or_else(|| AccError::Parse("xbox xbl: no uhs".into()))?;
    Ok((token.to_string(), uhs.to_string()))
}

pub fn parse_xsts(json: &str) -> Result<Xsts> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| AccError::Parse("xbox xsts: not json".into()))?;
    let token = v.get("Token").and_then(|t| t.as_str()).ok_or_else(|| AccError::Parse("xbox xsts: no token".into()))?;
    let x = xui(&v).ok_or_else(|| AccError::Parse("xbox xsts: no claims".into()))?;
    let s = |k: &str| x.get(k).and_then(|u| u.as_str()).map(str::to_string);
    let exp = v.get("NotAfter").and_then(|t| t.as_str()).and_then(crate::epic::parse_iso_z).unwrap_or_else(|| now_unix() + 3600 * 8);
    Ok(Xsts {
        token: token.to_string(),
        uhs: s("uhs").ok_or_else(|| AccError::Parse("xbox xsts: no uhs".into()))?,
        xuid: s("xid"),
        gamertag: s("gtg"),
        expires_at: exp,
    })
}

/// Microsoft access token -> Xbox Live user token -> XSTS token.
pub fn xsts_from_ms(http: &dyn Http, ms_access_token: &str) -> Result<Xsts> {
    let body = serde_json::json!({"Properties": {"AuthMethod": "RPS", "SiteName": "user.auth.xboxlive.com", "RpsTicket": format!("d={ms_access_token}")}, "RelyingParty": "http://auth.xboxlive.com", "TokenType": "JWT"}).to_string();
    let r = http.post_json(XBL_URL, &[("Accept", "application/json"), ("x-xbl-contract-version", "1")], &body)?;
    match r.status {
        200 => {}
        400 | 401 | 403 => return Err(AccError::Auth(format!("xbox xbl http {}", r.status))),
        429 => return Err(AccError::RateLimited),
        s => return Err(AccError::Network(format!("xbox xbl http {s}"))),
    }
    let (xbl, _uhs) = parse_xbl(&r.body)?;
    let body =
        serde_json::json!({"Properties": {"SandboxId": "RETAIL", "UserTokens": [xbl]}, "RelyingParty": "http://xboxlive.com", "TokenType": "JWT"}).to_string();
    let r = http.post_json(XSTS_URL, &[("Accept", "application/json"), ("x-xbl-contract-version", "1")], &body)?;
    match r.status {
        200 => parse_xsts(&r.body),
        401 => Err(match xerr(&r.body) {
            Some(code) => AccError::Parse(code.to_string()),
            None => AccError::Auth("xbox xsts http 401".into()),
        }),
        403 => Err(AccError::Auth("xbox xsts http 403".into())),
        429 => Err(AccError::RateLimited),
        s => Err(AccError::Network(format!("xbox xsts http {s}"))),
    }
}

fn ci<'a>(v: &'a serde_json::Value, key: &str) -> Option<&'a serde_json::Value> {
    v.as_object()?.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v)
}

/// Only Xbox's own picture hosts (the page's CSP lists the same); http is upgraded.
fn avatar(raw: Option<&str>) -> Option<String> {
    let u = raw?.trim().replacen("http://", "https://", 1);
    let host = Url::parse(&u).ok()?.host_str()?.to_ascii_lowercase();
    let host = if host == "images-eds.xboxlive.com" { "images-eds-ssl.xboxlive.com".to_string() } else { host };
    (host == "images-eds-ssl.xboxlive.com" && u.len() < 600).then(|| u.replace("//images-eds.xboxlive.com", "//images-eds-ssl.xboxlive.com"))
}

/// `peoplehub` answer -> friends with presence and the game being played.
pub fn parse_people(json: &str) -> Result<Vec<Friend>> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| AccError::Parse("xbox people: not json".into()))?;
    let people = v.get("people").and_then(|p| p.as_array()).ok_or_else(|| AccError::Parse("xbox people: no list".into()))?;
    Ok(people
        .iter()
        .filter_map(|p| {
            let id = ci(p, "xuid")?.as_str().filter(|x| !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit()))?.to_string();
            let name = ci(p, "gamertag")
                .or_else(|| ci(p, "displayName"))
                .and_then(|n| n.as_str())
                .map(|n| n.chars().filter(|c| !c.is_control()).collect::<String>().trim().to_string())
                .filter(|n| !n.is_empty())?;
            let presence = ci(p, "presenceState").and_then(|s| s.as_str()).unwrap_or("Offline").to_ascii_lowercase();
            let mut state = match presence.as_str() {
                "online" => Presence::Online,
                "away" => Presence::Away,
                _ => Presence::Offline,
            };
            let mut game = None;
            if let Some(list) = ci(p, "presenceDetails").and_then(|d| d.as_array()) {
                let games: Vec<&serde_json::Value> = list.iter().filter(|d| ci(d, "IsGame").and_then(|g| g.as_bool()).unwrap_or(false)).collect();
                let pick = games.iter().find(|d| ci(d, "IsPrimary").and_then(|g| g.as_bool()).unwrap_or(false)).or(games.first());
                if let Some(d) = pick {
                    let title = ci(d, "PresenceText").and_then(|t| t.as_str()).map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
                    if let Some(title) = title {
                        game = Some(FriendGame { title: title.chars().take(100).collect(), appid: None });
                    }
                }
            }
            if state == Presence::Offline && game.is_some() {
                state = Presence::Online;
            }
            Some(Friend {
                platform: "xbox".into(),
                id,
                name,
                avatar: avatar(ci(p, "displayPicRaw").and_then(|a| a.as_str())),
                state,
                game,
                ..Friend::default()
            })
        })
        .collect())
}

pub fn fetch_friends(http: &dyn Http, xsts: &Xsts) -> Result<Vec<Friend>> {
    let auth = xsts.header();
    let r = http.get(PEOPLE_URL, &[("Authorization", &auth), ("x-xbl-contract-version", "5"), ("Accept", "application/json"), ("Accept-Language", "en-US")])?;
    match r.status {
        200 => parse_people(&r.body),
        401 | 403 => Err(AccError::Auth(format!("xbox people http {}", r.status))),
        429 => Err(AccError::RateLimited),
        s => Err(AccError::Network(format!("xbox people http {s}"))),
    }
}

/// Everything from a stored credential to the friends: refreshes the Microsoft token when needed (`updated` = store it) and uses
/// the cached XSTS token while it is valid. Fresh tokens are returned for the caller to keep.
pub fn friends_with(http: &dyn Http, cred: &Credential, cached: Option<&Xsts>) -> Result<(Vec<Friend>, Option<Credential>, Xsts)> {
    let mut updated = None;
    let xsts = match cached.filter(|x| x.valid()) {
        Some(x) => x.clone(),
        None => {
            let mut c = cred.clone();
            if c.access_token.is_none() || c.expires_at.is_none_or(|e| e <= now_unix() + 120) {
                c = refresh(http, cred)?;
                updated = Some(c.clone());
            }
            let x = xsts_from_ms(http, c.access_token.as_deref().unwrap_or(""))?;
            if let Some(tag) = &x.gamertag {
                if updated.is_none() && cred.display_name.as_deref() != Some(tag) {
                    let mut c2 = cred.clone();
                    c2.display_name = Some(tag.clone());
                    c2.user_id = x.xuid.clone();
                    updated = Some(c2);
                } else if let Some(u) = updated.as_mut() {
                    u.display_name = Some(tag.clone());
                    u.user_id = x.xuid.clone();
                }
            }
            x
        }
    };
    let list = fetch_friends(http, &xsts)?;
    Ok((list, updated, xsts))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::mock::MockHttp;

    // HAND-WRITTEN fixtures: no real Microsoft account was ever used.
    const MS_TOKEN: &str = r#"{"token_type":"bearer","expires_in":86400,"scope":"service::user.auth.xboxlive.com::MBI_SSL","access_token":"MS-ACCESS-SECRET","refresh_token":"MS-REFRESH-SECRET","user_id":"abc"}"#;
    const XBL: &str = r#"{"IssueInstant":"2026-12-12T10:00:00.0000000Z","NotAfter":"2026-12-26T10:00:00.0000000Z","Token":"XBL-TOKEN","DisplayClaims":{"xui":[{"uhs":"1234567890"}]}}"#;
    const XSTS: &str = r#"{"IssueInstant":"2026-12-12T10:00:00.0000000Z","NotAfter":"2099-01-01T00:00:00.0000000Z","Token":"XSTS-SECRET","DisplayClaims":{"xui":[{"gtg":"KnightX","xid":"2535400000000001","uhs":"1234567890","agg":"Adult"}]}}"#;
    const PEOPLE: &str = r#"{"people":[
      {"xuid":"2535400000000010","gamertag":"Anna","displayName":"Anna","presenceState":"Online","displayPicRaw":"http://images-eds.xboxlive.com/image?url=abc&format=png",
       "presenceDetails":[{"IsBroadcasting":false,"Device":"WindowsOneCore","PresenceText":"Halo Infinite","State":"Active","TitleId":"1","IsGame":true,"IsPrimary":true}]},
      {"xuid":"2535400000000011","gamertag":"Boris","presenceState":"Online","displayPicRaw":"https://evil.example/x.png",
       "presenceDetails":[{"Device":"Xbox360","PresenceText":"Home","State":"Active","IsGame":false,"IsPrimary":true}]},
      {"xuid":"2535400000000012","gamertag":"Clara","presenceState":"Offline"},
      {"xuid":"bad id","gamertag":"Nope","presenceState":"Online"}
    ]}"#;

    #[test]
    fn nav_allows_only_microsoft_and_captures_the_code_with_state() {
        assert_eq!(nav_decide("https://login.live.com/oauth20_authorize.srf?x=1", "n"), Nav::Allow);
        assert_eq!(nav_decide("https://account.live.com/x", "n"), Nav::Allow);
        assert_eq!(nav_decide("https://login.microsoftonline.com/common", "n"), Nav::Allow);
        assert_eq!(nav_decide("https://login.live.com/oauth20_desktop.srf?code=ABC&lc=1049&state=n", "n"), Nav::Code("ABC".into()));
        assert_eq!(nav_decide("https://login.live.com/oauth20_desktop.srf?code=ABC&state=other", "n"), Nav::Block);
        assert_eq!(nav_decide("https://login.live.com/oauth20_desktop.srf?code=ABC", "n"), Nav::Block);
        assert_eq!(nav_decide("https://login.live.com/oauth20_desktop.srf?error=access_denied&state=n", "n"), Nav::Block);
        assert_eq!(nav_decide("https://accounts.google.com/", "n"), Nav::Block);
        assert_eq!(nav_decide("https://live.com.evil.io/", "n"), Nav::Block);
        assert_eq!(nav_decide("http://login.live.com/", "n"), Nav::Block);
        assert!(login_url("n").contains("state=n") && login_url("n").starts_with("https://login.live.com/"));
    }

    #[test]
    fn sign_in_chain_and_people() {
        let http = MockHttp::default();
        http.on(TOKEN_URL, 200, MS_TOKEN).on(XBL_URL, 200, XBL).on(XSTS_URL, 200, XSTS).on("https://peoplehub.xboxlive.com/", 200, PEOPLE);
        let c = exchange_code(&http, "CODE").unwrap();
        assert_eq!(c.refresh_token.as_deref(), Some("MS-REFRESH-SECRET"));
        assert!(!format!("{c:?}").contains("SECRET"));
        let (list, updated, x) = friends_with(&http, &c, None).unwrap();
        assert_eq!(x.gamertag.as_deref(), Some("KnightX"));
        assert_eq!(updated.unwrap().display_name.as_deref(), Some("KnightX"));
        assert_eq!(list.len(), 3, "an id that is not a number is dropped");
        let anna = &list[0];
        assert_eq!(anna.game.as_ref().unwrap().title, "Halo Infinite");
        assert_eq!(anna.avatar.as_deref(), Some("https://images-eds-ssl.xboxlive.com/image?url=abc&format=png"));
        assert!(list[1].game.is_none() && list[1].state == Presence::Online && list[1].avatar.is_none());
        assert_eq!(list[2].state, Presence::Offline);
        // the Xbox header goes only to peoplehub; tokens only to the four hosts
        let log = http.log.lock().unwrap();
        assert!(log.iter().all(|u| API_HOSTS.iter().any(|h| u.starts_with(&format!("https://{h}/")))));
        assert!(!format!("{x:?}").contains("SECRET"));
    }

    #[test]
    fn cached_xsts_skips_the_sign_in_chain_and_old_ms_token_is_refreshed() {
        let http = MockHttp::default();
        http.on("https://peoplehub.xboxlive.com/", 200, PEOPLE);
        let x = parse_xsts(XSTS).unwrap();
        let c = Credential { access_token: Some("old".into()), refresh_token: Some("r".into()), expires_at: Some(5), ..Default::default() };
        let (list, updated, _) = friends_with(&http, &c, Some(&x)).unwrap();
        assert_eq!(list.len(), 3);
        assert!(updated.is_none());
        assert_eq!(http.log.lock().unwrap().len(), 1);
        let h2 = MockHttp::default();
        h2.on(TOKEN_URL, 200, MS_TOKEN).on(XBL_URL, 200, XBL).on(XSTS_URL, 200, XSTS).on("https://peoplehub.xboxlive.com/", 200, PEOPLE);
        let (_, upd, _) = friends_with(&h2, &c, None).unwrap();
        assert_eq!(upd.unwrap().access_token.as_deref(), Some("MS-ACCESS-SECRET"));
    }

    #[test]
    fn failures_have_plain_codes() {
        let h = MockHttp::default();
        h.on(TOKEN_URL, 400, r#"{"error":"invalid_grant"}"#);
        let c = Credential { refresh_token: Some("r".into()), ..Default::default() };
        assert!(matches!(friends_with(&h, &c, None), Err(AccError::Auth(_))));
        let h2 = MockHttp::default();
        h2.on(XBL_URL, 200, XBL).on(
            XSTS_URL,
            401,
            r#"{"Identity":"0","XErr":2148916233,"Message":"","Redirect":"https://start.ui.xboxlive.com/CreateAccount"}"#,
        );
        assert!(matches!(xsts_from_ms(&h2, "t"), Err(AccError::Parse(m)) if m == "xbox-no-account"));
        let h3 = MockHttp::default();
        h3.on("https://peoplehub.xboxlive.com/", 429, "");
        assert!(matches!(fetch_friends(&h3, &parse_xsts(XSTS).unwrap()), Err(AccError::RateLimited)));
        assert!(parse_people("<html>").is_err());
        assert!(parse_xsts(r#"{"Token":"x"}"#).is_err());
    }
}
