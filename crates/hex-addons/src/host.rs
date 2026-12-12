//! The host: installed addons, their state (enabled, granted permissions, errors, settings), per-addon storage and the single gate every
//! `hex.*` call passes through ([`AddonHost::call`]).

use crate::content::{self, Item, ItemRules, Launch};
use crate::manifest::{ext_of, is_image_path, safe_rel_path, Contributes, Manifest, Text, MANIFEST_FILE};
use crate::net;
use crate::package::{self, PackageError};
use crate::perms::{method_need, Need, Permission, Risk};
use crate::ratelimit::Limits;
use crate::registry;
use crate::storage::Storage;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

/// Three strikes (a timeout, a crash, a broken answer) inside ten minutes switch an addon off.
pub const STRIKES_TO_DISABLE: usize = 3;
pub const STRIKE_WINDOW_MS: u64 = 10 * 60 * 1000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ApiError {
    /// `denied` | `disabled` | `unknown_method` | `bad_params` | `rate_limited` | `quota` | `net_denied` | `not_found` | `failed`
    pub code: &'static str,
    pub message: String,
}

impl ApiError {
    fn new(code: &'static str, message: impl Into<String>) -> ApiError {
        ApiError { code, message: message.into() }
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

/// A request the app has to carry out (only after [`AddonHost::call`] approved it). Redirects must not be followed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchRequest {
    pub url: String,
    pub host: String,
    pub method: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// Answer for the addon.
    Value(Value),
    /// The UI shows a quiet message (the addon gets `true`).
    Toast(String),
    /// The UI shows the message as a toast too (a notification-centre entry may follow later).
    Notify { title: String, body: String },
    /// The app fills in the library list (titles only).
    Games,
    Fetch(FetchRequest),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct AddonState {
    enabled: bool,
    granted: Vec<String>,
    error: Option<String>,
    settings: Map<String, Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct StateFile {
    addons: BTreeMap<String, AddonState>,
    /// `<addon id>/<theme id>` of the theme in use.
    theme: Option<String>,
}

struct Inner {
    addons: BTreeMap<String, Manifest>,
    state: StateFile,
    storages: HashMap<String, Storage>,
    limits: HashMap<String, Limits>,
    strikes: HashMap<String, Vec<u64>>,
}

pub struct AddonHost {
    root: PathBuf,
    inner: Mutex<Inner>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PermInfo {
    pub name: String,
    pub key: &'static str,
    pub host: Option<String>,
    pub risk: Risk,
    pub granted: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddonInfo {
    pub id: String,
    pub name: Text,
    pub version: String,
    pub api_version: u32,
    pub author: String,
    pub description: Text,
    pub icon: Option<String>,
    pub has_entry: bool,
    pub enabled: bool,
    /// Why the host switched it off (timeouts, crashes), when it did.
    pub error: Option<String>,
    pub permissions: Vec<PermInfo>,
    pub contributes: Contributes,
    /// Current value of every declared setting (the default until changed).
    pub settings: Map<String, Value>,
    pub storage_bytes: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallOutcome {
    pub id: String,
    pub name: Text,
    pub version: String,
    /// The version that was installed before, on an update.
    pub replaced: Option<String>,
    /// Declared permissions that are not granted yet (all of them for a new addon): the UI asks before enabling.
    pub needs_grant: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeInfo {
    pub addon: String,
    pub addon_name: Text,
    pub id: String,
    pub name: Text,
    pub vars: BTreeMap<String, String>,
}

fn pkg_err(e: PackageError) -> String {
    e.to_string()
}

fn mime_of(path: &str) -> &'static str {
    match ext_of(path).as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        _ => "application/octet-stream",
    }
}

impl AddonHost {
    /// Opens (and creates) the addons folder, reads every installed manifest and the saved state.
    pub fn open(root: &Path) -> AddonHost {
        let _ = std::fs::create_dir_all(root);
        let state: StateFile = std::fs::read_to_string(root.join("state.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let host = AddonHost { root: root.to_path_buf(), inner: Mutex::new(Inner { addons: BTreeMap::new(), state, storages: HashMap::new(), limits: HashMap::new(), strikes: HashMap::new() }) };
        host.rescan();
        host
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn save(&self, g: &Inner) {
        let _ = std::fs::write(self.root.join("state.json"), serde_json::to_string_pretty(&g.state).unwrap_or_default());
    }

    /// Re-reads the folders (an addon dropped into the folder by hand shows up, disabled, with nothing granted).
    pub fn rescan(&self) {
        let mut found = BTreeMap::new();
        if let Ok(rd) = std::fs::read_dir(&self.root) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') || !e.path().is_dir() {
                    continue;
                }
                let Ok(text) = std::fs::read_to_string(e.path().join(MANIFEST_FILE)) else { continue };
                if let Ok(m) = Manifest::parse(&text) {
                    if m.id == name {
                        found.insert(name, m);
                    }
                }
            }
        }
        let mut g = self.lock();
        let mut changed = false;
        g.addons = found;
        let ids: Vec<String> = g.addons.keys().cloned().collect();
        for id in &ids {
            if !g.state.addons.contains_key(id) {
                g.state.addons.insert(id.clone(), Default::default());
                changed = true;
            }
        }
        // state (enabled, grants, settings) goes only when the folder itself is gone; an unreadable manifest (a lock, a half-written file) keeps it
        let gone: Vec<String> = g.state.addons.keys().filter(|k| !ids.contains(k) && !self.root.join(k.as_str()).is_dir()).cloned().collect();
        for k in gone {
            g.state.addons.remove(&k);
            changed = true;
        }
        if changed {
            self.save(&g);
        }
    }

    fn declared_granted(g: &Inner, id: &str) -> Vec<Permission> {
        let (Some(m), Some(st)) = (g.addons.get(id), g.state.addons.get(id)) else { return Vec::new() };
        m.declared().into_iter().filter(|p| st.granted.contains(&p.to_string())).collect()
    }

    fn info_of(g: &Inner, id: &str) -> Option<AddonInfo> {
        let m = g.addons.get(id)?;
        let st = g.state.addons.get(id).cloned().unwrap_or_default();
        let permissions = m
            .declared()
            .into_iter()
            .map(|p| PermInfo {
                name: p.to_string(),
                key: p.key(),
                host: if let Permission::Net(h) = &p { Some(h.clone()) } else { None },
                risk: p.risk(),
                granted: st.granted.contains(&p.to_string()),
            })
            .collect();
        let mut settings = Map::new();
        for f in &m.contributes.settings {
            let v = st.settings.get(&f.key).and_then(|v| f.coerce(v).ok()).unwrap_or_else(|| f.default_value());
            settings.insert(f.key.clone(), v);
        }
        Some(AddonInfo {
            id: m.id.clone(),
            name: m.name.clone(),
            version: m.version.clone(),
            api_version: m.api_version,
            author: m.author.clone(),
            description: m.description.clone(),
            icon: m.icon.clone(),
            has_entry: m.entry.is_some(),
            enabled: st.enabled,
            error: st.error.clone(),
            permissions,
            contributes: m.contributes.clone(),
            settings,
            storage_bytes: g.storages.get(id).map(Storage::used).unwrap_or(0),
        })
    }

    pub fn list(&self) -> Vec<AddonInfo> {
        let g = self.lock();
        g.addons.keys().filter_map(|id| Self::info_of(&g, id)).collect()
    }

    pub fn info(&self, id: &str) -> Option<AddonInfo> {
        Self::info_of(&self.lock(), id)
    }

    /// Installed `(id, version)` pairs (for update checks).
    pub fn versions(&self) -> Vec<(String, String)> {
        self.lock().addons.values().map(|m| (m.id.clone(), m.version.clone())).collect()
    }

    // ---- install / remove

    /// Installs a folder or a `.hexaddon` file. A `<file>.sha256` next to a file is checked when it exists.
    pub fn install_path(&self, path: &Path) -> Result<InstallOutcome, String> {
        let pkg = if path.is_dir() {
            package::read_folder(path)
        } else {
            let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
            let mut side = path.as_os_str().to_owned();
            side.push(".sha256");
            if let Ok(text) = std::fs::read_to_string(PathBuf::from(side)) {
                registry::verify_sidecar(&bytes, &text).map_err(|e| e.to_string())?;
            }
            package::read_zip(&bytes)
        }
        .map_err(pkg_err)?;
        self.install_package(pkg)
    }

    /// Installs a registry archive that the caller already verified. The signature covers the id and version from the index, so the
    /// archive's own manifest must say the same, and an installed addon is only ever replaced by a newer version.
    pub fn install_registry(&self, bytes: &[u8], id: &str, version: &str) -> Result<InstallOutcome, String> {
        let pkg = package::read_zip(bytes).map_err(pkg_err)?;
        if pkg.manifest.id != id || pkg.manifest.version != version {
            return Err("the archive does not match the registry entry".into());
        }
        if let Some(old) = self.lock().addons.get(id).map(|m| m.version.clone()) {
            if !crate::semver::newer(version, &old) {
                return Err("not newer than the installed version".into());
            }
        }
        self.install_package(pkg)
    }

    fn install_package(&self, pkg: package::Package) -> Result<InstallOutcome, String> {
        let id = pkg.manifest.id.clone();
        let old = self.lock().addons.get(&id).map(|m| m.version.clone());
        package::install(&self.root, &pkg).map_err(pkg_err)?;
        let mut g = self.lock();
        g.addons.insert(id.clone(), pkg.manifest.clone());
        let st = g.state.addons.entry(id.clone()).or_default();
        // an update keeps what the user granted, as far as the new manifest still declares it
        let declared: Vec<String> = pkg.manifest.declared().iter().map(|p| p.to_string()).collect();
        st.granted.retain(|p| declared.contains(p));
        st.error = None;
        if old.is_none() {
            st.enabled = false;
            st.granted.clear();
        }
        let needs_grant: Vec<String> = declared.into_iter().filter(|p| !st.granted.contains(p)).collect();
        g.storages.remove(&id);
        self.save(&g);
        Ok(InstallOutcome { id, name: pkg.manifest.name, version: pkg.manifest.version, replaced: old, needs_grant })
    }

    pub fn remove(&self, id: &str) -> Result<(), String> {
        if !crate::manifest::valid_id(id) {
            return Err("bad id".into());
        }
        let mut g = self.lock();
        if g.addons.remove(id).is_none() {
            return Err("not installed".into());
        }
        g.state.addons.remove(id);
        g.storages.remove(id);
        g.limits.remove(id);
        g.strikes.remove(id);
        if g.state.theme.as_deref().is_some_and(|t| t.starts_with(&format!("{id}/"))) {
            g.state.theme = None;
        }
        self.save(&g);
        let _ = std::fs::remove_dir_all(self.root.join(id));
        let _ = std::fs::remove_file(self.root.join(".data").join(format!("{id}.json")));
        Ok(())
    }

    // ---- state

    pub fn set_enabled(&self, id: &str, on: bool) -> Result<(), String> {
        let mut g = self.lock();
        if !g.addons.contains_key(id) {
            return Err("not installed".into());
        }
        let st = g.state.addons.entry(id.to_string()).or_default();
        st.enabled = on;
        if on {
            st.error = None;
        }
        if !on && g.state.theme.as_deref().is_some_and(|t| t.starts_with(&format!("{id}/"))) {
            g.state.theme = None;
        }
        g.strikes.remove(id);
        self.save(&g);
        Ok(())
    }

    /// Grants or revokes one declared permission. Revoking takes effect on the next call (the gate reads this state every time).
    pub fn set_permission(&self, id: &str, perm: &str, on: bool) -> Result<(), String> {
        let p = Permission::parse(perm).ok_or("unknown permission")?;
        let mut g = self.lock();
        let m = g.addons.get(id).ok_or("not installed")?;
        if !m.declared().contains(&p) {
            return Err("the addon did not declare this permission".into());
        }
        let name = p.to_string();
        let st = g.state.addons.entry(id.to_string()).or_default();
        st.granted.retain(|x| x != &name);
        if on {
            st.granted.push(name);
        }
        if !on && p == Permission::Theme && g.state.theme.as_deref().is_some_and(|t| t.starts_with(&format!("{id}/"))) {
            g.state.theme = None;
        }
        self.save(&g);
        Ok(())
    }

    /// Grants everything the manifest declares (the "Allow and turn on" button).
    pub fn grant_all(&self, id: &str) -> Result<(), String> {
        let mut g = self.lock();
        let m = g.addons.get(id).ok_or("not installed")?;
        let all: Vec<String> = m.declared().iter().map(|p| p.to_string()).collect();
        g.state.addons.entry(id.to_string()).or_default().granted = all;
        self.save(&g);
        Ok(())
    }

    /// Switches an addon off with a reason (disable-on-error).
    pub fn disable_with_error(&self, id: &str, reason: &str) {
        let mut g = self.lock();
        if let Some(st) = g.state.addons.get_mut(id) {
            st.enabled = false;
            st.error = Some(reason.chars().filter(|c| !c.is_control()).take(160).collect());
        }
        if g.state.theme.as_deref().is_some_and(|t| t.starts_with(&format!("{id}/"))) {
            g.state.theme = None;
        }
        self.save(&g);
    }

    /// The UI reports a timeout / crash / broken answer. Returns true when this was the strike that switched the addon off.
    pub fn strike(&self, id: &str, reason: &str, now_ms: u64) -> bool {
        let off = {
            let mut g = self.lock();
            let list = g.strikes.entry(id.to_string()).or_default();
            list.retain(|t| now_ms.saturating_sub(*t) < STRIKE_WINDOW_MS);
            list.push(now_ms);
            list.len() >= STRIKES_TO_DISABLE
        };
        if off {
            self.disable_with_error(id, reason);
            self.lock().strikes.remove(id);
        }
        off
    }

    // ---- settings

    pub fn set_setting(&self, id: &str, key: &str, value: &Value) -> Result<Map<String, Value>, String> {
        let mut g = self.lock();
        let m = g.addons.get(id).ok_or("not installed")?;
        let f = m.contributes.settings.iter().find(|f| f.key == key).ok_or("no such setting")?;
        let v = f.coerce(value)?;
        g.state.addons.entry(id.to_string()).or_default().settings.insert(key.to_string(), v);
        self.save(&g);
        Ok(Self::info_of(&g, id).map(|i| i.settings).unwrap_or_default())
    }

    // ---- themes

    /// Themes of the enabled addons that hold the `theme` permission.
    pub fn themes(&self) -> Vec<ThemeInfo> {
        let g = self.lock();
        let mut out = Vec::new();
        for (id, m) in &g.addons {
            let enabled = g.state.addons.get(id).is_some_and(|s| s.enabled);
            if !enabled || !Self::declared_granted(&g, id).contains(&Permission::Theme) {
                continue;
            }
            for t in &m.contributes.themes {
                out.push(ThemeInfo { addon: id.clone(), addon_name: m.name.clone(), id: t.id.clone(), name: t.name.clone(), vars: t.vars.clone() });
            }
        }
        out
    }

    /// The theme in use (`None` when none is chosen, or when its addon was switched off / lost the permission).
    pub fn active_theme(&self) -> Option<ThemeInfo> {
        let key = self.lock().state.theme.clone()?;
        let found = self.themes().into_iter().find(|t| format!("{}/{}", t.addon, t.id) == key);
        if found.is_none() {
            let mut g = self.lock();
            g.state.theme = None;
            self.save(&g);
        }
        found
    }

    pub fn set_active_theme(&self, choice: Option<(&str, &str)>) -> Result<Option<ThemeInfo>, String> {
        match choice {
            None => {
                let mut g = self.lock();
                g.state.theme = None;
                self.save(&g);
                Ok(None)
            }
            Some((addon, theme)) => {
                let t = self.themes().into_iter().find(|t| t.addon == addon && t.id == theme).ok_or("no such theme (is the addon on, with the theme permission?)")?;
                let mut g = self.lock();
                g.state.theme = Some(format!("{addon}/{theme}"));
                self.save(&g);
                Ok(Some(t))
            }
        }
    }

    // ---- files the sandbox may read

    /// The addon's script (only while it is enabled).
    pub fn entry_source(&self, id: &str) -> Result<String, ApiError> {
        let (entry, ok) = {
            let g = self.lock();
            let m = g.addons.get(id).ok_or_else(|| ApiError::new("not_found", "not installed"))?;
            (m.entry.clone(), g.state.addons.get(id).is_some_and(|s| s.enabled))
        };
        if !ok {
            return Err(ApiError::new("disabled", "the addon is off"));
        }
        let rel = entry.ok_or_else(|| ApiError::new("not_found", "no entry script"))?;
        std::fs::read_to_string(self.root.join(id).join(&rel)).map_err(|e| ApiError::new("failed", e.to_string()))
    }

    /// An image of the package for the protocol handler: only png / jpg / webp under the addon's folder.
    pub fn asset(&self, id: &str, rel: &str) -> Option<(Vec<u8>, &'static str)> {
        if !is_image_path(rel) || !safe_rel_path(rel) {
            return None;
        }
        if !self.lock().addons.contains_key(id) {
            return None;
        }
        let p = self.root.join(id).join(rel);
        let meta = std::fs::symlink_metadata(&p).ok()?;
        if !meta.is_file() || meta.len() > package::MAX_FILE {
            return None;
        }
        Some((std::fs::read(&p).ok()?, mime_of(rel)))
    }

    // ---- content coming back from the addon

    /// Tiles (`"tiles"`) or library games (`"games"`) returned by an addon handler, reduced to safe data.
    pub fn sanitize(&self, id: &str, kind: &str, value: &Value) -> Result<Vec<Item>, ApiError> {
        let g = self.lock();
        if !g.state.addons.get(id).is_some_and(|s| s.enabled) {
            return Err(ApiError::new("disabled", "the addon is off"));
        }
        let granted = Self::declared_granted(&g, id);
        let allow_exe = granted.contains(&Permission::LaunchExe);
        match kind {
            "tiles" if granted.contains(&Permission::HomeSections) => Ok(content::sanitize_items(value, ItemRules { require_launch: false, allow_exe, allow_game: granted.contains(&Permission::GamesRead), max: 30 })),
            "games" if granted.contains(&Permission::LibrarySource) => Ok(content::sanitize_items(value, ItemRules { require_launch: true, allow_exe, allow_game: false, max: 500 })),
            "tiles" | "games" => Err(ApiError::new("denied", "permission not granted")),
            _ => Err(ApiError::new("bad_params", "unknown kind")),
        }
    }

    /// Re-checks a launch target the UI hands back for execution.
    pub fn check_launch(&self, id: &str, launch: &Value) -> Result<Launch, ApiError> {
        let g = self.lock();
        if !g.state.addons.get(id).is_some_and(|s| s.enabled) {
            return Err(ApiError::new("disabled", "the addon is off"));
        }
        let granted = Self::declared_granted(&g, id);
        if !granted.contains(&Permission::HomeSections) && !granted.contains(&Permission::LibrarySource) && !granted.contains(&Permission::GameActions) {
            return Err(ApiError::new("denied", "permission not granted"));
        }
        content::sanitize_launch(launch, granted.contains(&Permission::LaunchExe)).ok_or_else(|| ApiError::new("bad_params", "launch target not allowed"))
    }

    // ---- the gate

    /// Every `hex.*` call from an addon lands here. See the module docs for the order of the checks.
    pub fn call(&self, id: &str, method: &str, params: &Value, now_ms: u64) -> Result<Outcome, ApiError> {
        let mut g = self.lock();
        let Some(manifest) = g.addons.get(id) else { return Err(ApiError::new("not_found", "not installed")) };
        let Some(st) = g.state.addons.get(id) else { return Err(ApiError::new("not_found", "not installed")) };
        if !st.enabled {
            return Err(ApiError::new("disabled", "the addon is off"));
        }
        let need = method_need(method).ok_or_else(|| ApiError::new("unknown_method", format!("no such method: {}", method.chars().take(40).collect::<String>())))?;
        let granted = Self::declared_granted(&g, id);
        let version = manifest.version.clone();
        let mut net_rules: Vec<String> = Vec::new();
        if !g.limits.entry(id.to_string()).or_default().allow(method, now_ms) {
            return Err(ApiError::new("rate_limited", "too many calls, slow down"));
        }
        match &need {
            Need::Nothing => {}
            Need::One(p) => {
                if !granted.contains(p) {
                    return Err(ApiError::new("denied", format!("permission {p} is not granted")));
                }
            }
            Need::AnyNet => {
                net_rules = granted.iter().filter_map(|p| if let Permission::Net(h) = p { Some(h.clone()) } else { None }).collect();
                if net_rules.is_empty() {
                    return Err(ApiError::new("denied", "no net: permission is granted"));
                }
            }
        }
        let bad = |m: &str| ApiError::new("bad_params", m);
        let key_of = |p: &Value| p.get("key").and_then(Value::as_str).map(str::to_string).ok_or_else(|| bad("key is required"));
        match method {
            "host.info" => Ok(Outcome::Value(json!({ "apiVersion": crate::API_VERSION, "version": version }))),
            "settings.get" => Ok(Outcome::Value(Value::Object(Self::info_of(&g, id).map(|i| i.settings).unwrap_or_default()))),
            "storage.get" => {
                let key = key_of(params)?;
                let s = Self::storage(&mut g, &self.root, id);
                Ok(Outcome::Value(s.get(&key).cloned().unwrap_or(Value::Null)))
            }
            "storage.keys" => Ok(Outcome::Value(json!(Self::storage(&mut g, &self.root, id).keys()))),
            "storage.set" => {
                let key = key_of(params)?;
                let value = params.get("value").cloned().ok_or_else(|| bad("value is required"))?;
                Self::storage(&mut g, &self.root, id).set(&key, value).map_err(|e| match e {
                    crate::storage::StorageError::BadKey => bad(&e.to_string()),
                    crate::storage::StorageError::Io(_) => ApiError::new("failed", e.to_string()),
                    _ => ApiError::new("quota", e.to_string()),
                })?;
                Ok(Outcome::Value(json!(true)))
            }
            "storage.remove" => {
                let key = key_of(params)?;
                let r = Self::storage(&mut g, &self.root, id).remove(&key).map_err(|e| ApiError::new("failed", e.to_string()))?;
                Ok(Outcome::Value(json!(r)))
            }
            "toast" => {
                let t = params.get("text").and_then(|v| content::clean_text(v, 120)).ok_or_else(|| bad("text is required"))?;
                Ok(Outcome::Toast(t))
            }
            "notify" => {
                let title = params.get("title").and_then(|v| content::clean_text(v, 80)).ok_or_else(|| bad("title is required"))?;
                let body = params.get("body").and_then(|v| content::clean_text(v, 160)).unwrap_or_default();
                Ok(Outcome::Notify { title, body })
            }
            "games.list" => Ok(Outcome::Games),
            "net.fetch" => {
                let url = params.get("url").and_then(Value::as_str).ok_or_else(|| bad("url is required"))?;
                let checked = net::check_url(url, &net_rules).map_err(|e| ApiError::new("net_denied", e))?;
                let method = params.get("method").and_then(Value::as_str).unwrap_or("GET").to_ascii_uppercase();
                if method != "GET" && method != "POST" {
                    return Err(bad("method: GET or POST"));
                }
                let body = match params.get("body") {
                    None | Some(Value::Null) => None,
                    Some(Value::String(s)) if s.len() <= net::MAX_BODY_OUT && method == "POST" => Some(s.clone()),
                    _ => return Err(bad("body: a string up to 16 KB, POST only")),
                };
                let mut headers = Vec::new();
                if let Some(h) = params.get("headers") {
                    let o = h.as_object().ok_or_else(|| bad("headers: an object"))?;
                    if o.len() > 8 {
                        return Err(bad("at most 8 headers"));
                    }
                    for (k, v) in o {
                        let k = k.to_ascii_lowercase();
                        let v = v.as_str().ok_or_else(|| bad("header values are strings"))?;
                        if !["accept", "accept-language", "content-type", "authorization", "x-api-key", "if-none-match"].contains(&k.as_str()) {
                            return Err(bad(&format!("header {k} is not allowed")));
                        }
                        if v.len() > 512 || v.chars().any(|c| c.is_control()) {
                            return Err(bad("bad header value"));
                        }
                        headers.push((k, v.to_string()));
                    }
                }
                Ok(Outcome::Fetch(FetchRequest { url: checked.url, host: checked.host, method, headers, body }))
            }
            _ => Err(ApiError::new("unknown_method", "no such method")),
        }
    }

    fn storage<'a>(g: &'a mut Inner, root: &Path, id: &str) -> &'a mut Storage {
        g.storages.entry(id.to_string()).or_insert_with(|| Storage::open(&root.join(".data").join(format!("{id}.json"))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::package::testkit::manifest;

    struct Env {
        root: PathBuf,
        host: AddonHost,
    }

    impl Drop for Env {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn env(tag: &str) -> Env {
        let root = std::env::temp_dir().join(format!("hexaddon-host-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let host = AddonHost::open(&root.join("addons"));
        Env { root, host }
    }

    /// Writes a folder package and installs it.
    fn put(e: &Env, id: &str, extra: &str, files: &[(&str, &str)]) -> InstallOutcome {
        let dir = e.root.join(format!("src-{id}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("hexaddon.json"), manifest(id, extra)).unwrap();
        for (n, c) in files {
            std::fs::write(dir.join(n), c).unwrap();
        }
        e.host.install_path(&dir).unwrap()
    }

    const FULL: &str = r#", "entry": "main.js", "permissions": ["storage", "notifications", "games.read", "net:api.example.com", "home.sections", "library.source"],
        "contributes": { "homeSections": [{"id":"s","title":"S"}], "librarySources": [{"id":"l","title":"L"}] }"#;

    fn full(e: &Env) -> &'static str {
        put(e, "dev.t.full", FULL, &[("main.js", "1")]);
        "dev.t.full"
    }

    fn enable(e: &Env, id: &str) {
        e.host.grant_all(id).unwrap();
        e.host.set_enabled(id, true).unwrap();
    }

    fn err_code(r: Result<Outcome, ApiError>) -> &'static str {
        r.unwrap_err().code
    }

    #[test]
    fn install_starts_disabled_and_ungranted() {
        let e = env("install");
        let out = put(&e, "dev.t.full", FULL, &[("main.js", "1")]);
        assert_eq!(out.needs_grant.len(), 6);
        let info = e.host.info("dev.t.full").unwrap();
        assert!(!info.enabled && info.permissions.iter().all(|p| !p.granted));
        assert!(info.permissions.iter().any(|p| p.name == "net:api.example.com" && p.host.as_deref() == Some("api.example.com") && p.risk == Risk::Medium));
    }

    #[test]
    fn nothing_works_until_enabled() {
        let e = env("off");
        let id = full(&e);
        assert_eq!(err_code(e.host.call(id, "settings.get", &json!({}), 0)), "disabled");
        assert_eq!(e.host.entry_source(id).unwrap_err().code, "disabled");
        enable(&e, id);
        assert!(e.host.call(id, "settings.get", &json!({}), 0).is_ok());
        assert_eq!(e.host.entry_source(id).unwrap(), "1");
        assert_eq!(err_code(e.host.call("dev.t.nope", "settings.get", &json!({}), 0)), "not_found");
    }

    #[test]
    fn permission_gating() {
        let e = env("gate");
        let id = full(&e);
        e.host.set_enabled(id, true).unwrap(); // enabled, but nothing granted
        for (m, p) in [("storage.get", json!({"key":"a"})), ("storage.set", json!({"key":"a","value":1})), ("notify", json!({"title":"x"})), ("toast", json!({"text":"x"})), ("games.list", json!({})), ("net.fetch", json!({"url":"https://api.example.com/"}))] {
            assert_eq!(err_code(e.host.call(id, m, &p, 0)), "denied", "{m}");
        }
        // calls that need nothing still work
        assert!(e.host.call(id, "host.info", &json!({}), 0).is_ok());
        // grant one permission: only its methods open
        e.host.set_permission(id, "storage", true).unwrap();
        assert!(e.host.call(id, "storage.set", &json!({"key":"a","value":1}), 0).is_ok());
        assert_eq!(err_code(e.host.call(id, "notify", &json!({"title":"x"}), 0)), "denied");
        // revoke: closes again on the very next call
        e.host.set_permission(id, "storage", false).unwrap();
        assert_eq!(err_code(e.host.call(id, "storage.get", &json!({"key":"a"}), 0)), "denied");
        // a permission that is not declared cannot be granted
        assert!(e.host.set_permission(id, "launch.exe", true).is_err());
        assert!(e.host.set_permission(id, "net:evil.example.org", true).is_err());
        assert!(e.host.set_permission(id, "bogus", true).is_err());
    }

    #[test]
    fn unknown_methods_are_refused() {
        let e = env("unk");
        let id = full(&e);
        enable(&e, id);
        for m in ["fs.read", "__proto__", "ipc.invoke", "storage", "", "net.fetch ", "invoke"] {
            assert_eq!(err_code(e.host.call(id, m, &json!({}), 0)), "unknown_method", "{m:?}");
        }
    }

    #[test]
    fn message_api_storage() {
        let e = env("store");
        let id = full(&e);
        enable(&e, id);
        let c = |m: &str, p: Value| e.host.call(id, m, &p, 0);
        assert_eq!(c("storage.get", json!({"key":"k"})).unwrap(), Outcome::Value(Value::Null));
        assert_eq!(c("storage.set", json!({"key":"k","value":{"a":[1,2]}})).unwrap(), Outcome::Value(json!(true)));
        assert_eq!(c("storage.get", json!({"key":"k"})).unwrap(), Outcome::Value(json!({"a":[1,2]})));
        assert_eq!(c("storage.keys", json!({})).unwrap(), Outcome::Value(json!(["k"])));
        assert_eq!(c("storage.remove", json!({"key":"k"})).unwrap(), Outcome::Value(json!(true)));
        assert_eq!(err_code(c("storage.get", json!({}))), "bad_params");
        assert_eq!(err_code(c("storage.set", json!({"key":"../x","value":1}))), "bad_params");
        assert_eq!(err_code(c("storage.set", json!({"key":"big","value":"x".repeat(40_000)}))), "quota");
        assert_eq!(err_code(c("storage.set", json!({"key":"nov"}))), "bad_params");
        assert_eq!(e.host.info(id).unwrap().storage_bytes, 0);
    }

    #[test]
    fn storage_is_per_addon() {
        let e = env("iso");
        let a = full(&e);
        put(&e, "dev.t.other", r#", "permissions": ["storage"]"#, &[]);
        enable(&e, a);
        enable(&e, "dev.t.other");
        e.host.call(a, "storage.set", &json!({"key":"secret","value":"mine"}), 0).unwrap();
        assert_eq!(e.host.call("dev.t.other", "storage.get", &json!({"key":"secret"}), 0).unwrap(), Outcome::Value(Value::Null));
        // and it survives a restart of the host
        let again = AddonHost::open(e.host.root());
        again.set_enabled(a, true).unwrap();
        again.set_permission(a, "storage", true).unwrap();
        assert_eq!(again.call(a, "storage.get", &json!({"key":"secret"}), 0).unwrap(), Outcome::Value(json!("mine")));
    }

    #[test]
    fn notifications_toasts_and_rate_limit() {
        let e = env("rate");
        let id = full(&e);
        enable(&e, id);
        assert_eq!(e.host.call(id, "toast", &json!({"text":"  hi\u{7} there "}), 0).unwrap(), Outcome::Toast("hi there".into()));
        assert_eq!(e.host.call(id, "notify", &json!({"title":"T","body":"B"}), 0).unwrap(), Outcome::Notify { title: "T".into(), body: "B".into() });
        assert_eq!(err_code(e.host.call(id, "toast", &json!({"text":""}), 0)), "bad_params");
        // a flood of notifications is cut off, and recovers with time
        let mut limited = 0;
        for _ in 0..20 {
            if e.host.call(id, "notify", &json!({"title":"T"}), 1).is_err_and(|x| x.code == "rate_limited") {
                limited += 1;
            }
        }
        assert!(limited >= 15, "{limited}");
        assert!(e.host.call(id, "notify", &json!({"title":"T"}), 60_000).is_ok());
    }

    #[test]
    fn net_fetch_needs_a_declared_and_granted_host() {
        let e = env("net");
        let id = full(&e);
        enable(&e, id);
        let clock = std::cell::Cell::new(0u64);
        let tick = || { clock.set(clock.get() + 10_000); clock.get() };
        let f = |u: &str| e.host.call(id, "net.fetch", &json!({"url": u}), tick());
        match f("https://api.example.com/x?y=1").unwrap() {
            Outcome::Fetch(r) => {
                assert_eq!((r.host.as_str(), r.method.as_str()), ("api.example.com", "GET"));
                assert!(r.body.is_none());
            }
            o => panic!("{o:?}"),
        }
        for bad in ["https://other.example.com/", "http://api.example.com/", "https://127.0.0.1/", "https://api.example.com@evil.com/", "file:///c:/x"] {
            assert_eq!(err_code(f(bad)), "net_denied", "{bad}");
        }
        // revoking the host closes it
        e.host.set_permission(id, "net:api.example.com", false).unwrap();
        assert_eq!(err_code(f("https://api.example.com/")), "denied");
    }

    #[test]
    fn registry_install_checks_the_archive_itself() {
        use crate::package::testkit::zip_of;
        let e = env("regin");
        let mk = |id: &str, ver: &str| {
            let m = manifest(id, "").replace("1.0.0", ver);
            zip_of(&[("hexaddon.json", m.as_bytes())])
        };
        // the archive says another id / version than the signed index entry
        assert!(e.host.install_registry(&mk("dev.victim.x", "1.0.0"), "dev.p.mine", "1.0.0").is_err());
        assert!(e.host.install_registry(&mk("dev.p.mine", "1.0.0"), "dev.p.mine", "2.0.0").is_err());
        assert!(e.host.info("dev.victim.x").is_none());
        assert!(e.host.install_registry(&mk("dev.p.mine", "1.0.0"), "dev.p.mine", "1.0.0").is_ok());
        // same version and a downgrade are refused, a newer one goes through
        assert!(e.host.install_registry(&mk("dev.p.mine", "1.0.0"), "dev.p.mine", "1.0.0").is_err());
        let _ = e.host.install_registry(&mk("dev.p.mine", "2.0.0"), "dev.p.mine", "2.0.0").unwrap();
        assert!(e.host.install_registry(&mk("dev.p.mine", "1.5.0"), "dev.p.mine", "1.5.0").is_err());
    }

    #[test]
    fn rescan_keeps_state_of_an_unreadable_manifest() {
        let e = env("rescan");
        let id = full(&e);
        enable(&e, id);
        let mf = e.host.root().join(id).join("hexaddon.json");
        let text = std::fs::read_to_string(&mf).unwrap();
        std::fs::write(&mf, "{ half").unwrap();
        e.host.rescan();
        std::fs::write(&mf, text).unwrap();
        e.host.rescan();
        assert!(e.host.info(id).unwrap().enabled);
        // the folder really gone: the state goes too
        std::fs::remove_dir_all(e.host.root().join(id)).unwrap();
        e.host.rescan();
        assert!(e.host.info(id).is_none());
    }

    #[test]
    fn net_fetch_parameter_rules() {
        let e = env("netp");
        let id = full(&e);
        enable(&e, id);
        let clock = std::cell::Cell::new(0u64);
        let f = |p: Value| { clock.set(clock.get() + 10_000); e.host.call(id, "net.fetch", &p, clock.get()) };
        assert!(f(json!({"url":"https://api.example.com/","method":"POST","body":"{}","headers":{"Content-Type":"application/json"}})).is_ok());
        assert_eq!(err_code(f(json!({"url":"https://api.example.com/","method":"DELETE"}))), "bad_params");
        assert_eq!(err_code(f(json!({"url":"https://api.example.com/","body":"x"}))), "bad_params"); // body needs POST
        assert_eq!(err_code(f(json!({"url":"https://api.example.com/","headers":{"Host":"evil"}}))), "bad_params");
        assert_eq!(err_code(f(json!({"url":"https://api.example.com/","headers":{"Cookie":"a=b"}}))), "bad_params");
        assert_eq!(err_code(f(json!({"url":"https://api.example.com/","headers":{"Accept":"a\r\nX: y"}}))), "bad_params");
        assert_eq!(err_code(f(json!({"method":"GET"}))), "bad_params");
    }

    #[test]
    fn strikes_disable_an_addon() {
        let e = env("strike");
        let id = full(&e);
        enable(&e, id);
        assert!(!e.host.strike(id, "slow", 1000));
        assert!(!e.host.strike(id, "slow", 2000));
        assert!(e.host.strike(id, "timeout in home.section", 3000));
        let info = e.host.info(id).unwrap();
        assert!(!info.enabled);
        assert_eq!(info.error.as_deref(), Some("timeout in home.section"));
        assert_eq!(err_code(e.host.call(id, "host.info", &json!({}), 4000)), "disabled");
        // turning it on again clears the error
        e.host.set_enabled(id, true).unwrap();
        assert!(e.host.info(id).unwrap().error.is_none());
        // strikes spread over a long time do not add up
        assert!(!e.host.strike(id, "x", 0));
        assert!(!e.host.strike(id, "x", STRIKE_WINDOW_MS + 10));
        assert!(!e.host.strike(id, "x", 2 * STRIKE_WINDOW_MS + 20));
        assert!(e.host.info(id).unwrap().enabled);
    }

    #[test]
    fn settings_are_validated_against_the_schema() {
        let e = env("set");
        put(&e, "dev.t.set", r#", "contributes": {"settings": [{"key":"n","type":"number","label":"N","min":1,"max":5,"default":3},{"key":"on","type":"toggle","label":"On"}]}"#, &[]);
        enable(&e, "dev.t.set");
        assert_eq!(e.host.info("dev.t.set").unwrap().settings["n"], json!(3.0));
        let s = e.host.set_setting("dev.t.set", "n", &json!(4)).unwrap();
        assert_eq!(s["n"], json!(4.0));
        assert!(e.host.set_setting("dev.t.set", "n", &json!(9)).is_err());
        assert!(e.host.set_setting("dev.t.set", "on", &json!("yes")).is_err());
        assert!(e.host.set_setting("dev.t.set", "nope", &json!(1)).is_err());
        assert_eq!(e.host.call("dev.t.set", "settings.get", &json!({}), 0).unwrap(), Outcome::Value(json!({"n": 4.0, "on": false})));
    }

    #[test]
    fn themes_follow_the_permission_and_the_switch() {
        let e = env("theme");
        let m = r##", "permissions": ["theme"], "contributes": {"themes": [{"id":"dusk","name":"Dusk","vars":{"--bg-base":"#101820","--accent":"200 210 255"}}]}"##;
        put(&e, "dev.t.theme", m, &[]);
        assert!(e.host.themes().is_empty());
        enable(&e, "dev.t.theme");
        assert_eq!(e.host.themes().len(), 1);
        assert!(e.host.set_active_theme(Some(("dev.t.theme", "nope"))).is_err());
        let t = e.host.set_active_theme(Some(("dev.t.theme", "dusk"))).unwrap().unwrap();
        assert_eq!(t.vars["--bg-base"], "#101820");
        assert!(e.host.active_theme().is_some());
        e.host.set_permission("dev.t.theme", "theme", false).unwrap();
        assert!(e.host.active_theme().is_none());
        enable(&e, "dev.t.theme");
        e.host.set_active_theme(Some(("dev.t.theme", "dusk"))).unwrap();
        e.host.set_enabled("dev.t.theme", false).unwrap();
        assert!(e.host.active_theme().is_none());
    }

    #[test]
    fn sanitizing_needs_the_matching_permission() {
        let e = env("san");
        let id = full(&e);
        let games = json!([{"id":"g","title":"G","launch":{"url":"steam://run/1"}}]);
        assert_eq!(e.host.sanitize(id, "games", &games).unwrap_err().code, "disabled");
        enable(&e, id);
        assert_eq!(e.host.sanitize(id, "games", &games).unwrap().len(), 1);
        assert_eq!(e.host.sanitize(id, "tiles", &games).unwrap().len(), 1);
        e.host.set_permission(id, "library.source", false).unwrap();
        assert_eq!(e.host.sanitize(id, "games", &games).unwrap_err().code, "denied");
        assert_eq!(e.host.sanitize(id, "weird", &games).unwrap_err().code, "bad_params");
        // exe launches need launch.exe
        let exe = json!([{"id":"g","title":"G","launch":{"exe":"C:\\Games\\a\\a.exe"}}]);
        assert!(e.host.sanitize(id, "tiles", &exe).unwrap()[0].launch.is_none());
        assert_eq!(e.host.check_launch(id, &json!({"exe":"C:\\Games\\a\\a.exe"})).unwrap_err().code, "bad_params");
        assert!(e.host.check_launch(id, &json!({"url":"steam://run/1"})).is_ok());
        assert!(e.host.check_launch(id, &json!({"url":"file:///c:/a.exe"})).is_err());
    }

    #[test]
    fn assets_are_images_inside_the_package_only() {
        let e = env("asset");
        let id = "dev.t.assets";
        let dir = e.root.join("src-assets");
        std::fs::create_dir_all(dir.join("img")).unwrap();
        std::fs::write(dir.join("hexaddon.json"), manifest(id, r#", "entry": "main.js", "permissions": ["storage"]"#)).unwrap();
        std::fs::write(dir.join("main.js"), "1").unwrap();
        std::fs::write(dir.join("img/a.png"), b"\x89PNG....").unwrap();
        e.host.install_path(&dir).unwrap();
        assert_eq!(e.host.asset(id, "img/a.png").unwrap().1, "image/png");
        for bad in ["main.js", "hexaddon.json", "../a.png", "img/../../x.png", "img/missing.png", "/etc/passwd", "img\\a.png"] {
            assert!(e.host.asset(id, bad).is_none(), "{bad}");
        }
        assert!(e.host.asset("dev.t.unknown", "img/a.png").is_none());
    }

    #[test]
    fn remove_deletes_files_state_and_storage() {
        let e = env("rm");
        let id = full(&e);
        enable(&e, id);
        e.host.call(id, "storage.set", &json!({"key":"a","value":1}), 0).unwrap();
        e.host.remove(id).unwrap();
        assert!(e.host.info(id).is_none());
        assert!(!e.host.root().join(id).exists());
        assert!(!e.host.root().join(".data").join(format!("{id}.json")).exists());
        assert!(e.host.remove(id).is_err());
        assert!(e.host.remove("../x").is_err());
    }

    #[test]
    fn update_keeps_grants_that_are_still_declared() {
        let e = env("upd");
        let id = full(&e);
        enable(&e, id);
        let newer = FULL.replace("\"library.source\"", "\"theme\"").replace(r#", "librarySources": [{"id":"l","title":"L"}]"#, "");
        let dir = e.root.join("src-upd");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("hexaddon.json"), manifest(id, &newer).replace("1.0.0", "1.1.0")).unwrap();
        std::fs::write(dir.join("main.js"), "2").unwrap();
        let out = e.host.install_path(&dir).unwrap();
        assert_eq!(out.replaced.as_deref(), Some("1.0.0"));
        assert_eq!(out.needs_grant, vec!["theme".to_string()]);
        let info = e.host.info(id).unwrap();
        assert!(info.enabled);
        assert!(info.permissions.iter().find(|p| p.name == "storage").unwrap().granted);
        assert!(!info.permissions.iter().find(|p| p.name == "theme").unwrap().granted);
    }

    #[test]
    fn hand_dropped_folders_show_up_disabled() {
        let e = env("drop");
        let dir = e.host.root().join("dev.t.dropped");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("hexaddon.json"), manifest("dev.t.dropped", "")).unwrap();
        // a folder whose name does not match its id is ignored
        let bad = e.host.root().join("wrong-name");
        std::fs::create_dir_all(&bad).unwrap();
        std::fs::write(bad.join("hexaddon.json"), manifest("dev.t.other", "")).unwrap();
        e.host.rescan();
        let l = e.host.list();
        assert_eq!(l.len(), 1);
        assert!(!l[0].enabled);
    }
}
