//! Bringing the store sign-ins of the user to the user's next computer, through a folder both can reach. No network of our own.
//!
//! The new device asks (`ask`) and shows a code. The user types it on the device that has the sign-ins (`give`), which puts the
//! answer into the folder. The new device takes it in (`tick`) and deletes the files. See docs/SIGNIN-TRANSFER.md.
//!
//! Folder: `Hex Launcher/Sign-in/*.json`, next to the library's `Sync`. A file is known by its content, not by its name: clouds rename copies.
//! A request can be answered once, an answer opened once and only by the device that asked, both within `TTL`.
pub mod apart;
pub mod seal;

use crate::accounts::{can_sign_in, Accounts};
use crate::error::AccError;
use crate::vault::{write_atomic, Credential};
use crate::xbox;
pub use apart::{can_give, Stores};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use hex_core::Source;
use seal::{Code, File, SealError, Step, Waiting};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const DIR: &str = "Hex Launcher/Sign-in";
const DAY: i64 = 86_400;
/// A request and its answer are good for three days: long enough for a computer that is off until tomorrow.
pub const TTL: i64 = 3 * DAY;
/// How long "sign out there" waits for a device that does not come back.
const BYE_TTL: i64 = 180 * DAY;
pub const MAX_FILE: u64 = 256 * 1024;
const MAX_FILES: usize = 200;

/// The sign-ins Hex may have, in the order of the launcher bar.
pub const KEYS: [&str; 5] = ["steam", "epic", "gog", "ea", xbox::VAULT_KEY];

fn source(key: &str) -> Option<Source> {
    Source::ALL.iter().copied().find(|s| s.as_str() == key && can_sign_in(*s))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fail {
    NoFolder,
    NoWrite,
    /// The protected storage of the system does not take anything.
    NoVault,
    WrongCode,
    Damaged,
    Expired,
    /// The clocks of the two computers are more than a day apart.
    Clock,
    /// Answered already, or taken back.
    Gone,
    Newer,
    /// No sign-in here that could be sent.
    Nothing,
    Network,
    Failed,
}

impl Fail {
    /// The UI has a text for each.
    pub fn code(self) -> &'static str {
        match self {
            Fail::NoFolder => "noFolder",
            Fail::NoWrite => "noWrite",
            Fail::NoVault => "noVault",
            Fail::WrongCode => "wrongCode",
            Fail::Damaged => "damaged",
            Fail::Expired => "expired",
            Fail::Clock => "clock",
            Fail::Gone => "gone",
            Fail::Newer => "newer",
            Fail::Nothing => "nothing",
            Fail::Network => "network",
            Fail::Failed => "failed",
        }
    }
}

impl From<SealError> for Fail {
    fn from(e: SealError) -> Fail {
        match e {
            SealError::WrongCode => Fail::WrongCode,
            SealError::Damaged => Fail::Damaged,
            SealError::Newer => Fail::Newer,
            SealError::System => Fail::Failed,
        }
    }
}

type Res<T> = Result<T, Fail>;

/// One store on another device.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Item {
    pub store: String,
    pub name: Option<String>,
    pub user_id: Option<String>,
}

/// Two devices that did a transfer.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Link {
    pub id: String,
    /// Name of the other device.
    pub label: String,
    pub at: i64,
    /// This device gave the sign-ins. Only that side can ask the other one to sign out.
    pub gave: bool,
    /// What was signed in over there by the transfer.
    pub items: Vec<Item>,
    key: String,
    /// The user removed the device here at this time; the other one has not answered yet.
    pub bye_at: Option<i64>,
}

impl std::fmt::Debug for Link {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Link").field("id", &self.id).field("gave", &self.gave).finish_non_exhaustive()
    }
}

impl Link {
    fn key(&self) -> Option<seal::LinkKey> {
        B64.decode(&self.key).ok()?.try_into().ok()
    }
}

/// The part of the vault that belongs to transfers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Handover {
    pub waiting: Option<Waiting>,
    pub links: Vec<Link>,
    /// Stores the other device named and the user has to sign in to here.
    pub todo: Vec<Item>,
    /// Requests that were answered or refused here: (id, until when to remember). An old copy of the file may come back.
    seen: Vec<(String, i64)>,
}

impl Handover {
    pub fn is_empty(&self) -> bool {
        *self == Handover::default()
    }
}

/// The sealed content of `give`.
#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Load {
    label: String,
    keys: Vec<(String, Credential)>,
    /// Signed in on the old device, to be signed in by hand on the new one.
    by_hand: Vec<Item>,
}

