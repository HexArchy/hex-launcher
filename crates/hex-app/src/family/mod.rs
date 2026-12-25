//! PINs and child profiles (docs/ARCHITECTURE.md, "Family").
//!
//! One place decides, in front of every command of the page ([`gated`]): a profile whose PIN is not given answers with nothing but the lock
//! screen, a child profile only with what [`gate::CHILD`] lists. The library itself is narrowed too ([`hex_store::View`]), so whatever is
//! built on it (search, statistics, suggestions, the assistant) cannot name a game that is not allowed. Every start asks [`may_start`].
//!
//! Hex never touches a running game: when the time is over it only starts no new one.
//!
//! Files, all in the base data folder and in no backup: `pins.json` (salted hashes), `family.json` (rules), `family-time.json` (time used).

pub mod ages;
pub mod ask;
mod clock;
mod gate;
mod pin;

use crate::profiles::{self, DEFAULT_ID};
use crate::state::AppState;
use crate::sysmod::base_root;
use clock::{Ledger, Limits, Now, Why};
use hex_store::{persist, View};
use pin::{read_strict, No, Pins};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError, RwLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

type CmdResult<T> = Result<T, String>;

/// The page starts over: the profile was locked.
pub const EVENT_LOCK: &str = "family-lock";
/// Time was given or used up.
pub const EVENT_CHANGED: &str = "family-changed";

const TICK: Duration = Duration::from_secs(10);
const SAVE_EVERY: Duration = Duration::from_secs(30);
/// How long the page of a child stays open to a parent without a new PIN.
const PARENT_FOR: Duration = Duration::from_secs(10 * 60);
/// The PIN given on a switch opens the profile after the restart, once and only this long (seconds).
const PASS_FOR: i64 = 60;
const MAX_GAMES: usize = 5000;
/// Names in one line of a child's page.
const WEEK_GAMES: usize = 4;
/// Saturday and Sunday.
const WEEKEND: u8 = 0b110_0000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Rules {
    /// Every copy of the chosen games.
    pub games: BTreeSet<String>,
    pub minutes: Option<u32>,
    pub until: Option<u32>,
    /// The same two on free days. None: as on any other day; 0: no limit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub free_minutes: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub free_until: Option<u32>,
    /// Which days are free: bit 0 is Monday.
    pub free_days: u8,
}

impl Default for Rules {
    fn default() -> Rules {
        Rules { games: BTreeSet::new(), minutes: None, until: None, free_minutes: None, free_until: None, free_days: WEEKEND }
    }
}

