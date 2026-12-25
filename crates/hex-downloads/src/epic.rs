//! Epic. Two launchers exist: the classic one (`Manifests\*.item`, `LauncherInstalled.dat`) and the per-user one
//! (`installations.jsonl`). Both are watched. Installs go through Epic's own window. A game of the classic launcher can be moved:
//! its folder is named in three fields of the `.item` file and once in `LauncherInstalled.dat`. The per-user launcher's files are
//! only read. Epic has no command that quits it, so for a move the user quits it.

use crate::official::Official;
use hex_core::{
    ActionRoute, ActionSupport, BackendInfo, BackendStep, ControlLevel, DownloadAction, DownloadBackend, DownloadIssue, DownloadKind, DownloadRequest,
    DownloadState, DownloadTarget, FileEdit, ObservedDownload, Source, SourceError,
};
use hex_sources::epic::{read_log, InstallLog};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const PATHS: [&str; 3] = ["InstallLocation", "StagingLocation", "ManifestLocation"];

pub struct EpicBackend {
    pub installed: bool,
    /// Folder with the classic launcher's `.item` files.
    pub manifests: Option<PathBuf>,
    pub installed_dat: Option<PathBuf>,
    /// Data folder of the per-user launcher.
    pub user: Option<PathBuf>,
    pub official: Official,
}

fn parse(t: &str) -> Option<Value> {
    serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()
}

fn json(path: &Path) -> Option<(String, Value)> {
    let t = std::fs::read_to_string(path).ok()?;
    let v = parse(&t)?;
    Some((t, v))
}

fn text<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v.get(k)?.as_str().filter(|s| !s.is_empty())
}
fn is(v: &Value, k: &str, want: bool) -> bool {
    v.get(k).and_then(Value::as_bool) == Some(want)
}

/// The text with the value `old` of `key` replaced by `new`; it must be there exactly `times` times. Everything else stays as it is.
fn swap(raw: &str, key: &str, old: &str, new: &str, times: usize) -> Option<String> {
    let lit = |s: &str| serde_json::to_string(s).ok();
    let (k, o, n) = (lit(key)?, lit(old)?, lit(new)?);
    let (mut out, mut rest, mut hits) = (String::with_capacity(raw.len()), raw, 0);
    while let Some(i) = rest.find(&k) {
        let (head, tail) = rest.split_at(i + k.len());
        out.push_str(head);
        rest = tail;
        let gap = rest.len() - rest.trim_start_matches(|c: char| c.is_whitespace() || c == ':').len();
        if rest[gap..].starts_with(&o) {
            out.push_str(&rest[..gap]);
            out.push_str(&n);
            rest = &rest[gap + o.len()..];
            hits += 1;
        }
    }
    out.push_str(rest);
    (hits == times).then_some(out)
}

/// `old` or a path under it -> the same place under `new`, keeping the file's own separators.
fn rebase(value: &str, old: &str, new: &str) -> Option<String> {
    let rest = value.strip_prefix(old)?;
    (rest.is_empty() || rest.starts_with(['/', '\\'])).then(|| format!("{new}{rest}"))
}

/// A folder for comparing: Epic writes the same one with either slash and in different case. Ends with a separator.
fn place(p: &str) -> String {
    format!("{}/", p.replace('\\', "/").trim_end_matches('/').to_lowercase())
}

/// `edited` parses and differs from `before` only in `PATHS`.
fn only_paths_differ(before: &Value, edited: &str) -> bool {
    let strip = |v: Value| match v {
        Value::Object(mut m) => {
            PATHS.iter().for_each(|k| {
                m.remove(*k);
            });
            Some(m)
        }
        _ => None,
    };
    let (a, b) = (strip(before.clone()), parse(edited).and_then(strip));
    a.is_some() && a == b
}

