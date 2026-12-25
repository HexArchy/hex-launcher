//! Pairs of made-up PCs with a cloud between them that is late, cuts files off and makes conflict copies. Only temporary folders.

use super::line::Step;
use super::shelf::{FolderShelf, Open, RawHead};
use super::spots::{spots, Family, NoFit};
use super::*;
use crate::saves::paths::Folders;
use crate::saves::tests::link;
use crate::saves::{no_fault, Manifest, Outcome, Step as At};
use hex_platform::clouds::FixedClouds;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

const GAME: &str = "gog:42";
const T: i64 = 1_800_000_000;
const PLACE: &str = r"%USERPROFILE%\Documents\Game\";

type Tree = BTreeMap<String, String>;

fn tree(dir: &Path) -> Tree {
    fn walk(root: &Path, d: &Path, out: &mut Tree) {
        for e in fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(root, &p, out);
            } else {
                out.insert(p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"), fs::read_to_string(&p).unwrap());
            }
        }
    }
    let mut m = BTreeMap::new();
    walk(dir, dir, &mut m);
    m
}

struct World {
    top: PathBuf,
    ids: Cell<u64>,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.top);
    }
}

struct Pc<'a> {
    w: &'a World,
    device: String,
    home: PathBuf,
    dir: PathBuf,
    /// This PC's copy of the shared folder.
    folder: PathBuf,
    store: SaveStore,
    guard: Guard,
    spots: Vec<Spot>,
    rec: RefCell<Rec>,
    /// Steps on the disk until the power fails.
    power: Cell<Option<u32>>,
    running: Cell<bool>,
}

fn world() -> World {
    static N: AtomicU32 = AtomicU32::new(0);
    let top = std::env::temp_dir().join(format!("hex-test-travel-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let _ = fs::remove_dir_all(&top);
    fs::create_dir_all(&top).unwrap();
    World { top: fs::canonicalize(&top).unwrap(), ids: Cell::new(1) }
}

fn folders(home: &Path) -> Folders {
    let mut f = Folders { user_ids: vec!["76561190000000001".into(), "39734273".into()], ..Default::default() };
    f.add_profile(home, vec![], vec![], vec![], vec![]);
    f
}

impl World {
    fn pc(&self, n: u8) -> Pc<'_> {
        let home = self.top.join(format!("pc{n}")).join("people").join("me");
        for d in ["Documents", "Saved Games", "AppData/Roaming", "AppData/Local", "AppData/LocalLow"] {
            fs::create_dir_all(home.join(d)).unwrap();
        }
        let folder = self.top.join(format!("cloud{n}"));
        fs::create_dir_all(&folder).unwrap();
        let f = folders(&home);
        let guard = Guard { shared: f.all().cloned().collect(), programs: vec![], forbidden: vec![self.top.join(format!("pc{n}")).join("hex")] };
        Pc {
            w: self,
            device: format!("{n:016x}"),
            dir: hex_platform::files::plain(&home.join("Documents").join("Game")),
            store: SaveStore::new(self.top.join(format!("pc{n}")).join("hex").join("save-backups")),
            spots: spots(&[PLACE], &f).unwrap().1,
            folder,
            home,
            guard,
            rec: RefCell::default(),
            power: Cell::new(None),
            running: Cell::new(false),
        }
    }
}

impl Pc<'_> {
    fn with<T>(&self, f: impl FnOnce(&Kit, &mut Rec) -> Result<T>) -> Result<T> {
        let clouds = FixedClouds::default();
        self.with_shelf(&FolderShelf { cover: &Open, folder: self.folder.clone(), clouds: &clouds }, f)
    }

    fn with_shelf<T>(&self, shelf: &dyn Shelf, f: impl FnOnce(&Kit, &mut Rec) -> Result<T>) -> Result<T> {
        let dead = || self.power.get() == Some(0);
        let fault = |_: At, _: &Path| {
            if let Some(n) = self.power.get() {
                self.power.set(Some(n.saturating_sub(1)));
            }
            if dead() {
                Err(io::Error::other("no power"))
            } else {
                Ok(())
            }
        };
        let may_write = || !self.running.get();
        let env = Env { free: &|_| Some(u64::MAX), may_write: &may_write, away: &|_| false, fault: &fault };
        let uid = || {
            self.w.ids.set(self.w.ids.get() + 1);
            // no order in them
            state::hex(&<sha2::Sha256 as sha2::Digest>::digest(self.w.ids.get().to_string())[..16])
        };
        let save = |r: &Rec| {
            if dead() {
                return Err(SaveError::Io("no power".into()));
            }
            *self.rec.borrow_mut() = serde_json::from_str(&serde_json::to_string(r).unwrap()).unwrap();
            Ok(())
        };
        let mut rec = self.rec.borrow().clone();
        let kit = Kit {
            store: &self.store,
            shelf,
            guard: &self.guard,
            env: &env,
            game_id: GAME,
            title: "Game",
            device: &self.device,
            label: &format!("PC-{}", self.device.trim_start_matches('0')),
            spots: &self.spots,
            now: T,
            uid: &uid,
            save: &save,
        };
        f(&kit, &mut rec)
    }

    fn look(&self) -> Look {
        self.with(|k, r| k.look(r)).unwrap()
    }
    fn take(&self) {
        assert!(matches!(self.look(), Look::Take { .. }), "{:?}", self.look());
        assert!(self.with(|k, r| k.take(r)).unwrap());
    }
    fn send(&self) -> bool {
        self.with(|k, r| k.send(r)).unwrap()
    }
    fn waive(&self) {
        self.with(|k, r| k.waive(r)).unwrap();
    }
    fn ask(&self) -> ([Card; 2], String) {
        match self.look() {
            Look::Ask { cards, token } => (cards, token),
            l => panic!("{l:?}"),
        }
    }
    fn choose(&self, second: bool) {
        let (_, token) = self.ask();
        assert!(self.with(|k, r| k.choose(r, &token, second)).unwrap());
    }
    fn write(&self, name: &str, text: &str) {
        let p = join(&self.dir, name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }
    /// Plays for `secs` and sends it.
    fn play(&self, text: &str, secs: u64) {
        self.write("a.sav", text);
        self.rec.borrow_mut().secs += secs;
        assert!(self.send());
    }
    fn tree(&self) -> Tree {
        tree(&self.dir)
    }
    fn a(&self) -> String {
        self.tree().get("a.sav").cloned().unwrap_or_default()
    }
    fn own(&self) -> PathBuf {
        self.folder.join("Hex Launcher").join("Saves").join(format!("{}-{}", state::game_key(GAME), self.device))
    }
    /// What the backups of a kind hold, the newest first.
    fn copies(&self, kind: Kind) -> Vec<Tree> {
        let of = |m: &Manifest| tree(&self.store.game_dir(GAME).join(&m.id).join("data").join("0"));
        self.store.backups(GAME).iter().filter(|m| m.kind == kind && self.store.verify(GAME, &m.id)).map(of).collect()
    }
    /// The cloud brings everything of this PC to the other.
    fn to(&self, o: &Pc) {
        let (from, to) = (self.own(), o.folder.join(self.own().strip_prefix(&self.folder).unwrap()));
        fs::create_dir_all(&to).unwrap();
        let names = |d: &Path| fs::read_dir(d).unwrap().flatten().map(|e| e.file_name()).collect::<Vec<_>>();
        for n in names(&from) {
            fs::copy(from.join(&n), to.join(&n)).unwrap();
        }
        names(&to).iter().filter(|n| !from.join(n).exists()).for_each(|n| fs::remove_file(to.join(n)).unwrap());
    }
}

fn both(a: &Pc, b: &Pc) {
    a.to(b);
    b.to(a);
}

#[test]
fn progress_goes_there_and_back() {
    let w = world();
    let (a, b) = (w.pc(1), w.pc(2));
    a.write("slots/1.sav", "big and never changed");
    a.play("one", 3600);
    assert_eq!(a.look(), Look::Go);
    a.to(&b);
    assert_eq!(b.look(), Look::Take { label: "PC-1".into() });
    assert!(b.tree().is_empty(), "a look changes nothing");
    b.take();
    assert_eq!(b.tree(), a.tree());
    assert_eq!((b.look(), b.send()), (Look::Go, false), "the other PC has it already");
    assert!(b.store.backups(GAME).is_empty(), "nothing was here, and what came is no backup");

    let big = fs::read_dir(a.own()).unwrap().flatten().map(|e| e.path()).find(|p| fs::read_to_string(p).is_ok_and(|t| t.starts_with("big"))).unwrap();
    let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1000);
    fs::File::options().write(true).open(&big).unwrap().set_modified(old).unwrap();
    a.play("two", 60);
    assert_eq!(fs::metadata(&big).unwrap().modified().unwrap(), old, "an unchanged file is not written again");

    b.play("three", 60);
    assert!(matches!(b.look(), Look::Go), "nothing of a has come yet");
    both(&a, &b);
    let (cards, _) = b.ask();
    assert_eq!((cards[0].here, cards[0].secs, cards[1].secs, cards[1].label.as_str()), (true, 60, 60, "PC-1"), "played since they were the same");
    // of the files in the folder nothing names the game or a folder
    let text = fs::read_to_string(a.own().join("state.json")).unwrap();
    assert!(!text.contains(GAME) && !text.contains("people") && !text.contains(&a.w.top.to_string_lossy().into_owned()));
}

