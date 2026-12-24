//! The addon check for developers: every problem of a folder at once, each with the file, the field, what is wrong and how to fix it.
//! It never decides anything: installing goes through [`crate::package`] and [`crate::manifest`], which stop at the first error.

use crate::manifest::{ext_of, Manifest, MANIFEST_FILE};
use crate::package::{self, ALLOWED_EXTS, MAX_FILE};
use crate::perms::{event_need, Permission, EVENTS, HOST_METHODS};
use serde::Serialize;
use serde_json::Value;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// The addon cannot be installed.
    Error,
    /// It installs, but something will not work as expected.
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Problem {
    pub level: Level,
    pub file: String,
    pub field: Option<String>,
    pub message: String,
    pub hint: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Report {
    /// No errors (warnings are allowed).
    pub ok: bool,
    pub id: Option<String>,
    pub version: Option<String>,
    pub problems: Vec<Problem>,
}

impl Report {
    pub(crate) fn add(&mut self, level: Level, file: &str, field: Option<&str>, message: impl Into<String>, hint: Option<String>) {
        if self.problems.len() < 40 {
            self.problems.push(Problem { level, file: file.into(), field: field.map(Into::into), message: message.into(), hint });
        }
    }
}

pub(crate) const TOP: [&str; 14] = [
    "$schema",
    "id",
    "name",
    "version",
    "apiVersion",
    "author",
    "description",
    "icon",
    "entry",
    "permissions",
    "overrides",
    "contributes",
    "updateUrl",
    "whatsNew",
];
pub(crate) const CONTRIBUTES: [&str; 16] = [
    "homeSections",
    "gameActions",
    "librarySources",
    "themes",
    "settings",
    "provider",
    "gamePanels",
    "storeSources",
    "metadata",
    "wallpapers",
    "launchHooks",
    "commands",
    "tasks",
    "stores",
    "events",
    "locales",
];
pub(crate) const PERMISSIONS: [&str; 20] = [
    "storage",
    "notifications",
    "games.read",
    "home.sections",
    "game.actions",
    "library.source",
    "theme",
    "launch.exe",
    "game.panels",
    "store.data",
    "metadata",
    "wallpapers",
    "launch.hooks",
    "commands",
    "background",
    "games.activity",
    "events.library",
    "events.games",
    "events.downloads",
    "store.provider",
];

fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.to_lowercase().chars().take(40).collect(), b.to_lowercase().chars().collect());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let cost = if x == y { prev } else { 1 + prev.min(row[j]).min(row[j + 1]) };
            prev = std::mem::replace(&mut row[j + 1], cost);
        }
    }
    row[b.len()]
}

/// `Did you mean "x"?` for a close enough name.
pub(crate) fn near<'a>(word: &str, known: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let best = known.into_iter().filter(|k| !k.is_empty()).map(|k| (distance(word, k), k)).min()?;
    (best.0 <= 3 && best.0 < best.1.len()).then(|| format!("Did you mean \"{}\"?", best.1))
}

/// Checks a folder. Never fails: a folder that cannot be read is a report with one error.
pub fn check_folder(dir: &Path) -> Report {
    let mut r = Report::default();
    if !dir.is_dir() {
        r.add(Level::Error, "", None, "this is not a folder", None);
        return r;
    }
    let raw = match std::fs::metadata(dir.join(MANIFEST_FILE)).map_err(|e| e.to_string()) {
        Ok(m) if m.len() > 256 * 1024 => Err("the file is too large".to_string()),
        Ok(_) => std::fs::read_to_string(dir.join(MANIFEST_FILE)).map_err(|e| e.to_string()),
        Err(e) => Err(e),
    };
    match raw {
        Err(_) if !dir.join(MANIFEST_FILE).exists() => {
            r.add(Level::Error, MANIFEST_FILE, None, "the file is missing", Some("Every add-on needs hexaddon.json at the top of its folder.".into()));
        }
        Err(e) => r.add(Level::Error, MANIFEST_FILE, None, e, Some("Save it as UTF-8 text.".into())),
        Ok(text) => check_manifest(&text, &mut r),
    }
    check_files(dir, &mut r);
    check_named(dir, &mut r);
    let has_error = |r: &Report| r.problems.iter().any(|p| p.level == Level::Error);
    if !has_error(&r) {
        match package::read_source(dir) {
            Ok(p) => {
                check_package(&p, &mut r);
                check_code(&p, &mut r);
                let entry = p.manifest.entry.as_ref().and_then(|e| p.files.iter().find(|(f, _)| f == e));
                crate::texts::check(&p, entry.and_then(|(_, b)| std::str::from_utf8(b).ok()), &mut r);
                check_themes(&p, &mut r);
            }
            Err(package::PackageError::Format(e)) => r.add(Level::Error, MANIFEST_FILE, None, e, None),
            Err(e) => r.add(Level::Error, dir.file_name().map_or("".into(), |n| n.to_string_lossy()).as_ref(), None, e.to_string(), None),
        }
    }
    r.ok = !has_error(&r);
    r
}