impl EpicBackend {
    fn items(&self) -> Vec<(PathBuf, String, Value)> {
        let Some(rd) = self.manifests.as_ref().and_then(|d| std::fs::read_dir(d).ok()) else { return Vec::new() };
        rd.flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("item")))
            .filter_map(|p| json(&p).map(|(t, v)| (p, t, v)))
            .collect()
    }

    /// The per-user launcher's log. Only version 1 is known.
    fn user_log(&self) -> InstallLog {
        let text = self.user.as_ref().and_then(|u| hex_sources::util::read_text(&u.join("installations.jsonl")).ok());
        text.map(|t| read_log(&t)).filter(|l| l.header_version == Some(1)).unwrap_or_default()
    }

    fn relocate(&self, req: &DownloadRequest) -> Result<BackendStep, DownloadIssue> {
        let bad = DownloadIssue::UnknownFormat;
        let all = self.items();
        let mut own = all.iter().filter(|(_, _, v)| text(v, "AppName") == Some(&req.native_id));
        let (_, _, v) = own.next().filter(|_| own.next().is_none()).ok_or(bad)?;
        // the per-user launcher took this game over: the classic files no longer decide
        if self.user_log().installs.iter().any(|u| u.app == req.native_id) {
            return Err(bad);
        }
        let old = text(v, "InstallLocation").ok_or(bad)?.to_string();
        let from = PathBuf::from(&old);
        let to = req.target.as_ref().ok_or(bad)?.join(from.file_name().ok_or(bad)?);
        if !from.is_dir() || to == from || to.starts_with(&from) {
            return Err(bad);
        }
        // the folder is copied and then deleted, and only this file says which one it is
        if !crate::place::one_game(&from) || !has_mark(&from, &req.native_id) {
            return Err(bad);
        }
        let new = to.to_string_lossy().into_owned();

        // every add-on has a file of its own that names the same folder: they move together
        let mut edits = Vec::new();
        for (path, raw, v) in all {
            let Some(at) = text(&v, "InstallLocation").filter(|l| place(l).starts_with(&place(&old))) else { continue };
            // a game of its own inside this folder is not ours to move
            if place(at) != place(&old) || v.get("FormatVersion").and_then(Value::as_u64) != Some(0) || !is(&v, "bIsIncompleteInstall", false) {
                return Err(bad);
            }
            let mut out = raw.clone();
            for k in PATHS {
                let Some(o) = text(&v, k) else { continue };
                out = swap(&out, k, o, &rebase(o, at, &new).ok_or(bad)?, 1).ok_or(bad)?;
            }
            if !only_paths_differ(&v, &out) {
                return Err(bad);
            }
            edits.push(FileEdit { path, before: Some(raw.into_bytes()), after: Some(out.into_bytes()) });
        }

        let dat = self.installed_dat.as_ref().ok_or(bad)?;
        if dat.exists() {
            let (raw, v) = json(dat).ok_or(bad)?;
            let list = v.get("InstallationList").and_then(Value::as_array).ok_or(bad)?;
            // the game and its add-ons name the same folder
            let mut names: BTreeMap<&str, usize> = BTreeMap::new();
            for at in list.iter().filter_map(|e| text(e, "InstallLocation")).filter(|l| place(l) == place(&old)) {
                *names.entry(at).or_default() += 1;
            }
            if !names.is_empty() {
                let mut out = raw.clone();
                for (at, times) in names {
                    out = swap(&out, "InstallLocation", at, &new, times).ok_or(bad)?;
                }
                let same = parse(&out).and_then(|a| Some(a.get("InstallationList")?.as_array()?.len())) == Some(list.len());
                if !same {
                    return Err(bad);
                }
                edits.push(FileEdit { path: dat.clone(), before: Some(raw.into_bytes()), after: Some(out.into_bytes()) });
            }
        }
        Ok(BackendStep::Relocate { folders: vec![(from, to)], edits })
    }
}

/// The launcher leaves a note with the game's name in every folder it installs to: `.egstore/<install id>.mancpn`.
fn has_mark(dir: &Path, app: &str) -> bool {
    let notes = std::fs::read_dir(dir.join(".egstore")).into_iter().flatten().flatten().map(|e| e.path());
    notes.filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("mancpn"))).any(|p| json(&p).is_some_and(|(_, v)| text(&v, "AppName") == Some(app)))
}

