//! Game saves that go on on the user's other PC: when to look, what may travel, and the answers for the UI. The rules and the file work
//! are in `hex_store::saves::travel`, the reasons in `docs/SYNC.md` ("Game saves").
//!
//! Off until the user turns it on, and only while the library is synced. Each profile keeps its own choices and records in
//! `<profile>/save-travel.json`; a child's profile takes no part. Replacing files happens in one place only: when the user presses Play.

use super::{cfg, cloud, context_of, free, lock, named, row_fits, running_itself, store, Ctx, GameCfg, Op, Own};
use crate::state::AppState;
use crate::sync::Link;
use crate::synckey::Key;
use hex_core::Source;
use hex_platform::drives::{key_within, path_key};
use hex_platform::Os;
use hex_store::persist;
use hex_store::saves::travel::shelf::{Cover, FolderShelf, Open, RawHead, Shelf};
use hex_store::saves::travel::spots::{spots, NoFit, Spot};
use hex_store::saves::travel::{stamp_of, state::game_key, Card, Kit, Look, Rec, MAX_BYTES, MAX_FILES};
use hex_store::saves::{measure, no_fault, Env, SaveError};
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::collections::{BTreeMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Manager};

type CmdResult<T> = Result<T, String>;

const FILE: &str = "save-travel.json";
/// Seconds the shared folder has to answer: a look when Play is pressed, and one content.
const LOOK_WAIT: u64 = 4;
const COPY_WAIT: u64 = 120;
/// Seconds the wiki has when Play is pressed and another PC has saves of this game.
const WIKI_WAIT: Duration = Duration::from_secs(5);
/// Games the switch for all looks at in the background: the ones played last.
const RECENT: usize = 20;
const SETTLE: Duration = Duration::from_secs(12);
const AGAIN: Duration = Duration::from_secs(20);
const ROUND: Duration = Duration::from_secs(15 * 60);

// ------------------------------------------------------------------ the user's choices and the records

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct One {
    /// `None`: the switch for all games.
    on: Option<bool>,
    rec: Rec,
    /// Why the last try to send failed.
    error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Book {
    all: bool,
    games: BTreeMap<String, One>,
}

impl Book {
    fn load(root: &Path) -> Book {
        persist::read_json_lenient::<Book>(&root.join(FILE)).ok().and_then(|(v, _)| v).unwrap_or_default()
    }
    fn on(&self, id: &str) -> bool {
        self.games.get(id).and_then(|g| g.on).unwrap_or(self.all)
    }
}

fn edit(root: &Path, f: impl FnOnce(&mut Book)) -> CmdResult<()> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = lock(&ONE);
    let mut b = Book::load(root);
    f(&mut b);
    persist::write_json_atomic(&root.join(FILE), &b).map_err(|e| e.to_string())
}

// ------------------------------------------------------------------ the folder, which may hang

/// The shared folder, open or with its password, and with a limit on every wait. After the first one that ran out nothing is asked any
/// more.
struct Patient {
    root: PathBuf,
    link: Link,
    key: Option<Key>,
    dead: Cell<bool>,
}

impl Patient {
    /// "away" or "password" when the folder cannot be used now.
    fn open(root: &Path, link: Link) -> Result<Patient, &'static str> {
        let l = link.clone();
        let (guard, key) = crate::syncfolder::within(LOOK_WAIT, move || l.look()).ok_or("away")?;
        link.keep(root, guard);
        let key = key.map_err(|e| match e {
            crate::synclock::ASK | crate::synclock::CHANGED | crate::synclock::GONE => "password",
            _ => "away",
        })?;
        Ok(Patient { root: root.into(), link, key, dead: Cell::new(false) })
    }

    fn ask<T: Send + 'static>(&self, secs: u64, f: impl FnOnce(&FolderShelf) -> T + Send + 'static) -> Option<T> {
        if self.dead.get() {
            return None;
        }
        let (folder, key) = (self.link.folder.clone(), self.key.clone());
        let r = crate::syncfolder::within(secs, move || {
            let cover: &dyn Cover = key.as_ref().map_or(&Open, |k| k);
            f(&FolderShelf { folder, cover, clouds: crate::platform::get().clouds() })
        });
        self.dead.set(r.is_none());
        r
    }
    fn io<T: Send + 'static>(&self, secs: u64, f: impl FnOnce(&FolderShelf) -> io::Result<T> + Send + 'static) -> io::Result<T> {
        self.ask(secs, f).unwrap_or_else(|| Err(io::ErrorKind::TimedOut.into()))
    }
    /// Before every write: a password set here meanwhile counts at once, one set on another PC before the word about the state goes out.
    fn may_write(&self, ask_folder: bool) -> io::Result<()> {
        let same = || {
            let l = self.link.clone();
            crate::syncfolder::within(LOOK_WAIT, move || l.look().1).is_some_and(|k| k == Ok(self.key.clone()))
        };
        if self.link.holds(&self.root) && (!ask_folder || same()) {
            Ok(())
        } else {
            Err(io::Error::other("the password of the folder has changed"))
        }
    }
}

