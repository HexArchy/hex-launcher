//! `hexaddon.json`: parsing and validation. Anything that does not validate is refused as a whole, with the field that is wrong.

use crate::perms::Permission;
use crate::schema::SettingField;
use crate::semver::Version;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const MANIFEST_FILE: &str = "hexaddon.json";
const MAX_MANIFEST: usize = 64 * 1024;
const MAX_ITEMS: usize = 8;
const MAX_SETTINGS: usize = 24;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{field}: {message}")]
pub struct ManifestError {
    pub field: String,
    pub message: String,
}

fn bad<T>(field: &str, message: &str) -> Result<T, ManifestError> {
    Err(ManifestError { field: field.into(), message: message.into() })
}

/// A human string: plain, or per language (`{"ru": "...", "en": "..."}`; the UI falls back to `en`, then to any).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Text {
    Plain(String),
    Map(BTreeMap<String, String>),
}

impl Text {
    pub fn plain(s: &str) -> Text {
        Text::Plain(s.to_string())
    }

    /// Text for a language code, falling back to `en` and then to any entry.
    pub fn resolve(&self, lang: &str) -> &str {
        match self {
            Text::Plain(s) => s,
            Text::Map(m) => m.get(lang).or_else(|| m.get("en")).or_else(|| m.values().next()).map(String::as_str).unwrap_or(""),
        }
    }

    pub(crate) fn strings(&self) -> Vec<&str> {
        match self {
            Text::Plain(s) => vec![s],
            Text::Map(m) => m.values().map(String::as_str).collect(),
        }
    }

