//! The host: installed addons, their state (enabled, granted permissions, errors, settings), per-addon storage and the single gate every
//! `hex.*` call passes through ([`AddonHost::call`]).

use crate::content::{self, Item, ItemRules, Launch, NoLaunch, Policy};
use crate::explain::{self, List};
use crate::manifest::{ext_of, is_image_path, safe_rel_path, Contributes, Manifest, Text};
use crate::net;
use crate::package;
use crate::perms::{method_need, method_since, Need, Permission, Risk};
use crate::programs;
use crate::providers::{self, Capability};
use crate::ratelimit::Limits;
use crate::sign::{self, Signer};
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
    /// `denied` | `disabled` | `unknown_method` | `bad_params` | `rate_limited` | `quota` | `net_denied` | `not_found` | `api_version` | `link_refused` | `failed`
    pub code: &'static str,
    pub message: String,
}

impl ApiError {
    pub(crate) fn new(code: &'static str, message: impl Into<String>) -> ApiError {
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
    Notify {
        title: String,
        body: String,
    },
    /// The app fills in the library list, or the one game `id`. `activity`: with play time, last played and favourites.
    Games {
        activity: bool,
        id: Option<String>,
    },
    /// The UI asks this addon for its rows, games and stores again.
    Refresh,
    Fetch(FetchRequest),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct AddonState {
    pub(crate) enabled: bool,
    pub(crate) granted: Vec<String>,
    /// Folders the user picked for this addon's programs (`launch.exe` works only inside them).
    exe_roots: Vec<String>,
    /// Commands the user has confirmed, each a JSON list of the program and its arguments.
    exe_confirmed: Vec<String>,
    pub(crate) error: Option<String>,
    settings: Map<String, Value>,
    /// The folder a developer loaded this addon from (developer mode, see `dev.rs`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) dev_path: Option<String>,
    /// The author's public key, remembered at the first install. Only a package of this author is an update; any other with the same id is
    /// another addon. `None`: installed unsigned.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) key: Option<String>,
    /// How it came to that key, for the stop list (`stops.rs`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) handovers: Vec<crate::sign::Handover>,
    /// When Hex last looked for an update, seconds since 1970.
    pub(crate) looked_at: u64,
    /// An update that did not start here: not offered again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) skip: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct StateFile {
    pub(crate) dev_mode: bool,
    pub(crate) addons: BTreeMap<String, AddonState>,
    /// `<addon id>/<theme id>` of the theme in use.
    theme: Option<String>,
    /// built-in integration id -> id of the addon the user switched it to (`overrides` in the docs)
    overrides: BTreeMap<String, String>,
    /// built-in integration id -> why the host switched back to the built-in code on its own (shown once in Settings)
    fallbacks: BTreeMap<String, String>,
    /// updates that have not started yet, see `updates.rs`
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) trials: BTreeMap<String, crate::updates::Trial>,
    /// the user switched the daily look for updates off
    pub(crate) no_looks: bool,
    pub(crate) catalog: crate::updates::CatalogSeen,
    /// the last good stop list, see `stops.rs`
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) stops: Vec<crate::stops::Stop>,
}

pub(crate) struct Inner {
    pub(crate) addons: BTreeMap<String, Manifest>,
    pub(crate) state: StateFile,
    pub(crate) logs: crate::logs::Logs,
    /// `<addon>/<what was asked>` -> the notes last written about it: a store asked once a second must not fill the log
    pub(crate) explained: HashMap<String, Vec<String>>,
    /// what the files of a linked folder looked like at the last reload
    pub(crate) dev_sigs: HashMap<String, u64>,
    /// folders in the addons folder that are not a usable addon, with the reason
    broken: Vec<Broken>,
    storages: HashMap<String, Storage>,
    limits: HashMap<String, Limits>,
    pub(crate) strikes: HashMap<String, Vec<u64>>,
    /// problems with the state file or saving it (shown by the app, never fatal)
    pub(crate) warnings: Vec<Warning>,
    /// what the package checks said about each folder, until its files change
    checked: HashMap<String, (u64, Checked)>,
    /// parsed language files: addon id -> language -> key -> text
    locales: HashMap<String, HashMap<String, BTreeMap<String, String>>>,
    /// last start of a scheduled task `<addon>/<task>`, ms on the app clock
    task_runs: HashMap<String, u64>,
}

type Checked = Result<(Manifest, Option<Signer>), String>;

pub struct AddonHost {
    root: PathBuf,
    inner: Mutex<Inner>,
    /// Held while folders are exchanged, so that no look at the folders sees one half of an install. Taken before `inner`, never inside it.
    disk: Mutex<()>,
    /// Failures of an overriding addon per built-in integration (timestamps, ms). Taken after `inner`, never before it.
    provider_strikes: Mutex<HashMap<String, Vec<u64>>>,
}

/// What the user agreed to before an install (see [`AddonHost::install_path`]).
#[derive(Debug, Clone, Copy, Default)]
pub struct Yes {
    /// An older version in the place of a newer one.
    pub older: bool,
    /// Another author's addon in the place of the installed one, which goes with its data.
    pub other_author: bool,
}

/// A folder in the addons folder that Hex cannot use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Broken {
    pub folder: String,
    pub message: String,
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

impl PermInfo {
    pub(crate) fn of(p: &Permission, granted: bool) -> PermInfo {
        let host = match p {
            Permission::Net(h) | Permission::Override(h) => Some(h.clone()),
            _ => None,
        };
        PermInfo { name: p.to_string(), key: p.key(), host, risk: p.risk(), granted }
    }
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
    /// The name of the script, for messages about a line of it.
    pub entry: Option<String>,
    /// Folders the user picked for this addon's programs.
    pub exe_roots: Vec<String>,
    /// Built-in integrations this addon can replace (`overrides` in the manifest).
    pub overrides: Vec<String>,
    pub enabled: bool,
    /// Why the host switched it off (timeouts, crashes), when it did.
    pub error: Option<String>,
    pub permissions: Vec<PermInfo>,
    pub contributes: Contributes,
    /// Current value of every declared setting (the default until changed).
    pub settings: Map<String, Value>,
    pub storage_bytes: usize,
    /// The developer's folder this addon was loaded from.
    pub dev_path: Option<String>,
    pub whats_new: Text,
    /// The short form of the author's key; none for an unsigned addon.
    pub fingerprint: Option<String>,
    /// The host Hex asks for updates of this addon.
    pub update_host: Option<String>,
    /// Why it may not run (`stops.rs`): it is off and cannot be switched on.
    pub stopped: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallOutcome {
    pub id: String,
    pub name: Text,
    pub version: String,
    /// The version that was installed before, on an update.
    pub replaced: Option<String>,
    pub signed: bool,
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

pub(crate) fn to_json<T: Serialize>(v: &T) -> Value {
    serde_json::to_value(v).unwrap_or(Value::Null)
}

pub(crate) fn mime_of(path: &str) -> &'static str {
    match ext_of(path).as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        _ => "application/octet-stream",
    }
}

/// Does a package of `signer` come from the author of the installed addon? An addon installed unsigned has no author Hex could compare, so the
/// first signed package of its id names one.
fn same_author(known: Option<&str>, signer: Option<&Signer>, id: &str) -> bool {
    match (known, signer) {
        (None, _) => true,
        (Some(k), Some(s)) => s.continues(k, id),
        (Some(_), None) => false,
    }
}

const STATE_FILE: &str = "state.json";

/// What happened to the file with the user's choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum WarningKind {
    /// It was damaged or gone, and the choices before the last change are back.
    Restored,
    /// It was damaged and there was no good copy: every addon is off and nothing is allowed.
    Reset,
    /// The last change could not be written: it will be gone after a restart.
    NotSaved,
    /// Somebody put another author's addon in the place of an installed one: it starts from nothing.
    OtherAuthor,
    /// The stop list switched an addon off; the message is `<id>:<reason>`.
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Warning {
    pub kind: WarningKind,
    /// For the log and the curious; the app has its own words for each kind.
    pub message: String,
}

pub(crate) fn note(warnings: &mut Vec<Warning>, kind: WarningKind, message: String) {
    eprintln!("hex-addons: {message}");
    let w = Warning { kind, message };
    if warnings.len() < 8 && !warnings.contains(&w) {
        warnings.push(w);
    }
}

/// Keeps a damaged state file under a name of its own, so that a later damage does not take the place of the first one.
fn keep_damaged(root: &Path, file: &Path) -> String {
    let name = |n: usize| if n < 2 { format!("{STATE_FILE}.corrupt") } else { format!("{STATE_FILE}.corrupt-{n}") };
    let free = (1..=9).map(name).find(|n| !root.join(n).exists()).unwrap_or_else(|| name(9));
    match std::fs::copy(file, root.join(&free)) {
        Ok(_) => format!("the damaged file is kept as {free}"),
        Err(e) => format!("the damaged file could not be kept ({e})"),
    }
}

/// The old file is copied to `state.json.bak`, the new one written beside it and moved over it ([`crate::storage::write_whole`]).
/// A crash or a full disk leaves either the old or the new file, never half of one.
fn write_state(root: &Path, text: &str) -> std::io::Result<()> {
    let file = root.join(STATE_FILE);
    let bak = root.join(format!("{STATE_FILE}.bak"));
    // only a file that parses is worth keeping as the backup: a damaged current file must not overwrite a good .bak
    if std::fs::read_to_string(&file).is_ok_and(|s| serde_json::from_str::<StateFile>(&s).is_ok()) {
        let _ = std::fs::copy(&file, &bak);
    }
    crate::storage::write_whole(&file, text.as_bytes())
}

fn load_state(root: &Path, warnings: &mut Vec<Warning>) -> StateFile {
    let file = root.join(STATE_FILE);
    let bak = root.join(format!("{STATE_FILE}.bak"));
    let parse = |p: &Path| -> Result<StateFile, String> {
        let s = String::from_utf8(crate::storage::read_patient(p).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        serde_json::from_str::<StateFile>(s.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())
    };
    match std::fs::metadata(&file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            // no state file: a first run, or one that was lost; a backup (if any) is better than nothing
            return match parse(&bak) {
                Ok(s) => {
                    note(warnings, WarningKind::Restored, "state.json was missing: restored from state.json.bak".into());
                    s
                }
                Err(_) => StateFile::default(),
            };
        }
        _ => {}
    }
    match parse(&file) {
        Ok(s) => s,
        Err(e) => {
            // keep the damaged file for inspection, whatever happens next
            let kept = keep_damaged(root, &file);
            match parse(&bak) {
                Ok(s) => {
                    note(warnings, WarningKind::Restored, format!("state.json is damaged ({e}): restored from state.json.bak, {kept}"));
                    s
                }
                Err(_) => {
                    note(warnings, WarningKind::Reset, format!("state.json is damaged ({e}) and there is no usable backup: every addon is off, {kept}"));
                    StateFile::default()
                }
            }
        }
    }
}

