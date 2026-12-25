//! Only temporary folders: no real saves are read or written here.

use super::paths::{resolve, Folders};
use super::*;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, Ordering};

const GAME: &str = "steam:42";

struct Box_ {
    top: PathBuf,
    dir: PathBuf,
    store: SaveStore,
    guard: Guard,
}

impl Drop for Box_ {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.top);
    }
}

/// A made-up home with one game's saves: a.sav, slots/1.sav.
fn setup() -> Box_ {
    static N: AtomicU32 = AtomicU32::new(0);
    let top = std::env::temp_dir().join(format!("hex-test-saves-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let _ = fs::remove_dir_all(&top);
    let home = top.join("people").join("me");
    let dir = home.join("Documents").join("Game");
    fs::create_dir_all(dir.join("slots")).unwrap();
    fs::write(dir.join("a.sav"), "one").unwrap();
    fs::write(dir.join("slots").join("1.sav"), "slot one").unwrap();
    let guard = Guard {
        shared: vec![home.clone(), home.join("Documents"), home.join("AppData").join("Roaming")],
        programs: vec![top.join("lib").join("Game")],
        forbidden: vec![top.join("hex")],
    };
    let dir = guard.check(&Loc::folder(&dir)).unwrap().dir;
    Box_ { store: SaveStore::new(top.join("hex").join("save-backups")), top, dir, guard }
}

fn ok_env() -> Env<'static> {
    Env { free: &|_| Some(u64::MAX), may_write: &|| true, away: &|_| false, fault: &no_fault }
}

fn tree(dir: &Path) -> BTreeMap<String, String> {
    fn walk(root: &Path, d: &Path, out: &mut BTreeMap<String, String>) {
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

impl Box_ {
    fn backup(&self, kind: Kind, env: &Env) -> Result<Outcome> {
        let locs = [Loc::folder(&self.dir)];
        self.store.backup(&Request { game_id: GAME, title: "Game", kind, locs: &locs, keep: 3, allow_large: false }, &self.guard, env)
    }
    fn saved(&self) -> Manifest {
        match self.backup(Kind::Manual, &ok_env()).unwrap() {
            Outcome::Done(m) => m,
            o => panic!("{o:?}"),
        }
    }
    /// New progress: a changed file, a new one, one gone.
    fn play(&self) -> BTreeMap<String, String> {
        fs::write(self.dir.join("a.sav"), "two, longer").unwrap();
        fs::write(self.dir.join("b.sav"), "new").unwrap();
        fs::remove_file(self.dir.join("slots").join("1.sav")).unwrap();
        tree(&self.dir)
    }
    fn restore(&self, id: &str, env: &Env) -> Result<Option<String>> {
        self.store.restore(GAME, id, &self.guard, env)
    }
    fn leftovers(&self) -> bool {
        let tmp = fs::read_dir(self.store.game_dir(GAME)).into_iter().flatten().flatten().any(|e| e.file_name().to_string_lossy().starts_with('.'));
        let work = fs::read_dir(&self.dir).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with(WORK_PREFIX));
        tmp || work || self.store.interrupted(GAME)
    }
}

#[test]
fn backup_and_restore_bring_back_the_exact_files() {
    let b = setup();
    let before = tree(&b.dir);
    let t0 = mtime_ms(&fs::metadata(b.dir.join("a.sav")).unwrap());
    let m = b.saved();
    assert_eq!((m.files.len(), m.bytes), (2, 11));
    assert_eq!(tree(&b.dir), before, "a backup only reads");
    assert_eq!(b.backup(Kind::Auto, &ok_env()).unwrap(), Outcome::Unchanged(m.id.clone()));
    let played = b.play();
    let safety = b.restore(&m.id, &ok_env()).unwrap().expect("a safety copy");
    assert_eq!(tree(&b.dir), before);
    assert_eq!(mtime_ms(&fs::metadata(b.dir.join("a.sav")).unwrap()), t0, "the time of the save comes back too");
    assert!(!b.leftovers());
    // and the restore itself can be undone
    b.restore(&safety, &ok_env()).unwrap();
    assert_eq!(tree(&b.dir), played);
}

#[test]
fn deleted_saves_come_back() {
    let b = setup();
    let before = tree(&b.dir);
    let m = b.saved();
    fs::remove_dir_all(&b.dir).unwrap();
    assert_eq!(b.restore(&m.id, &ok_env()).unwrap(), None);
    assert_eq!(tree(&b.dir), before);
}

#[test]
fn only_matching_files_are_touched() {
    let b = setup();
    fs::write(b.dir.join("settings.ini"), "s1").unwrap();
    let locs = [Loc { dir: b.dir.clone(), files: Some("*.sav".into()) }];
    let r = Request { game_id: GAME, title: "Game", kind: Kind::Manual, locs: &locs, keep: 3, allow_large: false };
    let Outcome::Done(m) = b.store.backup(&r, &b.guard, &ok_env()).unwrap() else { panic!() };
    assert_eq!(m.files.len(), 1);
    fs::write(b.dir.join("settings.ini"), "s2").unwrap();
    b.play();
    b.restore(&m.id, &ok_env()).unwrap();
    let t = tree(&b.dir);
    assert_eq!((t["a.sav"].as_str(), t["settings.ini"].as_str(), t.contains_key("b.sav")), ("one", "s2", false));
}

#[test]
fn a_file_two_patterns_match_is_saved_and_restored_once() {
    let b = setup();
    let loc = |f: &str| Loc { dir: b.dir.clone(), files: Some(f.into()) };
    let locs = [loc("*.sav"), loc("a.sav*")];
    let r = Request { game_id: GAME, title: "Game", kind: Kind::Manual, locs: &locs, keep: 3, allow_large: false };
    let Outcome::Done(m) = b.store.backup(&r, &b.guard, &ok_env()).unwrap() else { panic!() };
    assert_eq!(m.files.len(), 1);
    b.play();
    b.restore(&m.id, &ok_env()).unwrap();
    assert_eq!(tree(&b.dir)["a.sav"], "one");
    assert!(!b.leftovers());
}

/// Linux: `Save.dat` and `save.dat` are two files.
#[test]
fn names_that_differ_only_in_case_do_not_make_a_backup_unreadable() {
    let b = setup();
    fs::write(b.dir.join("A.sav"), "other").unwrap();
    let two = tree(&b.dir);
    let m = b.saved();
    b.play();
    if two.len() == 3 {
        b.restore(&m.id, &ok_env()).unwrap();
        assert_eq!(tree(&b.dir), two);
    }
    // the reader itself is the same everywhere
    let mut f = m.clone();
    let path = b.store.game_dir(GAME).join(&m.id).join("manifest.json");
    f.files.push(FileRec { path: f.files[0].path.to_uppercase(), ..f.files[0].clone() });
    persist::write_json_atomic(&path, &f).unwrap();
    assert_eq!(b.store.backups(GAME).iter().filter(|x| x.id == m.id).count(), 1);
}

#[test]
fn trying_a_restore_again_keeps_the_older_safety_copies() {
    let b = setup();
    let m = b.saved();
    b.play();
    let first = b.restore(&m.id, &ok_env()).unwrap().unwrap();
    b.play();
    fs::write(b.dir.join("a.sav"), "three, much longer").unwrap();
    let fails = |s: Step, _: &Path| if s == Step::Move { Err(io::Error::from(io::ErrorKind::PermissionDenied)) } else { Ok(()) };
    let safe = |s: Step, p: &Path| if p.to_string_lossy().contains("save-backups") { Ok(()) } else { fails(s, p) };
    for _ in 0..5 {
        assert!(b.restore(&m.id, &Env { fault: &safe, ..ok_env() }).is_err());
    }
    let kept: Vec<String> = b.store.backups(GAME).into_iter().filter(|m| m.kind == Kind::Safety).map(|m| m.id).collect();
    assert_eq!((kept.len(), kept.contains(&first)), (2, true));
}

/// Some games, FAT disks and tools that put times back leave a changed file with the size and the time it had.
#[test]
fn a_change_that_size_and_time_do_not_show_is_kept_too() {
    let b = setup();
    let at = fs::metadata(b.dir.join("a.sav")).unwrap().modified().unwrap();
    let m = b.saved();
    let write = |t: &str| {
        fs::write(b.dir.join("a.sav"), t).unwrap();
        fs::File::options().write(true).open(b.dir.join("a.sav")).unwrap().set_modified(at).unwrap();
    };
    let has = |k: Kind, t: &str| {
        let of = |m: &Manifest| fs::read_to_string(b.store.game_dir(GAME).join(&m.id).join("data").join("0").join("a.sav")).unwrap();
        b.store.backups(GAME).iter().any(|m| m.kind == k && of(m) == t)
    };
    write("two");
    assert!(matches!(b.backup(Kind::Manual, &ok_env()).unwrap(), Outcome::Done(_)));
    b.restore(&m.id, &ok_env()).unwrap();
    write("six");
    b.restore(&m.id, &ok_env()).unwrap();
    assert!(has(Kind::Manual, "two") && has(Kind::Safety, "two") && has(Kind::Safety, "six"));
}

/// Looking through the list for the right one: the progress from before the first of them is in no other backup.
#[test]
fn trying_one_backup_after_the_other_keeps_the_latest_progress() {
    let b = setup();
    let mut ids = Vec::new();
    for i in 0..6 {
        fs::write(b.dir.join("a.sav"), "x".repeat(i + 10)).unwrap();
        let locs = [Loc::folder(&b.dir)];
        let r = Request { game_id: GAME, title: "Game", kind: Kind::Manual, locs: &locs, keep: 9, allow_large: false };
        let Outcome::Done(m) = b.store.backup(&r, &b.guard, &ok_env()).unwrap() else { panic!() };
        ids.push(m.id);
    }
    let progress = b.play();
    ids.iter().for_each(|id| drop(b.restore(id, &ok_env()).unwrap()));
    let safe: Vec<Manifest> = b.store.backups(GAME).into_iter().filter(|m| m.kind == Kind::Safety).collect();
    assert_eq!(safe.len(), KEEP_SAFETY);
    assert!(safe.iter().any(|m| tree(&b.store.game_dir(GAME).join(&m.id).join("data").join("0")) == progress));
}

/// A copy that is as old as the hills holds what was replaced just now: it counts from now on.
#[test]
fn an_old_copy_that_is_used_again_is_not_the_next_to_go() {
    let b = setup();
    let m = b.saved();
    let write = |t: &str| {
        fs::write(b.dir.join("a.sav"), t).unwrap();
        let at = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        fs::File::options().write(true).open(b.dir.join("a.sav")).unwrap().set_modified(at).unwrap();
    };
    for t in ["p", "q1", "q22", "p", "q333"] {
        write(t);
        b.restore(&m.id, &ok_env()).unwrap();
    }
    let of = |m: &Manifest| fs::read_to_string(b.store.game_dir(GAME).join(&m.id).join("data").join("0").join("a.sav")).unwrap();
    let safe: Vec<String> = b.store.backups(GAME).iter().filter(|m| m.kind == Kind::Safety).map(of).collect();
    assert_eq!(safe, ["q333", "p", "q22"]);
}

#[test]
fn full_disk_leaves_nothing_behind() {
    let b = setup();
    let low = Env { free: &|_| Some(1000), ..ok_env() };
    assert_eq!(b.backup(Kind::Manual, &low), Err(SaveError::DiskFull));
    let full = |s: Step, _: &Path| if s == Step::Write { Err(io::Error::from(io::ErrorKind::StorageFull)) } else { Ok(()) };
    let env = Env { fault: &full, ..ok_env() };
    assert_eq!(b.backup(Kind::Manual, &env), Err(SaveError::DiskFull));
    assert!(b.store.backups(GAME).is_empty() && !b.leftovers());
    let m = b.saved();
    let played = b.play();
    assert_eq!(b.restore(&m.id, &env), Err(SaveError::DiskFull));
    assert_eq!(tree(&b.dir), played);
    assert!(!b.leftovers());
}

/// Fails the n-th step of a restore, for every n until it passes: the saves are always the old set or the new set.
#[test]
fn a_restore_that_fails_anywhere_is_undone() {
    let b = setup();
    let before = tree(&b.dir);
    let m = b.saved();
    let played = b.play();
    let mut failed = 0;
    for n in 0..200 {
        // every attempt makes its own safety copy, so its steps fail too
        for s in b.store.backups(GAME).iter().filter(|m| m.kind == Kind::Safety) {
            b.store.delete(GAME, &s.id).unwrap();
        }
        let left = Cell::new(n);
        let fault = |_: Step, _: &Path| {
            left.set(left.get() - 1);
            if left.get() == -1 {
                Err(io::Error::from(io::ErrorKind::StorageFull))
            } else {
                Ok(())
            }
        };
        match b.restore(&m.id, &Env { fault: &fault, ..ok_env() }) {
            Ok(_) => {
                assert_eq!(tree(&b.dir), before);
                assert!(failed > 10, "only {failed} failing steps");
                return;
            }
            Err(e) => {
                failed += 1;
                assert_eq!(e, SaveError::DiskFull);
                assert_eq!(tree(&b.dir), played, "step {n}");
                assert!(!b.leftovers(), "step {n}");
            }
        }
    }
    panic!("never passed");
}

/// The process dies in the middle (here: every later move fails too), the next start puts things right.
#[test]
fn an_interrupted_restore_is_undone_later() {
    let b = setup();
    let m = b.saved();
    let played = b.play();
    for n in 0..4 {
        let left = Cell::new(n);
        let fault = |s: Step, p: &Path| {
            if s == Step::Move && p.starts_with(&b.dir) {
                left.set(left.get() - 1);
                if left.get() < 0 {
                    return Err(io::Error::from(io::ErrorKind::PermissionDenied));
                }
            }
            Ok(())
        };
        let r = b.restore(&m.id, &Env { fault: &fault, ..ok_env() });
        if n == 0 {
            assert!(matches!(r, Err(SaveError::Io(_))), "nothing had moved: undone at once");
            continue;
        }
        assert!(matches!(r, Err(SaveError::Unfinished(_))), "{n}: {r:?}");
        assert_eq!(b.store.interrupted_games(), [GAME]);
        assert_eq!(b.store.recover(GAME, &b.guard, &Env { may_write: &|| false, ..ok_env() }), Err(SaveError::Running));
        b.store.recover(GAME, &b.guard, &ok_env()).unwrap();
        assert_eq!(tree(&b.dir), played, "{n}");
        assert!(!b.leftovers());
    }
}

/// A scanner holds a file of the work folder while an undo cleans up: the journal stays, and working it off once more must not take
/// the saves that are back in place for the ones of the backup.
#[cfg(windows)]
#[test]
fn an_undo_whose_cleaning_up_fails_can_be_repeated() {
    use std::os::windows::fs::OpenOptionsExt;
    let b = setup();
    let m = b.saved();
    let played = b.play();
    let held = std::cell::RefCell::new(None);
    let left = Cell::new(4);
    let fault = |s: Step, p: &Path| {
        if s == Step::Move && p.starts_with(&b.dir) {
            left.set(left.get() - 1);
            if left.get() == 0 {
                // everything is aside and one file in place; the next prepared one is held just now, and cannot be deleted
                *held.borrow_mut() = Some(fs::File::options().read(true).share_mode(3).open(p).unwrap());
                return Err(io::Error::from(io::ErrorKind::PermissionDenied));
            }
        }
        Ok(())
    };
    assert!(b.restore(&m.id, &Env { fault: &fault, ..ok_env() }).is_err());
    let after = |b: &Box_| tree(&b.dir).into_iter().filter(|f| !f.0.starts_with(WORK_PREFIX)).collect::<BTreeMap<_, _>>();
    assert_eq!(after(&b), played);
    assert!(b.leftovers(), "the held file could not go");
    for _ in 0..2 {
        b.store.recover(GAME, &b.guard, &ok_env()).unwrap();
        assert_eq!(after(&b), played);
        held.take();
    }
    assert!(!b.leftovers());
}

/// Mounted in a folder that stays: without its disk every file of the saves and of the interrupted restore looks deleted.
#[test]
fn an_interrupted_restore_waits_for_a_disk_that_is_away() {
    let b = setup();
    let m = b.saved();
    let played = b.play();
    let left = Cell::new(2);
    let fault = |s: Step, p: &Path| {
        if s == Step::Move && p.starts_with(&b.dir) {
            left.set(left.get() - 1);
            if left.get() < 0 {
                return Err(io::Error::from(io::ErrorKind::NotFound));
            }
        }
        Ok(())
    };
    assert!(matches!(b.restore(&m.id, &Env { fault: &fault, ..ok_env() }), Err(SaveError::Unfinished(_))));
    let disk = b.top.join("unplugged");
    fs::rename(&b.dir, &disk).unwrap();
    let env = Env { away: &|p| p == b.dir, ..ok_env() };
    assert!(matches!(b.store.recover(GAME, &b.guard, &env), Err(SaveError::Unfinished(_))));
    assert!(b.store.interrupted(GAME));
    fs::rename(&disk, &b.dir).unwrap();
    b.store.recover(GAME, &b.guard, &ok_env()).unwrap();
    assert_eq!(tree(&b.dir), played);
    assert!(!b.leftovers());
}

#[test]
fn progress_made_after_a_crash_is_never_undone() {
    let b = setup();
    let m = b.saved();
    let played = b.play();
    let left = Cell::new(3);
    let fault = |s: Step, p: &Path| {
        if s == Step::Move && p.starts_with(&b.dir) {
            left.set(left.get() - 1);
            if left.get() < 0 {
                return Err(io::Error::from(io::ErrorKind::PermissionDenied));
            }
        }
        Ok(())
    };
    assert!(matches!(b.restore(&m.id, &Env { fault: &fault, ..ok_env() }), Err(SaveError::Unfinished(_))));
    fs::write(b.dir.join("a.sav"), "played after the crash").unwrap();
    b.store.recover(GAME, &b.guard, &ok_env()).unwrap();
    assert_eq!(tree(&b.dir)["a.sav"], "played after the crash");
    assert!(!b.leftovers());
    // what was there before the restore is in the safety copy
    let s = b.store.backups(GAME).into_iter().find(|x| x.kind == Kind::Safety).unwrap();
    b.restore(&s.id, &ok_env()).unwrap();
    assert_eq!(tree(&b.dir), played);
}

#[test]
fn a_running_game_blocks_a_restore_at_both_looks() {
    let b = setup();
    let m = b.saved();
    let played = b.play();
    assert_eq!(b.restore(&m.id, &Env { may_write: &|| false, ..ok_env() }), Err(SaveError::Running));
    assert_eq!(b.store.backups(GAME).len(), 1);
    let n = Cell::new(0);
    let starts_late = || {
        n.set(n.get() + 1);
        n.get() < 2
    };
    assert_eq!(b.restore(&m.id, &Env { may_write: &starts_late, ..ok_env() }), Err(SaveError::Running));
    assert_eq!(tree(&b.dir), played);
    assert!(!b.leftovers());
}

#[test]
fn damaged_or_forged_backups_are_refused() {
    let b = setup();
    let m = b.saved();
    let played = b.play();
    let file = b.store.data_path(&m, &m.files[0]);
    let good = fs::read(&file).unwrap();
    fs::write(&file, "xne").unwrap();
    assert!(matches!(b.restore(&m.id, &ok_env()), Err(SaveError::Damaged(_))));
    fs::write(&file, good).unwrap();
    let path = b.store.game_dir(GAME).join(&m.id).join("manifest.json");
    for evil in ["../../evil", "/etc/x", "a//b", "..", "x/../y", ""] {
        let mut f = m.clone();
        f.files[0].path = evil.into();
        persist::write_json_atomic(&path, &f).unwrap();
        assert!(matches!(b.restore(&m.id, &ok_env()), Err(SaveError::Damaged(_))), "{evil}");
    }
    let mut f = m.clone();
    f.locations[0].dir = b.top.join("people").join("me");
    persist::write_json_atomic(&path, &f).unwrap();
    assert!(matches!(b.restore(&m.id, &ok_env()), Err(SaveError::Broad(_))));
    for id in ["../x", "1-evil", "", "x-manual"] {
        assert!(matches!(b.restore(id, &ok_env()), Err(SaveError::Damaged(_))), "{id}");
        assert!(b.store.delete(GAME, id).is_err());
    }
    assert_eq!(tree(&b.dir), played);
}

#[test]
fn old_versions_go_and_each_kind_is_counted_apart() {
    let b = setup();
    let first = b.saved();
    for i in 0..5 {
        fs::write(b.dir.join("a.sav"), "x".repeat(i + 10)).unwrap();
        assert!(matches!(b.backup(Kind::Auto, &ok_env()).unwrap(), Outcome::Done(_)));
    }
    let v = b.store.backups(GAME);
    assert_eq!(v.iter().filter(|m| m.kind == Kind::Auto).count(), 3);
    assert!(v.iter().any(|m| m.id == first.id), "automatic copies never push out a manual one");
    assert!(v.windows(2).all(|w| stamp(&w[0].id) > stamp(&w[1].id)));
    // restoring the oldest safety copy does not delete it on the way
    for _ in 0..4 {
        b.restore(&first.id, &ok_env()).unwrap();
        b.play();
        fs::create_dir_all(b.dir.join("slots")).unwrap();
        fs::write(b.dir.join("slots").join("1.sav"), "z").unwrap();
    }
    let oldest = b.store.backups(GAME).into_iter().rfind(|m| m.kind == Kind::Safety).unwrap();
    b.restore(&oldest.id, &ok_env()).unwrap();
    b.store.delete(GAME, &oldest.id).unwrap();
    assert!(!b.leftovers());
}

#[test]
fn large_and_empty_folders() {
    let b = setup();
    // a sparse file: big on paper only
    fs::File::create(b.dir.join("big.sav")).unwrap().set_len(ASK_BYTES + 1).unwrap();
    assert!(matches!(b.backup(Kind::Auto, &ok_env()), Err(SaveError::Large { files: 3, .. })));
    fs::remove_dir_all(&b.dir).unwrap();
    assert_eq!(b.backup(Kind::Manual, &ok_env()), Err(SaveError::Empty));
}

#[test]
fn a_file_that_changes_meanwhile_spoils_the_backup() {
    let b = setup();
    let done = Cell::new(false);
    let fault = |s: Step, p: &Path| {
        if s == Step::Read && p.ends_with("1.sav") && !done.replace(true) {
            fs::write(b.dir.join("a.sav"), "written while copying")?;
        }
        Ok(())
    };
    assert!(matches!(b.backup(Kind::Auto, &Env { fault: &fault, ..ok_env() }), Err(SaveError::Changed(_))));
    assert!(b.store.backups(GAME).is_empty() && !b.leftovers());
}

#[cfg(windows)]
#[test]
fn locked_files_stop_both_ways_without_a_trace() {
    use std::os::windows::fs::OpenOptionsExt;
    let b = setup();
    let m = b.saved();
    let played = b.play();
    let hold = fs::File::options().read(true).share_mode(0).open(b.dir.join("a.sav")).unwrap();
    assert!(matches!(b.backup(Kind::Manual, &ok_env()), Err(SaveError::Locked(_))));
    drop(hold);
    // readable, but not movable
    let hold = fs::File::options().read(true).share_mode(1).open(b.dir.join("b.sav")).unwrap();
    assert!(matches!(b.restore(&m.id, &ok_env()), Err(SaveError::Locked(_))));
    drop(hold);
    assert_eq!(tree(&b.dir), played);
    assert!(!b.leftovers());
}

#[test]
fn broad_folders_are_refused() {
    let b = setup();
    let home = b.top.join("people").join("me");
    let root = b.top.ancestors().last().unwrap().to_path_buf();
    fs::create_dir_all(b.top.join("lib").join("Game").join("saves")).unwrap();
    for d in [
        root.clone(),
        root.join("Games"),
        root.join("Users").join("x"),
        b.top.join("people"),
        home.clone(),
        home.join("Documents"),
        b.top.join("lib").join("Game"),
        b.top.join("hex").join("x"),
    ] {
        assert!(matches!(b.guard.check(&Loc::folder(&d)), Err(SaveError::Broad(_))), "{}", d.display());
    }
    assert!(b.guard.check(&Loc::folder(b.top.join("lib").join("Game").join("saves"))).is_ok());
    let files = |d: &Path, g: &str| b.guard.check(&Loc { dir: d.into(), files: Some(g.into()) });
    assert!(files(&home.join("Documents"), "*.docx").is_err());
    assert!(files(&home.join("Documents"), "game*.sav").is_ok());
    assert!(files(&b.dir, "*").is_err());
    assert!(files(&b.dir, "../*.sav").is_err());
    for d in [PathBuf::from("rel/saves"), b.dir.join("..").join("..").join("Documents"), PathBuf::from(r"\\srv\share\saves")] {
        assert!(b.guard.check(&Loc::folder(&d)).is_err(), "{}", d.display());
    }
}

#[test]
fn links_are_not_followed() {
    let b = setup();
    let other = b.top.join("private");
    fs::create_dir_all(&other).unwrap();
    fs::write(other.join("secret"), "s").unwrap();
    if !link(&other, &b.dir.join("link")) {
        return;
    }
    let m = b.saved();
    assert_eq!(m.files.len(), 2, "nothing behind the link was copied");
    // the save folder itself became a link to somewhere else
    fs::rename(&b.dir, b.dir.with_file_name("moved")).unwrap();
    assert!(link(&other, &b.dir));
    assert!(matches!(b.restore(&m.id, &ok_env()), Err(SaveError::Link(_))));
    // a link to a shared folder is that shared folder
    let l = b.top.join("people").join("sneaky").join("saves");
    fs::create_dir_all(l.parent().unwrap()).unwrap();
    assert!(link(&b.top.join("people").join("me"), &l));
    assert!(matches!(b.guard.check(&Loc::folder(&l)), Err(SaveError::Broad(_))));
    assert_eq!(fs::read_to_string(other.join("secret")).unwrap(), "s");
}

/// A folder link (Windows: a junction, which needs no rights).
pub(super) fn link(to: &Path, at: &Path) -> bool {
    #[cfg(windows)]
    return std::process::Command::new(crate::sysdir::sys32("cmd.exe")).args(["/c", "mklink", "/J"]).arg(at).arg(to).output().is_ok_and(|o| o.status.success());
    #[cfg(not(windows))]
    return std::os::unix::fs::symlink(to, at).is_ok();
}

#[test]
fn templates_find_the_folders_on_this_pc() {
    let b = setup();
    let home = b.top.join("people").join("me");
    let docs = b.top.join("OneDrive").join("Docs");
    let roam = home.join("AppData").join("Roaming");
    for d in [
        docs.join("Game").join("Saves"),
        roam.join("Souls").join("76561198000000001"),
        roam.join("Souls").join("76561198000000002"),
        roam.join("Souls").join("Backup"),
    ] {
        fs::create_dir_all(d).unwrap();
    }
    fs::write(docs.join("Game").join("slot1.sav"), "x").unwrap();
    let mut f = Folders { user_name: "me".into(), ..Default::default() };
    f.add_profile(&home, vec![docs.clone()], vec![], vec![], vec![]);
    let dirs = |t: &str, f: &Folders| resolve(t, f).into_iter().map(|l| (l.dir, l.files)).collect::<Vec<_>>();
    // the redirected Documents and the plain one
    assert_eq!(dirs(r"%USERPROFILE%\Documents\Game\", &f), [(docs.join("Game"), None), (home.join("Documents").join("Game"), None)]);
    assert_eq!(dirs(r"%userprofile%\documents\Game\slot*.sav", &f), [(docs.join("Game"), Some("slot*.sav".into()))]);
    assert_eq!(dirs(r"%USERPROFILE%\Documents\Game\slot1.sav", &f), [(docs.join("Game"), Some("slot1.sav".into()))]);
    assert_eq!(dirs(r"%APPDATA%\Souls\<user id>\", &f).len(), 2, "both accounts, not Backup");
    f.user_ids = vec!["76561198000000002".into()];
    assert_eq!(dirs(r"%APPDATA%\Souls\<user id>\", &f), [(roam.join("Souls").join("76561198000000002"), None)]);
    for t in [
        r"%APPDATA%\*",
        r"%APPDATA%\<user id>\x",
        r"%APPDATA%",
        r"%APPDATA%\..\..\x",
        r"C:\Windows",
        r"<other>\x",
        r"HKEY_CURRENT_USER\Software\X",
        r"%APPDATAX%\Souls",
    ] {
        assert!(dirs(t, &f).is_empty(), "{t}");
    }
}

/// The same wiki row on a PC, in two Wine prefixes of one game, and the native rows of a Mac and a Flatpak Steam.
#[test]
fn starts_of_every_system() {
    use hex_platform::{folders::usual, Os};
    let t = std::env::temp_dir().join(format!("hex-saves-systems-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&t);
    let put = |p: &str| {
        let f = t.join(p);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, "x").unwrap();
    };
    let found = |f: &Folders, w: &str| resolve(w, f).into_iter().map(|l| l.dir).collect::<Vec<_>>();
    put("pc/AppData/Roaming/Ship/1.sav");
    let f = Folders::of_system(Os::Windows, &usual(Os::Windows, &t.join("pc")), &[], None);
    assert_eq!((found(&f, r"%APPDATA%\Ship\").len(), f.user_name.as_str()), (1, "pc"));
    // Proton's user and an ordinary Wine user
    put("deck/a/drive_c/users/steamuser/AppData/Roaming/Ship/1.sav");
    put("deck/b/drive_c/users/ann/AppData/Roaming/Ship/1.sav");
    put("deck/b/drive_c/users/ann/AppData/LocalLow/Ship/1.sav");
    put("deck/box/data/ship/1.sav");
    let pfx = [t.join("deck/a/drive_c"), t.join("deck/b/drive_c")];
    let f = Folders::of_system(Os::Linux, &usual(Os::Linux, &t.join("deck")), &pfx, Some(&t.join("deck/box")));
    assert_eq!(found(&f, r"%APPDATA%\Ship\").len(), 2, "both prefixes");
    assert_eq!(found(&f, r"%USERPROFILE%\AppData\LocalLow\Ship\").len(), 1);
    assert_eq!(found(&f, "<xdgdatahome>/ship/").len(), 1, "what the sandboxed Steam's game wrote");
    put("mac/Library/Application Support/Ship/1.sav");
    let f = Folders::of_system(Os::Macos, &usual(Os::Macos, &t.join("mac")), &[], None);
    assert_eq!(found(&f, "<osxhome>/Library/Application Support/Ship/").len(), 1);
    assert!(found(&f, r"%APPDATA%\Ship\").is_empty(), "no Windows folders without a prefix");
    let _ = std::fs::remove_dir_all(&t);
}
