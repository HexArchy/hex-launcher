//! Stores provided by addons (`contributes.stores`, permission `store.provider`): what a store may declare, and the sanitisers for what its
//! handlers answer. The addon never starts, writes or downloads anything through Hex: it says what its own service is doing, and names a
//! launch target that passes the same checks as every other one.

use crate::content::{clean_text, items_of, sanitize_answer, valid_item_key};
use crate::explain::{self, List};
use crate::host::{to_json, AddonHost, ApiError};
use crate::perms::Permission;
use crate::providers::{sanitize_art, ArtSet};
use serde::Serialize;
use serde_json::Value;

pub const CAPABILITIES: [&str; 10] = ["library", "launch", "install", "update", "uninstall", "pause", "cancel", "progress", "move", "driveChoice"];
pub const MAX_GAMES: usize = 1000;
pub const MAX_DOWNLOADS: usize = 50;
/// 100 TB: anything above is a mistake, and staying under 2^53 keeps the numbers exact in JavaScript.
const MAX_BYTES: u64 = 100 * 1_000_000_000_000;

pub fn validate_capabilities(caps: &[String]) -> Result<(), String> {
    for (i, c) in caps.iter().enumerate() {
        if !CAPABILITIES.contains(&c.as_str()) {
            return Err(format!("unknown capability {c:?}; one of: {}", CAPABILITIES.join(", ")));
        }
        if caps[..i].contains(c) {
            return Err(format!("{c} is listed twice"));
        }
    }
    let has = |c: &str| caps.iter().any(|x| x == c);
    if !has("library") {
        return Err("\"library\" is required: without games there is nothing to show".into());
    }
    if !has("install") && !has("update") {
        if let Some(c) = ["pause", "cancel", "progress"].iter().find(|c| has(c)) {
            return Err(format!("{c} makes sense only with install or update"));
        }
    }
    if has("driveChoice") && !has("install") && !has("move") {
        return Err("driveChoice makes sense only with install or move".into());
    }
    Ok(())
}

/// The capability an action of the user needs (`resume` belongs to `pause`).
pub fn action_capability(action: &str) -> Option<&'static str> {
    Some(match action {
        "launch" => "launch",
        "install" => "install",
        "update" => "update",
        "uninstall" => "uninstall",
        "pause" | "resume" => "pause",
        "cancel" => "cancel",
        "move" => "move",
        _ => return None,
    })
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreGame {
    pub id: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub installed: bool,
    pub update_available: bool,
    pub version: Option<String>,
    pub size_bytes: Option<u64>,
    pub art: ArtSet,
}

/// States, kinds and issues carry the wire names of `hex_core::downloads`, so the Downloads screen and addons speak one language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DownloadState {
    Queued,
    Preparing,
    Downloading,
    Paused,
    Verifying,
    Installing,
    Done,
    Failed,
}

pub const KINDS: [&str; 3] = ["install", "update", "move"];
pub const ISSUES: [&str; 10] =
    ["clientMissing", "clientDidNotClose", "unknownFormat", "noSpace", "folderTaken", "writeFailed", "moveFailed", "interrupted", "storeError", "startFailed"];

impl DownloadState {
    pub(crate) const NAMES: [&str; 8] = ["queued", "preparing", "downloading", "paused", "verifying", "installing", "done", "failed"];

