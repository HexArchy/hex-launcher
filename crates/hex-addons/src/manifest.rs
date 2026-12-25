//! `hexaddon.json`: parsing and validation. Anything that does not validate is refused as a whole, with the field that is wrong.

use crate::perms::Permission;
use crate::providers::ProviderDecl;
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

    /// Text for a language code (`pt` serves `pt-BR` too), falling back to `en` and then to any entry.
    pub fn resolve(&self, lang: &str) -> &str {
        match self {
            Text::Plain(s) => s,
            Text::Map(m) => crate::texts::in_lang(m, lang).or_else(|| m.get("en")).or_else(|| m.values().next()).map(String::as_str).unwrap_or(""),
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
        if all.iter().any(|s| s.chars().count() > max || s.chars().any(|c| c.is_control() || crate::content::is_invisible(c))) {
            return bad(field, &format!("at most {max} characters, no control or invisible characters"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Manifest {
    /// Editor help only (`"$schema": "./hexaddon.schema.json"`).
    #[serde(default, rename = "$schema", skip_serializing)]
    pub schema: Option<String>,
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
    /// Built-in integrations this addon may replace (`["ea"]`). Needs `override:<id>` for each, `contributes.provider`, and the user must switch the override on.
    #[serde(default)]
    pub overrides: Vec<String>,
    #[serde(default)]
    pub contributes: Contributes,
    /// Where Hex may look for new versions: the https address of the update file (API 2, see docs/addons.md, "Updates").
    #[serde(default)]
    pub update_url: Option<String>,
    /// What this version brings, in a few sentences (API 2).
    #[serde(default = "empty_text")]
    pub whats_new: Text,
}

pub const MAX_WHATS_NEW: usize = 400;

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
    /// What the addon answers for the integrations in `overrides`.
    #[serde(default)]
    pub provider: Option<ProviderDecl>,
    /// Declarative panels on the game page (drawn by Hex from the UI kit).
    #[serde(default)]
    pub game_panels: Vec<Titled>,
    /// Store data sources (prices, deals).
    #[serde(default)]
    pub store_sources: Vec<StoreSource>,
    /// Metadata / art providers for game pages.
    #[serde(default)]
    pub metadata: Vec<Titled>,
    #[serde(default)]
    pub wallpapers: Vec<WallpaperDef>,
    /// Code that runs right before / after a game starts.
    #[serde(default)]
    pub launch_hooks: Vec<HookDef>,
    /// Commands, listed on the addon's page.
    #[serde(default)]
    pub commands: Vec<Titled>,
    /// Scheduled background tasks.
    #[serde(default)]
    pub tasks: Vec<TaskDef>,
    /// Stores this addon provides: games, installs, downloads (API 2).
    #[serde(default)]
    pub stores: Vec<StoreDef>,
    /// What the addon wants to be told about: `["game.started"]` (API 2).
    #[serde(default)]
    pub events: Vec<String>,
    /// Language files for `hex.i18n.t`: `{ "ru": "locales/ru.json", "en": "locales/en.json" }`.
    #[serde(default)]
    pub locales: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StoreSource {
    pub id: String,
    pub title: Text,
    /// `deals` (a list) or `prices` (asked with a game title).
    pub kind: String,
}

/// A store the addon provides. `capabilities` says what it can do; Hex shows no button for the rest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StoreDef {
    pub id: String,
    pub name: Text,
    pub capabilities: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WallpaperDef {
    pub id: String,
    pub name: Text,
    /// Package-relative png / jpg / webp.
    pub image: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HookDef {
    pub id: String,
    /// `before` or `after` the game starts.
    pub when: String,
    /// 100..=3000, default 1500. The host stops waiting then (and the launch goes on).
    #[serde(default)]
    pub timeout_ms: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TaskDef {
    pub id: String,
    /// 15..=1440 minutes between runs.
    pub every_minutes: u32,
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

fn event_names() -> String {
    crate::perms::EVENTS.iter().map(|(n, _)| *n).collect::<Vec<_>>().join(", ")
}

/// `[a-z0-9]` labels with `-` inside, at least two labels: `dev.example.thing`.
pub fn valid_id(id: &str) -> bool {
    if id.len() < 5 || id.len() > 64 || id.starts_with("__") {
        return false;
    }
    let labels: Vec<&str> = id.split('.').collect();
    labels.len() >= 2
        && labels.iter().all(|l| {
            !l.is_empty()
                && l.len() <= 32
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}

/// Ids of sections, actions, themes, settings keys...: `[a-z0-9_-]{1,32}`.
pub fn valid_item_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 32 && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

/// A path inside the package that means the same file on Windows, macOS and Linux: relative, `/` separated, no `..`, no hidden or empty
/// parts, no drive letters, none of the names and signs Windows keeps for itself.
pub fn safe_rel_path(p: &str) -> bool {
    let odd = |c: char| c.is_control() || crate::content::is_invisible(c) || matches!(c, '\\' | ':' | '<' | '>' | '|' | '?' | '*' | '"');
    if p.is_empty() || p.len() > 120 || p.chars().any(odd) {
        return false;
    }
    p.split('/').all(|c| !c.is_empty() && !c.starts_with(['.', ' ']) && !c.ends_with(['.', ' ']) && !is_device(c))
}

/// `con.js`, `COM1.png`: devices on Windows, whatever the ending.
fn is_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").trim_end().to_ascii_lowercase();
    ["con", "prn", "aux", "nul", "conin$", "conout$"].contains(&stem.as_str())
        || ["com", "lpt"].iter().any(|d| stem.strip_prefix(d).is_some_and(|n| n.chars().count() == 1 && n.chars().all(|c| "0123456789¹²³".contains(c))))
}

pub fn ext_of(p: &str) -> String {
    p.rsplit('.').next().filter(|e| *e != p).unwrap_or("").to_ascii_lowercase()
}

pub const IMAGE_EXTS: [&str; 4] = ["png", "jpg", "jpeg", "webp"];

pub fn is_image_path(p: &str) -> bool {
    safe_rel_path(p) && IMAGE_EXTS.contains(&ext_of(p).as_str())
}

/// At most `MAX_ITEMS` ids, each a valid item id and none twice.
fn unique_ids<'a>(field: &str, ids: impl ExactSizeIterator<Item = &'a String>) -> Result<(), ManifestError> {
    if ids.len() > MAX_ITEMS {
        return bad(field, &format!("at most {MAX_ITEMS}"));
    }
    let mut seen = BTreeSet::new();
    for id in ids {
        if !valid_item_id(id) || !seen.insert(id) {
            return bad(field, &format!("id {id:?}: unique, a-z 0-9 _ -, up to 32"));
        }
    }
    Ok(())
}

impl Manifest {
    /// Parses and validates `hexaddon.json`.
    pub fn parse(json: &str) -> Result<Manifest, ManifestError> {
        let m = Manifest::read(json)?;
        m.validate()?;
        Ok(m)
    }

    /// Only the shape: whether it makes sense is what [`Manifest::problems`] says.
    pub(crate) fn read(json: &str) -> Result<Manifest, ManifestError> {
        if json.len() > MAX_MANIFEST {
            return bad("manifest", "too large");
        }
        serde_json::from_str(json.trim_start_matches('\u{feff}')).map_err(|e| ManifestError { field: "manifest".into(), message: e.to_string() })
    }

    /// Hex refuses a manifest at its first mistake.
    pub fn validate(&self) -> Result<(), ManifestError> {
        self.problems().into_iter().next().map_or(Ok(()), Err)
    }

    /// Every mistake at once, for the author. A manifest without any is valid.
    pub fn problems(&self) -> Vec<ManifestError> {
        let mut all = Vec::new();
        let mut say = |r: Result<(), ManifestError>| all.extend(r.err());
        if !valid_id(&self.id) {
            say(bad("id", "reverse-dns, lower case, like dev.example.my-addon"));
        }
        say(self.name.check("name", 48, true));
        say(self.description.check("description", 240, false));
        if Version::parse(&self.version).is_none() {
            say(bad("version", "semantic version like 1.2.3"));
        }
        if self.api_version == 0 {
            say(bad("apiVersion", "must be 1 or more"));
        }
        if self.api_version > crate::API_VERSION {
            say(bad("apiVersion", &format!("needs a newer Hex Launcher (API {}, this one has {})", self.api_version, crate::API_VERSION)));
        }
        let author = self.author.trim();
        if author.is_empty() || author.chars().count() > 64 || author.chars().any(|c| c.is_control() || crate::content::is_invisible(c)) {
            say(bad("author", "1 to 64 characters, no control or invisible ones"));
        }
        if let Some(i) = &self.icon {
            if !is_image_path(i) {
                say(bad("icon", "a png / jpg / webp file inside the package"));
            }
        }
        if let Some(e) = &self.entry {
            if !safe_rel_path(e) || ext_of(e) != "js" {
                say(bad("entry", "a .js file inside the package"));
            }
        }
        say(self.whats_new.check("whatsNew", MAX_WHATS_NEW, false));
        if let Some(u) = &self.update_url {
            if let Err(e) = crate::registry::web_host(u) {
                say(bad("updateUrl", &e));
            }
            let name = u.rsplit('/').next().unwrap_or("");
            if !name.ends_with(".json") || !safe_rel_path(name) {
                say(bad("updateUrl", "ends with the name of a .json file, like https://you.github.io/my-addon/update.json"));
            }
        }
        if self.api_version < 2 {
            for (used, field) in [(self.update_url.is_some(), "updateUrl"), (!self.whats_new.strings().iter().all(|s| s.is_empty()), "whatsNew")] {
                if used {
                    say(bad(field, "needs \"apiVersion\": 2"));
                }
            }
        }
        if self.permissions.len() > 16 {
            say(bad("permissions", "at most 16"));
        }
        let mut perms = BTreeSet::new();
        for p in &self.permissions {
            match Permission::parse(p) {
                Some(x) => {
                    if !perms.insert(x) {
                        say(bad("permissions", &format!("{p} listed twice")));
                    }
                }
                None => say(bad("permissions", &format!("unknown permission {p:?}"))),
            }
        }
        let c = &self.contributes;
        let needs_code = !c.home_sections.is_empty()
            || !c.game_actions.is_empty()
            || !c.library_sources.is_empty()
            || !self.overrides.is_empty()
            || !c.game_panels.is_empty()
            || !c.store_sources.is_empty()
            || !c.metadata.is_empty()
            || !c.launch_hooks.is_empty()
            || !c.commands.is_empty()
            || !c.tasks.is_empty()
            || !c.stores.is_empty()
            || !c.events.is_empty();
        if needs_code && self.entry.is_none() {
            say(bad(
                "entry",
                "required when the addon contributes anything that runs code (sections, actions, sources, a provider, panels, hooks, commands, tasks, stores, events)",
            ));
        }
        let need = |cond: bool, field: &str, p: Permission| -> Result<(), ManifestError> {
            if cond && !perms.contains(&p) {
                return bad("permissions", &format!("{p} is required by {field}"));
            }
            Ok(())
        };
        say(need(!c.home_sections.is_empty(), "contributes.homeSections", Permission::HomeSections));
        say(need(!c.game_actions.is_empty(), "contributes.gameActions", Permission::GameActions));
        say(need(!c.library_sources.is_empty(), "contributes.librarySources", Permission::LibrarySource));
        say(need(!c.themes.is_empty(), "contributes.themes", Permission::Theme));
        say(need(!c.game_panels.is_empty(), "contributes.gamePanels", Permission::GamePanels));
        say(need(!c.store_sources.is_empty(), "contributes.storeSources", Permission::StoreData));
        say(need(!c.metadata.is_empty(), "contributes.metadata", Permission::Metadata));
        say(need(!c.metadata.is_empty(), "contributes.metadata (the game is handed over)", Permission::GamesRead));
        say(need(!c.wallpapers.is_empty(), "contributes.wallpapers", Permission::Wallpapers));
        say(need(!c.launch_hooks.is_empty(), "contributes.launchHooks", Permission::LaunchHooks));
        say(need(!c.commands.is_empty(), "contributes.commands", Permission::Commands));
        say(need(!c.tasks.is_empty(), "contributes.tasks", Permission::Background));
        say(need(!c.stores.is_empty(), "contributes.stores", Permission::StoreProvider));
        for e in &c.events {
            match crate::perms::event_need(e) {
                Some(p) => say(need(true, &format!("the event {e}"), p)),
                None => say(bad("contributes.events", &format!("unknown event {e:?}; one of: {}", event_names()))),
            }
        }
        say(need(perms.contains(&Permission::GamesActivity), "games.activity", Permission::GamesRead));
        if let Some(p) = perms.iter().find(|p| p.since() > self.api_version) {
            say(bad("apiVersion", &format!("{p} needs \"apiVersion\": {}", p.since())));
        }
        self.check_overrides(&perms, &mut say);
        for (field, list) in [
            ("contributes.homeSections", &c.home_sections),
            ("contributes.gameActions", &c.game_actions),
            ("contributes.librarySources", &c.library_sources),
            ("contributes.gamePanels", &c.game_panels),
            ("contributes.metadata", &c.metadata),
            ("contributes.commands", &c.commands),
        ] {
            say(unique_ids(field, list.iter().map(|it| &it.id)));
            for it in list {
                say(it.title.check(&format!("{field}.{}.title", it.id), 48, true));
            }
        }
        say(unique_ids("contributes.themes", c.themes.iter().map(|t| &t.id)));
        for th in &c.themes {
            say(th.name.check(&format!("contributes.themes.{}.name", th.id), 32, true));
            say(crate::theme::validate_vars(&th.vars).map_err(|e| ManifestError { field: format!("contributes.themes.{}.vars", th.id), message: e }));
        }
        self.check_rich(&mut say);
        if c.settings.len() > MAX_SETTINGS {
            say(bad("contributes.settings", &format!("at most {MAX_SETTINGS}")));
        }
        let mut seen = BTreeSet::new();
        for f in &c.settings {
            if !seen.insert(&f.key) {
                say(bad("contributes.settings", &format!("key {:?} twice", f.key)));
            }
            say(f.validate().map_err(|e| ManifestError { field: format!("contributes.settings.{}", f.key), message: e }));
        }
        all
    }

    fn check_overrides(&self, perms: &BTreeSet<Permission>, say: &mut impl FnMut(Result<(), ManifestError>)) {
        let c = &self.contributes;
        if self.overrides.len() > 4 {
            say(bad("overrides", "at most 4 integrations"));
        }
        let mut seen = BTreeSet::new();
        for o in &self.overrides {
            if !crate::providers::is_builtin(o) {
                say(bad("overrides", &format!("{o:?} is not a built-in integration")));
            }
            if !seen.insert(o) {
                say(bad("overrides", &format!("{o} listed twice")));
            }
            if !perms.contains(&Permission::Override(o.clone())) {
                say(bad("permissions", &format!("override:{o} is required by overrides")));
            }
        }
        match (&c.provider, self.overrides.is_empty()) {
            (None, true) => {}
            (None, false) => say(bad("contributes.provider", "required when the addon overrides an integration")),
            (Some(_), true) => say(bad("overrides", "contributes.provider needs overrides (the integrations it replaces)")),
            (Some(p), false) => say(p.validate(&self.overrides).map_err(|e| ManifestError { field: "contributes.provider".into(), message: e })),
        }
        for p in perms {
            if let Permission::Override(id) = p {
                if !self.overrides.contains(id) {
                    say(bad("permissions", &format!("override:{id} without overrides: [\"{id}\"]")));
                }
            }
        }
    }

    fn check_rich(&self, say: &mut impl FnMut(Result<(), ManifestError>)) {
        let c = &self.contributes;
        say(unique_ids("contributes.storeSources", c.store_sources.iter().map(|s| &s.id)));
        say(unique_ids("contributes.wallpapers", c.wallpapers.iter().map(|s| &s.id)));
        say(unique_ids("contributes.launchHooks", c.launch_hooks.iter().map(|s| &s.id)));
        say(unique_ids("contributes.tasks", c.tasks.iter().map(|s| &s.id)));
        say(unique_ids("contributes.stores", c.stores.iter().map(|s| &s.id)));
        for s in &c.stores {
            say(s.name.check(&format!("contributes.stores.{}.name", s.id), 32, true));
            say(crate::store::validate_capabilities(&s.capabilities)
                .map_err(|e| ManifestError { field: format!("contributes.stores.{}.capabilities", s.id), message: e }));
        }
        if c.events.iter().collect::<BTreeSet<_>>().len() != c.events.len() {
            say(bad("contributes.events", "an event is listed twice"));
        }
        for s in &c.store_sources {
            say(s.title.check(&format!("contributes.storeSources.{}.title", s.id), 48, true));
            if s.kind != "deals" && s.kind != "prices" {
                say(bad("contributes.storeSources", "kind: deals or prices"));
            }
        }
        for w in &c.wallpapers {
            say(w.name.check(&format!("contributes.wallpapers.{}.name", w.id), 48, true));
            if !is_image_path(&w.image) {
                say(bad("contributes.wallpapers", "image: a png / jpg / webp file inside the package"));
            }
        }
        for h in &c.launch_hooks {
            if h.when != "before" && h.when != "after" {
                say(bad("contributes.launchHooks", "when: before or after"));
            }
            if h.timeout_ms.is_some_and(|t| !(100..=3000).contains(&t)) {
                say(bad("contributes.launchHooks", "timeoutMs: 100 to 3000"));
            }
        }
        for t in &c.tasks {
            if !(15..=1440).contains(&t.every_minutes) {
                say(bad("contributes.tasks", "everyMinutes: 15 to 1440"));
            }
        }
        if c.locales.len() > 8 {
            say(bad("contributes.locales", "at most 8 languages"));
        }
        for (lang, path) in &c.locales {
            if lang.len() < 2 || lang.len() > 5 || !lang.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-') {
                say(bad("contributes.locales", "language keys must be codes like ru / en"));
            }
            if !safe_rel_path(path) || ext_of(path) != "json" {
                say(bad("contributes.locales", "a .json file inside the package"));
            }
        }
    }

    /// The declared permissions, parsed (a validated manifest has no unknown ones).
    /// The host Hex asks for new versions.
    pub fn update_host(&self) -> Option<String> {
        self.update_url.as_deref().and_then(|u| crate::registry::web_host(u).ok())
    }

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
        let e = with(|v| v["apiVersion"] = 99.into()).unwrap_err();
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
        assert!(with(|v| {
            v.as_object_mut().unwrap().remove("entry");
        })
        .is_err());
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

    fn with_ea(edit: impl Fn(&mut serde_json::Value)) -> Result<Manifest, ManifestError> {
        let mut v = serde_json::json!({ "id": "dev.example.ea-fix", "name": "EA fix", "version": "1.0.0", "apiVersion": 1, "author": "Me",
            "entry": "main.js", "overrides": ["ea"], "permissions": ["override:ea"],
            "contributes": { "provider": { "capabilities": ["library", "launch", "art"] } } });
        edit(&mut v);
        Manifest::parse(&v.to_string())
    }

    #[test]
    fn overrides_need_the_permission_and_a_provider_declaration() {
        assert!(with_ea(|_| {}).is_ok());
        assert!(with_ea(|v| v["permissions"] = serde_json::json!([])).is_err(), "no override:ea permission");
        assert!(with_ea(|v| {
            v["contributes"].as_object_mut().unwrap().remove("provider");
        })
        .is_err());
        assert!(with_ea(|v| v["overrides"] = serde_json::json!(["nope"])).is_err());
        assert!(with_ea(|v| v["overrides"] = serde_json::json!(["ea", "ea"])).is_err());
        assert!(with_ea(|v| v["overrides"] = serde_json::json!([])).is_err(), "permission and provider without overrides");
        assert!(
            with_ea(|v| {
                v["overrides"] = serde_json::json!([]);
                v["permissions"] = serde_json::json!([]);
            })
            .is_err(),
            "provider without overrides"
        );
        assert!(with_ea(|v| v["contributes"]["provider"]["capabilities"] = serde_json::json!(["signIn"])).is_err());
        assert!(with_ea(|v| v["contributes"]["provider"]["capabilities"] = serde_json::json!(["storeData"])).is_err());
        assert!(
            with_ea(|v| {
                v["permissions"] = serde_json::json!(["override:ea", "override:gog"]);
            })
            .is_err(),
            "permission for something it does not override"
        );
        assert!(Permission::parse("override:custom").is_none());
        assert_eq!(Permission::parse("override:ea").unwrap().risk(), crate::perms::Risk::High);
    }

    #[test]
    fn rich_contributions_are_validated() {
        let ok = |extra: serde_json::Value, perms: serde_json::Value| {
            with(move |v| {
                v["permissions"] = perms.clone();
                for (k, x) in extra.as_object().unwrap() {
                    v["contributes"][k] = x.clone();
                }
                v["contributes"].as_object_mut().unwrap().remove("homeSections");
            })
        };
        use serde_json::json;
        assert!(ok(json!({ "gamePanels": [{ "id": "p", "title": "P" }] }), json!(["game.panels"])).is_ok());
        assert!(ok(json!({ "gamePanels": [{ "id": "p", "title": "P" }] }), json!([])).is_err());
        assert!(ok(json!({ "commands": [{ "id": "c", "title": "C" }] }), json!(["commands"])).is_ok());
        assert!(ok(json!({ "metadata": [{ "id": "m", "title": "M" }] }), json!(["metadata"])).is_err(), "metadata also needs games.read");
        assert!(ok(json!({ "metadata": [{ "id": "m", "title": "M" }] }), json!(["metadata", "games.read"])).is_ok());
        assert!(ok(json!({ "storeSources": [{ "id": "d", "title": "D", "kind": "deals" }] }), json!(["store.data"])).is_ok());
        assert!(ok(json!({ "storeSources": [{ "id": "d", "title": "D", "kind": "other" }] }), json!(["store.data"])).is_err());
        assert!(ok(json!({ "launchHooks": [{ "id": "h", "when": "before", "timeoutMs": 800 }] }), json!(["launch.hooks"])).is_ok());
        assert!(ok(json!({ "launchHooks": [{ "id": "h", "when": "before", "timeoutMs": 90000 }] }), json!(["launch.hooks"])).is_err());
        assert!(ok(json!({ "launchHooks": [{ "id": "h", "when": "during" }] }), json!(["launch.hooks"])).is_err());
        assert!(ok(json!({ "tasks": [{ "id": "t", "everyMinutes": 60 }] }), json!(["background"])).is_ok());
        assert!(ok(json!({ "tasks": [{ "id": "t", "everyMinutes": 1 }] }), json!(["background"])).is_err(), "rate limit lives in the manifest too");
        assert!(ok(json!({ "wallpapers": [{ "id": "w", "name": "W", "image": "img/w.png" }] }), json!(["wallpapers"])).is_ok());
        assert!(ok(json!({ "wallpapers": [{ "id": "w", "name": "W", "image": "img/w.svg" }] }), json!(["wallpapers"])).is_err());
        assert!(ok(json!({ "locales": { "ru": "locales/ru.json", "en": "locales/en.json" } }), json!([])).is_ok());
        assert!(ok(json!({ "locales": { "ru": "../ru.json" } }), json!([])).is_err());
        assert!(ok(json!({ "locales": { "ru": "ru.js" } }), json!([])).is_err());
    }

    #[test]
    fn duplicate_item_ids() {
        let e = with(|v| {
            v["contributes"]["homeSections"] = serde_json::json!([{"id":"a","title":"A"},{"id":"a","title":"B"}]);
        });
        assert!(e.is_err());
    }
}
