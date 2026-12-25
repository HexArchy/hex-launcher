//! Updates of installed add-ons, and add-ons from the catalogue.
//!
//! The order is always the same: read a small list, download the package, check **everything** (its hash, the author's signature, that the
//! author is the one the user has, that the version is higher), and only then show anything. What the user sees about an update - the version,
//! what is new, what it asks for - comes from the signed package, never from the list. The checks run again when the update is taken.
//!
//! Nothing is installed without the user. The version before stays on the disk until the new one has started (`Trial`); if it does not start,
//! the old one comes back with its permissions, settings and data as they were.

use crate::host::{AddonHost, AddonState, Inner, InstallOutcome, PermInfo, Yes};
use crate::manifest::{Manifest, Text};
use crate::package::{self, Package};
use crate::perms::Permission;
use crate::registry::{self, Catalog, Release};
use crate::sign;
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const DAY_SECS: u64 = 24 * 60 * 60;
const HOUR_SECS: u64 = 60 * 60;
/// A picture up to this size is shown before an add-on is installed.
const MAX_PREVIEW_PICTURE: usize = 512 * 1024;

/// How the web is read: address and size limit in, bytes out. The app gives [`crate::net::http_get`], tests give a table.
pub type Get<'a> = &'a dyn Fn(&str, u64) -> Result<Vec<u8>, String>;

/// An update that was taken and has not started yet.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Trial {
    from: String,
    to: String,
    before: AddonState,
}

/// What was seen of a catalogue.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct CatalogSeen {
    /// The key that signs it: another key starts to count again.
    key: String,
    serial: u64,
    at: u64,
    /// Looks in a row that brought nothing good.
    fails: u32,
}

impl CatalogSeen {
    /// Read well: again after a day. Otherwise after an hour, then two, four and so on, never more than a day: an add-on that has to be
    /// stopped should not run until tomorrow because the net was gone for a minute.
    fn due(&self, now: u64) -> bool {
        if self.fails == 0 {
            return due(self.at, now);
        }
        // the page looks once an hour, to the second or a little less
        now.abs_diff(self.at) + 60 >= (HOUR_SECS << (self.fails - 1).min(5)).min(DAY_SECS)
    }
}

/// Address and public key of a catalogue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogSource {
    pub url: String,
    pub key: String,
}

/// An update that is downloaded, checked and waits for the user.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ready {
    pub id: String,
    pub name: Text,
    pub from: String,
    pub to: String,
    pub whats_new: Text,
    /// What it asks for that the installed version does not.
    pub asks: Vec<PermInfo>,
}

/// Why nothing came of a look, for the add-ons where something went wrong.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Problem {
    pub id: String,
    /// `offline`: the file could not be read. `refused`: it was read and is not what it must be.
    pub kind: &'static str,
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Look {
    /// How many add-ons were asked about.
    pub asked: usize,
    pub problems: Vec<Problem>,
    /// Add-ons that are on the stop list now and were on before: the app has to end their sandboxes.
    pub stopped: Vec<String>,
}

/// A row of the catalogue.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogItem {
    pub id: String,
    pub name: Text,
    pub author: String,
    pub description: Text,
    pub version: String,
    pub installed: bool,
}

/// A downloaded and checked add-on of the catalogue before it is installed.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub id: String,
    pub name: Text,
    pub author: String,
    pub description: Text,
    pub version: String,
    pub whats_new: Text,
    /// The picture as a `data:` address.
    pub picture: Option<String>,
    pub permissions: Vec<PermInfo>,
    pub fingerprint: String,
    pub update_host: Option<String>,
    pub installed: bool,
}

/// What `new` asks for and `old` does not.
fn added(old: &Manifest, new: &Manifest) -> Vec<Permission> {
    let had = old.declared();
    new.declared().into_iter().filter(|p| !had.contains(p)).collect()
}

fn due(last: u64, now: u64) -> bool {
    now.abs_diff(last) >= DAY_SECS // also when the clock was set back
}

