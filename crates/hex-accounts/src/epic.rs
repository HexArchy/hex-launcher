//! Epic Games. The public Epic Games Launcher client (the same one Legendary, Heroic and Playnite use): sign in on epicgames.com,
//! the redirect carries an authorization code, exchanged for tokens; library from the launcher library service, names from the catalog.
use crate::error::{AccError, Result};
use crate::http::Http;
use crate::util::{now_unix, urlencode, Owned};
use crate::vault::Credential;
use base64::Engine;
use hex_core::{ScannedGame, Source};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Epic's own public launcher credentials (not Hex's secrets); see docs/ACCOUNTS-RESEARCH.md.
pub const CLIENT_ID: &str = "34a02cf8f4414e29b15921876da36f9a";
const CLIENT_SECRET: &str = "daafbccc737745039dffe53d94fc76cf";
const TOKEN_URL: &str = "https://account-public-service-prod03.ol.epicgames.com/account/api/oauth/token";
const EXCHANGE_URL: &str = "https://account-public-service-prod03.ol.epicgames.com/account/api/oauth/exchange";
const LIBRARY_URL: &str = "https://library-service.live.use1a.on.epicgames.com/library/api/public/items";
const CATALOG_HOST: &str = "https://catalog-public-service-prod06.ol.epicgames.com/catalog/api/shared/namespace";

/// Page helper (runs on the redirect page when the code is shown as JSON instead of a redirect to localhost).
pub const CODE_PAGE_SCRIPT: &str = r#"(function(){if(location.hostname!=='www.epicgames.com'||location.pathname.indexOf('/id/api/redirect')!==0)return;function t(){try{var j=JSON.parse(document.body.innerText);if(j&&j.authorizationCode){location.href='https://hex.invalid/capture?kind=epic&code='+encodeURIComponent(j.authorizationCode)+'&n=__HEXN__';}}catch(e){}}if(document.readyState==='loading')document.addEventListener('DOMContentLoaded',t);else t();})();"#;

fn basic() -> String {
    format!("basic {}", base64::engine::general_purpose::STANDARD.encode(format!("{CLIENT_ID}:{CLIENT_SECRET}")))
}

/// Token answer (`eg1`): tokens, ids, lifetimes.
pub fn parse_token(json: &str) -> Result<Credential> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| AccError::Parse("epic token: not json".into()))?;
    if let Some(code) = v.get("errorCode").and_then(|c| c.as_str()) {
        // invalid_grant / expired refresh token / bad code -> sign in again
        return Err(if code.contains("invalid_grant") || code.contains("invalid_refresh") || code.contains("authorization_code") || code.contains("expired") {
            AccError::Auth(code.to_string())
        } else {
            AccError::Parse(format!("epic token error {code}"))
        });
    }
    let s = |k: &str| v.get(k).and_then(|x| x.as_str()).map(str::to_string);
    let access = s("access_token").ok_or_else(|| AccError::Parse("epic token: no access_token".into()))?;
    let now = now_unix();
    let secs = |k: &str| v.get(k).and_then(|x| x.as_i64());
    Ok(Credential {
        access_token: Some(access),
        refresh_token: s("refresh_token"),
        expires_at: secs("expires_in").map(|n| now + n).or_else(|| s("expires_at").and_then(|t| parse_iso_z(&t))),
        refresh_expires_at: secs("refresh_expires").map(|n| now + n).or_else(|| s("refresh_expires_at").and_then(|t| parse_iso_z(&t))),
        user_id: s("account_id"),
        display_name: s("displayName"),
    })
}

