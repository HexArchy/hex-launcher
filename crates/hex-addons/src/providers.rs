//! Integration providers. Every store integration of the launcher (Steam, Epic, EA, GOG, Ubisoft, Battle.net, Xbox, Hydra) is a *provider*
//! with a fixed list of capabilities. An addon may declare `overrides: ["ea"]` (plus the permission `override:ea` and
//! `contributes.provider`) and then, once the user has explicitly switched the override on, answers for those capabilities instead of the
//! built-in code. The built-in provider is never removed: the user can switch back at any time, and the host falls back to it on its own
//! when the addon fails or times out. This file holds the static facts (ids, capabilities) and the sanitisers for what a provider returns;
//! the routing state lives in `host.rs`.

use crate::content::{clean_text, sanitize_launch, Launch};
use crate::manifest::is_image_path;
use serde::Serialize;
use serde_json::Value;

/// What an integration can do. Only the first four can be taken over by an addon in API 1 (the rest is planned, see docs/addons.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Capability {
    Library,
    Launch,
    Install,
    Uninstall,
    SignIn,
    Art,
    Friends,
    Achievements,
    StoreData,
}

impl Capability {
    pub const ALL: [Capability; 9] = [
        Capability::Library,
        Capability::Launch,
        Capability::Install,
        Capability::Uninstall,
        Capability::SignIn,
        Capability::Art,
        Capability::Friends,
        Capability::Achievements,
        Capability::StoreData,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Capability::Library => "library",
            Capability::Launch => "launch",
            Capability::Install => "install",
            Capability::Uninstall => "uninstall",
            Capability::SignIn => "signIn",
            Capability::Art => "art",
            Capability::Friends => "friends",
            Capability::Achievements => "achievements",
            Capability::StoreData => "storeData",
        }
    }

    pub fn parse(s: &str) -> Option<Capability> {
        Capability::ALL.iter().copied().find(|c| c.key() == s)
    }

    /// Can an addon take this capability over in this API version?
    pub fn overridable(self) -> bool {
        matches!(self, Capability::Library | Capability::Launch | Capability::Art | Capability::StoreData)
    }

    /// The handler the host calls in the addon.
    pub fn handler(self) -> Option<&'static str> {
        Some(match self {
            Capability::Library => "provider.library",
            Capability::Launch => "provider.launch",
            Capability::Art => "provider.art",
            Capability::StoreData => "provider.storeData",
            _ => return None,
        })
    }
}

pub struct Builtin {
    pub id: &'static str,
    pub name: &'static str,
    /// What the built-in code of this integration offers (an addon can only take over a subset of it).
    pub caps: &'static [Capability],
}

/// The built-in integrations, registered as providers.
pub use table::BUILTIN;

mod table {
    use super::{Builtin, Capability::*};

    pub const BUILTIN: [Builtin; 8] = [
        Builtin { id: "steam", name: "Steam", caps: &[Library, Launch, Install, Uninstall, SignIn, Art, Friends, Achievements, StoreData] },
        Builtin { id: "epic", name: "Epic Games", caps: &[Library, Launch, Install, Uninstall, SignIn, Art, StoreData] },
        Builtin { id: "ea", name: "EA", caps: &[Library, Launch, Install, Uninstall, SignIn, Art, Friends] },
        Builtin { id: "gog", name: "GOG", caps: &[Library, Launch, Install, Uninstall, SignIn, Art, Friends, Achievements, StoreData] },
        Builtin { id: "ubisoft", name: "Ubisoft", caps: &[Library, Launch, Install, Uninstall, SignIn, Art] },
        Builtin { id: "battlenet", name: "Battle.net", caps: &[Library, Launch, Install, SignIn, Art] },
        Builtin { id: "xbox", name: "Xbox", caps: &[Library, Launch, SignIn, Art, Friends, Achievements] },
        Builtin { id: "hydra", name: "Hydra", caps: &[Library, Launch, Install, Art, StoreData] },
    ];
}

pub fn builtin(id: &str) -> Option<&'static Builtin> {
    BUILTIN.iter().find(|b| b.id == id)
}

