//! Play time the stores themselves counted, for the stores Hex has a sign-in for (Steam's comes with its list of games). Same
//! keys and hosts as the list of owned games, only reads. Sources: docs/ACCOUNTS-RESEARCH.md, section 10.
//!
//! * Epic: one request answers for the whole library.
//! * GOG and EA answer for one game at a time, so a sync asks for a few games only (`Plan`): the ones played lately and those
//!   never asked about first, then the oldest answers. The answers are kept in the accounts cache until sign-out.
//!
//! A failure here never fails the sync: the last known numbers stay.
use crate::error::Result;
use crate::http::Http;
use crate::util::urlencode;
use crate::vault::Credential;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Requests one sync may spend on play time (GOG, EA).
const PER_SYNC: usize = 40;
/// An answer this fresh is not asked for again; for a game played lately, `FRESH_RECENT`.
const FRESH: i64 = 24 * 3600;
const FRESH_RECENT: i64 = 3600;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Played {
    pub secs: u64,
    pub last: Option<i64>,
    /// When the store said so.
    pub at: i64,
}

/// Native id -> answer.
pub type Times = BTreeMap<String, Played>;

/// What one request brought.
#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    Time {
        secs: u64,
        last: Option<i64>,
    },
    /// The store knows of no play time for this game.
    Nothing,
    /// Refused, too many requests, changed or not reachable: ask nothing more this time.
    Stop,
}

/// Asks about the games that are due, at most `PER_SYNC` of them, one after the other. `recent`: played lately or installed.
pub fn refresh(times: &mut Times, owned: &[String], recent: &BTreeSet<String>, now: i64, mut ask: impl FnMut(&str) -> Answer) {
    let mut due: Vec<(bool, bool, i64, &String)> = owned
        .iter()
        .filter_map(|id| {
            let (at, hot) = (times.get(id).map(|t| t.at), recent.contains(id));
            let fresh = if hot { FRESH_RECENT } else { FRESH };
            // an answer from the future: the clock was wrong
            at.is_none_or(|t| t > now || now - t >= fresh).then_some((!hot, at.is_some(), at.unwrap_or(0), id))
        })
        .collect();
    due.sort();
    for (.., id) in due.into_iter().take(PER_SYNC) {
        let (secs, last) = match ask(id) {
            Answer::Time { secs, last } => (secs, last),
            Answer::Nothing => (0, None),
            Answer::Stop => break,
        };
        times.insert(id.clone(), Played { secs, last, at: now });
    }
}

const EPIC_URL: &str = "https://library-service.live.use1a.on.epicgames.com/library/api/public/playtime/account";

/// `[{ accountId, artifactId, totalTime }]`: the artifact is the app name, the time is in seconds.
pub fn parse_epic(json: &str, now: i64) -> Option<Times> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let one = |e: &serde_json::Value| {
        let secs = e.get("totalTime")?.as_f64().filter(|s| *s >= 0.0)? as u64;
        Some((e.get("artifactId")?.as_str()?.to_string(), Played { secs, last: None, at: now }))
    };
    Some(v.as_array()?.iter().filter_map(one).collect())
}

/// Every game's time on the account; `None` = no answer this time.
pub fn epic(http: &dyn Http, cred: &Credential, now: i64) -> Option<Times> {
    let (token, id) = (cred.access_token.as_deref()?, cred.user_id.as_deref()?);
    let r = http.get(&format!("{EPIC_URL}/{}/all", urlencode(id)), &[("Authorization", &format!("bearer {token}"))]).ok()?;
    (r.status == 200).then(|| parse_epic(&r.body, now)).flatten()
}

/// `{ time_sum }` in minutes: what GOG Galaxy and Heroic reported to the account.
pub fn parse_gog(json: &str) -> Answer {
    let v: Option<serde_json::Value> = serde_json::from_str(json).ok();
    match v.as_ref().and_then(|v| v.get("time_sum")).and_then(|t| t.as_u64()) {
        Some(m) => Answer::Time { secs: m.saturating_mul(60), last: None },
        None => Answer::Nothing,
    }
}

pub fn gog(http: &dyn Http, cred: &Credential, id: &str) -> Answer {
    let (Some(token), Some(user)) = (cred.access_token.as_deref(), cred.user_id.as_deref()) else { return Answer::Stop };
    let url = format!("https://gameplay.gog.com/games/{}/users/{}/sessions", urlencode(id), urlencode(user));
    status(http.get(&url, &[("Authorization", &format!("Bearer {token}"))]), parse_gog)
}

/// Tied to ea.com's front end like the hash in `ea`.
const EA_QUERY: &str = "GetGamePlayTimes";
const EA_HASH: &str = "3f09b35e06b75c74d8ec3e520a598ebb5e2992b1e1268b6dd3b8ed99b9fafb29";