/// `2026-12-12T10:00:00.000Z` -> unix seconds.
pub fn parse_iso_z(t: &str) -> Option<i64> {
    let b = t.as_bytes();
    if b.len() < 19 || b[4] != b'-' || b[10] != b'T' {
        return None;
    }
    let n = |a: usize, z: usize| t.get(a..z)?.parse::<i64>().ok();
    let (y, mo, d, h, mi, s) = (n(0, 4)?, n(5, 7)?, n(8, 10)?, n(11, 13)?, n(14, 16)?, n(17, 19)?);
    // days from civil (Howard Hinnant)
    let y2 = if mo <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * (if mo > 2 { mo - 3 } else { mo + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some(days * 86400 + h * 3600 + mi * 60 + s)
}

pub fn exchange_code(http: &dyn Http, code: &str) -> Result<Credential> {
    let auth = basic();
    let r = http.post_form(TOKEN_URL, &[("Authorization", &auth)], &[("grant_type", "authorization_code"), ("code", code), ("token_type", "eg1")])?;
    token_answer(r.status, &r.body)
}

pub fn refresh(http: &dyn Http, cred: &Credential) -> Result<Credential> {
    let Some(rt) = cred.refresh_token.as_deref() else { return Err(AccError::Auth("no epic refresh token".into())) };
    if cred.refresh_expires_at.is_some_and(|e| e <= now_unix()) {
        return Err(AccError::Auth("epic refresh token expired".into()));
    }
    let auth = basic();
    let r = http.post_form(TOKEN_URL, &[("Authorization", &auth)], &[("grant_type", "refresh_token"), ("refresh_token", rt), ("token_type", "eg1")])?;
    let mut c = token_answer(r.status, &r.body)?;
    c.display_name = c.display_name.or_else(|| cred.display_name.clone());
    Ok(c)
}

/// One more session of the same account, with keys of its own: the way the launcher signs a game in (Legendary and Heroic do the same).
pub fn second_session(http: &dyn Http, cred: &Credential) -> Result<Credential> {
    let token = cred.access_token.as_deref().ok_or_else(|| AccError::Auth("no epic token".into()))?;
    let r = http.get(EXCHANGE_URL, &[("Authorization", &format!("bearer {token}"))])?;
    match r.status {
        200 => {}
        401 | 403 => return Err(AccError::Auth(format!("epic exchange http {}", r.status))),
        429 => return Err(AccError::RateLimited),
        s => return Err(AccError::Network(format!("epic exchange http {s}"))),
    }
    let v: serde_json::Value = serde_json::from_str(&r.body).map_err(|_| AccError::Parse("epic exchange: not json".into()))?;
    let code = v.get("code").and_then(|c| c.as_str()).ok_or_else(|| AccError::Parse("epic exchange: no code".into()))?;
    let auth = basic();
    let r = http.post_form(TOKEN_URL, &[("Authorization", &auth)], &[("grant_type", "exchange_code"), ("exchange_code", code), ("token_type", "eg1")])?;
    token_answer(r.status, &r.body)
}

fn token_answer(status: u16, body: &str) -> Result<Credential> {
    match status {
        200 => parse_token(body),
        400 | 401 | 403 => match parse_token(body) {
            Err(e @ AccError::Auth(_)) => Err(e),
            _ => Err(AccError::Auth(format!("epic http {status}"))),
        },
        s => Err(AccError::Network(format!("epic http {s}"))),
    }
}

/// Valid access token, refreshed when it has under 10 minutes left. The caller stores the returned credential.
pub fn ensure_fresh(http: &dyn Http, cred: &Credential) -> Result<Credential> {
    let ok = cred.access_token.is_some() && cred.expires_at.is_some_and(|e| e > now_unix() + 600);
    if ok {
        Ok(cred.clone())
    } else {
        refresh(http, cred)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryItem {
    pub app_name: String,
    pub namespace: String,
    pub catalog_item_id: String,
    pub record_type: String,
    pub sandbox_type: String,
}

/// One page of the library service: items and the next cursor.
pub fn parse_library_page(json: &str) -> Result<(Vec<LibraryItem>, Option<String>)> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| AccError::Parse("epic library: not json".into()))?;
    let records = v.get("records").and_then(|r| r.as_array()).ok_or_else(|| AccError::Parse("epic library: no records".into()))?;
    let items = records
        .iter()
        .filter_map(|r| {
            let s = |k: &str| r.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
            let it = LibraryItem {
                app_name: s("appName"),
                namespace: s("namespace"),
                catalog_item_id: s("catalogItemId"),
                record_type: s("recordType"),
                sandbox_type: s("sandboxType"),
            };
            (!it.app_name.is_empty() && !it.catalog_item_id.is_empty() && !it.namespace.is_empty()).then_some(it)
        })
        .collect();
    let next = v.pointer("/responseMetadata/nextCursor").and_then(|c| c.as_str()).filter(|c| !c.is_empty()).map(str::to_string);
    Ok((items, next))
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogEntry {
    pub title: String,
    /// A base game (not DLC, add-on, editor, extra).
    pub game: bool,
    /// Which fields it was read for (`CATALOG_V`): an older entry stays in use and is asked for again little by little.
    #[serde(default)]
    pub v: u8,
    /// Where Epic's cloud finds the saves, in Epic's own words (`{AppData}/Studio/Game`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub save: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub save_mac: Option<String>,
}

/// 1: with the folders of the saves.
const CATALOG_V: u8 = 1;
/// Ids of one question to the catalogue.
const CATALOG_CHUNK: usize = 50;
/// Older entries renewed in one sync.
const CATALOG_RENEW: usize = 200;

/// Bulk catalog answer: object keyed by catalogItemId.
pub fn parse_catalog(json: &str) -> Result<BTreeMap<String, CatalogEntry>> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| AccError::Parse("epic catalog: not json".into()))?;
    let obj = v.as_object().ok_or_else(|| AccError::Parse("epic catalog: not an object".into()))?;
    let mut out = BTreeMap::new();
    for (id, e) in obj {
        let Some(title) = e.get("title").and_then(|t| t.as_str()).filter(|t| !t.trim().is_empty()) else { continue };
        let paths: Vec<&str> =
            e.get("categories").and_then(|c| c.as_array()).map(|a| a.iter().filter_map(|c| c.get("path")?.as_str()).collect()).unwrap_or_default();
        let bad = paths.iter().any(|p| {
            matches!(*p, "addons" | "digitalextras" | "editors" | "plugins" | "addons/durable" | "addons/consumable" | "assets" | "assets/uepluginsfiles")
        });
        let is_game = paths.is_empty() || paths.iter().any(|p| *p == "games" || p.starts_with("games/") || *p == "applications");
        let is_dlc = e.get("mainGameItem").is_some_and(|m| !m.is_null());
        let folder = |k: &str| {
            let t = e.get("customAttributes")?.get(k)?.get("value")?.as_str()?.trim();
            (!t.is_empty() && t.chars().count() <= 260 && !t.chars().any(char::is_control)).then(|| t.to_string())
        };
        let (save, save_mac) = (folder("CloudSaveFolder"), folder("CloudSaveFolder_MAC"));
        out.insert(id.clone(), CatalogEntry { title: title.to_string(), game: is_game && !bad && !is_dlc, v: CATALOG_V, save, save_mac });
    }
    Ok(out)
}

/// Best effort: ends the access token on Epic's side at sign-out. Errors are ignored by the caller (and never printed: the token is in the URL).
pub fn revoke(http: &dyn Http, cred: &Credential) {
    if let Some(t) = cred.access_token.as_deref().filter(|t| t.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'~' | b'.' | b'-' | b'_'))) {
        let _ = http.delete(
            &format!("https://account-public-service-prod03.ol.epicgames.com/account/api/oauth/sessions/kill/{t}"),
            &[("Authorization", &format!("bearer {t}"))],
        );
    }
}

