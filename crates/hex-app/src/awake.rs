//! While something downloads the computer does not fall asleep by itself, and it can sleep (or shut down) when the downloads are done.
//!
//! Both hang on the list of `downloads.rs`, so they know what that knows: Hex's own downloads and those a store makes by itself, as far
//! as Hex sees them. One thread, which sleeps without a timer while nothing downloads and nothing is planned.
//!
//! **What counts** is progress, not a line in the list: a download whose bytes stand still for [`STALLED`] no longer keeps the computer
//! awake; steps without bytes (checking, unpacking, moving) get [`SLOW_STEP`]. After [`LONGEST`] without a break it is over in any case.
//! **On battery** nothing is held: a laptop in a bag or a handheld must not run itself empty for a download that can go on tomorrow.
//! Only somebody who has asked for "sleep when done" gets it there too, down to [`LOW`] per cent, or the computer would never see the end.

use hex_core::{DownloadItem, DownloadState, DownloadWait, DownloadsView};
use hex_platform::awake::{AwakeHold, FakeAwake, KeepAwake};
use hex_platform::couch::PowerAction;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::{Condvar, Mutex, MutexGuard, Once, PoisonError};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

const STALLED: Duration = Duration::from_secs(15 * 60);
const SLOW_STEP: Duration = Duration::from_secs(60 * 60);
const LONGEST: Duration = Duration::from_secs(12 * 3600);
const LOW: u8 = 20;
/// Between two games of a queue nothing is busy for a moment, and Steam checks what it has loaded.
const SETTLE: Duration = Duration::from_secs(90);
pub const COUNTDOWN: Duration = Duration::from_secs(60);
const LOOK: Duration = Duration::from_secs(30);

/// `{ action, left }`: the countdown runs; `{ action: null }`: it is over, whatever the reason.
const EVENT: &str = "couch-later";

// ---- what is going on (pure) -------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
struct Seen {
    id: String,
    state: DownloadState,
    bytes: Option<u64>,
}

/// Downloads that are on their way, or next in line for it.
fn under_way(v: &DownloadsView) -> Vec<Seen> {
    let next = |i: &DownloadItem| {
        i.state == DownloadState::Queued && matches!(i.wait, None | Some(DownloadWait::OtherDownload | DownloadWait::ClosingClient | DownloadWait::StoreQueue))
    };
    v.active.iter().filter(|i| i.state.is_busy() || next(i)).map(|i| Seen { id: i.id.clone(), state: i.state, bytes: i.bytes_done }).collect()
}

/// Which downloads really move.
#[derive(Default)]
struct Progress {
    since: HashMap<String, (Seen, Instant)>,
    began: Option<Instant>,
}