fn seen(id: &str, title: Option<&str>, kind: DownloadKind, state: DownloadState, dir: Option<&str>) -> ObservedDownload {
    ObservedDownload {
        native_id: id.to_string(),
        title: title.map(str::to_string),
        kind,
        state,
        issue: None,
        bytes_done: None,
        bytes_total: None,
        estimated: false,
        speed_bps: None,
        wait: None,
        folder: dir.map(PathBuf::from),
    }
}

impl DownloadBackend for EpicBackend {
    fn source(&self) -> Source {
        Source::Epic
    }

    fn info(&self) -> BackendInfo {
        let a = |action, route| ActionSupport { action, route };
        let mut actions = vec![a(DownloadAction::Install, ActionRoute::ClientWindow), a(DownloadAction::OpenClient, ActionRoute::ClientWindow)];
        if self.manifests.is_some() {
            actions.push(a(DownloadAction::Move, ActionRoute::ClientClosed));
        }
        BackendInfo {
            source: Source::Epic,
            level: ControlLevel::StartAndWatch,
            actions,
            drive_choice: false,
            watches: true,
            shows_progress: false,
            shows_speed: false,
            installed: self.installed,
        }
    }

    fn watch(&self, client_running: bool) -> Result<Vec<ObservedDownload>, SourceError> {
        let live = if client_running { DownloadState::Downloading } else { DownloadState::Paused };
        let mut out = Vec::new();
        for (_, _, v) in self.items() {
            if let (true, Some(id)) = (is(&v, "bIsIncompleteInstall", true), text(&v, "AppName")) {
                out.push(seen(id, text(&v, "DisplayName"), DownloadKind::Install, live, text(&v, "InstallLocation")));
            }
        }
        for i in self.user_log().games(|_| true) {
            let dir = Some(i.dir.as_str()).filter(|d| !d.is_empty());
            if !i.complete {
                let kind = if i.updating() { DownloadKind::Update } else { DownloadKind::Install };
                out.push(seen(&i.app, None, kind, live, dir));
            } else if i.pending.is_some() {
                out.push(seen(&i.app, None, DownloadKind::Update, DownloadState::Queued, dir));
            }
        }
        let mut ids = std::collections::HashSet::new();
        out.retain(|o| ids.insert(o.native_id.clone()));
        Ok(out)
    }

    fn is_installed(&self, native_id: &str) -> bool {
        self.items().iter().any(|(_, _, v)| text(v, "AppName") == Some(native_id) && is(v, "bIsIncompleteInstall", false))
            // no for a game that is being updated as well: the service sees by this that its download is over
            || self.user_log().games(|_| true).iter().any(|i| i.app == native_id && i.complete)
    }

    fn targets(&self) -> Vec<DownloadTarget> {
        // the folders Epic games already live in
        let parent = |v: &Value| Path::new(text(v, "InstallLocation")?).parent().map(Path::to_path_buf);
        let mut v: Vec<PathBuf> = self.items().iter().filter_map(|(_, _, v)| parent(v)).filter(|p| p.is_dir()).collect();
        v.sort();
        v.dedup();
        v.into_iter().map(|path| DownloadTarget { path, drive: String::new(), free_bytes: None, fits: None, is_default: false }).collect()
    }

    fn route(&self, req: &DownloadRequest) -> Result<ActionRoute, DownloadIssue> {
        match req.action {
            DownloadAction::Move if req.target.is_some() => self.relocate(req).map(|_| ActionRoute::ClientClosed),
            DownloadAction::Move if self.items().iter().any(|(_, _, v)| text(v, "AppName") == Some(&req.native_id)) => Ok(ActionRoute::ClientClosed),
            DownloadAction::Move => Err(DownloadIssue::UnknownFormat),
            _ => self.official.route(req),
        }
    }