/// One question to the catalogue: ids of one namespace, `CATALOG_CHUNK` at most.
fn ask_catalog(http: &dyn Http, bearer: &str, ns: &str, ids: &[&str]) -> Result<crate::http::Resp> {
    let q: String = ids.iter().map(|id| format!("id={}&", urlencode(id))).collect();
    let url = format!("{CATALOG_HOST}/{}/bulk/items?{q}country=US&locale=en-US&includeMainGameDetails=true", urlencode(ns));
    http.get(&url, &[("Authorization", bearer)])
}

/// Reads entries of an older build again, some at each sync. Nothing depends on it: trouble only leaves them for the next sync.
fn renew(http: &dyn Http, bearer: &str, items: &[LibraryItem], cache: &mut BTreeMap<String, CatalogEntry>) {
    let mut by_ns: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    let old = items.iter().filter(|i| cache.get(&i.catalog_item_id).is_some_and(|e| e.game && e.v < CATALOG_V));
    for i in old.take(CATALOG_RENEW) {
        by_ns.entry(&i.namespace).or_default().insert(&i.catalog_item_id);
    }
    let mut trouble = 0;
    for (ns, ids) in by_ns {
        let ids: Vec<&str> = ids.into_iter().collect();
        for chunk in ids.chunks(CATALOG_CHUNK) {
            let new = match ask_catalog(http, bearer, ns, chunk) {
                Ok(r) if r.status == 200 => parse_catalog(&r.body).ok(),
                // the token is good, it has just read the library: this one is closed
                Ok(r) if matches!(r.status, 400 | 403 | 404) => Some(BTreeMap::new()),
                _ => None,
            };
            let Some(mut new) = new else {
                trouble += 1;
                if trouble == 3 {
                    return;
                }
                continue;
            };
            for id in chunk {
                let Some(e) = cache.get_mut(*id) else { continue };
                // no longer in the catalogue: keep what is known, and do not ask at every sync
                match new.remove(*id) {
                    Some(n) => *e = n,
                    None => e.v = CATALOG_V,
                }
            }
        }
    }
}