impl Shelf for Patient {
    fn heads(&self, game: &str) -> io::Result<Vec<RawHead>> {
        let game = game.to_string();
        self.io(LOOK_WAIT, move |s| s.heads(&game))
    }
    fn ready(&self, game: &str, device: &str, wants: &[(String, u64)]) -> bool {
        let (game, device, wants) = (game.to_string(), device.to_string(), wants.to_vec());
        self.ask(LOOK_WAIT, move |s| s.ready(&game, &device, &wants)).unwrap_or(false)
    }
    fn fetch(&self, game: &str, device: &str, sum: &str, size: u64, to: &Path) -> io::Result<()> {
        let (game, device, sum, to) = (game.to_string(), device.to_string(), sum.to_string(), to.to_path_buf());
        self.io(COPY_WAIT, move |s| s.fetch(&game, &device, &sum, size, &to))
    }
    fn put(&self, game: &str, device: &str, sum: &str, from: &Path) -> io::Result<bool> {
        let (game, device, sum, from) = (game.to_string(), device.to_string(), sum.to_string(), from.to_path_buf());
        self.may_write(false)?;
        self.io(COPY_WAIT, move |s| s.put(&game, &device, &sum, &from))
    }
    fn put_head(&self, game: &str, device: &str, bytes: &[u8]) -> io::Result<()> {
        let (game, device, bytes) = (game.to_string(), device.to_string(), bytes.to_vec());
        self.may_write(true)?;
        self.io(COPY_WAIT, move |s| s.put_head(&game, &device, &bytes))
    }
    fn tidy(&self, game: &str, device: &str, keep: &HashSet<String>) {
        let (game, device, keep) = (game.to_string(), device.to_string(), keep.clone());
        self.ask(COPY_WAIT, move |s| s.tidy(&game, &device, &keep));
    }
}

// ------------------------------------------------------------------ which games may

/// The profile, and the folder with this PC's id in it. `None`: the library is not synced, or this is a child's profile.
fn link(app: &AppHandle) -> Option<(PathBuf, Link)> {
    if crate::family::is_child() || crate::devenv::is_set("HEX_DRY_RUN") {
        return None;
    }
    let root = crate::sync::root_of(app).ok()?;
    let l = crate::sync::link(&root)?;
    Some((root, l))
}

/// The same store on the other PC means the same game with the same save files; anything else would be a guess.
fn store_fits(id: &str) -> bool {
    [Source::Steam, Source::Epic, Source::Gog].iter().any(|s| id.split_once(':').is_some_and(|(p, _)| p == s.as_str()))
}

/// The places to carry, or the reason why there are none (`sv.t.no.<reason>` in the UI). `said`: the store's own word about its cloud.
fn places(c: &Ctx, g: &GameCfg, wiki: Option<&crate::extras::Pcgw>, said: Option<bool>, synced: &[PathBuf]) -> Result<Vec<Spot>, &'static str> {
    // Galaxy's cloud counts even when Hex starts GOG games directly: the user can still play from Galaxy, and two clouds undo each other
    let cloud = cloud(c, wiki, true, said);
    if !store_fits(&c.game.id) {
        return Err(if c.game.source == Source::Xbox && cloud.is_some_and(|v| v.sure) { "cloud" } else { "store" });
    }
    match cloud {
        Some(v) if v.sure => return Err("cloud"),
        Some(_) => return Err("unknown"),
        None => {}
    }
    if !g.folders.is_empty() || !g.excluded.is_empty() {
        return Err("own");
    }
    let rows: Vec<&str> =
        wiki.iter().flat_map(|w| &w.save_rows).filter(|r| row_fits(&r.os, c) && !named::is_xbox_store(&r.path)).map(|r| r.path.as_str()).collect();
    let (_, list) = spots(&rows, &c.folders).map_err(|e| match e {
        NoFit::Unknown => "unknown",
        NoFit::Loose => "loose",
        NoFit::Program => "program",
        NoFit::Store => "cloud",
        NoFit::Unclear => "unclear",
        NoFit::Registry => "registry",
    })?;
    let key = |p: &Path| path_key(Os::current(), p);
    let outer: Vec<String> = synced.iter().flat_map(|p| [Some(key(p)), std::fs::canonicalize(p).ok().map(|r| key(&r))]).flatten().collect();
    let inside = |s: &Spot| s.as_loc(false).or_else(|| s.as_loc(true)).is_none_or(|l| outer.iter().any(|o| key_within(&key(&l.dir), o)));
    if list.iter().any(inside) {
        return Err("synced"); // two programs would carry the same files
    }
    Ok(list)
}