#[test]
fn a_month_apart_is_no_question_when_only_one_played() {
    let w = world();
    let (a, b) = (w.pc(1), w.pc(2));
    a.play("0", 1);
    a.to(&b);
    b.take();
    for n in 1..=60 {
        a.play(&n.to_string(), 1);
    }
    a.to(&b);
    b.take();
    assert_eq!((b.a(), b.copies(Kind::Before).len()), ("60".into(), 1));
    assert!(fs::read_dir(a.own()).unwrap().count() <= 1 + KEEP_STATES, "only the last few stay");
    b.play("61", 1);
    b.to(&a);
    a.take();
    assert_eq!(a.a(), "61");
}

#[test]
fn both_played_and_the_answer_counts_for_both() {
    let w = world();
    let (a, b) = (w.pc(1), w.pc(2));
    a.play("same", 10);
    a.to(&b);
    b.take();
    a.play("mine", 20);
    b.play("yours", 30);
    both(&a, &b);
    let (cards, token) = a.ask();
    assert_eq!((cards[0].secs, cards[1].secs, cards[0].bytes, cards[1].bytes), (20, 30, 4, 5));
    assert!(!a.with(|k, r| k.choose(r, "another question", true)).unwrap(), "an answer to something else changes nothing");
    assert!(!a.with(|k, r| k.take(r)).unwrap());
    assert_eq!(a.a(), "mine");
    assert!(a.with(|k, r| k.choose(r, &token, true)).unwrap());
    assert_eq!((a.a(), a.copies(Kind::Choice)[0]["a.sav"].as_str()), ("yours".into(), "mine"));
    assert_eq!(a.look(), Look::Go);
    assert!(a.send(), "the answer is told");
    a.to(&b);
    assert_eq!(b.look(), Look::Go);

    // and the other way round: what stays here wins, the other side is kept here and there
    a.play("left", 1);
    b.play("right", 1);
    both(&a, &b);
    a.choose(false);
    assert_eq!((a.a(), a.copies(Kind::Choice)[0]["a.sav"].as_str()), ("left".into(), "right"));
    a.send();
    a.to(&b);
    b.take();
    assert_eq!((b.a(), b.copies(Kind::Choice)[0]["a.sav"].as_str()), ("left".into(), "right"), "it lost, so it is kept as such");
}

#[test]
fn two_different_answers_at_once_are_a_new_question() {
    let w = world();
    let (a, b) = (w.pc(1), w.pc(2));
    a.play("a", 1);
    b.play("b", 1);
    both(&a, &b);
    a.choose(false);
    b.choose(false);
    a.send();
    b.send();
    both(&a, &b);
    b.choose(true);
    b.send();
    both(&a, &b);
    assert_eq!((a.look(), a.a(), b.a()), (Look::Go, "a".into(), "a".into()));
    // the same answer is none
    a.play("a2", 1);
    b.play("b2", 1);
    both(&a, &b);
    a.choose(true);
    b.choose(false);
    a.send();
    b.send();
    both(&a, &b);
    assert_eq!((a.look(), b.look(), a.a()), (Look::Go, Look::Go, "b2".into()));
}

#[test]
fn a_deleted_game_deletes_nothing_elsewhere() {
    let w = world();
    let (a, b) = (w.pc(1), w.pc(2));
    a.play("hours", 100);
    a.to(&b);
    b.take();
    fs::remove_dir_all(&a.dir).unwrap();
    assert!(!a.send());
    a.to(&b);
    assert_eq!((b.look(), b.a()), (Look::Go, "hours".into()));
    // installed again: it may have been on purpose
    let (cards, _) = a.ask();
    assert_eq!((cards[0].bytes, cards[0].at, cards[1].bytes), (0, None, 5));
    a.choose(true);
    assert_eq!(a.a(), "hours");
    // on purpose
    fs::remove_dir_all(&a.dir).unwrap();
    a.choose(false);
    assert_eq!((a.look(), a.tree().len()), (Look::Go, 0));
    assert_eq!(a.copies(Kind::Choice)[0]["a.sav"], "hours");
}