pub fn is_builtin(id: &str) -> bool {
    builtin(id).is_some()
}

/// `contributes.provider`: what the addon answers for the integrations it overrides.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProviderDecl {
    /// `library`, `launch`, `art`, `storeData` (the capabilities that can be taken over in API 1).
    pub capabilities: Vec<String>,
}

impl ProviderDecl {
    pub fn caps(&self) -> Vec<Capability> {
        self.capabilities.iter().filter_map(|c| Capability::parse(c)).collect()
    }

    /// Checked against every integration the addon overrides.
    pub fn validate(&self, overrides: &[String]) -> Result<(), String> {
        if self.capabilities.is_empty() || self.capabilities.len() > Capability::ALL.len() {
            return Err("at least one capability".into());
        }
        let mut seen = Vec::new();
        for c in &self.capabilities {
            let cap = Capability::parse(c).ok_or_else(|| format!("unknown capability {c:?}"))?;
            if !cap.overridable() {
                return Err(format!("capability {c:?} cannot be taken over by an addon yet (planned)"));
            }
            if seen.contains(&cap) {
                return Err(format!("{c} listed twice"));
            }
            seen.push(cap);
            for o in overrides {
                if !builtin(o).is_some_and(|b| b.caps.contains(&cap)) {
                    return Err(format!("{o} has no {c} capability"));
                }
            }
        }
        Ok(())
    }
}

// ---- what a provider returns, reduced to safe data

pub const MAX_PROVIDER_GAMES: usize = 1000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderGame {
    pub id: String,
    pub title: String,
    pub installed: bool,
    pub subtitle: Option<String>,
    pub art: ArtSet,
    pub launch: Option<Launch>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtSet {
    pub cover: Option<String>,
    pub square: Option<String>,
    pub hero: Option<String>,
    pub logo: Option<String>,
    pub icon: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreItem {
    pub id: String,
    pub title: String,
    pub url: Option<String>,
    pub art: Option<String>,
    /// ISO 4217-like code (`EUR`, `RUB`), only with a price.
    pub currency: Option<String>,
    pub price: Option<f64>,
    pub regular: Option<f64>,
    /// Whole percent, computed by the host from `price` and `regular` (never taken from the addon).
    pub discount: Option<u8>,
}

fn key_ok(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b':' | b'-'))
}

pub(crate) fn art_ok(s: &str) -> bool {
    if let Some(rest) = s.strip_prefix("data:image/") {
        let Some((kind, b64)) = rest.split_once(";base64,") else { return false };
        return ["png", "jpeg", "webp", "gif"].contains(&kind)
            && b64.len() <= crate::content::MAX_DATA_ART
            && b64.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='));
    }
    is_image_path(s)
}

fn art_field(o: &serde_json::Map<String, Value>, k: &str) -> Option<String> {
    o.get(k).and_then(Value::as_str).filter(|a| art_ok(a)).map(str::to_string)
}

pub fn sanitize_art(v: &Value) -> ArtSet {
    let Some(o) = v.as_object() else { return ArtSet::default() };
    ArtSet { cover: art_field(o, "cover"), square: art_field(o, "square"), hero: art_field(o, "hero"), logo: art_field(o, "logo"), icon: art_field(o, "icon") }
}

/// A provider's library: `{ items: [{ id, title, installed?, subtitle?, art?: {cover, ...}, launch? }] }` (or a bare array).
pub fn sanitize_games(v: &Value, allow_exe: bool) -> Vec<ProviderGame> {
    let arr = match v {
        Value::Array(a) => a,
        Value::Object(o) => match o.get("items") {
            Some(Value::Array(a)) => a,
            _ => return Vec::new(),
        },
        _ => return Vec::new(),
    };
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for x in arr.iter().take(MAX_PROVIDER_GAMES * 2) {
        let Some(o) = x.as_object() else { continue };
        let Some(id) = o.get("id").and_then(Value::as_str).filter(|s| key_ok(s)) else { continue };
        let Some(title) = o.get("title").and_then(|t| clean_text(t, crate::content::MAX_TITLE)) else { continue };
        if !seen.insert(id.to_string()) {
            continue;
        }
        let art = match o.get("art") {
            Some(a @ Value::Object(_)) => sanitize_art(a),
            Some(Value::String(s)) if art_ok(s) => ArtSet { cover: Some(s.clone()), ..Default::default() },
            _ => ArtSet::default(),
        };
        out.push(ProviderGame {
            id: id.to_string(),
            title,
            installed: o.get("installed").and_then(Value::as_bool).unwrap_or(false),
            subtitle: o.get("subtitle").and_then(|s| clean_text(s, crate::content::MAX_SUBTITLE)),
            art,

            launch: o.get("launch").and_then(|l| sanitize_launch(l, allow_exe)),
        });
        if out.len() >= MAX_PROVIDER_GAMES {
            break;
        }
    }
    out
}

