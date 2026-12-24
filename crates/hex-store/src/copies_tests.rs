use super::*;
use crate::Paths;
use hex_core::{LauncherInfo, ScannedGame, Session};
use hex_sources::ScanReport;
use std::path::PathBuf;

struct Lib {
    st: Store,
    dir: PathBuf,
}

impl Drop for Lib {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn game(src: Source, id: &str, title: &str, installed: bool) -> ScannedGame {
    ScannedGame::new(src, id, title, installed)
}

fn scan(st: &mut Store, src: Source, games: Vec<ScannedGame>) {
    st.apply_scan(vec![ScanReport { source: src, info: LauncherInfo { installed: true, exe: None }, result: Ok(games) }]).unwrap();
}

/// Steam and Epic "Doom", GOG "Doom: Definitive Cut", Steam "Quake".
fn lib(name: &str) -> Lib {
    let dir = std::env::temp_dir().join(format!("hex-test-copies-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut st = Store::open(Paths::new(&dir)).unwrap();
    scan(&mut st, Source::Steam, vec![game(Source::Steam, "1", "Doom", true), game(Source::Steam, "2", "Quake", true)]);
    scan(&mut st, Source::Epic, vec![game(Source::Epic, "d", "DOOM", true)]);
    scan(&mut st, Source::Gog, vec![game(Source::Gog, "x", "Doom: Definitive Cut", true)]);
    Lib { st, dir }
}

fn reopen(l: &mut Lib) {
    l.st.flush().unwrap();
    l.st = Store::open(Paths::new(&l.dir)).unwrap();
}

/// Tiles as "front+others", sorted.
fn tiles(st: &Store) -> Vec<String> {
    st.games().iter().map(|g| if g.copies.is_empty() { g.id.clone() } else { g.copies.iter().map(|c| c.id.as_str()).collect::<Vec<_>>().join("+") }).collect()
}

fn users(st: &Store) -> String {
    serde_json::to_string(&st.lib.user).unwrap()
}

fn playtime(st: &Store) -> u64 {
    st.games().iter().map(|g| g.playtime_secs).sum()
}

#[test]
fn the_chosen_copy_starts_and_the_choice_outlives_an_uninstall_a_sign_out_and_a_restart() {
    let mut l = lib("pref");
    assert_eq!(tiles(&l.st), ["gog:x", "steam:1+epic:d", "steam:2"]);
    l.st.set_preferred_copy("epic:d", true).unwrap();
    assert_eq!(l.st.tile("steam:1").unwrap().id, "epic:d", "the old tile id still finds the tile");
    reopen(&mut l);
    assert_eq!(tiles(&l.st), ["epic:d+steam:1", "gog:x", "steam:2"]);
    // uninstalled: the installed copy starts, the choice waits
    scan(&mut l.st, Source::Epic, vec![game(Source::Epic, "d", "DOOM", false)]);
    let i = l.st.copy_infos("steam:1");
    assert_eq!((i[0].id.as_str(), i[0].front, i[0].preferred, i[1].front, i[1].preferred), ("steam:1", true, false, false, true));
    // gone from the scan altogether, then back
    scan(&mut l.st, Source::Epic, vec![]);
    assert_eq!(tiles(&l.st), ["gog:x", "steam:1", "steam:2"]);
    reopen(&mut l);
    scan(&mut l.st, Source::Epic, vec![game(Source::Epic, "d", "DOOM", true)]);
    assert_eq!(l.st.tile("steam:1").unwrap().id, "epic:d");
    // nothing installed: Install takes the chosen store
    scan(&mut l.st, Source::Epic, vec![game(Source::Epic, "d", "DOOM", false)]);
    scan(&mut l.st, Source::Steam, vec![game(Source::Steam, "1", "Doom", false)]);
    assert_eq!(l.st.tile("steam:1").unwrap().id, "epic:d");
    l.st.set_preferred_copy("steam:1", true).unwrap();
    assert_eq!(l.st.tile("epic:d").unwrap().id, "steam:1", "the newest choice wins");
    l.st.set_preferred_copy("epic:d", true).unwrap();
    l.st.set_preferred_copy("epic:d", false).unwrap();
    assert_eq!(l.st.tile("epic:d").unwrap().id, "steam:1");
    assert!(l.st.copy_infos("steam:1").iter().all(|c| !c.preferred));
    assert!(l.st.set_preferred_copy("addon:x:1", true).is_err());
}

#[test]
fn status_and_collections_do_not_depend_on_which_copy_starts() {
    let mut l = lib("front-state");
    scan(&mut l.st, Source::Epic, vec![]);
    l.st.create_collection("Shooters").unwrap();
    l.st.set_status("steam:1", Some("playing")).unwrap();
    l.st.set_in_collection("steam:1", "Shooters", true).unwrap();
    // bought on Epic later: that copy carries none of it
    scan(&mut l.st, Source::Epic, vec![game(Source::Epic, "d", "DOOM", true)]);
    l.st.set_preferred_copy("epic:d", true).unwrap();
    let t = l.st.tile("epic:d").unwrap();
    assert_eq!((t.id.as_str(), t.status.as_deref(), t.collections.as_slice()), ("epic:d", Some("playing"), &["Shooters".to_string()][..]));
    l.st.set_status("epic:d", None).unwrap();
    l.st.set_in_collection("epic:d", "Shooters", false).unwrap();
    let t = l.st.tile("epic:d").unwrap();
    assert!(t.status.is_none() && t.collections.is_empty());
}

#[test]
fn rating_and_note_belong_to_the_tile_and_survive_a_split() {
    let mut l = lib("rating");
    scan(&mut l.st, Source::Epic, vec![]);
    l.st.set_rating("steam:1", Some(4)).unwrap();
    l.st.set_note("steam:1", " stopped at the bridge\r\nask Ann\u{7} \n").unwrap();
    assert!(l.st.set_rating("steam:1", Some(6)).is_err() && l.st.set_rating("steam:1", Some(0)).is_err());
    assert!(l.st.set_note("steam:1", &"x".repeat(hex_core::NOTE_MAX + 1)).is_err() && l.st.note("nope:1").is_err());
    // a copy bought later carries neither, whichever of them starts
    scan(&mut l.st, Source::Epic, vec![game(Source::Epic, "d", "DOOM", true)]);
    l.st.set_preferred_copy("epic:d", true).unwrap();
    let (rating, note) = (Some(4), Some("stopped at the bridge\nask Ann"));
    assert_eq!((l.st.tile("epic:d").unwrap().rating, l.st.note("epic:d").unwrap().as_deref()), (rating, note));
    l.st.separate_copy("epic:d").unwrap();
    reopen(&mut l);
    for id in ["steam:1", "epic:d"] {
        assert_eq!((l.st.tile(id).unwrap().rating, l.st.note(id).unwrap().as_deref()), (rating, note), "{id}");
    }
    l.st.join_games("steam:1", "epic:d").unwrap();
    l.st.set_rating("epic:d", None).unwrap();
    l.st.set_note("epic:d", "  ").unwrap();
    assert_eq!((l.st.tile("steam:1").unwrap().rating, l.st.note("steam:1").unwrap()), (None, None));
}

#[test]
fn marked_trophies_belong_to_the_tile_and_survive_a_split() {
    let mut l = lib("pins");
    scan(&mut l.st, Source::Epic, vec![]);
    let ids = |s: &str| s.split(' ').map(str::to_string).collect::<Vec<_>>();
    l.st.set_trophy_pins("steam:1", &ids("B A B")).unwrap();
    for bad in [ids("1 2 3 4 5 6"), vec![String::new()], vec!["x".repeat(301)], vec!["a\nb".into()]] {
        assert!(l.st.set_trophy_pins("steam:1", &bad).is_err(), "{bad:?}");
    }
    assert!(l.st.trophy_pins("nope:1").is_err());
    scan(&mut l.st, Source::Epic, vec![game(Source::Epic, "d", "DOOM", true)]);
    l.st.separate_copy("epic:d").unwrap();
    reopen(&mut l);
    for id in ["steam:1", "epic:d"] {
        assert_eq!(l.st.trophy_pins(id).unwrap(), ids("B A"), "{id}");
    }
    l.st.join_games("steam:1", "epic:d").unwrap();
    l.st.set_trophy_pins("epic:d", &[]).unwrap();
    assert!(l.st.trophy_pins("steam:1").unwrap().is_empty());
}

#[test]
fn hours_are_those_of_the_chosen_copys_store_and_never_two_clients_together() {
    use hex_core::PlayedFrom::{Hex, Playnite, Store as FromStore};
    let mut l = lib("hours");
    let timed = |src, id: &str, title: &str, secs| ScannedGame { playtime_secs: secs, ..game(src, id, title, true) };
    let shown = |st: &Store, id: &str| st.tile(id).map(|t| (t.playtime_secs, t.playtime_from)).unwrap();
    scan(&mut l.st, Source::Steam, vec![timed(Source::Steam, "1", "Doom", 1000)]);
    scan(&mut l.st, Source::Epic, vec![timed(Source::Epic, "d", "DOOM", 400)]);
    assert_eq!(shown(&l.st, "steam:1"), (1000, FromStore));
    // played through Hex: every store counts that time itself, so nothing is added
    l.st.record_session("steam:1", Session { start: 10, secs: 300 }).unwrap();
    l.st.record_session("epic:d", Session { start: 1000, secs: 50 }).unwrap();
    assert_eq!(shown(&l.st, "steam:1"), (1000, FromStore));
    l.st.set_preferred_copy("epic:d", true).unwrap();
    assert_eq!(shown(&l.st, "steam:1"), (400, FromStore), "at once, without a rescan");
    // the account knows more than the local files; both are Epic's count
    l.st.merge_owned(Source::Epic, vec![timed(Source::Epic, "d", "DOOM", 500)]).unwrap();
    assert_eq!(shown(&l.st, "epic:d"), (500, FromStore));
    // a store that lags behind or tells nothing: Hex's own sessions, whichever copy they started
    scan(&mut l.st, Source::Gog, vec![game(Source::Gog, "x", "Doom", true)]);
    l.st.set_preferred_copy("gog:x", true).unwrap();
    assert_eq!(shown(&l.st, "gog:x"), (350, Hex));
    scan(&mut l.st, Source::Gog, vec![timed(Source::Gog, "x", "Doom", 200)]);
    assert_eq!(shown(&l.st, "gog:x"), (350, Hex));
    // apart, each has its own; together again, nothing is doubled
    l.st.separate_copy("epic:d").unwrap();
    assert_eq!((shown(&l.st, "epic:d"), shown(&l.st, "steam:1")), ((500, FromStore), (300, Hex)));
    l.st.join_games("steam:1", "epic:d").unwrap();
    reopen(&mut l);
    assert_eq!(shown(&l.st, "epic:d"), (350, Hex));
    l.st.set_preferred_copy("steam:1", true).unwrap();
    assert_eq!((shown(&l.st, "gog:x"), l.st.all_sessions().len()), ((1000, FromStore), 2));
    // an imported number is named as such
    l.st.set_imported(vec![game(Source::Steam, "9", "Old", false)]);
    l.st.user_state_mut("steam:9").unwrap().playtime_secs = 70;
    assert_eq!(shown(&l.st, "steam:9"), (70, Playnite));
}

#[test]
fn a_split_keeps_everything_on_both_sides_and_joins_back() {
    let mut l = lib("split");
    scan(&mut l.st, Source::Epic, vec![]);
    l.st.create_collection("Shooters").unwrap();
    l.st.set_favorite("steam:1", true).unwrap();
    l.st.set_status("steam:1", Some("done")).unwrap();
    l.st.set_in_collection("steam:1", "Shooters", true).unwrap();
    scan(&mut l.st, Source::Epic, vec![game(Source::Epic, "d", "DOOM", true)]);
    l.st.record_session("steam:1", Session { start: 10, secs: 100 }).unwrap();
    l.st.record_session("epic:d", Session { start: 20, secs: 30 }).unwrap();
    let before = l.st.tile("steam:1").unwrap();
    assert_eq!((before.playtime_secs, playtime(&l.st)), (130, 130));

    l.st.separate_copy("epic:d").unwrap();
    reopen(&mut l);
    assert_eq!(tiles(&l.st), ["epic:d", "gog:x", "steam:1", "steam:2"]);
    for (id, secs) in [("steam:1", 100), ("epic:d", 30)] {
        let g = l.st.tile(id).unwrap();
        assert_eq!((g.favorite, g.status.as_deref(), g.collections.len(), g.playtime_secs), (true, Some("done"), 1, secs), "{id}");
    }
    assert_eq!((playtime(&l.st), l.st.all_sessions().len()), (130, 2));
    // the split holds through rescans, a renamed store title and the copy being away
    scan(&mut l.st, Source::Epic, vec![]);
    scan(&mut l.st, Source::Epic, vec![game(Source::Epic, "d", "Doom", true)]);
    assert_eq!(tiles(&l.st), ["epic:d", "gog:x", "steam:1", "steam:2"]);
    // each is changed alone
    l.st.set_hidden("epic:d", true).unwrap();
    assert!(!l.st.tile("steam:1").unwrap().hidden);
    l.st.set_hidden("epic:d", false).unwrap();

    l.st.join_games("steam:1", "epic:d").unwrap();
    assert_eq!(l.st.tile("epic:d").unwrap(), before);
    assert!(l.st.lib.copy_rules.is_empty(), "nothing is left of the split");
}

#[test]
fn a_join_undone_brings_back_the_old_library_to_the_letter() {
    let mut l = lib("join");
    l.st.create_collection("A").unwrap();
    l.st.create_collection("B").unwrap();
    l.st.set_status("steam:1", Some("playing")).unwrap();
    l.st.set_in_collection("steam:1", "A", true).unwrap();
    l.st.set_favorite("gog:x", true).unwrap();
    l.st.set_status("gog:x", Some("done")).unwrap();
    l.st.set_in_collection("gog:x", "B", true).unwrap();
    l.st.record_session("steam:1", Session { start: 10, secs: 100 }).unwrap();
    l.st.record_session("gog:x", Session { start: 20, secs: 7 }).unwrap();
    l.st.set_preferred_copy("epic:d", true).unwrap();
    let (games, user, rules) = (l.st.games(), users(&l.st), l.st.lib.copy_rules.clone());

    l.st.join_games("epic:d", "gog:x").unwrap();
    reopen(&mut l);
    assert_eq!(tiles(&l.st), ["epic:d+steam:1+gog:x", "steam:2"]);
    let t = l.st.tile("gog:x").unwrap();
    assert_eq!(
        (t.favorite, t.status.as_deref(), t.collections.as_slice(), t.playtime_secs),
        (true, Some("playing"), &["A".to_string(), "B".to_string()][..], 107)
    );
    assert_eq!((playtime(&l.st), l.st.all_sessions().len()), (107, 2));
    l.st.join_games("gog:x", "steam:1").unwrap(); // already together
    for undo in ["gog:x", "steam:1", "epic:d"] {
        let joined = l.st.lib.copy_rules.clone();
        l.st.separate_copy(undo).unwrap();
        assert_eq!(l.st.games(), games, "undone from {undo}");
        assert_eq!((users(&l.st), &l.st.lib.copy_rules), (user.clone(), &rules));
        l.st.lib.copy_rules = joined;
    }
}

#[test]
fn a_join_holds_while_its_copies_come_and_go() {
    let mut l = lib("join-away");
    l.st.join_games("gog:x", "steam:1").unwrap();
    assert_eq!(l.st.tile("steam:1").unwrap().id, "gog:x", "the game the join was started from stays the face of the tile");
    // the copy that was named in the join goes, the other one of its title holds the place
    scan(&mut l.st, Source::Steam, vec![game(Source::Steam, "2", "Quake", true)]);
    assert_eq!(tiles(&l.st), ["gog:x+epic:d", "steam:2"]);
    scan(&mut l.st, Source::Epic, vec![]);
    assert_eq!(tiles(&l.st), ["gog:x", "steam:2"]);
    // a new store's copy of a title that is all gone, then the first one comes back
    scan(&mut l.st, Source::Steam, vec![game(Source::Steam, "1", "Doom", true), game(Source::Steam, "2", "Quake", true)]);
    assert_eq!(tiles(&l.st), ["gog:x+steam:1", "steam:2"]);
    scan(&mut l.st, Source::Ea, vec![game(Source::Ea, "n", "Doom", true)]);
    scan(&mut l.st, Source::Steam, vec![game(Source::Steam, "2", "Quake", true)]);
    assert_eq!(tiles(&l.st), ["gog:x+ea:n", "steam:2"], "a copy that arrived later belongs to the join as well");
    // undone while a copy is away: it does not pull the halves together when it returns
    l.st.separate_copy("gog:x").unwrap();
    scan(&mut l.st, Source::Steam, vec![game(Source::Steam, "1", "Doom", true)]);
    assert_eq!(tiles(&l.st), ["gog:x", "steam:1+ea:n"]);
    assert!(l.st.lib.copy_rules.is_empty());
}

#[test]
fn an_account_sign_out_and_a_switched_off_launcher_keep_the_rules() {
    let mut l = lib("signout");
    scan(&mut l.st, Source::Epic, vec![]);
    let own = || vec![game(Source::Epic, "d", "DOOM", false), game(Source::Epic, "q", "Quake", false)];
    l.st.set_owned(Source::Epic, own()).unwrap();
    l.st.separate_copy("epic:q").unwrap();
    l.st.join_games("steam:2", "gog:x").unwrap();
    l.st.join_games("steam:2", "epic:d").unwrap();
    let with = tiles(&l.st);
    assert_eq!(with, ["epic:q", "steam:2+steam:1+gog:x+epic:d"]);
    l.st.clear_owned(Source::Epic).unwrap();
    reopen(&mut l);
    l.st.set_owned(Source::Epic, own()).unwrap();
    assert_eq!(tiles(&l.st), with);
    let mut s = l.st.settings();
    s.disabled_sources = vec![Source::Epic, Source::Gog];
    l.st.set_settings(s.clone()).unwrap();
    s.disabled_sources.clear();
    l.st.set_settings(s).unwrap();
    assert_eq!(tiles(&l.st), with);
}

/// `group_of` looks only at the titles near a game; it must find what folding the whole library finds.
#[test]
fn one_tile_is_the_same_as_in_the_whole_library() {
    let mut l = lib("near");
    let check = |st: &Store| {
        let all = st.groups();
        for id in st.copy_ids() {
            let want = all.iter().find(|g| g.iter().any(|c| c.id == id)).unwrap();
            assert_eq!(serde_json::to_string(&st.copies(&id)).unwrap(), serde_json::to_string(want).unwrap(), "{id}");
        }
    };
    scan(&mut l.st, Source::Ea, vec![game(Source::Ea, "q", "Quake", false), game(Source::Ea, "z", "Zork", true), game(Source::Ea, "n", "!!!", true)]);
    check(&l.st);
    l.st.join_games("ea:z", "gog:x").unwrap();
    l.st.join_games("steam:2", "steam:1").unwrap();
    check(&l.st);
    l.st.separate_copy("epic:d").unwrap();
    check(&l.st);
    l.st.join_games("ea:n", "epic:d").unwrap();
    l.st.join_games("ea:z", "ea:q").unwrap();
    l.st.set_preferred_copy("gog:x", true).unwrap();
    check(&l.st);
    // a join chained through a copy that is away
    scan(&mut l.st, Source::Steam, vec![game(Source::Steam, "2", "Quake", true)]);
    check(&l.st);
}

#[test]
fn three_games_joined_come_apart_one_by_one() {
    let mut l = lib("three");
    l.st.join_games("steam:1", "gog:x").unwrap();
    l.st.join_games("steam:2", "gog:x").unwrap();
    assert_eq!(l.st.games().len(), 1);
    l.st.separate_copy("steam:2").unwrap();
    assert_eq!(l.st.games().len(), 2);
    assert_eq!(l.st.copies("steam:1").len(), 3);
    // a same-title copy inside a join leaves with its side; a second step parts the two
    l.st.separate_copy("epic:d").unwrap();
    assert_eq!(tiles(&l.st), ["gog:x", "steam:1+epic:d", "steam:2"]);
    l.st.separate_copy("epic:d").unwrap();
    assert_eq!(l.st.games().len(), 4);
    l.st.separate_copy("epic:d").unwrap(); // alone already
                                           // a split copy joined to another game comes back as it was
    l.st.join_games("epic:d", "steam:2").unwrap();
    l.st.separate_copy("epic:d").unwrap();
    assert_eq!(tiles(&l.st), ["epic:d", "gog:x", "steam:1", "steam:2"]);
    assert!(l.st.join_games("steam:1", "nope:1").is_err() && l.st.separate_copy("nope:1").is_err());
}

#[test]
fn old_files_load_unchanged_and_a_damaged_rule_list_costs_only_the_rules() {
    let mut l = lib("old");
    l.st.set_favorite("steam:1", true).unwrap();
    l.st.save().unwrap();
    let file = l.st.paths().library();
    let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert!(v.get("copyRules").is_none(), "a library without rules is written as before");
    v["copyRules"] = serde_json::json!({ "split": 5 });
    std::fs::write(&file, v.to_string()).unwrap();
    l.st = Store::open(Paths::new(&l.dir)).unwrap();
    assert!(l.st.open_warnings().is_empty());
    assert_eq!(tiles(&l.st), ["gog:x", "steam:1+epic:d", "steam:2"]);
    assert!(l.st.tile("steam:1").unwrap().favorite);
}