// ---- the folder

struct Found {
    path: PathBuf,
    file: File,
}

#[derive(Default)]
struct Folder {
    files: Vec<Found>,
    newer: bool,
}

/// Where requests and answers may lie in the chosen folder. New ones go into the first.
pub fn places(folder: &Path) -> Vec<PathBuf> {
    let main = folder.join(DIR);
    let (home, what) = DIR.split_once('/').unwrap_or((DIR, ""));
    let mut v = hex_platform::clouds::own_folders(folder, home, what).unwrap_or_default();
    v.retain(|p| *p != main);
    v.insert(0, main);
    v
}

fn read(dir: &Path) -> Folder {
    let mut out = Folder::default();
    let places = places(dir.ancestors().nth(2).unwrap_or(dir));
    for e in places.iter().flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten().take(MAX_FILES)) {
        let path = e.path();
        // a file that is only in the cloud waits until the caller has had it brought: opening it could hang without a network
        let fits = path.extension().is_some_and(|x| x.eq_ignore_ascii_case("json"))
            && std::fs::metadata(&path).is_ok_and(|m| m.is_file() && m.len() <= MAX_FILE && !hex_platform::files::is_offline(&m));
        if !fits {
            continue;
        }
        // locked, half copied: read again at the next run
        let mut bytes = Vec::new();
        if std::fs::File::open(&path).and_then(|f| f.take(MAX_FILE).read_to_end(&mut bytes)).is_err() {
            continue;
        }
        match File::parse(&bytes) {
            Ok(Some(file)) => out.files.push(Found { path, file }),
            Err(SealError::Newer) => out.newer = true,
            _ => {}
        }
    }
    out
}

fn dir_of(folder: &Path) -> Res<PathBuf> {
    // a drive that is not there must not be replaced by a new folder
    if !folder.is_dir() {
        return Err(Fail::NoFolder);
    }
    let dir = folder.join(DIR);
    if !dir.is_dir() {
        std::fs::create_dir_all(&dir).map_err(|_| Fail::NoWrite)?;
    }
    Ok(dir)
}

fn put(dir: &Path, name: &str, bytes: &[u8]) -> Res<()> {
    write_atomic(&dir.join(name), bytes).map_err(|_| Fail::NoWrite)
}

/// Checked before anything is asked of a store: a session for a file that cannot be written would be lost.
fn check_write(dir: &Path, id: &str) -> Res<()> {
    let p = dir.join(format!("test-{id}.tmp"));
    let ok = std::fs::File::create_new(&p).and_then(|mut f| f.write_all(b"hex")).is_ok();
    let _ = std::fs::remove_file(&p);
    ok.then_some(()).ok_or(Fail::NoWrite)
}

fn remove(files: &[Found], id: &str, steps: &[Step]) {
    for f in files.iter().filter(|f| f.file.id == id && steps.contains(&f.file.step)) {
        let _ = std::fs::remove_file(&f.path);
    }
}

fn age(at: i64, now: i64) -> Res<()> {
    if at > now + DAY {
        Err(Fail::Clock)
    } else if now.saturating_sub(at) > TTL {
        Err(Fail::Expired)
    } else {
        Ok(())
    }
}

// ---- what the screens show

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AskView {
    pub id: String,
    pub label: String,
    pub at: i64,
}

/// Requests of other devices that can be answered here.
pub fn asks(acc: &Accounts, folder: &Path, now: i64) -> Vec<AskView> {
    let h = acc.handover();
    let mut out: Vec<AskView> = Vec::new();
    for f in read(&folder.join(DIR)).files {
        let f = f.file;
        let mine = h.waiting.as_ref().is_some_and(|w| w.id == f.id);
        let known = mine || h.seen.iter().any(|s| s.0 == f.id) || out.iter().any(|a| a.id == f.id);
        if f.step == Step::Ask && !known && age(f.at, now) != Err(Fail::Expired) {
            out.push(AskView { id: f.id, label: f.label, at: f.at });
        }
    }
    out.sort_by(|a, b| b.at.cmp(&a.at).then(a.id.cmp(&b.id)));
    out
}

/// The sign-ins of this device: (store, account name, whether it can be given to another device).
pub fn have(acc: &Accounts) -> Vec<(String, Option<String>, bool)> {
    KEYS.iter().filter_map(|k| acc.named_credential(k).map(|c| (k.to_string(), name_of(acc, k, &c), can_give(k) && c.refresh_token.is_some()))).collect()
}

