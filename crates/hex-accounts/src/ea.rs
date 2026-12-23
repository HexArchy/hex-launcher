//! EA (beta). The only credential EA's website gives a page is a Bearer token on requests to drop-api.ea.com; Playnite's EA plugin
//! reads it from there and calls the juno GraphQL gateway with a persisted query. Hex does the same: after sign-in on ea.com a page
//! helper script reports the token through the navigation bridge (see `nav`). The persisted-query hash is tied to ea.com's
//! front end and changed three times in 2026, so everything that can break lives in the constants below.
use crate::error::{AccError, Result};
use crate::http::Http;
use crate::util::{jwt_exp, now_unix, urlencode, Owned};
use crate::vault::Credential;
use hex_core::{ScannedGame, Source};
use std::collections::BTreeMap;

/// Page where the token is observed after sign-in.
pub const TOKEN_PAGE: &str = "https://www.ea.com/sales/deals";
pub(crate) const GATEWAY: &str = "https://service-aggregation-layer.juno.ea.com/graphql";
const OWNED_QUERY: &str = "getPreloadedOwnedGames";
const OWNED_HASH: &str = "779f1cd1355699752e20c0b3877847f4e3010ef5de131c248e98f8eff84f0718";
/// What the UI shows when the shape or hash is wrong.
pub const CHANGED_MESSAGE: &str = "ea-site-changed";

/// Wraps fetch/XHR of the page: the first `Authorization: Bearer` sent to drop-api.ea.com is handed to Rust via the bridge.
pub const TOKEN_SNIFFER_SCRIPT: &str = r#"(function(){if(!/(^|\.)ea\.com$/.test(location.hostname))return;var sent=false;function send(t){if(sent||!t)return;sent=true;try{location.href='https://hex.invalid/capture?kind=ea&token='+encodeURIComponent(t)+'&n=__HEXN__';}catch(e){}}function pick(h){if(h&&/^Bearer\s+/i.test(String(h)))send(String(h).replace(/^Bearer\s+/i,''));}var of=window.fetch;if(of){window.fetch=function(i,o){try{var u=(typeof i==='string')?i:((i&&i.url)||'');if(u.indexOf('drop-api.ea.com')>=0){var h=null;if(o&&o.headers){h=o.headers.get?o.headers.get('Authorization'):(o.headers.Authorization||o.headers.authorization);}else if(i&&i.headers&&i.headers.get){h=i.headers.get('Authorization');}pick(h);}}catch(e){}return of.apply(this,arguments);};}var oo=XMLHttpRequest.prototype.open,os=XMLHttpRequest.prototype.setRequestHeader;XMLHttpRequest.prototype.open=function(m,u){this.__hx=String(u||'');return oo.apply(this,arguments);};XMLHttpRequest.prototype.setRequestHeader=function(k,v){try{if(/^authorization$/i.test(k)&&(this.__hx||'').indexOf('drop-api.ea.com')>=0)pick(v);}catch(e){}return os.apply(this,arguments);};})();"#;

/// A token seen by the page helper -> credential. Lifetime: the JWT `exp` if it is one, else a conservative hour.
pub fn credential_from_token(token: &str) -> Credential {
    let exp = jwt_exp(token).unwrap_or_else(|| now_unix() + 3600);
    Credential { access_token: Some(token.to_string()), expires_at: Some(exp), ..Default::default() }
}