impl AddonHost {
    /// Opens (and creates) the addons folder, reads every installed manifest and the saved state.
    ///
    /// A state file that cannot be read or parsed never silently resets the user's choices: the last good copy (`state.json.bak`) is
    /// restored and a warning recorded ([`AddonHost::warnings`]). If both are damaged, the damaged file is kept (`state.json.corrupt`)
    /// before a fresh state is started (a missing file is simply a first run).
    pub fn open(root: &Path) -> AddonHost {
        let _ = std::fs::create_dir_all(root);
        package::finish_interrupted(root);
        let mut warnings = Vec::new();
        let state = load_state(root, &mut warnings);
        if !warnings.is_empty() {
            // put a good file back in place right away (the damaged one is already kept as .corrupt)
            if let Ok(text) = serde_json::to_string_pretty(&state) {
                let _ = write_state(root, &text);
            }
        }

        let host = AddonHost {
            root: root.to_path_buf(),
            inner: Mutex::new(Inner {
                addons: BTreeMap::new(),
                state,
                logs: Default::default(),
                explained: HashMap::new(),
                dev_sigs: HashMap::new(),
                broken: Vec::new(),
                storages: HashMap::new(),
                limits: HashMap::new(),
                strikes: HashMap::new(),
                warnings,
                checked: HashMap::new(),
                locales: HashMap::new(),
                task_runs: HashMap::new(),
            }),
            disk: Mutex::new(()),
            provider_strikes: Mutex::default(),
        };
        host.tidy_trials();
        host.rescan();
        host
    }

    /// Notes about the state file (restored from the backup, damaged, could not be saved). Empty when all is well.
    pub fn warnings(&self) -> Vec<Warning> {
        self.lock().warnings.clone()
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Folders in the addons folder that could not be used, and why (found by the last [`AddonHost::rescan`]).
    pub fn broken(&self) -> Vec<Broken> {
        self.lock().broken.clone()
    }

    pub(crate) fn disk(&self) -> MutexGuard<'_, ()> {
        self.disk.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Saves `state.json` (see [`write_state`]); a failure becomes a warning, never an error.
    pub(crate) fn save(&self, g: &mut Inner) {
        let text = match serde_json::to_string_pretty(&g.state) {
            Ok(t) => t,
            Err(e) => return note(&mut g.warnings, WarningKind::NotSaved, format!("state not saved: {e}")),
        };
        if let Err(e) = write_state(&self.root, &text) {
            note(&mut g.warnings, WarningKind::NotSaved, format!("state not saved: {e}"));
        }
    }

    /// Re-reads the folders. An addon dropped into the folder by hand passes the same checks as a package ([`package::read_folder`]) and shows
    /// up disabled, with nothing granted. The checks run again only for a folder whose files changed.
    ///
    /// The author's key counts here too: a folder that holds another author's addon under a known id inherits nothing.
    pub fn rescan(&self) {
        let _disk = self.disk();
        let known = self.lock().checked.clone();
        let mut checked = HashMap::new();
        let mut found = BTreeMap::new();
        let mut signers: HashMap<String, Option<Signer>> = HashMap::new();
        let mut broken = Vec::new();
        for e in std::fs::read_dir(&self.root).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Ok(meta) = std::fs::symlink_metadata(e.path()) else { continue };
            let link = meta.file_type().is_symlink() && e.path().is_dir();
            if name.starts_with('.') || !(meta.is_dir() || link) {
                continue;
            }
            let answer = if link {
                Err("the folder is a link: copy the real folder here, or load it in developer mode".to_string())
            } else {
                let sig = crate::dev::signature(&e.path());
                let answer = match known.get(&name) {
                    Some((old, a)) if *old == sig => a.clone(),
                    _ => package::read_folder(&e.path()).map(|p| (p.manifest, p.signer)).map_err(|e| e.to_string()),
                };
                checked.insert(name.clone(), (sig, answer.clone()));
                answer
            };
            let why = match answer {
                Ok((m, s)) if m.id == name => {
                    signers.insert(name.clone(), s);
                    found.insert(name, m);
                    continue;
                }
                Ok((m, _)) => format!("the folder must be named {}", m.id),
                Err(e) => e,
            };
            if broken.len() < 20 {
                broken.push(Broken { folder: name, message: why });
            }
        }
        let mut g = self.lock();
        let mut changed = false;
        g.locales.retain(|id, _| known.get(id).map(|k| k.0) == checked.get(id).map(|k| k.0));
        g.checked = checked;
        g.addons = found;
        g.broken = broken;
        let ids: Vec<String> = g.addons.keys().cloned().collect();
        for id in &ids {
            if !g.state.addons.contains_key(id) {
                g.state.addons.insert(id.clone(), Default::default());
                changed = true;
            }
            let signer = signers.get(id).and_then(Option::as_ref);
            let known = g.state.addons.get(id).and_then(|s| s.key.clone());
            if !same_author(known.as_deref(), signer, id) {
                self.forget(&mut g, id);
                g.state.addons.insert(id.clone(), Default::default());
                note(&mut g.warnings, WarningKind::OtherAuthor, format!("{id} was replaced by another author's addon: it starts from nothing"));
                changed = true;
            }
            let key = signer.map(|s| s.key.clone());
            if let Some(st) = g.state.addons.get_mut(id).filter(|s| s.key != key) {
                st.key = key;
                changed = true;
            }
            if let Some(st) = g.state.addons.get_mut(id) {
                changed |= crate::stops::remember(&mut st.handovers, signer, id);
            }
        }
        // state (enabled, grants, settings) goes only when the folder itself is gone; an unreadable manifest (a lock, a half-written file) keeps it
        let gone: Vec<String> = g.state.addons.keys().filter(|k| !ids.contains(k) && !self.root.join(k.as_str()).is_dir()).cloned().collect();
        for k in gone {
            g.state.addons.remove(&k);
            changed = true;
        }
        changed |= Self::keep_stops(&mut g);
        if changed {
            self.save(&mut g);
        }
    }

    pub(crate) fn declared_granted(g: &Inner, id: &str) -> Vec<Permission> {
        let (Some(m), Some(st)) = (g.addons.get(id), g.state.addons.get(id)) else { return Vec::new() };
        m.declared().into_iter().filter(|p| st.granted.contains(&p.to_string())).collect()
    }

    pub(crate) fn is_on(g: &Inner, id: &str) -> bool {
        g.state.addons.get(id).is_some_and(|s| s.enabled)
    }

    /// The granted permissions of an addon that is on (`disabled` otherwise).
    pub(crate) fn on_and_granted(g: &Inner, id: &str) -> Result<Vec<Permission>, ApiError> {
        if !Self::is_on(g, id) {
            return Err(ApiError::new("disabled", "the addon is off"));
        }
        Ok(Self::declared_granted(g, id))
    }

    /// Forgets the theme in use when it belongs to `id`.
    pub(crate) fn drop_theme_of(g: &mut Inner, id: &str) {
        if g.state.theme.as_deref().is_some_and(|t| t.starts_with(&format!("{id}/"))) {
            g.state.theme = None;
        }
    }

    fn info_of(g: &Inner, id: &str) -> Option<AddonInfo> {
        let m = g.addons.get(id)?;
        let st = g.state.addons.get(id).cloned().unwrap_or_default();
        let permissions = m.declared().into_iter().map(|p| PermInfo::of(&p, st.granted.contains(&p.to_string()))).collect();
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
            entry: m.entry.clone(),
            exe_roots: st.exe_roots.clone(),
            overrides: m.overrides.clone(),
            enabled: st.enabled,
            error: st.error.clone(),
            permissions,
            contributes: m.contributes.clone(),
            settings,
            storage_bytes: g.storages.get(id).map(Storage::used).unwrap_or(0),
            dev_path: st.dev_path.as_deref().map(|p| p.strip_prefix(r"\\?\").unwrap_or(p).to_string()),
            whats_new: m.whats_new.clone(),
            fingerprint: st.key.as_deref().map(sign::fingerprint),
            update_host: m.update_host().filter(|_| st.key.is_some()),
            stopped: Self::stopped(g, id),
        })
    }

    pub fn list(&self) -> Vec<AddonInfo> {
        let g = self.lock();
        g.addons.keys().filter_map(|id| Self::info_of(&g, id)).collect()
    }

    pub fn info(&self, id: &str) -> Option<AddonInfo> {
        Self::info_of(&self.lock(), id)
    }

    // ---- install / remove

    /// Installs a folder or a `.hexaddon` file. A `<file>.sha256` next to a file is checked when it exists.
    ///
    /// Two things need the user's word first, and are refused with `ask:other_author:<id>` or `ask:older:<id>:<installed version>` until `yes` has it.
    pub fn install_path(&self, path: &Path, yes: Yes) -> Result<InstallOutcome, String> {
        let pkg = if path.is_dir() {
            package::read_folder(path)
        } else {
            let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
            let mut side = path.as_os_str().to_owned();
            side.push(".sha256");
            if let Ok(text) = std::fs::read_to_string(PathBuf::from(side)) {
                sign::verify_sidecar(&bytes, &text)?;
            }
            package::read_zip(&bytes)
        }
        .map_err(|e| e.to_string())?;
        self.install_package(pkg, None, yes)
    }

    /// `dev_path`: the developer's folder it comes from; an ordinary install over a linked addon ends the link.
    pub(crate) fn install_package(&self, pkg: package::Package, dev_path: Option<String>, yes: Yes) -> Result<InstallOutcome, String> {
        let _disk = self.disk();
        let done = self.put_in_place(pkg, dev_path, yes, false)?;
        // the user chose this version: an update that waits or is being tried is history
        self.end_trial(&done.id);
        self.drop_waiting(&done.id);
        Ok(done)
    }

    /// Exchanges the files and brings the state in line. The caller holds [`AddonHost::disk`]. `keep`: the old version stays on the disk.
    pub(crate) fn put_in_place(&self, pkg: package::Package, dev_path: Option<String>, yes: Yes, keep: bool) -> Result<InstallOutcome, String> {
        let id = pkg.manifest.id.clone();
        let (old, known) = {
            let g = self.lock();
            if dev_path.is_none() {
                crate::stops::refuse(&g.state.stops, &pkg)?;
            }
            (g.addons.get(&id).map(|m| m.version.clone()), g.state.addons.get(&id).and_then(|s| s.key.clone()))
        };
        // the state counts even when the folder could not be read just now: its grants are still there
        let other = !same_author(known.as_deref(), pkg.signer.as_ref(), &id);
        if other && dev_path.is_some() {
            return Err(format!("{id} is installed from its author's package. Remove it in Hex first, or give yours another id"));
        }
        if other && !yes.other_author {
            return Err(format!("ask:other_author:{id}"));
        }
        if let Some(have) = old.as_ref().filter(|have| !other && dev_path.is_none() && !yes.older && crate::semver::newer(have, &pkg.manifest.version)) {
            return Err(format!("ask:older:{id}:{have}"));
        }
        package::install_keeping(&self.root, &pkg, keep).map_err(|e| e.to_string())?;
        let mut g = self.lock();
        if other {
            self.forget(&mut g, &id);
        }
        g.addons.insert(id.clone(), pkg.manifest.clone());
        let st = g.state.addons.entry(id.clone()).or_default();
        // an update keeps what the user granted, as far as the new manifest still declares it
        let declared: Vec<String> = pkg.manifest.declared().iter().map(|p| p.to_string()).collect();
        st.granted.retain(|p| declared.contains(p));
        st.error = None;
        st.dev_path = dev_path;
        st.key = pkg.signer.as_ref().map(|s| s.key.clone());
        crate::stops::remember(&mut st.handovers, pkg.signer.as_ref(), &id);
        st.skip = None;
        let replaced = old.filter(|_| !other);
        if replaced.is_none() {
            st.enabled = false;
            st.granted.clear();
        }
        let needs_grant: Vec<String> = declared.into_iter().filter(|p| !st.granted.contains(p)).collect();
        g.storages.remove(&id);
        g.locales.remove(&id);
        Self::prune_overrides(&mut g, None);
        self.save(&mut g);
        Ok(InstallOutcome { id, name: pkg.manifest.name, version: pkg.manifest.version, replaced, signed: pkg.signer.is_some(), needs_grant })
    }

