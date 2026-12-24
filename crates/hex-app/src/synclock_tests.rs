// The password of the shared folder, with whole libraries: every line of the attack table in docs/SYNC.md. Small files only, and no
// secret store but one in memory. Included by the tests of `sync`.

use super::*;
use hex_platform::unsupported::Unsupported;
use hex_store::saves::travel::{line::Line, shelf, shelf::FolderShelf, shelf::Shelf, state};
use std::time::SystemTime;

const PW: &str = "blue lantern 7";
const NEW: &str = "green lantern 8";

impl Pc {
    fn guard(&mut self, f: impl FnOnce(&Path, &Guard, &Keys, &dyn CloudFolders) -> Result<Guard, &'static str>) -> Result<(), &'static str> {
        let folder = self.c.folder.clone().unwrap();
        self.c.guard = f(&folder, &self.c.guard, &self.keys(), &FixedClouds::default())?;
        save_config(&self.root, &self.c).unwrap();
        Ok(())
    }
    /// Only decides and saves, as before a crash.
    fn protect(&mut self, pw: &str) -> Result<(), &'static str> {
        self.guard(|f, g, k, c| synclock::protect(f, g, pw, false, k, c))
    }
    fn unlock(&mut self, pw: &str) -> Result<(), &'static str> {
        self.guard(|f, g, k, c| synclock::unlock(f, g, pw, k, c))
    }
    fn unprotect(&mut self, state: Option<&str>) -> Result<(), &'static str> {
        self.guard(|f, g, k, c| synclock::unprotect(f, g, state, k, c))
    }
    fn err(&mut self, now: i64) -> String {
        self.sync(now).unwrap_err()
    }
    fn fav(&self, id: &str) -> bool {
        self.s().game(id).unwrap().favorite
    }
    fn set_fav(&self, id: &str, on: bool) {
        self.s().set_favorite(id, on).unwrap();
    }
    /// Closed and opened again, on a system with or without a secret store.
    fn restart(self) -> Pc {
        let folder = self.c.folder.clone().unwrap();
        self.s().flush().unwrap();
        let mut p = Pc::open(self.root.clone(), &folder);
        p.secrets = self.secrets;
        p
    }
}

fn dir(t: &Tmp, what: &str) -> PathBuf {
    t.0.join("cloud").join("Hex Launcher").join(what)
}

/// Every file in the shared folder: path below it, and content.
fn all(t: &Tmp) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    for what in ["Sync", "Pictures", "Backups"] {
        for e in std::fs::read_dir(dir(t, what)).into_iter().flatten().flatten() {
            out.insert(format!("{what}/{}", e.file_name().to_string_lossy()), std::fs::read(e.path()).unwrap());
        }
    }
    for d in std::fs::read_dir(dir(t, "Saves")).into_iter().flatten().flatten() {
        for e in std::fs::read_dir(d.path()).unwrap().flatten() {
            let name = format!("Saves/{}/{}", d.file_name().to_string_lossy(), e.file_name().to_string_lossy());
            out.insert(name, std::fs::read(e.path()).unwrap());
        }
    }
    out
}

/// What a PC has in the folder of its saves, under the key it has now (or in the open).
fn shelf_of<R>(p: &Pc, f: impl FnOnce(&FolderShelf) -> R) -> R {
    let (folder, key, clouds) = (p.c.folder.clone().unwrap(), place(p).key, FixedClouds::default());
    let cover: &dyn shelf::Cover = key.as_ref().map_or(&shelf::Open, |k| k);
    f(&FolderShelf { folder, cover, clouds: &clouds })
}

const SAVE: &str = "doc of progress in Game 1";

fn put_save(p: &Pc, text: &str) {
    let sum = state::hex(&<sha2::Sha256 as sha2::Digest>::digest(text));
    let places = vec![state::PlaceRec { key: "<home>/doc".into(), file: false }];
    let files = vec![serde_json::from_value(json!({ "loc": 0, "path": "slot.sav", "size": text.len(), "mtimeMs": 5, "sha256": sum })).unwrap()];
    let line = Line { uid: "ab".repeat(16), hash: state::content(&places, &files), ..Default::default() };
    let state = state::State { line, at: 5, places, files, bytes: 0 };
    let head = state::write("steam:1", &state::Head { device: p.c.device.clone(), label: "doc".into(), state }).unwrap();
    let from = p.root.join("slot.tmp");
    std::fs::write(&from, text).unwrap();
    shelf_of(p, |s| {
        assert!(s.put(&state::game_key("steam:1"), &p.c.device, &sum, &from).unwrap());
        s.put_head(&state::game_key("steam:1"), &p.c.device, &head).unwrap();
    });
}

/// The saves of every PC as `p` reads them: device and content.
fn saves(p: &Pc) -> BTreeMap<String, String> {
    let game = state::game_key("steam:1");
    shelf_of(p, |s| {
        let mut out = BTreeMap::new();
        for h in s.heads(&game).unwrap() {
            let Some(head) = h.bytes.ok().and_then(|b| state::read("steam:1", &h.device, &b).ok()) else { continue };
            let (f, to) = (&head.state.files[0], p.root.join("got.tmp"));
            let _ = std::fs::remove_file(&to);
            if s.ready(&game, &h.device, &[(f.sha256.clone(), f.size)]) && s.fetch(&game, &h.device, &f.sha256, f.size, &to).is_ok() {
                out.insert(h.device, std::fs::read_to_string(&to).unwrap());
            }
        }
        out
    })
}

fn both(a: &Pc, b: &Pc) -> BTreeMap<String, String> {
    [a, b].iter().map(|p| (p.c.device.clone(), format!("{SAVE} {}", p.c.device))).collect()
}

