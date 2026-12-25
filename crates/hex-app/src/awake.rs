//! While something downloads the computer does not fall asleep by itself, and it can sleep (or shut down) when the downloads are done.
//!
//! Both hang on the list of `downloads.rs`, so they know what that knows: Hex's own downloads and those a store makes by itself, as far
//! as Hex sees them. One thread, which sleeps without a timer while nothing downloads and nothing is planned.
//!
//! **What counts** is progress, not a line in the list: a download whose bytes stand still for [`STALLED`] no longer keeps the computer
//! awake; steps without bytes (checking, unpacking, moving) get [`SLOW_STEP`]. After [`LONGEST`] without a break it is over in any case,
//! unless somebody waits for the end: a plan goes by the bytes alone, however long they take.
//! The setup of a launcher (`getlauncher.rs`) counts while it is downloaded and checked, and as a slow step while its own window is open: a
//! sleep or a power cut in the middle of an installation is no calm end. One that only waits to be opened is left out, it can wait for days.
//! **On battery** nothing is held: a laptop in a bag or a handheld must not run itself empty for a download that can go on tomorrow.
//! Only somebody who has asked for "sleep when done" gets it there too, down to [`LOW`] per cent, or the computer would never see the end.
//!
//! The same plan can hang on the clock instead of the downloads: the sleep timer. It holds nothing awake.
//!
//! Neither puts a running game to sleep: when the time has come over one, it asks, and without an answer nothing happens. Until then a
//! game changes nothing, most downloads run behind one.

use crate::texts::T;
use hex_core::{DownloadItem, DownloadState, DownloadWait, DownloadsView};
use hex_downloads::clients::{Phase, View};
use hex_platform::awake::{AwakeHold, FakeAwake, KeepAwake};
use hex_platform::couch::PowerAction;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::{Condvar, Mutex, MutexGuard, Once, PoisonError};
use std::time::{Duration, Instant, SystemTime};
use tauri::{AppHandle, Emitter};

const STALLED: Duration = Duration::from_secs(15 * 60);
const SLOW_STEP: Duration = Duration::from_secs(60 * 60);
const LONGEST: Duration = Duration::from_secs(12 * 3600);
const LOW: u8 = 20;
/// Between two games of a queue nothing is busy for a moment, and Steam checks what it has loaded.
const SETTLE: Duration = Duration::from_secs(90);
pub const COUNTDOWN: Duration = Duration::from_secs(60);
const LOOK: Duration = Duration::from_secs(30);
/// The sleep timer, in minutes.
const TIMER: std::ops::RangeInclusive<u32> = 1..=12 * 60;
/// Two looks at a plan are seconds apart; more than this by the clock on the wall, and the computer slept in between.
const GAP: Duration = Duration::from_secs(20);

/// `{ action, left, timer }`: the countdown runs; `{ action, ask: true }`: the timer has run out over a game; `{ action: null }`: it is over,
/// whatever the reason.
const EVENT: &str = "couch-later";

// ---- what is going on (pure) -------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
struct Seen {
    id: String,
    state: DownloadState,
    bytes: Option<u64>,
}

/// Downloads that are on their way, or next in line for it. One the store has put off for hours is not (`now`: Unix seconds).
fn under_way(now: i64, v: &DownloadsView) -> Vec<Seen> {
    let next = |i: &DownloadItem| {
        i.state == DownloadState::Queued
            && matches!(i.wait, None | Some(DownloadWait::OtherDownload | DownloadWait::ClosingClient | DownloadWait::StoreQueue | DownloadWait::NoConnection))
            && i.due_at.is_none_or(|at| at - now <= STALLED.as_secs() as i64)
    };
    v.active.iter().filter(|i| i.state.is_busy() || next(i)).map(|i| Seen { id: i.id.clone(), state: i.state, bytes: i.bytes_done }).collect()
}

/// The ids of launchers' setups; no store is called that.
const LAUNCHER: &str = "launcher:";

fn setup_seen(v: &View) -> Option<Seen> {
    let (state, bytes) = match v.phase {
        Phase::Downloading => (DownloadState::Downloading, Some(v.bytes_done)),
        Phase::Checking => (DownloadState::Verifying, None),
        Phase::Open => (DownloadState::Installing, None),
        Phase::Ready | Phase::Done | Phase::Failed => return None,
    };
    Some(Seen { id: format!("{LAUNCHER}{}", v.app), state, bytes })
}

/// Puts the new lines of one side, launchers' setups or the downloads, in the place of its old ones.
fn merge(seen: &mut Vec<Seen>, setups: bool, new: Vec<Seen>) {
    seen.retain(|s| s.id.starts_with(LAUNCHER) != setups);
    seen.extend(new);
}

/// A step that is not to be cut off, or a download nobody can tell the progress of.
fn mid_step(s: &Seen) -> bool {
    s.state.is_busy() && !(s.state == DownloadState::Downloading && s.bytes.is_some())
}

/// Which downloads really move.
#[derive(Default)]
struct Progress {
    since: HashMap<String, (Seen, Instant)>,
    began: Option<Instant>,
}