    fn may_recover(&self, native_id: &str, files: &[&Path], folders: &[(PathBuf, PathBuf)]) -> bool {
        let item = |p: &Path| {
            let own = p.parent().zip(self.manifests.as_deref()).is_some_and(|(d, m)| crate::place::same(d, m));
            own && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("item"))
        };
        let dat = |p: &Path| self.installed_dat.as_deref().is_some_and(|d| crate::place::same(p, d));
        // of the two folders one is whole at any moment
        let game = |f: &Path, t: &Path| f.file_name() == t.file_name() && (has_mark(f, native_id) || has_mark(t, native_id));
        files.iter().all(|p| item(p) || dat(p)) && folders.iter().all(|(f, t)| game(f, t))
    }

    fn step(&self, req: &DownloadRequest) -> Result<BackendStep, DownloadIssue> {
        match req.action {
            DownloadAction::Move => self.relocate(req),
            _ => self.official.step(req),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdir::Dir;

    fn item(app: &str, dir: &Path, incomplete: bool) -> String {
        let p = serde_json::to_string(&dir.to_string_lossy()).unwrap();
        let sub = serde_json::to_string(&format!("{}/.egstore", dir.to_string_lossy())).unwrap();
        format!("{{\n\t\"FormatVersion\": 0,\n\t\"bIsIncompleteInstall\": {incomplete},\n\t\"ManifestLocation\": {sub},\n\t\"DisplayName\": \"Game {app}\",\n\t\"InstallLocation\": {p},\n\t\"StagingLocation\": {sub},\n\t\"AppName\": \"{app}\",\n\t\"Unknown\": [1, 2]\n}}")
    }
    fn dat(rows: &[(&str, &Path)]) -> String {
        let rows: Vec<Value> = rows.iter().map(|(a, d)| serde_json::json!({"InstallLocation": d.to_string_lossy(), "AppName": a})).collect();
        serde_json::to_string_pretty(&serde_json::json!({ "InstallationList": rows })).unwrap()
    }
    fn setup(d: &Dir) -> EpicBackend {
        let games = d.0.join("Games");
        let sugar = games.join("Sugar");
        d.put("Games/Sugar/g.exe", "x");
        d.put("Games/Sugar/.egstore/0A.mancpn", "{\"FormatVersion\":0,\"AppName\":\"Sugar\"}");
        std::fs::create_dir_all(d.0.join("Other")).unwrap();
        d.put("m/a.item", &item("Sugar", &sugar, false));
        d.put("m/b.item", &item("Half", &games.join("Half"), true));
        d.put("LauncherInstalled.dat", &dat(&[("Sugar", &sugar), ("SugarDlc", &sugar), ("Else", &games.join("SugarRush"))]));
        EpicBackend {
            installed: true,
            manifests: Some(d.0.join("m")),
            installed_dat: Some(d.0.join("LauncherInstalled.dat")),
            user: Some(d.0.join("u")),
            official: Official::none(Source::Epic),
        }
    }
    fn mv(d: &Dir) -> DownloadRequest {
        DownloadRequest {
            id: "epic:Sugar".into(),
            source: Source::Epic,
            native_id: "Sugar".into(),
            title: "S".into(),
            action: DownloadAction::Move,
            target: Some(d.0.join("Other")),
            owned: true,
            install_dir: None,
            size_bytes: None,
            variant: None,
            at: 0,
        }
    }

    #[test]
    fn watches_both_launchers() {
        let d = Dir::new("epic");
        let b = setup(&d);
        d.put(
            "u/installations.jsonl",
            "{\"version\":1,\"entries\":3}\n{\"installationId\":\"1\",\"artifactId\":\"New\",\"complete\":false,\"dir\":\"D:/N\"}\n\
             {\"installationId\":\"2\",\"artifactId\":\"Upd\",\"complete\":true,\"dir\":\"D:/U\",\"pendingVersion\":\"2\"}\n\
             {\"installationId\":\"3\",\"artifactId\":\"Old\",\"complete\":false}\n{\"installationId\":\"3\",\"deleted\":true}\n",
        );
        let v = b.watch(true).unwrap();
        let get = |id: &str| v.iter().find(|o| o.native_id == id).map(|o| (o.kind, o.state));
        assert_eq!(v.len(), 3);
        assert_eq!(get("Half"), Some((DownloadKind::Install, DownloadState::Downloading)));
        assert_eq!(get("New"), Some((DownloadKind::Install, DownloadState::Downloading)));
        assert_eq!(get("Upd"), Some((DownloadKind::Update, DownloadState::Queued)));
        assert!(b.watch(false).unwrap().iter().any(|o| o.state == DownloadState::Paused));
        assert!(b.is_installed("Sugar") && b.is_installed("Upd") && !b.is_installed("Half") && !b.is_installed("Old"));
        d.put("u/installations.jsonl", "{\"version\":2}\n{\"installationId\":\"1\",\"artifactId\":\"New\",\"complete\":false}\n");
        assert_eq!(b.watch(true).unwrap().len(), 1, "an unknown version is not read");
    }

    #[test]
    fn add_ons_and_fab_content_are_no_downloads() {
        let d = Dir::new("epic");
        let b = setup(&d);
        let log = include_str!("../../hex-sources/tests/fixtures/epic-installations.jsonl");
        let half = log.replace("\"complete\":true", "\"complete\":false").replace("@ROOT@", "D:/Invented");
        d.put("u/installations.jsonl", &half);
        let mut ids: Vec<String> = b.watch(true).unwrap().into_iter().map(|o| o.native_id).filter(|i| i != "Half").collect();
        ids.sort();
        assert_eq!(ids, ["GameA", "GameF"]);
        assert!(!b.is_installed("GameA"));
        d.put("u/installations.jsonl", &log.replace("@ROOT@", "D:/Invented"));
        assert!(b.is_installed("GameA") && !b.is_installed("GameD"));
    }

    #[test]
    fn an_update_of_the_new_launcher_is_no_first_install() {
        let d = Dir::new("epic");
        let b = setup(&d);
        d.put("Games/Upd/g.exe", "x");
        let line = |complete: bool, dir: &str| {
            let dir = d.0.join("Games").join(dir);
            let v = serde_json::json!({"installationId": "1", "artifactId": "Upd", "complete": complete, "dir": dir, "launchExecutable": "g.exe"});
            format!("{v}\n")
        };
        let row = |lines: &[String], up: bool| {
            d.put("u/installations.jsonl", &format!("{{\"version\":1}}\n{}", lines.concat()));
            b.watch(up).unwrap().into_iter().find(|o| o.native_id == "Upd").map(|o| (o.kind, o.state))
        };
        let (done, busy) = (line(true, "Upd"), line(false, "Upd"));
        assert_eq!(row(&[done.clone(), busy.clone()], true), Some((DownloadKind::Update, DownloadState::Downloading)));
        assert_eq!(row(&[done.clone(), busy.clone()], false), Some((DownloadKind::Update, DownloadState::Paused)));
        assert!(!b.is_installed("Upd"), "not before the update is over");
        assert_eq!(row(std::slice::from_ref(&busy), true), Some((DownloadKind::Install, DownloadState::Downloading)));
        assert_eq!(row(&[done.clone(), line(false, "Else")], true), Some((DownloadKind::Install, DownloadState::Downloading)));
        assert_eq!(row(&[done.clone(), busy, done], true), None);
        assert!(b.is_installed("Upd"));
    }

    #[test]
    fn move_changes_only_the_paths_of_this_game() {
        let d = Dir::new("epic");
        let b = setup(&d);
        let BackendStep::Relocate { folders, edits } = b.step(&mv(&d)).unwrap() else { panic!() };
        let new = d.0.join("Other").join("Sugar");
        assert_eq!(folders, vec![(d.0.join("Games").join("Sugar"), new.clone())]);
        let new = new.to_string_lossy().into_owned();
        let it: Value = serde_json::from_slice(edits[0].after.as_ref().unwrap()).unwrap();
        assert_eq!(text(&it, "InstallLocation"), Some(&*new));
        assert_eq!(text(&it, "StagingLocation"), Some(&*format!("{new}/.egstore")));
        assert_eq!(it["Unknown"], serde_json::json!([1, 2]));
        let l: Value = serde_json::from_slice(edits[1].after.as_ref().unwrap()).unwrap();
        let at = |i: usize| text(&l["InstallationList"][i], "InstallLocation").unwrap().to_string();
        assert_eq!((at(0), at(1)), (new.clone(), new));
        assert!(at(2).ends_with("SugarRush"));
    }

    #[test]
    fn add_ons_move_with_their_game_and_a_game_inside_the_folder_stops_it() {
        let d = Dir::new("epic");
        let b = setup(&d);
        let sugar = d.0.join("Games").join("Sugar");
        // the add-on's file writes the folder with the other slash
        let other = PathBuf::from(sugar.to_string_lossy().replace('\\', "/"));
        d.put("m/dlc.item", &item("SugarDlc", &other, false));
        d.put("LauncherInstalled.dat", &dat(&[("Sugar", &sugar), ("SugarDlc", &other)]));
        let BackendStep::Relocate { edits, .. } = b.step(&mv(&d)).unwrap() else { panic!() };
        assert_eq!(edits.len(), 3);
        let new = serde_json::to_string(&d.0.join("Other").join("Sugar").to_string_lossy()).unwrap();
        for e in &edits {
            let t = String::from_utf8(e.after.clone().unwrap()).unwrap();
            assert!(t.contains(&new) && !t.contains("Games"), "{t}");
        }
        d.put("m/dlc.item", &item("SugarDlc", &sugar, true));
        assert!(b.step(&mv(&d)).is_err(), "an add-on is still loading");
        d.put("m/dlc.item", &item("Nested", &sugar.join("Nested"), false));
        assert!(b.step(&mv(&d)).is_err());
    }

    #[test]
    fn a_folder_that_is_not_the_games_is_never_moved() {
        let d = Dir::new("epic");
        let b = setup(&d);
        assert!(b.step(&mv(&d)).is_ok());
        let photo = d.put("Photos/2020/a.jpg", "mine");
        d.put("Other/.egstore/1.mancpn", "{\"AppName\":\"Else\"}");
        let home = hex_platform::Platform::shared().paths().home_dir().unwrap();
        for dir in [photo.parent().unwrap().to_path_buf(), d.0.join("Games"), d.0.join("Other"), home, d.0.ancestors().last().unwrap().into()] {
            d.put("m/a.item", &item("Sugar", &dir, false));
            d.put("LauncherInstalled.dat", &dat(&[("Sugar", &dir)]));
            assert_eq!(b.step(&mv(&d)), Err(DownloadIssue::UnknownFormat), "{}", dir.display());
        }
    }

    #[test]
    fn a_journal_is_believed_only_about_this_game() {
        let d = Dir::new("epic");
        let b = setup(&d);
        let BackendStep::Relocate { folders, edits } = b.step(&mv(&d)).unwrap() else { panic!() };
        let files: Vec<&Path> = edits.iter().map(|e| e.path.as_path()).collect();
        assert!(b.may_recover("Sugar", &files, &folders));
        // the old folder is already half deleted
        std::fs::rename(&folders[0].0, &folders[0].1).unwrap();
        assert!(b.may_recover("Sugar", &files, &folders));
        assert!(!b.may_recover("Half", &files, &folders));
        assert!(!b.may_recover("Sugar", &[&d.0.join("m/a.txt")], &folders));
        d.put("Photos/a.jpg", "mine");
        assert!(!b.may_recover("Sugar", &files, &[(d.0.join("Photos"), folders[0].1.clone())]));
    }

    #[test]
    fn unfamiliar_epic_files_are_refused() {
        let d = Dir::new("epic");
        let b = setup(&d);
        let good = std::fs::read_to_string(d.0.join("m/a.item")).unwrap();
        for bad in [good.replace("\"FormatVersion\": 0", "\"FormatVersion\": 1"), good.replace("false", "true"), good.replace("/.egstore", "x"), "[]".into()] {
            d.put("m/a.item", &bad);
            assert_eq!(b.step(&mv(&d)), Err(DownloadIssue::UnknownFormat), "{bad}");
        }
        d.put("m/a.item", &good);
        assert!(b.step(&mv(&d)).is_ok());
        d.put("LauncherInstalled.dat", "{\"Installs\":{}}");
        assert!(b.step(&mv(&d)).is_err());
        d.put("LauncherInstalled.dat", "{\"InstallationList\":[]}");
        d.put("u/installations.jsonl", "{\"version\":1}\n{\"installationId\":\"1\",\"artifactId\":\"Sugar\",\"complete\":true}\n");
        assert!(b.step(&mv(&d)).is_err(), "the per-user launcher owns it now");
    }
}