fn put_all(t: &Tmp, files: &BTreeMap<String, Vec<u8>>) {
    for what in ["Sync", "Pictures", "Backups"] {
        let _ = std::fs::remove_dir_all(dir(t, what));
        std::fs::create_dir_all(dir(t, what)).unwrap();
    }
    let _ = std::fs::remove_dir_all(dir(t, "Saves"));
    add_all(t, files);
}

fn add_all(t: &Tmp, files: &BTreeMap<String, Vec<u8>>) {
    for (n, b) in files {
        std::fs::create_dir_all(dir(t, "").join(n).parent().unwrap()).unwrap();
        std::fs::write(dir(t, "").join(n), b).unwrap();
    }
}

fn has(b: &[u8], text: &str) -> bool {
    b.windows(text.len()).any(|w| w == text.as_bytes())
}

/// Nothing in the folder is open but the lock, and nothing says whose it is.
fn assert_closed(t: &Tmp, pcs: &[&Pc]) {
    for (n, b) in all(t) {
        let lock = n.starts_with("Sync/lock-");
        assert!(lock || n.ends_with(".hex"), "{n}");
        assert!(!n.starts_with("Saves/") || n.split('/').nth(1).is_some_and(|d| d.len() == 32), "{n}");
        for word in ["Game", "steam:", "favorite", "\"doc\"", "doc of", PW, NEW].into_iter().chain(pcs.iter().map(|p| p.c.device.as_str())) {
            assert!(!has(&b, word) && !n.contains(word), "{word} in {n}");
        }
    }
}

const BACKUP: &str = "hex-backup-auto-2026-12-01-120000-aaaaaaaa.json";

/// Two PCs with a picture and a backup in an open folder.
fn two(name: &str) -> (Tmp, Pc, Pc) {
    let t = Tmp::new(name);
    let (mut a, mut b) = (t.pc("a"), t.pc("b"));
    let pic = hex_store::prepare_picture(hex_store::EditField::Cover, PICTURE).unwrap();
    a.s().set_user_picture("steam:1", hex_store::EditField::Cover, &pic).unwrap();
    a.set_fav("steam:1", true);
    b.s().create_collection("Co-op").unwrap();
    for now in [T, T + 1] {
        a.sync(now).unwrap();
        b.sync(now).unwrap();
    }
    std::fs::create_dir_all(dir(&t, "Backups")).unwrap();
    std::fs::write(dir(&t, "Backups").join(BACKUP), b"{\"a backup\":\"steam:1\"}").unwrap();
    let old = SystemTime::now() - Duration::from_secs(20 * 86_400);
    std::fs::File::options().write(true).open(dir(&t, "Backups").join(BACKUP)).unwrap().set_modified(old).unwrap();
    for p in [&a, &b] {
        put_save(p, &format!("{SAVE} {}", p.c.device));
    }
    assert!(saves(&a) == both(&a, &b));
    (t, a, b)
}

/// The same, protected and joined.
fn two_locked(name: &str) -> (Tmp, Pc, Pc) {
    let (t, mut a, mut b) = two(name);
    a.protect(PW).unwrap();
    a.sync(T + 10).unwrap();
    b.sync(T + 11).unwrap_err();
    b.unlock(PW).unwrap();
    b.sync(T + 12).unwrap();
    a.sync(T + 13).unwrap();
    (t, a, b)
}

fn place(p: &Pc) -> Place {
    let folder = p.c.folder.clone().unwrap();
    let key = synclock::look(&folder, &p.c.guard, &p.keys(), &FixedClouds::default()).1.unwrap();
    Place { folder, key }
}

#[test]
fn whoever_reads_the_folder_learns_nothing_and_the_other_pc_joins_once() {
    let (t, mut a, mut b) = two("lock");
    assert!(all(&t).values().any(|b| has(b, "steam:1")), "open so far");
    assert_eq!(a.protect("short"), Err("weakPassword"));
    a.protect(PW).unwrap();
    a.sync(T + 10).unwrap();
    assert_closed(&t, &[&a, &b]);
    assert!(a.c.guard.sweep.is_none());
    assert!(saves(&a) == both(&a, &b), "also the one of the PC that is away");
    // the other one asks, and until then writes nothing: neither open nor sealed
    b.set_fav("steam:2", true);
    let before = all(&t);
    assert_eq!(b.err(T + 11), synclock::ASK);
    assert_eq!(b.unlock("blue lantern 8"), Err("wrongPassword"));
    assert_eq!((b.err(T + 12), all(&t)), (synclock::ASK.to_string(), before));
    b.unlock(PW).unwrap();
    b = b.restart();
    b.sync(T + 13).unwrap();
    assert!(saves(&b) == both(&a, &b));
    let r = a.sync(T + 14).unwrap();
    assert!(a.fav("steam:2") && b.fav("steam:1") && r.devices.len() == 2 && r.waiting + r.open == 0);
    assert_closed(&t, &[&a, &b]);
    // the backup is the same one, with its time, for both
    for p in [&a, &b] {
        let l = place(p).list(&FixedClouds::default());
        assert_eq!((l.len(), l[0].0.as_str(), place(p).read(&l[0].1).unwrap()), (1, BACKUP, b"{\"a backup\":\"steam:1\"}".to_vec()));
        assert!(std::fs::metadata(&l[0].1).unwrap().modified().unwrap().elapsed().unwrap() > Duration::from_secs(19 * 86_400));
    }
    // nothing new: nothing is written
    let before = all(&t);
    a.sync(T + 60_000).unwrap();
    b.sync(T + 60_001).unwrap();
    assert_eq!(all(&t), before);
    // a PC that comes new gets everything, the picture too
    let mut c = t.pc("c");
    assert_eq!(c.err(T + 70_000), synclock::ASK);
    c.unlock(PW).unwrap();
    c.sync(T + 70_001).unwrap();
    assert!(c.fav("steam:1") && c.s().library_value().unwrap()["userEdits"]["steam:1"]["cover"].is_object());
}

