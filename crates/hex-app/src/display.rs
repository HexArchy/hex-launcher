//! "Screen and sound" of a game (opt-in): which display is the main one, its resolution and refresh rate, HDR, the sound output and the
//! power plan while one game runs.
//!
//! Safety rules. Nothing is touched unless the user chose it for that game. What was found before a change is written to
//! `<data>\display-restore.json` BEFORE anything changes, with what it is changed to, and put back when the game stops, when the
//! launcher quits, and at the next start if the launcher or the PC died in between. Put back is only what still is as we left it: a
//! change the user made during the game stays. A display or output that is away keeps its line in the record until it is back. While
//! somebody plays from this PC on another device nothing is changed or put back: the streaming program owns the screen then.
//! The settings belong to the game they were chosen for: when it ends and another game runs on, that one gets its own.
//! A resolution can be chosen only after it was seen on the screen (`Controller::try_mode`, Windows' own 15 seconds).

use hex_platform::{AudioControl, DisplayControl, DisplayMode, DisplayPart, PowerControl, StreamingHost};
use hex_store::persist;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mode {
    pub w: u32,
    pub h: u32,
    pub hz: u32,
}

impl From<DisplayMode> for Mode {
    fn from(m: DisplayMode) -> Mode {
        Mode { w: m.width, h: m.height, hz: m.refresh_hz }
    }
}

impl From<Mode> for DisplayMode {
    fn from(m: Mode) -> DisplayMode {
        DisplayMode { width: m.w, height: m.h, refresh_hz: m.hz }
    }
}

impl Mode {
    /// 59.94 Hz is told as 59 or 60, depending on who is asked.
    fn like(self, o: Mode) -> bool {
        (self.w, self.h) == (o.w, o.h) && self.hz.abs_diff(o.hz) <= 1
    }
}

/// A device of this PC, with its name for the time it is not connected.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Named {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Pref {
    /// HDR on while the game runs.
    pub hdr: bool,
    /// Resolution and refresh rate while the game runs.
    pub mode: Option<Mode>,
    /// The display `mode` was seen on. On another one (a new monitor, a backup from another PC) it is not set. Files of versions before
    /// 0.5 do not say it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode_on: Option<String>,
    /// The display the game opens on; `None`: the main one, whichever it is. `hdr` and `mode` are meant for it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screen: Option<Named>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sound: Option<Named>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan: Option<Named>,
    /// Without a `screen`: the display the game is played on now, when that is not the main one (`samescreen.rs`). Never saved.
    #[serde(skip)]
    pub here: Option<String>,
}

impl Pref {
    /// The display `mode` and `hdr` are for; `None`: the chosen one is not there.
    fn target<'a>(&self, all: &'a [hex_platform::Screen]) -> Option<&'a hex_platform::Screen> {
        match self.screen.as_ref().map(|s| &s.id).or(self.here.as_ref()) {
            Some(id) => all.iter().find(|s| s.id == *id),
            None => all.iter().find(|s| s.main),
        }
    }

    pub fn is_empty(&self) -> bool {
        *self == Pref::default()
    }

    fn check(&self) -> Result<(), String> {
        if self.mode.is_some_and(|m| m.w < 640 || m.h < 480 || m.w > 16384 || m.h > 16384 || m.hz < 24 || m.hz > 1000) {
            return Err("bad display mode".into());
        }
        let long = |n: &Named| n.id.is_empty() || n.id.len() > 400 || n.name.len() > 400;
        if [&self.screen, &self.sound, &self.plan].into_iter().flatten().any(long) || self.mode_on.as_ref().is_some_and(|m| m.len() > 400) {
            return Err("bad device".into());
        }
        Ok(())
    }
}

// ---- what the page shows

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenInfo {
    pub id: String,
    pub name: String,
    pub main: bool,
    pub mode: Mode,
    /// `None`: cannot be switched.
    pub hdr: Option<bool>,
    pub modes: Vec<Mode>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    pub screens: Vec<ScreenInfo>,
    pub outputs: Vec<hex_platform::couch::AudioOutput>,
    pub plans: Vec<hex_platform::couch::PowerPlan>,
    /// Somebody plays from this PC on another device now.
    pub streaming: bool,
}

// ---- the record