fn owned_url(offset: u32) -> String {
    let vars = format!(
        r#"{{"isMac":false,"addFieldsToPreloadGames":true,"locale":"en","limit":500,"next":"{offset}","type":["DIGITAL_FULL_GAME","PACKAGED_FULL_GAME"],"entitlementEnabled":true,"storefronts":["EA","STEAM","EPIC"],"ownershipMethods":["UNKNOWN","ASSOCIATION","PURCHASE","REDEMPTION","GIFT_RECEIPT","ENTITLEMENT_GRANT","DIRECT_ENTITLEMENT","PRE_ORDER_PURCHASE","STEAM","EPIC","VAULT","STEAM_VAULT","STEAM_SUBSCRIPTION","EPIC_VAULT","EPIC_SUBSCRIPTION"],"platforms":["PC"]}}"#
    );
    let ext = format!(r#"{{"persistedQuery":{{"version":1,"sha256Hash":"{OWNED_HASH}"}}}}"#);
    format!("{GATEWAY}?operationName={OWNED_QUERY}&variables={}&extensions={}", urlencode(&vars), urlencode(&ext))
}

/// GraphQL answer -> (owned products as (offer id, title), next offset). Tolerant: unknown shape = `CHANGED_MESSAGE`.
pub fn parse_owned(json: &str) -> Result<(Vec<(String, String)>, Option<String>)> {
    let changed = || AccError::Parse(CHANGED_MESSAGE.into());
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| changed())?;
    if v.get("errors").and_then(|e| e.as_array()).is_some_and(|e| !e.is_empty()) && v.pointer("/data/me/ownedGameProducts").is_none() {
        let msg = v.pointer("/errors/0/message").and_then(|m| m.as_str()).unwrap_or("");
        let msg: String = msg.chars().take(300).collect();
        return Err(if msg.contains("PersistedQueryNotFound") {
            AccError::Parse(format!("{CHANGED_MESSAGE}: {msg}"))
        } else {
            AccError::Parse(format!("{CHANGED_MESSAGE}: graphql error: {msg}"))
        });
    }
    let owned = v
        .pointer("/data/me/ownedGameProducts")
        .ok_or_else(|| AccError::Parse(format!("{CHANGED_MESSAGE}: unexpected answer: {}", json.chars().take(300).collect::<String>())))?;
    let items = owned.get("items").and_then(|i| i.as_array()).ok_or_else(changed)?;
    let out = items
        .iter()
        .filter_map(|it| {
            let p = it.get("product");
            let name = p.and_then(|p| p.get("name")).and_then(|n| n.as_str())?.trim().to_string();
            let offer = it
                .get("originOfferId")
                .and_then(|o| o.as_str())
                .filter(|o| !o.is_empty())
                .map(str::to_string)
                .or_else(|| p.and_then(|p| p.get("id")).and_then(|i| i.as_str()).map(|i| format!("content-{i}")))?;
            (!name.is_empty()).then_some((offer, name))
        })
        .collect();
    let next =
        owned.get("next").and_then(|n| n.as_str().map(str::to_string).or_else(|| n.as_u64().map(|x| x.to_string()))).filter(|n| !n.is_empty() && n != "0");
    Ok((out, next))
}

/// Offer id -> the slug EA files play time under, from the same answer as `parse_owned`.
fn parse_slugs(json: &str) -> BTreeMap<String, String> {
    let v: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    let items = v.pointer("/data/me/ownedGameProducts/items").and_then(|i| i.as_array()).cloned().unwrap_or_default();
    let text = |v: Option<&serde_json::Value>| v.and_then(|x| x.as_str()).filter(|s| !s.is_empty()).map(str::to_string);
    let one = |it: &serde_json::Value| {
        let p = it.get("product")?;
        let offer = text(it.get("originOfferId")).or_else(|| text(p.get("id")).map(|i| format!("content-{i}")))?;
        Some((offer, text(p.get("gameSlug"))?))
    };
    items.iter().filter_map(one).collect()
}

/// The `Authorization` value of the cached EA token, or `NeedsSession` when there is none or it is about to expire.
pub(crate) fn bearer(cred: &Credential) -> Result<String> {
    let token = cred.access_token.as_deref().ok_or(AccError::NeedsSession)?;
    if cred.expires_at.is_some_and(|e| e <= now_unix() + 30) {
        return Err(AccError::NeedsSession);
    }
    Ok(format!("Bearer {token}"))
}