fn name_of(acc: &Accounts, key: &str, c: &Credential) -> Option<String> {
    source(key).and_then(|s| acc.info(s, false, None).display_name).or_else(|| c.display_name.clone())
}

// ---- the new device

/// Starts a transfer: the code is in `Handover::waiting`. A transfer that was open is given up.
pub fn ask(acc: &Accounts, folder: &Path, label: &str, now: i64) -> Res<()> {
    let dir = dir_of(folder)?;
    let old = acc.handover().waiting;
    let w = seal::ask(label, now)?;
    let (id, bytes) = (w.id.clone(), w.ask_file().to_vec());
    // the vault first: without it the answer could never be opened
    acc.transact(|_, h| h.waiting = Some(w)).map_err(|_| Fail::NoVault)?;
    if let Some(o) = old {
        remove(&read(&dir).files, &o.id, &[Step::Ask, Step::Give]);
    }
    put(&dir, &format!("ask-{id}.json"), &bytes).inspect_err(|_| {
        let _ = acc.transact(|_, h| h.waiting = None);
    })
}

/// Gives the open request up. The code and the private key are gone, so an answer that still arrives stays closed.
pub fn cancel(acc: &Accounts, folder: Option<&Path>) -> Res<()> {
    let Some(w) = acc.handover().waiting else { return Ok(()) };
    acc.transact(|_, h| h.waiting = None).map_err(|_| Fail::NoVault)?;
    if let Some(f) = folder {
        remove(&read(&f.join(DIR)).files, &w.id, &[Step::Ask, Step::Give]);
    }
    Ok(())
}

/// Takes a store off the list of what is left to sign in to.
pub fn todo_done(acc: &Accounts, store: Option<&str>) -> Res<()> {
    acc.transact(|_, h| h.todo.retain(|t| store.is_some_and(|s| s != t.store))).map_err(|_| Fail::NoVault)
}

// ---- the device that has the sign-ins

/// What went over: (store, whether it is signed in there without the user).
pub type Given = Vec<(String, bool)>;

/// Answers a request with the sign-ins of this device. The code comes from the screen of the other one.
pub fn give(acc: &Accounts, folder: &Path, id: &str, code: &str, label: &str, now: i64, stores: &dyn Stores) -> Res<Given> {
    let dir = dir_of(folder)?;
    let code = Code::parse(code).ok_or(Fail::WrongCode)?;
    if acc.handover().seen.iter().any(|s| s.0 == id) {
        return Err(Fail::Gone);
    }
    let files = read(&dir).files;
    let asks: Vec<&File> = files.iter().map(|f| &f.file).filter(|f| f.id == id && f.step == Step::Ask).collect();
    // a second copy with the same id may be a forgery: the code decides which one is real
    let mut to = Err(Fail::Gone);
    let mut from = String::new();
    for f in asks {
        to = age(f.at, now).and_then(|()| seal::open_ask(f, &code).map_err(Fail::from));
        if to.is_ok() {
            from = f.label.clone();
            break;
        }
    }
    let to = to?;
    check_write(&dir, id)?;

    let mut load = Load { label: seal::clean_label(label), ..Default::default() };
    let mut given = Given::new();
    for key in KEYS {
        let gate = source(key).map(|s| acc.sync_lock(s));
        let _one = gate.as_ref().map(|g| g.lock().unwrap_or_else(|e| e.into_inner()));
        let Some(own) = acc.named_credential(key) else { continue };
        let item = Item { store: key.into(), name: name_of(acc, key, &own), user_id: own.user_id.clone() };
        let theirs = apart::session_for_other(key, stores, &own, &|c| acc.put_named_if_present(key, c)).map_err(|e| match e {
            AccError::Network(_) | AccError::RateLimited => Fail::Network,
            AccError::Io(_) | AccError::Crypto(_) => Fail::NoVault,
            _ => Fail::Failed,
        })?;
        given.push((key.into(), theirs.is_some()));
        match theirs {
            Some(mut c) => {
                c.display_name = item.name;
                load.keys.push((key.into(), c));
            }
            None => load.by_hand.push(item),
        }
    }
    for item in stores.elsewhere() {
        given.push((item.store.clone(), false));
        load.by_hand.push(item);
    }
    if given.is_empty() {
        return Err(Fail::Nothing);
    }

    let plain = serde_json::to_vec(&load).map_err(|_| Fail::Failed)?;
    let (file, key) = seal::give(&to, &plain, now)?;
    let items = load.keys.iter().map(|(k, c)| Item { store: k.clone(), name: c.display_name.clone(), user_id: c.user_id.clone() }).collect();
    let link = Link { id: id.into(), label: from, at: now, gave: true, items, key: B64.encode(key), bye_at: None };
    // answered is answered, also when this device dies in the middle: a second answer is never written
    acc.transact(|_, h| {
        h.seen.push((id.into(), now + TTL + 2 * DAY));
        h.links.push(link);
    })
    .map_err(|_| Fail::NoVault)?;
    let part = seal::random_id()?;
    put(&dir, &format!("give-{id}-{}.json", &part[..6]), &file.bytes()).inspect_err(|_| {
        let _ = acc.transact(|_, h| {
            h.links.retain(|l| l.id != id);
            h.seen.retain(|s| s.0 != id);
        });
    })?;
    Ok(given)
}