#[test]
fn a_new_beginning_after_a_deletion_is_not_taken_unasked() {
    let w = world();
    let (a, b) = (w.pc(1), w.pc(2));
    a.write("b.sav", "x");
    a.play("a hundred hours", 100);
    a.to(&b);
    b.take();
    // the folder was away when the emptied game was started
    fs::remove_dir_all(&a.dir).unwrap();
    let away = a.folder.with_extension("away");
    fs::rename(&a.folder, &away).unwrap();
    assert!(a.with(|k, r| k.look(r)).is_err());
    fs::rename(&away, &a.folder).unwrap();
    a.write("a.sav", "new");
    a.rec.borrow_mut().owed = true;
    assert!(!a.send(), "the hundred hours of this PC still lie there, perhaps nowhere else");
    a.to(&b);
    assert_eq!((b.look(), b.a()), (Look::Go, "a hundred hours".into()));
    a.choose(false);
    assert_eq!((a.a(), a.copies(Kind::Choice)[0]["a.sav"].as_str()), ("new".into(), "a hundred hours"));
    assert!(a.send());
    a.to(&b);
    b.ask();
    assert_eq!(b.a(), "a hundred hours");

    // the same without a look in between: then it is the size that tells
    let w = world();
    let (a, b) = (w.pc(1), w.pc(2));
    a.write("b.sav", "x");
    a.play("a hundred hours", 100);
    a.to(&b);
    b.take();
    fs::remove_dir_all(&a.dir).unwrap();
    a.play("new", 1);
    a.to(&b);
    b.ask();
}

#[test]
fn what_has_not_arrived_is_said_and_can_be_started_without() {
    let w = world();
    let (a, b) = (w.pc(1), w.pc(2));
    a.play("one", 1);
    a.to(&b);
    b.take();
    a.play("two", 1);
    a.to(&b);
    let there = b.folder.join(a.own().strip_prefix(&a.folder).unwrap());
    let sum = state::hex(&<sha2::Sha256 as sha2::Digest>::digest("two"));
    let wait = |why| Look::Wait { why, label: "PC-1".into() };
    for cut in ["", "t"] {
        fs::write(there.join(&sum), cut).unwrap();
        assert_eq!(b.look(), wait("notYet"));
    }
    // the right size, but not the content: found when it is copied, and nothing here was touched
    fs::write(there.join(&sum), "tw?").unwrap();
    assert_eq!(b.look(), Look::Take { label: "PC-1".into() });
    assert_eq!(b.with(|k, r| k.take(r)), Err(SaveError::Unfit("notYet")));
    assert_eq!((b.a(), b.store.backups(GAME).len()), ("one".into(), 0));

    fs::remove_file(there.join(&sum)).unwrap();
    assert_eq!(b.look(), wait("notYet"));
    b.waive();
    assert_eq!(b.look(), Look::Go);
    b.play("two b", 1);
    a.to(&b);
    b.ask();

    // a word that is cut off
    let b = w.pc(3);
    a.to(&b);
    let there = b.folder.join(a.own().strip_prefix(&a.folder).unwrap()).join("state.json");
    let all = fs::read(&there).unwrap();
    fs::write(&there, &all[..all.len() / 2]).unwrap();
    assert!(matches!(b.look(), Look::Wait { why: "notYet", .. }));
    b.waive();
    assert_eq!(b.look(), Look::Go);
    fs::write(&there, &all).unwrap();
    b.take();
}

#[test]
fn copies_the_cloud_makes_are_only_more_words() {
    let w = world();
    let (a, b) = (w.pc(1), w.pc(2));
    a.play("one", 1);
    a.to(&b);
    let there = b.folder.join(a.own().strip_prefix(&a.folder).unwrap());
    let old = fs::read(there.join("state.json")).unwrap();
    b.take();
    a.play("two", 1);
    a.to(&b);
    for n in ["state (1).json", "state-LAPTOP.json", "state (Anna's conflicted copy 2026-12-01).json", "State.sync-conflict-20261201-101500-ABCDEF7.json"] {
        fs::write(there.join(n), &old).unwrap();
    }
    fs::write(there.join("state 2.json"), "{").unwrap();
    b.take();
    assert_eq!((b.look(), b.a()), (Look::Go, "two".into()));

    // two PCs made the folder at the same moment
    let c = w.pc(3);
    a.to(&c);
    fs::rename(c.folder.join("Hex Launcher"), c.folder.join("Hex Launcher 2")).unwrap();
    fs::rename(c.folder.join("Hex Launcher 2").join("Saves"), c.folder.join("Hex Launcher 2").join("Saves (1)")).unwrap();
    c.take();
    assert_eq!(c.a(), "two");
}

#[test]
fn an_older_backup_restored_on_one_pc_is_a_step_forward() {
    let w = world();
    let (a, b, c) = (w.pc(1), w.pc(2), w.pc(3));
    a.play("one", 1);
    a.to(&c);
    c.take();
    let locs = [Loc::folder(&a.dir)];
    let env = Env { free: &|_| None, may_write: &|| true, away: &|_| false, fault: &no_fault };
    let req = Request { game_id: GAME, title: "Game", kind: Kind::Manual, locs: &locs, keep: 5, allow_large: false };
    let Outcome::Done(m) = a.store.backup(&req, &a.guard, &env).unwrap() else { panic!() };
    a.play("two", 1);
    a.to(&b);
    b.take();
    a.store.restore(GAME, &m.id, &a.guard, &env).unwrap();
    assert_eq!(a.look(), Look::Go);
    assert!(a.send(), "the content is an old one, the state is new");
    a.to(&b);
    b.take();
    assert_eq!((b.a(), b.copies(Kind::Before)[0]["a.sav"].as_str()), ("one".into(), "two"));
    // a PC that never left the first state has the same files, and does not bring the second one back
    a.to(&c);
    assert_eq!(c.look(), Look::Go);
    c.play("three", 1);
    c.to(&a);
    a.take();
    assert_eq!(a.a(), "three");
}

#[test]
fn hex_put_back_from_an_old_copy_asks_at_worst() {
    let w = world();
    let (a, b) = (w.pc(1), w.pc(2));
    a.play("one", 1);
    let old = a.rec.borrow().clone();
    a.play("two", 1);
    a.to(&b);
    b.take();
    *a.rec.borrow_mut() = old;
    a.write("a.sav", "three");
    a.ask();
    assert_eq!(a.a(), "three");
    // without any memory the files are known by their content
    *a.rec.borrow_mut() = Rec::default();
    a.write("a.sav", "two");
    assert_eq!(a.look(), Look::Go);
    b.play("four", 1);
    b.to(&a);
    a.take();
}

/// The disk of a PC was put back from an old image: what it sent since is in the folder alone, and must not be written over by the old state.
#[test]
fn an_old_image_of_this_pc_does_not_replace_what_it_sent_since() {
    for played in [false, true] {
        let w = world();
        let a = w.pc(1);
        a.play("one", 1);
        let old = a.rec.borrow().clone();
        a.play("two", 1);
        *a.rec.borrow_mut() = old;
        a.write("a.sav", if played { "three" } else { "one" });
        // what the round in the background does
        assert!(a.with(|k, r| k.fetch_ahead(r)).unwrap());
        for _ in 0..2 {
            let sent = a.with(|k, r| {
                r.owed = true;
                k.send(r)
            });
            assert_eq!(sent, Ok(false));
        }
        if played {
            a.choose(false);
            assert_eq!((a.a(), a.copies(Kind::Choice)[0]["a.sav"].as_str()), ("three".into(), "two"));
        } else {
            a.take();
            assert_eq!(a.a(), "two");
        }
        a.with(|k, r| {
            r.owed = true;
            k.send(r)
        })
        .unwrap();
        assert!(!a.with(|k, r| k.fetch_ahead(r)).unwrap() && a.look() == Look::Go);
    }
}