impl Rules {
    /// What holds on the day the ledger is at.
    fn limits(&self, l: &Ledger) -> Limits {
        let (day, evening) = l.weekdays();
        let on = |weekday: u8, own: Option<u32>, free: Option<u32>| match free {
            Some(f) if self.free_days >> weekday & 1 == 1 => Some(f).filter(|f| *f > 0),
            _ => own,
        };
        Limits { minutes: on(day, self.minutes, self.free_minutes), until: on(evening, self.until, self.free_until) }
    }
    fn checked(self) -> Result<Rules, String> {
        let minutes = |m: u32| (15..=24 * 60).contains(&m);
        let until = |u: u32| (12 * 60..24 * 60).contains(&u);
        let ok = self.minutes.is_none_or(minutes)
            && self.until.is_none_or(until)
            && self.free_minutes.is_none_or(|m| m == 0 || minutes(m))
            && self.free_until.is_none_or(|u| u == 0 || until(u))
            && (1..128).contains(&self.free_days)
            && self.games.len() <= MAX_GAMES;
        ok.then_some(self).ok_or_else(|| "bad limits".into())
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Pass {
    profile: String,
    at: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct FamilyFile {
    children: BTreeMap<String, Rules>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pass: Option<Pass>,
    /// PINs were set: when `pins.json` is gone at the next start, somebody reset them.
    had_pins: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    reset_at: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct TimeFile {
    children: BTreeMap<String, Ledger>,
    /// When a parent's phone last said "no" to a child: it holds after a restart too.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    refused: BTreeMap<String, i64>,
}

/// Where the wish to open a profile comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum From {
    /// Hex starts with it.
    Start,
    /// An open profile without limits.
    Adult,
    /// A child, or a lock screen.
    Shut,
}

struct Inner {
    file: FamilyFile,
    /// `family.json` cannot be read: children stay children, with no games.
    broken: bool,
    /// Profiles `profiles.json` marks as a child's, so that losing `family.json` lifts nothing.
    marked: BTreeSet<String>,
    all: Vec<String>,
    locked: bool,
    hidden_open: bool,
    parent_until: Option<Instant>,
    /// The profile whose backups may be looked at: its PIN was given.
    backups_of: Option<(String, Instant)>,
    time: TimeFile,
    ticked: Instant,
    saved: Instant,
    /// What the child asked a parent, and until when a "no" holds for the phone.
    asked: Option<ask::Asked>,
    quiet_until: Option<Instant>,
}

/// What the gate needs, readable while a PIN is being checked.
#[derive(Default)]
struct Shown {
    locked: bool,
    child: Option<HashSet<String>>,
}

pub struct Family {
    base: PathBuf,
    me: String,
    pins: Mutex<Pins>,
    inner: Mutex<Inner>,
    now: RwLock<Shown>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn wall() -> Now {
    Now { utc: hex_store::now_unix(), offset: crate::platform::get().system().utc_offset_min().unwrap_or(0) }
}

impl Inner {
    fn is_child(&self, id: &str) -> bool {
        id != DEFAULT_ID && (self.marked.contains(id) || self.file.children.contains_key(id))
    }
    fn rules(&self, id: &str) -> Rules {
        self.file.children.get(id).cloned().unwrap_or_default()
    }
    fn has_children(&self) -> bool {
        self.all.iter().any(|id| self.is_child(id))
    }
    fn parent(&self, now: Instant) -> bool {
        self.parent_until.is_some_and(|t| now < t)
    }
    /// Profiles whose PIN counts as a parent's.
    fn adults(&self, pins: &Pins) -> Vec<String> {
        pins.ids().filter(|id| self.all.contains(id) && !self.is_child(id)).cloned().collect()
    }
    /// Whose PIN opens `to`; `None`: nobody's is needed.
    fn asks(&self, pins: &Pins, to: &str, from: From) -> Option<Vec<String>> {
        let own = pins.get(to);
        let adults = self.adults(pins);
        if self.is_child(to) {
            return own.filter(|p| p.enter && from != From::Adult).map(|_| [vec![to.to_string()], adults].concat());
        }
        if pins.broken {
            return (from != From::Adult).then(Vec::new);
        }
        match own {
            Some(p) if p.enter || from == From::Shut => Some(vec![to.to_string()]),
            Some(_) => None,
            // no way around a child profile through a grown-up one that has no PIN
            None if from != From::Adult && self.has_children() && !adults.is_empty() => Some(adults),
            None => None,
        }
    }
}

fn no(n: No) -> String {
    match n {
        No::Wrong(s) => format!("family:wrong:{s}"),
        No::Wait(s) => format!("family:wait:{s}"),
        No::Broken => "family:broken".into(),
    }
}

impl Family {
    pub fn open(base: &Path, now: Now, clock: Instant) -> Family {
        let list = profiles::load(base);
        let me = list.active.clone();
        let (mut file, broken) = match read_strict::<FamilyFile>(&base.join("family.json")) {
            Ok(f) => (f.unwrap_or_default(), false),
            Err(e) => {
                crate::diag::step(&format!("the family rules could not be read, child profiles have no games: {e}"));
                (FamilyFile::default(), true)
            }
        };
        let (pins, missing) = Pins::open(base, clock);
        let before = (file.had_pins, file.pass.is_some());
        if missing && std::mem::take(&mut file.had_pins) {
            file.reset_at = Some(now.utc);
            crate::diag::step("the PINs were reset: pins.json was removed");
        }
        let pass = file.pass.take().is_some_and(|p| p.profile == me && (0..=PASS_FOR).contains(&(now.utc - p.at)));
        let time = read_strict::<TimeFile>(&base.join("family-time.json")).ok().flatten().unwrap_or_default();
        let quiet_until = time.refused.get(&me).and_then(|at| ask::still_quiet(*at, now, clock));
        let marked = list.list.iter().filter(|p| p.child).map(|p| p.id.clone()).collect();
        let all = list.list.into_iter().map(|p| p.id).collect();
        let mut inner = Inner {
            broken,
            marked,
            all,
            locked: false,
            hidden_open: false,
            parent_until: None,
            backups_of: None,
            time,
            ticked: clock,
            saved: clock,
            asked: None,
            quiet_until,
            file,
        };
        inner.locked = !pass && inner.asks(&pins, &me, From::Start).is_some();
        let f = Family { base: base.to_path_buf(), me, pins: Mutex::new(pins), now: RwLock::default(), inner: Mutex::new(inner) };
        {
            let mut i = lock(&f.inner);
            if before != (i.file.had_pins, false) {
                let _ = f.save(&i);
            }
            if i.is_child(&f.me) {
                let l = i.time.children.entry(f.me.clone()).or_default();
                l.wake();
                l.sync(now, 0);
            }
            f.publish(&i);
        }
        f
    }

    fn save(&self, i: &Inner) -> CmdResult<()> {
        if i.broken {
            return Err("family:broken".into());
        }
        persist::write_json_atomic(&self.base.join("family.json"), &i.file).map_err(|e| e.to_string())
    }

    fn save_time(&self, i: &mut Inner, clock: Instant) {
        i.saved = clock;
        if let Err(e) = persist::write_json_atomic(&self.base.join("family-time.json"), &i.time) {
            crate::diag::step(&format!("play time of the child profile not saved: {e}"));
        }
    }

    fn publish(&self, i: &Inner) {
        let child = i.is_child(&self.me).then(|| i.rules(&self.me).games.into_iter().collect());
        *self.now.write().unwrap_or_else(PoisonError::into_inner) = Shown { locked: i.locked, child };
    }

    fn read<T>(&self, f: impl FnOnce(&Shown) -> T) -> T {
        f(&self.now.read().unwrap_or_else(PoisonError::into_inner))
    }

    pub fn is_child(&self) -> bool {
        self.read(|n| n.child.is_some())
    }

    pub fn is_locked(&self) -> bool {
        self.read(|n| n.locked)
    }

    /// The answer to a command of the page before it runs.
    pub fn check(&self, cmd: &str, args: &serde_json::Value) -> Result<(), &'static str> {
        self.read(|n| match &n.child {
            _ if n.locked => gate::locked(cmd),
            Some(games) => gate::child(cmd, args, games),
            None => Ok(()),
        })
    }

    /// What the store may show now.
    pub fn view(&self) -> View {
        if let Some(games) = self.read(|n| n.child.clone()) {
            return View::Only(games);
        }
        if self.hides_hidden() {
            View::NoHidden
        } else {
            View::All
        }
    }

    pub fn hides_hidden(&self) -> bool {
        let ask = lock(&self.pins).get(&self.me).is_some_and(|p| p.hidden);
        ask && !self.is_child() && !lock(&self.inner).hidden_open
    }

    /// May this game start now? Asked by everything that starts one.
    pub fn start(&self, id: &str, now: Now, clock: Instant) -> CmdResult<()> {
        let mut i = lock(&self.inner);
        if i.locked {
            return Err(gate::NO_LOCKED.into());
        }
        if !i.is_child(&self.me) {
            return Ok(());
        }
        let rules = i.rules(&self.me);
        if !rules.games.contains(id) {
            return Err(gate::NO_GAME.into());
        }
        let playing = i.time.children.get(&self.me).is_some_and(clock::Ledger::is_playing);
        self.pass_time(&mut i, now, clock, playing);
        match i.time.children.get(&self.me).and_then(|l| l.left(rules.limits(l))) {
            Some((0, Why::Day)) => Err("family:day".into()),
            Some((0, Why::Evening)) => Err("family:evening".into()),
            _ => Ok(()),
        }
    }

    /// Moves the child's ledger on. `playing`: a game of the library runs, whoever started it.
    fn pass_time(&self, i: &mut Inner, now: Now, clock: Instant, playing: bool) {
        let passed = clock.saturating_duration_since(i.ticked);
        i.ticked = clock;
        let l = i.time.children.entry(self.me.clone()).or_default();
        l.sync(now, passed.as_secs());
        if playing {
            // a computer that slept did not play
            l.spend(passed.min(TICK * 3).as_secs());
        }
    }

    /// One step of the clock while a child profile is open. Returns what to tell the player.
    fn tick(&self, now: Now, clock: Instant, playing: bool) -> Option<(u64, Why)> {
        let mut i = lock(&self.inner);
        if !i.is_child(&self.me) {
            return None;
        }
        // whole seconds only, the rest is counted next time
        if clock.saturating_duration_since(i.ticked) < Duration::from_secs(1) {
            return None;
        }
        self.pass_time(&mut i, now, clock, playing);
        let rules = i.rules(&self.me);
        let l = i.time.children.entry(self.me.clone()).or_default();
        // written at once: whoever ends Hex in the middle of a game leaves that behind
        let news = l.set_playing(playing);
        let limits = rules.limits(l);
        let tell = playing.then(|| l.notice(limits)).flatten();
        if news || tell.is_some() || clock.saturating_duration_since(i.saved) >= SAVE_EVERY {
            self.save_time(&mut i, clock);
        }
        tell
    }

    /// A game started or ended; `playing`: one runs now. What passed until this moment is counted as it was.
    fn games_changed(&self, now: Now, clock: Instant, playing: bool) {
        let mut i = lock(&self.inner);
        if !i.is_child(&self.me) {
            return;
        }
        let was = i.time.children.get(&self.me).is_some_and(clock::Ledger::is_playing);
        if was == playing {
            return;
        }
        self.pass_time(&mut i, now, clock, was);
        i.time.children.entry(self.me.clone()).or_default().set_playing(playing);
        self.save_time(&mut i, clock);
    }

    /// A game runs that was started outside Hex: it is counted like any other. When the time is over already, nothing can refuse it, so
    /// the player is told and a parent can see it.
    fn noticed(&self, now: Now, clock: Instant) {
        self.games_changed(now, clock, true);
        let mut i = lock(&self.inner);
        if !i.is_child(&self.me) {
            return;
        }
        let rules = i.rules(&self.me);
        let l = i.time.children.entry(self.me.clone()).or_default();
        let limits = rules.limits(l);
        l.noticed(limits);
        self.save_time(&mut i, clock);
    }

    /// The PIN of one of `of`.
    fn pin(&self, of: &[String], pin: Option<&str>, clock: Instant) -> CmdResult<String> {
        let pin = pin.ok_or("family:pin")?;
        let mut pins = lock(&self.pins);
        let grown = lock(&self.inner).adults(&pins);
        pins.check(of, &grown, pin, clock).map_err(no)
    }

    fn adults(&self) -> Vec<String> {
        let pins = lock(&self.pins);
        lock(&self.inner).adults(&pins)
    }

    fn unlock(&self, pin: &str, clock: Instant) -> CmdResult<()> {
        let asks = {
            let pins = lock(&self.pins);
            lock(&self.inner).asks(&pins, &self.me, From::Start)
        };
        if let Some(of) = asks {
            self.pin(&of, Some(pin), clock)?;
        }
        let mut i = lock(&self.inner);
        i.locked = false;
        self.publish(&i);
        Ok(())
    }

    /// Locks the open profile if it has a PIN to ask for.
    fn relock(&self) -> bool {
        let pins = lock(&self.pins);
        let mut i = lock(&self.inner);
        if i.locked || i.asks(&pins, &self.me, From::Start).is_none() {
            return false;
        }
        (i.locked, i.hidden_open, i.parent_until, i.asked, i.backups_of) = (true, false, None, None, None);
        self.publish(&i);
        true
    }

    /// The page is gone and another one starts: what the old one had opened is closed, as at a start of Hex.
    fn close_all(&self) {
        if self.relock() {
            return;
        }
        let mut i = lock(&self.inner);
        (i.hidden_open, i.parent_until, i.asked, i.backups_of) = (false, None, None, None);
        self.publish(&i);
    }

    /// The profile may be opened next; the caller switches and restarts.
    fn switch(&self, to: &str, pin: Option<&str>, now: Now, clock: Instant) -> CmdResult<()> {
        let asks = {
            let pins = lock(&self.pins);
            let i = lock(&self.inner);
            if !i.all.iter().any(|p| p == to) {
                return Err("unknown profile".into());
            }
            i.asks(&pins, to, if i.locked || i.is_child(&self.me) { From::Shut } else { From::Adult })
        };
        if let Some(of) = &asks {
            self.pin(of, pin, clock)?;
        }
        let mut i = lock(&self.inner);
        // also without a PIN when the start would ask: leaving an open grown-up profile was allowed
        i.file.pass = Some(Pass { profile: to.into(), at: now.utc });
        self.save_time(&mut i, clock);
        let r = self.save(&i);
        i.file.pass = None;
        // with unreadable rules the start asks once more; nobody is kept out of a profile for it
        if i.broken {
            Ok(())
        } else {
            r
        }
    }

    fn parent(&self, pin: &str, clock: Instant) -> CmdResult<()> {
        let of = self.adults();
        if of.is_empty() {
            return Err("family:none".into());
        }
        self.pin(&of, Some(pin), clock)?;
        lock(&self.inner).parent_until = Some(clock + PARENT_FOR);
        Ok(())
    }

    /// For everything a parent does on a child's page. Every action keeps the page open for another ten minutes.
    fn as_parent(&self, clock: Instant) -> CmdResult<MutexGuard<'_, Inner>> {
        let mut i = lock(&self.inner);
        if i.locked || i.is_child(&self.me) || !i.parent(clock) {
            return Err("family:pin".into());
        }
        i.parent_until = Some(clock + PARENT_FOR);
        Ok(i)
    }

    /// The same for looking something up on that page: it does not keep the page open.
    fn is_parent(&self, clock: Instant) -> CmdResult<()> {
        let i = lock(&self.inner);
        (!i.locked && !i.is_child(&self.me) && i.parent(clock)).then_some(()).ok_or_else(|| "family:pin".into())
    }

    fn set_pin(&self, profile: &str, pin: Option<&str>, next: Option<&str>, clock: Instant) -> CmdResult<()> {
        if profile == self.me {
            if lock(&self.pins).get(profile).is_some() {
                self.pin(&[profile.to_string()], pin, clock)?;
            }
        } else if !self.as_parent(clock)?.is_child(profile) {
            return Err(gate::NO_CHILD.into());
        }
        let mut pins = lock(&self.pins);
        let mut i = lock(&self.inner);
        if next.is_none() && i.has_children() && i.adults(&pins) == [profile.to_string()] {
            return Err("family:last".into());
        }
        pins.set(profile, next)?;
        i.file.had_pins = pins.ids().next().is_some();
        if next.is_some() {
            i.file.reset_at = None;
        }
        self.save(&i)
    }

    fn set_asks(&self, enter: bool, hidden: bool, pin: Option<&str>, clock: Instant) -> CmdResult<()> {
        let old = lock(&self.pins).get(&self.me).map(|p| (p.enter, p.hidden)).ok_or("no PIN")?;
        if (old.0 && !enter) || (old.1 && !hidden) {
            self.pin(std::slice::from_ref(&self.me), pin, clock)?;
        }
        lock(&self.pins).set_asks(&self.me, enter, hidden)
    }

    fn set_hidden_open(&self, open: bool, pin: Option<&str>, clock: Instant) -> CmdResult<()> {
        if open && self.hides_hidden() {
            self.pin(std::slice::from_ref(&self.me), pin, clock)?;
        }
        lock(&self.inner).hidden_open = open;
        Ok(())
    }

    fn set_rules(&self, profile: &str, rules: Rules, clock: Instant) -> CmdResult<()> {
        let rules = rules.checked()?;
        let mut i = self.as_parent(clock)?;
        if profile == DEFAULT_ID || profile == self.me || !i.all.iter().any(|p| p == profile) {
            return Err(gate::NO_CHILD.into());
        }
        // the mark first: with only that written the profile is a child without games, never one without limits
        profiles::set_child(&self.base, profile, true)?;
        i.marked.insert(profile.into());
        let old = i.file.children.insert(profile.into(), rules);
        self.save(&i).inspect_err(|_| {
            old.map(|o| i.file.children.insert(profile.into(), o));
        })
    }

    /// The profile becomes an ordinary one.
    fn end_child(&self, profile: &str, clock: Instant) -> CmdResult<()> {
        drop(self.as_parent(clock)?);
        // its PIN was a parent's to give
        if lock(&self.pins).get(profile).is_some() {
            lock(&self.pins).set(profile, None)?;
        }
        self.forget(profile)?;
        profiles::set_child(&self.base, profile, false)?;
        lock(&self.inner).marked.remove(profile);
        Ok(())
    }

    /// The profile was deleted. That is done whatever happens to the rest of its rules: an unreadable file is no reason to say it failed.
    fn gone(&self, profile: &str) {
        let has_pin = lock(&self.pins).get(profile).is_some();
        let pin = if has_pin { lock(&self.pins).set(profile, None) } else { Ok(()) };
        {
            let mut i = lock(&self.inner);
            i.all.retain(|p| p != profile);
            i.marked.remove(profile);
        }
        for e in [pin, self.forget(profile)].into_iter().filter_map(Result::err) {
            crate::diag::step(&format!("rules of a deleted profile stay in their file: {e}"));
        }
    }

    fn forget(&self, profile: &str) -> CmdResult<()> {
        let mut i = lock(&self.inner);
        i.file.children.remove(profile);
        i.time.children.remove(profile);
        i.time.refused.remove(profile);
        self.save(&i)?;
        self.save_time(&mut i, Instant::now());
        Ok(())
    }

    /// Is this person allowed to delete that profile?
    fn may_delete(&self, profile: &str, pin: Option<&str>, clock: Instant) -> CmdResult<()> {
        if lock(&self.inner).is_child(profile) {
            return self.as_parent(clock).map(drop);
        }
        if lock(&self.pins).get(profile).is_none() {
            return Ok(());
        }
        {
            let pins = lock(&self.pins);
            let i = lock(&self.inner);
            if i.has_children() && i.adults(&pins) == [profile.to_string()] {
                return Err("family:last".into());
            }
        }
        self.pin(&[profile.to_string()], pin, clock).map(drop)
    }

    /// The name of the open profile is free to change, a child's is a parent's to give, another one with a PIN asks for it.
    fn may_rename(&self, profile: &str, pin: Option<&str>, clock: Instant) -> CmdResult<()> {
        if lock(&self.inner).is_child(profile) {
            return self.as_parent(clock).map(drop);
        }
        if profile == self.me || lock(&self.pins).get(profile).is_none() {
            return Ok(());
        }
        self.pin(&[profile.to_string()], pin, clock).map(drop)
    }

    /// May a backup with this tag be looked at and restored here? The one of a profile that has a PIN on this PC asks for it; every
    /// other file (another PC, a profile that is gone, no tag, PINs reset) belongs to nobody who could be asked.
    fn open_backup(&self, tag: Option<&str>, pin: Option<&str>, clock: Instant) -> CmdResult<()> {
        let Some(id) = tag.and_then(|t| profiles::by_tag(&self.base, t)) else { return Ok(()) };
        let of = {
            let pins = lock(&self.pins);
            let i = lock(&self.inner);
            if !pins.broken && pins.get(&id).is_none() || i.backups_of.as_ref().is_some_and(|(p, until)| *p == id && clock < *until) {
                return Ok(());
            }
            if i.is_child(&id) {
                [vec![id.clone()], i.adults(&pins)].concat()
            } else {
                vec![id.clone()]
            }
        };
        if pin.is_none() {
            return Err(format!("family:pin:{id}"));
        }
        self.pin(&of, pin, clock)?;
        lock(&self.inner).backups_of = Some((id, clock + PARENT_FOR));
        Ok(())
    }

    fn give(&self, profile: Option<&str>, minutes: u32, pin: Option<&str>, now: Now, clock: Instant) -> CmdResult<()> {
        if ![15, 30].contains(&minutes) {
            return Err("bad limits".into());
        }
        let id = profile.unwrap_or(&self.me).to_string();
        if id == self.me {
            self.parents_pin(pin, clock)?;
        } else {
            drop(self.as_parent(clock)?);
        }
        let mut i = lock(&self.inner);
        if !i.is_child(&id) {
            return Err(gate::NO_CHILD.into());
        }
        let rules = i.rules(&id);
        let l = i.time.children.entry(id).or_default();
        l.sync(now, 0);
        l.trust(now);
        l.grant(minutes, rules.limits(l));
        i.asked = None;
        self.save_time(&mut i, clock);
        Ok(())
    }

    fn week(&self, id: &str, now: i64, zone: &hex_store::zone::Zone, clock: Instant) -> CmdResult<Week> {
        self.is_parent(clock)?;
        if !lock(&self.inner).is_child(id) {
            return Err(gate::NO_CHILD.into());
        }
        let theirs = hex_store::Store::open(hex_store::Paths::new(profiles::root_of(&self.base, id))).map_err(|e| e.to_string())?;
        let (sum, games) = crate::stats::week(&theirs.play_log(), now, zone, WEEK_GAMES + 1);
        Ok(Week { minutes: sum.secs / 60, more: games.len() > WEEK_GAMES, games: games.into_iter().take(WEEK_GAMES).collect() })
    }

    fn parents_pin(&self, pin: Option<&str>, clock: Instant) -> CmdResult<()> {
        let of = self.adults();
        // reset PINs: a child must not be its own parent
        if of.is_empty() {
            return Err("family:none".into());
        }
        self.pin(&of, pin, clock).map(drop)
    }

    fn state(&self, now: Now, clock: Instant) -> StateView {
        let pins = lock(&self.pins);
        let mut i = lock(&self.inner);
        let child = i.is_child(&self.me);
        let parent = i.parent(clock) && !child && !i.locked;
        let mut children = BTreeMap::new();
        let ids: Vec<String> = i.all.iter().filter(|id| i.is_child(id)).cloned().collect();
        for id in ids {
            // other children are nobody's business on a lock screen or in a child profile
            if !(parent || child && id == self.me && !i.locked) {
                children.insert(id, None);
                continue;
            }
            let rules = i.rules(&id);
            let l = i.time.children.entry(id.clone()).or_default();
            l.sync(now, 0);
            let left = l.left(rules.limits(l));
            children.insert(
                id,
                Some(ChildView {
                    used: l.used / 60,
                    left: left.map(|x| x.0.div_ceil(60)),
                    why: left.map(|x| x.1),
                    back_at: l.back_at.filter(|_| parent),
                    zone_at: l.zone_at.filter(|_| parent),
                    ahead: l.ahead(now).filter(|_| parent),
                    cut_at: l.cut_at.filter(|_| parent),
                    late_at: l.late_at.filter(|_| parent),
                    late: if parent { l.late.div_ceil(60) } else { 0 },
                    rules,
                }),
            );
        }
        let own = pins.get(&self.me);
        StateView {
            mode: if i.locked {
                "locked"
            } else if child {
                "child"
            } else {
                "open"
            },
            child,
            profile: self.me.clone(),
            pins: pins.ids().cloned().collect(),
            asks: i.all.iter().filter(|id| i.asks(&pins, id, if i.locked || child { From::Shut } else { From::Adult }).is_some()).cloned().collect(),
            enter: own.is_some_and(|p| p.enter),
            hidden: own.is_some_and(|p| p.hidden),
            hidden_locked: own.is_some_and(|p| p.hidden) && !child && !i.hidden_open,
            has_hidden: false,
            can_lock: i.asks(&pins, &self.me, From::Start).is_some(),
            parent,
            broken: pins.broken || i.broken,
            reset_at: i.file.reset_at,
            wait: pins.wait(clock),
            folder: self.base.display().to_string(),
            children,
        }
    }
}

/// What a child played in the last seven days.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Week {
    minutes: u64,
    /// The names, most played first.
    games: Vec<String>,
    /// There were others.
    more: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChildView {
    rules: Rules,
    /// Minutes.
    used: u64,
    left: Option<u64>,
    why: Option<Why>,
    back_at: Option<i64>,
    zone_at: Option<i64>,
    /// The days counted here are ahead of the clock, until then.
    ahead: Option<i64>,
    /// Hex was ended while a game ran.
    cut_at: Option<i64>,
    /// Games started outside Hex after the time was over: the last time, and the minutes together.
    late_at: Option<i64>,
    late: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StateView {
    /// `open`, `locked` or `child`.
    mode: &'static str,
    /// The profile of this window is a child's (also while it is locked).
    child: bool,
    profile: String,
    /// Profiles with a PIN.
    pins: Vec<String>,
    /// Profiles that ask for one when they are opened from here.
    asks: Vec<String>,
    enter: bool,
    hidden: bool,
    hidden_locked: bool,
    has_hidden: bool,
    can_lock: bool,
    /// A parent gave the PIN a moment ago.
    parent: bool,
    broken: bool,
    reset_at: Option<i64>,
    /// Seconds until the next try.
    wait: u64,
    /// Where `pins.json` is: the reset is to remove it.
    folder: String,
    children: BTreeMap<String, Option<ChildView>>,
}

// ---- the one of this process

static FAMILY: OnceLock<Family> = OnceLock::new();

/// Before anything of the profile is shown or started.
pub fn init(base: &Path) {
    let _ = FAMILY.set(Family::open(base, wall(), Instant::now()));
}

fn get() -> CmdResult<&'static Family> {
    FAMILY.get().ok_or_else(|| "not ready".to_string())
}

pub fn view() -> View {
    FAMILY.get().map(Family::view).unwrap_or_default()
}

pub fn is_child() -> bool {
    FAMILY.get().is_some_and(Family::is_child)
}

/// Seconds this child may still play today. `None`: no limit, or no child.
pub fn time_left() -> Option<u64> {
    let f = FAMILY.get()?;
    let mut i = lock(&f.inner);
    if !i.is_child(&f.me) {
        return None;
    }
    let rules = i.rules(&f.me);
    let l = i.time.children.entry(f.me.clone()).or_default();
    l.sync(wall(), 0);
    l.left(rules.limits(l)).map(|x| x.0)
}

pub fn is_locked() -> bool {
    FAMILY.get().is_some_and(Family::is_locked)
}

/// Nothing of this profile may be told to anybody: a child's, or one that waits for its PIN.
pub fn is_shut() -> bool {
    FAMILY.get().is_some_and(|f| f.is_child() || f.is_locked())
}

/// For what is a parent's to say outside this module.
pub fn as_parent() -> CmdResult<()> {
    get()?.as_parent(Instant::now()).map(drop)
}

pub fn may_open_backup(tag: Option<&str>, pin: Option<&str>) -> CmdResult<()> {
    get()?.open_backup(tag, pin, Instant::now())
}

/// The gate for what does the work of a command without being called as one (the phone).
pub fn may(cmd: &str, args: &serde_json::Value) -> CmdResult<()> {
    FAMILY.get().map_or(Ok(()), |f| f.check(cmd, args).map_err(Into::into))
}

pub fn may_start(id: &str) -> CmdResult<()> {
    FAMILY.get().map_or(Ok(()), |f| f.start(id, wall(), Instant::now()))
}

/// `pin`, `child` or nothing: a backup says that this profile was protected, never how.
pub fn protection() -> Option<&'static str> {
    let f = FAMILY.get()?;
    if f.is_child() {
        return Some("child");
    }
    lock(&f.pins).get(&f.me).map(|_| "pin")
}

/// Notes a child profile gets: its own time and updates of Hex, nothing about other games.
pub fn note_allowed(kind: &str) -> bool {
    !is_child() || matches!(kind, "time" | "update")
}

/// Puts the gate in front of the commands.
pub fn gated(handler: impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static) -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    move |invoke| {
        let no = FAMILY.get().and_then(|f| {
            let args = match invoke.message.payload() {
                tauri::ipc::InvokeBody::Json(v) => v,
                tauri::ipc::InvokeBody::Raw(_) => &serde_json::Value::Null,
            };
            f.check(invoke.message.command(), args).err()
        });
        match no {
            Some(e) => {
                invoke.resolver.reject(e);
                true
            }
            None => handler(invoke),
        }
    }
}