#[test]
fn an_open_file_put_into_a_protected_folder_is_not_read() {
    let (t, mut a, _b) = two_locked("plant");
    let was = a.s().library_value().unwrap();
    // a whole and right file, as Hex itself writes it without a password
    let other = Tmp::new("plant-from");
    let mut evil = other.pc("evil");
    evil.set_fav("steam:2", true);
    evil.s().create_collection("Planted").unwrap();
    evil.sync(T + 500_000_000).unwrap();
    std::fs::copy(evil.file(), dir(&t, "Sync").join(evil.file().file_name().unwrap())).unwrap();
    std::fs::write(dir(&t, "Backups").join("hex-backup-2030-01-01-000000.json"), "{}").unwrap();
    let r = a.sync(T + 20).unwrap();
    assert_eq!((r.open, r.changed, r.waiting), (1, false, 0));
    assert!(!differs(&a.s().library_value().unwrap(), &was) && place(&a).list(&FixedClouds::default()).len() == 1);
    // neither is one sealed with another password
    evil.protect("some other password").unwrap();
    evil.sync(T + 500_000_001).unwrap();
    for (n, b) in all(&other).into_iter().filter(|(n, _)| n.ends_with(".hex")) {
        std::fs::write(dir(&t, "").join(n), b).unwrap();
    }
    let r = a.sync(T + 21).unwrap();
    assert!(!r.changed && r.devices.len() == 2 && !a.fav("steam:2"));
}

#[test]
fn files_that_are_changed_swapped_or_cut_are_not_read() {
    let (t, mut a, b) = two_locked("swap");
    let file = |p: &Pc| dir(&t, "Sync").join(shared_name(&file_name(&p.c), place(p).key.as_ref()));
    let (fa, fb) = (file(&a), file(&b));
    let (ba, bb) = (std::fs::read(&fa).unwrap(), std::fs::read(&fb).unwrap());
    let was = a.s().library_value().unwrap();
    let mut flipped = bb.clone();
    flipped[200] ^= 1;
    for bad in [&ba[..], &bb[..bb.len() - 1], &bb[..40], &flipped[..], b""] {
        std::fs::write(&fb, bad).unwrap();
        let r = a.sync(T + 20).unwrap();
        assert!(!r.changed && !differs(&a.s().library_value().unwrap(), &was) && r.waiting == 1, "today it may be half copied");
    }
    std::fs::File::options().write(true).open(&fb).unwrap().set_modified(SystemTime::now() - Duration::from_secs(3 * 86_400)).unwrap();
    assert_eq!(a.sync(T + 21).unwrap().waiting, 0, "no waiting for ever");
    // a picture under the name of another one
    for e in std::fs::read_dir(dir(&t, "Pictures")).unwrap().flatten() {
        std::fs::write(e.path(), &ba).unwrap();
    }
    let mut c = t.pc("c");
    c.sync(T + 30).unwrap_err();
    c.unlock(PW).unwrap();
    c.sync(T + 31).unwrap();
    assert!(!c.s().library_value().unwrap()["userEdits"]["steam:1"]["cover"].is_object());
}

#[test]
fn a_deleted_or_replaced_lock_never_opens_the_folder() {
    let (t, mut a, mut b) = two_locked("nolock");
    let lock = std::fs::read_dir(dir(&t, "Sync")).unwrap().flatten().find(|e| e.file_name().to_string_lossy().starts_with("lock-")).unwrap().path();
    // deleted, or spoiled: put back, and what goes out is still sealed
    for spoil in [None, Some("{}"), Some("")] {
        match spoil {
            None => std::fs::remove_file(&lock).unwrap(),
            Some(s) => std::fs::write(&lock, s).unwrap(),
        }
        a.set_fav("steam:2", spoil.is_none());
        a.sync(T + 20).unwrap();
        assert_closed(&t, &[&a, &b]);
        assert!(lock.is_file());
    }
    // everything deleted: the same
    put_all(&t, &BTreeMap::new());
    a.sync(T + 21).unwrap();
    b.sync(T + 22).unwrap();
    assert_closed(&t, &[&a, &b]);
    // a PC that was asked and has no key does not take the folder for an open one afterwards
    let mut c = t.pc("c");
    assert_eq!(c.err(T + 23), synclock::ASK);
    let kept = all(&t);
    put_all(&t, &BTreeMap::new());
    c = c.restart();
    assert_eq!(c.err(T + 24), synclock::GONE);
    assert!(all(&t).is_empty(), "nothing was written");
    put_all(&t, &kept);
    // the lock of somebody else in its place: asked, not followed; the folder is started anew
    std::fs::remove_file(&lock).unwrap();
    let (fake, _) = crate::synckey::LockFile::make("theirs, not mine", None).unwrap();
    synclock::write_lock(&t.0.join("cloud"), &fake).unwrap();
    let before = all(&t);
    assert_eq!((a.err(T + 25), all(&t)), (synclock::CHANGED.to_string(), before));
    assert_eq!(a.unlock("no idea at all"), Err("wrongPassword"));
    assert_eq!(a.unlock(PW), Err("wrongPassword"), "it is not the one of this lock");
    a.guard(|f, g, k, c| synclock::protect(f, g, PW, true, k, c)).unwrap();
    a.sync(T + 26).unwrap();
    assert!(!lock.is_file() && !dir(&t, "Sync").join(fake.file_name()).exists());
    // a forged word that the password was taken off
    let (f, k) = crate::synckey::LockFile::make(PW, None).unwrap();
    let id = a.c.guard.id.clone().unwrap();
    let text = String::from_utf8(f.opened(&k).unwrap().bytes().unwrap()).unwrap().replace(&f.id, &id);
    let mut o = sealed::unseal(text.as_bytes()).err().map(|_| serde_json::from_str::<Map<String, Value>>(&text).unwrap()).unwrap();
    o.remove("sha256");
    std::fs::write(dir(&t, "Sync").join(format!("open-{id}.json")), sealed::seal(o).unwrap()).unwrap();
    a.sync(T + 27).unwrap();
    assert_closed_but_open(&t, &a);
}

