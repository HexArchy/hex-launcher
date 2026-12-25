//! Gamepad haptics for the interface: DualSense / DualShock 4 over USB and Bluetooth (HID output reports), Xbox pads (XInput).
//! Pads that neither path reaches are handled by the page itself (Gamepad API `vibrationActuator`).
//!
//! One IPC call per event (`haptic`); everything with timing runs on one worker thread that sleeps while nothing plays
//! (no polling: it wakes on a message or when the next step of a pattern is due). Never while a game runs, a foreign
//! fullscreen app is in front or the window is hidden.
//!
//! A press is felt at once: the pads that are known are played on first, and whether others were plugged in meanwhile is looked up in
//! the silence after it, never between two steps of a pattern. Only without any known pad does the search come first.

mod bus;
pub mod patterns;
pub mod report;

use patterns::{Level, Pattern, Player};
use report::Lights;
use serde::Serialize;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

// ---- devices -------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadKind {
    DualSense,
    DualShock4,
    Xbox,
}

impl PadKind {
    fn as_str(self) -> &'static str {
        match self {
            PadKind::DualSense => "dualsense",
            PadKind::DualShock4 => "dualshock4",
            PadKind::Xbox => "xbox",
        }
    }
}

/// One pad that can rumble. A fake implements this in the tests.
pub trait Pad: Send {
    fn id(&self) -> String;
    fn kind(&self) -> PadKind;
    /// "usb", "bluetooth" or "" when it does not matter
    fn conn(&self) -> &'static str {
        ""
    }
    fn alive(&self) -> bool;
    /// strong = low-frequency motor, weak = high-frequency motor
    fn rumble(&mut self, strong: u8, weak: u8);
    fn lights(&mut self, _l: Lights) {}
    fn has_lights(&self) -> bool {
        false
    }
}