/// Counts a child's time. Nothing runs for anybody else.
pub fn start_clock(app: &AppHandle) {
    if !is_child() {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || loop {
        // without a game only the evening comes nearer; a game that starts rings
        if app.state::<AppState>().launch.any_active() {
            std::thread::sleep(TICK);
        } else {
            crate::pulse::nap(TICK, TICK * 3);
        }
        let playing = app.state::<AppState>().launch.any_active();
        let Some((minutes, why)) = get().ok().and_then(|f| f.tick(wall(), Instant::now(), playing)) else { continue };
        let why = if why == Why::Day { "day" } else { "evening" };
        crate::sysmod::announce(&app, "time", &format!("{}-{minutes}", hex_store::now_unix()), &minutes.to_string(), why);
        let _ = app.emit(EVENT_CHANGED, ());
    });
}

/// The window goes to the tray or Hex ends.
pub fn flush() {
    if let Some(f) = FAMILY.get().filter(|f| f.is_child()) {
        let clock = Instant::now();
        let mut i = lock(&f.inner);
        f.save_time(&mut i, clock);
    }
}

/// The window was put away: whoever opens it again gives the PIN. Not while a game runs, which is what the window waits for.
pub fn put_away(app: &AppHandle) {
    if app.state::<AppState>().launch.any_active() {
        return;
    }
    if FAMILY.get().is_some_and(Family::relock) {
        shut(app);
    }
}

