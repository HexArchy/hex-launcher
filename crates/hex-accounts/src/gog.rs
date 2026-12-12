//! GOG. The public GOG Galaxy client: sign in on auth.gog.com (-> login.gog.com), the redirect carries a code, exchanged on
//! auth.gog.com/token; owned releases from galaxy-library.gog.com (fallback embed.gog.com/user/data/games), names from api.gog.com.
use crate::error::{AccError, Result};
use crate::http::Http;
use crate::util::{now_unix, urlencode, Owned};
use crate::vault::Credential;
use hex_core::{ScannedGame, Source};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// GOG Galaxy's own public client (not Hex's secrets); see docs/ACCOUNTS-RESEARCH.md.
pub const CLIENT_ID: &str = "46899977096215655";
const CLIENT_SECRET: &str = "9d85c43b1482497dbbce61f6e4aa173a433796eeae2ca8c5f6129f2dc4de46d9";
pub const REDIRECT_URI: &str = "https://embed.gog.com/on_login_success?origin=client";

fn token_request(http: &dyn Http, extra: &[(&str, &str)]) -> Result<Credential> {
    let mut url = format!("https://auth.gog.com/token?client_id={CLIENT_ID}&client_secret={CLIENT_SECRET}");
    for (k, v) in extra {
        url.push_str(&format!("&{k}={}", urlencode(v)));
    }
    let r = http.get(&url, &[])?;
    match r.status {
        200 => parse_token(&r.body),
        400 | 401 | 403 => Err(AccError::Auth(format!("gog token http {}", r.status))),
        s => Err(AccError::Network(format!("gog token http {s}"))),
    }
}

pub fn exchange_code(http: &dyn Http, code: &str) -> Result<Credential> {
    token_request(http, &[("grant_type", "authorization_code"), ("code", code), ("redirect_uri", REDIRECT_URI)])
}

/// The refresh token rotates: the answer carries the new one, the caller must store it.
pub fn refresh(http: &dyn Http, cred: &Credential) -> Result<Credential> {
    let Some(rt) = cred.refresh_token.as_deref() else { return Err(AccError::Auth("no gog refresh token".into())) };
    let mut c = token_request(http, &[("grant_type", "refresh_token"), ("refresh_token", rt)])?;
    c.display_name = c.display_name.or_else(|| cred.display_name.clone());
    Ok(c)
}

pub fn ensure_fresh(http: &dyn Http, cred: &Credential) -> Result<Credential> {
    if cred.access_token.is_some() && cred.expires_at.is_some_and(|e| e > now_unix() + 300) {
        Ok(cred.clone())
    } else {
        refresh(http, cred)
    }
}

pub fn parse_token(json: &str) -> Result<Credential> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| AccError::Parse("gog token: not json".into()))?;
    let s = |k: &str| v.get(k).and_then(|x| x.as_str()).map(str::to_string);
    let access = s("access_token").ok_or_else(|| AccError::Parse("gog token: no access_token".into()))?;
    // user_id is a string in the token answer; keep numbers working too
    let user = s("user_id").or_else(|| v.get("user_id").and_then(|x| x.as_u64()).map(|n| n.to_string()));
    Ok(Credential {
        access_token: Some(access),
        refresh_token: s("refresh_token"),
        expires_at: v.get("expires_in").and_then(|x| x.as_i64()).map(|n| now_unix() + n),
        refresh_expires_at: None,
        user_id: user,
        display_name: None,
    })
}

/// `users.gog.com/users/<id>` -> username.
pub fn parse_username(json: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    v.get("username").and_then(|u| u.as_str()).filter(|u| !u.is_empty()).map(str::to_string)
}

/// One page of galaxy-library releases -> (gog product ids, next page token).
pub fn parse_releases(json: &str) -> Result<(Vec<String>, Option<String>)> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| AccError::Parse("gog releases: not json".into()))?;
    let items = v.get("items").and_then(|i| i.as_array()).ok_or_else(|| AccError::Parse("gog releases: no items".into()))?;
    let ids = items
        .iter()
        .filter(|i| i.get("platform_id").and_then(|p| p.as_str()) == Some("gog"))
        .filter_map(|i| i.get("external_id").and_then(|e| e.as_str()).map(str::to_string))
        .collect();
    let next = v.get("next_page_token").and_then(|t| t.as_str()).filter(|t| !t.is_empty()).map(str::to_string);
    Ok((ids, next))
}

/// `embed.gog.com/user/data/games` -> owned ids.
pub fn parse_owned_ids(json: &str) -> Result<Vec<String>> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| AccError::Parse("gog owned: not json".into()))?;
    Ok(v.get("owned")
        .and_then(|o| o.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_u64().map(|n| n.to_string()).or_else(|| x.as_str().map(str::to_string))).collect())
        .unwrap_or_default())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProductEntry {
    pub title: String,
    pub game: bool,
}