    pub(crate) fn check(&self, field: &str, max: usize, required: bool) -> Result<(), ManifestError> {
        if let Text::Map(m) = self {
            if m.len() > 8 || m.keys().any(|k| k.len() < 2 || k.len() > 5 || !k.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-')) {
                return bad(field, "language keys must be codes like ru / en");
            }
        }
        let all = self.strings();
        if required && (all.is_empty() || all.iter().any(|s| s.trim().is_empty())) {
            return bad(field, "must not be empty");
        }
        if all.iter().any(|s| s.chars().count() > max || s.chars().any(|c| c.is_control())) {
            return bad(field, &format!("at most {max} characters, no control characters"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Manifest {
    /// Reverse-dns, lower case: `dev.example.random-game`.
    pub id: String,
    pub name: Text,
    pub version: String,
    pub api_version: u32,
    pub author: String,
    #[serde(default = "empty_text")]
    pub description: Text,
    /// Package-relative image (png / jpg / webp).
    #[serde(default)]
    pub icon: Option<String>,
    /// Package-relative script. Required when the addon contributes anything that needs code.
    #[serde(default)]
    pub entry: Option<String>,
    #[serde(default)]
    pub permissions: Vec<String>,
    #[serde(default)]
    pub contributes: Contributes,
}

fn empty_text() -> Text {
    Text::Plain(String::new())
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Contributes {
    #[serde(default)]
    pub home_sections: Vec<Titled>,
    #[serde(default)]
    pub game_actions: Vec<Titled>,
    #[serde(default)]
    pub library_sources: Vec<Titled>,
    #[serde(default)]
    pub themes: Vec<ThemeDef>,
    /// Declarative settings page: Hex draws it; the addon never supplies markup.
    #[serde(default)]
    pub settings: Vec<SettingField>,
}

/// A section / action / source: `{ "id": "random", "title": "..." }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Titled {
    pub id: String,
    pub title: Text,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThemeDef {
    pub id: String,
    pub name: Text,
    pub vars: BTreeMap<String, String>,
}

/// `[a-z0-9]` labels with `-` inside, at least two labels: `dev.example.thing`.
pub fn valid_id(id: &str) -> bool {
    if id.len() < 5 || id.len() > 64 || id.starts_with("__") {
        return false;
    }
    let labels: Vec<&str> = id.split('.').collect();
    labels.len() >= 2
        && labels.iter().all(|l| {
            !l.is_empty() && l.len() <= 32 && !l.starts_with('-') && !l.ends_with('-') && l.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}

/// Ids of sections, actions, themes, settings keys...: `[a-z0-9_-]{1,32}`.
pub fn valid_item_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 32 && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

/// A path inside the package: relative, `/` separated, no `..`, no hidden or empty parts, no drive letters.
pub fn safe_rel_path(p: &str) -> bool {
    if p.is_empty() || p.len() > 120 || p.starts_with('/') || p.contains('\\') || p.contains(':') || p.chars().any(|c| c.is_control()) {
        return false;
    }
    p.split('/').all(|c| !c.is_empty() && c != "." && c != ".." && !c.starts_with('.') && !c.ends_with('.') && !c.ends_with(' '))
}

pub fn ext_of(p: &str) -> String {
    p.rsplit('.').next().filter(|e| *e != p).unwrap_or("").to_ascii_lowercase()
}

pub const IMAGE_EXTS: [&str; 4] = ["png", "jpg", "jpeg", "webp"];

pub fn is_image_path(p: &str) -> bool {
    safe_rel_path(p) && IMAGE_EXTS.contains(&ext_of(p).as_str())
}

impl Manifest {
    /// Parses and validates `hexaddon.json`.
    pub fn parse(json: &str) -> Result<Manifest, ManifestError> {
        if json.len() > MAX_MANIFEST {
            return bad("manifest", "too large");
        }
        let m: Manifest = serde_json::from_str(json.trim_start_matches('\u{feff}')).map_err(|e| ManifestError { field: "manifest".into(), message: e.to_string() })?;
        m.validate()?;
        Ok(m)
    }

    pub fn validate(&self) -> Result<(), ManifestError> {
        if !valid_id(&self.id) {
            return bad("id", "reverse-dns, lower case, like dev.example.my-addon");
        }
        self.name.check("name", 48, true)?;
        self.description.check("description", 240, false)?;
        if Version::parse(&self.version).is_none() {
            return bad("version", "semantic version like 1.2.3");
        }
        if self.api_version == 0 {
            return bad("apiVersion", "must be 1 or more");
        }
        if self.api_version > crate::API_VERSION {
            return bad("apiVersion", &format!("needs a newer Hex Launcher (API {}, this one has {})", self.api_version, crate::API_VERSION));
        }
        let author = self.author.trim();
        if author.is_empty() || author.chars().count() > 64 || author.chars().any(|c| c.is_control()) {
            return bad("author", "1 to 64 characters");
        }
        if let Some(i) = &self.icon {
            if !is_image_path(i) {
                return bad("icon", "a png / jpg / webp file inside the package");
            }
        }
        if let Some(e) = &self.entry {
            if !safe_rel_path(e) || ext_of(e) != "js" {
                return bad("entry", "a .js file inside the package");
            }
        }
        if self.permissions.len() > 16 {
            return bad("permissions", "at most 16");
        }
        let mut perms = BTreeSet::new();
        for p in &self.permissions {
            match Permission::parse(p) {
                Some(x) => {
                    if !perms.insert(x) {
                        return bad("permissions", &format!("{p} listed twice"));
                    }
                }
                None => return bad("permissions", &format!("unknown permission {p:?}")),
            }
        }
        let c = &self.contributes;
        let needs_code = !c.home_sections.is_empty() || !c.game_actions.is_empty() || !c.library_sources.is_empty();
        if needs_code && self.entry.is_none() {
            return bad("entry", "required when the addon contributes home sections, game actions or library sources");
        }
        let need = |cond: bool, field: &str, p: Permission| -> Result<(), ManifestError> {
            if cond && !perms.contains(&p) {
                return bad("permissions", &format!("{p} is required by {field}"));
            }
            Ok(())
        };
        need(!c.home_sections.is_empty(), "contributes.homeSections", Permission::HomeSections)?;
        need(!c.game_actions.is_empty(), "contributes.gameActions", Permission::GameActions)?;
        need(!c.library_sources.is_empty(), "contributes.librarySources", Permission::LibrarySource)?;
        need(!c.themes.is_empty(), "contributes.themes", Permission::Theme)?;
        for (field, list) in [("contributes.homeSections", &c.home_sections), ("contributes.gameActions", &c.game_actions), ("contributes.librarySources", &c.library_sources)] {
            if list.len() > MAX_ITEMS {
                return bad(field, &format!("at most {MAX_ITEMS}"));
            }
            let mut seen = BTreeSet::new();
            for it in list {
                if !valid_item_id(&it.id) || !seen.insert(&it.id) {
                    return bad(field, &format!("id {:?}: unique, a-z 0-9 _ -, up to 32", it.id));
                }
                it.title.check(&format!("{field}.{}.title", it.id), 48, true)?;
            }
        }
        if c.themes.len() > MAX_ITEMS {
            return bad("contributes.themes", &format!("at most {MAX_ITEMS}"));
        }
        let mut seen = BTreeSet::new();
        for th in &c.themes {
            if !valid_item_id(&th.id) || !seen.insert(&th.id) {
                return bad("contributes.themes", &format!("id {:?}: unique, a-z 0-9 _ -, up to 32", th.id));
            }
            th.name.check(&format!("contributes.themes.{}.name", th.id), 32, true)?;
            crate::theme::validate_vars(&th.vars).map_err(|e| ManifestError { field: format!("contributes.themes.{}.vars", th.id), message: e })?;
        }
        if c.settings.len() > MAX_SETTINGS {
            return bad("contributes.settings", &format!("at most {MAX_SETTINGS}"));
        }
        let mut seen = BTreeSet::new();
        for f in &c.settings {
            if !seen.insert(&f.key) {
                return bad("contributes.settings", &format!("key {:?} twice", f.key));
            }
            f.validate().map_err(|e| ManifestError { field: format!("contributes.settings.{}", f.key), message: e })?;
        }
        Ok(())
    }

    /// The declared permissions, parsed (a validated manifest has no unknown ones).
    pub fn declared(&self) -> Vec<Permission> {
        self.permissions.iter().filter_map(|p| Permission::parse(p)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OK: &str = r#"{ "id": "dev.example.random", "name": "Random", "version": "1.0.0", "apiVersion": 1, "author": "Me",
        "entry": "main.js", "permissions": ["home.sections", "games.read"],
        "contributes": { "homeSections": [{ "id": "pick", "title": { "ru": "Случайная", "en": "Random" } }] } }"#;

    fn with(edit: impl Fn(&mut serde_json::Value)) -> Result<Manifest, ManifestError> {
        let mut v: serde_json::Value = serde_json::from_str(OK).unwrap();
        edit(&mut v);
        Manifest::parse(&v.to_string())
    }

    #[test]
    fn valid_manifest() {
        let m = Manifest::parse(OK).unwrap();
        assert_eq!(m.id, "dev.example.random");
        assert_eq!(m.contributes.home_sections[0].title.resolve("ru"), "Случайная");
        assert_eq!(m.contributes.home_sections[0].title.resolve("de"), "Random");
        assert_eq!(m.declared().len(), 2);
    }

    #[test]
    fn ids() {
        assert!(valid_id("dev.example.thing"));
        assert!(valid_id("a1.b-2"));
        for s in ["thing", "Dev.Example", "dev..x", ".dev.x", "dev.x.", "dev.-x", "dev.x_y", "__rt.x", "a.b", &format!("{}.x", "a".repeat(70))] {
            assert!(!valid_id(s), "{s}");
        }
        assert!(with(|v| v["id"] = "Bad Id".into()).is_err());
    }

    #[test]
    fn versions_and_api() {
        assert!(with(|v| v["version"] = "1.0".into()).is_err());
        assert!(with(|v| v["apiVersion"] = 0.into()).is_err());
        let e = with(|v| v["apiVersion"] = 2.into()).unwrap_err();
        assert_eq!(e.field, "apiVersion");
        assert!(e.message.contains("newer"));
    }

    #[test]
    fn paths() {
        for p in ["main.js", "js/main.js", "img/a.png"] {
            assert!(safe_rel_path(p), "{p}");
        }
        for p in ["", "/a.js", "../a.js", "a/../b.js", "a\\b.js", "C:/a.js", "a//b.js", ".hidden/a.js", "a/.b.js", "a.js.", "a b.js ", "http://x/a.js"] {
            assert!(!safe_rel_path(p), "{p}");
        }
        assert!(with(|v| v["entry"] = "../evil.js".into()).is_err());
        assert!(with(|v| v["entry"] = "main.exe".into()).is_err());
        assert!(with(|v| v["icon"] = "icon.svg".into()).is_err());
        assert!(with(|v| v["icon"] = "icon.png".into()).is_ok());
    }

    #[test]
    fn permissions_must_be_known_unique_and_cover_contributions() {
        assert!(with(|v| v["permissions"] = serde_json::json!(["root"])).is_err());
        assert!(with(|v| v["permissions"] = serde_json::json!(["games.read", "games.read", "home.sections"])).is_err());
        let e = with(|v| v["permissions"] = serde_json::json!(["games.read"])).unwrap_err();
        assert!(e.message.contains("home.sections"), "{e}");
        assert!(with(|v| v["permissions"] = serde_json::json!(["home.sections", "net:127.0.0.1"])).is_err());
    }

    #[test]
    fn code_contributions_need_an_entry() {
        assert!(with(|v| { v.as_object_mut().unwrap().remove("entry"); }).is_err());
    }

    #[test]
    fn unknown_fields_and_bad_json_are_refused() {
        assert!(with(|v| v["exec"] = "calc.exe".into()).is_err());
        assert!(Manifest::parse("{").is_err());
        assert!(Manifest::parse(&"x".repeat(70_000)).is_err());
        assert!(with(|v| v["name"] = "".into()).is_err());
        assert!(with(|v| v["name"] = "a\u{0}b".into()).is_err());
        assert!(with(|v| v["name"] = serde_json::json!({"xx yy zz": "a"})).is_err());
    }

    #[test]
    fn duplicate_item_ids() {
        let e = with(|v| {
            v["contributes"]["homeSections"] = serde_json::json!([{"id":"a","title":"A"},{"id":"a","title":"B"}]);
        });
        assert!(e.is_err());
    }
}
