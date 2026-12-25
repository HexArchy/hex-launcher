use super::*;
use crate::libsync::{run_all, Replica};

const T: i64 = 1_800_000_000_000;
const HOUR: i64 = 3_600_000;

/// A whole PC: library, settings, wishlist, pictures, and a clock that may be wrong.
#[derive(Clone)]
struct Pc {
    dev: String,
    lib: Value,
    set: Settings,
    wish: BTreeMap<String, Value>,
    pics: Pictures,
    rep: Option<Replica>,
    skew: i64,
    groups: Vec<Vec<String>>,
    doubtful: bool,
}
type Folder = BTreeMap<String, Doc>;

impl Pc {
    /// `games`: id and title.
    fn new(dev: &str, games: &[(&str, &str)]) -> Pc {
        let scanned: Obj = games.iter().map(|(id, t)| (id.to_string(), json!({ "title": t }))).collect();
        let lib = json!({ "scanned": scanned, "user": {}, "collections": [], "custom": {}, "artLinks": {} });
        let (set, wish, pics) = (Settings::default(), BTreeMap::new(), Pictures::new());
        Pc { dev: dev.into(), lib, set, wish, pics, rep: None, skew: 0, groups: vec![], doubtful: false }
    }
    fn more(&self) -> More {
        let mut m = More::default();
        settings_out(&self.set, &mut m);
        m.spaces.insert(WISHES.into(), self.wish.clone());
        if self.doubtful {
            m.doubtful = [SETTINGS, PINS, ROWS, WISHES].map(String::from).into();
        }
        m
    }
    fn sync(&mut self, f: &mut Folder, now: i64) {
        let docs: Vec<Doc> = f.values().cloned().collect();
        let mut o = run_all(&self.lib, self.rep.as_ref(), &docs, &self.groups, &self.dev, now + self.skew, &self.more(), &self.pics);
        self.set = settings_in(&self.set, &o.more);
        self.wish = o.more.spaces[WISHES].clone();
        self.doubtful = false;
        o.replica.settle(&self.more());
        f.insert(self.dev.clone(), o.replica.doc.clone());
        self.rep = Some(o.replica);
        if let Some(l) = o.library {
            self.lib = l;
        }
    }
    fn user(&mut self, id: &str, k: &str, v: Value) {
        self.lib["user"][id][k] = v;
    }
    fn get(&self, id: &str, k: &str) -> &Value {
        &self.lib["user"][id][k]
    }
    fn play(&mut self, id: &str, start: i64, secs: u64) {
        let u = &mut self.lib["user"][id];
        u["playtimeSecs"] = (u["playtimeSecs"].as_u64().unwrap_or(0) + secs).into();
        u["lastPlayed"] = u["lastPlayed"].as_i64().unwrap_or(0).max(start).into();
        if u["sessions"].is_null() {
            u["sessions"] = json!([]);
        }
        u["sessions"].as_array_mut().unwrap().push(json!({ "start": start, "secs": secs }));
    }
    fn picture(&mut self, id: &str, field: &str, sha: &str) {
        let file = format!("{sha}.png");
        self.pics.insert(sha.into(), (file.clone(), 1, 1));
        let n = self.lib["userEdits"].as_object().into_iter().flatten().filter_map(|(_, e)| e["n"].as_u64()).max().unwrap_or(0) + 1;
        self.lib["userEdits"][id][field] = json!({ "file": file, "sha": sha });
        self.lib["userEdits"][id]["n"] = n.into();
    }
}

fn round(pcs: &mut [Pc], f: &mut Folder, t: i64) {
    for _ in 0..3 {
        pcs.iter_mut().for_each(|p| p.sync(f, t));
    }
}