fn check_manifest(text: &str, r: &mut Report) {
    let v: Value = match serde_json::from_str(text.trim_start_matches('\u{feff}')) {
        Ok(v) => v,
        Err(e) => {
            let hint = "JSON allows no comments and no comma after the last item, and every name is in double quotes.";
            r.add(Level::Error, MANIFEST_FILE, None, format!("not valid JSON at line {}, column {}", e.line(), e.column()), Some(hint.into()));
            return;
        }
    };
    let Some(o) = v.as_object() else {
        r.add(Level::Error, MANIFEST_FILE, None, "the file must be one JSON object: { ... }", None);
        return;
    };
    r.id = o.get("id").and_then(Value::as_str).map(str::to_string);
    r.version = o.get("version").and_then(Value::as_str).map(str::to_string);
    let before = r.problems.len();
    for k in o.keys().filter(|k| !TOP.contains(&k.as_str())) {
        r.add(Level::Error, MANIFEST_FILE, Some(k), "unknown field", near(k, TOP));
    }
    for (k, example) in
        [("id", "\"dev.yourname.my-addon\""), ("name", "\"My add-on\""), ("version", "\"1.0.0\""), ("apiVersion", "2"), ("author", "\"Your name\"")]
    {
        match o.get(k) {
            None => r.add(Level::Error, MANIFEST_FILE, Some(k), "required field is missing", Some(format!("Add \"{k}\": {example}"))),
            Some(x) if k == "apiVersion" && x.as_u64().is_none() => {
                r.add(Level::Error, MANIFEST_FILE, Some(k), "must be a whole number, without quotes", Some(format!("\"apiVersion\": {example}")));
            }
            Some(x) if matches!(k, "id" | "version" | "author") && !x.is_string() => {
                r.add(Level::Error, MANIFEST_FILE, Some(k), "must be text in double quotes", Some(format!("\"{k}\": {example}")));
            }
            _ => {}
        }
    }
    if let Some(p) = o.get("permissions").and_then(Value::as_array) {
        for x in p {
            let Some(s) = x.as_str() else {
                r.add(Level::Error, MANIFEST_FILE, Some("permissions"), "every permission is text in double quotes", None);
                continue;
            };
            if Permission::parse(s).is_none() {
                let hint = if s.starts_with("net") {
                    Some("Write the host only, like \"net:api.example.com\" or \"net:*.example.com\": no https://, no path, no local address.".into())
                } else {
                    near(s, PERMISSIONS)
                };
                r.add(Level::Error, MANIFEST_FILE, Some("permissions"), format!("unknown permission \"{s}\""), hint);
            }
        }
    }
    if let Some(c) = o.get("contributes").and_then(Value::as_object) {
        for k in c.keys().filter(|k| !CONTRIBUTES.contains(&k.as_str())) {
            r.add(Level::Error, MANIFEST_FILE, Some(&format!("contributes.{k}")), "unknown field", near(k, CONTRIBUTES));
        }
        for e in c.get("events").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
            if event_need(e).is_none() {
                r.add(Level::Error, MANIFEST_FILE, Some("contributes.events"), format!("unknown event \"{e}\""), near(e, EVENTS.iter().map(|x| x.0)));
            }
        }
    }
    if r.problems.len() == before {
        // the friendly checks found nothing: the real parser has the last word
        if let Err(e) = Manifest::parse(text) {
            let hint = if e.message.contains("is required by") { Some("Add it to \"permissions\".".to_string()) } else { None };
            let field = if e.field == "manifest" { None } else { Some(e.field.as_str()) };
            r.add(Level::Error, MANIFEST_FILE, field, e.message.clone(), hint);
        }
    }
}