/// Owned games, and the slug of each (see `playtimes`).
pub fn fetch_owned(http: &dyn Http, cred: &Credential) -> Result<(Owned, BTreeMap<String, String>)> {
    let bearer = bearer(cred)?;
    let mut games: Vec<(String, String)> = Vec::new();
    let mut slugs = BTreeMap::new();
    let mut offset = 0u32;
    let mut complete = false;
    for _ in 0..20 {
        let r = http.get(&owned_url(offset), &[("Authorization", &bearer), ("Accept", "application/json")])?;
        match r.status {
            200 => {}
            401 | 403 => return Err(AccError::NeedsSession),
            400 | 404 => return Err(AccError::Parse(format!("{CHANGED_MESSAGE}: http {}: {}", r.status, r.body.chars().take(300).collect::<String>()))),
            s => return Err(AccError::Network(format!("ea http {s}"))),
        }
        let (mut page, next) = parse_owned(&r.body)?;
        slugs.extend(parse_slugs(&r.body));
        games.append(&mut page);
        match next.and_then(|n| n.parse::<u32>().ok()) {
            Some(n) if n > offset => offset = n,
            _ => {
                complete = true;
                break;
            }
        }
    }
    games.sort();
    games.dedup_by(|a, b| a.0 == b.0);
    let games: Vec<ScannedGame> =
        games.into_iter().filter(|(_, t)| !hex_sources::is_non_game_name(t)).map(|(id, t)| ScannedGame::new(Source::Ea, id, t, false)).collect();
    Ok((Owned { complete: complete && !games.is_empty(), games }, slugs))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::mock::MockHttp;

    // HAND-WRITTEN fixtures in the shape the Playnite EA plugin reads (no real EA account was ever used): see docs/ACCOUNTS-RESEARCH.md.
    const OWNED1: &str = include_str!("../tests/fixtures/ea_owned_page1.json");
    const OWNED2: &str = include_str!("../tests/fixtures/ea_owned_page2.json");

    #[test]
    fn parses_offers_and_titles() {
        let (items, next) = parse_owned(OWNED1).unwrap();
        assert_eq!(items[0], ("Origin.OFR.50.0002694".to_string(), "Apex Legends".to_string()));
        assert_eq!(items[1].0, "content-ea-prod-77");
        assert_eq!(next.as_deref(), Some("2"));
        let (i2, n2) = parse_owned(OWNED2).unwrap();
        assert_eq!(i2.len(), 1);
        assert!(n2.is_none());
    }

    #[test]
    fn site_changes_give_the_beta_message() {
        for body in [
            r#"{"errors":[{"message":"PersistedQueryNotFound"}]}"#,
            r#"{"data":{"me":{}}}"#,
            "<html>",
            r#"{"data":{"me":{"ownedGameProducts":{"items":"x"}}}}"#,
        ] {
            match parse_owned(body) {
                Err(AccError::Parse(m)) => assert!(m.starts_with(CHANGED_MESSAGE), "{body}"),
                other => panic!("{body}: {other:?}"),
            }
        }
    }

    #[test]
    fn fetch_paginates_and_sends_bearer_to_the_gateway_only() {
        let http = MockHttp::default();
        http.on(&format!("{GATEWAY}?operationName={OWNED_QUERY}"), 200, OWNED1).on(&format!("{GATEWAY}?operationName={OWNED_QUERY}"), 200, OWNED2);
        let c = credential_from_token("opaque-bearer-token");
        let g = fetch_owned(&http, &c).unwrap();
        let ids: Vec<_> = g.0.iter().map(|x| x.id()).collect();
        assert_eq!(ids, vec!["ea:Origin.OFR.50.0001234", "ea:Origin.OFR.50.0002694", "ea:content-ea-prod-77"]);
        assert!(http.log.lock().unwrap().iter().all(|u| u.starts_with(GATEWAY)));
        assert!(http.full_urls.lock().unwrap()[0].contains(OWNED_HASH));
    }

    #[test]
    fn expired_or_rejected_token_needs_a_session() {
        let http = MockHttp::default();
        http.on(GATEWAY, 401, "");
        assert!(matches!(fetch_owned(&http, &credential_from_token("t")), Err(AccError::NeedsSession)));
        let old = Credential { access_token: Some("t".into()), expires_at: Some(5), ..Default::default() };
        assert!(matches!(fetch_owned(&MockHttp::default(), &old), Err(AccError::NeedsSession)));
        let h2 = MockHttp::default();
        h2.on(GATEWAY, 400, "");
        assert!(matches!(fetch_owned(&h2, &credential_from_token("t")), Err(AccError::Parse(m)) if m.starts_with(CHANGED_MESSAGE)));
    }

    #[test]
    fn sniffer_script_only_targets_ea_hosts() {
        assert!(TOKEN_SNIFFER_SCRIPT.contains("drop-api.ea.com") && TOKEN_SNIFFER_SCRIPT.contains("hex.invalid/capture?kind=ea"));
        assert!(!TOKEN_SNIFFER_SCRIPT.contains("http://"));
    }
}
