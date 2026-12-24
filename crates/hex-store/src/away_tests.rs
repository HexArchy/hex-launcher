use super::*;
use crate::{Paths, Store};
use hex_core::LauncherInfo;
use hex_sources::ScanReport;

const NOW: i64 = 1_800_000_000;
const DAY: i64 = 86_400;

fn game(s: Source, id: &str, dir: &Path) -> ScannedGame {
    let mut g = ScannedGame::new(s, id, format!("Game {id}"), true);
    g.install_dir = Some(dir.to_path_buf());
    g
}

fn gone(mut g: ScannedGame) -> ScannedGame {
    g.away = Some(NOW);
    g
}

/// `(id, installed, away since)` of what is left.
fn after(source: Source, old: &[ScannedGame], new: Vec<ScannedGame>, no_client: bool, now: i64) -> Vec<(String, bool, Option<i64>)> {
    let old: Vec<&ScannedGame> = old.iter().collect();
    let on_e = |p: &Path| p.starts_with("/mnt/e") || p.starts_with("E:/");
    settle(source, &old, new, no_client, &on_e, now).into_iter().map(|g| (g.native_id, g.installed, g.away)).collect()
}

fn e(tail: &str) -> PathBuf {
    PathBuf::from(if cfg!(windows) { "E:/" } else { "/mnt/e/" }).join(tail)
}

fn row(id: &str, installed: bool, away: Option<i64>) -> (String, bool, Option<i64>) {
    (id.into(), installed, away)
}

#[test]
fn what_the_record_no_longer_names_was_removed() {
    let old = [game(Source::Epic, "a", &e("a")), game(Source::Epic, "b", &e("b"))];
    assert_eq!(after(Source::Epic, &old, vec![gone(game(Source::Epic, "a", &e("a")))], false, NOW), [row("a", true, Some(NOW))]);
}

#[test]
fn a_store_that_is_on_the_missing_drive_itself_says_nothing() {
    let old = [game(Source::Rockstar, "gta5", &e("gta5")), game(Source::Rockstar, "rdr2", Path::new("/here/rdr2"))];
    assert_eq!(after(Source::Rockstar, &old, vec![], true, NOW), [row("gta5", true, Some(NOW))], "the one on a drive that is here is gone");
    assert_eq!(after(Source::Rockstar, &old, vec![], false, NOW), []);
}

#[test]
fn a_drive_counts_as_gone_after_half_a_year() {
    let mut o = game(Source::Gog, "1", &e("1"));
    o.away = Some(NOW - 179 * DAY);
    let report = || vec![gone(game(Source::Gog, "1", &e("1")))];
    assert_eq!(after(Source::Gog, &[o.clone()], report(), false, NOW), [row("1", true, Some(NOW - 179 * DAY))], "counted from the first day");
    o.away = Some(NOW - 181 * DAY);
    assert_eq!(after(Source::Gog, &[o.clone()], report(), false, NOW), [row("1", false, Some(NOW - 181 * DAY))]);
    o.installed = false;
    assert_eq!(after(Source::Gog, &[o.clone()], report(), false, NOW), [row("1", false, Some(NOW - 181 * DAY))], "and does not start again");
    assert_eq!(after(Source::Gog, &[o.clone()], vec![game(Source::Gog, "1", &e("1"))], false, NOW), [row("1", true, None)], "back after all");
    o.away = Some(NOW + 999 * DAY);
    assert_eq!(after(Source::Gog, &[o], report(), false, NOW), [row("1", true, Some(NOW))], "the clock was wrong then");
}

#[test]
fn steam_libraries() {
    let lib = e("SteamLibrary/steamapps/common");
    let old = [game(Source::Steam, "10", &lib.join("Ten")), game(Source::Steam, "20", &lib.join("Twenty"))];
    let mut listed = gone(game(Source::Steam, "10", &lib));
    listed.title.clear();
    let old_refs: Vec<&ScannedGame> = old.iter().collect();
    let got = settle(Source::Steam, &old_refs, vec![listed.clone()], false, &|_| true, NOW);
    assert_eq!(got.len(), 1, "20 was removed from Steam's list");
    assert_eq!((got[0].title.as_str(), got[0].install_dir.clone()), ("Game 10", Some(lib.join("Ten"))), "what only the library knows");
    // Steam dropped the library from its list, or emptied it
    let played = ScannedGame { installed: false, install_dir: None, playtime_secs: 60, ..game(Source::Steam, "20", &lib) };
    let got = settle(Source::Steam, &old_refs, vec![played], false, &|_| true, NOW);
    assert_eq!(got.iter().map(|g| (g.installed, g.playtime_secs)).collect::<Vec<_>>(), [(true, 0), (true, 60)]);
    // the drive has another letter now and Steam knows it there
    let there = game(Source::Steam, "10", Path::new("/f/steamapps/common/Ten"));
    assert_eq!(after(Source::Steam, &old, vec![there, listed], false, NOW), [row("10", true, None)]);
    let unknown = ScannedGame { title: String::new(), ..gone(game(Source::Steam, "228980", &lib)) };
    assert_eq!(after(Source::Steam, &[], vec![unknown], false, NOW), [], "nobody knows its name");
}

