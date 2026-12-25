//! Developer mode: load an addon from the folder it is written in, reload it when a file changes, see its log, check it, pack it.
//!
//! Off until the user switches it on. A linked folder is never run in place: every change goes through the same package checks as an
//! install and lands in the addons folder as a copy, so developer mode opens no way around them. Grants survive a reload only as far as
//! the new manifest still declares them; a new permission starts ungranted like anywhere else.

use crate::author::{self, Packed};
use crate::explain::Around;
use crate::host::{AddonHost, InstallOutcome};
use crate::lint::{self, Report};
use crate::logs::Line;
use crate::package;
use crate::sign::AuthorKey;
use crate::Yes;
use serde::Serialize;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

/// What a reload did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reload {
    pub id: String,
    pub ok: bool,
    /// Why the new files were not taken (the last good version keeps running).
    pub error: Option<String>,
    /// Permissions the new manifest asks for that are not granted yet.
    pub needs_grant: Vec<String>,
}

/// Changes when any file the package would contain changes (name, size or time).
pub(crate) fn signature(dir: &Path) -> u64 {
    fn walk(dir: &Path, depth: usize, left: &mut usize, h: &mut impl Hasher) {
        let mut items: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().collect();
        items.sort_by_key(|e| e.file_name());
        for e in items {
            let name = e.file_name().to_string_lossy().into_owned();
            let Ok(meta) = std::fs::symlink_metadata(e.path()) else { continue };
            if name.starts_with('.') || package::is_dev_only(&name, meta.is_dir()) || *left == 0 {
                continue;
            }
            *left -= 1;
            name.hash(h);
            if meta.is_dir() {
                if depth < 6 {
                    walk(&e.path(), depth + 1, left, h);
                }
            } else {
                meta.len().hash(h);
                meta.modified().ok().hash(h);
            }
        }
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    walk(dir, 0, &mut (package::MAX_FILES * 2), &mut h);
    h.finish()
}

impl AddonHost {
    pub fn dev_mode(&self) -> bool {
        self.lock().state.dev_mode
    }

    /// Switching it off also switches off every addon that runs from a developer's folder.
    pub fn set_dev_mode(&self, on: bool) {
        let mut g = self.lock();
        g.state.dev_mode = on;
        if !on {
            let ids: Vec<String> = g.state.addons.iter().filter(|(_, s)| s.dev_path.is_some()).map(|(id, _)| id.clone()).collect();
            for id in &ids {
                if let Some(s) = g.state.addons.get_mut(id) {
                    s.enabled = false;
                }
                Self::drop_theme_of(&mut g, id);
            }
            Self::prune_overrides(&mut g, None);
            g.logs.clear_all();
            g.explained.clear();
        }
        self.save(&mut g);
    }

    fn dev_only(&self) -> Result<(), String> {
        if self.dev_mode() {
            Ok(())
        } else {
            Err("turn on developer mode first".into())
        }
    }

    /// Loads an addon from its source folder and remembers the folder, so that changes are picked up by [`AddonHost::dev_poll`].
    pub fn dev_link(&self, dir: &Path) -> Result<InstallOutcome, String> {
        self.dev_only()?;
        let dir = std::fs::canonicalize(dir).map_err(|_| "folder not found".to_string())?;
        if std::fs::canonicalize(self.root()).is_ok_and(|r| dir.starts_with(&r) || r.starts_with(&dir)) {
            return Err("choose a folder outside Hex's own add-ons folder".into());
        }
        let sig = signature(&dir);
        let pkg = package::read_source(&dir).map_err(|e| e.to_string())?;
        let out = self.install_package(pkg, Some(dir.display().to_string()), Yes::default())?;
        let mut g = self.lock();
        g.dev_sigs.insert(out.id.clone(), sig);
        g.logs.push(&out.id, "info", "hex", &format!("loaded {} from {}", out.version, plain(&dir)));
        Ok(out)
    }

    fn dev_folder(&self, id: &str) -> Result<PathBuf, String> {
        self.dev_only()?;
        self.lock().state.addons.get(id).and_then(|s| s.dev_path.clone()).map(PathBuf::from).ok_or_else(|| "not loaded from a folder".to_string())
    }

    /// Takes the files of the folder again, whether they changed or not.
    pub fn dev_reload(&self, id: &str) -> Result<Reload, String> {
        let dir = self.dev_folder(id)?;
        Ok(self.reload_from(id, &dir))
    }

    fn reload_from(&self, id: &str, dir: &Path) -> Reload {
        let sig = signature(dir);
        self.lock().dev_sigs.insert(id.to_string(), sig);
        let done = package::read_source(dir).map_err(|e| e.to_string()).and_then(|p| {
            if p.manifest.id != id {
                return Err(format!("the id changed to {}: load the folder again", p.manifest.id));
            }
            self.install_package(p, Some(dir.display().to_string()), Yes::default())
        });
        let mut g = self.lock();
        g.strikes.remove(id);
        Self::explain_again(&mut g, id);
        match done {
            Ok(o) => {
                g.logs.push(id, "info", "hex", "reloaded");
                if !o.needs_grant.is_empty() {
                    let msg = format!("not allowed yet: {}. Allow it on the add-on's page.", o.needs_grant.join(", "));
                    g.logs.push(id, "warn", "hex", &msg);
                }
                Reload { id: id.into(), ok: true, error: None, needs_grant: o.needs_grant }
            }
            Err(e) => {
                g.logs.push(id, "error", "hex", &format!("not reloaded, the last good version keeps running: {e}"));
                Reload { id: id.into(), ok: false, error: Some(e), needs_grant: Vec::new() }
            }
        }
    }

    /// Reloads the linked folders whose files changed since the last look. Cheap when nothing changed (names, sizes and times only).
    pub fn dev_poll(&self) -> Vec<Reload> {
        let linked: Vec<(String, PathBuf, Option<u64>)> = {
            let g = self.lock();
            if !g.state.dev_mode {
                return Vec::new();
            }
            g.state.addons.iter().filter_map(|(id, s)| Some((id.clone(), PathBuf::from(s.dev_path.as_ref()?), g.dev_sigs.get(id).copied()))).collect()
        };
        linked.into_iter().filter(|(_, dir, old)| dir.is_dir() && *old != Some(signature(dir))).map(|(id, dir, _)| self.reload_from(&id, &dir)).collect()
    }

    /// Every problem of a linked addon's folder, or of any folder.
    pub fn dev_check(&self, id_or_path: &str) -> Result<Report, String> {
        self.dev_only()?;
        let dir = self.dev_folder(id_or_path).unwrap_or_else(|_| PathBuf::from(id_or_path.trim().trim_matches('"')));
        Ok(lint::check_folder(&dir))
    }

    /// Packs the add-on, signed when there is a key, into the folder `<source folder>-release` next to it: what lies there can be put on the
    /// web as it is. Returns the folder and what was made.
    pub fn dev_pack(&self, id: &str, key: Option<&AuthorKey>) -> Result<(PathBuf, Packed), String> {
        let dir = self.dev_folder(id)?;
        let done = author::pack_folder(&dir, key)?;
        let out = author::release_folder(&dir)?;
        done.write(&out)?;
        Ok((PathBuf::from(plain(&out)), done))
    }

    /// A new addon from the template, in a folder that is new or empty.
    pub fn dev_create(&self, dir: &Path, name: &str) -> Result<InstallOutcome, String> {
        self.dev_only()?;
        if !dir.is_absolute() {
            return Err("give the full path of the new folder".into());
        }
        let name: String = name.chars().filter(|c| !c.is_control()).take(40).collect();
        let name = name.trim();
        if name.is_empty() {
            return Err("the add-on needs a name".into());
        }
        let id = author::id_for(name);
        if self.info(&id).is_some() {
            return Err(format!("{id} is already installed: choose another name"));
        }
        author::create_project(dir, name, &id, None, false)?;
        self.dev_link(dir)
    }

    // ---- the log

    /// A note of the host about an addon. Recorded only in developer mode.
    pub fn dev_note(&self, id: &str, level: &'static str, text: &str) {
        let mut g = self.lock();
        if g.state.dev_mode && g.addons.contains_key(id) {
            g.logs.push(id, level, "hex", text);
        }
    }

    /// In developer mode: writes down what of an answer Hex drops, and why. The same notes twice in a row are written once.
    pub(crate) fn explained(&self, id: &str, asked: &str, notes: impl FnOnce(&Around) -> Vec<String>) {
        let (policy, games_read) = {
            let g = self.lock();
            if !g.state.dev_mode || !g.addons.contains_key(id) {
                return;
            }
            (Self::policy(&g, id), Self::may_play(&g, id))
        };
        let dir = self.root().join(id);
        let notes = notes(&Around { policy: &policy, games_read, has_file: &|p| package::file_in(&dir, p, package::MAX_FILE).is_some() });
        let mut g = self.lock();
        if g.explained.get(&format!("{id}/{asked}")).is_some_and(|old| *old == notes) {
            return;
        }
        for n in &notes {
            g.logs.push(id, "warn", "hex", &format!("{asked}: {n}"));
        }
        g.explained.insert(format!("{id}/{asked}"), notes);
    }

    /// The next notes about this add-on are new ones, whatever they say.
    fn explain_again(g: &mut crate::host::Inner, id: &str) {
        g.explained.retain(|k, _| k.split('/').next() != Some(id));
    }

    pub fn dev_log(&self, id: &str, after: u64) -> Vec<Line> {
        self.lock().logs.since(id, after)
    }

    pub fn dev_log_clear(&self, id: &str) {
        let mut g = self.lock();
        g.logs.clear(id);
        Self::explain_again(&mut g, id);
    }
}

/// `\\?\C:\x` -> `C:\x`.
fn plain(p: &Path) -> String {
    let s = p.display().to_string();
    s.strip_prefix(r"\\?\").unwrap_or(&s).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::{ApiError, Outcome};
    use serde_json::{json, Value};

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
        let root = std::env::temp_dir().join(format!("hexaddon-dev-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        Env { host: AddonHost::open(&root.join("addons")), root }
    }

    const ID: &str = "dev.t.shop";

    fn write(e: &Env, perms: Value, main: &str) -> PathBuf {
        let dir = e.root.join("work");
        std::fs::create_dir_all(dir.join("node_modules/x")).unwrap();
        std::fs::write(dir.join("node_modules/x/tool.exe"), "MZ").unwrap();
        std::fs::write(dir.join("hexaddon.d.ts"), "").unwrap();
        let caps = json!(["library", "install", "progress"]);
        let m = json!({ "id": ID, "name": "Shop", "version": "1.0.0", "apiVersion": 2, "author": "t", "entry": "main.js", "permissions": perms,
            "contributes": { "stores": [{ "id": "s", "name": "S", "capabilities": caps }], "events": ["game.started"] } });
        std::fs::write(dir.join("hexaddon.json"), m.to_string()).unwrap();
        std::fs::write(dir.join("main.js"), main).unwrap();
        dir
    }

    fn call(e: &Env, m: &str, p: Value) -> Result<Outcome, ApiError> {
        e.host.call(ID, m, &p, 1_000_000)
    }

    #[test]
    fn nothing_works_until_developer_mode_is_on() {
        let e = env("off");
        let dir = write(&e, json!(["store.provider", "events.games"]), "1");
        assert!(e.host.dev_link(&dir).is_err());
        assert!(e.host.dev_check(&dir.display().to_string()).is_err());
        assert!(e.host.dev_create(&e.root.join("new"), "New").is_err());
        assert!(!e.root.join("new").exists());
        e.host.set_dev_mode(true);
        e.host.dev_link(&dir).unwrap();
        let info = e.host.info(ID).unwrap();
        assert!(!info.enabled && info.dev_path.is_some() && info.permissions.iter().all(|p| !p.granted), "a linked addon starts like any other");
        e.host.set_enabled(ID, true).unwrap();
        e.host.set_dev_mode(false);
        assert!(!e.host.info(ID).unwrap().enabled);
        assert!(e.host.set_enabled(ID, true).is_err(), "a developer's folder runs only in developer mode");
        assert!(e.host.dev_poll().is_empty());
    }

    #[test]
    fn reload_keeps_the_good_version_and_never_widens_grants() {
        let e = env("reload");
        e.host.set_dev_mode(true);
        let dir = write(&e, json!(["store.provider", "events.games"]), "1");
        e.host.dev_link(&dir).unwrap();
        e.host.grant_all(ID).unwrap();
        e.host.set_enabled(ID, true).unwrap();
        assert!(e.host.dev_poll().is_empty(), "nothing changed");

        std::fs::write(dir.join("main.js"), "changed").unwrap();
        assert!(e.host.dev_poll()[0].ok);
        assert_eq!(e.host.entry_source(ID).unwrap(), "changed");

        std::fs::write(dir.join("evil.exe"), "MZ").unwrap();
        let r = e.host.dev_poll();
        assert!(!r[0].ok && r[0].error.as_ref().unwrap().contains("evil.exe"));
        assert_eq!(e.host.entry_source(ID).unwrap(), "changed");
        std::fs::remove_file(dir.join("evil.exe")).unwrap();

        write(&e, json!(["store.provider", "events.games", "launch.exe", "net:api.example.com"]), "third");
        let r = e.host.dev_poll();
        assert_eq!(r[0].needs_grant, ["launch.exe", "net:api.example.com"]);
        assert!(e.host.info(ID).unwrap().enabled);
        assert_eq!(call(&e, "net.fetch", json!({ "url": "https://api.example.com" })).unwrap_err().code, "denied");
        // crashes of a linked addon are told, not punished
        assert!((0..5).all(|i| !e.host.strike(ID, "boom", i)));
        assert!(e.host.dev_log(ID, 0).iter().any(|l| l.level == "error" && l.text == "boom"));
    }

    #[test]
    fn the_log_says_what_was_dropped_and_why_once() {
        let e = env("dropped");
        e.host.set_dev_mode(true);
        let dir = write(&e, json!(["store.provider", "events.games"]), "1");
        e.host.dev_link(&dir).unwrap();
        e.host.grant_all(ID).unwrap();
        e.host.set_enabled(ID, true).unwrap();
        let notes = |e: &Env| e.host.dev_log(ID, 0).into_iter().filter(|l| l.text.contains("store.downloads")).map(|l| l.text).collect::<Vec<_>>();
        let ask = |e: &Env, state: &str| e.host.store_answer(ID, "s", "downloads", &json!([{ "game": "a", "state": state }])).unwrap();
        for _ in 0..5 {
            assert_eq!(ask(&e, "running"), json!([]));
        }
        assert_eq!(notes(&e).len(), 1, "asked every second, said once");
        assert!(notes(&e)[0].contains("state is \"running\": one of queued"), "{:?}", notes(&e));
        ask(&e, "queued");
        ask(&e, "running");
        assert_eq!(notes(&e).len(), 2, "it was well in between");
        e.host.dev_log_clear(ID);
        ask(&e, "running");
        assert_eq!(notes(&e).len(), 1, "an emptied log is told again");
        // an ordinary user has no log, and no work is done for one
        e.host.set_dev_mode(false);
        assert!(e.host.dev_log(ID, 0).is_empty());
    }

    #[test]
    fn hex_folder_cannot_be_linked_and_an_install_ends_the_link() {
        let e = env("link");
        e.host.set_dev_mode(true);
        let dir = write(&e, json!(["store.provider", "events.games"]), "1");
        e.host.dev_link(&dir).unwrap();
        assert!(e.host.dev_link(&e.host.root().join(ID)).is_err());
        assert!(e.host.dev_link(&e.root).is_err(), "nor a folder around it");
        e.host.install_path(&dir, Yes::default()).unwrap();
        assert!(e.host.info(ID).unwrap().dev_path.is_none());
        assert!(e.host.dev_reload(ID).is_err());
    }

    #[test]
    fn create_and_pack() {
        let e = env("create");
        e.host.set_dev_mode(true);
        let dir = e.root.join("proj");
        let o = e.host.dev_create(&dir, "Мой \"ряд\" Row 1").unwrap();
        assert_eq!(o.id, "dev.example.row-1");
        assert!(dir.join("hexaddon.d.ts").exists());
        assert!(e.host.dev_check(&o.id).unwrap().problems.is_empty());
        assert!(e.host.dev_create(&dir, "Other").is_err(), "never writes into a folder with files");
        assert!(e.host.dev_create(Path::new("relative"), "Other").is_err());
        let (out, made) = e.host.dev_pack(&o.id, None).unwrap();
        assert!(made.key.is_none() && made.update.is_none());
        assert!(e.host.dev_poll().is_empty());
        let done = e.host.install_path(&out.join(&made.file), Yes::default()).unwrap();
        assert!(done.replaced.is_some() && !done.signed, "the packed file installs, checksum included");
    }

    #[test]
    fn store_answers_need_the_grant_and_the_capability() {
        let e = env("store");
        e.host.set_dev_mode(true);
        e.host.dev_link(&write(&e, json!(["store.provider", "events.games", "launch.exe"]), "1")).unwrap();
        let lib = json!([{ "id": "g", "title": "G" }]);
        let code = |r: Result<Value, ApiError>| r.unwrap_err().code;
        assert_eq!(code(e.host.store_answer(ID, "s", "library", &lib)), "disabled");
        e.host.set_enabled(ID, true).unwrap();
        assert_eq!(code(e.host.store_answer(ID, "s", "library", &lib)), "denied");
        e.host.set_permission(ID, "store.provider", true).unwrap();
        assert_eq!(e.host.store_answer(ID, "s", "library", &lib).unwrap()[0]["id"], "g");
        assert_eq!(code(e.host.store_answer(ID, "s", "uninstall", &json!({}))), "denied");
        assert_eq!(code(e.host.store_answer(ID, "s", "format", &json!({}))), "bad_params");
        assert_eq!(code(e.host.store_answer(ID, "other", "library", &lib)), "not_found");
        // a program needs launch.exe AND a folder the user picked
        let exe = json!({ "launch": { "exe": "C:\\Games\\a.exe" } });
        assert!(e.host.store_answer(ID, "s", "install", &exe).unwrap()["launch"].is_null());
        e.host.set_permission(ID, "launch.exe", true).unwrap();
        assert!(e.host.store_answer(ID, "s", "install", &exe).unwrap()["launch"].is_null());
        e.host.add_exe_root(ID, "C:\\Games").unwrap();
        assert!(!e.host.store_answer(ID, "s", "install", &exe).unwrap()["launch"].is_null());
        e.host.set_permission(ID, "store.provider", false).unwrap();
        assert_eq!(code(e.host.store_answer(ID, "s", "library", &lib)), "denied");
    }

    #[test]
    fn events_reach_only_those_who_may_hear_them() {
        let e = env("events");
        e.host.set_dev_mode(true);
        e.host.dev_link(&write(&e, json!(["store.provider", "events.games", "games.read"]), "1")).unwrap();
        e.host.set_enabled(ID, true).unwrap();
        let data = json!({ "game": { "id": "steam:1", "title": "T\u{0}", "installDir": "C:\\secret" }, "user": "x" });
        let none = Default::default();
        assert!(e.host.event_targets("game.started", &data, &none).is_empty(), "not granted");
        e.host.set_permission(ID, "events.games", true).unwrap();
        assert_eq!(e.host.event_targets("game.started", &data, &none), [(ID.to_string(), json!({ "game": null }))], "an id names the game");
        e.host.set_permission(ID, "games.read", true).unwrap();
        let full = e.host.event_targets("game.started", &data, &none)[0].1.to_string();
        assert!(full.contains("\"T\"") && !full.contains("secret") && !full.contains("user"));
        assert!(e.host.event_targets("game.stopped", &data, &none).is_empty(), "not declared");
        assert!(e.host.event_targets("game.started", &data, &["steam:1".to_string()].into()).is_empty(), "a hidden game");
        assert!(e.host.event_targets("nope", &data, &none).is_empty());
        assert!(e.host.event_targets("game.started", &json!({ "game": "x" }), &none).is_empty());
    }

    #[test]
    fn new_calls_go_through_the_gate() {
        let e = env("gate");
        e.host.set_dev_mode(true);
        e.host.dev_link(&write(&e, json!(["store.provider", "events.games", "games.read", "games.activity"]), "1")).unwrap();
        e.host.set_enabled(ID, true).unwrap();
        let err = call(&e, "games.get", json!({ "id": "a" })).unwrap_err();
        assert!(err.code == "denied" && err.message.contains("not granted by the user"));
        assert!(call(&e, "storage.get", json!({ "key": "a" })).unwrap_err().message.contains("hexaddon.json"));
        e.host.set_permission(ID, "games.read", true).unwrap();
        assert_eq!(call(&e, "games.list", json!({})).unwrap(), Outcome::Games { activity: false, id: None });
        assert_eq!(call(&e, "games.get", json!({ "id": 5 })).unwrap_err().code, "bad_params");
        assert_eq!(call(&e, "permissions.list", json!({})).unwrap(), Outcome::Value(json!(["games.read"])));
        call(&e, "log", json!({ "level": "root", "text": "hi" })).unwrap();
        let log = e.host.dev_log(ID, 0);
        assert!(log.iter().any(|l| l.source == "addon" && l.level == "info" && l.text == "hi"));
        assert!(log.iter().any(|l| l.source == "hex" && l.text.contains("storage.get refused")));
        assert!((0..10).filter(|_| call(&e, "refresh", json!({})).is_ok()).count() <= 3);
    }

    #[test]
    fn api_2_things_say_so_in_an_api_1_manifest() {
        let m = |api: u32| {
            format!(
                r#"{{ "id": "dev.t.a", "name": "A", "version": "1.0.0", "apiVersion": {api}, "author": "t", "permissions": ["games.read", "games.activity"] }}"#
            )
        };
        assert!(crate::Manifest::parse(&m(2)).is_ok());
        assert!(crate::Manifest::parse(&m(1)).unwrap_err().message.contains("\"apiVersion\": 2"));
    }
}