fn assert_closed_but_open(t: &Tmp, a: &Pc) {
    assert!(a.c.guard.id.is_some() && all(t).keys().all(|n| n.ends_with(".hex") || n.starts_with("Sync/lock-") || n.starts_with("Sync/open-")));
}

#[test]
fn an_old_file_put_back_brings_nothing_back() {
    let (t, mut a, mut b) = two_locked("replay");
    a.set_fav("steam:2", true);
    a.sync(T + 20).unwrap();
    b.sync(T + 21).unwrap();
    let old = all(&t);
    a.set_fav("steam:2", false);
    a.s().record_session("steam:1", Session { start: 9000, secs: 50 }).unwrap();
    a.sync(T + 60_000).unwrap();
    b.sync(T + 60_001).unwrap();
    put_all(&t, &old);
    for now in [T + 120_000, T + 120_002] {
        b.sync(now).unwrap();
        a.sync(now + 1).unwrap();
    }
    for p in [&a, &b] {
        assert!(!p.fav("steam:2") && p.s().game("steam:1").unwrap().playtime_secs == 50);
    }
    // also for a PC that comes new and sees the old files first
    let now = all(&t);
    put_all(&t, &old);
    let mut c = t.pc("c");
    c.sync(T + 130_000).unwrap_err();
    c.unlock(PW).unwrap();
    c.sync(T + 130_001).unwrap();
    assert!(c.fav("steam:2"), "it cannot know better yet");
    a.sync(T + 130_002).unwrap();
    c.sync(T + 130_003).unwrap();
    assert!(!c.fav("steam:2") && !a.fav("steam:2") && now.len() < all(&t).len());
}

#[test]
fn a_new_password_locks_out_whoever_knows_the_old_one() {
    let (t, mut a, mut b) = two_locked("change");
    let old = all(&t);
    // b is away for a month, and played meanwhile
    b.set_fav("steam:2", true);
    b.s().record_session("steam:2", Session { start: 7000, secs: 70 }).unwrap();
    a.protect(NEW).unwrap();
    a.sync(T + 20).unwrap();
    assert_closed(&t, &[&a, &b]);
    assert!(old.keys().all(|n| !all(&t).contains_key(n)), "nothing of the old password is left");
    assert_eq!(place(&a).list(&FixedClouds::default()).len(), 1, "the backup is still there");
    assert!(saves(&a) == both(&a, &b));
    let month = T + 30 * DAY * 1000;
    b = b.restart();
    let before = all(&t);
    assert_eq!((b.err(month), all(&t)), (synclock::CHANGED.to_string(), before));
    assert_eq!(b.unlock(PW), Err("wrongPassword"), "the old one no longer counts");
    b.unlock(NEW).unwrap();
    b.sync(month + 1).unwrap();
    a.sync(month + 2).unwrap();
    assert!(a.fav("steam:2") && b.fav("steam:1") && a.s().game("steam:2").unwrap().playtime_secs == 70);
    // somebody with the old password puts the old folder back, lock and all, and a file of their own
    let was = a.s().library_value().unwrap();
    add_all(&t, &old);
    let r = a.sync(month + 3).unwrap();
    assert!(!r.changed && !differs(&a.s().library_value().unwrap(), &was));
    b.sync(month + 4).unwrap();
    assert!(old.keys().filter(|n| n.starts_with("Sync/")).all(|n| !all(&t).contains_key(n)));
    // only the old lock, the new one deleted
    let mut only_old = old.clone();
    only_old.retain(|n, _| n.starts_with("Sync/"));
    put_all(&t, &only_old);
    a.sync(month + 5).unwrap();
    b.sync(month + 6).unwrap();
    assert_closed(&t, &[&a, &b]);
    assert!(place(&b).key.unwrap().id == a.c.guard.id.clone().unwrap());
}