/// The page stopped (`webcrash.rs`): the next one asks for the PIN again, also while a game runs.
pub fn page_lost(app: &AppHandle) {
    if let Some(f) = FAMILY.get() {
        f.close_all();
        show(app);
    }
}

/// A game was started.
pub fn game_begun() {
    if let Some(f) = FAMILY.get().filter(|f| f.is_child()) {
        f.games_changed(wall(), Instant::now(), true);
    }
}

/// A game runs that was started elsewhere.
pub fn game_noticed() {
    if let Some(f) = FAMILY.get().filter(|f| f.is_child()) {
        f.noticed(wall(), Instant::now());
    }
}

/// In a child profile what makes play time look shorter needs a parent's PIN.
pub fn may_correct(pin: Option<&str>) -> CmdResult<()> {
    match FAMILY.get().filter(|f| f.is_child()) {
        Some(f) => f.parents_pin(pin, Instant::now()),
        None => Ok(()),
    }
}

/// The window went to the tray while a game ran: the lock comes with the end of the game, if the window is still away.
pub fn game_over(app: &AppHandle) {
    if let Some(f) = FAMILY.get().filter(|f| f.is_child()) {
        f.games_changed(wall(), Instant::now(), app.state::<AppState>().launch.any_active());
    }
    if !FAMILY.get().is_some_and(|f| !f.is_locked() && lock(&f.pins).ids().next().is_some()) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        // the page hears of it first and may come back to the front
        std::thread::sleep(Duration::from_secs(2));
        if crate::sysmod::WEBVIEW_HIDDEN.load(std::sync::atomic::Ordering::SeqCst) {
            put_away(&app);
        }
    });
}