/// The same while the cloud program has only the name of the newer file yet.
#[test]
fn nothing_is_sent_over_a_file_of_this_pc_that_is_on_its_way() {
    let w = world();
    let a = w.pc(1);
    a.play("one", 1);
    // what macOS puts in place of a file that only the cloud has
    let (head, stub) = (a.own().join("state.json"), a.own().join(".state.json.icloud"));
    fs::rename(&head, &stub).unwrap();
    a.write("a.sav", "two");
    let send = || {
        a.with(|k, r| {
            r.owed = true;
            k.send(r)
        })
    };
    assert_eq!(send(), Ok(false));
    assert!(a.rec.borrow().owed);
    fs::rename(&stub, &head).unwrap();
    assert_eq!(send(), Ok(true));
}

#[test]
fn nothing_happens_while_the_game_runs() {
    let w = world();
    let (a, b) = (w.pc(1), w.pc(2));
    a.play("one", 1);
    a.to(&b);
    b.running.set(true);
    assert_eq!(b.with(|k, r| k.look(r)), Err(SaveError::Running));
    assert_eq!(b.with(|k, r| k.take(r)), Err(SaveError::Running));
    assert!(b.tree().is_empty());
}

// ---- input from outside

/// A state of a stranger's PC, well formed except for what the test does to it.
fn forge(b: &Pc, change: impl FnOnce(&mut State, &Path)) {
    let device = "ffffffffffffffff";
    let dir = b.folder.join("Hex Launcher").join("Saves").join(format!("{}-{device}", state::game_key(GAME)));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let sum = state::hex(&<sha2::Sha256 as sha2::Digest>::digest("evil"));
    fs::write(dir.join(&sum), "evil").unwrap();
    let mut s = State {
        line: Line { uid: "e".repeat(32), ..Default::default() },
        at: T,
        places: vec![PlaceRec { key: PLACE.to_lowercase().trim_end_matches('\\').into(), file: false }],
        files: vec![FileRec { loc: 0, path: "a.sav".into(), size: 4, mtime_ms: i64::MAX, sha256: sum }],
        bytes: 0,
    };
    change(&mut s, &dir);
    s.line.hash = state::content(&s.places, &s.files);
    fs::write(dir.join("state.json"), state::write(GAME, &Head { device: device.into(), label: "x\n".repeat(90), state: s }).unwrap()).unwrap();
}

#[test]
fn a_hostile_state_writes_nothing() {
    let began = std::time::Instant::now();
    let w = world();
    let b = w.pc(2);
    // the forgery itself works, else the rest would prove nothing
    forge(&b, |_, _| {});
    b.take();
    assert_eq!(b.a(), "evil");
    fs::remove_dir_all(&b.dir).unwrap();
    *b.rec.borrow_mut() = Rec::default();

    let before = tree(&b.home);
    let long = "x".repeat(500);
    let paths = [
        "../x.sav",
        "..",
        "/etc/x",
        "C:/x",
        "C:x",
        "a\\..\\..\\x",
        "sub/../../x",
        "a.sav:stream",
        "NUL",
        "con.txt",
        "x.",
        "x ",
        "a//b",
        "",
        "./a",
        "a\u{0}b",
        long.as_str(),
        ".hex-restore-1-0/new/x",
        "run.exe",
        "x/LIB.DLL",
        "a.lnk",
        "start.bat",
        "lib.so.1",
        "desktop.ini",
        "tool.app/x",
        "x.ps1",
        "x.msc",
        "x.library-ms",
        "x.terminal",
    ];
    for p in paths {
        forge(&b, |s, _| s.files[0].path = p.into());
        assert!(matches!(b.look(), Look::Wait { .. }), "{p:?}: {:?}", b.look());
        assert_eq!(b.with(|k, r| k.take(r)), Ok(false), "{p:?}");
    }
    let twice = |s: &mut State, p: &str| s.files.push(FileRec { path: p.into(), ..s.files[0].clone() });
    type Change = Box<dyn Fn(&mut State, &Path)>;
    let changes: Vec<(&str, Change)> = vec![
        ("two names that differ in case", Box::new(move |s, _| twice(s, "A.SAV"))),
        ("a file that is also a folder", Box::new(move |s, _| twice(s, "a.sav/x"))),
        ("too many files", Box::new(|s, _| (0..=MAX_FILES).for_each(|i| s.files.push(FileRec { path: format!("f{i}"), ..s.files[0].clone() })))),
        ("too large", Box::new(|s, _| s.files[0].size = MAX_BYTES + 1)),
        (
            "sizes that overflow",
            Box::new(move |s, _| (0..3).for_each(|i| s.files.push(FileRec { path: format!("{i}"), size: u64::MAX / 2, ..s.files[0].clone() }))),
        ),
        ("a size that is not true", Box::new(|s, _| s.files[0].size = 3)),
        ("a place we do not know", Box::new(|s, _| s.places[0].key = r"%appdata%\microsoft\windows\start menu".into())),
        ("a path as a place", Box::new(|s, _| s.places[0].key = r"c:\windows".into())),
        ("no such place", Box::new(|s, _| s.files[0].loc = 9)),
        ("a checksum that is a path", Box::new(|s, _| s.files[0].sha256 = "../../../../x".into())),
        ("a content that is not there", Box::new(|s, _| s.files[0].sha256 = "0".repeat(64))),
        ("an endless past", Box::new(|s, _| s.line.past = (0..5000).map(|i| Step(format!("{i:032x}"), u64::MAX)).collect())),
        ("a strange id", Box::new(|s, _| s.line.uid = "../x".into())),
        ("a folder as content", {
            Box::new(|s, d| {
                fs::remove_file(d.join(&s.files[0].sha256)).unwrap();
                fs::create_dir(d.join(&s.files[0].sha256)).unwrap();
            })
        }),
    ];
    for (what, f) in changes {
        forge(&b, f);
        assert!(matches!(b.look(), Look::Wait { .. }), "{what}: {:?}", b.look());
        assert_eq!(b.with(|k, r| k.take(r)), Ok(false), "{what}");
    }
    // a program under a harmless name
    let mut exe = vec![0u8; 256];
    exe[..2].copy_from_slice(b"MZ");
    exe[0x3c] = 0x80;
    exe[0x80..0x84].copy_from_slice(b"PE\0\0");
    // its second part may begin anywhere
    let mut far = vec![0u8; 9000];
    far[..2].copy_from_slice(b"MZ");
    far[0x3c..0x3e].copy_from_slice(&8000u16.to_le_bytes());
    far[8000..8004].copy_from_slice(b"PE\0\0");
    let fat = b"\xbe\xba\xfe\xca and more".to_vec();
    for bytes in [exe, far, fat, b"\x7fELF and more".to_vec(), b"#!/bin/sh\n".to_vec(), b"#! /bin/sh\n".to_vec()] {
        forge(&b, |s, d| {
            s.files[0].sha256 = state::hex(&<sha2::Sha256 as sha2::Digest>::digest(&bytes));
            s.files[0].size = bytes.len() as u64;
            fs::write(d.join(&s.files[0].sha256), &bytes).unwrap();
        });
        assert_eq!(b.with(|k, r| k.take(r)), Err(SaveError::Unfit("program")));
    }
    // not even readable
    let own = |t: &[u8]| {
        forge(&b, |_, _| {});
        let p = b.folder.join("Hex Launcher").join("Saves").join(format!("{}-ffffffffffffffff", state::game_key(GAME))).join("state.json");
        fs::write(p, t).unwrap();
    };
    let deep = [vec![b'['; 100_000], vec![b']'; 100_000]].concat();
    for t in [&b""[..], b"{}", b"null", b"\xff\xfe", &deep, &vec![b' '; state::MAX_HEAD as usize + 1]] {
        own(t);
        assert!(matches!(b.look(), Look::Wait { .. }));
    }
    assert_eq!(tree(&b.home), before);
    assert!(b.store.backups(GAME).is_empty() && !b.store.interrupted(GAME));
    // a thousand strangers: no answer rather than a wrong one
    for i in 0..1000 {
        fs::create_dir_all(b.folder.join("Hex Launcher").join("Saves").join(format!("{}-{i:016x}", state::game_key(GAME)))).unwrap();
    }
    assert!(b.with(|k, r| k.look(r)).is_err());
    assert!(began.elapsed().as_secs() < 60, "{:?}", began.elapsed());
}

