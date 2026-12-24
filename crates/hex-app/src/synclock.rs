//! Is the shared folder protected with a password, and with which one? Setting, changing and removing it, and everything that must hold
//! when that breaks off in the middle or another computer was away meanwhile. The cryptography is in `synckey`.
//!
//! The rules:
//! * Every time a password is set there is a new key with an id of its own. The folder has `lock-<id>.json`; `sync.json` here remembers
//!   the id, so a folder that suddenly has no lock is never taken for an open one.
//! * With a key only files sealed with it are read and written. Without one, a folder with a lock is neither read nor written.
//! * What is replaced (open files, files of the old key) is deleted only after this computer has written everything again. The library
//!   of a computer that is away is on that computer; it joins again with the password.

use crate::syncfolder::{self, Entry};
use crate::synckey::{self, Key, Kind, LockFile};
use hex_platform::{CloudFolders, SecretStore};
use hex_store::saves::travel::shelf::{self, Carried, Cover, FolderShelf, Kept, Open};
use hex_store::sealed::{self, BadFile};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// What stops a run until the user has said something; `sync.js` has a text for each.
pub const ASK: &str = "askPassword";
pub const CHANGED: &str = "passwordChanged";
pub const GONE: &str = "passwordGone";
/// A lock is there but cannot be read yet.
const WAIT: &str = "lockWait";
const WRONG: &str = "wrongPassword";
/// Lock files looked into, and passwords tried on them, per call: somebody may have put hundreds there.
const MAX_LOCKS: usize = 6;
/// Saves are written again a few at a time, so that a run ends; the rest is for the next one.
const CARRY: Duration = Duration::from_secs(60);
/// Locks that stop counting when a password is set; more of them than this, and the folder cannot be started anew.
const MAX_RETIRED: usize = 10_000;

/// Part of `sync.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Guard {
    /// The key this computer uses.
    pub id: Option<String>,
    /// Its lock file, to put it back when somebody deletes it.
    file: Option<LockFile>,
    /// The folder had a lock and this computer never got the key.
    asks: bool,
    /// This computer takes part in the folder without a password. Before that, sealed files without a lock are no open folder.
    plain: bool,
    /// Keys that no longer count.
    retired: Vec<String>,
    /// The password was just set, changed or removed: what is left to do.
    pub sweep: Option<Sweep>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Sweep {
    /// The password was taken off: the lock it had.
    from: Option<LockFile>,
    /// Backups to write again: file name and checksum of what was in it then, so that nothing put there later gets in.
    backups: Vec<(String, String)>,
    /// The same for game saves: game, computer and checksum of the state.
    saves: Vec<(String, String, String)>,
    /// The old password is lost: what only it can open goes.
    anew: bool,
}

impl Guard {
    fn retire(&mut self, id: &str) {
        // full only when somebody floods the folder; the own ones always get in, see `retire_own`
        if self.retired.len() < MAX_RETIRED && !self.is_retired(id) {
            self.retired.push(id.to_string());
        }
    }
    /// The key this computer used until now.
    fn retire_own(&mut self, id: &str) {
        if !self.is_retired(id) {
            self.retired.push(id.to_string());
        }
    }
    fn is_retired(&self, id: &str) -> bool {
        self.retired.iter().any(|r| r == id)
    }
}

/// Where keys are kept: the secret store of the system, and this process while there is none.
pub struct Keys<'a> {
    pub store: &'a dyn SecretStore,
    /// With whether the store has it too.
    pub memory: &'a Mutex<BTreeMap<String, (Key, bool)>>,
}

static MEMORY: Mutex<BTreeMap<String, (Key, bool)>> = Mutex::new(BTreeMap::new());

pub fn keys() -> Keys<'static> {
    Keys { store: crate::platform::get().secrets(), memory: &MEMORY }
}

fn secret_name(id: &str) -> String {
    format!("sync-folder.{id}")
}