/// The program or the PC dies anywhere in the middle: nothing is lost, and nothing open is written after the decision.
#[test]
fn setting_changing_and_removing_survive_a_break_at_every_file() {
    for what in ["set", "change", "remove"] {
        for broken_at in 0..14 {
            let name = format!("break-{what}-{broken_at}");
            let (t, mut a, mut b) = if what == "set" { two(&name) } else { two_locked(&name) };
            let before = all(&t);
            match what {
                "set" => a.protect(PW).unwrap(),
                "change" => a.protect(NEW).unwrap(),
                _ => a.unprotect(None).unwrap(),
            }
            let saved = a.c.guard.clone();
            let keys = a.memory.lock().unwrap().clone();
            if broken_at > 0 {
                a.sync(T + 20).unwrap();
                // only some of what the run did has reached the disk: new files first, then deletions
                let after = all(&t);
                let mut steps: Vec<(String, Option<Vec<u8>>)> = after.iter().filter(|(n, b)| before.get(*n) != Some(b)).map(|(n, b)| (n.clone(), Some(b.clone()))).collect();
                steps.extend(before.keys().filter(|n| !after.contains_key(*n)).map(|n| (n.clone(), None)));
                let mut now = before.clone();
                for (n, b) in steps.into_iter().take(broken_at) {
                    match b {
                        Some(b) => now.insert(n, b),
                        None => now.remove(&n),
                    };
                }
                put_all(&t, &now);
                keys.iter().for_each(|(id, (k, _))| a.secrets.set(&format!("sync-folder.{id}"), &k.secret()).unwrap());
                a.c.guard = saved;
                save_config(&a.root, &a.c).unwrap();
            }
            a = a.restart();
            a.sync(T + 30).unwrap();
            a.sync(T + 31).unwrap();
            assert!(a.c.guard.sweep.is_none(), "{name}");
            b.set_fav("steam:2", true);
            match what {
                "remove" => {
                    assert_eq!(b.err(T + 32), synclock::GONE, "{name}");
                    b.unprotect(Some(synclock::GONE)).unwrap();
                    assert!(all(&t).keys().all(|n| !n.ends_with(".hex") && !n.contains("lock-")), "{name}");
                }
                _ => {
                    assert_closed(&t, &[&a, &b]);
                    let _ = b.sync(T + 32).unwrap_err();
                    b.unlock(if what == "set" { PW } else { NEW }).unwrap();
                }
            }
            b.sync(T + 33).unwrap();
            a.sync(T + 34).unwrap();
            assert!(a.fav("steam:1") && a.fav("steam:2") && b.fav("steam:1"), "{name}");
            for p in [&a, &b] {
                let l = place(p).list(&FixedClouds::default());
                assert!(l.len() == 1 && place(p).read(&l[0].1).unwrap().starts_with(b"{\"a backup\""), "{name}");
                assert!(saves(p) == both(&a, &b), "{name}");
            }
            let mut c = t.pc("c");
            if what != "remove" {
                c.sync(T + 40).unwrap_err();
                c.unlock(if what == "set" { PW } else { NEW }).unwrap();
            }
            c.sync(T + 41).unwrap();
            assert!(c.fav("steam:1") && c.s().library_value().unwrap()["userEdits"]["steam:1"]["cover"].is_object(), "{name}");
        }
    }
}

/// Saves in a protected folder that lie open, are exchanged, cut, moved into another folder or sealed with another password.
#[test]
fn saves_that_do_not_belong_there_are_not_read() {
    let (t, a, b) = two_locked("saves");
    let good = all(&t);
    let other = Tmp::new("saves-from");
    let mut evil = other.pc("evil");
    evil.sync(T).unwrap();
    put_save(&evil, "planted");
    for (n, b) in all(&other).into_iter().filter(|(n, _)| n.starts_with("Saves/")) {
        std::fs::create_dir_all(dir(&t, "").join(&n).parent().unwrap()).unwrap();
        std::fs::write(dir(&t, "").join(n), b).unwrap();
    }
    assert!(saves(&a) == both(&a, &b), "an open one");
    put_all(&t, &good);
    let mine: Vec<&String> = good.keys().filter(|n| n.starts_with("Saves/")).collect();
    assert_eq!(mine.len(), 4);
    for (i, n) in mine.iter().enumerate() {
        let bytes = &good[*n];
        let mut flipped = bytes.clone();
        *flipped.last_mut().unwrap() ^= 1;
        let next = good[mine[(i + 1) % 4]].clone();
        for bad in [flipped, bytes[..bytes.len() - 1].to_vec(), bytes[..100].to_vec(), vec![], next] {
            let mut now = good.clone();
            now.insert((*n).clone(), bad);
            put_all(&t, &now);
            let got = saves(&a);
            // a state of the same game put into the folder of the other PC does not count for it either
            assert!(got.len() == 1 && got.iter().all(|(d, s)| both(&a, &b)[d] == *s), "{n}");
        }
    }
    // the folders exchanged
    let dirs: Vec<&str> = mine.iter().map(|n| n.split('/').nth(1).unwrap()).collect();
    let swap = |n: &String| if n.contains(dirs[0]) { n.replace(dirs[0], dirs[3]) } else { n.replace(dirs[3], dirs[0]) };
    put_all(&t, &good.iter().map(|(n, b)| (swap(n), b.clone())).collect());
    assert!(saves(&a).is_empty());
}

#[test]
fn sealed_saves_are_found_among_the_copies_a_cloud_makes() {
    let (t, a, b) = two_locked("saves-copies");
    let game = state::game_key("steam:1");
    let head = shelf_of(&a, |s| dir(&t, "Saves").join(s.cover.folder(&game, &a.c.device)).join(s.cover.state(&game)));
    let (stem, old) = (head.file_stem().unwrap().to_string_lossy().into_owned(), std::fs::read(&head).unwrap());
    put_save(&a, "doc, later");
    std::fs::write(head.with_file_name(format!("{stem} (1).hex")), &old).unwrap();
    let double = head.parent().unwrap().with_file_name(format!("{} (1)", head.parent().unwrap().file_name().unwrap().to_string_lossy()));
    std::fs::create_dir(&double).unwrap();
    std::fs::write(double.join(head.file_name().unwrap()), &old).unwrap();
    let heads = shelf_of(&b, |s| s.heads(&game)).unwrap();
    assert_eq!(heads.iter().filter(|h| h.device == a.c.device && h.bytes.is_ok()).count(), 3);
    assert_eq!(heads.iter().filter(|h| h.device == a.c.device && h.proper).count(), 2);
    // tidying takes what no state needs any more, only from its own PC, and never the state
    let files = |p: &Path| std::fs::read_dir(p).unwrap().count();
    let own = head.parent().unwrap();
    std::fs::write(own.join("notes.txt"), "not ours").unwrap();
    assert_eq!(files(own), 5);
    let later = state::hex(&<sha2::Sha256 as sha2::Digest>::digest("doc, later"));
    shelf_of(&a, |s| s.tidy(&game, &a.c.device, &[later].into()));
    assert_eq!(files(own), 4);
    assert!(saves(&b)[&b.c.device] == both(&a, &b)[&b.c.device] && shelf_of(&b, |s| s.heads(&game)).unwrap().len() == 4);
}