fn shut(app: &AppHandle) {
    show(app);
    let _ = app.emit(EVENT_LOCK, ());
}

/// The library as it may be seen now.
fn show(app: &AppHandle) {
    if let Ok(mut st) = app.state::<AppState>().store.lock() {
        st.set_view(view());
    }
    crate::media::forget(app);
    let _ = crate::commands::emit_library_changed(app);
    crate::overlay::ingame::changed(app);
}

// ---- commands

fn state_of(app: &AppHandle) -> CmdResult<StateView> {
    let f = get()?;
    let mut v = f.state(wall(), Instant::now());
    v.has_hidden = v.mode == "open" && app.state::<AppState>().store.lock().is_ok_and(|s| s.has_hidden());
    Ok(v)
}

#[tauri::command(async)]
pub fn family_state(app: AppHandle) -> CmdResult<StateView> {
    state_of(&app)
}

#[tauri::command(async)]
pub fn family_unlock(app: AppHandle, pin: String) -> CmdResult<StateView> {
    get()?.unlock(&pin, Instant::now())?;
    crate::overlay::ingame::changed(&app);
    state_of(&app)
}

/// "Lock now".
#[tauri::command(async)]
pub fn family_lock(app: AppHandle) -> CmdResult<bool> {
    let done = get()?.relock();
    if done {
        shut(&app);
    }
    Ok(done)
}