/// A link to a file needs rights on Windows, so this one part runs elsewhere only.
#[cfg(unix)]
#[test]
fn a_link_in_place_of_a_content_is_not_read() {
    let w = world();
    let b = w.pc(2);
    let secret = w.top.join("secret");
    fs::write(&secret, "evil").unwrap();
    forge(&b, |s, d| {
        fs::remove_file(d.join(&s.files[0].sha256)).unwrap();
        std::os::unix::fs::symlink(&secret, d.join(&s.files[0].sha256)).unwrap();
    });
    assert!(matches!(b.look(), Look::Wait { why: "notYet", .. }));
    assert_eq!((b.with(|k, r| k.take(r)), b.tree().len()), (Ok(false), 0));
}

/// Links to folders, on Windows as junctions: this runs everywhere.
#[test]
fn links_are_not_followed() {
    let w = world();
    let b = w.pc(2);
    let other = w.top.join("elsewhere");
    fs::create_dir_all(&other).unwrap();
    let untouched = || other.read_dir().unwrap().next().is_none();
    // a folder in the save folder is one: it does not travel, and nothing is written through it
    let a = w.pc(1);
    let c = w.pc(3);
    c.write("a.sav", "mine");
    c.write("sub/x.sav", "deep");
    assert!(c.send());
    c.to(&a);
    fs::create_dir_all(&a.dir).unwrap();
    assert!(link(&other, &a.dir.join("sub")));
    assert!(matches!(a.with(|k, r| k.take(r)), Err(SaveError::Link(_))));
    assert!(untouched() && fs::read_dir(&a.dir).unwrap().count() == 1 && !a.store.interrupted(GAME));
    // own files are never written through a link in the shared folder
    let d = w.pc(4);
    d.write("a.sav", "mine");
    fs::create_dir_all(d.own().parent().unwrap()).unwrap();
    assert!(link(&other, &d.own()));
    assert!(d.with(|k, r| k.send(r)).is_err() && untouched());
    // nor through one in place of all of them, and what lies behind it is not read
    let e = w.pc(5);
    e.write("a.sav", "mine");
    let theirs = c.folder.join("Hex Launcher").join("Saves");
    fs::create_dir_all(e.folder.join("Hex Launcher")).unwrap();
    assert!(link(&theirs, &e.folder.join("Hex Launcher").join("Saves")));
    let there = tree(&theirs);
    assert_eq!(e.look(), Look::Go);
    assert!(e.with(|k, r| k.send(r)).is_err());
    assert_eq!(tree(&theirs), there);

    // saves that the user moved to another disk with a link: the real folder counts, and it has to pass the same checks
    forge(&b, |_, _| {});
    assert!(link(&other, &b.dir));
    b.take();
    assert_eq!(tree(&other), Tree::from([("a.sav".into(), "evil".into())]));
    let f = w.pc(6);
    forge(&f, |_, _| {});
    assert!(link(&f.home, &f.dir));
    let before = tree(&f.home.join("AppData"));
    assert!(!matches!(f.with(|k, r| k.take(r)), Ok(true)));
    assert!(!f.home.join("a.sav").exists() && tree(&f.home.join("AppData")) == before);
}

/// The folder was emptied, another one was chosen, a password was set while this PC was away, or somebody put an old file back.
#[test]
fn what_is_gone_from_the_folder_is_noticed() {
    let w = world();
    let (a, b) = (w.pc(1), w.pc(2));
    let lost = |p: &Pc| p.with(|k, r| k.fetch_ahead(r)).unwrap();
    assert!(!lost(&a), "never sent anything");
    a.play("one", 60);
    a.send();
    let head = a.own().join("state.json");
    let old = fs::read(&head).unwrap();
    assert!(!lost(&a) && !lost(&b));
    a.play("two", 60);
    a.send();
    a.to(&b);
    b.take();
    assert!(!lost(&a) && !lost(&b));
    let new = fs::read(&head).unwrap();
    fs::write(&head, old).unwrap();
    assert!(lost(&a), "an old one");
    fs::write(&head, new).unwrap();
    assert!(!lost(&a));
    fs::remove_dir_all(a.own()).unwrap();
    assert!(lost(&a) && !lost(&b));
    a.with(|k, r| {
        r.owed = true;
        k.send(r)
    })
    .unwrap();
    assert!(!lost(&a));
}

#[test]
fn a_pc_tidies_up_only_after_itself() {
    let w = world();
    let (a, b) = (w.pc(1), w.pc(2));
    a.play("a", 1);
    a.to(&b);
    let theirs = b.folder.join(a.own().strip_prefix(&a.folder).unwrap());
    fs::write(theirs.join("f".repeat(64)), "not needed by any state").unwrap();
    fs::create_dir_all(b.own()).unwrap();
    fs::write(b.own().join("notes.txt"), "of the user").unwrap();
    fs::write(b.own().join("0".repeat(64)), "left over").unwrap();
    b.take();
    for i in 0..6 {
        b.play(&format!("b{i}"), 1);
    }
    assert!(theirs.join("f".repeat(64)).exists() && b.own().join("notes.txt").exists() && !b.own().join("0".repeat(64)).exists());
    assert_eq!(fs::read_dir(b.own()).unwrap().count(), 2 + KEEP_STATES);
}