/// Finds the pads that are plugged in now. `have` holds the open ones (same id = same pad) and is updated in place.
pub trait Bus: Send {
    fn scan(&mut self, have: &mut Vec<Box<dyn Pad>>);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LightMode {
    Keep,
    Dim,
    Off,
}

impl LightMode {
    pub fn parse(s: &str) -> LightMode {
        match s {
            "dim" => LightMode::Dim,
            "off" => LightMode::Off,
            _ => LightMode::Keep,
        }
    }
    /// What a pad gets when it is switched to this mode from `from`.
    fn lights(self, from: LightMode) -> Lights {
        match self {
            LightMode::Keep if from == LightMode::Keep => Lights::Keep,
            LightMode::Keep => Lights::Release,
            LightMode::Dim => Lights::Set { rgb: [34, 34, 34], player: 0x04 },
            LightMode::Off => Lights::Set { rgb: [0, 0, 0], player: 0 },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PadInfo {
    pub kind: &'static str,
    pub conn: &'static str,
}

// ---- the engine (testable: no threads, no clock of its own) -----------------------------------------------------------------

const RESCAN: Duration = Duration::from_secs(4);
/// The look for other pads waits for this much rest after a press...
const SCAN_REST: Duration = Duration::from_millis(300);
/// ...but under steady pressing no longer than this.
const SCAN_LATEST: Duration = Duration::from_secs(2);

pub struct Engine<B: Bus> {
    bus: B,
    pads: Vec<Box<dyn Pad>>,
    player: Player,
    level: Level,
    lights: LightMode,
    last_scan: Option<Instant>,
    /// a look for pads is due then, and the latest moment it may be put off to
    scan_at: Option<Instant>,
    scan_latest: Option<Instant>,
    last_start: [Option<Instant>; 9],
    next_wake: Option<Instant>,
}

impl<B: Bus> Engine<B> {
    pub fn new(bus: B) -> Self {
        Engine {
            bus,
            pads: Vec::new(),
            player: Player::new(),
            level: Level::Soft,
            lights: LightMode::Keep,
            last_scan: None,
            scan_at: None,
            scan_latest: None,
            last_start: [None; 9],
            next_wake: None,
        }
    }

    /// The next step of the pattern, else the look for pads.
    pub fn next_wake(&self) -> Option<Instant> {
        self.next_wake.or(self.scan_at)
    }

    pub fn last_scan(&self) -> Option<Instant> {
        self.last_scan
    }

    pub fn has_pads(&self) -> bool {
        !self.pads.is_empty()
    }

    fn rescan(&mut self, now: Instant) {
        let before: HashSet<String> = self.pads.iter().map(|p| p.id()).collect();
        self.bus.scan(&mut self.pads);
        self.last_scan = Some(now);
        self.scan_at = None;
        self.scan_latest = None;
        if self.lights != LightMode::Keep {
            let l = self.lights.lights(LightMode::Keep);
            for p in self.pads.iter_mut().filter(|p| p.has_lights() && !before.contains(&p.id())) {
                p.lights(l);
            }
        }
    }

    fn scan_if_due(&mut self, now: Instant) {
        if self.last_scan.is_none_or(|t| now.duration_since(t) >= RESCAN) {
            self.rescan(now);
        }
    }

    pub fn configure(&mut self, level: Level, lights: LightMode, now: Instant) {
        self.level = level;
        if level == Level::Off {
            self.silence(now);
        }
        self.scan_if_due(now);
        if lights != self.lights {
            let l = lights.lights(self.lights);
            for p in self.pads.iter_mut().filter(|p| p.has_lights()) {
                p.lights(l);
            }
            self.lights = lights;
        }
    }

    pub fn play(&mut self, p: Pattern, now: Instant) {
        if self.level == Level::Off {
            return;
        }
        // rate limit: the same pattern again too soon is dropped; a weaker one never cuts a stronger one that still plays
        let slot = p as usize;
        if self.last_start[slot].is_some_and(|t| now.duration_since(t) < p.min_gap()) {
            return;
        }
        if self.player.playing().is_some_and(|cur| cur.priority() > p.priority()) {
            return;
        }
        if self.pads.is_empty() {
            self.scan_if_due(now);
            if self.pads.is_empty() {
                return;
            }
        } else if self.last_scan.is_none_or(|t| now.duration_since(t) >= RESCAN) {
            let latest = *self.scan_latest.get_or_insert(now + SCAN_LATEST);
            self.scan_at = Some((now + SCAN_REST).min(latest));
        }
        self.last_start[slot] = Some(now);
        let tick = self.player.start(p, self.level, now);
        self.next_wake = tick.next_wake;
        self.apply(tick.rumble, now);
    }

    /// The next step of the playing pattern is due, or in the silence the look for pads.
    pub fn poll(&mut self, now: Instant) {
        if self.player.playing().is_some() {
            let tick = self.player.poll(now);
            self.next_wake = tick.next_wake;
            self.apply(tick.rumble, now);
        } else if self.scan_at.is_some_and(|t| now >= t) {
            self.rescan(now);
        }
    }

    pub fn silence(&mut self, now: Instant) {
        let tick = self.player.stop();
        self.next_wake = None;
        self.apply(tick.rumble, now);
    }

    fn apply(&mut self, r: Option<(u8, u8)>, now: Instant) {
        let Some((strong, weak)) = r else { return };
        for p in &mut self.pads {
            p.rumble(strong, weak);
        }
        let had = !self.pads.is_empty();
        self.pads.retain(|p| p.alive());
        if had && self.pads.is_empty() {
            // the last pad went away under the pattern: nobody feels the rest of it, and the next press should find what is there now
            self.player.stop();
            self.next_wake = None;
            self.scan_at = Some(now);
        }
    }

    pub fn status(&mut self, now: Instant) -> Vec<PadInfo> {
        self.rescan(now);
        self.pads.iter().map(|p| PadInfo { kind: p.kind().as_str(), conn: p.conn() }).collect()
    }

    /// The app ends: rumble off, the pads get their own light back.
    pub fn shutdown(&mut self, now: Instant) {
        self.silence(now);
        if self.lights != LightMode::Keep {
            for p in self.pads.iter_mut().filter(|p| p.has_lights()) {
                p.lights(Lights::Release);
            }
            self.lights = LightMode::Keep;
        }
    }
}

// ---- the worker and the commands ---------------------------------------------------------------------------------------------

enum Msg {
    Play(Pattern),
    Configure(Level, LightMode),
    Silence,
    Status(Sender<Vec<PadInfo>>),
    Shutdown(Sender<()>),
}

static TX: OnceLock<Mutex<Sender<Msg>>> = OnceLock::new();
static LEVEL: AtomicU8 = AtomicU8::new(1);
static HAS_PADS: AtomicBool = AtomicBool::new(false);
/// When the worker last scanned for pads, in ms since `T0` plus one (0 = never): tells `haptic` whether HAS_PADS can be trusted
static SCAN_AT: AtomicU64 = AtomicU64::new(0);
static T0: OnceLock<Instant> = OnceLock::new();
static GAMES: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn level_code(l: Level) -> u8 {
    match l {
        Level::Off => 0,
        Level::Soft => 1,
        Level::Normal => 2,
        Level::Strong => 3,
    }
}

fn worker(rx: mpsc::Receiver<Msg>) {
    let mut eng = Engine::new(bus::PlatformBus);
    loop {
        let msg = match eng.next_wake() {
            Some(t) => match rx.recv_timeout(t.saturating_duration_since(Instant::now())) {
                Ok(m) => Some(m),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            },
            None => match rx.recv() {
                Ok(m) => Some(m),
                Err(_) => return,
            },
        };
        let now = Instant::now();
        match msg {
            None => eng.poll(now),
            Some(Msg::Play(p)) => eng.play(p, now),
            Some(Msg::Configure(l, m)) => eng.configure(l, m, now),
            Some(Msg::Silence) => eng.silence(now),
            Some(Msg::Status(reply)) => {
                let _ = reply.send(eng.status(now));
            }
            Some(Msg::Shutdown(done)) => {
                eng.shutdown(now);
                let _ = done.send(());
                return;
            }
        }
        HAS_PADS.store(eng.has_pads(), Ordering::Relaxed);
        if let Some(t) = eng.last_scan() {
            SCAN_AT.store(t.saturating_duration_since(*T0.get_or_init(Instant::now)).as_millis() as u64 + 1, Ordering::Relaxed);
        }
    }
}

fn send(m: Msg) -> bool {
    let tx = TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        let _ = std::thread::Builder::new().name("haptics".into()).spawn(move || worker(rx));
        Mutex::new(tx)
    });
    T0.get_or_init(Instant::now);
    tx.lock().map(|t| t.send(m).is_ok()).unwrap_or(false)
}

/// Settings changed (and once at start). The worker only starts when there is something to do.
pub fn configure(s: &hex_core::Settings) {
    let level = Level::parse(&s.vibration);
    let lights = LightMode::parse(&s.light_bar);
    LEVEL.store(level_code(level), Ordering::Relaxed);
    if TX.get().is_none() && level == Level::Off && lights == LightMode::Keep {
        return; // nothing to do, no thread
    }
    send(Msg::Configure(level, lights));
}

/// No interface vibration while any game started through Hex runs.
pub fn on_game_state(id: &str, state: hex_core::GameRunState) {
    use hex_core::GameRunState::*;
    let Ok(mut g) = GAMES.lock() else { return };
    match state {
        Launching | Running => {
            if !g.iter().any(|x| x == id) {
                g.push(id.to_string());
            }
            drop(g);
            if TX.get().is_some() {
                send(Msg::Silence);
            }
        }
        Stopped => g.retain(|x| x != id),
    }
}

fn game_running() -> bool {
    GAMES.lock().map(|g| !g.is_empty()).unwrap_or(false)
}

pub fn shutdown() {
    if TX.get().is_none() {
        return;
    }
    let (tx, rx) = mpsc::channel();
    if send(Msg::Shutdown(tx)) {
        let _ = rx.recv_timeout(Duration::from_millis(800));
    }
}

/// True when the app should stay quiet now: level off, a game of ours runs, or another app is fullscreen in front.
fn muted() -> bool {
    LEVEL.load(Ordering::Relaxed) == 0 || game_running() || crate::vibepollo::foreign_fullscreen()
}

#[tauri::command]
pub fn haptic(window: tauri::WebviewWindow, name: String) -> bool {
    let Some(p) = Pattern::parse(&name) else { return false };
    if muted() || !window.is_visible().unwrap_or(false) || window.is_minimized().unwrap_or(true) {
        return true; // quiet on purpose: the page must not fall back to its own vibration
    }
    send(Msg::Play(p));
    HAS_PADS.load(Ordering::Relaxed)
}

/// Which pads Hex can drive itself (shown in Settings > Геймпад).
#[tauri::command]
pub async fn haptic_status() -> Vec<PadInfo> {
    tauri::async_runtime::spawn_blocking(|| {
        let (tx, rx) = mpsc::channel();
        if send(Msg::Status(tx)) {
            rx.recv_timeout(Duration::from_millis(2500)).unwrap_or_default()
        } else {
            Vec::new()
        }
    })
    .await
    .unwrap_or_default()
}

#[cfg(test)]
mod tests;