/// `provider.launch` answer: `{ launch: { url } | { exe, args } }`. The host starts it; the addon never does.
pub fn sanitize_launch_answer(v: &Value, allow_exe: bool) -> Option<Launch> {
    sanitize_launch(v.get("launch")?, allow_exe)
}

fn money(v: Option<&Value>) -> Option<f64> {
    let n = v?.as_f64()?;
    (n.is_finite() && (0.0..=100_000.0).contains(&n)).then(|| (n * 100.0).round() / 100.0)
}

/// Store data: `{ items: [{ id, title, url?, art?, currency?, price?, regular? }] }`, up to 60. The discount is computed here.
pub fn sanitize_store_items(v: &Value) -> Vec<StoreItem> {
    let arr = match v {
        Value::Array(a) => a,
        Value::Object(o) => match o.get("items") {
            Some(Value::Array(a)) => a,
            _ => return Vec::new(),
        },
        _ => return Vec::new(),
    };
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for x in arr.iter().take(120) {
        let Some(o) = x.as_object() else { continue };
        let Some(id) = o.get("id").and_then(Value::as_str).filter(|s| key_ok(s)) else { continue };
        let Some(title) = o.get("title").and_then(|t| clean_text(t, 80)) else { continue };
        if !seen.insert(id.to_string()) {
            continue;
        }
        let currency = o.get("currency").and_then(Value::as_str).filter(|c| c.len() == 3 && c.bytes().all(|b| b.is_ascii_uppercase())).map(str::to_string);
        let price = money(o.get("price")).filter(|_| currency.is_some());
        let regular = money(o.get("regular")).filter(|_| price.is_some());
        let discount = match (price, regular) {
            (Some(p), Some(r)) if r > p && r > 0.0 => Some((((r - p) / r) * 100.0).round().clamp(1.0, 100.0) as u8),
            _ => None,
        };
        let url = o.get("url").and_then(|u| sanitize_launch(&serde_json::json!({ "url": u }), false)).and_then(|l| match l {
            Launch::Url { url } if url.starts_with("https://") => Some(url),
            _ => None,
        });
        out.push(StoreItem {
            id: id.to_string(),
            title,
            url,
            art: art_field(o, "art"),
            currency,
            price,
            regular: regular.filter(|r| price.is_some_and(|p| *r > p)),
            discount,
        });
        if out.len() >= 60 {
            break;
        }
    }
    out
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Metadata {
    pub description: Option<String>,
    pub developer: Option<String>,
    pub publisher: Option<String>,
    pub release: Option<String>,
    pub genres: Vec<String>,
    pub art: ArtSet,
}

/// Metadata for a game page: plain strings only, short, no markup channels.
pub fn sanitize_metadata(v: &Value) -> Metadata {
    let Some(o) = v.as_object() else { return Metadata::default() };
    let t = |k: &str, n: usize| o.get(k).and_then(|x| clean_text(x, n));
    Metadata {
        description: t("description", 1000),
        developer: t("developer", 80),
        publisher: t("publisher", 80),
        release: t("release", 24),
        genres: o.get("genres").and_then(Value::as_array).map(|a| a.iter().filter_map(|g| clean_text(g, 24)).take(8).collect()).unwrap_or_default(),
        art: o.get("art").map(sanitize_art).unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn builtin_providers_are_registered() {
        for id in ["steam", "epic", "ea", "gog", "ubisoft", "battlenet", "xbox", "hydra"] {
            let b = builtin(id).unwrap_or_else(|| panic!("{id}"));
            assert!(b.caps.contains(&Capability::Library) && b.caps.contains(&Capability::Launch), "{id}");
        }
        assert!(!is_builtin("custom") && !is_builtin(""));
    }

    #[test]
    fn declarations_are_checked_against_the_integration() {
        let d = |c: &[&str]| ProviderDecl { capabilities: c.iter().map(|s| s.to_string()).collect() };
        assert!(d(&["library", "launch", "art"]).validate(&["ea".into()]).is_ok());
        assert!(d(&[]).validate(&["ea".into()]).is_err());
        assert!(d(&["library", "library"]).validate(&["ea".into()]).is_err());
        assert!(d(&["nope"]).validate(&["ea".into()]).is_err());
        // planned capabilities are refused, not silently ignored
        assert!(d(&["signIn"]).validate(&["ea".into()]).unwrap_err().contains("planned"));
        // ea has no store data of its own to replace
        assert!(d(&["storeData"]).validate(&["ea".into()]).is_err());
        assert!(d(&["storeData"]).validate(&["epic".into()]).is_ok());
    }

    #[test]
    fn games_art_and_launch_are_reduced() {
        let v = json!({ "items": [
            { "id": "a", "title": "A", "installed": true, "art": { "cover": "img/a.png", "hero": "http://evil/x.png" }, "launch": { "url": "origin2://game/launch?offerIds=1" } },
            { "id": "b", "title": "B", "art": "img/b.png", "launch": { "url": "https://example.com/b" } },
            { "id": "c", "title": "C", "launch": { "exe": "C:\\Games\\c.exe" } },
            { "id": "a", "title": "dup" }, { "id": "bad id", "title": "x" }, { "title": "no id" } ] });
        let g = sanitize_games(&v, false);
        let ids: Vec<&str> = g.iter().map(|x| x.id.as_str()).collect();
        assert_eq!(ids, ["a", "b", "c"]);
        assert!(g[0].installed && g[0].art.cover.as_deref() == Some("img/a.png") && g[0].art.hero.is_none());
        assert!(g[0].launch.is_none(), "unknown url schemes are dropped");
        assert_eq!(g[1].art.cover.as_deref(), Some("img/b.png"));
        assert!(g[2].launch.is_none());
        assert!(sanitize_games(&v, true)[2].launch.is_some());
        assert!(sanitize_launch_answer(&json!({ "launch": { "url": "javascript:alert(1)" } }), true).is_none());
        assert!(sanitize_launch_answer(&json!({ "launch": { "url": "steam://store/1" } }), false).is_some());
    }

    #[test]
    fn store_items_get_a_computed_discount() {
        let v = json!([
            { "id": "x", "title": "X", "currency": "EUR", "price": 7.5, "regular": 15, "url": "https://store.example.com/x" },
            { "id": "y", "title": "Y", "currency": "euro", "price": 3 },
            { "id": "z", "title": "Z", "currency": "USD", "price": -4, "url": "http://insecure.example.com" },
            { "id": "w", "title": "W", "currency": "USD", "price": 5, "regular": 4, "discount": 99 } ]);
        let s = sanitize_store_items(&v);
        assert_eq!(s.len(), 4);
        assert_eq!((s[0].discount, s[0].url.is_some()), (Some(50), true));
        assert!(s[1].price.is_none(), "a price needs a valid currency");
        assert!(s[2].price.is_none() && s[2].url.is_none());
        assert!(s[3].discount.is_none() && s[3].regular.is_none(), "the addon cannot claim a discount");
    }

    #[test]
    fn metadata_is_plain_and_short() {
        let m = sanitize_metadata(
            &json!({ "description": "a\u{0}b".repeat(900), "genres": ["RPG", 5, "x".repeat(60)], "art": { "cover": "data:text/html;base64,AA" } }),
        );
        assert!(m.description.unwrap().chars().count() <= 1000);
        assert_eq!(m.genres.len(), 2);
        assert!(m.art.cover.is_none());
    }
}