/// Folders some cloud program carries already.
fn synced(folder: &Path) -> Vec<PathBuf> {
    crate::platform::get().clouds().find().into_iter().map(|c| c.path).chain([folder.to_path_buf()]).collect()
}

struct Job {
    root: PathBuf,
    ctx: Ctx,
    spots: Vec<Spot>,
    shelf: Patient,
}

/// Everything for one game that is switched on and may travel. `ask`: the wiki may be asked when nothing is known yet.
fn job(app: &AppHandle, id: &str, ask: bool) -> Result<Job, &'static str> {
    let (root, link) = link(app).ok_or("off")?;
    if !store_fits(id) || !Book::load(&root).on(id) {
        return Err("off");
    }
    let ctx = context_of(app, id, true).map_err(|_| "gone")?;
    let wiki = ctx.appid.and_then(|a| crate::extras::pcgw_cached(app, a));
    let shelf = Patient::open(&root, link)?;
    let wiki = match wiki {
        None if ask && !ctx.quiet && others(&shelf, id) => asked(app, id),
        w => w,
    };
    let g = cfg().games.get(id).cloned().unwrap_or_default();
    let said = named::said(app, &ctx, false).cloud;
    let spots = places(&ctx, &g, wiki.as_ref(), said, &synced(&shelf.link.folder))?;
    Ok(Job { root, ctx, spots, shelf })
}

fn others(shelf: &Patient, id: &str) -> bool {
    shelf.heads(&game_key(id)).is_ok_and(|h| h.iter().any(|h| h.device != shelf.link.device))
}

fn asked(app: &AppHandle, id: &str) -> Option<crate::extras::Pcgw> {
    let (tx, rx) = std::sync::mpsc::channel();
    let (app, id) = (app.clone(), id.to_string());
    std::thread::spawn(move || {
        let _ = tx.send(crate::details::details_appid(&app, &id).and_then(|a| crate::extras::pcgw_for(&app, a)));
    });
    rx.recv_timeout(WIKI_WAIT).ok().flatten()
}

fn uid() -> String {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).expect("OS random generator");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

impl Job {
    /// The caller holds an [`Op`].
    fn with<T>(&self, app: &AppHandle, f: impl FnOnce(&Kit, &mut Rec) -> Result<T, SaveError>) -> Result<T, SaveError> {
        let id = &self.ctx.game.id;
        let may_write = || !running_itself(app, &self.ctx);
        let label = crate::platform::get().system().computer_name();
        let save = |r: &Rec| edit(&self.root, |b| b.games.entry(id.clone()).or_default().rec = r.clone()).map_err(SaveError::Io);
        let mut rec = Book::load(&self.root).games.remove(id).unwrap_or_default().rec;
        let kit = Kit {
            store: &store(),
            shelf: &self.shelf,
            guard: &self.ctx.guard,
            env: &Env { free: &free, may_write: &may_write, away: &hex_platform::drives::is_away, fault: &no_fault },
            game_id: id,
            title: &self.ctx.game.title,
            device: &self.shelf.link.device,
            label: &label,
            spots: &self.spots,
            now: hex_store::now_unix(),
            uid: &uid,
            save: &save,
        };
        f(&kit, &mut rec)
    }
}

// ------------------------------------------------------------------ Play

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ready {
    /// "go", "ask" (two cards) or "wait" (something newer cannot be had now).
    state: &'static str,
    /// The PC whose saves were just put in place, or are waited for.
    label: String,
    /// "go": worth one line ("away": the folder does not answer, "password": it asks for one). "wait": the reason.
    why: &'static str,
    cards: Vec<Card>,
    token: String,
}