fn check_files(dir: &Path, r: &mut Report) {
    fn walk(base: &Path, dir: &Path, depth: usize, seen: &mut usize, r: &mut Report) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Ok(meta) = std::fs::symlink_metadata(e.path()) else { continue };
            if name.starts_with('.') || package::is_dev_only(&name, meta.is_dir()) {
                continue;
            }
            *seen += 1;
            if *seen > 2000 {
                return;
            }
            let rel = e.path().strip_prefix(base).map(|p| p.to_string_lossy().replace('\\', "/")).unwrap_or(name);
            if meta.file_type().is_symlink() {
                r.add(Level::Error, &rel, None, "links are not allowed", Some("Copy the real file into the folder.".into()));
            } else if meta.is_dir() {
                if depth < 6 {
                    walk(base, &e.path(), depth + 1, seen, r);
                }
            } else if !ALLOWED_EXTS.contains(&ext_of(&rel).as_str()) {
                let hint = format!("Allowed: {}. Move the file out of the add-on's folder.", ALLOWED_EXTS.join(", "));
                r.add(Level::Error, &rel, None, "this file type is not allowed", Some(hint));
            } else if meta.len() > MAX_FILE {
                r.add(Level::Error, &rel, None, "larger than 2 MB", None);
            }
        }
    }
    walk(dir, dir, 0, &mut 0, r);
}

/// The files the manifest names: is each there, and can the language files be read?
fn check_named(dir: &Path, r: &mut Report) {
    let Some(m) = std::fs::read_to_string(dir.join(MANIFEST_FILE)).ok().and_then(|t| Manifest::parse(&t).ok()) else { return };
    let c = &m.contributes;
    let named = [("entry", m.entry.as_ref()), ("icon", m.icon.as_ref())].into_iter().filter_map(|(f, p)| Some((f, p?)));
    let named = named.chain(c.wallpapers.iter().map(|w| ("contributes.wallpapers", &w.image))).chain(c.locales.values().map(|p| ("contributes.locales", p)));
    for (field, path) in named {
        if !dir.join(path).is_file() {
            r.add(Level::Error, path, None, "the file is missing", Some(format!("\"{field}\" in hexaddon.json names it.")));
        } else if field == "contributes.locales" && std::fs::metadata(dir.join(path)).is_ok_and(|m| m.len() <= MAX_FILE) {
            let text = std::fs::read_to_string(dir.join(path)).unwrap_or_default();
            match serde_json::from_str::<Value>(&text) {
                Ok(v) if v.is_object() => {}
                Ok(_) => r.add(Level::Error, path, None, "the file must be one JSON object: { \"key\": \"text\" }", None),
                Err(e) => {
                    let hint = "JSON allows no comments and no comma after the last item, and every name is in double quotes. Save it as UTF-8 without a byte order mark.";
                    r.add(Level::Error, path, None, format!("not valid JSON at line {}, column {}", e.line(), e.column()), Some(hint.into()));
                }
            }
        }
    }
}

/// Hex writes in white, so a theme has to stay dark.
fn check_themes(p: &package::Package, r: &mut Report) {
    let shared = p.manifest.contributes.themes.iter().map(|t| (&t.id, &t.vars));
    for (id, vars) in shared {
        for (k, v) in vars.iter().filter(|(k, _)| k.starts_with("--bg") || *k == "--tint") {
            if crate::theme::contrast_with_white(v).is_some_and(|c| c < 7.0) {
                let hint = "Hex writes in white on it, and a theme cannot change the colour of the text. Take a darker colour.";
                r.add(Level::Warning, MANIFEST_FILE, Some(&format!("contributes.themes.{id}.{k}")), format!("{v} is too light to read on"), Some(hint.into()));
            }
        }
    }
}

/// What only matters once the add-on leaves its author's computer.
fn check_package(p: &package::Package, r: &mut Report) {
    if let Some(f) = crate::author::holds_private_key(&p.files) {
        let hint = "Whoever has it can publish updates as you. Keep it out of the folder.";
        r.add(Level::Error, f, None, "this file holds a private key", Some(hint.into()));
    }
    if let Some((f, _)) = p.files.iter().find(|(f, _)| !f.is_ascii()) {
        r.add(Level::Warning, f, None, "a signed package takes plain Latin file names only", Some("Rename the file.".into()));
    }
}

/// Does the script mention `name` as a string literal?
fn mentions(code: &str, name: &str) -> bool {
    ['\'', '"', '`'].iter().any(|q| code.contains(&format!("{q}{name}{q}")))
}

