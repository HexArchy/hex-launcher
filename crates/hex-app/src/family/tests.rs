use super::*;
use hex_core::{LauncherInfo, ScannedGame, Source};
use hex_sources::ScanReport;
use hex_store::{Paths, Store};
use serde_json::json;

const NOON: Now = Now { utc: 1_797_076_800, offset: 0 };

struct Home {
    dir: PathBuf,
    clock: Instant,
    kid: String,
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A grown-up with the PIN 1234 (`default`), another one without (`Guest`), a child with one game and an hour a day.
fn home(name: &str) -> Home {
    let dir = std::env::temp_dir().join(format!("hex-test-family-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let kid = profiles::create(&dir, "Kid", 1).unwrap();
    profiles::create(&dir, "Guest", 2).unwrap();
    let h = Home { dir, clock: Instant::now(), kid };
    let f = h.open();
    f.set_pin(DEFAULT_ID, None, Some("1234"), h.clock).unwrap();
    f.parent("1234", h.clock).unwrap();
    f.set_rules(&h.kid, rules(Some(60), None), h.clock).unwrap();
    h
}

fn rules(minutes: Option<u32>, until: Option<u32>) -> Rules {
    Rules { games: ["steam:1", "epic:d"].map(String::from).into(), minutes, until }
}

impl Home {
    fn open(&self) -> Family {
        Family::open(&self.dir, NOON, self.clock)
    }
    fn open_as(&self, id: &str) -> Family {
        profiles::set_active(&self.dir, id).unwrap();
        self.open()
    }
    fn guest(&self) -> String {
        profiles::view(&self.dir)[2].id.clone()
    }
    fn at(&self, secs: u64) -> Instant {
        self.clock + Duration::from_secs(secs)
    }
}

fn later(h: i64) -> Now {
    Now { utc: NOON.utc + h * 3600, offset: 0 }
}

fn library(dir: &Path) -> Store {
    let mut st = Store::open(Paths::new(dir)).unwrap();
    let scan = |source, games: Vec<(&str, &str)>| ScanReport {
        source,
        info: LauncherInfo { installed: true, exe: None },
        result: Ok(games.into_iter().map(|(id, t)| ScannedGame::new(source, id, t, true)).collect()),
    };
    st.apply_scan(vec![scan(Source::Steam, vec![("1", "Doom"), ("2", "Quake"), ("3", "Hades")]), scan(Source::Epic, vec![("d", "DOOM")])]).unwrap();
    st
}

#[test]
fn nobody_without_a_pin_notices_anything() {
    let dir = std::env::temp_dir().join(format!("hex-test-family-none-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let other = profiles::create(&dir, "B", 1).unwrap();
    let t = Instant::now();
    let f = Family::open(&dir, NOON, t);
    assert!(!f.is_locked() && !f.is_child() && f.view() == View::All);
    for c in ["play", "shop_home", "backup_restore", "anything"] {
        assert_eq!(f.check(c, &json!({})), Ok(()));
    }
    assert_eq!(f.start("steam:9", NOON, t), Ok(()));
    assert!(!f.relock() && f.state(NOON, t).asks.is_empty());
    assert!(!dir.join("pins.json").exists() && !dir.join("family.json").exists() && !dir.join("family-time.json").exists());
    assert_eq!(f.switch(&other, None, NOON, t), Ok(()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_pin_locks_the_start_and_the_switch_asks_only_once() {
    let h = home("lock");
    let f = h.open();
    assert!(f.is_locked());
    assert_eq!(f.check("get_library", &json!({})), Err("family:locked"));
    assert_eq!(f.start("steam:1", NOON, h.clock), Err("family:locked".into()));
    assert_eq!(f.unlock("9999", h.clock), Err("family:wrong:0".into()));
    assert!(f.is_locked());
    f.unlock("1234", h.clock).unwrap();
    assert_eq!(f.check("get_library", &json!({})), Ok(()));
    // put away and opened again
    assert!(f.relock() && f.is_locked() && !f.relock());
    // from the child's profile: the PIN is given there, the start does not ask again, the one after does
    let f = h.open_as(&h.kid);
    assert!(f.is_child() && !f.is_locked());
    assert_eq!(f.switch(DEFAULT_ID, None, NOON, h.clock), Err("family:pin".into()));
    assert_eq!(f.switch(DEFAULT_ID, Some("0000"), NOON, h.clock), Err("family:wrong:0".into()));
    assert!(!h.open_as(&h.kid).is_locked());
    f.switch(DEFAULT_ID, Some("1234"), NOON, h.clock).unwrap();
    assert!(!h.open_as(DEFAULT_ID).is_locked());
    assert!(h.open().is_locked(), "once");
    // an old pass, or one for somebody else, opens nothing
    f.switch(DEFAULT_ID, Some("1234"), NOON, h.clock).unwrap();
    assert!(Family::open(&h.dir, later(1), h.clock).is_locked());
    f.switch(DEFAULT_ID, Some("1234"), NOON, h.clock).unwrap();
    assert!(Family::open(&h.dir, later(-1), h.clock).is_locked(), "the clock was set back");
}

#[test]
fn a_child_gets_into_no_grown_up_profile() {
    let h = home("ways");
    let guest = h.guest();
    let f = h.open_as(&h.kid);
    // the profile without a PIN is no way round
    assert_eq!(f.switch(&guest, None, NOON, h.clock), Err("family:pin".into()));
    // nor is the lock screen of the parent
    let f = h.open_as(DEFAULT_ID);
    assert_eq!(f.switch(&guest, None, NOON, h.clock), Err("family:pin".into()));
    assert_eq!(f.switch(&h.kid, None, NOON, h.clock), Ok(()), "back to the child's own");
    // nor a start with it
    assert!(h.open_as(&guest).is_locked());
    // a parent who is in goes there without a second PIN
    let f = h.open_as(DEFAULT_ID);
    f.unlock("1234", h.clock).unwrap();
    f.switch(&guest, None, NOON, h.clock).unwrap();
    assert!(!h.open_as(&guest).is_locked());
    // a parent who wants no question at the start is still asked for when a child comes over
    let f = h.open_as(DEFAULT_ID);
    f.unlock("1234", h.clock).unwrap();
    assert_eq!(f.set_asks(false, true, None, h.clock), Err("family:pin".into()));
    f.set_asks(false, true, Some("1234"), h.clock).unwrap();
    assert!(!h.open().is_locked());
    assert_eq!(h.open_as(&h.kid).switch(DEFAULT_ID, None, NOON, h.clock), Err("family:pin".into()));
    assert!(f.switch("nobody", None, NOON, h.clock).is_err());
}

#[test]
fn rules_belong_to_a_parent() {
    let h = home("rules");
    let guest = h.guest();
    let free = Rules { games: BTreeSet::new(), minutes: None, until: None };
    let f = h.open_as(&h.kid);
    // the child itself, also with the page's own calls
    assert_eq!(f.set_rules(&h.kid, free.clone(), h.clock), Err("family:pin".into()));
    assert!(f.end_child(&h.kid, h.clock).is_err());
    assert!(f.set_pin(DEFAULT_ID, None, None, h.clock).is_err());
    assert!(f.may_delete(DEFAULT_ID, None, h.clock).is_err());
    assert_eq!(f.give(None, 15, None, NOON, h.clock), Err("family:pin".into()));
    assert_eq!(f.give(None, 15, Some("0000"), NOON, h.clock), Err("family:wrong:0".into()));
    // even the right PIN opens the page of rules only in a grown-up's profile
    f.parent("1234", h.clock).unwrap();
    assert!(f.set_rules(&h.kid, free.clone(), h.clock).is_err());
    assert!(!f.state(NOON, h.clock).parent);
    // a grown-up profile that was left open
    let f = h.open_as(DEFAULT_ID);
    f.unlock("1234", h.clock).unwrap();
    assert_eq!(f.set_rules(&h.kid, free.clone(), h.clock), Err("family:pin".into()), "the PIN once more");
    assert!(f.state(NOON, h.clock).children[&h.kid].is_none(), "what is allowed is not told either");
    f.parent("1234", h.clock).unwrap();
    f.set_rules(&h.kid, rules(Some(90), Some(21 * 60)), h.clock).unwrap();
    assert_eq!(f.state(NOON, h.clock).children[&h.kid].as_ref().unwrap().rules.minutes, Some(90));
    for bad in [rules(Some(1), None), rules(Some(9999), None), rules(None, Some(60)), rules(None, Some(24 * 60))] {
        assert!(f.set_rules(&h.kid, bad, h.clock).is_err());
    }
    assert!(f.set_rules(DEFAULT_ID, free.clone(), h.clock).is_err() && f.set_rules("nobody", free.clone(), h.clock).is_err());
    assert_eq!(f.set_rules(&h.kid, free.clone(), h.at(11 * 60)), Err("family:pin".into()), "ten minutes later");
    // the last PIN of a grown-up stays while there is a child
    assert_eq!(f.set_pin(DEFAULT_ID, Some("1234"), None, h.clock), Err("family:last".into()));
    let g = h.open_as(&guest);
    assert_eq!(g.may_delete(DEFAULT_ID, Some("1234"), h.clock), Err("family:last".into()));
    // the child's profile ends: an ordinary one again
    let f = h.open_as(DEFAULT_ID);
    f.unlock("1234", h.clock).unwrap();
    f.parent("1234", h.clock).unwrap();
    f.set_pin(&h.kid, None, Some("5555"), h.clock).unwrap();
    f.end_child(&h.kid, h.clock).unwrap();
    assert!(!h.open_as(&h.kid).is_child());
    let f = h.open_as(DEFAULT_ID);
    f.set_pin(DEFAULT_ID, Some("1234"), None, h.clock).unwrap();
    assert!(!h.open().is_locked());
}

#[test]
fn brothers_and_sisters_can_have_a_pin_too() {
    let h = home("siblings");
    let guest = h.guest();
    let f = h.open_as(DEFAULT_ID);
    f.unlock("1234", h.clock).unwrap();
    f.parent("1234", h.clock).unwrap();
    f.set_rules(&guest, rules(None, None), h.clock).unwrap();
    let kid = h.open_as(&h.kid);
    assert_eq!(kid.switch(&guest, None, NOON, h.clock), Ok(()));
    f.set_pin(&guest, None, Some("2222"), h.clock).unwrap();
    let kid = h.open_as(&h.kid);
    assert!(kid.switch(&guest, None, NOON, h.clock).is_err());
    assert!(h.open_as(&guest).is_locked());
    let g = h.open();
    g.unlock("1234", h.clock).unwrap();
    assert!(g.is_child() && !g.is_locked(), "a parent's PIN opens it, as a child's profile");
    // a child's PIN is no parent's
    let kid = h.open_as(&h.kid);
    assert_eq!(kid.give(None, 15, Some("2222"), NOON, h.clock), Err("family:wrong:0".into()));
    assert!(kid.switch(DEFAULT_ID, Some("2222"), NOON, h.clock).is_err());
}

#[test]
fn a_child_with_a_pin_of_its_own_cannot_try_out_a_parents_for_ever() {
    let h = home("guess");
    let f = h.open();
    f.unlock("1234", h.clock).unwrap();
    f.parent("1234", h.clock).unwrap();
    f.set_pin(&h.kid, None, Some("2222"), h.clock).unwrap();
    let kid = h.open_as(&h.kid);
    kid.unlock("2222", h.clock).unwrap();
    // four guesses at "more time", then the lock screen and the own PIN, and again: all in no time at all
    let mut guesses = 0;
    'all: for _ in 0..100 {
        for _ in 0..4 {
            match kid.give(None, 15, Some("0000"), NOON, h.clock) {
                Err(e) if e.starts_with("family:wrong") => guesses += 1,
                e => {
                    assert!(e.unwrap_err().starts_with("family:wait"));
                    break 'all;
                }
            }
        }
        assert!(kid.relock());
        if kid.unlock("2222", h.clock).is_err() {
            break;
        }
    }
    assert!(guesses <= 60, "{guesses} guesses without a wait");
    // its own PIN still opens after the pause, and a parent's forgets all of it
    let t = h.at(3600);
    assert_eq!(kid.unlock("2222", t), Ok(()));
    kid.give(None, 15, Some("1234"), NOON, t).unwrap();
    for _ in 0..4 {
        assert_eq!(kid.give(None, 15, Some("0000"), NOON, t), Err("family:wrong:0".into()));
    }
}

#[test]
fn time_counts_only_play_and_survives_a_restart_and_the_clock() {
    let h = home("time");
    let f = h.open_as(&h.kid);
    let mut t = 0;
    let mut step = |f: &Family, now: Now, playing: bool, secs: u64| {
        let mut told = Vec::new();
        for _ in 0..secs / 10 {
            t += 10;
            told.extend(f.tick(now, h.at(t), playing));
        }
        told
    };
    assert!(step(&f, NOON, false, 7200).is_empty());
    assert_eq!(f.start("steam:1", NOON, h.at(7200)), Ok(()), "looking around is free");
    assert_eq!(step(&f, NOON, true, 3000), [(10, Why::Day)]);
    // killed and started again: at most half a minute is lost
    let f = Family::open(&h.dir, NOON, h.at(10_200));
    assert_eq!(step(&f, NOON, true, 560), [(1, Why::Day)]);
    assert_eq!(f.start("steam:1", NOON, h.at(10_760)), Ok(()));
    step(&f, NOON, true, 60);
    assert_eq!(f.start("steam:1", NOON, h.at(10_820)), Err("family:day".into()));
    assert_eq!(f.start("epic:d", NOON, h.at(10_820)), Err("family:day".into()), "the other copy");
    let mut i = lock(&f.inner);
    f.save_time(&mut i, h.clock);
    drop(i);
    for now in [later(0), later(-30), later(3)] {
        let f = Family::open(&h.dir, now, h.clock);
        assert_eq!(f.start("steam:1", now, h.clock), Err("family:day".into()), "{now:?}");
    }
    // a parent gives a quarter of an hour, which another start still has
    let f = h.open();
    assert!(f.give(None, 500, Some("1234"), NOON, h.clock).is_err());
    f.give(None, 15, Some("1234"), NOON, h.clock).unwrap();
    assert_eq!(h.open().start("steam:1", NOON, h.clock), Ok(()));
    assert_eq!(h.open().state(NOON, h.clock).children[&h.kid].as_ref().unwrap().left, Some(15));
    assert_eq!(Family::open(&h.dir, later(13), h.clock).start("steam:1", later(13), h.clock), Ok(()), "tomorrow");
}

#[test]
fn a_child_sees_and_starts_only_its_games() {
    let h = home("games");
    let mut st = library(&h.dir);
    let f = h.open_as(&h.kid);
    st.record_session("steam:2", hex_core::Session { start: NOON.utc, secs: 100 }).unwrap();
    st.record_session("epic:d", hex_core::Session { start: NOON.utc, secs: 100 }).unwrap();
    st.set_note("steam:2", "secret").unwrap();
    st.set_view(f.view());
    // everything that lists: the library, search, statistics, history, suggestions and the assistant are built on these
    let tiles = |st: &Store| st.library().games.iter().map(|g| g.title.clone()).collect::<Vec<_>>();
    assert_eq!(tiles(&st), ["Doom"]);
    assert_eq!((st.games().len(), st.shown_games().len(), st.games_with_copies().len()), (1, 1, 1));
    assert_eq!(st.copy_ids().into_iter().collect::<BTreeSet<_>>(), rules(None, None).games);
    assert_eq!(st.all_sessions().iter().map(|s| s.0.as_str()).collect::<Vec<_>>(), ["epic:d"]);
    assert_eq!(st.source_counts().values().map(|c| c.0).sum::<u32>(), 2);
    // and by id
    assert!(st.game("steam:2").is_none() && st.tile("steam:2").is_none() && st.copies("steam:2").is_empty());
    assert!(st.note("steam:2").is_err() && st.set_favorite("steam:2", true).is_err() && st.set_hidden("steam:2", false).is_err());
    assert!(st.game("steam:1").is_some());
    assert_eq!(f.start("steam:2", NOON, h.clock), Err("family:game".into()));
    assert_eq!(f.start("custom:new", NOON, h.clock), Err("family:game".into()));
    assert_eq!(f.start("steam:1", NOON, h.clock), Ok(()));
    // a game that turns up in a scan does not join by itself
    drop(st);
    let mut st = library(&h.dir);
    st.set_view(f.view());
    assert_eq!(tiles(&st), ["Doom"]);
    // nothing was lost behind the view
    assert_eq!(st.library_value().unwrap()["user"]["steam:2"]["note"], "secret");
    assert_eq!(st.every_copy().len(), 4);
    st.set_view(View::All);
    assert_eq!((tiles(&st).len(), st.all_sessions().len()), (3, 2));
}

#[test]
fn hidden_games_wait_for_the_pin() {
    let h = home("hidden");
    let mut st = library(&h.dir);
    st.set_hidden("steam:1", true).unwrap();
    st.record_session("steam:1", hex_core::Session { start: NOON.utc, secs: 100 }).unwrap();
    let f = h.open_as(DEFAULT_ID);
    f.unlock("1234", h.clock).unwrap();
    assert_eq!(f.view(), View::NoHidden);
    st.set_view(f.view());
    assert!(st.has_hidden() && st.library().games.iter().all(|g| !g.hidden) && st.library().games.len() == 2);
    assert!(st.all_sessions().is_empty() && st.game("epic:d").is_none() && st.is_veiled("epic:d"));
    // hiding one more and taking it back at once
    let b = st.apply_batch(&["steam:2".into()], &hex_store::BatchChange::Hidden { on: true }).unwrap();
    assert_eq!(st.library().games.len(), 1);
    st.undo_batch(b.token).unwrap();
    assert_eq!(st.library().games.len(), 2);
    // sync still knows which copies are one game
    assert_eq!(st.copy_groups().len(), 1);
    assert_eq!(f.set_hidden_open(true, Some("4321"), h.clock), Err("family:wrong:0".into()));
    assert_eq!(f.view(), View::NoHidden);
    f.set_hidden_open(true, Some("1234"), h.clock).unwrap();
    assert_eq!(f.view(), View::All);
    f.set_hidden_open(false, None, h.clock).unwrap();
    assert_eq!(f.view(), View::NoHidden);
    f.set_asks(true, false, Some("1234"), h.clock).unwrap();
    assert_eq!(f.view(), View::All);
}

#[test]
fn lost_and_damaged_files_never_open_a_childs_profile() {
    let h = home("files");
    let f = |name: &str| h.dir.join(name);
    h.open_as(&h.kid);
    // the rules are gone: a child without games
    let rules = std::fs::read(f("family.json")).unwrap();
    for bad in [None, Some("{"), Some("[]"), Some(r#"{"schemaVersion":99}"#)] {
        let _ = std::fs::remove_file(f("family.json.bak"));
        let _ = std::fs::remove_file(f("family.json"));
        if let Some(b) = bad {
            std::fs::write(f("family.json"), b).unwrap();
        }
        let k = h.open();
        assert!(k.is_child() && k.view() == View::Only(HashSet::new()), "{bad:?}");
        assert_eq!(k.start("steam:1", NOON, h.clock), Err("family:game".into()), "{bad:?}");
        assert!(k.switch(DEFAULT_ID, None, NOON, h.clock).is_err(), "{bad:?}");
    }
    let _ = std::fs::remove_file(f("family.json"));
    std::fs::write(f("family.json"), &rules).unwrap();
    // the PINs cannot be read: grown-up profiles stay shut and say so
    std::fs::write(f("pins.json"), "{").unwrap();
    let _ = std::fs::remove_file(f("pins.json.bak"));
    let k = h.open();
    assert_eq!(k.switch(DEFAULT_ID, Some("1234"), NOON, h.clock), Err("family:broken".into()));
    let p = h.open_as(DEFAULT_ID);
    assert!(p.is_locked() && p.state(NOON, h.clock).broken);
    assert_eq!(p.unlock("1234", h.clock), Err("family:broken".into()));
    // the reset of the lock screen: the file is removed, everything else stays, and the page tells about it
    std::fs::remove_file(f("pins.json")).unwrap();
    let p = h.open();
    assert!(!p.is_locked() && p.state(NOON, h.clock).reset_at == Some(NOON.utc));
    assert_eq!(h.open().state(NOON, h.clock).reset_at, Some(NOON.utc), "until there is a new PIN");
    assert!(h.open_as(&h.kid).is_child());
    assert_eq!(h.open().give(None, 15, Some("1234"), NOON, h.clock), Err("family:none".into()));
    let p = h.open_as(DEFAULT_ID);
    p.set_pin(DEFAULT_ID, None, Some("8888"), h.clock).unwrap();
    assert!(p.state(NOON, h.clock).reset_at.is_none() && h.open().is_locked());
}

#[test]
fn a_childs_library_is_ready_and_knows_the_games_added_by_hand() {
    let h = home("adopt");
    let mut mine = library(&h.dir);
    let exe = h.dir.join("My Game.exe");
    std::fs::write(&exe, b"MZ").unwrap();
    let r = hex_store::custom::resolve_file(&exe, |_| true).unwrap();
    let (id, _) = mine.add_custom(&r, "My Game").unwrap();
    let mut theirs = Store::open(Paths::new(profiles::root_of(&h.dir, &h.kid))).unwrap();
    theirs.adopt_custom(&mine, &[id.clone(), "custom:gone".into(), "steam:1".into()].into()).unwrap();
    drop(theirs);
    let theirs = Store::open(Paths::new(profiles::root_of(&h.dir, &h.kid))).unwrap();
    assert_eq!(theirs.games().iter().map(|g| (g.id.as_str(), g.title.as_str())).collect::<Vec<_>>(), [(id.as_str(), "My Game")]);
    assert_eq!(theirs.custom_def(&id).unwrap().target, mine.custom_def(&id).unwrap().target);
}

#[test]
fn no_pin_and_no_rule_leaves_the_base_folder() {
    let h = home("backup");
    let mut st = library(&h.dir);
    st.set_hidden("steam:1", true).unwrap();
    st.flush().unwrap();
    let pins = std::fs::read_to_string(h.dir.join("pins.json")).unwrap();
    let hash = pins.split("\"hash\": \"").nth(1).unwrap().split('"').next().unwrap().to_string();
    // what backup and sync write out: the library and the settings of the profile
    let out = format!("{}{}", st.library_value().unwrap(), serde_json::to_string(&st.settings()).unwrap());
    assert!(!out.contains(&hash) && !out.contains("argon"));
    // a restore puts another library and other settings in place: the PIN and the rules stay
    st.replace_library(json!({})).unwrap();
    st.set_settings(hex_core::Settings::default()).unwrap();
    assert!(h.open_as(DEFAULT_ID).is_locked());
    assert!(h.open_as(&h.kid).is_child());
}
