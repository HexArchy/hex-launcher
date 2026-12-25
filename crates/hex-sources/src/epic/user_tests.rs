//! The per-user launcher: its log of installs and its catalogue. All data is invented.

use super::*;

const LOG: &str = include_str!("../../tests/fixtures/epic-installations.jsonl");

struct Pc(PathBuf);
impl Pc {
    fn new(name: &str) -> Pc {
        let p = std::env::temp_dir().join(format!("hex-epic-user-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(p.join("classic")).unwrap();
        Pc(p)
    }
    fn put(&self, rel: &str, text: &str) {
        let p = self.0.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    fn dir(&self, name: &str) -> String {
        self.0.join("games").join(name).to_string_lossy().into_owned()
    }
    fn scan(&self) -> Vec<ScannedGame> {
        EpicSource::with_roots(self.0.join("classic"), self.0.join("user")).scan().unwrap()
    }
    /// The log's lines, a header first, and what is installed after a scan.
    fn after(&self, lines: &[serde_json::Value]) -> Vec<String> {
        let text: String = lines.iter().map(|v| format!("{v}\n")).collect();
        self.put("user/installations.jsonl", &format!("{{\"version\":1}}\n{text}"));
        self.scan().into_iter().filter(|g| g.installed).map(|g| g.native_id).collect()
    }
}
impl Drop for Pc {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn apps(v: &[&UserInstall]) -> Vec<String> {
    v.iter().map(|i| i.app.clone()).collect()
}

#[test]
fn only_games_of_the_log_are_games() {
    let pc = Pc::new("log");
    for d in ["GameA", "FabC", "GameD", "GameE", "GameF-old", "GameF-new", "Torn"] {
        pc.put(&format!("games/{d}/g.exe"), "x");
    }
    let root = pc.0.join("games").to_string_lossy().replace('\\', "/");
    pc.put("user/installations.jsonl", &LOG.replace("@ROOT@", &root));
    let games = pc.scan();
    let mut got: Vec<(&str, Option<PathBuf>)> = games.iter().map(|g| (g.native_id.as_str(), g.install_dir.clone())).collect();
    got.sort();
    assert_eq!(got, [("GameA", Some(win_path(&pc.dir("GameA")))), ("GameF", Some(win_path(&pc.dir("GameF-new"))))]);
}

/// `LauncherInstalled.dat` lists every install of the PC, and has no word for an add-on.
#[test]
fn an_add_on_of_the_log_is_no_game_by_the_classic_list() {
    let pc = Pc::new("dat");
    for d in ["GameA", "FabC"] {
        pc.put(&format!("games/{d}/g.exe"), "x");
    }
    let root = pc.0.join("games").to_string_lossy().replace('\\', "/");
    pc.put("user/installations.jsonl", &LOG.replace("@ROOT@", &root));
    let row = |app: &str, dir: &str| serde_json::json!({"AppName": app, "InstallLocation": pc.dir(dir)});
    let list = [row("0123456789abcdef0123456789abcdef", "GameA"), row("FabC", "FabC"), row("GameA", "GameA")];
    pc.put("classic/LauncherInstalled.dat", &serde_json::json!({ "InstallationList": list }).to_string());
    let got: Vec<String> = pc.scan().into_iter().filter(|g| g.installed).map(|g| g.native_id).collect();
    assert_eq!(got, ["GameA"]);
}

#[test]
fn a_log_that_cannot_be_read_is_an_error() {
    let pc = Pc::new("locked");
    // a folder in its place: there, and no text
    std::fs::create_dir_all(pc.0.join("user/installations.jsonl")).unwrap();
    assert!(EpicSource::with_roots(pc.0.join("classic"), pc.0.join("user")).scan().is_err(), "an empty answer would empty the library");
}

#[test]
fn games_carry_names_and_never_ids() {
    let pc = Pc::new("names");
    let id = "0123456789abcdef0123456789abcdef";
    let title = || {
        let games = pc.scan();
        let g = games.iter().find(|g| g.native_id == id).cloned();
        if let Some(g) = &g {
            let g = Game::merge(g.clone(), &hex_core::UserState::default());
            let link = EpicSource::with_roots(pc.0.join("classic"), pc.0.join("user")).launch_cmd(&g).unwrap();
            assert_eq!(link, LaunchCmd::uri(format!("com.epicgames.launcher://apps/n%3Ai%3A{id}?action=launch&silent=true")));
        }
        g.map(|g| g.title)
    };
    let cat = |env: &str, items: serde_json::Value| pc.put(&format!("user/cache/{env}/catalog-cache.json"), &serde_json::json!({ "items": items }).to_string());
    pc.put("games/Moss Garden/g.exe", "x");
    let line = serde_json::json!({"installationId": "1", "artifactId": id, "namespace": "n", "itemId": "i", "dir": pc.dir("Moss Garden")});
    pc.after(&[line]);
    assert_eq!(title().as_deref(), Some("Moss Garden"), "no name anywhere: the folder's");
    pc.put(
        "classic/Manifests/a.item",
        &serde_json::json!({"AppName": id, "DisplayName": "Moss Garden: Classic", "InstallLocation": pc.dir("none")}).to_string(),
    );
    assert_eq!(title().as_deref(), Some("Moss Garden: Classic"));
    pc.put("user/import-scan/v1-items/a.item", &serde_json::json!({"AppName": id, "DisplayName": "Moss Garden: Copy"}).to_string());
    assert_eq!(title().as_deref(), Some("Moss Garden: Copy"));
    cat("stage", serde_json::json!({"i": {"item": {"title": "Test build"}}}));
    cat("prod", serde_json::json!({"i": {"item": {"title": " Moss Garden II ", "mainGameItem": null}}, "x": {"item": {"title": 5}}, "y": {}}));
    cat("zeta", serde_json::json!({"i": {"item": {"title": "Another test build"}}}));
    assert_eq!(title().as_deref(), Some("Moss Garden II"));
    cat("prod", serde_json::json!({"i": {"item": {"title": "two\nlines"}}}));
    assert_eq!(title().as_deref(), Some("Another test build"), "no name to be shown: the next best");
    std::fs::remove_file(pc.0.join("classic/Manifests/a.item")).unwrap();
    for main in
        [serde_json::json!({"item": {"title": "Extra", "mainGameItem": {"id": "m"}}}), serde_json::json!({"item": {"title": "Extra"}, "mainGameItem": "m"})]
    {
        cat("prod", serde_json::json!({ "i": main }));
        assert_eq!(title(), None, "an add-on");
    }
}

#[test]
fn a_catalogue_that_cannot_be_used_costs_only_the_names() {
    let pc = Pc::new("catalogue");
    let dir = pc.0.join("user");
    let file = "user/cache/prod/catalog-cache.json";
    let problems = || report::problems_of(|| assert!(user_catalog(&dir).is_empty()));
    assert!(problems().is_empty(), "none is there");
    for bad in ["", "[]", "{\"items\":[1]}", "{\"other\":{}}", "{\"items\":{\"i\":"] {
        pc.put(file, bad);
        assert_eq!(problems(), ["catalog-cache.json: unknown format"], "{bad}");
    }
    assert_eq!(problems(), ["catalog-cache.json: unknown format"], "said every time, not only when the file is read");
    // only its length is looked at
    std::fs::File::options().write(true).open(pc.0.join(file)).unwrap().set_len(CATALOG_MAX + 1).unwrap();
    assert_eq!(problems(), ["catalog-cache.json: too large"]);
    let bom = "\u{feff}{\"items\":{\"i\":{\"item\":{\"title\":\"Moss\"}}}}";
    let want = CatItem { title: Some("Moss".into()), addon: false };
    assert_eq!(parse_user_catalog(bom.as_bytes()), Some(BTreeMap::from([("i".to_string(), want)])));
}

#[test]
fn reading_the_log() {
    let log = read_log(LOG);
    assert_eq!((log.header_version, log.installs.len()), (Some(1), 5));
    assert_eq!(read_log(&format!("\u{feff}{LOG}")).header_version, Some(1));
    // wrong types are the same as nothing, and a missing `complete` is a yes
    let odd = r#"{"installationId":"1","artifactId":"A","dir":"D:/A","complete":"no","deleted":"yes","isFab":1,"parentInstallationId":7,"pendingVersion":[]}"#;
    let log = read_log(odd);
    assert_eq!((log.header_version, apps(&log.installed())), (None, vec!["A".to_string()]));
    assert!(log.installs[0].pending.is_none());
    // two records of one game written in the same second: the later line
    let two = |a: &str, b: &str| {
        let l = |id: &str, dir: &str, at: &str| format!(r#"{{"installationId":"{id}","artifactId":"A","dir":"{dir}","writtenAt":"{at}"}}"#);
        read_log(&[l("1", "D:/one", a), l("2", "D:/two", b)].join("\n")).installed()[0].dir.clone()
    };
    assert_eq!(two("2030-01-01", "2030-01-01"), "D:/two");
    assert_eq!(two("2030-01-02", "2030-01-01"), "D:/one");
}

#[test]
fn a_game_that_is_being_updated_stays_installed() {
    let pc = Pc::new("update");
    pc.put("games/G/bin/g.exe", "x");
    pc.put("games/Other/bin/g.exe", "x");
    let line = |complete: bool, dir: &str| serde_json::json!({"installationId": "1", "artifactId": "G", "namespace": "n", "itemId": "i", "complete": complete, "dir": dir, "launchExecutable": "bin/g.exe"});
    let (g, none) = (pc.dir("G"), Vec::<String>::new());
    let (done, busy) = (line(true, &g), line(false, &g));
    if cfg!(windows) {
        let other_way = line(false, &format!("{}/", g.replace('\\', "/").to_uppercase()));
        assert_eq!(pc.after(&[done.clone(), other_way]), ["G"], "the same folder, written another way");
    }
    assert_eq!(pc.after(&[done.clone(), busy.clone()]), ["G"]);
    let path = catalog_path("G", None, Some(&pc.0.join("user")));
    assert_eq!(path.as_deref(), Some("n:i:G"), "its link stays the same");
    assert_eq!(pc.after(&[done.clone(), busy.clone(), done.clone()]), ["G"]);
    assert_eq!(pc.after(std::slice::from_ref(&busy)), none, "a first install");
    assert_eq!(pc.after(&[done.clone(), line(false, &pc.dir("Other"))]), none, "a new install in another folder");
    let gone = serde_json::json!({"installationId": "1", "deleted": true});
    assert_eq!(pc.after(&[done.clone(), busy.clone(), gone.clone()]), none);
    assert_eq!(pc.after(&[done.clone(), gone, busy.clone()]), none, "installed anew after a removal");
    for exe in ["bin/none.exe", "../Other/bin/g.exe"] {
        let mut other = busy.clone();
        other["launchExecutable"] = exe.into();
        assert_eq!(pc.after(&[done.clone(), other]), none, "{exe}");
    }
}