impl Ready {
    fn go(why: &'static str) -> Ready {
        Ready { state: "go", why, ..Default::default() }
    }
}

/// Another game's copy is being made: a moment, not more.
fn wait_op(app: &AppHandle, id: &str) -> Option<Op> {
    (0..30).find_map(|n| {
        if n > 0 {
            std::thread::sleep(Duration::from_millis(100));
        }
        Op::begin(app, id, "restore")
    })
}

fn ready(app: &AppHandle, id: &str) -> Ready {
    let job = match job(app, id, true) {
        Ok(j) => j,
        Err(e @ ("away" | "password")) => return Ready::go(e),
        Err(_) => return Ready::go(""),
    };
    let Some(_op) = wait_op(app, id) else { return Ready { state: "wait", why: "busy", ..Default::default() } };
    let r = job.with(app, |kit, rec| {
        let mut took = String::new();
        // what was taken may not be the last word: another PC's state may come after it
        for _ in 0..3 {
            match kit.look(rec)? {
                Look::Go => return Ok(Ready { label: took, ..Ready::go("") }),
                Look::Take { label } => {
                    if kit.take(rec)? {
                        crate::diag::note(&format!("saves {id}: the state of another PC was put in place"));
                        took = label;
                    }
                }
                Look::Ask { cards, token } => return Ok(Ready { state: "ask", cards: cards.into(), token, ..Default::default() }),
                Look::Wait { why, label } => return Ok(Ready { state: "wait", why, label, ..Default::default() }),
            }
        }
        Ok(Ready { label: took, ..Ready::go("") })
    });
    r.unwrap_or_else(|e| {
        crate::diag::note(&format!("saves {id}: look before the start failed: {}", e.code()));
        match e {
            // it runs already, or its saves are of a kind that never travels: the page of the saves says so
            SaveError::Running | SaveError::Large { .. } | SaveError::Unfit("program" | "names" | "place") => Ready::go(""),
            SaveError::Io(_) if job.shelf.dead.get() => Ready::go("away"),
            SaveError::Io(_) if !job.shelf.link.folder.is_dir() => Ready::go("away"),
            e => Ready { state: "wait", why: e.code(), ..Default::default() },
        }
    })
}

/// A start nobody can be asked about where it was pressed (the phone, an assistant, after another Steam account signed in). When there is
/// a question, Hex comes to the front and presses Play itself, which asks it.
pub fn play_asked(app: &AppHandle, id: &str) -> CmdResult<()> {
    if ready(app, id).state != "go" {
        let (app, id) = (app.clone(), id.to_string());
        std::thread::spawn(move || {
            crate::sysmod::show_main(&app);
            // the page wakes up, and learns first that this start did not happen
            std::thread::sleep(Duration::from_millis(1500));
            crate::phone::press_play(&app, &id);
        });
        return Err("Hex has a question about the saves of this game on its screen".into());
    }
    crate::commands::play_impl(app, id)
}

#[tauri::command]
pub async fn saves_ready(app: AppHandle, id: String) -> CmdResult<Ready> {
    super::blocking(move || Ok(ready(&app, &id))).await
}

/// The answer to the question `token`. False: things have changed since, ask again.
#[tauri::command]
pub async fn saves_choose(app: AppHandle, id: String, token: String, second: bool) -> CmdResult<bool> {
    super::blocking(move || {
        let job = job(&app, &id, false).map_err(str::to_string)?;
        let _op = wait_op(&app, &id).ok_or("busy")?;
        let r = job.with(&app, |kit, rec| kit.choose(rec, &token, second)).map_err(|e| super::code(&id, "choice", &e))?;
        crate::diag::note(&format!("saves {id}: the user chose between two PCs"));
        Ok(r)
    })
    .await
}

/// The user starts without what is not here yet.
#[tauri::command]
pub async fn saves_skip(app: AppHandle, id: String) -> CmdResult<()> {
    super::blocking(move || {
        let job = job(&app, &id, false).map_err(str::to_string)?;
        let _op = wait_op(&app, &id).ok_or("busy")?;
        job.with(&app, |kit, rec| kit.waive(rec)).map_err(|e| super::code(&id, "start without", &e))
    })
    .await
}