    /// Drops what is kept in memory about an addon whose files have changed.
    pub(crate) fn forget_running(g: &mut Inner, id: &str) {
        g.storages.remove(id);
        g.limits.remove(id);
        g.strikes.remove(id);
        g.locales.remove(id);
        g.task_runs.retain(|k, _| !k.starts_with(&format!("{id}/")));
    }

    /// Drops everything Hex keeps about an addon - choices, grants, data - but not its files and not its place in the list.
    fn forget(&self, g: &mut Inner, id: &str) {
        g.state.addons.remove(id);
        g.state.trials.remove(id);
        g.dev_sigs.remove(id);
        g.logs.clear(id);
        Self::forget_running(g, id);
        Self::prune_overrides(g, None);
        Self::drop_theme_of(g, id);
        for end in ["json", "json.bak", "json.corrupt", "json.prev"] {
            let _ = std::fs::remove_file(self.root.join(".data").join(format!("{id}.{end}")));
        }
    }

    pub fn remove(&self, id: &str) -> Result<(), String> {
        if !crate::manifest::valid_id(id) {
            return Err("bad id".into());
        }
        let _disk = self.disk();
        let mut g = self.lock();
        if !g.addons.contains_key(id) {
            return Err("not installed".into());
        }
        g.addons.remove(id);
        self.forget(&mut g, id);
        self.save(&mut g);
        drop(g);
        let _ = std::fs::remove_dir_all(self.root.join(id));
        let _ = std::fs::remove_dir_all(package::previous(&self.root, id));
        self.drop_waiting(id);
        Ok(())
    }

    // ---- state

    pub fn set_enabled(&self, id: &str, on: bool) -> Result<(), String> {
        let mut g = self.lock();
        if !g.addons.contains_key(id) {
            return Err("not installed".into());
        }
        let dev_mode = g.state.dev_mode;
        let st = g.state.addons.entry(id.to_string()).or_default();
        if on && st.dev_path.is_some() && !dev_mode {
            return Err("turn on developer mode first".into());
        }
        if let Some(why) = Self::stopped(&g, id).filter(|_| on) {
            return Err(format!("stopped:{why}"));
        }
        let st = g.state.addons.entry(id.to_string()).or_default();
        st.enabled = on;
        if on {
            st.error = None;
        }
        if !on {
            Self::drop_theme_of(&mut g, id);
        }
        g.strikes.remove(id);
        Self::prune_overrides(&mut g, None);
        self.save(&mut g);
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
        if !on && p == Permission::Theme {
            Self::drop_theme_of(&mut g, id);
        }
        Self::prune_overrides(&mut g, None);
        self.save(&mut g);
        Ok(())
    }

    /// Grants everything the manifest declares (the "Allow and turn on" button).
    pub fn grant_all(&self, id: &str) -> Result<(), String> {
        let mut g = self.lock();
        let m = g.addons.get(id).ok_or("not installed")?;
        // "Allow and turn on" never covers the two permissions that reach outside the addon: starting programs and replacing an
        // integration. Those are granted one by one, on purpose.
        let all: Vec<String> = m.declared().into_iter().filter(|p| !p.alone()).map(|p| p.to_string()).collect();
        let st = g.state.addons.entry(id.to_string()).or_default();
        let keep: Vec<String> = st.granted.iter().filter(|p| p.as_str() == "launch.exe" || p.starts_with("override:")).cloned().collect();
        st.granted = all;
        st.granted.extend(keep);

        self.save(&mut g);
        Ok(())
    }

    /// Switches an addon off with a reason (disable-on-error).
    pub fn disable_with_error(&self, id: &str, reason: &str) {
        let mut g = self.lock();
        if let Some(st) = g.state.addons.get_mut(id) {
            st.enabled = false;
            st.error = Some(content::clean_text(&json!(reason), 160).unwrap_or_default());
        }
        Self::drop_theme_of(&mut g, id);
        Self::prune_overrides(&mut g, Some(&format!("the addon was switched off ({reason}): back to the built-in integration")));
        self.save(&mut g);
    }