#[test]
fn every_setting_says_whether_it_travels() {
    let all = serde_json::to_value(Settings { launcher: Some(hex_core::Source::Steam), wallpaper: Some("x".into()), ..Default::default() }).unwrap();
    let listed: BTreeSet<&str> = SETTINGS_THAT_TRAVEL.iter().chain(&SETTINGS_THAT_STAY).chain(&["homeRows", "homePins"]).copied().collect();
    assert_eq!(
        all.as_object().unwrap().keys().map(String::as_str).collect::<BTreeSet<_>>(),
        listed,
        "put a new setting into one of the lists and into docs/SYNC.md"
    );
    let doc = include_str!("../../../docs/SYNC.md");
    for k in listed {
        assert!(doc.contains(&format!("`{k}`")), "docs/SYNC.md does not say what happens to {k}");
    }
}

#[test]
fn the_second_pc_becomes_like_the_first_and_keeps_what_is_about_itself() {
    let mut f = Folder::new();
    let (mut a, mut b) = (Pc::new("a", &[]), Pc::new("b", &[]));
    a.set = Settings { theme: "black".into(), home_pins: vec!["steam:1".into(), "steam:2".into()], tray: true, text_size: "large".into(), ..a.set };
    a.set.home_rows = serde_json::from_value(json!([{ "id": "recent", "on": false }, { "id": "new", "on": true }])).unwrap();
    a.wish.insert("steam:9".into(), json!({ "title": "W" }));
    b.set = Settings { wallpaper: Some("/w.png".into()), vibration: "off".into(), language: "en".into(), ..b.set };
    b.wish.insert("steam:8".into(), json!({ "title": "V" }));
    round(&mut [a.clone(), b.clone()], &mut Folder::new(), T);
    let mut pcs = [a, b];
    round(&mut pcs, &mut f, T);
    let [a, b] = &pcs;
    assert_eq!((b.set.theme.as_str(), b.set.home_pins.len(), b.set.home_rows.len(), b.set.home_rows[0].on), ("black", 2, 2, false));
    assert_eq!((b.set.tray, b.set.text_size.as_str(), b.set.wallpaper.is_some(), a.set.language.as_str()), (false, "auto", true, "auto"));
    assert_eq!(a.set.vibration, "off", "a choice is worth more than a value nobody chose");
    assert_eq!((a.wish.len(), &a.wish), (2, &b.wish));
    // back to the standard value is a choice as well, once both are together
    pcs[1].set.theme = "dark".into();
    pcs[1].set.home_rows.clear();
    round(&mut pcs, &mut f, T + HOUR);
    assert_eq!((pcs[0].set.theme.as_str(), pcs[0].set.home_rows.len()), ("dark", 0));
}

#[test]
fn joining_never_starts_to_send_titles() {
    let mut f = Folder::new();
    let mut pcs = [Pc::new("a", &[]), Pc::new("b", &[])];
    // on by hand here, off on the one that joins
    pcs[0].sync(&mut f, T);
    pcs[0].set.art_by_title = false;
    pcs[0].sync(&mut f, T + 1);
    pcs[0].set.art_by_title = true;
    pcs[0].sync(&mut f, T + 2);
    pcs[1].set.art_by_title = false;
    round(&mut pcs, &mut f, T + HOUR);
    assert!(pcs.iter().all(|p| !p.set.art_by_title));
    pcs[0].set.art_by_title = true;
    round(&mut pcs, &mut f, T + 2 * HOUR);
    assert!(pcs.iter().all(|p| p.set.art_by_title));
}