/// `was`: the platform's own snapshot of all displays before the change, where it has one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "what", rename_all = "camelCase")]
enum Change {
    Main {
        from: String,
        to: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        was: Option<String>,
    },
    Mode {
        screen: String,
        from: Mode,
        to: Mode,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        was: Option<String>,
    },
    Hdr {
        screen: String,
        from: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        was: Option<String>,
    },
    Sound {
        from: String,
        to: String,
    },
    Plan {
        from: String,
        to: String,
    },
}

impl Change {
    fn word(&self) -> &'static str {
        match self {
            Change::Main { .. } => "main display",
            Change::Mode { .. } => "mode",
            Change::Hdr { .. } => "HDR",
            Change::Sound { .. } => "sound output",
            Change::Plan { .. } => "power plan",
        }
    }

    /// The order of giving back: the picture first, the main display last of it; the sound of a TV follows its picture.
    fn rank(&self) -> u8 {
        match self {
            Change::Hdr { .. } => 0,
            Change::Mode { .. } => 1,
            Change::Main { .. } => 2,
            Change::Sound { .. } => 3,
            Change::Plan { .. } => 4,
        }
    }

    /// The thing both change is the same one.
    fn same_thing(&self, o: &Change) -> bool {
        use Change::*;
        match (self, o) {
            (Main { .. }, Main { .. }) | (Sound { .. }, Sound { .. }) | (Plan { .. }, Plan { .. }) => true,
            (Mode { screen: a, .. }, Mode { screen: b, .. }) | (Hdr { screen: a, .. }, Hdr { screen: b, .. }) => a == b,
            _ => false,
        }
    }
}

/// What we changed (and so must give back), in the order it was done.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Record {
    /// Everybody who counts on it; put back when the last one is gone.
    games: Vec<String>,
    changes: Vec<Change>,
    at: i64,
    /// Versions before 0.5: the primary display had HDR like this. Their mode was a temporary one and is gone with their process.
    #[serde(skip_serializing)]
    hdr: Option<bool>,
}

/// A line whose device never came back is not kept for ever.
const KEEP_SECS: i64 = 30 * 86400;
/// Windows' own time to say "keep these settings".
pub const TRY_FOR: Duration = Duration::from_secs(15);
const TRIAL: &str = "?try";

/// The machine, as the four capabilities that matter here.
#[derive(Clone, Copy)]
pub struct Pc {
    pub display: &'static dyn DisplayControl,
    pub audio: &'static dyn AudioControl,
    pub power: &'static dyn PowerControl,
    pub streaming: &'static dyn StreamingHost,
}

pub struct Controller {
    pc: Pc,
    file: PathBuf,
    /// Games of this run that hold the record, with how often each was started: a game can start again before the end of its last run
    /// was handled.
    live: HashMap<String, u32>,
    /// What the running games asked for, for the time when they are alone.
    wants: HashMap<String, Pref>,
    /// Those whose processes were seen: without them they have ended, not just not begun.
    ran: HashSet<String>,
    /// Those that were found gone; the word about their end is still on its way (see `gone`).
    early: HashSet<String>,
    trial: Option<(Instant, String, Mode)>,
    /// Modes the user saw and kept since the start.
    seen: Vec<(String, Mode)>,
    /// How long to wait between two tries at a display while its sound comes back.
    pause: Duration,
}

impl Controller {
    pub fn new(pc: Pc, base_root: &Path) -> Controller {
        let pause = Duration::from_millis(500);
        let file = base_root.join("display-restore.json");
        Controller { pc, file, live: HashMap::new(), wants: HashMap::new(), ran: HashSet::new(), early: HashSet::new(), trial: None, seen: Vec::new(), pause }
    }

    fn record(&self) -> Option<Record> {
        let mut r = persist::read_json_lenient::<Record>(&self.file).ok().and_then(|(v, _)| v)?;
        if let (Some(from), Some(s)) = (r.hdr.take(), self.screens().and_then(|s| s.into_iter().find(|s| s.main))) {
            r.changes.push(Change::Hdr { screen: s.id, from, was: None });
            r.at = hex_store::now_unix();
        }
        Some(r)
    }