#[tauri::command(async)]
pub fn family_hidden(app: AppHandle, open: bool, pin: Option<String>) -> CmdResult<StateView> {
    get()?.set_hidden_open(open, pin.as_deref(), Instant::now())?;
    show(&app);
    state_of(&app)
}

/// Sets, changes (`pin` is the old one) or removes the PIN of this profile, or of a child's.
#[tauri::command(async)]
pub fn family_pin_set(app: AppHandle, profile: String, pin: Option<String>, next: Option<String>) -> CmdResult<StateView> {
    get()?.set_pin(&profile, pin.as_deref(), next.as_deref(), Instant::now())?;
    show(&app);
    state_of(&app)
}

/// When this profile's PIN is asked.
#[tauri::command(async)]
pub fn family_pin_asks(app: AppHandle, enter: bool, hidden: bool, pin: Option<String>) -> CmdResult<StateView> {
    get()?.set_asks(enter, hidden, pin.as_deref(), Instant::now())?;
    show(&app);
    state_of(&app)
}

#[tauri::command(async)]
pub fn family_parent(app: AppHandle, pin: String) -> CmdResult<StateView> {
    get()?.parent(&pin, Instant::now())?;
    state_of(&app)
}

#[tauri::command(async)]
pub fn family_parent_end() -> CmdResult<()> {
    lock(&get()?.inner).parent_until = None;
    Ok(())
}