impl Progress {
    fn works(&mut self, now: Instant, seen: &[Seen], planned: bool) -> bool {
        self.since.retain(|id, _| seen.iter().any(|s| s.id == *id));
        let mut moves = false;
        for s in seen {
            let e = self.since.entry(s.id.clone()).or_insert_with(|| (s.clone(), now));
            if e.0 != *s {
                *e = (s.clone(), now);
            }
            // a line that only waits its turn (Riot's says so for as long as there is an update) is no step
            let patience = if mid_step(s) { SLOW_STEP } else { STALLED };
            moves |= now.duration_since(e.1) < patience;
        }
        if !moves {
            self.began = None;
            return false;
        }
        now.duration_since(*self.began.get_or_insert(now)) < LONGEST || planned
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Plan {
    action: PowerAction,
    /// Nothing downloads since.
    quiet: Option<Instant>,
    countdown: Option<Instant>,
    /// Hex itself writes something since.
    writing: Option<Instant>,
    /// The last look, by the clock on the wall.
    looked: Option<SystemTime>,
    /// The sleep timer: when, and the same moment by the clock on the wall.
    due: Option<(Instant, SystemTime)>,
    /// The time came while a game ran, and the player was asked.
    asked: Option<Instant>,
}

/// What a plan has to know about the computer.
#[derive(Debug, Clone, Copy, Default)]
struct Look {
    works: bool,
    /// Something is in the middle of a step.
    mid_step: bool,
    game: bool,
    /// A store goes on with a download when the game is over.
    behind_game: bool,
    /// Hex copies or replaces files.
    writing: bool,
    /// For how long nobody has touched the computer, where the system tells.
    idle: Option<Duration>,
}

/// Why a plan came to nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Why {
    /// Somebody is here, or the computer slept: nobody has to be told.
    Known,
    Game,
    /// A download stands in the middle of a step.
    Step,
    /// Hex itself did not get done with its files.
    Writing,
    /// The system did not do it.
    Refused,
}

impl Why {
    /// The word the note keeps; the page and texts.rs have the sentence.
    fn told(self) -> Option<&'static str> {
        match self {
            Why::Known => None,
            Why::Game => Some("game"),
            Why::Step => Some("step"),
            Why::Writing => Some("writing"),
            Why::Refused => Some("refused"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Next {
    Wait,
    /// The countdown begins now.
    Announce,
    /// Another download has begun: the countdown is off, the plan stays.
    NotYet,
    /// The time has come while a game runs: the player decides.
    Ask,
    /// Somebody is here, the computer slept, or it must not be switched off.
    Forget(Why),
    Go,
}

impl Plan {
    fn new(action: PowerAction) -> Self {
        Plan { action, quiet: None, countdown: None, writing: None, looked: None, due: None, asked: None }
    }

    /// Sleep in `minutes` from now.
    fn timer(minutes: u32, now: Instant, wall: SystemTime) -> Self {
        let d = Duration::from_secs(u64::from(minutes) * 60);
        Plan { due: Some((now + d, wall + d)), ..Plan::new(PowerAction::Sleep) }
    }

    /// Waits for the end of the downloads, so the computer has to stay up for it.
    fn waits(&self) -> bool {
        self.due.is_none()
    }

    /// Whoever has just opened the lid must not see the countdown of last night run out: `wake.rs` tells of a sleep too, but later.
    fn slept(&mut self, wall: SystemTime) -> bool {
        // the timer and a question that waits are looked at every half minute, a countdown every second
        let gap = if (self.waits() && self.asked.is_none()) || self.countdown.is_some() { GAP } else { GAP + LOOK };
        self.looked.replace(wall).is_some_and(|l| wall.duration_since(l).is_ok_and(|d| d > gap))
    }

    fn next(&mut self, now: Instant, wall: SystemTime, l: Look) -> Next {
        if self.slept(wall) {
            return Next::Forget(Why::Known);
        }
        if let Some((due, _)) = self.due {
            return self.timed(now, due, l);
        }
        // a step that has shown nothing for an hour goes on after a sleep; switched off in the middle it may leave a broken game
        if l.mid_step && !l.works && self.action != PowerAction::Sleep {
            return Next::Forget(Why::Step);
        }
        if self.writes_for_ever(now, l) {
            return Next::Forget(Why::Writing);
        }
        if l.works {
            self.quiet = None;
            let shown = shown(*self);
            (self.countdown, self.asked) = (None, None);
            return if shown { Next::NotYet } else { Next::Wait };
        }
        if l.game && l.behind_game {
            self.quiet = None;
            return Next::Wait;
        }
        let quiet = now.duration_since(*self.quiet.get_or_insert(now));
        if l.game && quiet >= SETTLE {
            return self.over_a_game(now);
        }
        match self.countdown {
            Some(from) => counted(now, from, l),
            None if quiet < SETTLE || l.writing => Next::Wait,
            None => self.announce(now),
        }
    }

    fn announce(&mut self, now: Instant) -> Next {
        self.asked = None;
        self.countdown = Some(now);
        Next::Announce
    }

    fn over_a_game(&mut self, now: Instant) -> Next {
        self.countdown = None;
        match self.asked {
            None => {
                self.asked = Some(now);
                Next::Ask
            }
            // whoever plays on for an hour has answered
            Some(at) if now.duration_since(at) >= SLOW_STEP => Next::Forget(Why::Game),
            Some(_) => Next::Wait,
        }
    }

    fn writes_for_ever(&mut self, now: Instant, l: Look) -> bool {
        if !l.writing {
            self.writing = None;
            return false;
        }
        now.duration_since(*self.writing.get_or_insert(now)) >= SLOW_STEP
    }

    /// The sleep timer. What downloads goes on after the sleep, as with "Sleep" itself.
    fn timed(&mut self, now: Instant, due: Instant, l: Look) -> Next {
        if now + COUNTDOWN < due {
            return Next::Wait;
        }
        if l.game {
            return self.over_a_game(now);
        }
        if self.writes_for_ever(now, l) {
            return Next::Forget(Why::Writing);
        }
        match self.countdown {
            Some(from) => counted(now, from, l),
            None if l.writing => Next::Wait,
            None => self.announce(now),
        }
    }
}

fn counted(now: Instant, from: Instant, l: Look) -> Next {
    let counted = now.duration_since(from);
    // a second of room: the two clocks are not read at the same moment
    if l.idle.is_some_and(|i| i + Duration::from_secs(1) < counted) {
        Next::Forget(Why::Known)
    } else if counted >= COUNTDOWN && !l.writing {
        Next::Go
    } else {
        Next::Wait
    }
}

/// May the computer be kept awake? `battery`: per cent, when it runs from one.
fn may_hold(planned: bool, battery: Option<u8>) -> bool {
    battery.is_none_or(|p| planned && p > LOW)
}

// ---- the thread --------------------------------------------------------------------------------------------------------------------

#[derive(Default)]
struct Now {
    seen: Vec<Seen>,
    /// As of the last look.
    works: bool,
    behind_game: bool,
    plan: Option<Plan>,
    /// Forget what stood still and for how long: the computer slept.
    fresh: bool,
}

static NOW: (Mutex<Option<Now>>, Condvar) = (Mutex::new(None), Condvar::new());

fn with<T>(f: impl FnOnce(&mut Now) -> T) -> T {
    f(NOW.0.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(Now::default))
}

/// Called with every new list of downloads, while the service holds its lock: only takes note.
pub fn seen(app: &AppHandle, view: &DownloadsView) {
    with(|n| n.behind_game = view.active.iter().any(|i| i.wait == Some(DownloadWait::GameRunning)));
    note(app, false, under_way(hex_store::now_unix(), view));
}

/// The same for the setup of a launcher; `None`: there is none any more.
pub fn setup(app: &AppHandle, view: Option<&View>) {
    note(app, true, view.and_then(setup_seen).into_iter().collect());
}

fn note(app: &AppHandle, setups: bool, new: Vec<Seen>) {
    let changed = with(|n| {
        let before = n.seen.is_empty();
        merge(&mut n.seen, setups, new);
        let changed = before != n.seen.is_empty();
        n.works |= changed && before;
        changed
    });
    if changed {
        start(app);
        NOW.1.notify_all();
    }
}

/// The computer has slept: a plan from before has nothing to say any more.
pub fn woke(app: &AppHandle) {
    let had = with(|n| {
        n.fresh = true;
        n.plan.take()
    });
    if had.is_some_and(shown) {
        over(app);
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Later {
    /// Something downloads, so "when the downloads are done" is a time that comes.
    available: bool,
    action: Option<PowerAction>,
    /// The sleep timer: when, in seconds since 1970.
    at: Option<u64>,
}

pub fn later() -> Later {
    let unix = |t: SystemTime| t.duration_since(SystemTime::UNIX_EPOCH).ok().map(|d| d.as_secs());
    with(|n| Later { available: n.works, action: n.plan.map(|p| p.action), at: n.plan.and_then(|p| p.due).and_then(|(_, wall)| unix(wall)) })
}

/// Plans what happens when the downloads are done, or (`None`) forgets that or the sleep timer.
#[tauri::command(async)]
pub fn couch_later(app: AppHandle, action: Option<PowerAction>) -> Result<(), String> {
    let counting = with(|n| {
        if action == Some(PowerAction::Restart) || (action.is_some() && !n.works) {
            return Err("nothing to wait for");
        }
        Ok(std::mem::replace(&mut n.plan, action.map(Plan::new)).is_some_and(shown))
    })?;
    crate::diag::step(&match action {
        Some(a) => format!("system menu: {a:?} when the downloads are done"),
        None => "the planned sleep is off".to_string(),
    });
    changed(&app, counting);
    Ok(())
}

/// The sleep timer. It takes the place of a sleep after the downloads.
#[tauri::command(async)]
pub fn couch_timer(app: AppHandle, minutes: u32) -> Result<(), String> {
    if !TIMER.contains(&minutes) {
        return Err("no such time".into());
    }
    let before = with(|n| n.plan.replace(Plan::timer(minutes, Instant::now(), SystemTime::now())));
    crate::diag::step(&format!("system menu: Sleep in {minutes} min"));
    changed(&app, before.is_some_and(shown));
    Ok(())
}

// ---- a restart of Hex: another profile, the same computer ----------------------------------------------------------------------------

const ENV_PLAN: &str = "HEX_PLAN";

/// "Sleep" or "Shutdown", for the sleep timer with its time ("Sleep 1766700000").
fn packed(p: Plan) -> String {
    let at = p.due.and_then(|(_, w)| w.duration_since(SystemTime::UNIX_EPOCH).ok());
    format!("{:?}{}", p.action, at.map(|d| format!(" {}", d.as_secs())).unwrap_or_default())
}

fn unpacked(s: &str, now: Instant, wall: SystemTime) -> Option<Plan> {
    let (action, at) = s.split_once(' ').map_or((s, None), |(a, t)| (a, Some(t)));
    let action = [PowerAction::Sleep, PowerAction::Shutdown].into_iter().find(|a| format!("{a:?}") == action)?;
    let Some(at) = at else { return Some(Plan::new(action)) };
    let left = Duration::from_secs(at.parse().ok()?).saturating_sub(wall.duration_since(SystemTime::UNIX_EPOCH).ok()?);
    let left = left.min(Duration::from_secs(u64::from(*TIMER.end()) * 60));
    Some(Plan { due: Some((now + left, wall + left)), ..Plan::new(action) })
}

/// Call before `AppHandle::restart`: the plan goes with it.
pub fn before_restart() {
    if let Some(p) = with(|n| n.plan) {
        std::env::set_var(ENV_PLAN, packed(p));
    }
}

/// At the start: the plan of the Hex that has just made room for this one.
pub fn after_restart(app: &AppHandle) {
    let plan = std::env::var(ENV_PLAN).ok().and_then(|s| unpacked(&s, Instant::now(), SystemTime::now()));
    // not for what is started from here
    std::env::remove_var(ENV_PLAN);
    if let Some(p) = plan {
        with(|n| n.plan = Some(p));
        crate::diag::step(&format!("the planned {:?} goes on", p.action));
        changed(app, false);
    }
}

/// The page shows something about this plan.
fn shown(p: Plan) -> bool {
    p.countdown.is_some() || p.asked.is_some()
}

fn changed(app: &AppHandle, shown: bool) {
    if shown {
        over(app);
    }
    start(app);
    NOW.1.notify_all();
}

fn over(app: &AppHandle) {
    let _ = app.emit(EVENT, serde_json::json!({ "action": null, "left": 0 }));
}

fn start(app: &AppHandle) {
    static ONCE: Once = Once::new();
    let app = app.clone();
    ONCE.call_once(|| {
        let _ = std::thread::Builder::new().name("hex-awake".into()).spawn(move || run(&app));
    });
}

fn system() -> &'static dyn KeepAwake {
    static DRY: std::sync::OnceLock<FakeAwake> = std::sync::OnceLock::new();
    if crate::devenv::is_set("HEX_DRY_RUN") {
        DRY.get_or_init(FakeAwake::default)
    } else {
        crate::platform::get().awake()
    }
}

fn wait(g: MutexGuard<'static, Option<Now>>, d: Option<Duration>) -> MutexGuard<'static, Option<Now>> {
    match d {
        Some(d) => NOW.1.wait_timeout(g, d).unwrap_or_else(PoisonError::into_inner).0,
        None => NOW.1.wait(g).unwrap_or_else(PoisonError::into_inner),
    }
}

fn run(app: &AppHandle) {
    let mut progress = Progress::default();
    let mut held: Option<Box<dyn AwakeHold>> = None;
    let mut refused = false;
    // asked every half minute: on macOS the answer comes from a small program
    let mut battery: Option<(Instant, Option<u8>)> = None;
    loop {
        let (works, planned, plan) = with(|n| {
            if std::mem::take(&mut n.fresh) {
                progress = Progress::default();
            }
            let waits = n.plan.is_some_and(|p| p.waits());
            n.works = progress.works(Instant::now(), &n.seen, waits);
            (n.works, waits, n.plan)
        });
        if (works || planned) && battery.is_none_or(|(at, _)| at.elapsed() >= LOOK) {
            let status = crate::platform::get().status();
            battery = Some((Instant::now(), status.on_battery().then(|| status.battery().map_or(100, |b| b.percent))));
        }
        // a plan keeps the computer up to its own end, or it falls asleep in the pause before the countdown
        if (works || planned) && may_hold(planned, battery.and_then(|b| b.1)) {
            if held.is_none() && !refused {
                match system().hold("Hex Launcher: downloads are running") {
                    Ok(h) => {
                        crate::diag::step("downloads are running: the computer stays awake");
                        held = Some(h);
                    }
                    Err(e) => {
                        crate::diag::step(&format!("the computer cannot be kept awake: {e}"));
                        refused = true;
                    }
                }
            }
        } else if held.take().is_some() {
            crate::diag::step("the computer may sleep again");
        }
        if let Some(plan) = plan {
            let counting = plan.countdown.is_some();
            let writing = still_writing();
            // one that was started past Hex is found by the longer look only
            let game = if plan.asked.is_some() { crate::downloads::game_running_now(app) } else { crate::downloads::game_running(app) };
            let idle = if counting { system().idle() } else { None };
            let (next, action) = with(|n| {
                let Some(p) = n.plan.as_mut() else { return (Next::Wait, None) };
                let look = Look { works, mid_step: n.seen.iter().any(mid_step), game, behind_game: n.behind_game, writing, idle };
                let (next, action) = (p.next(Instant::now(), SystemTime::now(), look), p.action);
                if matches!(next, Next::Forget(_) | Next::Go) {
                    n.plan = None;
                }
                (next, Some(action))
            });
            if let Some(a) = action {
                carry_on(app, next, Plan { action: a, ..plan }, &mut held);
            }
        }
        let g = NOW.0.lock().unwrap_or_else(PoisonError::into_inner);
        let n = g.as_ref();
        let pause = match n.and_then(|n| n.plan) {
            Some(p) if p.countdown.is_some() => Some(Duration::from_secs(1)),
            Some(p) if p.asked.is_some() => Some(LOOK),
            // the clock of the timer needs no closer look, only its last minute begins on time
            Some(Plan { due: Some((due, _)), .. }) => Some(due.saturating_duration_since(Instant::now() + COUNTDOWN).clamp(Duration::from_secs(5), LOOK)),
            Some(_) => Some(Duration::from_secs(5)),
            None if n.is_some_and(|n| !n.seen.is_empty()) => Some(LOOK),
            // nothing to look after; the next list or plan rings
            None if held.is_none() => None,
            None => Some(LOOK),
        };
        if pause.is_none() {
            refused = false;
        }
        drop(wait(g, pause));
    }
}

/// A copy or a restore of saves, a backup, a sync, a move of a game, an update of Hex being put in place.
fn still_writing() -> bool {
    crate::downloads::working() || crate::saves::working() || crate::sync::working() || crate::updater::installing()
}

/// Tells it in Hex and, when Hex is not in front, by the system. The player asked for it, so it comes over a game too.
fn tell(app: &AppHandle, event: serde_json::Value, head: crate::texts::T, line: crate::texts::T) {
    let _ = app.emit(EVENT, event);
    if !crate::sysmod::in_front(app) {
        let say = |t| crate::texts::say(app, t, &[]);
        let _ = crate::platform::get().notifier().notify(&say(head), &say(line));
    }
}

fn ask(app: &AppHandle, plan: Plan) {
    crate::diag::step("the time for the planned sleep has come over a running game: the player is asked");
    let head = if plan.waits() { T::later_game } else { T::timer_game };
    tell(app, serde_json::json!({ "action": plan.action, "left": 0, "ask": true }), head, T::timer_ask);
}

/// The player finds the computer running although it was to go off: one note says why.
fn stayed(app: &AppHandle, action: PowerAction, why: Why) {
    if let Some(w) = why.told() {
        crate::sysmod::announce(app, "stayed", "", if action == PowerAction::Sleep { "sleep" } else { "shutdown" }, w);
    }
}

fn carry_on(app: &AppHandle, next: Next, plan: Plan, held: &mut Option<Box<dyn AwakeHold>>) {
    let action = plan.action;
    match next {
        Next::Wait => {}
        Next::Announce => {
            let timer = !plan.waits();
            crate::diag::step(&format!("{}: {action:?} in {} s", if timer { "the sleep timer" } else { "the downloads are done" }, COUNTDOWN.as_secs()));
            let head = match action {
                _ if timer => T::timer_sleep,
                PowerAction::Sleep => T::later_sleep,
                _ => T::later_shutdown,
            };
            let line = if system().idle().is_some() { T::later_stop } else { T::later_open };
            tell(app, serde_json::json!({ "action": action, "left": COUNTDOWN.as_secs(), "timer": timer }), head, line);
        }
        Next::Ask => ask(app, plan),
        Next::NotYet => over(app),
        Next::Forget(why) => {
            crate::diag::step(&format!("the planned {action:?} is off: {why:?}"));
            if shown(plan) {
                over(app);
            }
            stayed(app, action, why);
        }
        Next::Go => {
            over(app);
            // a game that was started past Hex; this look goes through all processes, so it is made once
            if crate::downloads::game_running_now(app) {
                if with(|n| n.plan.is_none() && n.plan.replace(Plan { asked: Some(Instant::now()), countdown: None, ..plan }).is_none()) {
                    ask(app, plan);
                }
                return;
            }
            *held = None;
            if let Err(e) = crate::couch::carry_out(app, action, false) {
                crate::diag::step(&format!("the planned {action:?} did not happen: {e}"));
                stayed(app, action, Why::Refused);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: fn(u64) -> Duration = Duration::from_secs;
    const W: SystemTime = SystemTime::UNIX_EPOCH;
    fn one(state: DownloadState, bytes: Option<u64>) -> Vec<Seen> {
        vec![Seen { id: "steam:1".into(), state, bytes }]
    }

    #[test]
    fn a_launchers_setup_counts_until_it_waits_for_the_person() {
        let view = |phase| View {
            source: hex_core::Source::Epic,
            app: "Epic Games Launcher",
            phase,
            bytes_done: 5,
            bytes_total: Some(9),
            issue: None,
            started_at: 1,
            finished_at: None,
        };
        let mut seen = one(DownloadState::Downloading, Some(1));
        for (phase, counts, step) in [
            (Phase::Downloading, true, false),
            (Phase::Checking, true, true),
            (Phase::Ready, false, false),
            (Phase::Open, true, true),
            (Phase::Failed, false, false),
            (Phase::Done, false, false),
        ] {
            merge(&mut seen, true, setup_seen(&view(phase)).into_iter().collect());
            assert_eq!(seen.len(), 1 + usize::from(counts), "{phase:?}");
            assert_eq!(seen.iter().any(mid_step), step, "{phase:?}");
        }
        // a new list of downloads leaves the setup alone, and the other way round
        merge(&mut seen, true, setup_seen(&view(Phase::Open)).into_iter().collect());
        merge(&mut seen, false, vec![]);
        assert_eq!(seen.len(), 1);
        // a window nobody finishes holds the computer for an hour, not for the night
        let (mut p, t) = (Progress::default(), Instant::now());
        assert!(p.works(t, &seen, true) && p.works(t + S(59 * 60), &seen, true));
        assert!(!p.works(t + S(60 * 60), &seen, true));
        merge(&mut seen, true, vec![]);
        assert!(seen.is_empty());
    }

    #[test]
    fn only_progress_counts() {
        let (mut p, t) = (Progress::default(), Instant::now());
        assert!(!p.works(t, &[], false));
        assert!(p.works(t, &one(DownloadState::Downloading, Some(1)), false));
        assert!(p.works(t + S(800), &one(DownloadState::Downloading, Some(1)), false));
        assert!(!p.works(t + STALLED, &one(DownloadState::Downloading, Some(1)), false), "the bytes stand still");
        assert!(p.works(t + STALLED + S(1), &one(DownloadState::Downloading, Some(2)), false), "and move again");
        assert!(p.works(t + STALLED + S(2), &one(DownloadState::Installing, Some(2)), false));
        assert!(p.works(t + STALLED + S(3000), &one(DownloadState::Installing, Some(2)), false), "unpacking takes its time");
        assert!(!p.works(t + STALLED + S(3700), &one(DownloadState::Installing, Some(2)), false));
    }

    #[test]
    fn there_is_a_limit_in_hours() {
        let (mut p, t) = (Progress::default(), Instant::now());
        let mut at = |h: u64| p.works(t + S(h * 600), &one(DownloadState::Downloading, Some(h)), false);
        assert!((0..72).all(&mut at));
        assert!(!at(72) && !at(73), "it does not start over by itself");
        assert!(!p.works(t + S(74 * 600), &[], false));
        assert!(p.works(t + S(75 * 600), &one(DownloadState::Downloading, Some(1)), false), "after a pause it does");
    }

    #[test]
    fn sleeps_after_a_pause_and_a_countdown() {
        let (mut p, t) = (Plan::new(PowerAction::Sleep), Instant::now());
        assert_eq!(p.next(t, W, Look { works: true, game: false, idle: None, ..Default::default() }), Next::Wait);
        assert_eq!(
            p.next(t + S(10), W, Look { works: false, game: false, idle: None, ..Default::default() }),
            Next::Wait,
            "the next one of the queue may begin"
        );
        assert_eq!(p.next(t + S(20), W, Look { works: true, game: false, idle: None, ..Default::default() }), Next::Wait);
        assert_eq!(p.next(t + S(30), W, Look { works: false, game: false, idle: None, ..Default::default() }), Next::Wait);
        assert_eq!(p.next(t + S(110), W, Look { works: false, game: false, idle: None, ..Default::default() }), Next::Wait);
        assert_eq!(p.next(t + S(120), W, Look { works: false, game: false, idle: None, ..Default::default() }), Next::Announce);
        assert_eq!(p.next(t + S(150), W, Look { works: false, game: false, idle: Some(S(600)), ..Default::default() }), Next::Wait);
        assert_eq!(p.next(t + S(180), W, Look { works: false, game: false, idle: Some(S(600)), ..Default::default() }), Next::Go);
    }

    #[test]
    fn a_touch_a_game_or_a_new_download_stops_it() {
        let t = Instant::now();
        let counting = Plan { quiet: Some(t), countdown: Some(t), ..Plan::new(PowerAction::Sleep) };
        assert_eq!(counting.clone().next(t + S(30), W, Look { works: false, game: false, idle: Some(S(4)), ..Default::default() }), Next::Forget(Why::Known));
        assert_eq!(
            counting.clone().next(t + S(30), W, Look { works: false, game: false, idle: Some(S(30)), ..Default::default() }),
            Next::Wait,
            "the last touch was before"
        );
        assert_eq!(counting.clone().next(t + S(90), W, Look { works: false, game: true, idle: None, ..Default::default() }), Next::Ask);
        let mut p = counting;
        assert_eq!(p.next(t + S(30), W, Look { works: true, game: false, idle: None, ..Default::default() }), Next::NotYet);
        assert_eq!((p.quiet, p.countdown), (None, None));
    }

    #[test]
    fn downloads_behind_a_game_are_waited_for_and_then_it_asks() {
        let (t, game) = (Instant::now(), Look { game: true, ..Default::default() });
        for action in [PowerAction::Sleep, PowerAction::Shutdown] {
            let mut p = Plan::new(action);
            for m in 0..180 {
                assert_eq!(p.next(t + S(m * 60), W, Look { works: true, ..game }), Next::Wait, "played while it downloads");
            }
            let t = t + S(180 * 60);
            assert_eq!(p.next(t, W, game), Next::Wait);
            assert_eq!(p.next(t + SETTLE, W, game), Next::Ask);
            assert_eq!(p.next(t + S(120), W + S(30), game), Next::Wait, "looks half a minute apart are no sleep");
            p.looked = None;
            assert_eq!(p.clone().next(t + S(700), W, Look { works: true, ..game }), Next::NotYet, "another download: the question goes");
            assert_eq!(p.clone().next(t + S(700), W, Look::default()), Next::Announce, "the game is over");
            assert_eq!(p.next(t + SETTLE + SLOW_STEP, W, game), Next::Forget(Why::Game), "nobody has answered");
        }
        // Steam stops for the game and goes on after it: nothing is done yet
        let (mut p, held) = (Plan::new(PowerAction::Sleep), Look { behind_game: true, ..game });
        assert_eq!(p.next(t, W, held), Next::Wait);
        assert_eq!(p.next(t + S(7200), W, held), Next::Wait);
        assert_eq!(p.next(t + S(7205), W, Look { behind_game: true, ..Default::default() }), Next::Wait, "a moment for the store");
        assert_eq!(p.next(t + S(7300), W, Look { works: true, ..Default::default() }), Next::Wait);
    }

    #[test]
    fn the_timer_tells_a_minute_before_and_sleeps_on_time() {
        let t = Instant::now();
        let mut p = Plan::timer(30, t, W);
        let busy = Look { works: true, mid_step: true, ..Default::default() };
        assert_eq!(p.next(t + S(20), W + S(20), busy), Next::Wait);
        assert_eq!(p.next(t + S(50), W + S(50), busy), Next::Wait, "looks half a minute apart are no sleep");
        p.looked = None;
        assert_eq!(p.next(t + S(1739), W + S(1739), Look { idle: Some(S(1)), ..busy }), Next::Wait, "somebody here is no reason yet");
        assert_eq!(p.next(t + S(1740), W + S(1740), busy), Next::Announce);
        // the looks of each second in between are left out
        p.looked = None;
        assert_eq!(p.next(t + S(1799), W + S(1799), Look { idle: Some(S(100)), ..busy }), Next::Wait);
        assert_eq!(p.clone().next(t + S(1799), W + S(1799), Look { idle: Some(S(3)), ..busy }), Next::Forget(Why::Known), "a touch stops it");
        assert_eq!(p.next(t + S(1800), W + S(1800), Look { idle: Some(S(100)), ..busy }), Next::Go);
        assert!(!p.waits() && Plan::new(PowerAction::Sleep).waits(), "only a wait for downloads keeps the computer up");
    }

    #[test]
    fn a_plan_outlives_a_restart_of_hex() {
        let (t, w) = (Instant::now(), W + S(1_766_700_000));
        let timer = Plan::timer(30, t, w);
        assert_eq!(packed(timer), "Sleep 1766701800");
        // twenty seconds later in the new process, whose first clock has nothing to do with the old one
        let (t2, w2) = (t + S(5000), w + S(20));
        assert_eq!(unpacked(&packed(timer), t2, w2), Some(Plan { due: Some((t2 + S(1780), w + S(1800))), ..Plan::new(PowerAction::Sleep) }));
        assert_eq!(unpacked(&packed(timer), t2, w + S(9000)).unwrap().due.unwrap().0, t2, "late: at once, with its minute");
        for a in [PowerAction::Sleep, PowerAction::Shutdown] {
            assert_eq!(unpacked(&packed(Plan::new(a)), t, w), Some(Plan::new(a)));
        }
        for s in ["", "Restart", "Sleep x", "Sleep -1", "sleep"] {
            assert_eq!(unpacked(s, t, w), None, "{s}");
        }
        assert_eq!(unpacked("Sleep 18446744073709551615", t, w).unwrap().due.unwrap().0, t + S(12 * 3600));
    }

    #[test]
    fn the_timer_asks_over_a_game_and_does_nothing_without_an_answer() {
        let (t, game) = (Instant::now(), Look { game: true, ..Default::default() });
        let mut p = Plan::timer(30, t, W);
        assert_eq!(p.next(t, W, game), Next::Wait);
        p.looked = None;
        assert_eq!(p.next(t + S(1740), W, game), Next::Ask);
        for m in 0..59 {
            assert_eq!(p.next(t + S(1740 + m * 60), W, game), Next::Wait);
        }
        assert_eq!(p.clone().next(t + S(1740 + 3600), W, game), Next::Forget(Why::Game));
        assert_eq!(p.next(t + S(1740 + 3560), W, Look::default()), Next::Announce, "the game is over: the minute begins");
        assert_eq!(p.next(t + S(1740 + 3570), W, game), Next::Ask, "another one has begun");
        let mut p = Plan::timer(30, t, W);
        assert_eq!(p.next(t, W, Look::default()), Next::Wait);
        assert_eq!(p.next(t + S(8 * 3600), W + S(8 * 3600), Look::default()), Next::Forget(Why::Known), "the computer slept by itself");
    }

    #[test]
    fn a_dropped_plan_is_told_unless_the_player_knows() {
        assert_eq!(Why::Known.told(), None);
        for w in [Why::Game, Why::Step, Why::Writing, Why::Refused] {
            let word = w.told().unwrap();
            for a in ["sleep", "shutdown"] {
                let (head, line) = crate::sysmod::toast_text(hex_core::lang::Lang::En, "stayed", a, word);
                assert!(head.starts_with("The computer stayed") && !line.is_empty());
            }
        }
    }

    #[test]
    fn a_countdown_does_not_run_out_while_the_computer_sleeps() {
        // the lid was closed 10 s into the countdown and opened in the morning: both clocks went on, and nobody has touched a key yet
        let (t, night) = (Instant::now(), S(8 * 3600));
        for action in [PowerAction::Sleep, PowerAction::Shutdown] {
            let mut p = Plan { quiet: Some(t), countdown: Some(t), ..Plan::new(action) };
            let l = Look { idle: Some(night + S(60)), ..Default::default() };
            assert_eq!(p.next(t + S(10), W + S(10), l), Next::Wait);
            assert_eq!(p.next(t + S(10) + night, W + S(10) + night, l), Next::Forget(Why::Known));
            // systems whose first clock stands still in a sleep
            let mut p = Plan { quiet: Some(t), countdown: Some(t), looked: Some(W), ..Plan::new(action) };
            assert_eq!(p.next(t + S(60), W + night, l), Next::Forget(Why::Known));
        }
    }

    #[test]
    fn the_last_minute_of_the_timer_does_not_run_out_in_a_short_sleep() {
        let (t, l) = (Instant::now(), Look { idle: Some(S(600)), ..Default::default() });
        let mut p = Plan::timer(1, t, W);
        assert_eq!(p.next(t, W, l), Next::Announce);
        assert_eq!(p.next(t + S(20), W + S(1), l), Next::Wait);
        assert_eq!(p.next(t + S(65), W + S(46), l), Next::Forget(Why::Known));
    }

    #[test]
    fn nothing_is_switched_off_in_the_middle_of_a_step() {
        let t = Instant::now();
        let l = Look { mid_step: true, ..Default::default() };
        assert_eq!(Plan::new(PowerAction::Shutdown).next(t, W, l), Next::Forget(Why::Step));
        assert_eq!(Plan::new(PowerAction::Shutdown).next(t, W, Look { works: true, ..l }), Next::Wait);
        assert_eq!(Plan::new(PowerAction::Sleep).next(t, W, l), Next::Wait, "it goes on after a sleep");
        assert!(mid_step(&one(DownloadState::Installing, Some(1))[0]) && mid_step(&one(DownloadState::Downloading, None)[0]));
        assert!(!mid_step(&one(DownloadState::Downloading, Some(1))[0]) && !mid_step(&one(DownloadState::Queued, None)[0]));
    }

    #[test]
    fn what_hex_writes_is_waited_for_but_not_for_ever() {
        let t = Instant::now();
        let busy = Look { writing: true, ..Default::default() };
        let mut p = Plan { quiet: Some(t), countdown: Some(t), ..Plan::new(PowerAction::Shutdown) };
        assert_eq!(p.next(t + S(60), W, busy), Next::Wait);
        assert_eq!(p.next(t + S(90), W, Look::default()), Next::Go);
        let mut p = Plan { quiet: Some(t), ..Plan::new(PowerAction::Shutdown) };
        assert_eq!(p.next(t + S(100), W, busy), Next::Wait, "no countdown that cannot end");
        assert_eq!(p.next(t + S(110), W, Look::default()), Next::Announce);
        assert_eq!(p.next(t + S(120), W, busy), Next::Wait);
        assert_eq!(p.next(t + S(120) + SLOW_STEP, W, busy), Next::Forget(Why::Writing));
    }

    #[test]
    fn a_plan_waits_for_a_download_of_more_than_twelve_hours() {
        let (mut p, t) = (Progress::default(), Instant::now());
        let mut at = |h: u64, planned| p.works(t + S(h * 600), &one(DownloadState::Downloading, Some(h)), planned);
        assert!((0..200).all(|h| at(h, true)));
        assert!(!at(200, false));
    }

    #[test]
    fn a_line_that_never_gets_its_turn_is_soon_left_alone() {
        let (mut p, t) = (Progress::default(), Instant::now());
        assert!(p.works(t, &one(DownloadState::Queued, None), false));
        assert!(!p.works(t + STALLED, &one(DownloadState::Queued, None), false));
    }

    #[test]
    fn a_battery_is_not_emptied_for_a_download() {
        assert!(may_hold(false, None) && may_hold(true, None));
        assert!(!may_hold(false, Some(100)));
        assert!(may_hold(true, Some(60)) && !may_hold(true, Some(LOW)));
    }

    #[test]
    fn a_waiting_line_is_not_work() {
        let item = |state: &str, wait: serde_json::Value| {
            serde_json::from_value::<DownloadItem>(serde_json::json!({
                "id": "steam:1", "source": "steam", "title": "x", "kind": "install", "state": state, "wait": wait, "issue": null,
                "bytesDone": 1, "bytesTotal": 2, "estimated": false, "speedBps": null, "etaSecs": null, "folder": null, "drive": null,
                "external": true, "actions": [], "startedAt": 0, "finishedAt": null
            }))
            .unwrap()
        };
        let n = |i| under_way(1000, &DownloadsView { active: vec![i], ..Default::default() }).len();
        assert_eq!(n(item("downloading", serde_json::Value::Null)), 1, "a store's own download counts");
        assert_eq!(n(item("queued", "otherDownload".into())), 1);
        assert_eq!(n(item("queued", "noConnection".into())), 1, "the store goes on when the network is back");
        let due = |secs: i64| n(DownloadItem { due_at: Some(1000 + secs), ..item("queued", "storeQueue".into()) });
        assert_eq!((due(5 * 60), due(5 * 3600)), (1, 0), "an update for the night does not hold up the sleep");
        for (state, wait) in
            [("paused", serde_json::Value::Null), ("queued", "yourAnswer".into()), ("queued", "gameRunning".into()), ("queued", "closeClient".into())]
        {
            assert_eq!(n(item(state, wait)), 0, "{state}");
        }
    }
}
