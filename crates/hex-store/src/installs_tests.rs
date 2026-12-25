use crate::{Paths, Store};
use hex_core::{LauncherInfo, ScannedGame, Source};
use hex_sources::ScanReport;
use std::path::{Path, PathBuf};

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("hex-test-installs-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn game(id: &str, dir: Option<&Path>) -> ScannedGame {
    let mut g = ScannedGame::new(Source::Steam, id, format!("Game {id}"), dir.is_some());
    g.install_dir = dir.map(Path::to_path_buf);
    g
}

fn scan(st: &mut Store, games: Vec<ScannedGame>) {
    let source = games.first().map_or(Source::Steam, |g| g.source);
    st.apply_scan(vec![ScanReport { source, info: LauncherInfo { installed: true, exe: None }, result: Ok(games) }]).unwrap();
}

#[test]
fn a_game_that_was_owned_all_along_gets_the_time_of_its_install() {
    let d = tmp("owned");
    let (a, b) = (d.join("a"), d.join("b"));
    std::fs::create_dir_all(&a).unwrap();
    std::fs::create_dir_all(&b).unwrap();
    let at = |st: &Store, id: &str| st.games().iter().find(|g| g.id == id).unwrap().installed_at;
    let mut st = Store::open(Paths::new(&d)).unwrap();
    scan(&mut st, vec![game("1", Some(&a)), game("2", None)]);
    assert_eq!((at(&st, "steam:1"), at(&st, "steam:2")), (None, None), "the first scan finds what was there");

    scan(&mut st, vec![game("1", Some(&a)), game("2", Some(&b))]);
    let when = at(&st, "steam:2");
    assert!(when.is_some(), "installed now");
    assert_eq!((at(&st, "steam:1"), st.game("steam:2").unwrap().added_at), (None, None), "and still nothing new to the library");

    // an update: for a while Steam calls it not installed
    scan(&mut st, vec![game("1", None), game("2", None)]);
    assert_eq!(at(&st, "steam:2"), None);
    scan(&mut st, vec![game("1", Some(&a)), game("2", Some(&b))]);
    assert_eq!((at(&st, "steam:1"), at(&st, "steam:2")), (None, when), "an update is no install");

    // removed and installed again
    drop(st);
    let mut st = Store::open(Paths::new(&d)).unwrap();
    assert_eq!(at(&st, "steam:2"), when, "kept over a restart");
    std::fs::remove_dir_all(&a).unwrap();
    scan(&mut st, vec![game("1", None), game("2", Some(&b))]);
    std::fs::create_dir_all(&a).unwrap();
    scan(&mut st, vec![game("1", Some(&a)), game("2", Some(&b))]);
    assert!(at(&st, "steam:1").is_some());

    // a launcher Hex did not know: its games were there before
    let mut e = ScannedGame::new(Source::Epic, "e", "E", true);
    e.install_dir = Some(d.join("a"));
    scan(&mut st, vec![e]);
    assert_eq!(at(&st, "epic:e"), None);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_library_of_an_older_build_has_no_new_installs() {
    let d = tmp("older");
    let a = d.join("a");
    std::fs::create_dir_all(&a).unwrap();
    let mut st = Store::open(Paths::new(&d)).unwrap();
    scan(&mut st, vec![game("1", Some(&a)), game("2", None)]);
    drop(st);
    let file = d.join("library.json");
    let mut lib: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert!(lib.as_object_mut().unwrap().remove("installs").is_some());
    std::fs::write(&file, lib.to_string()).unwrap();
    let mut st = Store::open(Paths::new(&d)).unwrap();
    scan(&mut st, vec![game("1", Some(&a)), game("2", None)]);
    assert!(st.games().iter().all(|g| g.installed_at.is_none()));
    let _ = std::fs::remove_dir_all(&d);
}