/// A new profile for a child: no games yet, no questions at its first start.
#[tauri::command(async)]
pub fn family_child_new(app: AppHandle, name: String) -> CmdResult<StateView> {
    let f = get()?;
    drop(f.as_parent(Instant::now())?);
    let id = profiles::create(&f.base, &name, hex_store::now_unix())?;
    lock(&f.inner).all.push(id.clone());
    f.set_rules(&id, Rules::default(), Instant::now())?;
    furnish(&app.state::<AppState>(), f, &id, &BTreeSet::new());
    state_of(&app)
}

/// The rules of a child's profile. Their games are tiles of this library: every copy of them is allowed.
#[tauri::command(async)]
pub fn family_child_set(app: AppHandle, state: State<'_, AppState>, profile: String, rules: Rules) -> CmdResult<StateView> {
    let f = get()?;
    let games: BTreeSet<String> = {
        let st = state.store.lock().map_err(|e| e.to_string())?;
        let copies: std::collections::HashMap<String, Vec<String>> =
            st.games_with_copies().into_iter().flat_map(|(_, ids)| ids.clone().into_iter().map(move |i| (i, ids.clone()))).collect();
        rules.games.into_iter().take(MAX_GAMES).flat_map(|id| copies.get(&id).cloned().unwrap_or_else(|| vec![id])).collect()
    };
    f.set_rules(&profile, Rules { games: games.clone(), ..rules }, Instant::now())?;
    furnish(&state, f, &profile, &games);
    state_of(&app)
}