/// "Not now": this request is not shown again.
pub fn ignore(acc: &Accounts, id: &str, now: i64) -> Res<()> {
    acc.transact(|_, h| h.seen.push((id.into(), now + TTL + 2 * DAY))).map_err(|_| Fail::NoVault)
}

/// Removes a linked device. The side that gave the sign-ins leaves a note, and the other one signs out when its Hex reads it;
/// until then the entry stays (`Link::bye_at`), and removing it once more only forgets it. The other side just forgets.
pub fn unlink(acc: &Accounts, folder: Option<&Path>, id: &str, now: i64) -> Res<()> {
    let Some(l) = acc.handover().links.into_iter().find(|l| l.id == id) else { return Ok(()) };
    if l.gave && l.bye_at.is_none() && !l.items.is_empty() {
        let dir = dir_of(folder.ok_or(Fail::NoFolder)?)?;
        write_bye(&dir, &l, now)?;
        // an answer nobody has taken in yet must not sign in after this
        remove(&read(&dir).files, id, &[Step::Give, Step::Ask]);
        return acc.transact(|_, h| h.links.iter_mut().filter(|x| x.id == id).for_each(|x| x.bye_at = Some(now))).map_err(|_| Fail::NoVault);
    }
    acc.transact(|_, h| h.links.retain(|x| x.id != id)).map_err(|_| Fail::NoVault)
}

fn write_bye(dir: &Path, l: &Link, now: i64) -> Res<()> {
    let key = l.key().ok_or(Fail::Failed)?;
    put(dir, &format!("bye-{}.json", l.id), &seal::note(Step::Bye, &l.id, &key, now)?.bytes())
}

// ---- both, now and then

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Tick {
    /// Stores that are signed in here since this run.
    pub brought: Vec<String>,
    /// The transfer ended, also when every store has to be signed in to by hand.
    pub arrived: bool,
    /// Links whose other side asks this device to sign out of these stores. Call `obeyed` when that is done.
    pub sign_out: Vec<(String, Vec<String>)>,
    /// The open request ran out of time.
    pub expired: bool,
    /// There is an answer that does not open: still copying, or changed on the way.
    pub damaged: bool,
    /// Files of a newer Hex.
    pub newer: bool,
}

pub fn tick(acc: &Accounts, folder: &Path, now: i64) -> Res<Tick> {
    let mut out = Tick::default();
    let mut h = acc.handover();
    if h.waiting.as_ref().is_some_and(|w| age(w.at, now).is_err()) {
        cancel(acc, Some(folder))?;
        h.waiting = None;
        out.expired = true;
    }
    if !folder.is_dir() {
        return Err(Fail::NoFolder);
    }
    let dir = folder.join(DIR);
    let there = read(&dir);
    out.newer = there.newer;
    let files = there.files;
    if let Some(w) = &h.waiting {
        take_in(acc, &dir, &files, w, now, &mut out)?;
    }
    for l in &h.links {
        let Some(key) = l.key() else { continue };
        let real = |s: Step| files.iter().any(|f| f.file.step == s && f.file.id == l.id && seal::note_is_real(&f.file, &key));
        if !l.gave && real(Step::Bye) {
            // an account the user signed in to here by hand is not the one that was brought over
            let same = |i: &&Item| acc.named_credential(&i.store).is_some_and(|c| c.user_id == i.user_id);
            out.sign_out.push((l.id.clone(), l.items.iter().filter(same).map(|i| i.store.clone()).collect()));
        }
        if let Some(at) = l.bye_at {
            if real(Step::Done) || now - at > BYE_TTL {
                acc.transact(|_, h| h.links.retain(|x| x.id != l.id)).map_err(|_| Fail::NoVault)?;
                remove(&files, &l.id, &[Step::Bye, Step::Done]);
            } else if !real(Step::Bye) && dir.is_dir() {
                write_bye(&dir, l, now)?;
            }
        }
    }
    let here = |t: &Item| acc.named_credential(&t.store).is_some();
    if h.todo.iter().any(here) {
        let done: Vec<String> = h.todo.iter().filter(|t| here(t)).map(|t| t.store.clone()).collect();
        acc.transact(|_, h| h.todo.retain(|t| !done.contains(&t.store))).map_err(|_| Fail::NoVault)?;
    }
    if h.seen.iter().any(|s| s.1 < now) {
        acc.transact(|_, h| h.seen.retain(|s| s.1 >= now)).map_err(|_| Fail::NoVault)?;
    }
    // what everybody forgot. Its keys are gone or its time is over, so it opens nothing for anybody.
    for f in &files {
        let life = if matches!(f.file.step, Step::Ask | Step::Give) { TTL + DAY } else { BYE_TTL + DAY };
        if now.saturating_sub(f.file.at) > life {
            let _ = std::fs::remove_file(&f.path);
        }
    }
    Ok(out)
}