    /// The UI reports a timeout / crash / broken answer. Returns true when this was the strike that switched the addon off.
    pub fn strike(&self, id: &str, reason: &str, now_ms: u64) -> bool {
        let off = {
            let mut g = self.lock();
            if g.state.dev_mode {
                g.logs.push(id, "error", "hex", reason);
                // the author is right there, fixing it: tell them, keep it on
                if g.state.addons.get(id).is_some_and(|s| s.dev_path.is_some()) {
                    return false;
                }
            }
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
        self.save(&mut g);
        Ok(Self::info_of(&g, id).map(|i| i.settings).unwrap_or_default())
    }

    // ---- themes

    /// Themes of the enabled addons that hold the `theme` permission.
    pub fn themes(&self) -> Vec<ThemeInfo> {
        let g = self.lock();
        let mut out = Vec::new();
        for (id, m) in &g.addons {
            let enabled = Self::is_on(&g, id);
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
            self.save(&mut g);
        }
        found
    }

    pub fn set_active_theme(&self, choice: Option<(&str, &str)>) -> Result<Option<ThemeInfo>, String> {
        match choice {
            None => {
                let mut g = self.lock();
                g.state.theme = None;
                self.save(&mut g);
                Ok(None)
            }
            Some((addon, theme)) => {
                let t = self
                    .themes()
                    .into_iter()
                    .find(|t| t.addon == addon && t.id == theme)
                    .ok_or("no such theme (is the addon on, with the theme permission?)")?;
                let mut g = self.lock();
                g.state.theme = Some(format!("{addon}/{theme}"));
                self.save(&mut g);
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
            (m.entry.clone(), Self::is_on(&g, id))
        };
        if !ok {
            return Err(ApiError::new("disabled", "the addon is off"));
        }
        let rel = entry.ok_or_else(|| ApiError::new("not_found", "no entry script"))?;
        let file =
            package::file_in(&self.root.join(id), &rel, package::MAX_ENTRY as u64).ok_or_else(|| ApiError::new("failed", "the script cannot be read"))?;
        std::fs::read_to_string(file).map_err(|e| ApiError::new("failed", e.to_string()))
    }

    /// An image of the package for the protocol handler: only png / jpg / webp under the addon's folder.
    pub fn asset(&self, id: &str, rel: &str) -> Option<(Vec<u8>, &'static str)> {
        if !is_image_path(rel) || !safe_rel_path(rel) {
            return None;
        }
        if !self.lock().addons.contains_key(id) {
            return None;
        }
        let p = package::file_in(&self.root.join(id), rel, package::MAX_FILE)?;
        Some((std::fs::read(&p).ok()?, mime_of(rel)))
    }

    // ---- content coming back from the addon

    /// Tiles (`"tiles"`) or library games (`"games"`) returned by an addon handler, reduced to safe data.
    pub fn sanitize(&self, id: &str, kind: &str, value: &Value) -> Result<Vec<Item>, ApiError> {
        match kind {
            "tiles" => self.explained(id, "home.section", |a| explain::list(List::Tiles, value, a)),
            "games" => self.explained(id, "library.games", |a| explain::list(List::Games, value, a)),
            _ => {}
        }
        let g = self.lock();
        let granted = Self::on_and_granted(&g, id)?;
        let policy = Self::policy(&g, id);
        let rules = |require_launch: bool, allow_game: bool, max: usize| ItemRules { require_launch, policy: &policy, allow_game, max };
        match kind {
            "tiles" if granted.contains(&Permission::HomeSections) => {
                Ok(content::sanitize_items(value, rules(false, granted.contains(&Permission::GamesRead), content::MAX_TILES)))
            }
            "games" if granted.contains(&Permission::LibrarySource) => Ok(content::sanitize_items(value, rules(true, false, 500))),
            "tiles" | "games" => Err(ApiError::new("denied", "permission not granted")),
            _ => Err(ApiError::new("bad_params", "unknown kind")),
        }
    }

    /// Re-checks a launch target the UI hands back for execution.
    pub fn check_launch(&self, id: &str, launch: &Value) -> Result<Launch, ApiError> {
        let g = self.lock();
        let granted = Self::on_and_granted(&g, id)?;
        let provider = granted.iter().any(|p| matches!(p, Permission::Override(_)));
        let wanted = granted.contains(&Permission::HomeSections)
            || granted.contains(&Permission::LibrarySource)
            || granted.contains(&Permission::GameActions)
            || granted.contains(&Permission::Commands)
            || granted.contains(&Permission::StoreData)
            || granted.contains(&Permission::StoreProvider);
        if !wanted && !provider {
            return Err(ApiError::new("denied", "permission not granted"));
        }
        content::check_launch(launch, &Self::policy(&g, id)).map_err(Self::no_launch)
    }

    pub(crate) fn no_launch(why: NoLaunch) -> ApiError {
        match why {
            NoLaunch::Refused => ApiError::new("link_refused", crate::links::REFUSED),
            NoLaunch::Bad => ApiError::new("bad_params", "launch target not allowed"),
        }
    }

    /// What this addon may have opened right now: programs only inside the folders the user picked and only with `launch.exe`, start links
    /// only of the integrations it answers for.
    pub(crate) fn policy(g: &Inner, id: &str) -> Policy {
        let exe = Self::declared_granted(g, id).contains(&Permission::LaunchExe);
        Policy {
            roots: g.state.addons.get(id).filter(|_| exe).map(|s| s.exe_roots.clone()).unwrap_or_default(),
            answers_for: g.state.overrides.iter().filter(|(b, a)| *a == id && Self::override_caps(g, b, a).is_some()).map(|(b, _)| b.clone()).collect(),
        }
    }

    /// May its answers name a library game to start?
    pub(crate) fn may_play(g: &Inner, id: &str) -> bool {
        Self::declared_granted(g, id).contains(&Permission::GamesRead)
    }

    /// The user picks a folder for an addon's programs. Only for an addon that declared `launch.exe`; never a system folder.
    pub fn add_exe_root(&self, id: &str, path: &str) -> Result<(), String> {
        let path = programs::trimmed(path.trim()).to_string();
        if !programs::valid_root(&path) {
            return Err("this folder cannot be used (pick the folder with the programs: not a whole disk or home folder, not a folder of the system)".into());
        }
        let mut g = self.lock();
        let m = g.addons.get(id).ok_or("not installed")?;
        if !m.declared().contains(&Permission::LaunchExe) {
            return Err("the addon did not declare launch.exe".into());
        }
        let st = g.state.addons.entry(id.to_string()).or_default();
        if st.exe_roots.len() >= 8 {
            return Err("at most 8 folders".into());
        }
        if !st.exe_roots.iter().any(|r| programs::same(r, &path)) {
            st.exe_roots.push(path);
        }
        self.save(&mut g);
        Ok(())
    }

    pub fn remove_exe_root(&self, id: &str, path: &str) -> Result<(), String> {
        let mut g = self.lock();
        let st = g.state.addons.get_mut(id).ok_or("not installed")?;
        st.exe_roots.retain(|r| !programs::same(r, path));
        // programs confirmed under a removed folder must be confirmed again if the folder returns
        let roots = st.exe_roots.clone();
        st.exe_confirmed.retain(|e| {
            let program = serde_json::from_str::<Vec<String>>(e).ok().and_then(|c| c.into_iter().next());
            program.is_some_and(|p| roots.iter().any(|r| programs::within(&p, r)))
        });
        self.save(&mut g);
        Ok(())
    }

    /// Has the user confirmed this very command of this addon? Other arguments are another command: a harmless first start must not
    /// open the way for the same program with different ones.
    pub fn command_confirmed(&self, id: &str, exe: &str, args: &[String]) -> bool {
        let key = Self::command_key(exe, args);
        self.lock().state.addons.get(id).is_some_and(|s| s.exe_confirmed.contains(&key))
    }

    pub fn confirm_command(&self, id: &str, exe: &str, args: &[String]) {
        let key = Self::command_key(exe, args);
        let mut g = self.lock();
        if let Some(st) = g.state.addons.get_mut(id) {
            if !st.exe_confirmed.contains(&key) {
                if st.exe_confirmed.len() >= 64 {
                    st.exe_confirmed.remove(0);
                }
                st.exe_confirmed.push(key);
            }
        }
        self.save(&mut g);
    }

    fn command_key(exe: &str, args: &[String]) -> String {
        json!(std::iter::once(exe).chain(args.iter().map(String::as_str)).collect::<Vec<_>>()).to_string()
    }

    // ---- the gate

    /// Every `hex.*` call from an addon lands here. See the module docs for the order of the checks.
    pub fn call(&self, id: &str, method: &str, params: &Value, now_ms: u64) -> Result<Outcome, ApiError> {
        let r = self.checked_call(id, method, params, now_ms);
        if let Err(e) = &r {
            self.dev_note(id, "warn", &format!("hex.{} refused: {e}", method.chars().take(40).collect::<String>()));
        }
        r
    }

    fn checked_call(&self, id: &str, method: &str, params: &Value, now_ms: u64) -> Result<Outcome, ApiError> {
        let mut g = self.lock();
        let Some(manifest) = g.addons.get(id) else { return Err(ApiError::new("not_found", "not installed")) };
        let Some(st) = g.state.addons.get(id) else { return Err(ApiError::new("not_found", "not installed")) };
        if !st.enabled {
            return Err(ApiError::new("disabled", "the addon is off"));
        }
        let need =
            method_need(method).ok_or_else(|| ApiError::new("unknown_method", format!("no such method: {}", method.chars().take(40).collect::<String>())))?;
        // the sandbox's own console goes through "log" whatever the version; everything else keeps to the number in the manifest
        if method != "log" && method_since(method) > manifest.api_version {
            let since = method_since(method);
            return Err(ApiError::new("api_version", format!("hex.{method} needs API {since}: write \"apiVersion\": {since} in hexaddon.json")));
        }
        let granted = Self::declared_granted(&g, id);
        let (version, api) = (manifest.version.clone(), manifest.api_version);
        let declares = |p: &Permission| manifest.declared().contains(p);
        let denied = |p: &Permission| {
            let why = if declares(p) { "is not granted by the user" } else { "is not in \"permissions\" of hexaddon.json" };
            ApiError::new("denied", format!("permission {p} {why}"))
        };
        let refusal = match &need {
            Need::One(p) if !granted.contains(p) => Some(denied(p)),
            _ => None,
        };
        let mut net_rules: Vec<String> = Vec::new();
        if !g.limits.entry(id.to_string()).or_default().allow(method, now_ms) {
            return Err(ApiError::new("rate_limited", format!("too many calls of hex.{method}: {}", crate::ratelimit::limit_of(method))));
        }
        match &need {
            Need::Nothing => {}
            Need::One(_) => {
                if let Some(e) = refusal {
                    return Err(e);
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
            // apiVersion is the contract the addon runs under (its own manifest's), hostApiVersion the newest one this Hex speaks
            "host.info" => Ok(Outcome::Value(json!({ "apiVersion": api, "hostApiVersion": crate::API_VERSION, "version": version }))),
            "permissions.list" => Ok(Outcome::Value(json!(granted.iter().map(ToString::to_string).collect::<Vec<_>>()))),
            "refresh" => Ok(Outcome::Refresh),
            "log" => {
                if g.state.dev_mode {
                    let level = crate::logs::level_of(params.get("level").and_then(Value::as_str).unwrap_or("info"));
                    g.logs.push(id, level, "addon", params.get("text").and_then(Value::as_str).unwrap_or(""));
                }
                Ok(Outcome::Value(json!(true)))
            }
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
            "i18n.t" => {
                let key = params.get("key").and_then(Value::as_str).filter(|k| !k.is_empty() && k.len() <= 80).ok_or_else(|| bad("key is required"))?;
                let lang = params.get("lang").and_then(Value::as_str).filter(|l| l.len() <= 5).unwrap_or("en").to_string();
                let vars = params.get("vars").and_then(Value::as_object);
                let text = Self::translate(&mut g, &self.root, id, key, &lang, vars);
                Ok(Outcome::Value(Value::String(text)))
            }
            "games.list" => Ok(Outcome::Games { activity: granted.contains(&Permission::GamesActivity), id: None }),
            "games.get" => {
                let game = params.get("id").and_then(Value::as_str).filter(|s| !s.is_empty() && s.len() <= 128).ok_or_else(|| bad("id is required"))?;
                Ok(Outcome::Games { activity: granted.contains(&Permission::GamesActivity), id: Some(game.to_string()) })
            }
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

// ---- integration providers, overrides and fallback

/// Three failures of an overriding addon inside ten minutes switch the integration back to the built-in code for good (until the user
/// chooses the addon again). Every single failure already falls back for that one call.
pub const PROVIDER_STRIKES: usize = 3;

/// A scheduled task never runs more often than this, whatever the manifest says.
pub const MIN_TASK_MS: u64 = 15 * 60 * 1000;
/// Tasks start no earlier than this after the app started (nothing heavy during boot).
pub const TASK_GRACE_MS: u64 = 60 * 1000;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub addon: String,
    pub addon_name: Text,
    pub capabilities: Vec<&'static str>,
    pub enabled: bool,
    /// `override:<id>` is granted: only then can the user switch to it.
    pub granted: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveOverride {
    pub addon: String,
    pub addon_name: Text,
    pub capabilities: Vec<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub capabilities: Vec<&'static str>,
    /// The capabilities an addon can take over in this API version.
    pub overridable: Vec<&'static str>,
    pub active: Option<ActiveOverride>,
    pub candidates: Vec<Candidate>,
    /// Why the host went back to the built-in code on its own (cleared when the user picks an addon again).
    pub fallback: Option<String>,
}

/// Who answers a capability right now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Route {
    /// `builtin` or `addon`.
    pub source: &'static str,
    pub addon: Option<String>,
}

impl Route {
    fn builtin() -> Route {
        Route { source: "builtin", addon: None }
    }
}

impl AddonHost {
    /// Capabilities `addon` answers for `builtin` right now: it lists the integration in `overrides`, is on, and holds `override:<builtin>`.
    fn override_caps(g: &Inner, builtin: &str, addon: &str) -> Option<Vec<Capability>> {
        let m = g.addons.get(addon)?;
        let decl = m.contributes.provider.as_ref()?;
        let on = Self::is_on(g, addon);
        if !on || !m.overrides.iter().any(|o| o == builtin) || !Self::declared_granted(g, addon).contains(&Permission::Override(builtin.to_string())) {
            return None;
        }
        let b = providers::builtin(builtin)?;
        Some(decl.caps().into_iter().filter(|c| c.overridable() && b.caps.contains(c)).collect())
    }

    /// Drops overrides that are no longer valid (the addon was switched off, removed, lost the permission or the declaration). With
    /// `reason` the user is told why, on the integration's row.
    pub(crate) fn prune_overrides(g: &mut Inner, reason: Option<&str>) {
        let stale: Vec<String> = g.state.overrides.iter().filter(|(b, a)| Self::override_caps(g, b, a).is_none()).map(|(b, _)| b.clone()).collect();
        for b in stale {
            g.state.overrides.remove(&b);
            if let Some(r) = reason {
                g.state.fallbacks.insert(b, r.chars().filter(|c| !c.is_control()).take(160).collect());
            }
        }
    }

    /// Every integration with what it can do, who answers for it now, and the addons that could.
    pub fn providers(&self) -> Vec<ProviderInfo> {
        let g = self.lock();
        providers::BUILTIN
            .iter()
            .map(|b| {
                let active = g.state.overrides.get(b.id).and_then(|a| {
                    let caps = Self::override_caps(&g, b.id, a)?;
                    Some(ActiveOverride { addon: a.clone(), addon_name: g.addons.get(a)?.name.clone(), capabilities: caps.iter().map(|c| c.key()).collect() })
                });
                let candidates = g
                    .addons
                    .values()
                    .filter(|m| m.overrides.iter().any(|o| o == b.id))
                    .map(|m| Candidate {
                        addon: m.id.clone(),
                        addon_name: m.name.clone(),
                        capabilities: m.contributes.provider.as_ref().map(|d| d.caps().iter().map(|c| c.key()).collect()).unwrap_or_default(),
                        enabled: Self::is_on(&g, &m.id),
                        granted: Self::declared_granted(&g, &m.id).contains(&Permission::Override(b.id.to_string())),
                    })
                    .collect();
                ProviderInfo {
                    id: b.id,
                    name: b.name,
                    capabilities: b.caps.iter().map(|c| c.key()).collect(),
                    overridable: b.caps.iter().filter(|c| c.overridable()).map(|c| c.key()).collect(),
                    active,
                    candidates,
                    fallback: g.state.fallbacks.get(b.id).cloned(),
                }
            })
            .collect()
    }

    /// Switches an integration to an addon. `acknowledged` must be true: the UI shows the warning first (the addon will see which games
    /// you own and decide what starts), and this refuses to act without it.
    pub fn set_override(&self, builtin: &str, addon: &str, acknowledged: bool) -> Result<(), String> {
        if !providers::is_builtin(builtin) {
            return Err("no such integration".into());
        }
        if !acknowledged {
            return Err("the warning was not confirmed".into());
        }
        let mut g = self.lock();
        let m = g.addons.get(addon).ok_or("not installed")?;
        if !m.overrides.iter().any(|o| o == builtin) {
            return Err("the addon does not override this integration".into());
        }
        if !Self::is_on(&g, addon) {
            return Err("turn the addon on first".into());
        }
        if !Self::declared_granted(&g, addon).contains(&Permission::Override(builtin.to_string())) {
            return Err(format!("permission override:{builtin} is not granted"));
        }
        g.state.overrides.insert(builtin.to_string(), addon.to_string());
        g.state.fallbacks.remove(builtin);
        self.provider_ok(builtin);
        self.save(&mut g);
        Ok(())
    }

    /// Back to the built-in integration.
    pub fn clear_override(&self, builtin: &str) -> Result<(), String> {
        if !providers::is_builtin(builtin) {
            return Err("no such integration".into());
        }
        let mut g = self.lock();
        g.state.overrides.remove(builtin);
        g.state.fallbacks.remove(builtin);
        self.provider_ok(builtin);
        self.save(&mut g);
        Ok(())
    }

    /// Who answers `cap` of `builtin`: the addon only while the override is valid right now AND the addon declared that capability.
    pub fn route(&self, builtin: &str, cap: &str) -> Route {
        let g = self.lock();
        let (Some(addon), Some(cap)) = (g.state.overrides.get(builtin), Capability::parse(cap)) else { return Route::builtin() };
        match Self::override_caps(&g, builtin, addon) {
            Some(caps) if cap.overridable() && caps.contains(&cap) => Route { source: "addon", addon: Some(addon.clone()) },
            _ => Route::builtin(),
        }
    }

    /// The UI saw the overriding addon fail or time out for `builtin` (the call itself already fell back to the built-in code).
    /// Returns true when this was the failure that switched the integration back for good.
    pub fn provider_failed(&self, builtin: &str, reason: &str, now_ms: u64) -> bool {
        let mut g = self.lock();
        if !g.state.overrides.contains_key(builtin) {
            return false;
        }
        let mut all = self.provider_strikes.lock().unwrap_or_else(|e| e.into_inner());
        let list = all.entry(builtin.to_string()).or_default();
        list.retain(|t| now_ms.saturating_sub(*t) < STRIKE_WINDOW_MS);
        list.push(now_ms);
        if list.len() < PROVIDER_STRIKES {
            return false;
        }
        all.remove(builtin);
        drop(all);
        g.state.overrides.remove(builtin);
        let why: String = reason.chars().filter(|c| !c.is_control()).take(120).collect();
        g.state.fallbacks.insert(builtin.to_string(), format!("the addon failed repeatedly ({why}): back to the built-in integration"));
        self.save(&mut g);
        true
    }

    /// A good answer: earlier failures no longer count. Runs on the thread of the window, so it never waits for the state, which is held while its
    /// file is written.
    pub fn provider_ok(&self, builtin: &str) {
        self.provider_strikes.lock().unwrap_or_else(|e| e.into_inner()).remove(builtin);
    }

    /// What an overriding addon returned for `cap`, reduced to safe data. Refused unless `addon` is the one the route names right now.
    pub fn sanitize_provider(&self, addon: &str, builtin: &str, cap: &str, value: &Value) -> Result<Value, ApiError> {
        if self.route(builtin, cap).addon.as_deref() != Some(addon) {
            return Err(ApiError::new("denied", "this addon does not answer for that integration"));
        }
        let policy = Self::policy(&self.lock(), addon);
        self.explained(addon, &format!("provider.{cap}"), |a| match cap {
            "library" => explain::list(List::ProviderGames, value, a),
            "storeData" => explain::list(List::Offers, value, a),
            "launch" => explain::no_launch(value.get("launch").unwrap_or(&Value::Null), a.policy).into_iter().collect(),
            _ => explain::art(value, a),
        });
        match Capability::parse(cap) {
            Some(Capability::Library) => Ok(to_json(&providers::sanitize_games(value, &policy))),
            Some(Capability::Launch) => providers::sanitize_launch_answer(value, &policy).map(|l| to_json(&l)).map_err(Self::no_launch),
            Some(Capability::Art) => Ok(to_json(&providers::sanitize_art(value))),
            Some(Capability::StoreData) => Ok(to_json(&providers::sanitize_store_items(value))),
            _ => Err(ApiError::new("bad_params", "capability cannot be overridden")),
        }
    }

    // ---- rich contributions: answers of panels, store sources, metadata providers and hooks

    /// `"panel"` (UI kit tree), `"store"` (deals / prices), `"metadata"`, `"hook"` (`{ toast }`), `"command"` and
    /// `"action"` ([`content::Answer`]): each needs its own permission, and the
    /// answer is reduced to safe data here, never in the page.
    pub fn sanitize_rich(&self, id: &str, kind: &str, value: &Value) -> Result<Value, ApiError> {
        let asked = match kind {
            "panel" => "game.panel",
            "store" => "store.data",
            "metadata" => "metadata.get",
            "hook" => "launch hook",
            "command" => "command.run",
            _ => "the answer to a press",
        };
        self.explained(id, asked, |a| match kind {
            "panel" => explain::panel(value, a),
            "store" => explain::list(List::Offers, value, a),
            "metadata" => explain::metadata(value, a),
            "hook" => explain::hook(value),
            _ => explain::answer(value, a.policy, a.games_read),
        });
        let g = self.lock();
        let granted = Self::on_and_granted(&g, id)?;
        let need = |p: Permission| if granted.contains(&p) { Ok(()) } else { Err(ApiError::new("denied", "permission not granted")) };
        match kind {
            "panel" => {
                need(Permission::GamePanels)?;
                crate::uikit::sanitize_panel(value).map(|n| to_json(&n)).ok_or_else(|| ApiError::new("bad_params", "not a panel"))
            }
            "store" => {
                need(Permission::StoreData)?;
                Ok(to_json(&providers::sanitize_store_items(value)))
            }
            "metadata" => {
                need(Permission::Metadata)?;
                Ok(to_json(&providers::sanitize_metadata(value)))
            }
            "hook" => {
                need(Permission::LaunchHooks)?;
                Ok(json!({ "toast": value.get("toast").and_then(|t| content::clean_text(t, 120)) }))
            }
            "command" => {
                need(Permission::Commands)?;
                Ok(to_json(&content::sanitize_answer(value, &Self::policy(&g, id), Self::may_play(&g, id))))
            }
            // the answer to a press on a tile of its own or on one of its actions
            "action" => {
                if ![Permission::HomeSections, Permission::LibrarySource, Permission::GameActions].iter().any(|p| granted.contains(p)) {
                    return Err(ApiError::new("denied", "permission not granted"));
                }
                Ok(to_json(&content::sanitize_answer(value, &Self::policy(&g, id), Self::may_play(&g, id))))
            }
            _ => Err(ApiError::new("bad_params", "unknown kind")),
        }
    }

    /// Scheduled tasks that are due now, as `(addon, task)`. Marks them as started, so asking again right away returns nothing: the
    /// interval (never under 15 minutes), the start-up grace period and "at most 2 per ask" are enforced here, not in the page.
    pub fn due_tasks(&self, now_ms: u64) -> Vec<(String, String)> {
        let mut g = self.lock();
        if now_ms < TASK_GRACE_MS {
            return Vec::new();
        }
        let mut due = Vec::new();
        'all: for (id, m) in &g.addons {
            if m.entry.is_none() || !Self::is_on(&g, id) || !Self::declared_granted(&g, id).contains(&Permission::Background) {
                continue;
            }
            for t in &m.contributes.tasks {
                let every = (t.every_minutes as u64 * 60_000).max(MIN_TASK_MS);
                let key = format!("{id}/{}", t.id);
                if g.task_runs.get(&key).is_none_or(|last| now_ms.saturating_sub(*last) >= every) {
                    due.push((id.clone(), t.id.clone(), key));
                    if due.len() >= 2 {
                        break 'all;
                    }
                }
            }
        }
        for (_, _, key) in &due {
            g.task_runs.insert(key.clone(), now_ms);
        }
        due.into_iter().map(|(a, t, _)| (a, t)).collect()
    }

    /// The image of an addon wallpaper (bytes, file extension), only while the addon is on and holds `wallpapers`. The app copies it
    /// into the wallpapers folder, where the normal wallpaper rules apply.
    pub fn wallpaper_file(&self, addon: &str, id: &str) -> Result<(Vec<u8>, &'static str), ApiError> {
        let rel = {
            let g = self.lock();
            let m = g.addons.get(addon).ok_or_else(|| ApiError::new("not_found", "not installed"))?;
            if !Self::on_and_granted(&g, addon)?.contains(&Permission::Wallpapers) {
                return Err(ApiError::new("denied", "permission not granted"));
            }
            m.contributes.wallpapers.iter().find(|w| w.id == id).map(|w| w.image.clone()).ok_or_else(|| ApiError::new("not_found", "no such wallpaper"))?
        };
        let (bytes, mime) = self.asset(addon, &rel).ok_or_else(|| ApiError::new("not_found", "image missing"))?;
        let ext = match mime {
            "image/png" => "png",
            "image/webp" => "webp",
            _ => "jpg",
        };
        Ok((bytes, ext))
    }

    /// `hex.i18n.t(key, vars)`: the addon's own language files (`contributes.locales`), the requested language (`pt` serves `pt-BR` too) first, then `en`, then any.
    fn translate(g: &mut Inner, root: &Path, id: &str, key: &str, lang: &str, vars: Option<&Map<String, Value>>) -> String {
        if !g.locales.contains_key(id) {
            let mut all = HashMap::new();
            if let Some(m) = g.addons.get(id) {
                for (l, rel) in &m.contributes.locales {
                    let parsed = package::file_in(&root.join(id), rel, 64 * 1024)
                        .and_then(|p| std::fs::read_to_string(p).ok())
                        .and_then(|s| serde_json::from_str::<BTreeMap<String, Value>>(s.trim_start_matches('\u{feff}')).ok())
                        .map(|m| {
                            m.into_iter()
                                .filter_map(|(k, v)| {
                                    Some((k, v.as_str()?.chars().filter(|c| !c.is_control() || *c == '\n').take(crate::texts::MAX_TEXT).collect::<String>()))
                                })
                                .take(crate::texts::MAX_KEYS)
                                .collect::<BTreeMap<_, _>>()
                        });
                    if let Some(map) = parsed {
                        all.insert(l.clone(), map);
                    }
                }
            }
            g.locales.insert(id.to_string(), all);
        }
        let all = &g.locales[id];
        let text = crate::texts::in_lang(all.iter().filter(|(_, m)| m.contains_key(key)), lang)
            .and_then(|m| m.get(key))
            .or_else(|| all.get("en").and_then(|m| m.get(key)))
            .or_else(|| all.values().find_map(|m| m.get(key)));
        let text = text.cloned().unwrap_or_else(|| key.chars().take(80).collect());
        let value = |k: &str| {
            let s = match vars?.iter().take(8).find(|(n, _)| *n == k)?.1 {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                Value::Bool(b) => b.to_string(),
                _ => return None,
            };
            Some(s.chars().filter(|c| !c.is_control()).take(80).collect::<String>())
        };
        // one pass: what a value holds is never filled in again
        let (mut out, mut rest) = (String::new(), text.as_str());
        while let Some(at) = rest.find('{') {
            out.push_str(&rest[..at]);
            rest = &rest[at..];
            let filled = rest.find('}').and_then(|end| Some((value(&rest[1..end])?, end + 1)));
            let (piece, used) = filled.unwrap_or_else(|| ("{".into(), 1));
            out.push_str(&piece);
            rest = &rest[used..];
        }
        out + rest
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
        e.host.install_path(&dir, Yes::default()).unwrap()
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
        for (m, p) in [
            ("storage.get", json!({"key":"a"})),
            ("storage.set", json!({"key":"a","value":1})),
            ("notify", json!({"title":"x"})),
            ("toast", json!({"text":"x"})),
            ("games.list", json!({})),
            ("net.fetch", json!({"url":"https://api.example.com/"})),
        ] {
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
        let tick = || {
            clock.set(clock.get() + 10_000);
            clock.get()
        };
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
        let f = |p: Value| {
            clock.set(clock.get() + 10_000);
            e.host.call(id, "net.fetch", &p, clock.get())
        };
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
        put(
            &e,
            "dev.t.set",
            r#", "contributes": {"settings": [{"key":"n","type":"number","label":"N","min":1,"max":5,"default":3},{"key":"on","type":"toggle","label":"On"}]}"#,
            &[],
        );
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
        let m =
            r##", "permissions": ["theme"], "contributes": {"themes": [{"id":"dusk","name":"Dusk","vars":{"--bg-base":"#101820","--accent":"200 210 255"}}]}"##;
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
        let games = json!([{"id":"g","title":"G","launch":{"url":"steam://store/1"}}]);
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
        assert!(e.host.check_launch(id, &json!({"url":"steam://store/1"})).is_ok());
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
        e.host.install_path(&dir, Yes::default()).unwrap();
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
        let out = e.host.install_path(&dir, Yes::default()).unwrap();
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

    #[test]
    fn a_folder_dropped_in_by_hand_passes_the_checks_of_a_package() {
        let e = env("dropchk");
        let id = "dev.t.dropped";
        let dir = e.host.root().join(id);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("hexaddon.json"), manifest(id, r#", "entry": "main.js""#)).unwrap();
        let why = || {
            e.host.rescan();
            assert!(e.host.info(id).is_none());
            e.host.broken()[0].message.clone()
        };
        assert!(why().contains("entry main.js is missing"));
        std::fs::write(dir.join("main.js"), "MZ\u{90}").unwrap();
        assert!(why().contains("binary content"));
        std::fs::write(dir.join("main.js"), "1;").unwrap();
        std::fs::write(dir.join("tool.exe"), "x").unwrap();
        assert!(why().contains("tool.exe"));
        std::fs::remove_file(dir.join("tool.exe")).unwrap();
        std::fs::write(dir.join("big.txt"), vec![b'a'; package::MAX_FILE as usize + 1]).unwrap();
        assert!(why().contains("too large"));
        std::fs::remove_file(dir.join("big.txt")).unwrap();
        e.host.rescan();
        assert!(e.host.info(id).is_some() && e.host.broken().is_empty());
        // files changed under a running addon: looked at again, the user's choices stay
        e.host.set_enabled(id, true).unwrap();
        std::fs::write(dir.join("evil.dll"), "x").unwrap();
        assert!(why().contains("evil.dll"));
        assert_eq!(e.host.entry_source(id).unwrap_err().code, "not_found");
        std::fs::remove_file(dir.join("evil.dll")).unwrap();
        e.host.rescan();
        assert!(e.host.info(id).unwrap().enabled);
    }

    #[test]
    fn api_2_methods_name_the_fix_to_an_api_1_addon() {
        let e = env("api1");
        let id = full(&e);
        enable(&e, id);
        for (m, p) in [("games.get", json!({ "id": "steam:1" })), ("refresh", json!({})), ("permissions.list", json!({}))] {
            let err = e.host.call(id, m, &p, 0).unwrap_err();
            assert_eq!(err.code, "api_version", "{m}");
            assert!(err.message.contains("\"apiVersion\": 2"), "{}", err.message);
        }
        for (m, p) in [("games.list", json!({})), ("storage.get", json!({ "key": "a" })), ("host.info", json!({})), ("log", json!({ "text": "x" }))] {
            assert!(e.host.call(id, m, &p, 0).is_ok(), "{m} worked in 0.4.9");
        }
    }

    #[test]
    fn a_store_start_link_works_only_for_the_integration_the_user_switched_over() {
        let e = env("startlink");
        put(&e, "dev.t.epicfix", &EA.replace("\"ea\"", "\"epic\"").replace(":ea", ":epic"), &[("main.js", "1")]);
        let id = "dev.t.epicfix";
        e.host.grant_all(id).unwrap();
        e.host.set_permission(id, "override:epic", true).unwrap();
        e.host.set_enabled(id, true).unwrap();
        let start = json!({ "url": "com.epicgames.launcher://apps/Sugar?action=launch&silent=true" });
        assert_eq!(e.host.check_launch(id, &start).unwrap_err().code, "link_refused", "allowed, but not switched over yet");
        e.host.set_override("epic", id, true).unwrap();
        assert!(e.host.check_launch(id, &start).is_ok());
        assert_eq!(e.host.check_launch(id, &json!({ "url": "steam://run/730" })).unwrap_err().code, "link_refused");
        assert_eq!(e.host.check_launch(id, &json!({ "url": "com.epicgames.launcher://apps/Sugar?action=install" })).unwrap_err().code, "link_refused");
        e.host.clear_override("epic").unwrap();
        assert!(e.host.check_launch(id, &start).is_err());
    }

    #[test]
    fn answers_name_a_game_only_with_games_read() {
        let e = env("answer");
        let id = full(&e);
        enable(&e, id);
        let a = |v: Value| e.host.sanitize_rich(id, "action", &v).unwrap();
        assert_eq!(a(json!({ "play": "steam:730", "toast": "x\u{202e}y" }))["play"], "steam:730");
        assert_eq!(a(json!({ "toast": "x\u{202e}y" }))["toast"], "xy");
        assert_eq!(a(json!({ "launch": { "url": "steam://install/1" } })), json!({ "toast": null, "launch": null, "refused": true, "play": null }));
        e.host.set_permission(id, "games.read", false).unwrap();
        assert!(a(json!({ "play": "steam:730" }))["play"].is_null());
    }

    // ---- state file: atomic save, no silent reset

    fn state_path(e: &Env) -> PathBuf {
        e.host.root().join("state.json")
    }

    #[test]
    fn save_is_atomic_and_keeps_a_backup() {
        let e = env("atomic");
        let id = full(&e);
        enable(&e, id);
        assert!(state_path(&e).is_file());
        assert!(!e.host.root().join("state.tmp").exists(), "no temp file is left behind");
        // a second write keeps the previous good file as .bak
        e.host.set_permission(id, "storage", false).unwrap();
        let bak = e.host.root().join("state.json.bak");
        assert!(bak.is_file());
        let old: StateFile = serde_json::from_str(&std::fs::read_to_string(&bak).unwrap()).unwrap();
        assert!(old.addons[id].granted.contains(&"storage".to_string()), ".bak is the state before the last change");
        assert!(e.host.warnings().is_empty());
    }

    #[test]
    fn a_damaged_state_file_is_restored_from_the_backup_not_reset() {
        let e = env("restore");
        let id = full(&e);
        enable(&e, id);
        e.host.set_setting(id, "none", &json!(1)).ok();
        e.host.set_permission(id, "notifications", false).unwrap(); // writes again: .bak now holds a state with the addon enabled
        std::fs::write(state_path(&e), "{ \"addons\": { half").unwrap();
        let again = AddonHost::open(e.host.root());
        let info = again.info(id).unwrap();
        assert!(info.enabled, "the user's choices survive");
        assert!(info.permissions.iter().filter(|p| p.granted).count() >= 5);
        let w = again.warnings();
        assert_eq!(w.len(), 1, "{w:?}");
        assert_eq!(w[0].kind, WarningKind::Restored);
        assert!(e.host.root().join("state.json.corrupt").is_file(), "the damaged file is kept");
        // and the restored state was written back as a good file
        assert!(serde_json::from_str::<StateFile>(&std::fs::read_to_string(state_path(&e)).unwrap()).is_ok());
    }

    #[test]
    fn damage_without_a_backup_starts_empty_but_says_so() {
        let e = env("nobak");
        let id = full(&e);
        enable(&e, id);
        let _ = std::fs::remove_file(e.host.root().join("state.json.bak"));
        std::fs::write(state_path(&e), "not json at all").unwrap();
        let again = AddonHost::open(e.host.root());
        assert!(!again.info(id).unwrap().enabled);
        assert_eq!(again.warnings().iter().map(|w| w.kind).collect::<Vec<_>>(), [WarningKind::Reset], "never \"restored\"");
        assert_eq!(std::fs::read_to_string(e.host.root().join("state.json.corrupt")).unwrap(), "not json at all");
        // a second damage is kept next to the first one
        let _ = std::fs::remove_file(e.host.root().join("state.json.bak"));
        std::fs::write(state_path(&e), "again").unwrap();
        AddonHost::open(e.host.root());
        assert_eq!(std::fs::read_to_string(e.host.root().join("state.json.corrupt")).unwrap(), "not json at all");
        assert_eq!(std::fs::read_to_string(e.host.root().join("state.json.corrupt-2")).unwrap(), "again");
    }

    #[test]
    fn a_missing_state_file_is_a_first_run_without_warnings() {
        let e = env("first");
        assert!(e.host.warnings().is_empty());
        let id = full(&e);
        enable(&e, id);
        std::fs::remove_file(state_path(&e)).unwrap();
        let _ = std::fs::remove_file(e.host.root().join("state.json.bak"));
        assert!(AddonHost::open(e.host.root()).warnings().is_empty());
    }

    // ---- overriding a built-in integration

    const EA: &str = r#", "entry": "main.js", "overrides": ["ea"], "permissions": ["override:ea", "games.read"],
        "contributes": { "provider": { "capabilities": ["library", "launch", "art"] } }"#;

    /// "Allow and turn on" does not cover `override:`; the user grants it on purpose.
    fn grant_ea(e: &Env, id: &str) {
        e.host.grant_all(id).unwrap();
        e.host.set_permission(id, "override:ea", true).unwrap();
    }

    fn ea_fix(e: &Env) -> &'static str {
        put(e, "dev.t.eafix", EA, &[("main.js", "1")]);
        "dev.t.eafix"
    }

    fn lib_route(e: &Env, b: &str, cap: &str) -> Option<String> {
        e.host.route(b, cap).addon
    }

    #[test]
    fn an_override_needs_the_addon_on_the_permission_and_the_warning() {
        let e = env("ovr");
        let id = ea_fix(&e);
        assert_eq!(lib_route(&e, "ea", "library"), None);
        assert!(e.host.set_override("ea", id, true).unwrap_err().contains("turn the addon on"));
        e.host.set_enabled(id, true).unwrap();
        assert!(e.host.set_override("ea", id, true).unwrap_err().contains("not granted"), "override:ea is granted separately");
        e.host.set_permission(id, "override:ea", true).unwrap();
        assert!(e.host.set_override("ea", id, false).unwrap_err().contains("warning"), "the warning must be confirmed");
        assert_eq!(lib_route(&e, "ea", "library"), None, "nothing changed yet");
        e.host.set_override("ea", id, true).unwrap();
        assert_eq!(lib_route(&e, "ea", "library").as_deref(), Some(id));
        assert_eq!(e.host.route("ea", "launch").source, "addon");
        // only what the addon declared, only that integration
        assert_eq!(lib_route(&e, "ea", "storeData"), None);
        assert_eq!(lib_route(&e, "ea", "signIn"), None, "sign-in is planned: always built-in");
        assert_eq!(lib_route(&e, "ea", "bogus"), None);
        assert_eq!(lib_route(&e, "steam", "library"), None);
        assert!(e.host.set_override("steam", id, true).is_err());
        assert!(e.host.set_override("custom", id, true).is_err());
        // it shows in the provider list
        let p = e.host.providers().into_iter().find(|p| p.id == "ea").unwrap();
        assert_eq!(p.active.as_ref().unwrap().addon, id);
        assert_eq!(p.candidates.len(), 1);
        assert_eq!(e.host.providers().len(), 8);
        // the choice survives a restart
        let again = AddonHost::open(e.host.root());
        assert_eq!(again.route("ea", "art").addon.as_deref(), Some(id));
    }

    #[test]
    fn switching_back_and_losing_the_basis_return_to_the_builtin() {
        let e = env("back");
        let id = ea_fix(&e);
        let on = |e: &Env| {
            grant_ea(e, id);
            e.host.set_enabled(id, true).unwrap();
            e.host.set_override("ea", id, true).unwrap();
            assert!(lib_route(e, "ea", "library").is_some());
        };
        on(&e);
        e.host.clear_override("ea").unwrap();
        assert_eq!(lib_route(&e, "ea", "library"), None);
        on(&e);
        e.host.set_permission(id, "override:ea", false).unwrap();
        assert_eq!(lib_route(&e, "ea", "library"), None, "a revoked permission takes effect at once");
        assert!(e.host.providers().iter().find(|p| p.id == "ea").unwrap().active.is_none());
        on(&e);
        e.host.set_enabled(id, false).unwrap();
        assert_eq!(lib_route(&e, "ea", "library"), None);
        on(&e);
        e.host.remove(id).unwrap();
        assert_eq!(lib_route(&e, "ea", "library"), None);
        assert!(e.host.providers().iter().find(|p| p.id == "ea").unwrap().candidates.is_empty());
    }

    #[test]
    fn failures_fall_back_automatically() {
        let e = env("fail");
        let id = ea_fix(&e);
        grant_ea(&e, id);
        e.host.set_enabled(id, true).unwrap();
        e.host.set_override("ea", id, true).unwrap();
        // a failure that is not the last still counts, and good answers in between reset the count
        assert!(!e.host.provider_failed("ea", "timeout", 1000));
        assert!(!e.host.provider_failed("ea", "timeout", 2000));
        e.host.provider_ok("ea");
        assert!(!e.host.provider_failed("ea", "timeout", 3000));
        assert!(!e.host.provider_failed("ea", "timeout", 4000));
        assert!(lib_route(&e, "ea", "library").is_some());
        assert!(e.host.provider_failed("ea", "provider.library took more than 5 s", 5000), "the third one switches back");
        assert_eq!(lib_route(&e, "ea", "library"), None);
        let p = e.host.providers().into_iter().find(|p| p.id == "ea").unwrap();
        assert!(p.active.is_none() && p.fallback.as_deref().unwrap().contains("provider.library took"));
        // failures spread over a long time never add up
        e.host.set_override("ea", id, true).unwrap();
        assert!(e.host.providers().iter().find(|p| p.id == "ea").unwrap().fallback.is_none(), "choosing the addon again clears the note");
        assert!(!e.host.provider_failed("ea", "x", 0));
        assert!(!e.host.provider_failed("ea", "x", STRIKE_WINDOW_MS + 10));
        assert!(!e.host.provider_failed("ea", "x", 2 * STRIKE_WINDOW_MS + 20));
        // reports for an integration nobody overrides change nothing
        assert!(!e.host.provider_failed("gog", "x", 1));
    }

    #[test]
    fn a_good_answer_does_not_wait_while_the_state_is_written() {
        let e = env("okwait");
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::scope(|s| {
            // what `save` does for as long as a virus scanner has the file
            let held = e.host.lock();
            s.spawn(|| {
                e.host.provider_ok("ea");
                let _ = tx.send(());
            });
            let told = rx.recv_timeout(std::time::Duration::from_secs(10));
            drop(held);
            told.expect("the thread of the window stood still");
        });
    }

    #[test]
    fn an_addon_switched_off_for_errors_leaves_a_note_on_the_integration() {
        let e = env("offnote");
        let id = ea_fix(&e);
        grant_ea(&e, id);
        e.host.set_enabled(id, true).unwrap();
        e.host.set_override("ea", id, true).unwrap();
        for t in [1000, 2000, 3000] {
            e.host.strike(id, "not responding", t);
        }
        assert_eq!(lib_route(&e, "ea", "library"), None);
        let note = e.host.providers().into_iter().find(|p| p.id == "ea").unwrap().fallback.unwrap();
        assert!(note.contains("not responding"), "{note}");
    }

    #[test]
    fn provider_answers_are_sanitised_and_only_for_the_active_addon() {
        let e = env("prov");
        let id = ea_fix(&e);
        put(&e, "dev.t.rival", EA, &[("main.js", "1")]);
        grant_ea(&e, id);
        e.host.set_enabled(id, true).unwrap();
        grant_ea(&e, "dev.t.rival");
        e.host.set_enabled("dev.t.rival", true).unwrap();
        let games = json!({ "items": [
            { "id": "g1", "title": "G", "installed": true, "art": { "cover": "img/a.png" }, "launch": { "url": "https://example.com/g" } },
            { "id": "g2", "title": "H", "launch": { "exe": "C:\\Games\\h.exe" } },
            { "id": "bad id", "title": "x" } ] });
        // nothing is active yet
        assert_eq!(e.host.sanitize_provider(id, "ea", "library", &games).unwrap_err().code, "denied");
        e.host.set_override("ea", id, true).unwrap();
        let v = e.host.sanitize_provider(id, "ea", "library", &games).unwrap();
        assert_eq!(v.as_array().unwrap().len(), 2);
        assert!(v[1]["launch"].is_null(), "an exe needs launch.exe, which is not declared here");
        // another addon that overrides the same integration is not the one that answers
        assert_eq!(e.host.sanitize_provider("dev.t.rival", "ea", "library", &games).unwrap_err().code, "denied");
        // launch answers: a store link is fine, a program or a script link is not
        assert!(e.host.sanitize_provider(id, "ea", "launch", &json!({ "launch": { "url": "https://example.com/play" } })).is_ok());
        for bad in [json!({ "launch": { "exe": "C:\\Games\\h.exe" } }), json!({ "launch": { "url": "javascript:alert(1)" } }), json!({})] {
            assert_eq!(e.host.sanitize_provider(id, "ea", "launch", &bad).unwrap_err().code, "bad_params");
        }
        assert!(e.host.sanitize_provider(id, "ea", "art", &json!({ "cover": "img/a.png", "hero": "http://x/y.png" })).unwrap()["hero"].is_null());
        // storeData was not declared: not routed, so not accepted
        assert_eq!(e.host.sanitize_provider(id, "ea", "storeData", &json!([])).unwrap_err().code, "denied");
        assert_eq!(e.host.sanitize_provider(id, "ea", "signIn", &json!([])).unwrap_err().code, "denied");
        // the host executes launch targets itself, and re-checks them
        assert!(e.host.check_launch(id, &json!({ "url": "https://example.com/play" })).is_ok());
    }

    #[test]
    fn an_override_permission_opens_nothing_else() {
        let e = env("scope");
        let id = ea_fix(&e);
        e.host.grant_all(id).unwrap();
        e.host.set_enabled(id, true).unwrap();
        for (m, p) in [("storage.get", json!({"key":"a"})), ("net.fetch", json!({"url":"https://example.com/"})), ("notify", json!({"title":"x"}))] {
            assert_eq!(err_code(e.host.call(id, m, &p, 0)), "denied", "{m}");
        }
        assert_eq!(e.host.sanitize(id, "tiles", &json!([])).unwrap_err().code, "denied");
        assert_eq!(e.host.sanitize_rich(id, "panel", &json!({"type":"text","text":"x"})).unwrap_err().code, "denied");
    }

    // ---- rich capabilities

    const RICH: &str = r#", "entry": "main.js", "permissions": ["game.panels", "store.data", "metadata", "games.read", "launch.hooks", "commands", "background", "wallpapers", "launch.exe"],
        "contributes": { "gamePanels": [{"id":"p","title":"P"}], "storeSources": [{"id":"d","title":"D","kind":"deals"}], "metadata": [{"id":"m","title":"M"}],
        "launchHooks": [{"id":"h","when":"before","timeoutMs":500}], "commands": [{"id":"c","title":"C"}],
        "tasks": [{"id":"t","everyMinutes":15},{"id":"u","everyMinutes":60}], "wallpapers": [{"id":"w","name":"W","image":"w.png"}],
        "locales": {"ru":"ru.json","en":"en.json"} }"#;

    fn rich(e: &Env) -> &'static str {
        // the manifest above also needs the permission list to include background etc.; locales and wallpaper files go with it
        put(
            e,
            "dev.t.rich",
            RICH,
            &[
                ("main.js", "1"),
                ("w.png", "\u{89}PNG"),
                ("ru.json", r#"{"hello":"Привет, {name}!","only_ru":"только ru"}"#),
                ("en.json", r#"{"hello":"Hello, {name}!","only_en":"only en"}"#),
            ],
        );
        "dev.t.rich"
    }

    #[test]
    fn rich_answers_need_their_permission_and_are_sanitised() {
        let e = env("richsan");
        let id = rich(&e);
        assert_eq!(e.host.sanitize_rich(id, "panel", &json!({})).unwrap_err().code, "disabled");
        e.host.grant_all(id).unwrap();
        e.host.set_enabled(id, true).unwrap();
        let panel = e
            .host
            .sanitize_rich(id, "panel", &json!({ "ui": { "type": "stack", "children": [{ "type": "text", "text": "hi" }, { "type": "script", "src": "x" }] } }))
            .unwrap();
        assert_eq!(panel["children"].as_array().unwrap().len(), 1);
        let store = e.host.sanitize_rich(id, "store", &json!([{ "id": "a", "title": "A", "currency": "EUR", "price": 5, "regular": 10 }])).unwrap();
        assert_eq!(store[0]["discount"], json!(50));
        let md = e.host.sanitize_rich(id, "metadata", &json!({ "developer": "Dev", "genres": ["RPG"] })).unwrap();
        assert_eq!(md["developer"], json!("Dev"));
        assert_eq!(e.host.sanitize_rich(id, "hook", &json!({ "toast": "done\u{7}" })).unwrap()["toast"], json!("done"));
        assert_eq!(e.host.sanitize_rich(id, "nope", &json!({})).unwrap_err().code, "bad_params");
        e.host.set_permission(id, "store.data", false).unwrap();
        assert_eq!(e.host.sanitize_rich(id, "store", &json!([])).unwrap_err().code, "denied");
        e.host.set_permission(id, "game.panels", false).unwrap();
        assert_eq!(e.host.sanitize_rich(id, "panel", &json!({"type":"text","text":"x"})).unwrap_err().code, "denied");
    }

    #[test]
    fn scheduled_tasks_are_rate_limited_by_the_host() {
        let e = env("tasks");
        let id = rich(&e);
        e.host.grant_all(id).unwrap();
        assert!(e.host.due_tasks(10 * 60_000).is_empty(), "off: costs nothing");
        e.host.set_enabled(id, true).unwrap();
        assert!(e.host.due_tasks(1000).is_empty(), "not during start-up");
        let t0 = 2 * 60_000;
        let first = e.host.due_tasks(t0);
        assert_eq!(first.len(), 2);
        assert!(e.host.due_tasks(t0 + 1).is_empty(), "asking again right away returns nothing");
        assert!(e.host.due_tasks(t0 + 14 * 60_000).is_empty(), "the minimum interval is 15 minutes");
        let later = e.host.due_tasks(t0 + 15 * 60_000);
        assert_eq!(later, vec![(id.to_string(), "t".to_string())], "the hourly task waits for its hour");
        assert_eq!(e.host.due_tasks(t0 + 60 * 60_000).len(), 2);
        e.host.set_permission(id, "background", false).unwrap();
        assert!(e.host.due_tasks(t0 + 10 * 60 * 60_000).is_empty());
    }

    #[test]
    fn wallpapers_come_out_only_while_on_and_granted() {
        let e = env("wall");
        let id = rich(&e);
        assert_eq!(e.host.wallpaper_file(id, "w").unwrap_err().code, "disabled");
        e.host.set_enabled(id, true).unwrap();
        assert_eq!(e.host.wallpaper_file(id, "w").unwrap_err().code, "denied");
        e.host.set_permission(id, "wallpapers", true).unwrap();
        let (bytes, ext) = e.host.wallpaper_file(id, "w").unwrap();
        assert_eq!((ext, !bytes.is_empty()), ("png", true));
        assert_eq!(e.host.wallpaper_file(id, "nope").unwrap_err().code, "not_found");
    }

    #[test]
    fn addon_texts_are_localised_with_fallbacks() {
        let e = env("i18n");
        let id = rich(&e);
        e.host.set_enabled(id, true).unwrap(); // i18n needs no permission
        let t = |key: &str, lang: &str| match e.host.call(id, "i18n.t", &json!({ "key": key, "lang": lang, "vars": { "name": "Аня\u{7}" } }), 0).unwrap() {
            Outcome::Value(Value::String(s)) => s,
            o => panic!("{o:?}"),
        };
        assert_eq!(t("hello", "ru"), "Привет, Аня!");
        assert_eq!(t("hello", "en"), "Hello, Аня!");
        assert_eq!(t("hello", "de"), "Hello, Аня!", "unknown language falls back to en");
        assert_eq!(t("only_ru", "en"), "только ru", "then to any language that has the key");
        assert_eq!(t("missing", "ru"), "missing", "an unknown key shows the key");
        assert_eq!(err_code(e.host.call(id, "i18n.t", &json!({}), 0)), "bad_params");
        // a value is text, not another template: eight of them that name each other would fill the memory of the PC
        let vars = json!({ "a": "{b}".repeat(26), "b": "{c}".repeat(26), "c": "x".repeat(80) });
        let Ok(Outcome::Value(Value::String(t))) = e.host.call(id, "i18n.t", &json!({ "key": "{a}{a} {no}", "vars": vars }), 0) else { panic!() };
        assert!(t.len() < 200 && t.ends_with("{b} {no}"), "{} characters", t.len());
    }

    #[test]
    fn a_package_must_ship_its_language_files_and_wallpapers() {
        let e = env("pkgrich");
        let dir = e.root.join("src-bad");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("hexaddon.json"), manifest("dev.t.bad", r#", "contributes": {"locales": {"en": "en.json"}}"#)).unwrap();
        assert!(e.host.install_path(&dir, Yes::default()).unwrap_err().contains("language file"));
        std::fs::write(dir.join("en.json"), "[1,2]").unwrap();
        assert!(e.host.install_path(&dir, Yes::default()).is_err());
        std::fs::write(dir.join("en.json"), r#"{"a":"b"}"#).unwrap();
        assert!(e.host.install_path(&dir, Yes::default()).is_ok());
        std::fs::write(
            dir.join("hexaddon.json"),
            manifest("dev.t.bad", r#", "permissions": ["wallpapers"], "contributes": {"wallpapers": [{"id":"w","name":"W","image":"nope.png"}]}"#)
                .replace("1.0.0", "1.0.1"),
        )
        .unwrap();
        assert!(e.host.install_path(&dir, Yes::default()).unwrap_err().contains("wallpaper"));
    }

    // ---- starting programs (launch.exe) is narrow

    const EXE: &str = r#", "entry": "main.js", "permissions": ["library.source", "launch.exe", "commands"],
        "contributes": { "librarySources": [{"id":"l","title":"L"}], "commands": [{"id":"c","title":"C"}] }"#;

    fn exe_addon(e: &Env) -> &'static str {
        put(e, "dev.t.exe", EXE, &[("main.js", "1")]);
        "dev.t.exe"
    }

    fn exe_games() -> Value {
        json!([{ "id": "a", "title": "A", "launch": { "exe": "C:\\Games\\a\\a.exe", "args": ["-x", "y z"] } }, { "id": "b", "title": "B", "launch": { "exe": "D:\\Other\\b.exe" } }])
    }

    #[test]
    fn allow_and_turn_on_never_grants_programs_or_overrides() {
        let e = env("grantall");
        let id = exe_addon(&e);
        e.host.grant_all(id).unwrap();
        let p = e.host.info(id).unwrap().permissions;
        assert!(p.iter().find(|x| x.name == "launch.exe").is_some_and(|x| !x.granted), "launch.exe stays off");
        assert!(p.iter().find(|x| x.name == "library.source").unwrap().granted);
        e.host.set_permission(id, "launch.exe", true).unwrap(); // explicit, one by one
        e.host.grant_all(id).unwrap();
        assert!(e.host.info(id).unwrap().permissions.iter().find(|x| x.name == "launch.exe").unwrap().granted, "an explicit grant is not undone");
        let ea = ea_fix(&e);
        e.host.grant_all(ea).unwrap();
        assert!(e.host.info(ea).unwrap().permissions.iter().find(|x| x.name == "override:ea").is_some_and(|x| !x.granted));
        assert!(e.host.set_override("ea", ea, true).is_err());
    }

    #[test]
    fn programs_start_only_inside_a_folder_the_user_picked() {
        let e = env("roots");
        let id = exe_addon(&e);
        e.host.grant_all(id).unwrap();
        e.host.set_permission(id, "launch.exe", true).unwrap();
        e.host.set_enabled(id, true).unwrap();
        // permission granted, but no folder picked: no programs at all
        assert!(e.host.sanitize(id, "games", &exe_games()).unwrap().is_empty());
        assert_eq!(e.host.check_launch(id, &json!({ "exe": "C:\\Games\\a\\a.exe" })).unwrap_err().code, "bad_params");
        // bad folders are refused
        for bad in ["C:\\", "C:\\Windows", "C:\\Windows\\System32", "relative", "C:\\a\\..\\b"] {
            assert!(e.host.add_exe_root(id, bad).is_err(), "{bad}");
        }
        assert!(e.host.add_exe_root("dev.t.nope", "C:\\Games").is_err());
        e.host.add_exe_root(id, "C:\\Games\\").unwrap();
        let g = e.host.sanitize(id, "games", &exe_games()).unwrap();
        assert_eq!(g.len(), 1, "only the program inside the picked folder");
        assert_eq!(g[0].launch, Some(Launch::Exe { exe: "C:\\Games\\a\\a.exe".into(), args: vec!["-x".into(), "y z".into()] }));
        assert!(e.host.check_launch(id, &json!({ "exe": "C:\\Games\\a\\a.exe", "args": ["-x"] })).is_ok());
        for bad in [
            json!({ "exe": "D:\\Other\\b.exe" }),
            json!({ "exe": "C:\\GamesEvil\\a.exe" }),
            json!({ "exe": "C:\\Games\\cmd.exe" }),
            json!({ "exe": "C:\\Games\\a\\a.exe", "args": "-x -y" }),
        ] {
            assert!(e.host.check_launch(id, &bad).is_err(), "{bad}");
        }
        // a command answer cannot smuggle a program either
        let r = e.host.sanitize_rich(id, "command", &json!({ "launch": { "exe": "D:\\Other\\b.exe" } })).unwrap();
        assert!(r["launch"].is_null());
        // revoking the permission closes it again; a removed folder too
        e.host.set_permission(id, "launch.exe", false).unwrap();
        assert!(e.host.check_launch(id, &json!({ "exe": "C:\\Games\\a\\a.exe" })).is_err());
        e.host.set_permission(id, "launch.exe", true).unwrap();
        e.host.remove_exe_root(id, "C:\\Games").unwrap();
        assert!(e.host.check_launch(id, &json!({ "exe": "C:\\Games\\a\\a.exe" })).is_err());
    }

    #[test]
    fn the_first_start_of_a_program_is_confirmed_once() {
        let e = env("confirm");
        let id = exe_addon(&e);
        let (exe, args) = ("C:\\Games\\a\\a.exe", ["-x".to_string()]);
        assert!(!e.host.command_confirmed(id, exe, &args));
        e.host.confirm_command(id, exe, &args);
        assert!(e.host.command_confirmed(id, exe, &args));
        assert!(!e.host.command_confirmed(id, exe, &["-x".into(), "--other".into()]), "other arguments are another command");
        assert!(!e.host.command_confirmed(id, "C:\\Games\\a\\other.exe", &args), "per program");
        assert!(!e.host.command_confirmed("dev.t.other", exe, &args), "per addon");
        // it survives a restart, and goes with the folder
        assert!(AddonHost::open(e.host.root()).command_confirmed(id, exe, &args));
        e.host.add_exe_root(id, "C:\\Games").unwrap();
        e.host.remove_exe_root(id, "c:\\games\\").unwrap();
        assert!(!e.host.command_confirmed(id, exe, &args));
        // the command shown to the user is exact, arguments quoted one by one
        let l = Launch::Exe { exe: "C:\\Games\\a\\a.exe".into(), args: vec!["-x".into(), "y z".into()] };
        assert_eq!(l.command_line(), "\"C:\\Games\\a\\a.exe\" \"-x\" \"y z\"");
        let q = Launch::Exe { exe: "/g/a".into(), args: vec!["a\" \"b".into()] };
        assert_eq!(q.command_line(), r#""/g/a" "a\" \"b""#, "one argument never looks like two");
    }

    #[test]
    fn an_overriding_addon_cannot_start_programs_outside_its_folders_either() {
        let e = env("provexe");
        put(&e, "dev.t.eaexe", &EA.replace(r#""games.read""#, r#""games.read", "launch.exe""#), &[("main.js", "1")]);
        let id = "dev.t.eaexe";
        e.host.grant_all(id).unwrap();
        e.host.set_permission(id, "override:ea", true).unwrap();
        e.host.set_permission(id, "launch.exe", true).unwrap();
        e.host.set_enabled(id, true).unwrap();
        e.host.set_override("ea", id, true).unwrap();
        let launch = json!({ "launch": { "exe": "C:\\Games\\a.exe" } });
        assert!(e.host.sanitize_provider(id, "ea", "launch", &launch).is_err());
        e.host.add_exe_root(id, "C:\\Games").unwrap();
        assert!(e.host.sanitize_provider(id, "ea", "launch", &launch).is_ok());
        let v = e.host.sanitize_provider(id, "ea", "library", &json!([{ "id": "g", "title": "G", "launch": { "exe": "D:\\x\\g.exe" } }])).unwrap();
        assert!(v[0]["launch"].is_null());
    }
}