    fn write(&self, r: &Record) -> bool {
        if r.changes.is_empty() {
            let _ = std::fs::remove_file(&self.file);
            return true;
        }
        persist::write_json_atomic(&self.file, r).is_ok()
    }

    /// `None`: cannot be told now (a locked or remote session, every display asleep).
    fn screens(&self) -> Option<Vec<hex_platform::Screen>> {
        self.pc.display.screens().ok().filter(|s| !s.is_empty())
    }

    fn held(&self, r: &Record) -> bool {
        r.games.iter().any(|g| self.live.contains_key(g))
    }

    /// The games in the record: at a start of Hex, those of the run before.
    pub fn games(&self) -> Vec<String> {
        self.record().map(|r| r.games).unwrap_or_default()
    }

    /// The processes of this game are there.
    pub fn runs(&mut self, game: &str) {
        self.ran.insert(game.to_string());
    }

    /// The other games that hold settings and were seen running: is one gone by now, its end is only not told yet (see `gone`).
    pub fn others(&self, than: &str) -> Vec<String> {
        self.live.keys().filter(|g| *g != than && self.ran.contains(*g)).cloned().collect()
    }

    /// A running game has ended before anybody said so. The `release` that still comes for it is not for a new start of it.
    pub fn gone(&mut self, game: &str) -> Vec<&'static str> {
        let done = self.release(game);
        self.early.insert(game.to_string());
        done
    }

    /// One run of this game, seen running, holds the settings.
    pub fn holds(&self, game: &str) -> bool {
        self.live.get(game) == Some(&1) && self.ran.contains(game)
    }

    /// [`gone`](Self::gone), only for a game that [`holds`](Self::holds): a mark for any other would swallow the end of its next run.
    pub fn gone_early(&mut self, game: &str) -> Vec<&'static str> {
        if self.holds(game) {
            self.gone(game)
        } else {
            Vec::new()
        }
    }

    /// A game that was found [`gone`](Self::gone) only started itself again: it gets its settings back, and its end is still to come.
    pub fn came_back(&mut self, game: &str, pref: &Pref) -> Vec<&'static str> {
        if !self.early.remove(game) {
            return Vec::new();
        }
        let done = self.begin(game, pref);
        self.runs(game);
        done
    }

    /// Something waits to be put back and nobody holds it any more.
    pub fn owes(&self) -> bool {
        self.record().is_some_and(|r| !self.held(&r))
    }

    /// Counts a game as running that this run of Hex did not start.
    pub fn adopt(&mut self, game: &str) {
        *self.live.entry(game.to_string()).or_default() += 1;
    }

    /// Sets screen and sound for a game that is about to start. Answers what was changed, for the log.
    pub fn begin(&mut self, game: &str, pref: &Pref) -> Vec<&'static str> {
        self.end_trial(false);
        if pref.is_empty() || self.pc.streaming.session_active() {
            return Vec::new();
        }
        self.wants.insert(game.to_string(), pref.clone());
        if let Some(mut r) = self.record() {
            if self.held(&r) {
                // Another game runs with its own settings: they stay while it does (see `hand_over`).
                if !r.games.iter().any(|g| g == game) {
                    r.games.push(game.to_string());
                    self.write(&r);
                }
                self.adopt(game);
                self.ran.remove(game); // a new run of it, not seen yet
                return Vec::new();
            }
            // left from before: "what it was" must always be the user's own state
            self.settle();
        }
        let done = self.apply(game, pref);
        if done.is_some() {
            self.adopt(game);
        }
        done.unwrap_or_default()
    }

    /// Makes the changes for a game while nobody holds any. `None`: nothing had to be changed, or nothing may be.
    fn apply(&mut self, game: &str, pref: &Pref) -> Option<Vec<&'static str>> {
        let old = self.record().unwrap_or_default();
        let plan: Vec<Change> = self.plan(pref).into_iter().filter(|c| !old.changes.iter().any(|o| o.same_thing(c))).collect();
        if plan.is_empty() {
            return None;
        }
        let mut r = Record { games: vec![game.to_string()], changes: old.changes, at: hex_store::now_unix(), hdr: None };
        let kept = r.changes.len();
        r.changes.extend(plan.iter().cloned());
        // The way back is on disk before anything changes. If it cannot be written, nothing changes.
        if !self.write(&r) {
            return None;
        }
        let mut done = Vec::new();
        r.changes.truncate(kept);
        for mut c in plan {
            if !self.make(&c, !done.is_empty()) {
                continue;
            }
            if let Change::Mode { screen, to, .. } = &mut c {
                // what the display really shows now is what "still as we left it" is compared with
                if let Some(s) = self.screens().and_then(|s| s.into_iter().find(|s| s.id == *screen)) {
                    *to = s.mode.into();
                }
            }
            done.push(c.word());
            r.changes.push(c);
        }
        self.write(&r);
        Some(done)
    }

    /// The differences between what is and what the game wants, out of what this PC has right now.
    fn plan(&self, pref: &Pref) -> Vec<Change> {
        let mut out = Vec::new();
        if pref.screen.is_some() || pref.mode.is_some() || pref.hdr {
            let all = self.screens().unwrap_or_default();
            let was = self.pc.display.snapshot();
            let main = all.iter().find(|s| s.main);
            // the chosen display is not there: its mode and HDR are not meant for another one
            if let Some(t) = pref.target(&all) {
                // only a display the user chose becomes the main one
                if let Some(m) = main.filter(|m| pref.screen.is_some() && m.id != t.id) {
                    out.push(Change::Main { from: m.id.clone(), to: t.id.clone(), was: was.clone() });
                }
                let have = Mode::from(t.mode);
                if let Some(want) = pref.mode.filter(|m| *m != have && pref.mode_on.as_ref().is_none_or(|on| *on == t.id)) {
                    if self.pc.display.modes(&t.id).unwrap_or_default().contains(&want.into()) {
                        out.push(Change::Mode { screen: t.id.clone(), from: have, to: want, was: was.clone() });
                    }
                }
                if pref.hdr && t.hdr == Some(false) {
                    out.push(Change::Hdr { screen: t.id.clone(), from: false, was });
                }
            }
        }
        if let Some(want) = &pref.sound {
            let all = self.pc.audio.outputs().unwrap_or_default();
            if let Some(now) = all.iter().find(|o| o.current).filter(|o| o.id != want.id && all.iter().any(|x| x.id == want.id)) {
                out.push(Change::Sound { from: now.id.clone(), to: want.id.clone() });
            }
        }
        if let Some(want) = &pref.plan {
            let all = self.pc.power.plans();
            if let Some(now) = all.iter().find(|p| p.current).filter(|p| p.id != want.id && all.iter().any(|x| x.id == want.id)) {
                out.push(Change::Plan { from: now.id.clone(), to: want.id.clone() });
            }
        }
        out
    }

    fn make(&self, c: &Change, screen_moved: bool) -> bool {
        match c {
            Change::Main { to, .. } => self.pc.display.set_main(to).is_ok(),
            Change::Mode { screen, to, .. } => self.pc.display.set_mode(screen, (*to).into()).is_ok(),
            Change::Hdr { screen, from, .. } => self.pc.display.set_hdr(screen, !from).is_ok(),
            // the sound of a TV goes away for a moment when its picture changes
            Change::Sound { to, .. } => (0..if screen_moved { 4 } else { 1 }).any(|n| {
                if n > 0 {
                    std::thread::sleep(self.pause);
                }
                self.pc.audio.set_output(to).is_ok()
            }),
            Change::Plan { to, .. } => self.pc.power.set_plan(to).is_ok(),
        }
    }

    /// Puts one thing back if it still is as we left it. False: not possible now, to be tried again.
    fn undo(&self, c: &Change) -> bool {
        let d = self.pc.display;
        // exactly as it was, or at least by its plain value
        let exact = |part, id: &str, was: &Option<String>| was.as_ref().is_some_and(|w| d.put_back(part, id, w).is_ok());
        match c {
            // Main display and mode were set for the moment only: when their display went away, the system has gone back by itself.
            // Where they are saved (`lasting`), they are there again with the display.
            Change::Main { from, to, was } => {
                let Some(all) = self.screens() else { return false };
                let here = |id: &String| all.iter().any(|s| s.id == *id);
                if !here(from) || !here(to) {
                    return !d.lasting();
                }
                let ours = all.iter().any(|s| s.main && s.id == *to);
                !ours || exact(DisplayPart::Main, from, was) || d.set_main(from).is_ok()
            }
            Change::Mode { screen, from, to, was } => {
                let Some(all) = self.screens() else { return false };
                let Some(s) = all.iter().find(|s| s.id == *screen) else { return !d.lasting() };
                !Mode::from(s.mode).like(*to) || exact(DisplayPart::Mode, screen, was) || d.set_mode(screen, (*from).into()).is_ok()
            }
            // Windows remembers HDR for a display that is away
            Change::Hdr { screen, from, was } => match self.screens().unwrap_or_default().iter().find(|s| s.id == *screen) {
                None => false,
                Some(s) => s.hdr != Some(!from) || exact(DisplayPart::Hdr, screen, was) || d.set_hdr(screen, *from).is_ok(),
            },
            Change::Sound { from, to } => {
                let Ok(all) = self.pc.audio.outputs() else { return false };
                let ours = match all.iter().find(|o| o.id == *to) {
                    Some(o) => o.current,
                    // gone with its display: Windows took another one for now and would return to ours later
                    None => true,
                };
                !ours || self.pc.audio.set_output(from).is_ok()
            }
            Change::Plan { from, to } => {
                let all = self.pc.power.plans();
                let ours = all.iter().any(|p| p.current && p.id == *to) && all.iter().any(|p| p.id == *from);
                !ours || self.pc.power.set_plan(from).is_ok()
            }
        }
    }

    /// Puts back what nobody holds. Answers what was handled; the rest stays in the record.
    pub fn settle(&mut self) -> Vec<&'static str> {
        let Some(mut r) = self.record() else { return Vec::new() };
        if self.held(&r) || self.pc.streaming.session_active() {
            return Vec::new();
        }
        r.games.clear();
        let old = hex_store::now_unix() - r.at > KEEP_SECS;
        let (mut done, mut left) = (Vec::new(), Vec::new());
        r.changes.sort_by_key(Change::rank);
        for c in std::mem::take(&mut r.changes) {
            if old || self.undo(&c) {
                done.push(c.word());
            } else {
                left.push(c);
            }
        }
        r.changes = left;
        self.write(&r);
        done
    }

    /// A game ended, or did not start.
    pub fn release(&mut self, game: &str) -> Vec<&'static str> {
        if self.early.remove(game) {
            return Vec::new();
        }
        match self.live.get_mut(game) {
            None => {
                self.wants.remove(game);
                self.ran.remove(game);
                return Vec::new();
            }
            Some(n) if *n > 1 => {
                *n -= 1;
                return Vec::new();
            }
            Some(_) => self.live.remove(game),
        };
        self.wants.remove(game);
        self.ran.remove(game);
        self.hand_over(game);
        self.settle()
    }

    /// The game whose settings these are has ended and another one runs on: it gets its own, as if it had been started now. The same
    /// ones, or a game that was only found running, change nothing.
    fn hand_over(&mut self, gone: &str) {
        let Some(r) = self.record() else { return };
        let left: Vec<String> = r.games.iter().filter(|g| self.live.contains_key(*g)).cloned().collect();
        let Some((next, pref)) = left.first().and_then(|n| Some((n.clone(), self.wants.get(n)?.clone()))) else { return };
        if r.games.first().is_none_or(|g| g != gone) || self.pc.streaming.session_active() {
            return;
        }
        // `settle` and `apply` are for a time without games
        let live = std::mem::take(&mut self.live);
        if !self.fits(&pref, &r) {
            self.settle();
            self.apply(&next, &pref);
        }
        self.live = live;
        if let Some(mut now) = self.record() {
            // also for the next start of Hex: these games are the ones it has to look for
            now.games = left;
            self.write(&now);
        }
    }

    /// Whether the changes in the record are those this game wants.
    fn fits(&self, pref: &Pref, r: &Record) -> bool {
        let wanted = |c: &Change| match c {
            Change::Main { to, .. } => pref.screen.as_ref().is_some_and(|s| s.id == *to),
            Change::Mode { to, .. } => pref.mode.is_some_and(|m| m.like(*to)),
            Change::Hdr { from, .. } => pref.hdr != *from,
            Change::Sound { to, .. } => pref.sound.as_ref().is_some_and(|s| s.id == *to),
            Change::Plan { to, .. } => pref.plan.as_ref().is_some_and(|s| s.id == *to),
        };
        r.changes.iter().all(wanted) && self.plan(pref).is_empty()
    }

    /// Hex closes: nobody will see the games end, so everything goes back now.
    pub fn release_all(&mut self) -> Vec<&'static str> {
        self.trial = None;
        self.live.clear();
        self.wants.clear();
        self.settle()
    }

    /// Shows a mode for `TRY_FOR`. It goes back by itself, also when the picture is black and nobody can answer.
    pub fn try_mode(&mut self, screen: &str, mode: Mode) -> Result<(), &'static str> {
        self.end_trial(false);
        if self.pc.streaming.session_active() {
            return Err("streaming");
        }
        self.settle();
        if self.record().is_some_and(|r| self.held(&r) || r.changes.iter().any(|c| matches!(c, Change::Mode { screen: s, .. } if s == screen))) {
            return Err("busy");
        }
        let s = self.screens().and_then(|s| s.into_iter().find(|s| s.id == screen)).ok_or("gone")?;
        if !self.pc.display.modes(screen).unwrap_or_default().contains(&mode.into()) {
            return Err("gone");
        }
        let mut r = self.record().unwrap_or_default();
        r.games = vec![TRIAL.into()];
        r.at = hex_store::now_unix();
        r.changes.push(Change::Mode { screen: screen.into(), from: s.mode.into(), to: mode, was: self.pc.display.snapshot() });
        if !self.write(&r) {
            return Err("failed");
        }
        self.adopt(TRIAL);
        self.trial = Some((Instant::now() + TRY_FOR, screen.into(), mode));
        if self.pc.display.set_mode(screen, mode.into()).is_err() {
            self.end_trial(false);
            return Err("failed");
        }
        Ok(())
    }

    /// The old mode comes back either way; `keep` remembers that the new one was seen. False: too late, or nothing was tried.
    pub fn end_trial(&mut self, keep: bool) -> bool {
        let Some((until, screen, mode)) = self.trial.take() else { return false };
        let ok = keep && Instant::now() < until;
        if ok {
            self.seen.push((screen, mode));
        }
        self.release(TRIAL);
        ok
    }

    pub fn trial_left(&self) -> Option<Duration> {
        self.trial.as_ref().map(|t| t.0.saturating_duration_since(Instant::now()))
    }

    /// What may be saved for a game. A mode has to have been seen on its display: kept in a trial, in use now, or saved before, for this
    /// game or another one (`known`).
    pub fn checked<'a>(&self, mut new: Pref, known: impl IntoIterator<Item = &'a Pref>) -> Option<Pref> {
        new.mode_on = None;
        let Some(m) = new.mode else { return Some(new) };
        let all = self.screens().unwrap_or_default();
        let target = new.target(&all);
        new.here = None;
        if let Some(t) = target.filter(|t| m == t.mode.into() || self.seen.iter().any(|(s, x)| *s == t.id && *x == m)) {
            new.mode_on = Some(t.id.clone());
            return Some(new);
        }
        let id = |p: &Pref| p.screen.as_ref().map(|s| s.id.clone());
        let mut same: Vec<&Pref> = known.into_iter().filter(|o| o.mode == new.mode && (id(o) == id(&new) || o.mode_on.is_some())).collect();
        // seen on the display it is for now, else as it was chosen
        let here = same.iter().position(|o| target.is_some_and(|t| o.mode_on.as_ref() == Some(&t.id)));
        let old = match here {
            Some(i) => same.swap_remove(i),
            None => same.into_iter().find(|o| id(o) == id(&new))?,
        };
        new.mode_on = old.mode_on.clone();
        Some(new)
    }

    pub fn info(&self) -> Info {
        let screens = self.screens().unwrap_or_default();
        Info {
            screens: screens
                .into_iter()
                .map(|s| ScreenInfo {
                    modes: worth_showing(self.pc.display.modes(&s.id).unwrap_or_default(), s.mode.into()),
                    mode: s.mode.into(),
                    id: s.id,
                    name: s.name,
                    main: s.main,
                    hdr: s.hdr,
                })
                .collect(),
            outputs: self.pc.audio.outputs().unwrap_or_default(),
            plans: self.pc.power.plans(),
            streaming: self.pc.streaming.session_active(),
        }
    }
}