/// Hints from the text of the script. It is a text search, not a parser, so everything here is a warning at most.
fn check_code(p: &package::Package, r: &mut Report) {
    let m = &p.manifest;
    let c = &m.contributes;
    let declared = m.declared();
    let Some(entry) = &m.entry else { return };
    let Some(code) = p.files.iter().find(|(f, _)| f == entry).and_then(|(_, b)| std::str::from_utf8(b).ok()) else { return };
    // whole-line comments often name what the script does not use
    let code: String = code.lines().filter(|l| !l.trim_start().starts_with("//")).flat_map(|l| [l, "\n"]).collect();
    let code = code.as_str();
    let caps = c.provider.as_ref().map(|d| d.capabilities.clone()).unwrap_or_default();
    let store = |cap: &str| c.stores.iter().any(|s| s.capabilities.iter().any(|x| x == cap));
    let mut wanted: Vec<(String, String)> = Vec::new();
    for (on, handler, field) in [
        (!c.home_sections.is_empty(), "home.section", "homeSections"),
        (!c.game_actions.is_empty(), "game.action", "gameActions"),
        (!c.library_sources.is_empty(), "library.games", "librarySources"),
        (!c.game_panels.is_empty(), "game.panel", "gamePanels"),
        (!c.store_sources.is_empty(), "store.data", "storeSources"),
        (!c.metadata.is_empty(), "metadata.get", "metadata"),
        (c.launch_hooks.iter().any(|h| h.when == "before"), "launch.before", "launchHooks"),
        (c.launch_hooks.iter().any(|h| h.when == "after"), "launch.after", "launchHooks"),
        (!c.commands.is_empty(), "command.run", "commands"),
        (!c.tasks.is_empty(), "task.run", "tasks"),
        (store("library"), "store.library", "stores"),
        (store("launch"), "store.launch", "stores"),
        (store("install"), "store.install", "stores"),
        (store("update"), "store.update", "stores"),
        (store("uninstall"), "store.uninstall", "stores"),
        (store("pause"), "store.pause", "stores"),
        (store("pause"), "store.resume", "stores"),
        (store("cancel"), "store.cancel", "stores"),
        (store("move"), "store.move", "stores"),
        (store("progress"), "store.downloads", "stores"),
    ] {
        if on {
            wanted.push((handler.into(), field.into()));
        }
    }
    wanted.extend(caps.iter().map(|c| (format!("provider.{c}"), "provider".to_string())));
    for (h, field) in wanted {
        debug_assert!(HOST_METHODS.contains(&h.as_str()), "{h}");
        if !mentions(code, &h) {
            let hint = format!("Add hex.on('{h}', async (request) => ...)");
            r.add(Level::Warning, entry, Some(&format!("contributes.{field}")), format!("the script never answers '{h}'"), Some(hint));
        }
    }
    for e in c.events.iter().filter(|e| !mentions(code, e)) {
        r.add(
            Level::Warning,
            entry,
            Some("contributes.events"),
            format!("the script never listens to '{e}'"),
            Some(format!("Add hex.events.on('{e}', (data) => ...)")),
        );
    }
    let has = |p: &Permission| declared.contains(p);
    let any_net = declared.iter().any(|p| matches!(p, Permission::Net(_)));
    for (used, ok, perm) in [
        ("hex.storage.", has(&Permission::Storage), "storage"),
        ("hex.games.", has(&Permission::GamesRead), "games.read"),
        ("hex.toast(", has(&Permission::Notifications), "notifications"),
        ("hex.notify(", has(&Permission::Notifications), "notifications"),
        ("hex.net.fetch", any_net, "net:<host>"),
    ] {
        if code.contains(used) && !ok {
            r.add(
                Level::Warning,
                entry,
                Some("permissions"),
                format!("the script uses {} without the permission", used.trim_end_matches(['.', '('])),
                Some(format!("Add \"{perm}\" to \"permissions\" in hexaddon.json.")),
            );
        }
    }
    let activity = ["playtimeSeconds", "lastPlayed", ".favorite"].into_iter().find(|w| code.contains(w));
    if let Some(w) = activity.filter(|_| has(&Permission::GamesRead) && !has(&Permission::GamesActivity)) {
        let hint = "Add \"games.activity\" to \"permissions\" in hexaddon.json: without it the field is not there.";
        r.add(Level::Warning, entry, Some("permissions"), format!("the script uses {} without the permission", w.trim_start_matches('.')), Some(hint.into()));
    }
    if m.api_version < 2 {
        for used in ["hex.events.", "hex.log.", "hex.permissions.", "hex.refresh(", "hex.games.get("] {
            if code.contains(used) {
                let what = used.trim_end_matches(['.', '(']);
                r.add(Level::Warning, entry, None, format!("{what} needs API 2"), Some("Write \"apiVersion\": 2 in hexaddon.json.".into()));
            }
        }
    }
    let low = code.to_lowercase();
    if c.provider.is_none() {
        for link in ["steam://run", "steam://install", "steam://open", "?action=launch", "?action=install", "uplay://", "battlenet://"] {
            if low.contains(link) {
                r.add(Level::Warning, entry, None, format!("Hex does not open links like {link}"), Some(crate::links::REFUSED.into()));
            }
        }
    }
    for line in code.lines().map(str::trim_start) {
        if line.starts_with("import ") || line.starts_with("export ") || line.contains("require(") {
            let hint = "An add-on is one script. Join the files with a bundler (for example esbuild --bundle).";
            r.add(Level::Warning, entry, None, "import, export and require do not work", Some(hint.into()));
            break;
        }
    }
    let bare_fetch = code.match_indices("fetch(").any(|(i, _)| !code[..i].ends_with(|c: char| c == '.' || c == '_' || c == '$' || c.is_alphanumeric()));
    if bare_fetch {
        r.add(Level::Warning, entry, None, "fetch() is not available", Some("Use hex.net.fetch(url) and declare the host as a net: permission.".into()));
    }
    if code.contains("document.") || code.contains("localStorage") {
        r.add(
            Level::Warning,
            entry,
            None,
            "there is no page: document and localStorage do not exist",
            Some("Return data and Hex draws it; keep values with hex.storage.".into()),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(tag: &str, files: &[(&str, &str)]) -> Report {
        let dir = std::env::temp_dir().join(format!("hexaddon-lint-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (n, t) in files {
            std::fs::write(dir.join(n), t).unwrap();
        }
        let r = check_folder(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        r
    }

    fn text(r: &Report) -> String {
        r.problems.iter().map(|p| format!("{:?} {} {:?} {} {:?}\n", p.level, p.file, p.field, p.message, p.hint)).collect()
    }

    #[test]
    fn all_problems_at_once_with_suggestions() {
        let r = check(
            "many",
            &[
                (
                    "hexaddon.json",
                    r#"{ "id": "dev.t.x", "nmae": "X", "apiVersion": "2", "author": "a", "permissions": ["storge", "net:https://a.com"], "contributes": { "homeSection": [] } }"#,
                ),
                ("run.exe", "x"),
            ],
        );
        let t = text(&r);
        assert!(!r.ok);
        for needle in
            ["nmae", "Did you mean \\\"name\\\"", "without quotes", "\\\"storage\\\"", "Write the host only", "homeSections", "run.exe", "\"version\""]
        {
            assert!(t.contains(needle), "{needle} in\n{t}");
        }
    }

    #[test]
    fn json_errors_name_the_place() {
        let r = check("json", &[("hexaddon.json", "{\n  \"id\": \"a.b\",\n}")]);
        assert!(text(&r).contains("line 3"), "{}", text(&r));
        assert!(!check("none", &[]).ok);
    }

    #[test]
    fn a_silent_contribution_and_a_missing_permission_are_warnings() {
        let m = r#"{ "id": "dev.t.x", "name": "X", "version": "1.0.0", "apiVersion": 2, "author": "a", "entry": "main.js", "permissions": ["home.sections", "events.games"],
            "contributes": { "homeSections": [{ "id": "a", "title": "A" }], "events": ["game.started"] } }"#;
        let r = check("warn", &[("hexaddon.json", m), ("main.js", "const x = await fetch('https://a.com'); hex.storage.get('a');"), ("types.d.ts", "")]);
        let t = text(&r);
        assert!(r.ok, "{t}");
        for needle in ["home.section'", "game.started'", "fetch() is not available", "hex.storage without"] {
            assert!(t.contains(needle), "{needle} in\n{t}");
        }
        let good = "hex.on('home.section', () => []); hex.events.on('game.started', () => {});";
        assert!(check("good", &[("hexaddon.json", m), ("main.js", good)]).problems.is_empty());
    }

    #[test]
    fn samples_and_template_pass_without_a_word() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut dirs: Vec<_> = std::fs::read_dir(base.join("examples/addons")).unwrap().flatten().map(|e| e.path()).collect();
        dirs.push(base.join("sdk/template"));
        for d in dirs {
            let r = check_folder(&d);
            assert!(r.ok && r.problems.is_empty(), "{d:?}\n{}", text(&r));
        }
    }
}