#[test]
fn what_cannot_travel_is_not_sent() {
    let w = world();
    let send = |f: &dyn Fn(&Pc)| {
        let a = w.pc(1);
        let _ = fs::remove_dir_all(&a.dir);
        a.write("a.sav", "x");
        f(&a);
        let r = a.with(|k, r| k.send(r));
        assert!(!a.own().exists());
        r.unwrap_err()
    };
    assert_eq!(send(&|a| a.write("mod.dll", "x")), SaveError::Unfit("program"));
    assert_eq!(send(&|a| a.write("x", "#!/bin/sh")), SaveError::Unfit("program"));
    assert!(matches!(send(&|a| (0..=MAX_FILES).for_each(|i| a.write(&format!("d/{i}"), ""))), SaveError::Large { .. }));
    let large = |a: &Pc| fs::File::create(a.dir.join("big")).unwrap().set_len(MAX_BYTES).unwrap();
    assert!(matches!(send(&large), SaveError::Large { .. }), "looked at by size alone, not read");
    #[cfg(unix)]
    assert_eq!(send(&|a| a.write("a:b", "x")), SaveError::Unfit("names"));
}

// ---- places

#[test]
fn only_places_that_mean_one_thing_are_used() {
    let w = world();
    let b = w.pc(1);
    let mut f = folders(&b.home);
    f.add("<game folder>", [w.top.clone()]);
    f.add("<steam folder>", [w.top.clone()]);
    let key = |t: &str| spots(&[t], &f).map(|(_, v)| v.into_iter().map(|s| s.key).collect::<Vec<_>>());
    for (t, k) in [
        (r"%APPDATA%\Studio\Game\", r"%appdata%\studio\game"),
        ("%LOCALAPPDATA%/Game/Saved/SaveGames/", r"%localappdata%\game\saved\savegames"),
        (r"%USERPROFILE%\Saved Games\Game\*.sav", r"%userprofile%\saved games\game\*.sav"),
        (r"%APPDATA%\Game\*", r"%appdata%\game\*"),
    ] {
        assert_eq!(key(t), Ok(vec![k.to_string()]), "{t}");
    }
    for (t, no) in [
        (r"<game folder>\saves\", NoFit::Program),
        (r"<Steam folder>\userdata\<user id>\42\remote\", NoFit::Store),
        (r"HKEY_CURRENT_USER\Software\Game", NoFit::Registry),
        (r"%APPDATA%\Game\*\saves\", NoFit::Loose),
        (r"%APPDATA%\Game\save<x>.dat", NoFit::Loose),
        (r"%APPDATA%\..\Game\", NoFit::Loose),
        (r"%APPDATA%\", NoFit::Loose),
        (r"%APPDATA%\*.sav", NoFit::Loose),
        (r"%USERPROFILE%\save.dat", NoFit::Loose),
        (r"%APPDATA%\Microsoft\Windows\Start Menu\Programs\Startup\", NoFit::Program),
        (r"%USERPROFILE%\.ssh\", NoFit::Program),
        (r"%WINDIR%\Game\", NoFit::Unclear),
        (r"C:\Game\", NoFit::Unclear),
    ] {
        assert_eq!(key(t), Err(no), "{t}");
    }
    assert_eq!(spots(&[], &f).unwrap_err(), NoFit::Unknown);
    assert_eq!(spots(&[PLACE, r"%APPDATA%\Game\*\x\"], &f).unwrap_err(), NoFit::Loose, "all or none");

    // both numbers of the signed-in account, and neither in plain text
    let ids = key(r"%APPDATA%\Game\<user id>\").unwrap();
    assert!(ids.len() == 2 && ids.iter().all(|k| k.contains('#') && !k.contains("3973") && !k.contains("7656")), "{ids:?}");
    let nobody = Folders { user_ids: vec![], ..f.clone() };
    assert_eq!(spots(&[r"%APPDATA%\Game\<user id>\"], &nobody).unwrap_err(), NoFit::Unclear);

    // Documents and the redirected Documents, both in use
    let (one, two) = (w.top.join("D1"), w.top.join("D2"));
    fs::create_dir_all(one.join("Game")).unwrap();
    fs::create_dir_all(&two).unwrap();
    let mut g = Folders::default();
    g.add(r"%USERPROFILE%\Documents", [two.clone(), one.clone()]);
    let found = spots(&[PLACE], &g).unwrap().1[0].found().unwrap().dir;
    assert!(found.ends_with(Path::new("D1").join("Game")));
    fs::create_dir_all(two.join("Game")).unwrap();
    assert_eq!(spots(&[PLACE], &g).unwrap_err(), NoFit::Unclear);

    // a system that runs two builds: the one that was played
    let mut l = folders(&b.home);
    let xdg = w.top.join("xdg");
    fs::create_dir_all(&xdg).unwrap();
    l.add("<xdgdatahome>", [xdg.clone()]);
    let rows = [PLACE, "<xdgdatahome>/Game/"];
    assert_eq!(spots(&rows, &l).unwrap_err(), NoFit::Unclear);
    fs::create_dir_all(xdg.join("Game")).unwrap();
    assert_eq!(spots(&rows, &l).unwrap().0, Family::Linux);
}

/// Windows and the Windows build under Proton: other folders, the same places.
#[test]
fn the_same_program_in_a_wine_prefix() {
    let w = world();
    let (a, mut b) = (w.pc(1), w.pc(2));
    let c = w.top.join("pfx").join("drive_c");
    let home = c.join("users").join("steamuser");
    fs::create_dir_all(home.join("Documents")).unwrap();
    let known = hex_platform::KnownFolders { home: Some(w.top.join("deck")), ..Default::default() };
    let f = Folders::of_system(hex_platform::Os::Linux, &known, std::slice::from_ref(&c), None);
    let (fam, s) = spots(&[PLACE], &f).unwrap();
    assert_eq!(fam, Family::Windows);
    b.spots = s;
    b.guard.shared = f.all().cloned().collect();
    b.dir = home.join("Documents").join("Game");
    a.play("from windows", 1);
    a.to(&b);
    b.take();
    assert_eq!(b.a(), "from windows");
    b.play("from the deck", 1);
    b.to(&a);
    a.take();
    assert_eq!(a.a(), "from the deck");
}

#[test]
fn a_place_the_other_pc_does_not_know_stops_everything() {
    let w = world();
    let (a, mut b) = (w.pc(1), w.pc(2));
    a.play("one", 1);
    a.to(&b);
    // here the wiki page is a newer one with a second place, and there are files in it
    let f = folders(&b.home);
    b.spots = spots(&[PLACE, r"%APPDATA%\Game\"], &f).unwrap().1;
    fs::create_dir_all(b.home.join("AppData/Roaming/Game")).unwrap();
    fs::write(b.home.join("AppData/Roaming/Game/x.sav"), "only here").unwrap();
    assert!(matches!(b.look(), Look::Wait { why: "place", .. }));
    b.waive();
    a.play("two", 1);
    a.to(&b);
    assert_eq!(b.look(), Look::Go, "said once, not after every evening on the other PC");
}

// ---- a folder that fails in the middle

struct Weak<'a>(FolderShelf<'a>, Cell<u32>);

impl Weak<'_> {
    fn step(&self) -> io::Result<()> {
        self.1.set(self.1.get().saturating_sub(1));
        if self.1.get() == 0 {
            Err(io::ErrorKind::TimedOut.into())
        } else {
            Ok(())
        }
    }
}

impl Shelf for Weak<'_> {
    fn heads(&self, game: &str) -> io::Result<Vec<RawHead>> {
        self.0.heads(game)
    }
    fn ready(&self, game: &str, device: &str, wants: &[(String, u64)]) -> bool {
        self.0.ready(game, device, wants)
    }
    fn fetch(&self, game: &str, device: &str, sum: &str, size: u64, to: &Path) -> io::Result<()> {
        self.step()?;
        self.0.fetch(game, device, sum, size, to)
    }
    fn put(&self, game: &str, device: &str, sum: &str, from: &Path) -> io::Result<bool> {
        self.step()?;
        self.0.put(game, device, sum, from)
    }
    fn put_head(&self, game: &str, device: &str, bytes: &[u8]) -> io::Result<()> {
        self.step()?;
        self.0.put_head(game, device, bytes)
    }
    fn tidy(&self, game: &str, device: &str, keep: &HashSet<String>) {
        self.0.tidy(game, device, keep);
    }
}

#[test]
fn a_folder_that_goes_away_in_the_middle() {
    let w = world();
    let (a, b) = (w.pc(1), w.pc(2));
    let clouds = FixedClouds::default();
    let weak = |p: &Pc, n| Weak(FolderShelf { cover: &Open, folder: p.folder.clone(), clouds: &clouds }, Cell::new(n));
    (0..3).for_each(|i| a.write(&format!("{i}"), &format!("file {i}")));
    for n in 1..=4 {
        assert!(a.with_shelf(&weak(&a, n), |k, r| k.send(r)).is_err());
        assert!(!a.own().join("state.json").exists() && a.rec.borrow().owed);
    }
    assert!(a.send());
    a.to(&b);
    b.write("0", "mine");
    b.choose(false);
    for n in 1..=3 {
        a.play(&format!("again {n}"), 1);
        a.to(&b);
        let (before, copies) = (b.tree(), b.store.backups(GAME).len());
        let Look::Ask { token, .. } = b.look() else { panic!() };
        assert!(b.with_shelf(&weak(&b, n), |k, r| k.choose(r, &token, true)).is_err());
        assert_eq!((b.tree(), b.store.backups(GAME).len()), (before, copies));
    }
}

/// Every attempt brings a copy of the other side first: those must not push the older ones out.
#[test]
fn an_answer_that_fails_again_and_again_keeps_the_older_choices() {
    let w = world();
    let (a, b, c) = (w.pc(1), w.pc(2), w.pc(3));
    a.play("a1", 1);
    a.to(&b);
    b.take();
    b.play("old branch", 1);
    a.play("a2", 1);
    a.to(&b);
    b.choose(true);
    assert_eq!(b.copies(Kind::Choice)[0]["a.sav"], "old branch");
    b.send();
    b.to(&a);
    b.to(&c);
    a.look();
    c.take();
    a.play("a3", 1);
    c.play("c3", 1);
    a.to(&b);
    c.to(&b);
    // two states of others, and the files here cannot be moved
    let (_, token) = b.ask();
    let clouds = FixedClouds::default();
    let shelf = FolderShelf { cover: &Open, folder: b.folder.clone(), clouds: &clouds };
    for _ in 0..KEEP_CHOICE + 2 {
        let r = b.with_shelf(&shelf, |k, r| {
            let fault = |s: At, p: &Path| {
                if s == At::Move && !p.to_string_lossy().contains("save-backups") {
                    Err(io::ErrorKind::PermissionDenied.into())
                } else {
                    Ok(())
                }
            };
            let env = Env { free: &|_| Some(u64::MAX), may_write: &|| true, away: &|_| false, fault: &fault };
            Kit { env: &env, ..*k }.choose(r, &token, true)
        });
        assert!(r.is_err());
    }
    assert_eq!(b.a(), "a2");
    let kept = b.copies(Kind::Choice);
    assert!(kept.len() <= KEEP_CHOICE && kept.iter().any(|t| t["a.sav"] == "old branch"), "{kept:?}");
}

// ---- random lives of three PCs

struct Rng(u64);
impl Rng {
    fn n(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

/// What really happened, known only to the test: every change is a node of its own.
#[derive(Default)]
struct Truth {
    trees: Vec<Tree>,
    past: Vec<HashSet<usize>>,
    /// State id -> node.
    of: HashMap<String, usize>,
}

impl Truth {
    fn add(&mut self, t: Tree, from: &[usize]) -> usize {
        let mut p: HashSet<usize> = from.iter().copied().collect();
        from.iter().for_each(|f| p.extend(&self.past[*f]));
        self.trees.push(t);
        self.past.push(p);
        self.trees.len() - 1
    }
    /// May files of node `old` be replaced by `new` without asking?
    fn harmless(&self, old: usize, new: usize) -> bool {
        let same = |m: usize| m == old || self.trees[m] == self.trees[old] && !self.past[old].contains(&m);
        same(new) || self.past[new].iter().any(|m| same(*m))
    }
}

/// Moves some files between the PC's copies of the shared folder, some only in part, and leaves conflict copies.
fn drift(from: &Pc, to: &Pc, r: &mut Rng) {
    let there = to.folder.join(from.own().strip_prefix(&from.folder).unwrap());
    if !from.own().exists() {
        return;
    }
    fs::create_dir_all(&there).unwrap();
    for e in fs::read_dir(from.own()).unwrap().flatten() {
        let (n, t) = (e.file_name(), there.join(e.file_name()));
        if t.exists() && n == "state.json" && r.n(5) == 0 {
            let _ = fs::rename(&t, there.join(format!("state ({}).json", r.n(3))));
        }
        match r.n(6) {
            0 => {}
            1 => {
                let b = fs::read(e.path()).unwrap();
                fs::write(t, &b[..b.len() / 2]).unwrap();
            }
            _ => {
                fs::copy(e.path(), t).unwrap();
            }
        }
    }
    for e in fs::read_dir(&there).unwrap().flatten().filter(|e| !from.own().join(e.file_name()).exists()) {
        if r.n(3) == 0 && !e.file_name().to_string_lossy().starts_with("state") {
            let _ = fs::remove_file(e.path());
        }
    }
}

fn life(seed: u64, steps: usize) {
    let w = world();
    let pcs = [w.pc(1), w.pc(2), w.pc(3)];
    let mut r = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let mut truth = Truth::default();
    let empty = truth.add(Tree::new(), &[]);
    let mut at = [empty; 3];
    let mut plays = 0;
    let held = |p: &Pc, t: &Tree| t.is_empty() || [Kind::Before, Kind::Choice].iter().any(|k| p.copies(*k).contains(t));
    for step in 0..steps {
        let i = r.n(3) as usize;
        let p = &pcs[i];
        let what = format!("seed {seed} step {step} pc {i}");
        if std::env::var("HEX_TEST_TRACE").is_ok() {
            eprintln!(
                "--- {what} {:?} line {:?}",
                p.tree(),
                p.rec.borrow().line.as_ref().map(|l| (l.uid[..4].to_string(), l.past.iter().map(|s| s.0[..4].to_string()).collect::<Vec<_>>()))
            );
        }
        if std::env::var("HEX_TEST_TRACE").is_ok() {
            eprintln!("    at {at:?} past {:?}", at.map(|n| truth.past[n].len()));
        }
        // after each look: which state is which node
        let note = |truth: &mut Truth, at: &mut [usize; 3]| {
            let Some(l) = p.rec.borrow().line.clone().filter(|l| l.hash != NOTHING && !p.tree().is_empty()) else { return };
            match truth.of.get(&l.uid).copied() {
                None => drop(truth.of.insert(l.uid, at[i])),
                Some(m) if m != at[i] => {
                    assert_eq!(truth.trees[m], truth.trees[at[i]], "{what}: one id, two contents");
                    at[i] = truth.add(truth.trees[m].clone(), &[m, at[i]]);
                }
                Some(_) => {}
            }
        };
        match r.n(12) {
            0..=3 => {
                plays += 1;
                let mut t = p.tree();
                t.insert(format!("s{}.sav", r.n(3)), format!("{what} play {plays}"));
                if r.n(3) == 0 && t.len() > 1 {
                    let k = t.keys().next().unwrap().clone();
                    t.remove(&k);
                    let _ = fs::remove_file(p.dir.join(k)); // the new one is not there yet
                }
                t.iter().for_each(|(k, v)| p.write(k, v));
                // a file that came and went is no progress
                if t != truth.trees[at[i]] {
                    at[i] = truth.add(t, &[at[i]]);
                }
                if r.n(4) > 0 {
                    p.with(|k, x| k.send(x)).unwrap();
                    note(&mut truth, &mut at);
                }
            }
            4 if r.n(3) == 0 && !p.tree().is_empty() => {
                // the game goes, with its saves; known before it is gone, like every state that was sent
                p.with(|k, x| k.send(x)).unwrap();
                note(&mut truth, &mut at);
                let _ = fs::remove_dir_all(&p.dir);
                at[i] = truth.add(Tree::new(), &[at[i]]);
            }
            5 => {
                // an older backup by hand
                let b = p.store.backups(GAME);
                if !b.is_empty() {
                    p.with(|k, x| k.look(x)).unwrap();
                    note(&mut truth, &mut at);
                    let id = b[r.n(b.len() as u64) as usize].id.clone();
                    let env = Env { free: &|_| None, may_write: &|| true, away: &|_| false, fault: &no_fault };
                    p.store.restore(GAME, &id, &p.guard, &env).unwrap();
                    if p.tree() != truth.trees[at[i]] {
                        at[i] = truth.add(p.tree(), &[at[i]]);
                    }
                }
            }
            6..=8 => {
                let o = r.n(3) as usize;
                if o != i {
                    drift(p, &pcs[o], &mut r);
                }
            }
            _ => {
                let look = p.with(|k, x| k.look(x)).unwrap();
                note(&mut truth, &mut at);
                let (old, was) = (p.tree(), at[i]);
                assert_eq!(old, truth.trees[was], "{what}: a look changed files");
                // now and then the power goes
                if std::env::var("HEX_TEST_TRACE").is_ok() {
                    eprintln!("    {look:?}");
                }
                p.power.set((r.n(3) == 0).then(|| 1 + r.n(30) as u32));
                let mut asked = false;
                let done = match &look {
                    Look::Go | Look::Wait { .. } => {
                        p.power.set(None);
                        if r.n(2) == 0 && look != Look::Go {
                            p.waive();
                        }
                        continue;
                    }
                    Look::Take { .. } => p.with(|k, x| k.take(x)),
                    Look::Ask { token, .. } => {
                        asked = true;
                        p.with(|k, x| k.choose(x, token, r.n(2) == 0))
                    }
                };
                p.power.set(None);
                if done.is_err() {
                    // the next start undoes or finishes it
                    let env = Env { free: &|_| None, may_write: &|| true, away: &|_| false, fault: &no_fault };
                    p.store.recover(GAME, &p.guard, &env).unwrap();
                }
                let now = p.tree();
                if now != old {
                    assert!(held(p, &old), "{what}: {look:?} replaced files without a copy");
                }
                let line = p.rec.borrow().line.clone();
                let before = truth.of.clone();
                if now == old && !asked {
                    continue;
                }
                // the node of what is here now: the head it came from
                let from = before.iter().filter(|(_, n)| truth.trees[**n] == now).map(|(_, n)| *n).collect::<Vec<_>>();
                if !asked {
                    let uid = line.map(|l| l.uid).unwrap_or_default();
                    let taken = truth.of.get(&uid).copied().filter(|n| truth.trees[*n] == now);
                    let good = taken.map_or_else(|| from.iter().any(|n| truth.harmless(was, *n)), |n| truth.harmless(was, n));
                    assert!(
                        good,
                        "{what}: taken without asking, but it does not come from what was here: {done:?} now {now:?} from {from:?} taken {taken:?} was {was}"
                    );
                    at[i] = taken.or_else(|| from.iter().copied().find(|n| truth.harmless(was, *n))).unwrap();
                } else {
                    // an answer joins both sides; whatever was known to either is behind it now
                    let mut all = from.clone();
                    all.push(was);
                    if let Some(l) = &p.rec.borrow().line {
                        all.extend(l.past.iter().filter_map(|s| truth.of.get(&s.0)));
                    }
                    at[i] = truth.add(now, &all);
                }
                if done.is_err() {
                    p.with(|k, x| k.look(x)).unwrap();
                }
                note(&mut truth, &mut at);
            }
        }
    }
    // everything arrives, every question is answered: they end the same
    for _ in 0..12 {
        for p in &pcs {
            for o in &pcs {
                if o.device != p.device && p.own().exists() {
                    p.to(o);
                }
            }
        }
        for p in &pcs {
            for _ in 0..4 {
                match p.look() {
                    Look::Go => break,
                    Look::Take { .. } => assert!(p.with(|k, x| k.take(x)).unwrap()),
                    Look::Ask { token, .. } => assert!(p.with(|k, x| k.choose(x, &token, true)).unwrap()),
                    Look::Wait { why, .. } => panic!("seed {seed}: {why} with everything there"),
                }
            }
            p.send();
        }
    }
    let ends: Vec<Tree> = pcs.iter().map(Pc::tree).filter(|t| !t.is_empty()).collect();
    assert!(ends.windows(2).all(|t| t[0] == t[1]), "seed {seed}: {ends:?}");
}

/// No files are ever replaced without a copy, none unasked unless the new ones come from them, and in the end all PCs agree.
#[test]
fn random_lives_lose_nothing() {
    let began = std::time::Instant::now();
    let seeds: u64 = std::env::var("HEX_TEST_SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(8);
    let from = std::env::var("HEX_TEST_FROM").ok().and_then(|s| s.parse().ok()).unwrap_or(1);
    for seed in from..=seeds {
        life(seed, 60);
        if seeds <= 8 && began.elapsed().as_secs() > 25 {
            break; // a slow disk
        }
    }
}