impl Keys<'_> {
    fn get(&self, id: &str) -> Option<Key> {
        let mut m = self.memory.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((k, _)) = m.get(id) {
            return Some(k.clone());
        }
        let k = Key::from_secret(id, &self.store.get(&secret_name(id)).ok()??)?;
        m.insert(id.into(), (k.clone(), true));
        Some(k)
    }

    fn put(&self, k: &Key) {
        let kept = self.store.support().is_usable() && self.store.set(&secret_name(&k.id), &k.secret()).is_ok();
        self.memory.lock().unwrap_or_else(|e| e.into_inner()).insert(k.id.clone(), (k.clone(), kept));
    }

    pub fn forget(&self, id: &str) {
        self.memory.lock().unwrap_or_else(|e| e.into_inner()).remove(id);
        let _ = self.store.delete(&secret_name(id));
    }

    /// The system could not keep it: the user is asked again after each start.
    pub fn only_now(&self, g: &Guard) -> bool {
        g.id.as_ref().is_some_and(|id| self.memory.lock().unwrap_or_else(|e| e.into_inner()).get(id).is_some_and(|(_, kept)| !kept))
    }
}

struct Locks {
    /// Locks that count, whether they can be read or not.
    ids: Vec<String>,
    files: Vec<LockFile>,
    /// Words that a password was taken off.
    open: Vec<LockFile>,
}

impl Locks {
    /// Another lock has the word. Of two that were made at the same time it is always the same one; and where the own one is gone and
    /// there is another, only the user can tell.
    fn outdo(&self, me: &str, mine_is_there: bool) -> bool {
        self.ids.iter().any(|i| i != me && (!mine_is_there || i.as_str() < me))
    }
}

fn read_locks(folder: &Path, g: &Guard, clouds: &dyn CloudFolders) -> Result<Locks, &'static str> {
    let mut out = Locks { ids: Vec::new(), files: Vec::new(), open: Vec::new() };
    let mut all: Vec<(String, bool, Entry)> = syncfolder::entries(folder, syncfolder::SYNC, clouds)
        .map_err(|_| "noFolder")?
        .into_iter()
        .filter_map(|e| synckey::lock_name(&e.name).map(|(id, open)| (id, open, e)))
        .filter(|(id, ..)| !g.is_retired(id))
        .collect();
    let own = |id: &str| g.id.as_deref() == Some(id);
    all.sort_by_key(|(id, open, e)| (!own(id), *open, e.away, e.name.clone()));
    let mut tries = 0;
    for (id, open, e) in all {
        if !open && !out.ids.contains(&id) {
            out.ids.push(id.clone());
        }
        if e.away {
            clouds.request(&e.path);
            continue;
        }
        tries += 1;
        if tries > MAX_LOCKS * 2 {
            continue;
        }
        match sealed::read_limited(&e.path).and_then(|b| LockFile::parse(&b)) {
            Ok(f) if f.id == id && f.open == open => if open { &mut out.open } else { &mut out.files }.push(f),
            _ => {}
        }
    }
    Ok(out)
}

/// May the folder be read and written, and with which key? The guard comes back with what was learned; it has to be saved also when the
/// answer is an error.
pub fn look(folder: &Path, g: &Guard, keys: &Keys, clouds: &dyn CloudFolders) -> (Guard, Result<Option<Key>, &'static str>) {
    let mut g = g.clone();
    let r = look_at(folder, &mut g, keys, clouds);
    (g, r)
}

fn look_at(folder: &Path, g: &mut Guard, keys: &Keys, clouds: &dyn CloudFolders) -> Result<Option<Key>, &'static str> {
    let there = read_locks(folder, g, clouds)?;
    let Some(me) = g.id.clone() else {
        if !there.ids.is_empty() {
            g.asks = true;
            return Err(if there.files.is_empty() { WAIT } else { ASK });
        }
        if g.asks {
            return Err(GONE);
        }
        let from = g.sweep.as_ref().and_then(|s| s.from.as_ref());
        if from.is_some_and(|f| keys.get(&f.id).is_none()) {
            return Err(ASK);
        }
        if !g.plain {
            // the lock is still on its way, or somebody took it
            match sealed_left(folder, g, clouds) {
                Some(true) => return Err(WAIT),
                Some(false) => return Err(GONE),
                None => g.plain = true,
            }
        }
        return Ok(None);
    };
    let key = keys.get(&me).ok_or(ASK)?;
    if there.open.iter().any(|f| f.is_from(&key)) {
        return Err(GONE);
    }
    if there.files.iter().any(|f| f.id != me && f.follows(&key)) {
        return Err(CHANGED);
    }
    let mine = there.files.iter().any(|f| f.id == me && f.is_from(&key));
    if there.outdo(&me, mine) {
        let known = there.files.iter().any(|f| f.id != me);
        return Err(if known { CHANGED } else { WAIT });
    }
    if !mine {
        // somebody deleted or spoiled the lock
        write_lock(folder, g.file.as_ref().ok_or(ASK)?)?;
    }
    Ok(Some(key))
}