impl AddonHost {
    fn updates_dir(&self) -> PathBuf {
        self.root().join(".updates")
    }

    fn waiting_file(&self, id: &str) -> PathBuf {
        self.updates_dir().join(format!("{id}.hexaddon"))
    }

    fn preview_file(&self, id: &str) -> PathBuf {
        self.updates_dir().join("new").join(format!("{id}.hexaddon"))
    }

    fn data_file(&self, id: &str) -> PathBuf {
        self.root().join(".data").join(format!("{id}.json"))
    }

    pub fn looks_for_updates(&self) -> bool {
        !self.lock().state.no_looks
    }

    pub fn set_looks_for_updates(&self, on: bool) {
        let mut g = self.lock();
        g.state.no_looks = !on;
        self.save(&mut g);
    }

    /// The installed add-ons a look may ask about: `(id, version, update address)`. Signed ones only: without an author's key nothing could
    /// tell a real update from somebody else's file. Never one that runs from its author's folder.
    fn askable(g: &Inner, all: bool, now: u64) -> Vec<(String, String, Option<String>)> {
        let mut out = Vec::new();
        for (id, m) in &g.addons {
            let Some(st) = g.state.addons.get(id) else { continue };
            if st.key.is_some() && st.dev_path.is_none() && (all || (st.enabled && due(st.looked_at, now))) {
                out.push((id.clone(), m.version.clone(), m.update_url.clone()));
            }
        }
        out
    }

    /// Looks for updates. `pressed`: the user asked, so every signed add-on is asked about now; otherwise only those that are on, each at most
    /// once a day, and only while the user leaves that on. A failed look at an add-on counts as a look; the stop list is asked for again sooner.
    pub fn look(&self, pressed: bool, now: u64, source: Option<&CatalogSource>, get: Get<'_>) -> Look {
        if !pressed && !self.looks_for_updates() {
            return Look::default();
        }
        let mut todo = {
            let mut g = self.lock();
            let todo = Self::askable(&g, pressed, now);
            for (id, ..) in &todo {
                if let Some(st) = g.state.addons.get_mut(id) {
                    st.looked_at = now;
                }
            }
            if !todo.is_empty() {
                self.save(&mut g);
            }
            todo
        };
        let mut look = Look::default();
        let on = |g: &Inner| -> Vec<String> { g.addons.keys().filter(|id| Self::is_on(g, id)).cloned().collect() };
        let before = on(&self.lock());
        // the catalogue, when there is one: for the stop list, and for the updates of add-ons without an address of their own
        let catalog = if self.lock().state.addons.values().any(|s| s.dev_path.is_none() && (pressed || s.enabled)) {
            source.and_then(|s| {
                let seen = self.lock().state.catalog.clone();
                if !pressed && seen.key == s.key && seen.fails > 0 && !seen.due(now) {
                    return self.kept_catalog(&s.key, seen.serial).ok(); // also when there is none: the pauses count
                }
                self.catalog(s, pressed, now, get).ok()
            })
        } else {
            None
        };
        {
            let g = self.lock();
            look.stopped = before.into_iter().filter(|id| Self::stopped(&g, id).is_some()).collect();
        }
        todo.retain(|(id, _, url)| url.is_some() || catalog.as_ref().is_some_and(|c| c.addons.iter().any(|a| a.id == *id)));
        look.asked = todo.len();
        for (id, have, url) in todo {
            if let Err((kind, message)) = self.look_at(&id, &have, url.as_deref(), catalog.as_ref(), get) {
                look.problems.push(Problem { id, kind, message });
            }
        }
        look
    }