#[test]
fn an_update_of_hex_overrules_nobody() {
    // both shared the library for a year with a Hex that knew no settings; b is updated first, a days later
    let mut f = Folder::new();
    let mut pcs = [Pc::new("a", &[]), Pc::new("b", &[])];
    let old = |p: &mut Pc, f: &mut Folder, t: i64| {
        let docs: Vec<Doc> = f.values().cloned().collect();
        let o = crate::libsync::run(&p.lib, p.rep.as_ref(), &docs, &[], &p.dev, t);
        // it writes what it knows and carries the rest
        let mut rep = serde_json::to_value(&o.replica).unwrap();
        rep.as_object_mut().unwrap().remove("more");
        for s in [NAMES, SPLIT, FIRST, JOIN, LOOK] {
            rep["mine"]["spaces"].as_object_mut().unwrap().remove(s);
        }
        f.insert(p.dev.clone(), o.replica.doc);
        p.rep = Some(serde_json::from_value(rep).unwrap());
    };
    pcs.iter_mut().for_each(|p| old(p, &mut f, T));
    pcs[0].set.theme = "black".into();
    pcs[1].set.accent = "grey".into();
    pcs[1].set.home_pins = vec!["steam:1".into()];
    pcs[1].sync(&mut f, T + HOUR);
    old(&mut pcs[0], &mut f, T + 2 * HOUR);
    assert!(f["a"].spaces[SETTINGS].contains_key("accent") && f["a"].spaces.contains_key(PINS), "carried by the older Hex");
    pcs[1].sync(&mut f, T + 3 * HOUR);
    assert_eq!(pcs[1].set.home_pins.len(), 1);
    round(&mut pcs, &mut f, T + 4 * HOUR);
    for p in &pcs {
        assert_eq!((p.set.theme.as_str(), p.set.accent.as_str(), p.set.home_pins.len()), ("black", "grey", 1));
    }
}

#[test]
fn the_name_of_a_game_only_the_steam_family_lends_stays_here() {
    let mut f = Folder::new();
    let mut a = Pc::new("a", &[("steam:1", "Installed and lent"), ("steam:4", "Tried once")]);
    a.lib["scanned"]["steam:1"]["installed"] = true.into();
    let lent = |t: &str| json!({ "title": t, "family": true });
    a.lib["owned"] = json!({ "steam:1": lent("Installed and lent"), "steam:2": lent("Lent"), "steam:3": { "title": "Bought" }, "steam:4": lent("Tried once") });
    for id in ["steam:1", "steam:2", "steam:3", "steam:4"] {
        a.user(id, "favorite", true.into());
    }
    a.sync(&mut f, T);
    let text = serde_json::to_string(&f["a"]).unwrap();
    assert!(text.contains("steam:2"), "the star travels");
    assert!(!text.contains("\"Lent\"") && !text.contains("Tried once") && !text.contains("family"), "{text}");
    assert!(text.contains("Bought") && text.contains("Installed and lent"), "what this PC has goes on as before");
}

#[test]
fn a_setting_this_version_cannot_read_stays_and_is_not_taken_back() {
    let mut f = Folder::new();
    let mut pcs = [Pc::new("a", &[])];
    pcs[0].sync(&mut f, T);
    let newer: Doc =
        serde_json::from_value(json!({ "spaces": { "set": { "theme": [T + 5, "n", "sepia"], "sort": [T + 5, "n", "rating"], "padDeadZone": [T + 5, "n", 900], "mood": [T + 5, "n", 1] } } }))
            .unwrap();
    f.insert("n".into(), newer);
    round(&mut pcs, &mut f, T + 10);
    assert_eq!((pcs[0].set.theme.as_str(), pcs[0].set.pad_dead_zone, pcs[0].set.sort), ("dark", 15, hex_core::SortKey::Recent));
    assert!(pcs[0].set.extra.is_empty());
    let theme = |f: &Folder| f["a"].spaces[SETTINGS]["theme"].2.clone();
    assert_eq!((theme(&f), f["a"].spaces[SETTINGS]["mood"].2.clone()), (json!("sepia"), json!(1)));
    assert_eq!(f["a"].spaces[SETTINGS]["sort"].2, "rating");
    pcs[0].set.theme = "black".into();
    round(&mut pcs, &mut f, T + 20);
    assert_eq!(theme(&f), "black");
}