#[test]
fn a_folder_nobody_can_look_into_keeps_what_was_known_there() {
    let old = [game(Source::Ea, "offer-1", &e("EA/One")), game(Source::Ea, "two", &e("EA/Two")), game(Source::Ea, "x", &e("EA2/X"))];
    let whole = gone(hex_sources::util::unseen(Source::Ea, &e("EA")));
    assert_eq!(after(Source::Ea, &old, vec![whole], false, NOW), [row("offer-1", true, Some(NOW)), row("two", true, Some(NOW))]);
    // without the files in the folder the id is another one: the game is known by its place
    let renamed = gone(ScannedGame { title: "One (EA)".into(), ..game(Source::Ea, "one-ea", &e("EA/One")) });
    let old: Vec<&ScannedGame> = old.iter().collect();
    let got = settle(Source::Ea, &old, vec![renamed], false, &|_| true, NOW);
    assert_eq!(got.iter().map(|g| (g.native_id.as_str(), g.title.as_str())).collect::<Vec<_>>(), [("offer-1", "Game offer-1")]);
}

fn open(name: &str) -> (PathBuf, Store) {
    let d = std::env::temp_dir().join(format!("hex-away-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let st = Store::open(Paths::new(&d)).unwrap();
    (d, st)
}

fn scan(source: Source, result: Result<Vec<ScannedGame>, hex_core::SourceError>) -> Vec<ScanReport> {
    vec![ScanReport { source, info: LauncherInfo { installed: true, exe: None }, result }]
}

#[test]
fn a_game_keeps_its_place_and_comes_back() {
    let Some(root) = hex_platform::drives::unused_root() else { return };
    let (d, mut st) = open("place");
    let here = || ScannedGame { playtime_secs: 3600, size_bytes: Some(5), ..game(Source::Gog, "1", &root.join("One")) };
    let id = "gog:1";
    st.apply_scan(scan(Source::Gog, Ok(vec![here()]))).unwrap();
    st.set_favorite(id, true).unwrap();
    st.create_collection("Best").unwrap();
    st.set_in_collection(id, "Best", true).unwrap();
    let added = st.game(id).unwrap().added_at;
    st.apply_scan(scan(Source::Gog, Ok(vec![ScannedGame { away: Some(crate::store::now_unix()), playtime_secs: 0, ..here() }]))).unwrap();
    let g = st.game(id).unwrap();
    assert!(g.installed && g.away && g.owned && g.favorite && g.playtime_secs == 3600 && g.collections == ["Best"] && g.added_at == added, "{g:?}");
    assert!(st.listable_installed().is_empty(), "another computer cannot stream it now");
    assert_eq!(st.away_roots(), std::slice::from_ref(&root));
    drop(st);
    // Hex was closed meanwhile
    let mut st = Store::open(Paths::new(&d)).unwrap();
    assert!(st.game(id).unwrap().away);
    st.apply_scan(scan(Source::Gog, Ok(vec![here()]))).unwrap();
    let g = st.game(id).unwrap();
    assert!(g.installed && !g.away && g.favorite && st.away_roots().is_empty());
    // removed in the store while the drive was away
    st.apply_scan(scan(Source::Gog, Ok(vec![]))).unwrap();
    assert!(st.game(id).is_none());
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn a_source_that_cannot_be_read_still_knows_which_drive_is_missing() {
    let Some(root) = hex_platform::drives::unused_root() else { return };
    let (d, mut st) = open("err");
    st.apply_scan(scan(Source::Hydra, Ok(vec![game(Source::Hydra, "a", &root.join("a")), game(Source::Hydra, "b", &d)]))).unwrap();
    st.apply_scan(scan(Source::Hydra, Err(hex_core::SourceError::NotInstalled))).unwrap();
    assert!(st.game("hydra:a").is_some_and(|g| g.installed && g.away) && st.game("hydra:b").is_some_and(|g| g.installed && !g.away));
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn a_copy_that_can_be_played_goes_first() {
    let Some(root) = hex_platform::drives::unused_root() else { return };
    let (d, mut st) = open("copies");
    let copy = |s, id: &str, dir: &Path, away| ScannedGame { title: "Hades".into(), away, ..game(s, id, dir) };
    let away = Some(crate::store::now_unix());
    let steam = || copy(Source::Steam, "1", &root.join("steamapps/common/Hades"), away);
    st.apply_scan(scan(Source::Steam, Ok(vec![steam()]))).unwrap();
    st.apply_scan(scan(Source::Gog, Ok(vec![copy(Source::Gog, "2", &d, None)]))).unwrap();
    st.set_preferred_copy("steam:1", true).unwrap();
    let front = |st: &Store| st.games().into_iter().map(|g| (g.id, g.away)).collect::<Vec<_>>();
    assert_eq!(front(&st), [("gog:2".to_string(), false)], "also before the one the user prefers");
    // one that is only owned does not hide the one on the missing drive
    st.apply_scan(scan(Source::Gog, Ok(vec![ScannedGame { installed: false, install_dir: None, ..copy(Source::Gog, "2", &d, None) }]))).unwrap();
    assert_eq!(front(&st), [("steam:1".to_string(), true)]);
    // the publisher's client lists the same folder
    st.apply_scan(scan(Source::Ea, Ok(vec![copy(Source::Ea, "3", &root.join("steamapps/common/Hades"), away)]))).unwrap();
    assert!(st.game("ea:3").is_none());
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn an_own_game_on_a_missing_drive_stays_installed() {
    let Some(root) = hex_platform::drives::unused_root() else { return };
    let (d, mut st) = open("custom");
    let at = |p: PathBuf| crate::custom::Resolved {
        def: crate::custom::CustomDef { kind: "exe".into(), target: p.to_string_lossy().into_owned(), ..Default::default() },
        name_hint: String::new(),
    };
    let away = st.add_custom(&at(root.join("Game.exe")), "Away").unwrap().0;
    let deleted = st.add_custom(&at(d.join("Game.exe")), "Deleted").unwrap().0;
    assert!(st.game(&away).is_some_and(|g| g.installed && g.away));
    assert!(st.game(&deleted).is_some_and(|g| !g.installed && !g.away));
    std::fs::remove_dir_all(d).unwrap();
}