/// Are there files sealed with a key that still counts, and did one of them come within a day?
fn sealed_left(folder: &Path, g: &Guard, clouds: &dyn CloudFolders) -> Option<bool> {
    let list = syncfolder::entries(folder, syncfolder::SYNC, clouds).unwrap_or_default();
    let counts = |e: &Entry| {
        let id = || read_head(&e.path, 16).and_then(|b| synckey::key_id(&b));
        synckey::is_sealed_name(&e.name) && (e.away || id().is_some_and(|i| !g.is_retired(&i)))
    };
    // clouds keep the time a file was written, so the time it came here counts too
    let fresh = |e: &Entry| {
        let m = std::fs::metadata(&e.path).ok();
        let times = m.map(|m| [m.modified().ok(), m.created().ok()]).unwrap_or_default();
        e.away || times.into_iter().flatten().any(|t| t.elapsed().map_or(true, |d| d.as_secs() < 86_400))
    };
    list.iter().filter(|e| counts(e)).map(fresh).reduce(|a, b| a || b)
}

pub fn write_lock(folder: &Path, f: &LockFile) -> Result<(), &'static str> {
    let write = || sealed::write_atomic(&syncfolder::sync_dir(folder).ok()?.join(f.file_name()), &f.bytes()?).ok();
    write().ok_or("noWrite")
}

/// Can be called for any folder: is there a lock in it, or something that needs one?
pub fn is_locked(folder: &Path, clouds: &dyn CloudFolders) -> bool {
    let list = syncfolder::entries(folder, syncfolder::SYNC, clouds).unwrap_or_default();
    list.iter().any(|e| synckey::lock_name(&e.name).is_some_and(|(_, open)| !open)) || sealed_left(folder, &Guard::default(), clouds).is_some()
}

/// A password typed on this computer for a folder that has one.
pub fn unlock(folder: &Path, g: &Guard, password: &str, keys: &Keys, clouds: &dyn CloudFolders) -> Result<Guard, &'static str> {
    let there = read_locks(folder, g, clouds)?;
    let from = g.sweep.as_ref().and_then(|s| s.from.clone()).filter(|_| g.id.is_none());
    let mut tries: Vec<LockFile> = there.files.iter().take(MAX_LOCKS).cloned().collect();
    tries.extend(g.file.clone().filter(|f| !there.files.iter().any(|t| t.id == f.id)));
    tries.extend(from.clone());
    for f in tries {
        let Some(key) = f.unlock(password) else { continue };
        let mut g = g.clone();
        if from.as_ref().is_some_and(|x| x.id == f.id) {
            keys.put(&key);
            return Ok(g);
        }
        if g.id.as_ref() == Some(&f.id) {
            // the right one once, but the folder has another now. If that is not the user's, the folder is started anew: to go on with
            // this one would leave two groups of computers that do not see each other
            let mine = there.files.iter().any(|x| x.id == f.id && x.is_from(&key));
            if there.files.iter().any(|x| x.id != f.id && x.follows(&key)) || there.outdo(&f.id, mine) {
                continue;
            }
        } else if let Some(old) = g.id.replace(f.id.clone()) {
            g.retire_own(&old);
            keys.forget(&old);
        }
        keys.put(&key);
        (g.file, g.asks, g.plain) = (Some(f), false, false);
        return Ok(g);
    }
    Err(WRONG)
}

/// Backups in the folder that this computer can read, as they are now.
fn backups_now(folder: &Path, key: Option<&Key>, clouds: &dyn CloudFolders) -> Result<Vec<(String, String)>, &'static str> {
    let mut out = Vec::new();
    let mut away = false;
    for e in syncfolder::entries(folder, syncfolder::BACKUPS, clouds).map_err(|_| "noFolder")? {
        let ours = if key.is_some() { synckey::is_sealed_name(&e.name) } else { crate::backup::valid_name(&e.name) };
        if !ours {
            continue;
        }
        if e.away {
            clouds.request(&e.path);
            away = true;
        } else if let Some((_, b)) = sealed::read_limited(&e.path).ok().and_then(|b| plain_of(key, &e.name, b)) {
            out.push((e.name, hex_store::sealed_sha(&b)));
        }
    }
    if away {
        Err("notYet")
    } else {
        Ok(out)
    }
}