#[test]
fn damaged_settings_or_an_empty_wishlist_after_a_reset_delete_nothing() {
    let mut f = Folder::new();
    let mut pcs = [Pc::new("a", &[]), Pc::new("b", &[])];
    pcs[0].set.theme = "black".into();
    pcs[0].set.home_pins = vec!["steam:1".into()];
    pcs[0].wish.insert("steam:9".into(), json!({ "title": "W" }));
    round(&mut pcs, &mut f, T);
    (pcs[0].set, pcs[0].doubtful) = (Settings::default(), true);
    pcs[0].wish.clear();
    round(&mut pcs, &mut f, T + HOUR);
    for p in &pcs {
        assert_eq!((p.set.theme.as_str(), p.set.home_pins.len(), p.wish.len()), ("black", 1, 1));
    }
}

#[test]
fn moving_different_pins_on_two_pcs_keeps_both_moves() {
    let mut f = Folder::new();
    let mut pcs = [Pc::new("a", &[]), Pc::new("b", &[])];
    let ids = |s: &str| s.chars().map(|c| format!("x:{c}")).collect::<Vec<_>>();
    let text = |p: &Pc| p.set.home_pins.iter().map(|i| &i[2..]).collect::<String>();
    pcs[0].set.home_pins = ids("abcdef");
    round(&mut pcs, &mut f, T);
    pcs[0].set.home_pins = ids("fabcde"); // the last one first
    pcs[1].set.home_pins = ids("acdebfg"); // b between e and f, g added
    round(&mut pcs, &mut f, T + HOUR);
    assert_eq!((text(&pcs[0]), text(&pcs[1])), ("facdebg".into(), "facdebg".into()));
    let changed = f["a"].spaces[PINS].values().filter(|r| r.0 > T).count();
    assert_eq!(changed, 3, "a move is one change");
    // the same gap again and again
    for i in 0..60 {
        let mut p = pcs[i % 2].set.home_pins.clone();
        let x = p.pop().unwrap();
        p.insert(1, x);
        pcs[i % 2].set.home_pins = p.clone();
        round(&mut pcs, &mut f, T + (2 + i as i64) * HOUR);
        assert_eq!((&pcs[0].set.home_pins, &pcs[1].set.home_pins), (&p, &p), "{i}");
    }
}

#[test]
fn one_game_from_two_stores_is_one_game_on_both_pcs() {
    let mut f = Folder::new();
    let win = Pc::new("win", &[("steam:1", "Hades"), ("steam:2", "Doom"), ("epic:d", "DOOM")]);
    let mac = Pc::new("mac", &[("gog:5", "HADES\u{2122}"), ("gog:7", "Doom")]);
    let mut pcs = [win, mac];
    pcs[0].groups = vec![vec!["steam:2".into(), "epic:d".into()]];
    pcs[0].user("steam:1", "status", "playing".into());
    pcs[0].user("steam:2", "rating", 4.into());
    pcs[0].play("steam:1", 1000, 60);
    pcs[0].lib["userEdits"] = json!({ "steam:1": { "title": "My Hades", "n": 1 } });
    round(&mut pcs, &mut f, T);
    assert_eq!((pcs[1].get("gog:5", "status"), pcs[1].get("gog:7", "rating")), (&json!("playing"), &json!(4)));
    assert_eq!(pcs[1].lib["userEdits"]["gog:5"]["title"], "My Hades");
    assert_eq!(pcs[1].lib["elsewhere"], json!({ "steam:1": "Hades", "steam:2": "Doom" }), "only games somebody did something with");
    assert!(pcs[1].get("gog:5", "playtimeSecs").is_null(), "the time stays with the copy it was played on");
    // and back
    pcs[1].user("gog:5", "status", "done".into());
    round(&mut pcs, &mut f, T + HOUR);
    assert_eq!(pcs[0].get("steam:1", "status"), "done");
    // shown apart on Windows: from then on each has its own, on both
    pcs[0].lib["copyRules"] = json!({ "split": ["epic:d"] });
    pcs[0].user("epic:d", "rating", 1.into());
    pcs[0].user("steam:2", "rating", 5.into());
    pcs[0].groups.clear();
    pcs[1].sync(&mut f, T + 2 * HOUR);
    round(&mut pcs, &mut f, T + 3 * HOUR);
    for p in &pcs {
        assert_eq!((p.get("epic:d", "rating"), p.get("steam:2", "rating")), (&json!(1), &json!(5)), "{}", p.dev);
    }
    assert_eq!(pcs[1].get("gog:7", "rating"), 5);
}