#[tauri::command(async)]
pub fn family_child_end(app: AppHandle, profile: String) -> CmdResult<StateView> {
    get()?.end_child(&profile, Instant::now())?;
    state_of(&app)
}

/// What a child played in the last seven days, from the sessions in the child's own library. For its page, so only after the parent's PIN.
#[tauri::command(async)]
pub fn family_week(profile: String, tz_offset_min: i32) -> CmdResult<Week> {
    get()?.week(&profile, hex_store::now_unix(), &hex_store::zone::Zone::new(Vec::new(), tz_offset_min), Instant::now())
}

/// 15 or 30 more minutes: in the child's profile with a parent's PIN, or on its page.
#[tauri::command(async)]
pub fn family_more(app: AppHandle, minutes: u32, profile: Option<String>, pin: Option<String>) -> CmdResult<StateView> {
    get()?.give(profile.as_deref(), minutes, pin.as_deref(), wall(), Instant::now())?;
    let _ = app.emit(EVENT_CHANGED, ());
    state_of(&app)
}

/// Makes the child's own library ready: no wizard, the look of this profile, and the games added by hand that are allowed (they are
/// known to this library only). Nothing here decides what is allowed, so a failure is only noted.
fn furnish(state: &AppState, f: &Family, id: &str, games: &BTreeSet<String>) {
    let run = || -> Result<(), String> {
        let mut theirs = hex_store::Store::open(hex_store::Paths::new(profiles::root_of(&f.base, id))).map_err(|e| e.to_string())?;
        let mine = state.store.lock().map_err(|e| e.to_string())?;
        if !theirs.settings().setup_done {
            let s = hex_core::Settings {
                setup_done: true,
                setup_offer: String::new(),
                launcher: None,
                show_hidden: false,
                rescan_on_start: true,
                autostart: false,
                wallpaper: None,
                home_rows: Vec::new(),
                home_pins: Vec::new(),
                ..mine.settings()
            };
            theirs.set_settings(s).map_err(|e| e.to_string())?;
        }
        theirs.adopt_custom(&mine, games).map_err(|e| e.to_string())
    };
    if let Err(e) = run() {
        crate::diag::step(&format!("child profile not prepared: {e}"));
    }
}

/// The list of profiles, with what the page needs to know to open one.
pub fn profile_views() -> Vec<profiles::ProfileView> {
    profiles::view(&base_root())
}

pub fn delete_profile(id: &str, pin: Option<&str>) -> CmdResult<()> {
    delete_with(get()?, id, pin)
}

fn delete_with(f: &Family, id: &str, pin: Option<&str>) -> CmdResult<()> {
    f.may_delete(id, pin, Instant::now())?;
    profiles::delete(&f.base, id)?;
    // the rules go last: what is left of a profile that could not be deleted keeps them
    f.gone(id);
    Ok(())
}

pub fn rename_profile(id: &str, name: &str, pin: Option<&str>) -> CmdResult<()> {
    let f = get()?;
    f.may_rename(id, pin, Instant::now())?;
    profiles::rename(&f.base, id, name)
}

pub fn created_profile(id: &str) {
    if let Some(f) = FAMILY.get() {
        lock(&f.inner).all.push(id.to_string());
    }
}

pub fn may_switch(to: &str, pin: Option<&str>) -> CmdResult<()> {
    get()?.switch(to, pin, wall(), Instant::now())
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