// ------------------------------------------------------------------ the page of a game, the row in the sync settings

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TravelView {
    /// This game's own answer; nothing: as for all games.
    own: Option<bool>,
    all: bool,
    /// Why this game cannot, else empty.
    no: &'static str,
    /// Why the last state could not be sent.
    error: Option<String>,
    /// The most one game may bring.
    max_bytes: u64,
    max_files: usize,
}

/// `None` while the library is not synced.
pub(super) fn view(app: &AppHandle, c: &Ctx, g: &GameCfg, wiki: Option<&crate::extras::Pcgw>, said: Option<bool>) -> Option<TravelView> {
    let (root, l) = link(app)?;
    let b = Book::load(&root);
    let id = &c.game.id;
    let no = match places(c, g, wiki, said, &synced(&l.folder)) {
        Err(e) => e,
        Ok(list) => {
            let all = list.iter().filter_map(Spot::found).filter_map(|l| measure(&l).ok()).fold((0, 0), |(b, f), s| (b + s.bytes, f + s.files));
            if all.0 > MAX_BYTES || all.1 > MAX_FILES {
                "large"
            } else {
                ""
            }
        }
    };
    let one = b.games.get(id);
    Some(TravelView { own: one.and_then(|g| g.on), all: b.all, no, error: one.and_then(|g| g.error.clone()), max_bytes: MAX_BYTES, max_files: MAX_FILES })
}

/// The switch for all games. `None` while the library is not synced.
pub(super) fn all(app: &AppHandle) -> Option<bool> {
    link(app).map(|(root, ..)| Book::load(&root).all)
}

pub(super) fn set(app: &AppHandle, id: Option<&str>, own: Option<Own>, all: Option<bool>) -> CmdResult<()> {
    if own.is_none() && all.is_none() {
        return Ok(());
    }
    let (root, ..) = link(app).ok_or("off")?;
    let mut begins = false;
    edit(&root, |b| {
        if let Some(a) = all {
            b.all = a;
        }
        if let (Some(id), Some(own)) = (id, own) {
            b.games.entry(id.to_string()).or_default().on = own.stored();
            begins = b.on(id);
        }
    })?;
    // the other PC should find something, not only after the next evening
    if begins || all == Some(true) {
        let (app, id) = (app.clone(), id.map(str::to_string));
        std::thread::spawn(move || id.map_or_else(|| round(&app), |id| send(&app, &id, true)));
    }
    Ok(())
}

// ------------------------------------------------------------------ after playing, and now and then

/// A session ended here. Written down first: Hex may be closing right now.
pub(super) fn on_session_end(app: &AppHandle, id: &str, secs: u64) {
    let Some((root, ..)) = link(app) else { return };
    if !store_fits(id) || !Book::load(&root).on(id) {
        return;
    }
    let _ = edit(&root, |b| {
        let r = &mut b.games.entry(id.to_string()).or_default().rec;
        r.secs = r.secs.saturating_add(secs);
        r.owed = true;
    });
    let (app, id) = (app.clone(), id.to_string());
    std::thread::spawn(move || {
        std::thread::sleep(SETTLE);
        send(&app, &id, false);
    });
}

/// The user brought an older backup back: the other PCs learn it without waiting for the next evening.
pub(super) fn restored(app: &AppHandle, id: &str) {
    let (app, id) = (app.clone(), id.to_string());
    std::thread::spawn(move || send(&app, &id, false));
}

/// Sends what is here. `first`: also when nothing was played since.
fn send(app: &AppHandle, id: &str, first: bool) {
    let mut last = None;
    for n in 0..4 {
        if n > 0 {
            std::thread::sleep(AGAIN);
        }
        if app.state::<AppState>().launch.is_active(id) {
            return; // its end comes back here
        }
        let job = match job(app, id, false) {
            Ok(j) => j,
            Err(why) => {
                last = Some(why).filter(|w| !matches!(*w, "off" | "gone"));
                break;
            }
        };
        let Some(op) = Op::begin(app, id, "backup") else { continue };
        let r = job.with(app, |kit, rec| {
            rec.owed |= first;
            kit.send(rec)
        });
        drop(op);
        last = r.as_ref().err().map(SaveError::code);
        match r {
            Ok(sent) => {
                if sent {
                    crate::diag::note(&format!("saves {id}: sent to the shared folder"));
                }
                break;
            }
            Err(SaveError::Locked(_) | SaveError::Changed(_) | SaveError::Running) => {}
            Err(_) => break,
        }
    }
    let Some((root, ..)) = link(app) else { return };
    if let Some(e) = last {
        crate::diag::note(&format!("saves {id}: not sent: {e}"));
    }
    if Book::load(&root).games.get(id).is_some_and(|g| g.error.as_deref() != last) {
        let _ = edit(&root, |b| b.games.entry(id.to_string()).or_default().error = last.map(str::to_string));
    }
}