/// The folder may hold the only copy of a PC that is gone: nothing is decided, and nothing deleted, before all of it is here.
#[test]
fn saves_on_their_way_hold_a_change_of_the_password_up() {
    let (t, mut a, b) = two_locked("saves-away");
    let game = state::game_key("steam:1");
    let sum = state::hex(&<sha2::Sha256 as sha2::Digest>::digest(&both(&a, &b)[&b.c.device]));
    let dir_b = shelf_of(&a, |s| dir(&t, "Saves").join(s.cover.folder(&game, &b.c.device)));
    let content = shelf_of(&a, |s| dir_b.join(s.cover.content(&game, &b.c.device, &sum)));
    let bytes = std::fs::read(&content).unwrap();
    // the content has not come yet, or not all of it
    for part in [None, Some(&bytes[..100])] {
        std::fs::remove_file(&content).unwrap();
        part.iter().for_each(|p| std::fs::write(&content, p).unwrap());
        let before = all(&t);
        assert_eq!((a.protect(NEW), a.unprotect(None)), (Err("notYet"), Err("notYet")));
        assert_eq!(a.guard(|f, g, k, c| synclock::protect(f, g, NEW, true, k, c)), Err("notYet"), "nor when it is started anew");
        assert!(all(&t) == before);
        std::fs::write(&content, &bytes).unwrap();
    }
    // the cloud took it off this disk after the decision
    a.protect(NEW).unwrap();
    let key = place(&a).key;
    let (folder, clouds) = (a.c.folder.clone().unwrap(), FixedClouds::default());
    let stub = content.with_file_name(format!(".{}.icloud", content.file_name().unwrap().to_string_lossy()));
    std::fs::rename(&content, &stub).unwrap();
    assert!(synclock::clean(&folder, &a.c.guard, key.as_ref(), &a.c.device, true, &a.keys(), &clouds).is_none());
    assert!(stub.is_file(), "still there, and the change goes on later");
    std::fs::rename(&stub, &content).unwrap();
    a.sync(T + 20).unwrap();
    assert!(a.c.guard.sweep.is_none() && !content.exists() && saves(&a) == both(&a, &b));
}

/// Whoever left something open there after the change: it goes with the next one, and is never sealed as if it were good.
#[test]
fn a_save_changed_during_the_switch_is_not_sealed() {
    let (_t, mut a, b) = two("saves-late");
    a.protect(PW).unwrap();
    // decided, and now an open state is exchanged for another one
    let folder = a.c.folder.clone().unwrap();
    let clouds = FixedClouds::default();
    let open = FolderShelf { folder, cover: &shelf::Open, clouds: &clouds };
    let game = state::game_key("steam:1");
    let head = open.heads(&game).unwrap().into_iter().find(|h| h.device == b.c.device).unwrap().bytes.unwrap();
    let mut h = state::read("steam:1", &b.c.device, &head).unwrap();
    h.label = "somebody else".into();
    open.put_head(&game, &b.c.device, &state::write("steam:1", &h).unwrap()).unwrap();
    a.sync(T + 20).unwrap();
    assert_eq!(saves(&a).into_keys().collect::<Vec<_>>(), [a.c.device.clone()]);
}

#[test]
fn a_backup_put_there_during_the_switch_is_not_sealed() {
    let (t, mut a, _b) = two("switch");
    a.protect(PW).unwrap();
    let late = dir(&t, "Backups").join("hex-backup-2030-01-01-000000.json");
    std::fs::write(&late, "{}").unwrap();
    std::fs::write(dir(&t, "Backups").join(BACKUP), "{\"changed\":1}").unwrap();
    a.sync(T + 20).unwrap();
    assert!(place(&a).list(&FixedClouds::default()).is_empty() && late.is_file());
}

/// What the Hex before this one does with a protected folder: it says "a newer Hex" and writes its own file, which nobody reads.
#[test]
fn an_older_hex_meets_a_protected_folder() {
    let (t, mut a, _b) = two_locked("older");
    let lock = all(&t).into_iter().find(|(n, _)| n.starts_with("Sync/lock-")).unwrap().1;
    assert_eq!(parse(Path::new("lock"), &lock).err(), Some(BadFile::Newer), "this is all it sees");
    let open = a.c.guard.clone();
    a.unprotect(None).unwrap();
    a.sync(T + 20).unwrap();
    let word = all(&t).into_iter().find(|(n, _)| n.starts_with("Sync/open-")).unwrap().1;
    assert_eq!(parse(Path::new("open"), &word).err(), Some(BadFile::NotOurs));
    // `sync.json` of the older one, and this one's read by it
    let c: Config = serde_json::from_value(json!({ "enabled": true, "folder": "x", "device": "0011223344556677" })).unwrap();
    assert!(c.enabled && c.guard == Guard::default() && open.id.is_some());
}