fn cover(key: Option<&Key>) -> &dyn Cover {
    key.map_or(&Open, |k| k)
}

/// Game saves in the folder that are whole, of every computer. The folder may hold the only copy of a computer that is gone: nothing is
/// decided while one is on its way.
fn saves_now(folder: &Path, key: Option<&Key>, clouds: &dyn CloudFolders) -> Result<Vec<(String, String, String)>, &'static str> {
    let all = FolderShelf { folder: folder.into(), cover: cover(key), clouds }.kept().map_err(|_| "noFolder")?.ok_or("notYet")?;
    Ok(all.into_iter().map(|k| (k.game, k.device, k.sum)).collect())
}

/// Real name and content of a backup.
fn plain_of(key: Option<&Key>, name: &str, bytes: Vec<u8>) -> Option<(String, Vec<u8>)> {
    match key {
        Some(k) => k.open(Kind::Backup, name, &bytes).filter(|(n, _)| crate::backup::valid_name(n)),
        None => Some((name.to_string(), bytes)),
    }
}

/// A new password. The guard that comes back has to be saved before anything is written to the folder: from then on this computer
/// writes nothing open, and what is left to do is done by the next run, whenever that is. `anew`: the folder is locked with a password
/// nobody knows any more, and starts from what is on this computer.
pub fn protect(folder: &Path, g: &Guard, password: &str, anew: bool, keys: &Keys, clouds: &dyn CloudFolders) -> Result<Guard, &'static str> {
    if password.chars().count() < synckey::MIN_LETTERS || password.len() > 1000 {
        return Err("weakPassword");
    }
    let mut g = g.clone();
    let old = g.id.as_ref().and_then(|id| keys.get(id));
    let mut saves = match (anew, &old) {
        (true, None) => Vec::new(),
        _ => saves_now(folder, old.as_ref(), clouds)?,
    };
    let mut backups = match (anew, &old) {
        (true, None) => Vec::new(),
        // also when the folder starts anew: what this computer can read is not lost, so one that is away is waited for
        _ => backups_now(folder, old.as_ref(), clouds)?,
    };
    match &g.sweep {
        // what the last change left to do needs the key before this one
        Some(_) if !anew => return Err("notYet"),
        Some(s) => {
            backups.extend(s.backups.iter().filter(|(n, _)| !synckey::is_sealed_name(n)).cloned());
            saves.extend(s.saves.iter().cloned());
        }
        None => {}
    }
    let (file, key) = LockFile::make(password, old.as_ref().zip(g.file.as_ref())).ok_or("failed")?;
    if let Some(id) = g.id.clone() {
        g.retire_own(&id);
    }
    read_locks(folder, &g, clouds)?.ids.iter().for_each(|id| g.retire(id));
    keys.put(&key);
    (g.id, g.file, g.asks, g.plain) = (Some(key.id), Some(file), false, false);
    g.sweep = Some(Sweep { from: None, backups, saves, anew });
    Ok(g)
}

/// Takes the password off, or goes along with another computer that did. Saved first, as with [`protect`].
pub fn unprotect(folder: &Path, g: &Guard, state: Option<&str>, keys: &Keys, clouds: &dyn CloudFolders) -> Result<Guard, &'static str> {
    let mut g = g.clone();
    let (id, file) = (g.id.take(), g.file.take());
    (g.asks, g.plain) = (false, true);
    if let Some(id) = &id {
        g.retire_own(id);
    }
    if state == Some(GONE) {
        g.sweep = None;
        id.iter().for_each(|i| keys.forget(i));
        return Ok(g);
    }
    if g.sweep.is_some() {
        return Err("notYet"); // setting it is not through
    }
    let key = id.and_then(|i| keys.get(&i)).ok_or(ASK)?;
    g.sweep = Some(Sweep { from: file, backups: backups_now(folder, Some(&key), clouds)?, saves: saves_now(folder, Some(&key), clouds)?, anew: false });
    Ok(g)
}

fn starts_with_id(n: &str) -> bool {
    n.get(..16).is_some_and(|s| s.bytes().all(|b| b.is_ascii_hexdigit())) && n.to_ascii_lowercase().ends_with(".json")
}