#[test]
fn a_split_made_elsewhere_while_this_pc_still_has_one_tile() {
    let mut f = Folder::new();
    let games = [("steam:2", "Doom"), ("epic:d", "Doom")];
    let mut pcs = [Pc::new("a", &games), Pc::new("b", &games)];
    for p in &mut pcs {
        p.groups = vec![vec!["steam:2".into(), "epic:d".into()]];
    }
    round(&mut pcs, &mut f, T);
    pcs[0].lib["copyRules"] = json!({ "split": ["epic:d"] });
    pcs[0].groups.clear();
    pcs[0].user("epic:d", "status", "done".into());
    pcs[0].sync(&mut f, T + 1);
    pcs[0].user("steam:2", "status", "dropped".into());
    pcs[0].sync(&mut f, T + 2);
    pcs[1].sync(&mut f, T + 3); // its groups are the old ones
    assert_eq!((pcs[1].get("epic:d", "status"), pcs[1].get("steam:2", "status")), (&json!("done"), &json!("dropped")));
    // joined with another game there, taken apart here
    pcs[1].groups.clear();
    pcs[1].lib["copyRules"]["joined"] = json!([[["steam:2"], ["x:9"]]]);
    round(&mut pcs, &mut f, T + HOUR);
    assert_eq!(pcs[0].lib["copyRules"]["joined"], json!([[["steam:2"], ["x:9"]]]));
    pcs[0].lib["copyRules"]["joined"] = json!([]);
    round(&mut pcs, &mut f, T + 2 * HOUR);
    assert_eq!(pcs[1].lib["copyRules"]["joined"], json!([]));
}

#[test]
fn the_newest_choice_of_a_copy_wins_everywhere() {
    let mut f = Folder::new();
    let mut pcs = [Pc::new("a", &[]), Pc::new("b", &[])];
    pcs[0].lib["copyRules"] = json!({ "preferred": { "steam:1": 1, "gog:1": 2, "epic:3": 9 } });
    round(&mut pcs, &mut f, T);
    let order = |p: &Pc| {
        let mut v: Vec<_> = p.lib["copyRules"]["preferred"].as_object().unwrap().iter().map(|(k, n)| (n.as_u64().unwrap(), k.clone())).collect();
        v.sort();
        v.into_iter().map(|x| x.1).collect::<Vec<_>>()
    };
    assert_eq!(order(&pcs[1]), ["steam:1", "gog:1", "epic:3"]);
    pcs[1].lib["copyRules"]["preferred"]["steam:1"] = 10.into();
    round(&mut pcs, &mut f, T + HOUR);
    assert_eq!((order(&pcs[0]), order(&pcs[1])), (vec!["gog:1".into(), "epic:3".into(), "steam:1".into()], order(&pcs[0])));
    pcs[0].lib["copyRules"]["preferred"].as_object_mut().unwrap().remove("steam:1");
    round(&mut pcs, &mut f, T + 2 * HOUR);
    assert_eq!(order(&pcs[1]), ["gog:1", "epic:3"]);
}