/// `api.gog.com/products/<id>` -> title, and whether it is a base game (not DLC / pack).
pub fn parse_product(json: &str) -> Option<ProductEntry> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let title = v.get("title")?.as_str()?.trim().to_string();
    if title.is_empty() {
        return None;
    }
    let kind = v.get("game_type").and_then(|t| t.as_str()).unwrap_or("game");
    Some(ProductEntry { title, game: kind.eq_ignore_ascii_case("game") })
}

pub fn display_name(http: &dyn Http, cred: &Credential) -> Option<String> {
    let (t, id) = (cred.access_token.as_deref()?, cred.user_id.as_deref()?);
    let r = http.get(&format!("https://users.gog.com/users/{}", urlencode(id)), &[("Authorization", &format!("Bearer {t}"))]).ok()?;
    (r.status == 200).then(|| parse_username(&r.body)).flatten()
}

fn owned_ids(http: &dyn Http, cred: &Credential) -> Result<(Vec<String>, bool)> {
    let token = cred.access_token.as_deref().ok_or_else(|| AccError::Auth("no gog token".into()))?;
    let user = cred.user_id.as_deref().ok_or_else(|| AccError::Auth("no gog user id".into()))?;
    let bearer = format!("Bearer {token}");
    let mut ids = Vec::new();
    let mut page: Option<String> = None;
    let mut primary_ok = true;
    for _ in 0..100 {
        let mut url = format!("https://galaxy-library.gog.com/users/{}/releases", urlencode(user));
        if let Some(p) = &page {
            url.push_str(&format!("?page_token={}", urlencode(p)));
        }
        let r = http.get(&url, &[("Authorization", &bearer)])?;
        match r.status {
            200 => {}
            401 | 403 => return Err(AccError::Auth("gog library rejected the token".into())),
            _ => {
                primary_ok = false;
                break;
            }
        }
        let (mut got, next) = parse_releases(&r.body)?;
        // all pages accumulate (a later empty page must not discard earlier ones)
        ids.append(&mut got);
        match next {
            Some(n) if Some(&n) != page.as_ref() => page = Some(n),
            _ => break,
        }
    }
    if !primary_ok && ids.is_empty() {
        let r = http.get("https://embed.gog.com/user/data/games", &[("Authorization", &bearer)])?;
        return match r.status {
            200 => parse_owned_ids(&r.body).map(|v| (v, false)),
            301 | 302 | 401 | 403 => Err(AccError::Auth("gog embed rejected the token".into())),
            s => Err(AccError::Network(format!("gog library http {s}"))),
        };
    }
    ids.sort();
    ids.dedup();
    // paging that stopped on an error leaves the list incomplete
    Ok((ids, primary_ok))
}