/// After a run that wrote everything of this computer: what may not stay in the folder goes. `pictures` = all pictures are written.
/// When all is done the new guard comes back, to be saved, and then the keys to [`Keys::forget`].
pub fn clean(
    folder: &Path,
    g: &Guard,
    key: Option<&Key>,
    device: &str,
    pictures: bool,
    keys: &Keys,
    clouds: &dyn CloudFolders,
) -> Option<(Guard, Vec<String>)> {
    let id_of = |e: &Entry| (!e.away).then(|| read_head(&e.path, 16)).flatten().and_then(|b| synckey::key_id(&b));
    let retired = |e: &Entry| synckey::is_sealed_name(&e.name) && id_of(e).is_some_and(|i| g.is_retired(&i));
    let from = g.sweep.as_ref().and_then(|s| s.from.as_ref()).and_then(|f| Some((f, keys.get(&f.id)?)));
    // the word first, then the lock goes: the others must not think it was stolen
    if let Some((f, k)) = &from {
        write_lock(folder, &f.opened(k)?).ok()?;
    }
    let list = |what: &str| syncfolder::entries(folder, what, clouds).unwrap_or_default();
    for e in list(syncfolder::SYNC) {
        let gone = match synckey::lock_name(&e.name) {
            Some((id, open)) => g.is_retired(&id) && (!open || key.is_some()),
            None if starts_with_id(&e.name) => key.is_some() && (g.sweep.is_some() || e.name.to_ascii_lowercase().starts_with(device)),
            None => retired(&e),
        };
        if gone {
            syncfolder::remove(&e.path);
        }
    }
    let sweep = g.sweep.as_ref()?;
    if !pictures {
        return None;
    }
    for e in list(syncfolder::PICTURES) {
        if key.is_some() && syncfolder::is_picture_name(&e.name) || retired(&e) {
            syncfolder::remove(&e.path);
        }
    }
    let old = match key {
        Some(k) => g.file.as_ref().and_then(|f| f.before(k)),
        None => None,
    }
    .or(from.map(|(_, k)| k));
    let there = list(syncfolder::BACKUPS);
    let mut all = carry_saves(folder, sweep, old.as_ref(), key, clouds);
    all = all && clear_saves(folder, g, key, clouds).unwrap_or(false);
    for (name, sum) in &sweep.backups {
        // not there: done by an earlier run that broke off
        if let Some(e) = there.iter().find(|e| e.name == *name) {
            all &= !e.away && rewrite(e, sum, old.as_ref(), key).is_some();
        }
    }
    if sweep.anew {
        // one of the old key that came only now is no garbage
        let known = |e: &Entry| old.as_ref().is_some_and(|k| id_of(e).as_ref() == Some(&k.id));
        there.iter().filter(|e| retired(e) && !known(e)).for_each(|e| syncfolder::remove(&e.path));
    }
    if !all {
        return None;
    }
    let ids = sweep.from.iter().map(|f| f.id.clone()).chain(old.map(|k| k.id)).collect();
    Some((Guard { sweep: None, ..g.clone() }, ids))
}

/// Game saves from the old state of the folder into the new one. `false`: not through yet.
fn carry_saves(folder: &Path, sweep: &Sweep, old: Option<&Key>, new: Option<&Key>, clouds: &dyn CloudFolders) -> bool {
    let shelf = |k| FolderShelf { folder: folder.into(), cover: cover(k), clouds };
    // set for the first time: they lie open. Started anew over a change that was not through: open ones and sealed ones
    let from: Vec<FolderShelf> = [new.is_some().then_some(None), old.map(Some)].into_iter().flatten().map(shelf).collect();
    let (to, mut spent) = (shelf(new), Duration::ZERO);
    static NR: AtomicU64 = AtomicU64::new(0);
    let tmp = std::env::temp_dir().join(format!("hex-carry-{}-{}", std::process::id(), NR.fetch_add(1, Ordering::Relaxed)));
    sweep.saves.iter().all(|(game, device, sum)| {
        let k = Kept { game: game.clone(), device: device.clone(), sum: sum.clone() };
        from.iter().all(|f| {
            let began = Instant::now();
            let r = if spent < CARRY { f.carry(&k, &to, &tmp).unwrap_or(Carried::Later) } else { Carried::Later };
            // looking at what is through already does not count, or many large saves would never end
            spent += if r == Carried::Written { began.elapsed() } else { Duration::ZERO };
            r != Carried::Later
        })
    })
}