/// Which games a round looks at: what still has to be sent, what was switched on by itself, and of all others the ones played last.
fn candidates(b: &Book, played: &[(String, i64)]) -> Vec<String> {
    let mut v: Vec<String> = b.games.iter().filter(|(id, g)| b.on(id) && (g.rec.owed || g.on == Some(true))).map(|(id, _)| id.clone()).collect();
    if b.all {
        let mut recent: Vec<&(String, i64)> = played.iter().filter(|(id, _)| store_fits(id) && b.on(id) && !v.contains(id)).collect();
        recent.sort_by_key(|p| std::cmp::Reverse(p.1));
        v.extend(recent.into_iter().take(RECENT).map(|p| p.0.clone()));
    }
    v.retain(|id| store_fits(id));
    v
}

/// Asks for what other PCs have brought, and sends what was played without Hex.
fn round(app: &AppHandle) {
    let state = app.state::<AppState>();
    let Some((root, ..)) = link(app) else { return };
    let b = Book::load(&root);
    if !b.all && !b.games.values().any(|g| g.on == Some(true)) {
        return;
    }
    let played: Vec<(String, i64)> = match state.store.lock() {
        Ok(s) => s.games().into_iter().filter(|g| g.installed && !g.hidden).filter_map(|g| Some((g.id, g.last_played?))).collect(),
        Err(_) => return,
    };
    for id in candidates(&b, &played) {
        if state.launch.any_active() {
            return; // the disk belongs to the game
        }
        let Ok(job) = job(app, &id, false) else { continue };
        // not there any more: the folder was emptied, or another one or a password was chosen
        let lost = job.with(app, |kit, rec| kit.fetch_ahead(rec)).unwrap_or(false);
        let one = b.games.get(&id);
        let changed = stamp_of(&job.spots).is_ok_and(|s| one.is_none_or(|o| o.rec.stamp != s));
        if changed || lost || one.is_some_and(|o| o.rec.owed) {
            send(app, &id, lost || one.is_none_or(|o| o.rec.line.is_none()));
        }
        if job.shelf.dead.get() {
            return;
        }
    }
}