#[test]
fn without_a_secret_store_it_is_asked_again_and_never_written_down() {
    let (_t, mut a, _b) = two("nostore");
    a.secrets = Box::new(Unsupported(hex_platform::Reason::MissingDependency));
    a.protect(PW).unwrap();
    a.sync(T + 20).unwrap();
    assert!(a.keys().only_now(&a.c.guard));
    let key = place(&a).key.unwrap();
    use base64::Engine;
    let secret = key.secret();
    let written = [base64::engine::general_purpose::STANDARD.encode(&secret), secret.iter().map(|b| format!("{b:02x}")).collect(), PW.to_string()];
    for e in std::fs::read_dir(&a.root).unwrap().flatten().filter(|e| e.path().is_file()) {
        let b = std::fs::read(e.path()).unwrap();
        assert!(written.iter().all(|w| !has(&b, w)) && !b.windows(32).any(|w| w == &secret[..32]), "{:?}", e.file_name());
    }
    a = a.restart();
    assert_eq!(a.err(T + 21), synclock::ASK);
    a.unlock(PW).unwrap();
    a.sync(T + 22).unwrap();
    // taken off, and the program ends before the backups are open again
    a.unprotect(None).unwrap();
    a = a.restart();
    assert_eq!(a.err(T + 23), synclock::ASK);
    a.unlock(PW).unwrap();
    a.sync(T + 24).unwrap();
    assert!(a.c.guard.sweep.is_none() && place(&a).list(&FixedClouds::default()).len() == 1);
}

#[test]
fn two_pcs_that_set_a_password_at_the_same_time_end_with_one() {
    let (t, mut a, mut b) = two("both");
    let before = all(&t);
    a.protect(PW).unwrap();
    a.sync(T + 20).unwrap();
    let from_a = all(&t);
    put_all(&t, &before);
    b.protect(NEW).unwrap();
    b.set_fav("steam:2", true);
    b.sync(T + 20).unwrap();
    add_all(&t, &from_a);
    let (ra, rb) = (a.sync(T + 21), b.sync(T + 21));
    assert!(ra.is_ok() != rb.is_ok(), "one goes on, the other asks");
    if ra.is_ok() { &mut b } else { &mut a }.unlock(if ra.is_ok() { PW } else { NEW }).unwrap();
    for now in [T + 30, T + 31] {
        a.sync(now).unwrap();
        b.sync(now).unwrap();
    }
    assert!(a.c.guard.id == b.c.guard.id && a.fav("steam:2") && b.fav("steam:1"));
    assert_eq!(all(&t).keys().filter(|n| n.starts_with("Sync/lock-")).count(), 1);
}

#[test]
fn a_lost_password_is_not_the_end() {
    let (t, a, b) = two_locked("lost");
    drop(a);
    // no PC remembers it, all of them still have everything
    let mut b = Pc::open(b.root.clone(), &t.0.join("cloud"));
    assert_eq!(b.err(T + 20), synclock::ASK);
    b.guard(|f, g, k, c| synclock::protect(f, g, NEW, true, k, c)).unwrap();
    b.sync(T + 21).unwrap();
    let files = all(&t);
    assert_eq!(files.keys().filter(|n| n.starts_with("Sync/")).count(), 2, "{:?}", files.keys());
    let mut a = Pc::open(t.0.join("a"), &t.0.join("cloud"));
    assert_eq!(a.err(T + 22), synclock::ASK);
    assert_eq!(a.unlock(PW), Err("wrongPassword"));
    a.unlock(NEW).unwrap();
    a.sync(T + 23).unwrap();
    b.sync(T + 24).unwrap();
    assert!(a.fav("steam:1") && b.fav("steam:1"));
}

/// Small files, a time limit, and no lock file is worked on that asks for much memory.
#[test]
fn a_folder_full_of_false_locks_costs_little() {
    let (t, mut a, _b) = two_locked("flood");
    let (f, _) = crate::synckey::LockFile::make("somebody else", None).unwrap();
    let text = String::from_utf8(f.bytes().unwrap()).unwrap();
    for i in 0..500 {
        std::fs::write(dir(&t, "Sync").join(format!("lock-{i:016x}.json")), &text).unwrap();
    }
    let huge = std::fs::File::create(dir(&t, "Sync").join("lock-ffffffffffffffff.json")).unwrap();
    huge.set_len(100 << 20).unwrap();
    let from = Instant::now();
    assert_ne!(a.sync(T + 20).unwrap_err(), "failed");
    assert_eq!(a.unlock("no idea at all"), Err("wrongPassword"));
    a.guard(|f, g, k, c| synclock::protect(f, g, PW, true, k, c)).unwrap();
    a.sync(T + 21).unwrap();
    a.sync(T + 22).unwrap();
    assert!(from.elapsed() < Duration::from_secs(20), "{:?}", from.elapsed());
    assert_eq!(std::fs::read_dir(dir(&t, "Sync")).unwrap().count(), 2, "one lock, one PC");
}

#[test]
fn a_flood_of_false_locks_does_not_keep_the_old_key_alive() {
    let (t, mut a, _b) = two_locked("flood2");
    let old = a.c.guard.id.clone().unwrap();
    // empty files: only the names count
    for i in 0..1100 {
        std::fs::write(dir(&t, "Sync").join(format!("lock-{i:016x}.json")), b"").unwrap();
    }
    a.guard(|f, g, k, c| synclock::protect(f, g, NEW, true, k, c)).unwrap();
    a.sync(T + 20).unwrap();
    assert!(!dir(&t, "Sync").join(format!("lock-{old}.json")).exists(), "the lock of the old password is still there");
}