    fn parse(s: &str) -> Option<DownloadState> {
        use DownloadState::*;
        Some(match s {
            "queued" => Queued,
            "preparing" => Preparing,
            "downloading" => Downloading,
            "verifying" => Verifying,
            "installing" => Installing,
            "paused" => Paused,
            "done" => Done,
            "failed" => Failed,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreDownload {
    /// Id of the store's game.
    pub game: String,
    pub title: Option<String>,
    pub kind: &'static str,
    pub state: DownloadState,
    pub issue: Option<&'static str>,
    /// The addon's own words about a failure.
    pub error: Option<String>,
    pub bytes_done: Option<u64>,
    pub bytes_total: Option<u64>,
    pub speed_bps: Option<u64>,
    /// Computed here from the numbers above, never taken from the addon.
    pub eta_secs: Option<u64>,
}

fn bytes(v: Option<&Value>) -> Option<u64> {
    let n = v?.as_f64()?;
    (n.is_finite() && n >= 0.0 && n <= MAX_BYTES as f64).then_some(n as u64)
}

/// `store.library`: `{ items: [{ id, title, subtitle?, installed?, updateAvailable?, version?, sizeBytes?, art? }] }` or a bare array.
pub fn sanitize_library(v: &Value) -> Vec<StoreGame> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for o in items_of(v).iter().take(MAX_GAMES * 2).filter_map(Value::as_object) {
        let Some(id) = o.get("id").and_then(Value::as_str).filter(|s| valid_item_key(s)) else { continue };
        let Some(title) = o.get("title").and_then(|t| clean_text(t, crate::content::MAX_TITLE)) else { continue };
        if !seen.insert(id.to_string()) {
            continue;
        }
        let flag = |k: &str| o.get(k).and_then(Value::as_bool).unwrap_or(false);
        out.push(StoreGame {
            id: id.to_string(),
            title,
            subtitle: o.get("subtitle").and_then(|s| clean_text(s, crate::content::MAX_SUBTITLE)),
            installed: flag("installed"),
            update_available: flag("installed") && flag("updateAvailable"),
            version: o.get("version").and_then(|s| clean_text(s, 32)),
            size_bytes: bytes(o.get("sizeBytes")),
            art: match o.get("art") {
                Some(Value::String(s)) => sanitize_art(&serde_json::json!({ "cover": s })),
                Some(a) => sanitize_art(a),
                None => ArtSet::default(),
            },
        });
        if out.len() >= MAX_GAMES {
            break;
        }
    }
    out
}

/// One download without its id: bounded numbers, known words, plain text. `None` without a known state.
pub(crate) fn sanitize_download(o: &serde_json::Map<String, Value>, game: &str) -> Option<StoreDownload> {
    let state = o.get("state").and_then(Value::as_str).and_then(DownloadState::parse)?;
    let word = |k: &str, known: &'static [&'static str]| o.get(k).and_then(Value::as_str).and_then(|s| known.iter().copied().find(|x| *x == s));
    let failed = state == DownloadState::Failed;
    let total = bytes(o.get("bytesTotal")).filter(|t| *t > 0);
    let done = if state == DownloadState::Done && total.is_some() { total } else { bytes(o.get("bytesDone")).map(|d| total.map_or(d, |t| d.min(t))) };
    let speed = bytes(o.get("speedBps")).filter(|_| state == DownloadState::Downloading);
    let eta = match (total, done, speed) {
        (Some(t), Some(d), Some(s)) if s > 0 => Some((t - d).div_ceil(s)).filter(|e| *e <= 30 * 86_400),
        _ => None,
    };
    Some(StoreDownload {
        game: game.to_string(),
        title: o.get("title").and_then(|t| clean_text(t, crate::content::MAX_TITLE)),
        kind: word("kind", &KINDS).unwrap_or("install"),
        state,
        issue: word("issue", &ISSUES).filter(|_| failed),
        error: o.get("error").and_then(|t| clean_text(t, 160)).filter(|_| failed),
        bytes_done: done,
        bytes_total: total,
        speed_bps: speed,
        eta_secs: eta,
    })
}

/// `store.downloads`: `{ items: [{ game, title?, kind?, state, bytesDone?, bytesTotal?, speedBps?, issue?, error? }] }` or a bare array.
pub fn sanitize_downloads(v: &Value) -> Vec<StoreDownload> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for o in items_of(v).iter().take(MAX_DOWNLOADS * 2).filter_map(Value::as_object) {
        let Some(game) = o.get("game").and_then(Value::as_str).filter(|s| valid_item_key(s)) else { continue };
        let Some(d) = sanitize_download(o, game) else { continue };
        if !seen.insert(game.to_string()) {
            continue;
        }
        out.push(d);
        if out.len() >= MAX_DOWNLOADS {
            break;
        }
    }
    out
}

impl AddonHost {
    /// What a store of an addon answered, reduced to plain data: `library`, `downloads`, or an action of the user (`install`, `pause` ...).
    /// Refused unless the addon is on, holds `store.provider` and declared the capability for this store.
    pub fn store_answer(&self, id: &str, store: &str, kind: &str, value: &Value) -> Result<Value, ApiError> {
        let g = self.lock();
        if !Self::on_and_granted(&g, id)?.contains(&Permission::StoreProvider) {
            return Err(ApiError::new("denied", "permission store.provider is not granted by the user"));
        }
        let def = g.addons.get(id).and_then(|m| m.contributes.stores.iter().find(|s| s.id == store));
        let def = def.ok_or_else(|| ApiError::new("not_found", "the addon has no such store"))?;
        let cap = match kind {
            "library" => "library",
            "downloads" => "progress",
            action => action_capability(action).ok_or_else(|| ApiError::new("bad_params", "unknown kind"))?,
        };
        if !def.capabilities.iter().any(|c| c == cap) {
            return Err(ApiError::new("denied", format!("the store did not declare {cap}")));
        }
        drop(g);
        self.explained(id, &format!("store.{kind}"), |a| match kind {
            "library" => explain::list(List::StoreGames, value, a),
            "downloads" => explain::list(List::Downloads, value, a),
            _ => explain::answer(value, a.policy, a.games_read),
        });
        let g = self.lock();
        Ok(match kind {
            "library" => to_json(&sanitize_library(value)),
            "downloads" => to_json(&sanitize_downloads(value)),
            _ => to_json(&sanitize_answer(value, &Self::policy(&g, id), Self::may_play(&g, id))),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn caps(c: &[&str]) -> Result<(), String> {
        validate_capabilities(&c.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn every_state_has_its_name() {
        for n in DownloadState::NAMES {
            assert_eq!(serde_json::to_value(DownloadState::parse(n).unwrap()).unwrap(), n);
        }
    }

    #[test]
    fn capabilities_must_make_sense() {
        assert!(caps(&["library"]).is_ok());
        assert!(caps(&CAPABILITIES).is_ok());
        assert!(caps(&[]).is_err());
        assert!(caps(&["install"]).is_err());
        assert!(caps(&["library", "pause"]).is_err());
        assert!(caps(&["library", "driveChoice"]).is_err());
        assert!(caps(&["library", "library"]).is_err());
        assert!(caps(&["library", "signIn"]).unwrap_err().contains("one of"));
        assert_eq!(action_capability("resume"), Some("pause"));
        assert_eq!(action_capability("format"), None);
    }

    #[test]
    fn hostile_downloads_are_tamed() {
        let v = json!([
            { "game": "a", "state": "downloading", "bytesDone": 900, "bytesTotal": 100, "speedBps": 10, "etaSecs": -5, "kind": "format", "issue": "noSpace" },
            { "game": "b", "state": "downloading", "bytesDone": -1, "bytesTotal": 1e300, "speedBps": "fast" },
            { "game": "c", "state": "exploded" },
            { "game": "../c", "state": "done" },
            { "game": "d", "state": "paused", "error": "x", "speedBps": 5, "title": "<b>T</b>\u{0}" },
            { "game": "a", "state": "done" },
            { "game": "e", "state": "failed", "error": "no space\n\u{7}", "issue": "noSpace", "kind": "move" },
            "nonsense", null
        ]);
        let d = sanitize_downloads(&v);
        assert_eq!(d.iter().map(|x| x.game.as_str()).collect::<Vec<_>>(), ["a", "b", "d", "e"]);
        assert_eq!((d[0].bytes_done, d[0].eta_secs, d[0].kind, d[0].issue), (Some(100), Some(0), "install", None));
        assert_eq!((d[1].bytes_done, d[1].bytes_total, d[1].speed_bps), (None, None, None));
        assert!(d[2].error.is_none() && d[2].speed_bps.is_none() && d[2].title.as_deref() == Some("<b>T</b>"));
        assert_eq!((d[3].error.as_deref(), d[3].issue, d[3].kind), (Some("no space"), Some("noSpace"), "move"));
        let many: Vec<_> = (0..500).map(|i| json!({ "game": format!("g{i}"), "state": "queued" })).collect();
        assert_eq!(sanitize_downloads(&json!(many)).len(), MAX_DOWNLOADS);
        assert!(sanitize_downloads(&json!({ "items": "x" })).is_empty());
    }

    #[test]
    fn library_is_bounded_and_plain() {
        let v = json!({ "items": [
            { "id": "a", "title": "A", "updateAvailable": true, "art": "https://evil.example.com/x.png", "launch": { "exe": "C:\\x\\y.exe" } },
            { "id": "b", "title": "B", "installed": true, "updateAvailable": true, "sizeBytes": 5e9, "art": { "cover": "img/b.png", "hero": "../h.png" } },
            { "id": "b c", "title": "bad id" }, { "id": "d" } ] });
        let g = sanitize_library(&v);
        assert_eq!(g.len(), 2);
        assert!(!g[0].update_available && g[0].art.cover.is_none(), "no update without an install, no foreign pictures");
        assert!(g[1].update_available && g[1].size_bytes == Some(5_000_000_000) && g[1].art.hero.is_none());
        let many: Vec<_> = (0..3000).map(|i| json!({ "id": format!("g{i}"), "title": "T" })).collect();
        assert_eq!(sanitize_library(&json!(many)).len(), MAX_GAMES);
    }

    #[test]
    fn action_answers_only_open_checked_targets() {
        let answer = |v: Value| sanitize_answer(&v, &Default::default(), false);
        assert!(answer(json!({ "launch": { "url": "file:///C:/x.exe" } })).launch.is_none());
        assert!(answer(json!({ "launch": { "exe": "C:\\Games\\a.exe" } })).launch.is_none());
        assert!(answer(json!({ "launch": { "url": "https://example.com/a" } })).launch.is_some());
        assert_eq!(answer(Value::Null), Default::default());
    }
}
