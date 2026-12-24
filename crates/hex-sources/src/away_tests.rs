//! Every store with one game on a drive that is not connected and one that was removed from a drive that is.

use crate::util::kept;
use crate::*;
use hex_platform::reg::Uninstall;
use std::path::{Path, PathBuf};

/// A folder with two places: `far` on a drive this PC does not have, `near` in the folder of the test.
struct Pc {
    near: PathBuf,
    far: PathBuf,
}

impl Pc {
    fn new(name: &str) -> Option<Pc> {
        let near = std::env::temp_dir().join(format!("hex-far-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&near);
        std::fs::create_dir_all(&near).unwrap();
        Some(Pc { near, far: hex_platform::drives::unused_root()? })
    }
    fn put(&self, rel: &str, text: &str) {
        let p = self.near.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    fn far(&self, rel: &str) -> String {
        self.far.join(rel).to_string_lossy().into_owned()
    }
    fn near(&self, rel: &str) -> String {
        self.near.join(rel).to_string_lossy().into_owned()
    }
}

impl Drop for Pc {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.near);
    }
}

/// `(id, away)` of the installed games after a scan.
fn seen(games: Vec<ScannedGame>) -> Vec<(String, bool)> {
    marked(games, 1).into_iter().filter(|g| g.installed).map(|g| (g.native_id, g.away.is_some())).collect()
}

fn far(id: &str) -> Vec<(String, bool)> {
    vec![(id.to_string(), true)]
}

fn un(key: &str, cmd: &str, publisher: &str, dir: String) -> Uninstall {
    Uninstall {
        key: key.into(),
        name: "Game".into(),
        publisher: Some(publisher.into()),
        uninstall: Some(cmd.into()),
        location: Some(dir),
        ..Default::default()
    }
}

#[test]
fn steam_goes_by_its_own_list() {
    let Some(pc) = Pc::new("steam") else { return };
    let esc = |p: String| p.replace('\\', "\\\\");
    let list = |apps: &str| {
        format!(
            "\"libraryfolders\" {{ \"0\" {{ \"path\" \"{}\" \"apps\" {{ \"30\" \"1\" }} }} \"1\" {{ \"path\" \"{}\" {apps} }} }}",
            esc(pc.near("steam")),
            esc(pc.far("SteamLibrary"))
        )
    };
    pc.put("steam/steamapps/libraryfolders.vdf", &list("\"apps\" { \"10\" \"500\" \"30\" \"9\" \"228980\" \"3\" }"));
    pc.put("steam/steamapps/appmanifest_30.acf", "\"AppState\" { \"appid\" \"30\" \"name\" \"Moved\" \"StateFlags\" \"4\" \"installdir\" \"Moved\" }");
    pc.put("steam/steamapps/common/Moved/a.exe", "x");
    let root = pc.near.join("steam");
    let mut d = steam::load(&root);
    d.meta.insert(10, vdf::AppMeta { name: Some("Counter-Strike".into()), kind: Some("Game".into()) });
    let games = marked(steam::build_games(&d), 1);
    let ten = games.iter().find(|g| g.native_id == "10").unwrap();
    assert!(ten.installed && ten.away.is_some() && ten.size_bytes == Some(500) && ten.title == "Counter-Strike", "{ten:?}");
    assert!(games.iter().any(|g| g.native_id == "30" && g.away.is_none()), "the copy that is here counts");
    assert!(games.iter().any(|g| g.native_id == "228980" && g.title.is_empty()), "no game: only a sign that the list is complete");
    pc.put("steam/steamapps/libraryfolders.vdf", &list(""));
    assert_eq!(seen(steam::build_games(&steam::load(&root))), [("30".to_string(), false)], "no list: the library knows");
}

#[test]
fn epic_goes_by_the_manifest_and_the_list_of_installs() {
    let Some(pc) = Pc::new("epic") else { return };
    let item = |app: &str, dir: String| {
        let v = serde_json::json!({"AppName": app, "DisplayName": app, "InstallLocation": dir, "AppCategories": ["games"]});
        pc.put(&format!("Data/Manifests/{app}.item"), &v.to_string());
    };
    item("far", pc.far("Epic/far"));
    item("removed", pc.near("removed"));
    item("moved", pc.far("Epic/moved"));
    pc.put("moved/a.exe", "x");
    let dat = serde_json::json!({"InstallationList": [
        {"InstallLocation": pc.near("moved"), "AppName": "moved"}, {"InstallLocation": pc.far("Epic/listed"), "AppName": "listed"}]});
    pc.put("Data/LauncherInstalled.dat", &dat.to_string());
    let s = EpicSource::with_roots(pc.near.join("Data"), pc.near.join("none"));
    assert_eq!(seen(s.scan().unwrap()), [("far".to_string(), true), ("listed".into(), true), ("moved".into(), false)]);
}

#[test]
fn stores_whose_games_are_in_the_registry() {
    let Some(pc) = Pc::new("reg") else { return };
    let two = |cmd: &dyn Fn(&str) -> String, publisher: &str, key: &dyn Fn(&str) -> String| {
        [("1", pc.far("One")), ("2", pc.near("gone"))].map(|(id, dir)| un(&key(id), &cmd(id), publisher, dir))
    };
    let plain = |id: &str| id.to_string();
    let list = two(&|_| String::new(), "Ubisoft", &|id| format!("Uplay Install {id}"));
    assert_eq!(seen(ubisoft::collect(Vec::new(), &list, |p| kept(p))), far("1"));
    let list = two(&|id| format!(r"C:\R\Launcher.exe -uninstall={id}"), "Rockstar Games", &plain);
    assert_eq!(seen(rockstar::games(&list, kept)), far("1"));
    let list = two(&|id| format!("Blizzard Uninstaller.exe --uid={}", if id == "1" { "wow" } else { "s2" }), "Blizzard Entertainment", &plain);
    assert_eq!(seen(battlenet::games_from_uninstall(&list, |p| kept(p))), far("wow"));
    let list = two(&|id| format!("vkplay://uninstall/0.{id}"), "VK", &plain);
    assert_eq!(seen(more::vkplay::games(&list, kept)), far("0.1"));
    let legacy = |id: &str, dir: String| more::legacy::Entry { uuid: id.into(), name: "Luxor".into(), dir, exe: "Luxor.exe".into() };
    assert_eq!(seen(more::legacy::games(&[legacy("a-1", pc.far("Luxor")), legacy("a-2", pc.near("gone"))], kept)), far("a-1"));
    let entry = |id: &str, dir: String| gog::Entry {
        id: id.into(),
        name: "The Witcher 3".into(),
        path: Some(dir.into()),
        exe: None,
        launch_command: None,
        launch_param: None,
        working_dir: None,
        depends_on: None,
        uninstall: None,
    };
    let games = [entry("1", pc.far("W3")), entry("2", pc.near("gone"))];
    assert_eq!(seen(games.iter().filter_map(|e| gog::entry_to_game(e, |p| kept(p))).collect()), far("1"));
}

#[test]
fn riot_goes_by_its_metadata() {
    let Some(pc) = Pc::new("riot") else { return };
    for (id, dir) in [("valorant", pc.far("Riot Games/VALORANT/live")), ("bacon", pc.near("gone"))] {
        pc.put(&format!("Metadata/{id}.live/{id}.live.product_settings.yaml"), &format!("product_install_full_path: \"{}\"\n", dir.replace('\\', "/")));
    }
    assert_eq!(seen(riot::scan_metadata(&pc.near.join("Metadata"))), far("valorant.live"));
}

#[test]
fn ea_knows_a_game_by_its_uninstall_entry_only_when_the_folder_is_away() {
    let Some(pc) = Pc::new("ea") else { return };
    let list = [
        un("a", r"C:\EAInstaller\Cleanup.exe uninstall_game", "Electronic Arts", pc.far("EA/One")),
        un("b", r"C:\EAInstaller\Cleanup.exe uninstall_game", "Electronic Arts", pc.near("gone")),
        un("c", r"C:\Program Files\Steam\steam.exe", "Electronic Arts", pc.far("lib/steamapps/common/Two")),
    ];
    let got = ea::accept_candidates(ea::uninstall_candidates(&list));
    assert_eq!(got.iter().map(|c| c.dir.clone()).collect::<Vec<_>>(), [pc.far.join("EA").join("One")]);
    // the download folder is on the missing drive: it stands for whatever was in it
    pc.put("pd/LocalAppData/Electronic Arts/EA Desktop/user_1.ini", &format!("user.downloadinplacedir={}\n", pc.far("EA Games")));
    let games = marked(EaSource::with_program_data(pc.near.join("pd")).scan().unwrap(), 1);
    assert!(games.iter().any(|g| g.native_id.is_empty() && g.away.is_some() && g.install_dir.as_deref() == Some(Path::new(&pc.far("EA Games")))), "{games:?}");
}