impl Progress {
    fn works(&mut self, now: Instant, seen: &[Seen]) -> bool {
        self.since.retain(|id, _| seen.iter().any(|s| s.id == *id));
        let mut moves = false;
        for s in seen {
            let e = self.since.entry(s.id.clone()).or_insert_with(|| (s.clone(), now));
            if e.0 != *s {
                *e = (s.clone(), now);
            }
            let patience = if s.state == DownloadState::Downloading && s.bytes.is_some() { STALLED } else { SLOW_STEP };
            moves |= now.duration_since(e.1) < patience;
        }
        if !moves {
            self.began = None;
            return false;
        }
        now.duration_since(*self.began.get_or_insert(now)) < LONGEST
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Plan {
    action: PowerAction,
    /// Nothing downloads since.
    quiet: Option<Instant>,
    countdown: Option<Instant>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Next {
    Wait,
    /// The countdown begins now.
    Announce,
    /// Another download has begun: the countdown is off, the plan stays.
    NotYet,
    /// Somebody is here.
    Forget,
    Go,
}

impl Plan {
    fn new(action: PowerAction) -> Self {
        Plan { action, quiet: None, countdown: None }
    }

    /// `idle`: for how long nobody has touched the computer, where the system tells.
    fn next(&mut self, now: Instant, works: bool, game: bool, idle: Option<Duration>) -> Next {
        if game {
            return Next::Forget;
        }
        if works {
            self.quiet = None;
            return if self.countdown.take().is_some() { Next::NotYet } else { Next::Wait };
        }
        let quiet = now.duration_since(*self.quiet.get_or_insert(now));
        let Some(from) = self.countdown else {
            if quiet < SETTLE {
                return Next::Wait;
            }
            self.countdown = Some(now);
            return Next::Announce;
        };
        let counted = now.duration_since(from);
        // a second of room: the two clocks are not read at the same moment
        if idle.is_some_and(|i| i + Duration::from_secs(1) < counted) {
            Next::Forget
        } else if counted >= COUNTDOWN {
            Next::Go
        } else {
            Next::Wait
        }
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
    let seen = under_way(view);
    let changed = with(|n| {
        let changed = n.seen.is_empty() != seen.is_empty();
        n.works |= changed && !seen.is_empty();
        n.seen = seen;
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
    if had.is_some_and(|p| p.countdown.is_some()) {
        over(app);
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Later {
    /// Something downloads, so "when the downloads are done" is a time that comes.
    available: bool,
    action: Option<PowerAction>,
}

pub fn later() -> Later {
    with(|n| Later { available: n.works, action: n.plan.map(|p| p.action) })
}

/// Plans what happens when the downloads are done, or (`None`) forgets it.
#[tauri::command(async)]
pub fn couch_later(app: AppHandle, action: Option<PowerAction>) -> Result<(), String> {
    let counting = with(|n| {
        if action == Some(PowerAction::Restart) || (action.is_some() && !n.works) {
            return Err("nothing to wait for");
        }
        let before = std::mem::replace(&mut n.plan, action.map(Plan::new));
        Ok(before.is_some_and(|p| p.countdown.is_some()))
    })?;
    crate::diag::step(&match action {
        Some(a) => format!("system menu: {a:?} when the downloads are done"),
        None => "the planned sleep is off".to_string(),
    });
    if counting {
        over(&app);
    }
    start(&app);
    NOW.1.notify_all();
    Ok(())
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
        let (works, planned, counting) = with(|n| {
            if std::mem::take(&mut n.fresh) {
                progress = Progress::default();
            }
            n.works = progress.works(Instant::now(), &n.seen);
            (n.works, n.plan.is_some(), n.plan.is_some_and(|p| p.countdown.is_some()))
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
        if planned {
            let game = crate::downloads::game_running(app);
            let idle = if counting { system().idle() } else { None };
            let (next, action) = with(|n| {
                let Some(p) = n.plan.as_mut() else { return (Next::Wait, None) };
                let (next, action) = (p.next(Instant::now(), works, game, idle), p.action);
                if matches!(next, Next::Forget | Next::Go) {
                    n.plan = None;
                }
                (next, Some(action))
            });
            if let Some(a) = action {
                carry_on(app, next, a, counting, &mut held);
            }
        }
        let g = NOW.0.lock().unwrap_or_else(PoisonError::into_inner);
        let n = g.as_ref();
        let pause = match n.and_then(|n| n.plan) {
            Some(p) if p.countdown.is_some() => Some(Duration::from_secs(1)),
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

fn carry_on(app: &AppHandle, next: Next, action: PowerAction, counting: bool, held: &mut Option<Box<dyn AwakeHold>>) {
    match next {
        Next::Wait => {}
        Next::Announce => {
            crate::diag::step(&format!("the downloads are done: {action:?} in {} s", COUNTDOWN.as_secs()));
            let _ = app.emit(EVENT, serde_json::json!({ "action": action, "left": COUNTDOWN.as_secs() }));
            if !crate::sysmod::in_front(app) {
                use crate::texts::{say, T};
                let head = say(app, if action == PowerAction::Sleep { T::later_sleep } else { T::later_shutdown }, &[]);
                let knows = system().idle().is_some();
                let _ = crate::platform::get().notifier().notify(&head, &say(app, if knows { T::later_stop } else { T::later_open }, &[]));
            }
        }
        Next::NotYet => over(app),
        Next::Forget => {
            crate::diag::step("somebody is here: the planned sleep is off");
            if counting {
                over(app);
            }
        }
        Next::Go => {
            over(app);
            // a game that was started past Hex; this look goes through all processes, so it is made once
            if crate::downloads::game_running_now(app) {
                crate::diag::step("a game is running: the planned sleep is off");
                return;
            }
            *held = None;
            if let Err(e) = crate::couch::carry_out(app, action, false) {
                crate::diag::step(&format!("the planned {action:?} did not happen: {e}"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: fn(u64) -> Duration = Duration::from_secs;
    fn one(state: DownloadState, bytes: Option<u64>) -> Vec<Seen> {
        vec![Seen { id: "steam:1".into(), state, bytes }]
    }

    #[test]
    fn only_progress_counts() {
        let (mut p, t) = (Progress::default(), Instant::now());
        assert!(!p.works(t, &[]));
        assert!(p.works(t, &one(DownloadState::Downloading, Some(1))));
        assert!(p.works(t + S(800), &one(DownloadState::Downloading, Some(1))));
        assert!(!p.works(t + STALLED, &one(DownloadState::Downloading, Some(1))), "the bytes stand still");
        assert!(p.works(t + STALLED + S(1), &one(DownloadState::Downloading, Some(2))), "and move again");
        assert!(p.works(t + STALLED + S(2), &one(DownloadState::Installing, Some(2))));
        assert!(p.works(t + STALLED + S(3000), &one(DownloadState::Installing, Some(2))), "unpacking takes its time");
        assert!(!p.works(t + STALLED + S(3700), &one(DownloadState::Installing, Some(2))));
    }

    #[test]
    fn there_is_a_limit_in_hours() {
        let (mut p, t) = (Progress::default(), Instant::now());
        let mut at = |h: u64| p.works(t + S(h * 600), &one(DownloadState::Downloading, Some(h)));
        assert!((0..72).all(&mut at));
        assert!(!at(72) && !at(73), "it does not start over by itself");
        assert!(!p.works(t + S(74 * 600), &[]));
        assert!(p.works(t + S(75 * 600), &one(DownloadState::Downloading, Some(1))), "after a pause it does");
    }

    #[test]
    fn sleeps_after_a_pause_and_a_countdown() {
        let (mut p, t) = (Plan::new(PowerAction::Sleep), Instant::now());
        assert_eq!(p.next(t, true, false, None), Next::Wait);
        assert_eq!(p.next(t + S(10), false, false, None), Next::Wait, "the next one of the queue may begin");
        assert_eq!(p.next(t + S(20), true, false, None), Next::Wait);
        assert_eq!(p.next(t + S(30), false, false, None), Next::Wait);
        assert_eq!(p.next(t + S(110), false, false, None), Next::Wait);
        assert_eq!(p.next(t + S(120), false, false, None), Next::Announce);
        assert_eq!(p.next(t + S(150), false, false, Some(S(600))), Next::Wait);
        assert_eq!(p.next(t + S(180), false, false, Some(S(600))), Next::Go);
    }

    #[test]
    fn a_touch_a_game_or_a_new_download_stops_it() {
        let t = Instant::now();
        let counting = Plan { action: PowerAction::Sleep, quiet: Some(t), countdown: Some(t) };
        assert_eq!(counting.clone().next(t + S(30), false, false, Some(S(4))), Next::Forget);
        assert_eq!(counting.clone().next(t + S(30), false, false, Some(S(30))), Next::Wait, "the last touch was before");
        assert_eq!(counting.clone().next(t + S(90), false, true, None), Next::Forget);
        let mut p = counting;
        assert_eq!(p.next(t + S(30), true, false, None), Next::NotYet);
        assert_eq!((p.quiet, p.countdown), (None, None));
        assert_eq!(Plan::new(PowerAction::Sleep).next(t, true, true, None), Next::Forget, "a game cancels it before that too");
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
        let n = |i| under_way(&DownloadsView { active: vec![i], ..Default::default() }).len();
        assert_eq!(n(item("downloading", serde_json::Value::Null)), 1, "a store's own download counts");
        assert_eq!(n(item("queued", "otherDownload".into())), 1);
        for (state, wait) in
            [("paused", serde_json::Value::Null), ("queued", "yourAnswer".into()), ("queued", "gameRunning".into()), ("queued", "closeClient".into())]
        {
            assert_eq!(n(item(state, wait)), 0, "{state}");
        }
    }
}