fn take_in(acc: &Accounts, dir: &Path, files: &[Found], w: &Waiting, now: i64, out: &mut Tick) -> Res<()> {
    let mut answers = files.iter().filter(|f| f.file.step == Step::Give && f.file.id == w.id).peekable();
    if answers.peek().is_none() {
        // the cloud lost the request, or it never got written
        // `dir` lies two folders deep in the chosen one, see `DIR`
        let folder = dir.ancestors().nth(2).unwrap_or(dir);
        if folder.is_dir() && !files.iter().any(|f| f.file.step == Step::Ask && f.file.id == w.id) {
            put(&dir_of(folder)?, &format!("ask-{}.json", w.id), w.ask_file())?;
        }
        return Ok(());
    }
    let opened = answers.find_map(|f| {
        let (plain, key) = seal::open_give(w, &f.file).ok()?;
        Some((serde_json::from_slice::<Load>(&plain).ok()?, key))
    });
    let Some((load, key)) = opened else {
        out.damaged = true;
        return Ok(());
    };
    let known = |k: &String| KEYS.contains(&k.as_str()) || k == "itch";
    // the sign-ins and the end of the transfer are one write: after a crash an answer is never taken in twice, which would put
    // back a key the store has replaced since
    let brought = acc
        .transact(|have, h| {
            let mut link =
                Link { id: w.id.clone(), label: seal::clean_label(&load.label), at: now, gave: false, items: Vec::new(), key: B64.encode(key), bye_at: None };
            let mut brought = Vec::new();
            for (k, c) in load.keys.into_iter().filter(|(k, _)| known(k) && can_give(k)) {
                // signed in here already: that one stays
                if let std::collections::btree_map::Entry::Vacant(e) = have.entry(k.clone()) {
                    link.items.push(Item { store: k.clone(), name: c.display_name.clone(), user_id: c.user_id.clone() });
                    brought.push((k, c.display_name.clone()));
                    e.insert(c);
                }
            }
            h.todo = load.by_hand.into_iter().filter(|i| known(&i.store) && !have.contains_key(&i.store)).collect();
            h.waiting = None;
            h.links.push(link);
            brought
        })
        .map_err(|_| Fail::NoVault)?;
    for (k, name) in brought {
        if let Some(s) = source(&k) {
            acc.note_brought(s, name);
        }
        out.brought.push(k);
    }
    out.arrived = true;
    remove(files, &w.id, &[Step::Ask, Step::Give]);
    Ok(())
}

/// The stores of `Tick::sign_out` are signed out: answers the other side and forgets the link.
pub fn obeyed(acc: &Accounts, folder: &Path, id: &str, now: i64) -> Res<()> {
    let Some(l) = acc.handover().links.into_iter().find(|l| l.id == id && !l.gave) else { return Ok(()) };
    let dir = dir_of(folder)?;
    let key = l.key().ok_or(Fail::Failed)?;
    put(&dir, &format!("done-{id}.json"), &seal::note(Step::Done, id, &key, now)?.bytes())?;
    acc.transact(|_, h| h.links.retain(|x| x.id != id)).map_err(|_| Fail::NoVault)
}

#[cfg(test)]
mod tests;
