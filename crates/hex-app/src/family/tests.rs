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
    Rules { games: ["steam:1", "epic:d"].map(String::from).into(), minutes, until, ..Rules::default() }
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
fn looking_something_up_does_not_keep_a_parents_page_open() {
    let h = home("lookup");
    let f = h.open();
    f.unlock("1234", h.clock).unwrap();
    assert!(f.is_parent(h.clock).is_err());
    f.parent("1234", h.clock).unwrap();
    assert_eq!((f.is_parent(h.at(599)), f.is_parent(h.at(600)).is_err()), (Ok(()), true));
    let k = h.open_as(&h.kid);
    lock(&k.inner).parent_until = Some(h.at(600));
    assert!(k.is_parent(h.clock).is_err(), "a child is nobody's parent");
}

#[test]
fn rules_belong_to_a_parent() {
    let h = home("rules");
    let guest = h.guest();
    let free = Rules::default();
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

/// NOON is a Saturday.
#[test]
fn free_days_have_their_own_minutes_and_evening() {
    let h = home("weekend");
    let f = h.open();
    f.unlock("1234", h.clock).unwrap();
    f.parent("1234", h.clock).unwrap();
    let r = Rules { free_minutes: Some(120), free_until: Some(0), ..rules(Some(60), Some(20 * 60)) };
    f.set_rules(&h.kid, r.clone(), h.clock).unwrap();
    for bad in [
        Rules { free_minutes: Some(5), ..r.clone() },
        Rules { free_until: Some(60), ..r.clone() },
        Rules { free_days: 0, ..r.clone() },
        Rules { free_days: 128, ..r.clone() },
    ] {
        assert!(f.set_rules(&h.kid, bad, h.clock).is_err());
    }
    let _ = h.open_as(&h.kid);
    let left = |hours: i64| {
        let now = later(hours);
        let f = Family::open(&h.dir, now, h.clock);
        (f.start("steam:1", now, h.clock).err(), f.state(now, h.clock).children[&h.kid].as_ref().unwrap().left)
    };
    assert_eq!(left(0), (None, Some(120)), "Saturday");
    assert_eq!(left(11), (None, Some(120)), "Saturday, 23:00: no evening");
    assert_eq!(left(13), (None, Some(120)), "the night after it");
    assert_eq!(left(24), (None, Some(120)), "Sunday");
    assert_eq!(left(37), (None, Some(60)), "01:00 on Monday is still Sunday's evening, but Monday's minutes");
    assert_eq!(left(44), (None, Some(60)), "Monday 08:00");
    assert_eq!(left(56), (Some("family:evening".into()), Some(0)), "Monday 20:00");
    assert_eq!(left(7 * 24 + 14), (None, Some(120)), "02:00 on Sunday");
    assert_eq!(left(6 * 24 + 14), (Some("family:evening".into()), Some(0)), "02:00 on Saturday is still Friday's evening");
    // on a school day the clock is set to Saturday: that is Saturday's time, played early
    let h2 = home("weekendclock");
    let f = h2.open();
    f.unlock("1234", h2.clock).unwrap();
    f.parent("1234", h2.clock).unwrap();
    f.set_rules(&h2.kid, r, h2.clock).unwrap();
    let k = Family::open(&h2.dir, later(48), h2.clock);
    drop(k);
    let _ = h2.open_as(&h2.kid);
    let k = Family::open(&h2.dir, later(48), h2.clock);
    for (now, secs) in [(later(48), 3600), (later(7 * 24), 7200)] {
        for s in 1..=secs / 10 {
            k.tick(now, h2.at(if secs == 7200 { 3600 } else { 0 } + s * 10), true);
        }
    }
    assert!(k.start("steam:1", later(7 * 24), h2.at(10_800)).is_err());
    let mut i = lock(&k.inner);
    k.save_time(&mut i, h2.clock);
    drop(i);
    for day in 3..7 {
        let now = later(24 * day);
        assert!(Family::open(&h2.dir, now, h2.clock).start("steam:1", now, h2.clock).is_err(), "day {day}: spent");
    }
    // rules from before there were free days
    let old: Rules = serde_json::from_str(r#"{"games":["steam:1"],"minutes":60,"until":null}"#).unwrap();
    assert_eq!(old, Rules { games: ["steam:1".to_string()].into(), minutes: Some(60), ..Rules::default() });
}

#[test]
fn a_question_is_answered_once_in_time_and_with_what_was_asked() {
    use hex_phone::Reply::{Game, Half, No, Quarter};
    let h = home("ask");
    let gone = || Err("family:gone".to_string());
    let f = h.open_as(&h.kid);
    let n = |f: &Family, t: Instant| f.question(t).unwrap().n;
    let left = |f: &Family| f.state(NOON, h.clock).children[&h.kid].as_ref().unwrap().left;
    assert_eq!(f.reply("", Half, NOON, h.clock), gone(), "nothing was asked");
    f.ask(None, h.clock).unwrap();
    let q = f.question(h.clock).unwrap();
    assert_eq!((q.who.as_str(), q.game.as_deref(), q.n.len()), ("Kid", None, 32));
    assert_eq!(f.reply("0123", Half, NOON, h.clock), gone(), "another question's number");
    assert_eq!(f.reply(&q.n, Game, NOON, h.clock), gone(), "no game was asked for");
    f.reply(&q.n, Half, NOON, h.clock).unwrap();
    assert_eq!(left(&f), Some(90));
    assert_eq!(f.reply(&q.n, Half, NOON, h.clock), gone(), "once");
    // a new question kills the old one, five minutes kill both
    f.ask(None, h.clock).unwrap();
    let old = n(&f, h.clock);
    f.ask(None, h.clock).unwrap();
    assert_eq!(f.reply(&old, Quarter, NOON, h.clock), gone());
    let late = n(&f, h.clock);
    assert!(f.question(h.at(300)).is_none());
    assert_eq!(f.reply(&late, Quarter, NOON, h.at(300)), gone());
    // taken back, or answered with the PIN here
    f.ask(None, h.clock).unwrap();
    let q = n(&f, h.clock);
    f.ask_end();
    assert_eq!(f.reply(&q, Quarter, NOON, h.clock), gone());
    f.ask(None, h.clock).unwrap();
    let q = n(&f, h.clock);
    f.give(None, 15, Some("1234"), NOON, h.clock).unwrap();
    assert_eq!(f.reply(&q, Quarter, NOON, h.clock), gone());
    assert_eq!(left(&f), Some(105));
    // a no holds for ten minutes
    f.ask(None, h.clock).unwrap();
    f.reply(&n(&f, h.clock), No, NOON, h.clock).unwrap();
    assert_eq!(left(&f), Some(105));
    assert!(f.ask(None, h.at(599)).is_err() && f.question(h.at(599)).is_none());
    // a game: this one with its copies, for good, and no time with it
    f.ask(Some(wish()), h.at(600)).unwrap();
    let q = f.question(h.at(600)).unwrap();
    assert_eq!(q.game.as_deref(), Some("Quake"));
    assert_eq!(f.reply(&q.n, Half, NOON, h.at(600)), gone());
    f.reply(&q.n, Game, NOON, h.at(600)).unwrap();
    assert_eq!(left(&f), Some(105));
    assert_eq!(h.open().start("gog:2", NOON, h.clock), Ok(()), "kept");
    assert_eq!(f.start("steam:3", NOON, h.at(600)), Err("family:game".into()));
    assert!(matches!(f.view(), View::Only(g) if g.len() == 4));
}

#[test]
fn a_no_outlives_a_restart_of_hex() {
    use hex_phone::Reply::No;
    let h = home("askno");
    let f = h.open_as(&h.kid);
    f.ask(None, h.clock).unwrap();
    f.reply(&f.question(h.clock).unwrap().n, No, NOON, h.clock).unwrap();
    let again = |secs: i64| {
        let f = Family::open(&h.dir, Now { utc: NOON.utc + secs, offset: 0 }, h.clock);
        let now = f.ask(None, h.clock).is_ok();
        (now, f.ask(None, h.at(300)).is_ok())
    };
    assert_eq!(again(5), (false, false), "Hex closed and started again");
    assert_eq!(again(400), (false, true), "the rest of the ten minutes");
    assert_eq!(again(600), (true, true));
    assert_eq!(again(-86_400), (true, true), "a clock that was wrong shuts nobody up for a day");
}

fn wish() -> ask::Wish {
    ask::Wish { title: "Quake".into(), copies: ["steam:2", "gog:2"].map(String::from).into() }
}

#[test]
fn nobody_but_a_parent_answers_a_question() {
    use hex_phone::Reply::Half;
    let h = home("askwho");
    // not from a grown-up's profile, and not for a locked one
    let p = h.open();
    p.unlock("1234", h.clock).unwrap();
    assert!(p.ask(None, h.clock).is_err() && p.question(h.clock).is_none());
    p.parent("1234", h.clock).unwrap();
    p.set_pin(&h.kid, None, Some("2222"), h.clock).unwrap();
    let f = h.open_as(&h.kid);
    assert!(f.ask(None, h.clock).is_err(), "locked");
    f.unlock("2222", h.clock).unwrap();
    f.ask(None, h.clock).unwrap();
    let q = f.question(h.clock).unwrap();
    assert!(f.relock());
    assert!(f.question(h.clock).is_none() && f.reply(&q.n, Half, NOON, h.clock).is_err());
    // with the PIN here: a parent's, not the child's own
    f.unlock("2222", h.clock).unwrap();
    let copies = wish().copies;
    assert_eq!(f.allow_here(&copies, None, h.clock), Err("family:pin".into()));
    assert_eq!(f.allow_here(&copies, Some("2222"), h.clock), Err("family:wrong:0".into()));
    assert!(f.start("steam:2", NOON, h.clock).is_err());
    f.allow_here(&copies, Some("1234"), h.clock).unwrap();
    assert_eq!(f.start("steam:2", NOON, h.clock), Ok(()));
    // the page of a child reaches the question and nothing of the phone
    let ok = |c: &str| f.check(c, &json!({})).is_ok();
    assert!(ok("family_ask") && ok("family_ask_end") && ok("family_allow"));
    for c in ["phone_answers", "phone_code", "phone_status", "phone_set_enabled", "phone_remove", "phone_report", "family_child_set"] {
        assert!(!ok(c), "{c}");
    }
    // every adult lost the PIN: the child is not its own parent
    std::fs::remove_file(h.dir.join("pins.json")).unwrap();
    assert_eq!(h.open().allow_here(&copies, Some("1234"), h.clock), Err("family:none".into()));
}

#[test]
fn hex_ended_in_the_middle_of_a_game_is_told_to_a_parent() {
    let h = home("cut");
    let f = h.open_as(&h.kid);
    f.tick(NOON, h.at(10), true);
    f.tick(NOON, h.at(20), true);
    // killed here
    let f = Family::open(&h.dir, later(1), h.clock);
    assert!(lock(&f.inner).time.children[&h.kid].cut_at.is_some());
    f.tick(later(1), h.at(10), true);
    f.games_changed(later(1), h.at(10), false);
    let p = {
        profiles::set_active(&h.dir, DEFAULT_ID).unwrap();
        Family::open(&h.dir, later(1), h.clock)
    };
    p.unlock("1234", h.clock).unwrap();
    p.parent("1234", h.clock).unwrap();
    let view = |p: &Family| p.state(later(1), h.clock).children[&h.kid].as_ref().map(|c| (c.cut_at.is_some(), c.used)).unwrap();
    assert!(view(&p).0);
    p.give(Some(&h.kid), 15, None, later(1), h.clock).unwrap();
    assert!(!view(&p).0, "seen");
    // an ordinary end of a game leaves nothing behind
    let f = h.open_as(&h.kid);
    f.tick(later(1), h.at(10), true);
    f.games_changed(later(1), h.at(10), false);
    assert!(lock(&Family::open(&h.dir, later(2), h.clock).inner).time.children[&h.kid].cut_at.is_none());
}

#[test]
fn a_game_started_outside_hex_after_the_time_is_counted_and_told_to_a_parent() {
    let h = home("late");
    let f = h.open_as(&h.kid);
    f.noticed(NOON, h.at(0));
    let mut told = Vec::new();
    for s in (10..=3610).step_by(10) {
        told.extend(f.tick(NOON, h.at(s), true).map(|t| t.0));
    }
    f.games_changed(NOON, h.at(3610), false);
    assert_eq!(told, [10, 1], "with time left it is like any game: nothing more is said at the end");
    assert!(f.start("steam:1", NOON, h.at(3611)).is_err(), "Hex starts nothing now");
    // the desktop does
    f.noticed(NOON, h.at(3620));
    told = (3630..=4220).step_by(10).filter_map(|s| f.tick(NOON, h.at(s), true).map(|t| t.0)).collect();
    f.games_changed(NOON, h.at(4220), false);
    assert_eq!(told, [0], "said once");
    let own = f.state(NOON, h.at(4220)).children.remove(&h.kid).flatten().unwrap();
    assert_eq!((own.late_at, own.late, own.used), (None, 0, 70), "the child sees the time, the note is a parent's");
    profiles::set_active(&h.dir, DEFAULT_ID).unwrap();
    let p = Family::open(&h.dir, later(1), h.clock);
    p.unlock("1234", h.clock).unwrap();
    p.parent("1234", h.clock).unwrap();
    let view = p.state(later(1), h.clock).children.remove(&h.kid).flatten().unwrap();
    assert_eq!((view.late_at.is_some(), view.late), (true, 10));
}

#[test]
fn asking_for_another_start_costs_no_counted_time() {
    let h = home("ask-start");
    let f = h.open_as(&h.kid);
    let used = || lock(&f.inner).time.children[&h.kid].used;
    f.tick(NOON, h.at(10), false);
    f.start("steam:1", NOON, h.at(14)).unwrap();
    f.games_changed(NOON, h.at(14), true);
    assert_eq!(used(), 0, "looking around is free");
    // before the clock has looked once, and between two looks
    f.start("epic:d", NOON, h.at(18)).unwrap();
    f.tick(NOON, h.at(20), true);
    assert_eq!(used(), 6);
    for t in [23, 26, 29] {
        f.start("epic:d", NOON, h.at(t)).unwrap();
    }
    f.tick(NOON, h.at(30), true);
    assert_eq!(used(), 16);
    // two games: the end of one is not the end of play
    f.games_changed(NOON, h.at(33), true);
    f.games_changed(NOON, h.at(37), false);
    f.tick(NOON, h.at(40), false);
    assert_eq!(used(), 23);
}

#[test]
fn a_deleted_profile_is_gone_even_when_its_rules_cannot_be_written() {
    let h = home("gone");
    let file = h.dir.join("family.json");
    std::fs::write(&file, "{ not json").unwrap();
    std::fs::write(persist::backup_path(&file), "{ not json").unwrap();
    let f = h.open_as(DEFAULT_ID);
    assert!(f.forget(&h.kid).is_err(), "the damaged file is not replaced");
    f.unlock("1234", h.clock).unwrap();
    f.parent("1234", h.clock).unwrap();
    assert_eq!(delete_with(&f, &h.kid, None), Ok(()));
    assert_eq!(profiles::view(&h.dir).len(), 2);
    assert!(!lock(&f.inner).all.contains(&h.kid));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "{ not json");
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
    // the one question a child has about it: a parent hears the title, the child does not
    assert_eq!(st.whole_game("steam:2").iter().map(|g| g.title.as_str()).collect::<Vec<_>>(), ["Quake"]);
    assert_eq!(st.whole_game("epic:d").len(), 2);
    assert!(st.whole_game("steam:99").is_empty());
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
fn a_child_writes_no_note_on_a_game_it_may_not_see() {
    let h = home("note");
    let note = |f: &Family, id: &str| f.check("set_game_note", &json!({ "id": id, "note": "x" }));
    let f = h.open_as(&h.kid);
    assert_eq!(note(&f, "steam:1"), Ok(()));
    for id in ["steam:2", "steam:99", ""] {
        assert_eq!(note(&f, id), Err("family:game"), "{id}");
    }
    assert_eq!(f.check("set_game_note", &json!({})), Err("family:game"));
    // and nobody before the PIN
    let f = h.open_as(DEFAULT_ID);
    assert_eq!(note(&f, "steam:1"), Err("family:locked"));
    assert_eq!(f.unlock("1234", h.clock), Ok(()));
    assert_eq!(note(&f, "steam:2"), Ok(()));
}

#[test]
fn a_backup_of_a_profile_with_a_pin_asks_for_it() {
    let h = home("backups");
    let tag = |id: &str| profiles::tag(&h.dir, id).unwrap();
    let (mine, kids, guests) = (tag(DEFAULT_ID), tag(&h.kid), tag(&h.guest()));
    assert_eq!((tag(DEFAULT_ID), mine.len()), (mine.clone(), 32), "it stays the same");
    let f = h.open();
    f.unlock("1234", h.clock).unwrap();
    f.parent("1234", h.clock).unwrap();
    f.set_pin(&h.kid, None, Some("5555"), h.clock).unwrap();

    let f = h.open_as(&h.guest());
    f.unlock("1234", h.clock).unwrap();
    // nobody's here: no tag, another PC, a profile without a PIN
    for t in [None, Some(""), Some("feed"), Some(guests.as_str())] {
        assert_eq!(f.open_backup(t, None, h.clock), Ok(()), "{t:?}");
    }
    let t = Some(mine.as_str());
    assert_eq!(f.open_backup(t, None, h.clock), Err("family:pin:default".into()));
    assert_eq!(f.open_backup(t, Some("5555"), h.clock), Err("family:wrong:0".into()), "a child's does not open it");
    assert_eq!(f.open_backup(t, Some("1234"), h.clock), Ok(()));
    // the restore after the preview does not ask again; another profile and a later moment do
    assert_eq!(f.open_backup(t, None, h.at(599)), Ok(()));
    assert_eq!(f.open_backup(Some(&kids), None, h.clock), Err(format!("family:pin:{}", h.kid)));
    assert!(f.open_backup(t, None, h.at(600)).is_err());
    assert_eq!(f.open_backup(Some(&kids), Some("1234"), h.clock), Ok(()), "a parent's opens a child's");
    // the same count of wrong tries as everywhere
    for _ in 0..4 {
        assert_eq!(f.open_backup(t, Some("0000"), h.at(700)), Err("family:wrong:0".into()));
    }
    assert_eq!(f.open_backup(t, Some("0000"), h.at(700)), Err("family:wrong:30".into()));
    assert_eq!(f.open_backup(t, Some("1234"), h.at(700)), Err("family:wait:30".into()));
    assert_eq!(f.switch(DEFAULT_ID, Some("1234"), NOON, h.at(700)), Err("family:wait:30".into()));
    // locked: the way in closes with it
    assert_eq!(f.open_backup(Some(&kids), Some("1234"), h.at(800)), Ok(()));
    assert!(f.relock() && f.open_backup(Some(&kids), None, h.at(800)).is_err());

    // in its own profile too: the list of games may be hidden there
    assert!(h.open_as(DEFAULT_ID).open_backup(t, None, h.clock).is_err());
    // a profile that is gone and PINs that were reset keep nobody from the data
    profiles::delete(&h.dir, &h.kid).unwrap();
    let f = h.open();
    assert_eq!(f.open_backup(Some(&kids), None, h.clock), Ok(()));
    std::fs::remove_file(h.dir.join("pins.json")).unwrap();
    assert_eq!(h.open().open_backup(t, None, h.clock), Ok(()));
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

/// A file this system takes for a program: an `.exe`, on Linux one without that ending that may be executed.
fn program(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::PermissionsExt;
        let p = dir.join(name);
        std::fs::write(&p, b"MZ").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    }
    #[cfg(not(target_os = "linux"))]
    {
        let p = dir.join(format!("{name}.exe"));
        std::fs::write(&p, b"MZ").unwrap();
        p
    }
}

#[test]
fn a_childs_library_is_ready_and_knows_the_games_added_by_hand() {
    let h = home("adopt");
    let mut mine = library(&h.dir);
    let exe = program(&h.dir, "My Game");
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
fn a_parent_sees_the_week_of_a_child() {
    let h = home("week");
    let mut theirs = library(&profiles::root_of(&h.dir, &h.kid));
    for (id, days, secs) in [("steam:2", 0, 1800), ("steam:1", 6, 3600), ("steam:3", 8, 7200)] {
        theirs.record_session(id, hex_core::Session { start: NOON.utc - days * 86_400 - 7200, secs }).unwrap();
    }
    theirs.flush().unwrap();
    let (f, utc) = (h.open(), hex_store::zone::Zone::new(Vec::new(), 0));
    f.unlock("1234", h.clock).unwrap();
    assert_eq!(f.week(&h.kid, NOON.utc, &utc, h.clock), Err("family:pin".into()));
    f.parent("1234", h.clock).unwrap();
    assert_eq!(f.week(&h.kid, NOON.utc, &utc, h.clock), Ok(Week { minutes: 90, games: vec!["Doom".into(), "Quake".into()], more: false }));
    assert!(f.week(&h.guest(), NOON.utc, &utc, h.clock).is_err());
}

#[test]
fn who_may_give_a_profile_another_name() {
    let h = home("rename");
    let f = h.open();
    f.unlock("1234", h.clock).unwrap();
    f.may_rename(DEFAULT_ID, None, h.clock).unwrap();
    f.may_rename(&h.guest(), None, h.clock).unwrap();
    assert_eq!(f.may_rename(&h.kid, None, h.clock), Err("family:pin".into()));
    f.parent("1234", h.clock).unwrap();
    f.may_rename(&h.kid, None, h.clock).unwrap();
    // from a profile without a PIN the one of a grown-up asks for it
    let g = h.open_as(&h.guest());
    g.unlock("1234", h.clock).unwrap();
    assert_eq!(g.may_rename(DEFAULT_ID, None, h.clock), Err("family:pin".into()));
    assert!(g.may_rename(DEFAULT_ID, Some("0000"), h.clock).is_err());
    g.may_rename(DEFAULT_ID, Some("1234"), h.clock).unwrap();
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