/// What is written again goes, and what was never noted: nothing open stays in a folder with a password, nothing of a key that no
/// longer counts anywhere. `false`: something is left.
fn clear_saves(folder: &Path, g: &Guard, key: Option<&Key>, clouds: &dyn CloudFolders) -> std::io::Result<bool> {
    let mut done = key.is_none() || FolderShelf { folder: folder.into(), cover: &Open, clouds }.clear()?;
    for dir in shelf::folders(folder)? {
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let old = |n: &str| synckey::is_sealed_name(n) && read_head(&e.path(), 16).and_then(|b| synckey::key_id(&b)).is_some_and(|i| g.is_retired(&i));
            if old(&e.file_name().to_string_lossy()) {
                syncfolder::remove(&e.path());
                done &= !e.path().exists();
            }
        }
        let _ = std::fs::remove_dir(&dir); // only when it is empty
    }
    Ok(done)
}

/// One backup from the old state of the folder into the new one, with its time. `None`: try again later.
fn rewrite(e: &Entry, sum: &str, old: Option<&Key>, new: Option<&Key>) -> Option<()> {
    let bytes = sealed::read_limited(&e.path).ok()?;
    let sealed_now = synckey::is_sealed_name(&e.name);
    let Some((real, b)) = plain_of(old.filter(|_| sealed_now), &e.name, bytes).filter(|(_, b)| hex_store::sealed_sha(b) == sum) else {
        return Some(()); // not what was there: stays as it is, and no Hex reads it
    };
    let to = Place { folder: PathBuf::new(), key: new.cloned() }.put_in(e.path.parent()?, &real, &b).ok()?;
    if let Some(t) = std::fs::metadata(&e.path).ok().and_then(|m| m.modified().ok()) {
        let _ = std::fs::File::options().write(true).open(&to).and_then(|f| f.set_modified(t));
    }
    let again = sealed::read_limited(&to).ok().and_then(|b| plain_of(new, &to.file_name()?.to_string_lossy(), b))?;
    (again.1 == b).then(|| syncfolder::remove(&e.path))
}

fn read_head(p: &Path, n: usize) -> Option<Vec<u8>> {
    use std::io::Read;
    // asked before opening: opening a pipe would wait for ever
    if !std::fs::metadata(p).ok()?.is_file() {
        return None;
    }
    let mut b = Vec::new();
    std::fs::File::open(p).ok()?.take(n as u64).read_to_end(&mut b).ok()?;
    Some(b)
}

/// The backups of the shared folder, open or sealed.
#[derive(Clone)]
pub struct Place {
    pub folder: PathBuf,
    pub key: Option<Key>,
}

impl Place {
    pub fn put(&self, name: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
        self.put_in(&syncfolder::backups_dir(&self.folder)?, name, bytes)
    }

    fn put_in(&self, dir: &Path, name: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
        let Some(k) = &self.key else {
            sealed::write_atomic(&dir.join(name), bytes)?;
            return Ok(dir.join(name));
        };
        let b = k.seal(Kind::Backup, name, bytes).ok_or_else(|| std::io::Error::other("cannot seal"))?;
        let to = dir.join(k.file_name(Kind::Backup, name));
        sealed::write_atomic(&to, &b)?;
        Ok(to)
    }

    /// Real name and path of those that can be read now; the others are asked for.
    pub fn list(&self, clouds: &dyn CloudFolders) -> Vec<(String, PathBuf)> {
        let mut out = Vec::new();
        for e in syncfolder::entries(&self.folder, syncfolder::BACKUPS, clouds).unwrap_or_default() {
            if synckey::is_sealed_name(&e.name) != self.key.is_some() {
                continue;
            }
            if e.away {
                clouds.request(&e.path);
                continue;
            }
            let real = match &self.key {
                Some(k) => read_head(&e.path, synckey::HEAD).and_then(|b| k.open_name(Kind::Backup, &e.name, &b)),
                None => Some(e.name),
            };
            out.extend(real.filter(|n| crate::backup::valid_name(n)).map(|n| (n, e.path)));
            if out.len() >= syncfolder::MAX_FILES {
                break;
            }
        }
        out
    }

    pub fn read(&self, path: &Path) -> Result<Vec<u8>, BadFile> {
        let b = sealed::read_limited(path)?;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        plain_of(self.key.as_ref(), &name, b).map(|x| x.1).ok_or(BadFile::Damaged)
    }
}