#[test]
fn a_picture_waits_for_its_file_and_is_no_deletion_meanwhile() {
    let mut f = Folder::new();
    let mut pcs = [Pc::new("a", &[("steam:1", "Hades")]), Pc::new("b", &[("steam:1", "Hades")])];
    let (one, two) = ("1".repeat(64), "2".repeat(64));
    pcs[0].picture("steam:1", "cover", &one);
    pcs[1].picture("steam:1", "hero", &two);
    round(&mut pcs, &mut f, T);
    assert!(pcs[1].lib["userEdits"]["steam:1"]["cover"].is_null());
    assert_eq!(pictures_named(&f.values().collect::<Vec<_>>()).len(), 2);
    for p in &mut pcs {
        for h in [&one, &two] {
            p.pics.insert(h.clone(), (format!("{h}.png"), 5, 5));
        }
    }
    round(&mut pcs, &mut f, T + HOUR);
    for p in &pcs {
        let e = &p.lib["userEdits"]["steam:1"];
        assert_eq!((&e["cover"]["sha"], &e["hero"]["sha"]), (&json!(one), &json!(two)));
    }
    // a file that is gone from the disk is no deletion either, a reset is one
    pcs[0].lib["userEdits"]["steam:1"]["cover"].as_object_mut().unwrap().remove("sha");
    pcs[1].lib["userEdits"]["steam:1"].as_object_mut().unwrap().remove("hero");
    round(&mut pcs, &mut f, T + 2 * HOUR);
    assert!(pcs[1].lib["userEdits"]["steam:1"]["cover"].is_object());
    assert!(pcs.iter().all(|p| p.lib["userEdits"]["steam:1"]["hero"].is_null()));
}

#[test]
fn hostile_words_about_copies_and_looks_change_nothing() {
    let mut p = Pc::new("a", &[("steam:1", "Hades")]);
    p.lib["copyRules"] = json!({ "split": ["steam:1"] });
    let bad: Doc = serde_json::from_value(json!({ "spaces": {
        "split": { "nocolon": [5, "x", true], "steam:2": [5, "x", "yes"] },
        "join": { "steam:1": [5, "x", [["steam:1"]]], "steam:3": [5, "x", { "a": 1 }], "steam:4": [5, "x", [["steam:4"], ["bad"]]] },
        "look": { "steam:1|title": [5, "x", "a\u{7}b"], "steam:1|cover": [5, "x", { "h": "..\\x" }], "nopipe": [5, "x", "T"], "steam:1|file": [5, "x", "T"] },
        "names": { "steam:7": [5, "x", 5] }, "pins": { "nocolon": [5, "x", { "p": 1 }], "steam:5": [5, "x", 7] }, "rows": { "r": [5, "x", { "p": "a" }] },
    } }))
    .unwrap();
    let before = p.lib.clone();
    p.sync(&mut Folder::from([("x".into(), bad)]), T);
    assert_eq!(
        (&p.lib["copyRules"]["split"], &p.lib["copyRules"]["joined"], &p.lib["userEdits"], &p.lib["elsewhere"]),
        (&before["copyRules"]["split"], &json!([]), &Value::Null, &Value::Null)
    );
    assert_eq!((p.set.home_pins, p.set.home_rows.len()), (vec!["steam:5".to_string()], 0));
}

struct Rng(u64);
impl Rng {
    fn next(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % n
    }
    fn pick<'a, T>(&mut self, v: &'a [T]) -> &'a T {
        &v[self.next(v.len() as u64) as usize]
    }
}