pub fn fetch_owned(http: &dyn Http, cred: &Credential, cache: &mut BTreeMap<String, ProductEntry>) -> Result<Owned> {
    let (ids, ids_complete) = owned_ids(http, cred)?;
    let missing: Vec<&String> = ids.iter().filter(|i| !cache.contains_key(*i)).collect();
    // product names: a few threads, each id is one small public request
    let found: Vec<(String, ProductEntry)> = std::thread::scope(|sc| {
        let chunks: Vec<&[&String]> = missing.chunks(missing.len().div_ceil(6).max(1)).collect();
        let hs: Vec<_> = chunks
            .into_iter()
            .map(|chunk| {
                sc.spawn(move || {
                    chunk
                        .iter()
                        .filter_map(|id| {
                            let r = http.get(&format!("https://api.gog.com/products/{}?locale=en-US", urlencode(id)), &[]).ok()?;
                            (r.status == 200).then(|| parse_product(&r.body)).flatten().map(|p| ((*id).clone(), p))
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        hs.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
    });
    cache.extend(found);
    let complete = ids_complete && !ids.is_empty() && ids.iter().all(|i| cache.contains_key(i));
    let games = ids
        .iter()
        .filter_map(|id| {
            let p = cache.get(id)?;
            (p.game && !hex_sources::is_non_game_name(&p.title)).then(|| ScannedGame::new(Source::Gog, id, &p.title, false))
        })
        .collect();
    Ok(Owned { games, complete })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::mock::MockHttp;

    const TOKEN: &str = include_str!("../tests/fixtures/gog_token.json");
    const REL1: &str = include_str!("../tests/fixtures/gog_releases_page1.json");
    const REL2: &str = include_str!("../tests/fixtures/gog_releases_page2.json");

    #[test]
    fn token_fixture() {
        let c = parse_token(TOKEN).unwrap();
        assert_eq!(c.access_token.as_deref(), Some("gog-access-AAA"));
        assert_eq!(c.refresh_token.as_deref(), Some("gog-refresh-BBB"));
        assert_eq!(c.user_id.as_deref(), Some("48628349107654321"));
        assert!(c.expires_at.unwrap() > now_unix() + 3000);
        assert!(matches!(parse_token(r#"{"error":"invalid_grant"}"#), Err(AccError::Parse(_))));
    }

    #[test]
    fn releases_keep_only_gog_platform() {
        let (ids, next) = parse_releases(REL1).unwrap();
        assert_eq!(ids, vec!["1207658930", "1495134320"]);
        assert_eq!(next.as_deref(), Some("PAGE2"));
        let (ids2, next2) = parse_releases(REL2).unwrap();
        assert_eq!(ids2, vec!["1207659001"]);
        assert!(next2.is_none());
    }

    #[test]
    fn product_parsing() {
        let p = parse_product(include_str!("../tests/fixtures/gog_product_game.json")).unwrap();
        assert_eq!(p, ProductEntry { title: "The Witcher 3: Wild Hunt".into(), game: true });
        let d = parse_product(include_str!("../tests/fixtures/gog_product_dlc.json")).unwrap();
        assert!(!d.game);
        assert_eq!(parse_owned_ids(r#"{"owned":[1207658930,"1495134320"]}"#).unwrap(), vec!["1207658930", "1495134320"]);
        assert_eq!(parse_username(r#"{"username":"knight","id":"1"}"#).as_deref(), Some("knight"));
    }

    fn routes(h: &MockHttp) {
        h.on("https://galaxy-library.gog.com/users/48628349107654321/releases?page_token=", 200, REL2)
            .on("https://galaxy-library.gog.com/users/48628349107654321/releases", 200, REL1)
            .on("https://api.gog.com/products/1207658930", 200, include_str!("../tests/fixtures/gog_product_game.json"))
            .on("https://api.gog.com/products/1495134320", 200, include_str!("../tests/fixtures/gog_product_dlc.json"))
            .on("https://api.gog.com/products/1207659001", 200, r#"{"id":1207659001,"title":"Cyberpunk 2077","game_type":"game"}"#);
    }

    #[test]
    fn fetch_owned_paginates_names_and_drops_dlc() {
        let http = MockHttp::default();
        routes(&http);
        let c = parse_token(TOKEN).unwrap();
        let mut cache = BTreeMap::new();
        let games = fetch_owned(&http, &c, &mut cache).unwrap();
        let mut t: Vec<_> = games.iter().map(|g| (g.native_id.clone(), g.title.clone())).collect();
        t.sort();
        assert_eq!(t, vec![("1207658930".into(), "The Witcher 3: Wild Hunt".into()), ("1207659001".into(), "Cyberpunk 2077".into())]);
        // Bearer went to the library only
        let bodies = http.bodies.lock().unwrap();
        assert!(bodies.iter().any(|b| b.contains("Authorization=Bearer gog-access-AAA")));
        let log = http.log.lock().unwrap();
        assert!(log.iter().all(|u| u.starts_with("https://galaxy-library.gog.com/") || u.starts_with("https://api.gog.com/products/")));
        assert_eq!(bodies.iter().filter(|b| b.contains("Bearer")).count(), 2, "Bearer only on the 2 library pages");
    }

    #[test]
    fn falls_back_to_embed_when_galaxy_library_is_down() {
        let http = MockHttp::default();
        http.on("https://galaxy-library.gog.com/", 503, "").on("https://embed.gog.com/user/data/games", 200, r#"{"owned":[1207658930]}"#).on(
            "https://api.gog.com/products/1207658930",
            200,
            include_str!("../tests/fixtures/gog_product_game.json"),
        );
        let g = fetch_owned(&http, &parse_token(TOKEN).unwrap(), &mut BTreeMap::new()).unwrap();
        assert_eq!(g.len(), 1);
    }

    #[test]
    fn token_flow_requests() {
        let http = MockHttp::default();
        http.on("https://auth.gog.com/token", 200, TOKEN);
        let c = exchange_code(&http, "THE-CODE").unwrap();
        let old = Credential { refresh_token: Some("old".into()), display_name: Some("Keep".into()), ..Default::default() };
        let r = refresh(&http, &old).unwrap();
        assert_eq!(r.display_name.as_deref(), Some("Keep"));
        assert_eq!(c.refresh_token, r.refresh_token);
        let urls = http.full_urls.lock().unwrap();
        assert!(urls[0].contains("grant_type=authorization_code&code=THE-CODE&redirect_uri=https%3A%2F%2Fembed.gog.com%2Fon_login_success%3Forigin%3Dclient"));
        assert!(urls[1].contains("grant_type=refresh_token&refresh_token=old"));
        // logged URLs carry no query at all
        assert!(http.log.lock().unwrap().iter().all(|u| !u.contains('?') && !u.contains("THE-CODE")));
    }

    #[test]
    fn rejected_token_is_auth_error() {
        let http = MockHttp::default();
        http.on("https://galaxy-library.gog.com/", 401, "");
        assert!(matches!(fetch_owned(&http, &parse_token(TOKEN).unwrap(), &mut BTreeMap::new()), Err(AccError::Auth(_))));
        let http = MockHttp::default();
        http.on("https://auth.gog.com/token", 400, r#"{"error":"invalid_grant"}"#);
        assert!(matches!(refresh(&http, &Credential { refresh_token: Some("x".into()), ..Default::default() }), Err(AccError::Auth(_))));
    }
}