/// The modes somebody would choose for a game, best first: no tiny ones, and only the three refresh rates that matter for a lower
/// resolution. The one in use is always there.
pub fn worth_showing(all: Vec<DisplayMode>, now: Mode) -> Vec<Mode> {
    let mut all: Vec<Mode> = all.into_iter().map(Mode::from).filter(|m| *m == now || m.w >= 1024 && m.h >= 720 && m.hz >= 30).collect();
    all.sort_by_key(|m| std::cmp::Reverse((u64::from(m.w) * u64::from(m.h), m.w, m.hz)));
    all.dedup();
    let mut out: Vec<Mode> = Vec::new();
    for m in all {
        let same = out.iter().filter(|o| (o.w, o.h) == (m.w, m.h));
        // 59 beside 60, 119 beside 120: the same choice twice
        if m == now || (same.clone().all(|o| *o == now || !o.like(m)) && ((m.w, m.h) == (now.w, now.h) || same.count() < 3)) {
            out.push(m);
        }
    }
    out.truncate(40);
    out
}

// ---- preferences file (per profile)

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct PrefFile {
    games: BTreeMap<String, Pref>,
}

pub struct Prefs {
    path: PathBuf,
    inner: Mutex<PrefFile>,
}

impl Prefs {
    pub fn open(root: &Path) -> Prefs {
        let path = root.join("display-prefs.json");
        let f = persist::read_json_mended::<PrefFile>(&path).ok().and_then(|(v, _)| v).unwrap_or_default();
        Prefs { path, inner: Mutex::new(f) }
    }
    fn lock(&self) -> std::sync::MutexGuard<'_, PrefFile> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn all(&self) -> BTreeMap<String, Pref> {
        self.lock().games.clone()
    }
    pub fn get(&self, game: &str) -> Option<Pref> {
        self.lock().games.get(game).cloned()
    }
    pub fn set(&self, game: &str, pref: Option<Pref>) -> Result<(), String> {
        if game.is_empty() || game.len() > 200 {
            return Err("bad game id".into());
        }
        let pref = pref.filter(|p| !p.is_empty());
        pref.as_ref().map_or(Ok(()), Pref::check)?;
        let mut f = self.lock();
        match pref {
            Some(p) => f.games.insert(game.to_string(), p),
            None => f.games.remove(game),
        };
        persist::write_json_atomic(&self.path, &*f).map_err(|e| e.to_string())
    }
    /// Reads the file again (a failed restore has put the old one back).
    pub fn reload(&self) -> Result<(), String> {
        *self.lock() = persist::read_json::<PrefFile>(&self.path).map_err(|e| e.to_string())?.unwrap_or_default();
        Ok(())
    }
    /// For backups: replace everything.
    pub fn replace(&self, games: BTreeMap<String, Pref>) -> Result<(), String> {
        let mut f = self.lock();
        f.games = games.into_iter().filter(|(k, p)| !k.is_empty() && k.len() <= 200 && !p.is_empty() && p.check().is_ok()).take(2000).collect();
        persist::write_json_atomic(&self.path, &*f).map_err(|e| e.to_string())
    }
}

// ---- this PC

fn this_pc() -> Pc {
    // a dry run changes nothing on the PC, its screen included
    if crate::devenv::is_set("HEX_DRY_RUN") {
        static FAKE: std::sync::OnceLock<hex_platform::fakepc::FakePc> = std::sync::OnceLock::new();
        let f = FAKE.get_or_init(Default::default);
        return Pc { display: f, audio: f, power: f, streaming: f };
    }
    let p = crate::platform::get();
    Pc { display: p.display(), audio: p.audio(), power: p.power(), streaming: p.streaming() }
}

/// The controller for this PC, behind one lock so a change and its restore never run at the same time.
pub fn global(base_root: &Path) -> &'static Mutex<Controller> {
    static C: std::sync::OnceLock<Mutex<Controller>> = std::sync::OnceLock::new();
    C.get_or_init(|| Mutex::new(Controller::new(this_pc(), base_root)))
}

#[cfg(test)]
#[path = "display_tests.rs"]
mod tests;