/// Random days on three PCs: clocks wrong by up to two weeks, each offline for long stretches, old copies of files coming back, files
/// of others not arriving, a write of the library that is lost, settings that are reset. In the end all three are the same, what was
/// made and never removed is there, and every minute counts once.
#[test]
fn three_pcs_with_everything_agree_and_lose_nothing() {
    for seed in 0..300 {
        let mut r = Rng(seed);
        let games: [&[(&str, &str)]; 3] = [
            &[("steam:0", "Zero"), ("gog:0", "Zero"), ("steam:2", "Two")],
            &[("gog:0", "Zero"), ("epic:2", "Two")],
            &[("steam:0", "Zero"), ("steam:3", "Three")],
        ];
        let mut pcs: Vec<Pc> = games.iter().zip(["a", "b", "c"]).map(|(g, d)| Pc::new(d, g)).collect();
        for p in &mut pcs {
            p.skew = r.next(28 * 24) as i64 * HOUR - 14 * 24 * HOUR;
        }
        pcs[0].groups = vec![vec!["gog:0".into(), "steam:0".into()]];
        let (mut folder, mut stale) = (Folder::new(), Folder::new());
        let mut played: BTreeMap<String, u64> = BTreeMap::new();
        let mut removed: BTreeSet<String> = BTreeSet::new();
        let mut made: BTreeSet<String> = BTreeSet::new();
        for step in 0..120i64 {
            let now = T + step * HOUR;
            let i = r.next(3) as usize;
            let id = r.pick(games[i]).0;
            let thing = format!("steam:{}", 100 + r.next(12));
            let p = &mut pcs[i];
            match r.next(16) {
                0 => p.user(id, "status", r.pick(&[json!("done"), json!("playing"), Value::Null]).clone()),
                1 => p.user(id, "note", format!("note {step}").into()),
                2 => {
                    p.play(id, 1_700_000_000 + step * 100 + i as i64, 30);
                    *played.entry(id.into()).or_default() += 30;
                }
                3 | 4 => {
                    if !p.set.home_pins.contains(&thing) {
                        let at = r.next(p.set.home_pins.len() as u64 + 1) as usize;
                        made.insert(format!("pin {thing}"));
                        p.set.home_pins.insert(at, thing);
                    }
                }
                5 if !p.set.home_pins.is_empty() => {
                    let x = r.next(p.set.home_pins.len() as u64) as usize;
                    let gone = p.set.home_pins.remove(x);
                    if r.next(2) == 0 {
                        p.set.home_pins.push(gone); // moved
                    } else {
                        removed.insert(format!("pin {gone}"));
                    }
                }
                6 => {
                    made.insert(format!("wish {thing}"));
                    p.wish.entry(thing).or_insert_with(|| json!({ "title": "W" }));
                }
                7 => {
                    if p.wish.remove(&thing).is_some() {
                        removed.insert(format!("wish {thing}"));
                    }
                }
                8 => p.set.theme = r.pick(&["dark", "black", "graphite"]).to_string(),
                9 => p.lib["userEdits"][id] = json!({ "title": format!("Name {step}"), "n": step }),
                10 => stale = folder.clone(),
                11 => folder.extend(stale.iter().map(|(k, v)| (format!("{k} (conflicted copy)"), v.clone()))),
                12 if p.rep.is_some() => {
                    // the replica is saved, the library is not, and the folder is not reached
                    let (old, mut away) = (p.lib.clone(), folder.clone());
                    p.sync(&mut away, now);
                    p.lib = old;
                }
                13 if p.rep.is_some() => {
                    p.sync(&mut folder, now); // what is not told yet cannot come back
                    (p.set, p.doubtful) = (Settings::default(), true);
                    p.wish.clear();
                }
                _ => {
                    // one file has not arrived yet
                    let mut seen = folder.clone();
                    let late = r.pick(&["a", "b", "c", "none"]).to_string();
                    let kept = (late != p.dev).then(|| seen.remove(&late)).flatten();
                    p.sync(&mut seen, now);
                    seen.extend(kept.map(|d| (late, d)));
                    folder = seen;
                }
            }
        }
        round(&mut pcs, &mut folder, T + 200 * HOUR);
        round(&mut pcs, &mut folder, T + 201 * HOUR);
        let last = pcs[0].clone();
        for p in &pcs {
            assert_eq!((&p.set.home_pins, &p.set.theme, &p.wish), (&last.set.home_pins, &last.set.theme, &last.wish), "seed {seed} {}", p.dev);
            for m in made.difference(&removed) {
                let (kind, id) = m.split_once(' ').unwrap();
                assert!(if kind == "pin" { p.set.home_pins.iter().any(|x| x == id) } else { p.wish.contains_key(id) }, "seed {seed}: {m} is lost on {}", p.dev);
            }
            for (id, secs) in &played {
                assert_eq!(p.get(id, "playtimeSecs").as_u64(), Some(*secs), "seed {seed} {id} on {}", p.dev);
            }
            for (id, twin) in [("gog:0", "steam:0"), ("epic:2", "steam:2")] {
                for k in ["status", "note"] {
                    let set = |v: &Value| Some(v.clone()).filter(|v| !is_blank(v));
                    assert_eq!(set(p.get(id, k)), set(last.get(twin, k)), "seed {seed} {id} {k} on {}", p.dev);
                }
                assert_eq!(p.lib["userEdits"][id]["title"], last.lib["userEdits"][twin]["title"], "seed {seed} {id} on {}", p.dev);
            }
            // and it stays quiet
            let (mut q, mut f) = (p.clone(), folder.clone());
            q.sync(&mut f, T + 300 * HOUR);
            assert_eq!((&q.lib, &q.set, &q.wish, &f), (&p.lib, &p.set, &p.wish, &folder), "seed {seed}: a run without news changes something");
        }
    }
}