pub(super) fn start(app: &AppHandle) {
    if crate::family::is_child() {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(25));
        loop {
            round(&app);
            crate::wake::rest(ROUND, ROUND);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(v: Option<bool>, owed: bool) -> One {
        let mut one = One { on: v, ..Default::default() };
        one.rec.owed = owed;
        one
    }

    #[test]
    fn off_until_asked_for_and_the_games_own_switch_wins() {
        let mut b = Book::default();
        assert!(!b.on("gog:1"));
        b.all = true;
        b.games.insert("gog:1".into(), on(Some(false), true));
        assert!(!b.on("gog:1") && b.on("gog:2"));
        assert!(candidates(&b, &[("gog:1".into(), 9)]).is_empty(), "switched off: not even what was owed");
    }

    #[test]
    fn a_round_looks_at_a_few_games_only() {
        let mut b = Book { all: true, ..Default::default() };
        b.games.insert("epic:old".into(), on(Some(true), false));
        b.games.insert("gog:owed".into(), on(None, true));
        let played: Vec<_> = (0..100).map(|i| (format!("gog:{i}"), i)).chain([("ea:1".into(), 999), ("custom:x".into(), 999)]).collect();
        let c = candidates(&b, &played);
        assert_eq!((c.len(), c[0].as_str(), c[1].as_str(), c[2].as_str()), (RECENT + 2, "epic:old", "gog:owed", "gog:99"));
        b.all = false;
        assert_eq!(candidates(&b, &played), ["epic:old"], "what was owed under the switch for all waits until it is on again");
    }

    #[test]
    fn only_stores_whose_ids_mean_the_same_everywhere() {
        for (id, yes) in
            [("steam:1", true), ("epic:Fortnite", true), ("gog:1", true), ("ea:1", false), ("custom:steam", false), ("steamy:1", false), ("steam", false)]
        {
            assert_eq!(store_fits(id), yes, "{id}");
        }
    }

    /// Which games are in and which are left out, with places as the wiki names them.
    #[test]
    fn only_games_whose_saves_are_known_as_a_whole() {
        let home = std::env::temp_dir().join(format!("hex-test-travelfits-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join("Documents")).unwrap();
        let ctx = |source: Source| {
            let mut folders = hex_store::saves::paths::Folders::default();
            folders.add_profile(&home, vec![], vec![], vec![], vec![]);
            let guard = hex_store::saves::Guard { shared: vec![], programs: vec![], forbidden: vec![] };
            let game = hex_core::Game::merge(hex_core::ScannedGame::new(source, "1", "Doom", true), &hex_core::UserState::default());
            Ctx { game, folder: None, exe: None, steam: None, appid: Some(1), folders, guard, windows: true, quiet: false }
        };
        let wiki = |rows: &[(&str, &str)], cloud: serde_json::Value| -> crate::extras::Pcgw {
            let rows: Vec<_> = rows.iter().map(|(os, path)| serde_json::json!({ "os": os, "path": path })).collect();
            serde_json::from_value(serde_json::json!({ "title": "Doom", "url": "", "saves": [], "save_rows": rows, "saveRows": rows, "cloud": cloud,
                "hdr": null, "ultrawide": null, "controller": null }))
            .unwrap()
        };
        let docs = ("windows", r"%USERPROFILE%\Documents\Doom\");
        let none = serde_json::json!([]);
        let no = |s: Source, g: &GameCfg, w: Option<&crate::extras::Pcgw>, synced: &[PathBuf]| places(&ctx(s), g, w, None, synced).err().unwrap_or("");
        let (plain, good) = (GameCfg::default(), wiki(&[docs], none.clone()));
        assert_eq!(no(Source::Gog, &plain, Some(&good), &[]), "");
        assert_eq!(no(Source::Steam, &plain, Some(&good), &[]), "");
        assert_eq!(no(Source::Ea, &plain, Some(&good), &[]), "store");
        assert_eq!(no(Source::Xbox, &plain, Some(&good), &[]), "store");
        assert_eq!(no(Source::Xbox, &plain, Some(&wiki(&[docs], serde_json::json!(["Xbox"]))), &[]), "cloud");
        assert_eq!(no(Source::Gog, &plain, None, &[]), "unknown");
        let said = |w: Option<&crate::extras::Pcgw>, on| places(&ctx(Source::Gog), &plain, w, Some(on), &[]).err().unwrap_or("");
        assert_eq!((said(Some(&good), true), said(Some(&wiki(&[docs], serde_json::Value::Null)), false)), ("cloud", ""), "GOG's own word");
        assert_eq!(no(Source::Gog, &plain, Some(&wiki(&[docs], serde_json::json!(["GOG Galaxy"]))), &[]), "cloud");
        assert_eq!(no(Source::Epic, &plain, Some(&wiki(&[docs], serde_json::json!(["GOG Galaxy"]))), &[]), "", "another store's cloud does not help here");
        assert_eq!(no(Source::Epic, &plain, Some(&wiki(&[docs], serde_json::Value::Null)), &[]), "unknown", "it may have a cloud");
        assert_eq!(no(Source::Gog, &plain, Some(&wiki(&[docs, ("windows", r"HKEY_CURRENT_USER\Software\Doom")], none.clone())), &[]), "registry");
        assert_eq!(no(Source::Gog, &GameCfg { folders: vec![home.clone()], ..Default::default() }, Some(&good), &[]), "own");
        assert_eq!(no(Source::Gog, &plain, Some(&good), &[home.join("Documents")]), "synced", "OneDrive has taken Documents over");
        assert_eq!(no(Source::Gog, &plain, Some(&good), &[home.join("Doc")]), "");
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn the_records_survive_and_the_choices_are_kept_apart() {
        let d = std::env::temp_dir().join(format!("hex-test-travelbook-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        edit(&d, |b| b.games.entry("gog:1".into()).or_default().rec.owed = true).unwrap();
        edit(&d, |b| b.games.entry("gog:1".into()).or_default().on = Some(true)).unwrap();
        let b = Book::load(&d);
        assert!(b.on("gog:1") && b.games["gog:1"].rec.owed && !b.all);
        let _ = std::fs::remove_dir_all(&d);
    }
}