    fn look_at(&self, id: &str, have: &str, url: Option<&str>, catalog: Option<&Catalog>, get: Get<'_>) -> Result<(), (&'static str, String)> {
        let refused = |e: String| ("refused", e);
        let versions = match url {
            Some(u) => {
                let host = registry::web_host(u).map_err(refused)?;
                let raw = get(u, registry::MAX_UPDATE_FILE).map_err(|e| ("offline", e))?;
                registry::parse_update_file(&raw, id, &host).map_err(refused)?.versions
            }
            None => catalog.and_then(|c| c.addons.iter().find(|a| a.id == id)).map(|a| a.versions.clone()).unwrap_or_default(),
        };
        let Some(r) = registry::update_for(&versions, have) else {
            let _ = std::fs::remove_file(self.waiting_file(id)); // taken back by its author
            return Ok(());
        };
        if self.lock().state.addons.get(id).is_some_and(|s| s.skip.as_deref() == Some(r.version.as_str())) {
            return Ok(()); // this one did not start here
        }
        if std::fs::read(self.waiting_file(id)).is_ok_and(|b| registry::matches(&b, r).is_ok()) {
            return Ok(());
        }
        let bytes = get(&r.url, r.size).map_err(|e| ("offline", e))?;
        registry::matches(&bytes, r).map_err(refused)?;
        let pkg = self.check_update(&bytes, id).map_err(refused)?;
        if pkg.manifest.version != r.version {
            return Err(refused(format!("the list says {} and the package {}", r.version, pkg.manifest.version)));
        }
        save_file(&self.waiting_file(id), &bytes).map_err(|e| ("offline", e))
    }

    /// The rules every update passes, when it arrives and again when it is taken.
    fn check_update(&self, bytes: &[u8], id: &str) -> Result<Package, String> {
        let pkg = package::read_zip(bytes).map_err(|e| e.to_string())?;
        if pkg.manifest.id != id {
            return Err(format!("the package is {}, not {id}", pkg.manifest.id));
        }
        let g = self.lock();
        let (Some(m), Some(st)) = (g.addons.get(id), g.state.addons.get(id)) else { return Err("not installed".into()) };
        if st.dev_path.is_some() {
            return Err("it runs from the folder of its author".into());
        }
        let Some(known) = &st.key else { return Err("the installed version is not signed".into()) };
        match &pkg.signer {
            None => return Err("the new version is not signed".into()),
            Some(s) if !s.continues(known, id) => return Err("the new version is signed by somebody else".into()),
            Some(_) => {}
        }
        crate::stops::refuse(&g.state.stops, &pkg)?;
        if !crate::semver::newer(&pkg.manifest.version, &m.version) {
            return Err(format!("{} is not newer than {}", pkg.manifest.version, m.version));
        }
        Ok(pkg)
    }