/// All library items (every page), then catalog titles (cached in `cache` by catalogItemId). Returns owned base games.
/// `apps`: app name -> catalogItemId of the whole library.
pub fn fetch_owned(http: &dyn Http, cred: &Credential, cache: &mut BTreeMap<String, CatalogEntry>, apps: &mut BTreeMap<String, String>) -> Result<Owned> {
    let token = cred.access_token.as_deref().ok_or_else(|| AccError::Auth("no epic token".into()))?;
    let bearer = format!("bearer {token}");
    let mut items = Vec::new();
    let mut cursor: Option<String> = None;
    for _ in 0..200 {
        let mut url = format!("{LIBRARY_URL}?includeMetadata=true&platform=Windows");
        if let Some(c) = &cursor {
            url.push_str(&format!("&cursor={}", urlencode(c)));
        }
        let r = http.get(&url, &[("Authorization", &bearer)])?;
        match r.status {
            200 => {}
            401 | 403 => return Err(AccError::Auth("epic library rejected the token".into())),
            s => return Err(AccError::Network(format!("epic library http {s}"))),
        }
        let (page, next) = parse_library_page(&r.body)?;
        items.extend(page);
        match next {
            Some(n) if Some(&n) != cursor.as_ref() => cursor = Some(n),
            _ => break,
        }
    }
    // Unreal's marketplace and a developer's own test builds are no games of the library
    items.retain(|i| !i.namespace.eq_ignore_ascii_case("ue") && !i.sandbox_type.eq_ignore_ascii_case("PRIVATE"));
    // one entry per app name (the library repeats items across platforms)
    let mut seen = BTreeSet::new();
    items.retain(|i| i.record_type.is_empty() || i.record_type.eq_ignore_ascii_case("APPLICATION") || i.record_type.eq_ignore_ascii_case("GAME"));
    items.retain(|i| seen.insert(i.app_name.clone()));
    *apps = items.iter().map(|i| (i.app_name.clone(), i.catalog_item_id.clone())).collect();
    // catalog lookups for ids not in the cache, grouped by namespace
    let mut by_ns: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for i in items.iter().filter(|i| !cache.contains_key(&i.catalog_item_id)) {
        by_ns.entry(&i.namespace).or_default().push(&i.catalog_item_id);
    }
    let mut complete = true;
    for (ns, ids) in by_ns {
        for chunk in ids.chunks(CATALOG_CHUNK) {
            let r = ask_catalog(http, &bearer, ns, chunk)?;
            match r.status {
                200 => cache.extend(parse_catalog(&r.body)?),
                401 | 403 => return Err(AccError::Auth("epic catalog rejected the token".into())),
                _ => complete = false, // names missing for this chunk: those games are skipped this time, retried next sync
            }
        }
    }
    // a library item whose catalog entry is still unknown (chunk answered 200 without it) also makes the result incomplete
    complete &= items.iter().all(|i| cache.contains_key(&i.catalog_item_id));
    renew(http, &bearer, &items, cache);
    let games = items
        .iter()
        .filter_map(|i| {
            let e = cache.get(&i.catalog_item_id)?;
            (e.game && !hex_sources::is_non_game_name(&e.title)).then(|| ScannedGame::new(Source::Epic, &i.app_name, &e.title, false))
        })
        .collect();
    Ok(Owned { games, complete })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::mock::MockHttp;

    const TOKEN: &str = include_str!("../tests/fixtures/epic_token.json");
    const LIB1: &str = include_str!("../tests/fixtures/epic_library_page1.json");
    const LIB2: &str = include_str!("../tests/fixtures/epic_library_page2.json");
    const CATALOG: &str = include_str!("../tests/fixtures/epic_catalog.json");

    #[test]
    fn token_fixture() {
        let c = parse_token(TOKEN).unwrap();
        assert_eq!(c.access_token.as_deref(), Some("eg1~AAA.access"));
        assert_eq!(c.refresh_token.as_deref(), Some("eg1~BBB.refresh"));
        assert_eq!(c.user_id.as_deref(), Some("8a1b2c3d4e5f60718293a4b5c6d7e8f9"));
        assert_eq!(c.display_name.as_deref(), Some("Knight"));
        let now = now_unix();
        assert!(c.expires_at.unwrap() > now + 7000 && c.expires_at.unwrap() < now + 8000);
        assert!(c.refresh_expires_at.unwrap() > now + 2_000_000);
    }

    #[test]
    fn iso_dates() {
        assert_eq!(parse_iso_z("1970-01-01T00:00:00.000Z"), Some(0));
        assert_eq!(parse_iso_z("2026-12-12T10:00:00.000Z"), Some(1_797_069_600));
        assert_eq!(parse_iso_z("nope"), None);
        let c = parse_token(r#"{"access_token":"a","expires_at":"2026-12-12T10:00:00.000Z"}"#).unwrap();
        assert_eq!(c.expires_at, Some(1_797_069_600));
    }

    #[test]
    fn error_answers() {
        let e = parse_token(r#"{"errorCode":"errors.com.epicgames.account.oauth.invalid_grant","errorMessage":"x"}"#).unwrap_err();
        assert!(matches!(e, AccError::Auth(_)));
        assert!(matches!(parse_token("<html>"), Err(AccError::Parse(_))));
    }

    #[test]
    fn library_page_fixture() {
        let (items, next) = parse_library_page(LIB1).unwrap();
        assert_eq!(items.len(), 3);
        assert_eq!(next.as_deref(), Some("cursor-2"));
        assert_eq!(items[0].app_name, "Sugar");
        let (items2, next2) = parse_library_page(LIB2).unwrap();
        assert_eq!(items2.len(), 2);
        assert!(next2.is_none());
    }

    #[test]
    fn catalog_fixture_filters_dlc() {
        let c = parse_catalog(CATALOG).unwrap();
        let sugar =
            CatalogEntry { title: "Rocket League".into(), game: true, v: CATALOG_V, save: Some("{UserDir}/Studio/Cars/{EpicID}".into()), save_mac: None };
        assert_eq!(c["cat-sugar"], sugar);
        assert_eq!((&c["cat-dlc"].save, &c["cat-nocat"].save), (&None, &None), "none, and one that is no path");
        assert_eq!(c["cat-nocat"].save_mac.as_deref(), Some("{AppData}/Studio/Lake"));
        assert!(!c["cat-dlc"].game, "main game item set = DLC");
        assert!(!c["cat-addon"].game);
        assert!(c["cat-nocat"].game, "no categories = keep");
    }

    #[test]
    fn full_fetch_paginates_and_names() {
        let http = MockHttp::default();
        http.on(&format!("{LIBRARY_URL}?includeMetadata=true&platform=Windows&cursor="), 200, LIB2)
            .on(&format!("{LIBRARY_URL}?includeMetadata=true&platform=Windows"), 200, LIB1)
            .on(CATALOG_HOST, 200, CATALOG);
        let c = Credential { access_token: Some("tok".into()), ..Default::default() };
        let mut cache = BTreeMap::new();
        let mut apps = BTreeMap::from([("Gone".to_string(), "cat-gone".to_string())]);
        let games = fetch_owned(&http, &c, &mut cache, &mut apps).unwrap();
        assert_eq!(apps.keys().collect::<Vec<_>>(), ["Addon1", "Salt", "Sugar", "SugarDlcPack"]);
        assert_eq!(apps["Salt"], "cat-nocat");
        let mut ids: Vec<_> = games.iter().map(|g| (g.native_id.as_str(), g.title.as_str())).collect();
        ids.sort();
        assert_eq!(ids, vec![("Salt", "Alan Wake 2"), ("Sugar", "Rocket League")]);
        // nothing but Epic's own hosts was contacted, and the token went with each call
        assert!(http.log.lock().unwrap().iter().all(|u| u.contains(".epicgames.com/")));
        // second sync does not ask the catalog again
        let before = http.log.lock().unwrap().len();
        fetch_owned(&http, &c, &mut cache, &mut apps).unwrap();
        let after = http.log.lock().unwrap().len() - before;
        assert_eq!(after, 2, "only the 2 library pages");
    }

    fn signed_in() -> Credential {
        Credential { access_token: Some("tok".into()), ..Default::default() }
    }

    /// A library of `n` games of one namespace, each with an entry an older build kept.
    fn old_library(n: usize) -> (String, BTreeMap<String, CatalogEntry>) {
        let one =
            |i: usize| serde_json::json!({ "namespace": "ns", "catalogItemId": format!("c{i:03}"), "appName": format!("A{i:03}"), "sandboxType": "PUBLIC" });
        let page = serde_json::json!({ "records": (0..n).map(one).collect::<Vec<_>>() }).to_string();
        let old = |i: usize| (format!("c{i:03}"), serde_json::from_str(&format!(r#"{{"title":"Game {i}","game":true}}"#)).unwrap());
        (page, (0..n).map(old).collect())
    }

    #[test]
    fn entries_of_an_older_build_are_renewed_little_by_little() {
        let (page, mut cache) = old_library(230);
        // the catalogue knows all but the first one
        let all = (1..230).map(|i| {
            (format!("c{i:03}"), serde_json::json!({ "title": format!("Game {i}"), "customAttributes": { "CloudSaveFolder": { "value": "{AppData}/G" } } }))
        });
        let http = MockHttp::default();
        http.on(LIBRARY_URL, 200, &page).on(CATALOG_HOST, 200, &serde_json::Value::Object(all.collect()).to_string());
        let asked = |cache: &mut BTreeMap<String, CatalogEntry>| {
            let before = http.log.lock().unwrap().len();
            let o = fetch_owned(&http, &signed_in(), cache, &mut BTreeMap::new()).unwrap();
            assert!(o.complete && o.games.len() == 230, "in use all the time");
            let urls = http.full_urls.lock().unwrap()[before..].to_vec();
            assert!(urls.iter().all(|u| u.matches("id=c").count() <= CATALOG_CHUNK));
            (urls.len() - 1, cache.values().filter(|e| e.v == CATALOG_V).count(), cache.values().filter(|e| e.save.is_some()).count())
        };
        assert_eq!(asked(&mut cache), (4, 200, 199));
        assert_eq!(asked(&mut cache), (1, 230, 229), "one the catalogue lost is not asked for again");
        assert_eq!(asked(&mut cache), (0, 230, 229));
    }

    #[test]
    fn trouble_while_renewing_never_makes_the_library_incomplete() {
        for (status, body) in [(500, ""), (401, ""), (429, ""), (200, "<html>")] {
            let (page, mut cache) = old_library(190);
            let http = MockHttp::default();
            http.on(LIBRARY_URL, 200, &page).on(CATALOG_HOST, status, body);
            let o = fetch_owned(&http, &signed_in(), &mut cache, &mut BTreeMap::new()).unwrap();
            assert!(o.complete && o.games.len() == 190, "{status}");
            assert!(http.log.lock().unwrap().len() == 4 && cache.values().all(|e| e.v == 0), "{status}: not asked on and on");
        }
    }

    #[test]
    fn the_marketplace_of_unreal_and_test_builds_are_left_out() {
        let record = |ns: &str, app: &str, kind: &str| serde_json::json!({ "namespace": ns, "catalogItemId": app, "appName": app, "sandboxType": kind });
        let page = serde_json::json!({ "records": [record("UE", "Rocks", "PUBLIC"), record("ns", "Test", "private"), record("ns", "Game", "PUBLIC")] });
        let http = MockHttp::default();
        http.on(LIBRARY_URL, 200, &page.to_string()).on(CATALOG_HOST, 200, r#"{"Game":{"title":"Game"}}"#);
        let o = fetch_owned(&http, &signed_in(), &mut BTreeMap::new(), &mut BTreeMap::new()).unwrap();
        assert!(o.complete && o.games.len() == 1);
    }

    #[test]
    fn rejected_library_means_sign_in_again() {
        let http = MockHttp::default();
        http.on(LIBRARY_URL, 401, r#"{"errorCode":"errors.com.epicgames.common.authentication.token_verification_failed"}"#);
        let c = Credential { access_token: Some("tok".into()), ..Default::default() };
        assert!(matches!(fetch_owned(&http, &c, &mut BTreeMap::new(), &mut BTreeMap::new()), Err(AccError::Auth(_))));
    }

    #[test]
    fn refresh_and_exchange_use_the_launcher_client() {
        let http = MockHttp::default();
        http.on(TOKEN_URL, 200, TOKEN);
        let c = exchange_code(&http, "CODE").unwrap();
        let old = Credential { refresh_token: Some("old-rt".into()), display_name: Some("Keep".into()), ..Default::default() };
        let r = refresh(&http, &old).unwrap();
        assert_eq!(r.refresh_token.as_deref(), Some("eg1~BBB.refresh"));
        assert!(c.access_token.is_some());
        let bodies = http.bodies.lock().unwrap();
        assert!(bodies[0].contains("Authorization=basic ") && bodies[0].contains("grant_type=authorization_code&code=CODE&token_type=eg1"));
        assert!(bodies[1].contains("grant_type=refresh_token&refresh_token=old-rt"));
        // the logged URL never carries the code
        assert!(http.log.lock().unwrap().iter().all(|u| !u.contains("CODE")));
    }

    #[test]
    fn dead_refresh_token_is_auth_error() {
        let http = MockHttp::default();
        http.on(TOKEN_URL, 400, r#"{"errorCode":"errors.com.epicgames.account.auth_token.invalid_refresh_token"}"#);
        let old = Credential { refresh_token: Some("rt".into()), ..Default::default() };
        assert!(matches!(refresh(&http, &old), Err(AccError::Auth(_))));
        let expired = Credential { refresh_token: Some("rt".into()), refresh_expires_at: Some(5), ..Default::default() };
        assert!(matches!(refresh(&MockHttp::default(), &expired), Err(AccError::Auth(_))));
    }
}