/// Somebody puts a false lock there, the user starts the folder anew, and one backup is not on this disk just now.
#[test]
fn starting_anew_does_not_lose_backups_that_can_still_be_read() {
    let (t, mut a, _b) = two_locked("anewaway");
    let two = "hex-backup-auto-2026-12-08-120000-bbbbbbbb.json";
    place(&a).put(two, b"{\"another\":1}").unwrap();
    let there = place(&a).list(&FixedClouds::default());
    assert_eq!(there.len(), 2);
    let away = &there.iter().find(|x| x.0 == two).unwrap().1;
    let stub = away.with_file_name(format!(".{}.icloud", away.file_name().unwrap().to_string_lossy()));
    std::fs::rename(away, &stub).unwrap();
    let (fake, _) = crate::synckey::LockFile::make("theirs, not mine", None).unwrap();
    std::fs::write(dir(&t, "Sync").join("lock-0000000000000000.json"), String::from_utf8(fake.bytes().unwrap()).unwrap()).unwrap();
    assert!(a.sync(T + 20).is_err());
    // it is asked for, and the user tries again when it has come: nothing is deleted before
    assert_eq!(a.guard(|f, g, k, c| synclock::protect(f, g, NEW, true, k, c)), Err("notYet"));
    std::fs::rename(&stub, away).unwrap();
    a.guard(|f, g, k, c| synclock::protect(f, g, NEW, true, k, c)).unwrap();
    a.sync(T + 21).unwrap();
    let mut names: Vec<String> = place(&a).list(&FixedClouds::default()).into_iter().map(|x| x.0).collect();
    names.sort();
    assert_eq!(names, [BACKUP, two]);
}

/// The cloud brings files in any order, and somebody can take the lock away: sealed files without a lock are no open folder.
#[test]
fn sealed_files_without_a_lock_are_waited_for() {
    let (t, mut a, _b) = two_locked("order");
    let lock = dir(&t, "Sync").join(format!("lock-{}.json", a.c.guard.id.clone().unwrap()));
    let kept = std::fs::read(&lock).unwrap();
    std::fs::remove_file(&lock).unwrap();
    let before = all(&t);
    // a PC that is new here
    let mut c = t.pc("c");
    assert_eq!((c.err(T + 20), all(&t)), ("lockWait".to_string(), before.clone()));
    // one that had another folder meanwhile, and so forgot the password of this one
    a.c.guard = Guard::default();
    assert_eq!((a.err(T + 21), all(&t)), ("lockWait".to_string(), before.clone()));
    assert!(synclock::is_locked(&t.0.join("cloud"), &FixedClouds::default()));
    // the lock arrives
    std::fs::write(&lock, &kept).unwrap();
    assert_eq!(c.err(T + 22), synclock::ASK);
    c.unlock(PW).unwrap();
    c.sync(T + 23).unwrap();
    assert!(c.fav("steam:1"));
    assert_closed(&t, &[&a, &c]);
    // it never comes: after a day the user may go on without a password, and is not asked again
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileTimesExt;
        std::fs::remove_file(&lock).unwrap();
        let old = SystemTime::now() - Duration::from_secs(3 * 86_400);
        for e in std::fs::read_dir(dir(&t, "Sync")).unwrap().flatten() {
            let f = std::fs::File::options().write(true).open(e.path()).unwrap();
            f.set_times(std::fs::FileTimes::new().set_modified(old).set_created(old)).unwrap();
        }
        let before = all(&t);
        let mut d = t.pc("d");
        assert_eq!((d.err(T + 30), all(&t)), (synclock::GONE.to_string(), before));
        d.unprotect(Some(synclock::GONE)).unwrap();
        d.sync(T + 31).unwrap();
        d.sync(T + 32).unwrap();
        // the lock comes after all: asked, as always
        std::fs::write(&lock, &kept).unwrap();
        assert_eq!(d.err(T + 33), synclock::ASK);
    }
}

/// A folder that is in use without a password: one odd file in it stops nobody.
#[test]
fn a_sealed_file_put_into_an_open_folder_stops_nobody_there() {
    let (t, mut a, _b) = two("strayfile");
    let (_, k) = crate::synckey::LockFile::make("somebody else", None).unwrap();
    std::fs::write(dir(&t, "Sync").join(k.file_name(Kind::Library, "x")), k.seal(Kind::Library, "x", b"{}").unwrap()).unwrap();
    a.set_fav("steam:2", true);
    a.sync(T + 20).unwrap();
}

/// `cargo test --release ... -- --ignored measure`: size and time of a run with a large library, open and protected.
#[test]
#[ignore = "only to measure"]
fn measure() {
    // what a password entry costs outside of the tests, see COST in synckey.rs
    let (from, mut out) = (Instant::now(), [0u8; 64]);
    let params = argon2::Params::new(128 * 1024, 4, 1, Some(64)).unwrap();
    argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params).hash_password_into(b"x", &[1; 16], &mut out).unwrap();
    println!("password: {:?}", from.elapsed());
    let t = Tmp::new("measure");
    let mut a = t.pc("a");
    let games = (0..3000).map(|i| hex_core::ScannedGame::new(hex_core::Source::Steam, i.to_string(), format!("Game number {i}"), true)).collect();
    let info = hex_core::LauncherInfo { installed: true, exe: None };
    a.s().apply_scan(vec![hex_sources::ScanReport { source: hex_core::Source::Steam, info, result: Ok(games) }]).unwrap();
    for i in 0..3000 {
        let id = format!("steam:{i}");
        a.s().set_favorite(&id, true).unwrap();
        for s in 0..5 {
            a.s().record_session(&id, Session { start: 10_000 * (s + 1), secs: 600 }).unwrap();
        }
    }
    let size = |t: &Tmp| all(t).iter().filter(|(n, _)| !n.contains("lock-")).map(|(_, b)| b.len()).sum::<usize>();
    let time = |a: &mut Pc, what: &str, at: i64| {
        let mut all_runs = Vec::new();
        for i in 0..9 {
            a.set_fav("steam:1", i % 2 == 0);
            let from = Instant::now();
            a.sync(at + i * 1000).unwrap();
            all_runs.push(from.elapsed());
        }
        all_runs.sort();
        println!("{what}: {} bytes, {:?} per run", size(&t), all_runs[4]);
    };
    time(&mut a, "open", T);
    a.protect(PW).unwrap();
    time(&mut a, "protected", T + 100_000);
}