    /// The updates that wait for the user. A waiting file that is no update any more is deleted.
    pub fn updates_ready(&self) -> Vec<Ready> {
        let mut out = Vec::new();
        for e in std::fs::read_dir(self.updates_dir()).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Some(id) = name.strip_suffix(".hexaddon") else { continue };
            let pkg = std::fs::read(e.path()).map_err(|e| e.to_string()).and_then(|b| self.check_update(&b, id));
            let Ok(pkg) = pkg else {
                let _ = std::fs::remove_file(e.path());
                continue;
            };
            let g = self.lock();
            let Some(old) = g.addons.get(id) else { continue };
            out.push(Ready {
                id: id.to_string(),
                name: pkg.manifest.name.clone(),
                from: old.version.clone(),
                to: pkg.manifest.version.clone(),
                asks: added(old, &pkg.manifest).iter().map(|p| PermInfo::of(p, false)).collect(),
                whats_new: pkg.manifest.whats_new,
            });
        }
        out.sort_by(|a, b| a.id.cmp(&b.id));
        out
    }

    /// Installs a waiting update. `seen`: the new permissions the user was shown; anything else in the package stops it. `grant`: the user
    /// allowed them. Starting programs and replacing an integration are never granted here: those have their own switches.
    pub fn take_update(&self, id: &str, seen: &[String], grant: bool) -> Result<InstallOutcome, String> {
        let _disk = self.disk();
        let bytes = std::fs::read(self.waiting_file(id)).map_err(|_| "there is no update".to_string())?;
        let pkg = self.check_update(&bytes, id)?;
        let new: Vec<Permission> = self.lock().addons.get(id).map(|old| added(old, &pkg.manifest)).unwrap_or_default();
        let names: Vec<String> = new.iter().map(ToString::to_string).collect();
        if names.len() != seen.len() || !names.iter().all(|n| seen.contains(n)) {
            return Err("ask:permissions".into());
        }
        // what comes back if it does not start: the choices, the data and (through `keep`) the files
        self.end_trial(id);
        let has_code = pkg.manifest.entry.is_some();
        if has_code {
            let data = self.data_file(id);
            let copy = data.with_extension("json.prev");
            let _ = std::fs::remove_file(&copy);
            if data.exists() {
                std::fs::copy(&data, &copy).map_err(|e| e.to_string())?;
            }
            let mut g = self.lock();
            let from = g.addons.get(id).map(|m| m.version.clone()).unwrap_or_default();
            let before = g.state.addons.get(id).cloned().unwrap_or_default();
            g.state.trials.insert(id.to_string(), Trial { from, to: pkg.manifest.version.clone(), before });
            self.save(&mut g);
        }
        let done = self.put_in_place(pkg, None, Yes::default(), has_code);
        match done {
            Ok(mut o) => {
                let allow: Vec<String> = if grant { new.iter().filter(|p| !p.alone()).map(ToString::to_string).collect() } else { Vec::new() };
                if !allow.is_empty() {
                    let mut g = self.lock();
                    if let Some(st) = g.state.addons.get_mut(id) {
                        st.granted.extend(allow.iter().cloned());
                    }
                    self.save(&mut g);
                    o.needs_grant.retain(|p| !allow.contains(p));
                }
                let _ = std::fs::remove_file(self.waiting_file(id));
                Ok(o)
            }
            Err(e) => {
                if !package::previous(self.root(), id).exists() {
                    self.end_trial(id); // nothing was changed
                }
                Err(e)
            }
        }
    }

    /// The new version is running: the one before is not needed any more.
    pub fn update_started(&self, id: &str) {
        if self.lock().state.trials.contains_key(id) {
            let _disk = self.disk();
            self.end_trial(id);
        }
    }

    /// Updated add-ons whose first start is still to come.
    pub fn trials(&self) -> Vec<String> {
        self.lock().state.trials.keys().cloned().collect()
    }

    pub(crate) fn end_trial(&self, id: &str) {
        let mut g = self.lock();
        if g.state.trials.remove(id).is_some() {
            self.save(&mut g);
        }
        drop(g);
        let _ = std::fs::remove_dir_all(package::previous(self.root(), id));
        let _ = std::fs::remove_file(self.data_file(id).with_extension("json.prev"));
    }

    /// The new version did not start. True: the version before is back as it was, and this version is not offered again.
    pub fn update_failed(&self, id: &str) -> bool {
        let _disk = self.disk();
        let Some(t) = self.lock().state.trials.get(id).cloned() else { return false };
        if package::put_back(self.root(), id).is_err() {
            self.end_trial(id);
            return false;
        }
        let (data, copy) = (self.data_file(id), self.data_file(id).with_extension("json.prev"));
        let _ = if copy.exists() { std::fs::rename(&copy, &data) } else { std::fs::remove_file(&data) };
        // it may be of the version that failed
        let _ = std::fs::remove_file(crate::storage::copy_of(&data));
        let old = package::read_folder(&self.root().join(id)).ok().map(|p| p.manifest);
        let mut g = self.lock();
        Self::forget_running(&mut g, id);
        if let Some(m) = old {
            g.addons.insert(id.to_string(), m);
        }
        let looked_at = g.state.addons.get(id).map(|s| s.looked_at).unwrap_or_default();
        let mut before = t.before;
        before.skip = Some(t.to);
        before.looked_at = looked_at;
        g.state.addons.insert(id.to_string(), before);
        g.state.trials.remove(id);
        Self::prune_overrides(&mut g, None);
        Self::keep_stops(&mut g);
        self.save(&mut g);
        true
    }

    /// After a crash or a power cut in the middle of an update: every kept version belongs to a trial, and every trial has one.
    pub(crate) fn tidy_trials(&self) {
        let ids: Vec<String> = self.lock().state.trials.keys().cloned().collect();
        for id in ids.iter().filter(|id| !package::previous(self.root(), id).is_dir()) {
            self.end_trial(id);
        }
        for e in std::fs::read_dir(self.root()).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if let Some(id) = name.strip_prefix(".prev-").filter(|id| !ids.iter().any(|x| x == id)) {
                if self.root().join(id).exists() {
                    let _ = std::fs::remove_dir_all(e.path());
                } else {
                    let _ = std::fs::rename(e.path(), self.root().join(id));
                }
            }
        }
        let _ = std::fs::remove_dir_all(self.updates_dir().join("new"));
    }

    pub(crate) fn drop_waiting(&self, id: &str) {
        let _ = std::fs::remove_file(self.waiting_file(id));
    }

    // ---- the catalogue

    fn catalog_files(&self) -> (PathBuf, PathBuf) {
        (self.updates_dir().join("catalog.json"), self.updates_dir().join("catalog.json.sig"))
    }

    fn kept_catalog(&self, key: &str, serial: u64) -> Result<Catalog, String> {
        let (file, sig_file) = self.catalog_files();
        let (b, s) = (std::fs::read(file).map_err(|e| e.to_string())?, std::fs::read_to_string(sig_file).map_err(|e| e.to_string())?);
        registry::open_catalog(&b, &s, key, serial)
    }

    /// The catalogue: from the disk when it was read within a day, from the web otherwise or when the user asks. When the web has nothing
    /// good, the last good one stays, and the next look comes sooner ([`CatalogSeen::due`]).
    fn catalog(&self, source: &CatalogSource, pressed: bool, now: u64, get: Get<'_>) -> Result<Catalog, String> {
        let (file, sig_file) = self.catalog_files();
        let seen = self.lock().state.catalog.clone();
        let serial = if seen.key == source.key { seen.serial } else { 0 };
        let kept = |serial: u64| self.kept_catalog(&source.key, serial);
        if !pressed && seen.key == source.key && !seen.due(now) {
            if let Ok(c) = kept(serial) {
                return Ok(c);
            }
        }
        let fresh = (|| {
            registry::web_host(&source.url)?;
            let bytes = get(&source.url, registry::MAX_CATALOG)?;
            let sig = String::from_utf8(get(&format!("{}.sig", source.url), 1024)?).map_err(|e| e.to_string())?;
            let c = registry::open_catalog(&bytes, &sig, &source.key, serial)?;
            Ok::<_, String>((c, bytes, sig))
        })();
        let mut g = self.lock();
        // another look may have brought a newer one meanwhile
        let serial = if g.state.catalog.key == source.key { g.state.catalog.serial } else { serial };
        let fresh = fresh.and_then(|(c, bytes, sig)| {
            if c.serial < serial {
                return Err(format!("an old catalogue ({}, {serial} was seen)", c.serial));
            }
            save_file(&file, &bytes)?;
            save_file(&sig_file, sig.as_bytes())?;
            Ok(c)
        });
        let fails = match &fresh {
            Ok(_) => 0,
            Err(_) if g.state.catalog.key == source.key => g.state.catalog.fails.saturating_add(1),
            Err(_) => 1,
        };
        g.state.catalog = CatalogSeen { key: source.key.clone(), serial: fresh.as_ref().map(|c| c.serial).unwrap_or(serial), at: now, fails };
        let c = fresh.or_else(|e| kept(serial).map_err(|_| e));
        if let Ok(c) = &c {
            Self::take_stops(&mut g, &c.stopped);
        }
        self.save(&mut g);
        c
    }

    /// The add-ons of the catalogue that this Hex can run, by name.
    pub fn catalog_list(&self, source: &CatalogSource, pressed: bool, now: u64, get: Get<'_>) -> Result<Vec<CatalogItem>, String> {
        let c = self.catalog(source, pressed, now, get)?;
        let g = self.lock();
        Ok(c.addons
            .into_iter()
            .filter_map(|a| {
                let version = registry::latest_compatible(&a.versions)?.version.clone();
                if crate::stops::reason(&c.stopped, &a.id, &version, Some(&a.key), &[]).is_some() {
                    return None;
                }
                Some(CatalogItem { installed: g.addons.contains_key(&a.id), id: a.id, name: a.name, author: a.author, description: a.description, version })
            })
            .collect())
    }

    fn check_new(&self, bytes: &[u8], id: &str, key: &str, r: &Release) -> Result<Package, String> {
        registry::matches(bytes, r)?;
        let pkg = package::read_zip(bytes).map_err(|e| e.to_string())?;
        if pkg.manifest.id != id || pkg.manifest.version != r.version {
            return Err("the package is not the one in the catalogue".into());
        }
        if !pkg.signer.as_ref().is_some_and(|s| s.continues(key, id)) {
            return Err("the package is not signed by the author the catalogue names".into());
        }
        crate::stops::refuse(&self.lock().state.stops, &pkg)?;
        Ok(pkg)
    }

    /// Downloads one add-on of the catalogue and checks it. What the page shows comes from the package.
    pub fn catalog_open(&self, source: &CatalogSource, id: &str, now: u64, get: Get<'_>) -> Result<Preview, String> {
        let c = self.catalog(source, false, now, get)?;
        let a = c.addons.into_iter().find(|a| a.id == id).ok_or("not in the catalogue")?;
        let r = registry::latest_compatible(&a.versions).ok_or("it needs a newer Hex Launcher")?;
        let file = self.preview_file(id);
        let kept = std::fs::read(&file).ok().filter(|b| registry::matches(b, r).is_ok());
        let bytes = match kept {
            Some(b) => b,
            None => get(&r.url, r.size)?,
        };
        let pkg = self.check_new(&bytes, id, &a.key, r)?;
        save_file(&file, &bytes)?;
        let m = &pkg.manifest;
        let picture = m.icon.as_ref().and_then(|i| pkg.files.iter().find(|(p, _)| p == i)).filter(|(_, b)| b.len() <= MAX_PREVIEW_PICTURE);
        let base64 = &base64::engine::general_purpose::STANDARD;
        Ok(Preview {
            id: m.id.clone(),
            name: m.name.clone(),
            author: m.author.clone(),
            description: m.description.clone(),
            version: m.version.clone(),
            whats_new: m.whats_new.clone(),
            picture: picture.map(|(p, b)| format!("data:{};base64,{}", crate::host::mime_of(p), base64.encode(b))),
            permissions: m.declared().iter().map(|p| PermInfo::of(p, false)).collect(),
            fingerprint: pkg.signer.as_ref().map(|s| sign::fingerprint(&s.key)).unwrap_or_default(),
            update_host: m.update_host(),
            installed: self.lock().addons.contains_key(id),
        })
    }

    /// Installs what [`AddonHost::catalog_open`] showed. Like every new add-on it is off and may do nothing until the user says so.
    pub fn catalog_install(&self, source: &CatalogSource, id: &str, now: u64, yes: Yes, get: Get<'_>) -> Result<InstallOutcome, String> {
        let c = self.catalog(source, false, now, get)?;
        let a = c.addons.into_iter().find(|a| a.id == id).ok_or("not in the catalogue")?;
        let r = registry::latest_compatible(&a.versions).ok_or("it needs a newer Hex Launcher")?;
        let bytes = std::fs::read(self.preview_file(id)).map_err(|_| "open its page first".to_string())?;
        let pkg = self.check_new(&bytes, id, &a.key, r)?;
        let o = self.install_package(pkg, None, yes)?;
        let _ = std::fs::remove_file(self.preview_file(id));
        Ok(o)
    }
}

/// Written next to its place and moved there, so that a power cut leaves no half of a file.
fn save_file(file: &Path, bytes: &[u8]) -> Result<(), String> {
    std::fs::create_dir_all(file.parent().unwrap_or(file)).and_then(|()| crate::storage::write_whole(file, bytes)).map_err(|e| e.to_string())
}