/// The folder is open to whoever shares it: a small file must not become a library that does not fit into memory. Without the limits this
/// one becomes 6 MB; keep it that small, a file of 1.3 MB took 15 GB.
#[test]
fn a_hostile_file_does_not_blow_up() {
    let mut names = Obj::new();
    for i in 0..300 {
        names.insert(format!("steam:{i}"), json!([T, "ffff", "Quake"]));
    }
    let long = json!({ "games": { "steam:0": { "f": { "note": [T, "ffff", "n".repeat(20_000)] } } }, "spaces": { "names": names } });
    let huge = json!({ "games": { "steam:7": { "f": { "note": [T, "ffff", "n".repeat(100_000)], "rating": [T, "ffff", 4] } } } });
    let size = |v: &Value| v.to_string().len();
    let mut f = Folder::from([("x".to_string(), serde_json::from_value(long).unwrap()), ("y".to_string(), serde_json::from_value(huge).unwrap())]);
    let mut a = Pc::new("aaaa", &[("gog:1", "Quake")]);
    a.user("gog:1", "favorite", true.into());
    a.sync(&mut f, T);
    let now = size(&serde_json::to_value(&a.rep.as_ref().unwrap().doc).unwrap());
    assert!(now < 1_000_000, "{now} bytes");
    assert_eq!(a.rep.as_ref().unwrap().doc.spaces["names"].len(), 301, "the names themselves stay");
    assert_eq!(a.get("gog:1", "favorite"), &json!(true));
}

/// Numbers from another file are not trusted to fit.
#[test]
fn hostile_numbers_and_titles() {
    let doc = json!({ "spaces": {
        "pins": { "steam:1": [T, "ffff", { "p": i64::MIN, "v": null }], "steam:2": [T, "ffff", { "p": i64::MAX, "v": null }] },
        "col": { "rpg": [T, "ffff", { "n": "RPG", "g": i64::MAX }] },
        "custom": { "custom:1": [T, "ffff", { "title": "Two\nlines", "uri": "steam://run/1" }], "custom:2": [T, "ffff", { "title": "Fine", "uri": "steam://run/1" }] },
    } });
    let mut f = Folder::from([("x".to_string(), serde_json::from_value(doc).unwrap())]);
    let mut a = Pc::new("aaaa", &[("steam:1", "One"), ("steam:2", "Two"), ("steam:3", "Three")]);
    a.sync(&mut f, T);
    a.set.home_pins.insert(1, "steam:3".into());
    a.user("steam:1", "collections", json!(["RPG"]));
    a.sync(&mut f, T + HOUR);
    a.sync(&mut f, T + 2 * HOUR);
    assert_eq!(a.set.home_pins, ["steam:1", "steam:3", "steam:2"]);
    assert!(a.lib["custom"].get("custom:1").is_none() && a.lib["custom"].get("custom:2").is_some());
}