/// `data.me.recentGames.items[] { gameSlug, lastSessionEndDate, totalPlayTimeSeconds }`.
pub fn parse_ea(json: &str, slug: &str) -> Answer {
    let v: Option<serde_json::Value> = serde_json::from_str(json).ok();
    let Some(items) = v.as_ref().and_then(|v| v.pointer("/data/me/recentGames/items")).and_then(|i| i.as_array()) else {
        return Answer::Stop; // an error answer (the query changed) looks the same for every game
    };
    let Some(g) = items.iter().find(|g| g.get("gameSlug").and_then(|s| s.as_str()) == Some(slug)) else { return Answer::Nothing };
    match g.get("totalPlayTimeSeconds").and_then(|s| s.as_u64()) {
        Some(secs) => Answer::Time { secs, last: g.get("lastSessionEndDate").and_then(|d| d.as_str()).and_then(hex_sources::util::unix_seconds) },
        None => Answer::Nothing,
    }
}

pub fn ea(http: &dyn Http, bearer: &str, slug: &str) -> Answer {
    let vars = serde_json::json!({ "gameSlugs": [slug] }).to_string();
    let ext = format!(r#"{{"persistedQuery":{{"version":1,"sha256Hash":"{EA_HASH}"}}}}"#);
    let url = format!("{}?operationName={EA_QUERY}&variables={}&extensions={}", crate::ea::GATEWAY, urlencode(&vars), urlencode(&ext));
    status(http.get(&url, &[("Authorization", bearer), ("Accept", "application/json")]), |b| parse_ea(b, slug))
}

fn status(r: Result<crate::http::Resp>, parse: impl Fn(&str) -> Answer) -> Answer {
    match r {
        Ok(r) if r.status == 200 => parse(&r.body),
        Ok(r) if r.status == 404 => Answer::Nothing,
        _ => Answer::Stop,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::mock::MockHttp;

    // HAND-WRITTEN answers in the shape Playnite's plugins and Heroic read; no account was ever used.
    const NOW: i64 = 1_800_000_000;

    fn cred() -> Credential {
        Credential { access_token: Some("T".into()), user_id: Some("U".into()), ..Default::default() }
    }

    #[test]
    fn answers_of_the_three_stores() {
        let h = MockHttp::default();
        h.on(EPIC_URL, 200, r#"[{"accountId":"U","artifactId":"Sugar","totalTime":7260},{"artifactId":"Bad","totalTime":null}]"#);
        let t = epic(&h, &cred(), NOW).unwrap();
        assert_eq!((t.len(), t["Sugar"].secs), (1, 7260));
        assert!(h.full_urls.lock().unwrap()[0].ends_with("/playtime/account/U/all"));
        h.on("https://gameplay.gog.com/games/1/users/U/sessions", 200, r#"{"time_sum":90}"#);
        h.on("https://gameplay.gog.com/games/2/users/U/sessions", 404, "");
        h.on("https://gameplay.gog.com/games/3/users/U/sessions", 429, "");
        assert_eq!(gog(&h, &cred(), "1"), Answer::Time { secs: 5400, last: None });
        assert_eq!((gog(&h, &cred(), "2"), gog(&h, &cred(), "3")), (Answer::Nothing, Answer::Stop));
        let ea =
            r#"{"data":{"me":{"recentGames":{"items":[{"gameSlug":"skate","lastSessionEndDate":"2026-12-01T10:00:00.000Z","totalPlayTimeSeconds":600}]}}}}"#;
        assert_eq!(parse_ea(ea, "skate"), Answer::Time { secs: 600, last: Some(1_796_119_200) });
        assert_eq!(parse_ea(ea, "other"), Answer::Nothing);
        assert_eq!(parse_ea(r#"{"errors":[{"message":"PersistedQueryNotFound"}]}"#, "skate"), Answer::Stop);
    }

    #[test]
    fn a_sync_asks_for_a_few_games_and_stops_when_refused() {
        let owned: Vec<String> = (0..100).map(|i| format!("{i:03}")).collect();
        let recent = BTreeSet::from(["099".to_string()]);
        let mut t = Times::new();
        let mut asked = Vec::new();
        let mut yes = |id: &str| {
            asked.push(id.to_string());
            Answer::Time { secs: 60, last: None }
        };
        refresh(&mut t, &owned, &recent, NOW, &mut yes);
        refresh(&mut t, &owned, &recent, NOW + 7200, &mut yes);
        assert_eq!((asked.len(), asked[0].as_str(), asked[PER_SYNC].as_str(), t.len()), (2 * PER_SYNC, "099", "099", 2 * PER_SYNC - 1));
        // refused at the second game: the known numbers stay
        let mut n = 0;
        refresh(&mut t, &owned, &recent, NOW + 90_000, |_| {
            n += 1;
            if n == 1 {
                Answer::Nothing
            } else {
                Answer::Stop
            }
        });
        assert_eq!((n, t["099"].secs, t["000"].secs), (2, 0, 60));
    }
}
