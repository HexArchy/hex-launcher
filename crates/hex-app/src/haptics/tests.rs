//! Engine tests with fake pads: no hardware, no HID.

use super::patterns::{Level, Pattern};
use super::report::Lights;
use super::*;
use std::sync::{Arc, Mutex};

#[derive(Default, Debug)]
struct Log {
    rumble: Vec<(u8, u8)>,
    lights: Vec<Lights>,
}

struct Fake {
    id: String,
    kind: PadKind,
    log: Arc<Mutex<Log>>,
    alive: bool,
    lights: bool,
}

impl Pad for Fake {
    fn id(&self) -> String {
        self.id.clone()
    }
    fn kind(&self) -> PadKind {
        self.kind
    }
    fn alive(&self) -> bool {
        self.alive
    }
    fn rumble(&mut self, strong: u8, weak: u8) {
        self.log.lock().unwrap().rumble.push((strong, weak));
    }
    fn lights(&mut self, l: Lights) {
        self.log.lock().unwrap().lights.push(l);
    }
    fn has_lights(&self) -> bool {
        self.lights
    }
}

struct FakeBus {
    pads: Arc<Mutex<Vec<(String, PadKind, bool, Arc<Mutex<Log>>)>>>,
    scans: Arc<Mutex<u32>>,
}

impl Bus for FakeBus {
    fn scan(&mut self, have: &mut Vec<Box<dyn Pad>>) {
        *self.scans.lock().unwrap() += 1;
        let now = self.pads.lock().unwrap();
        have.retain(|p| now.iter().any(|(id, ..)| *id == p.id()));
        for (id, kind, lights, log) in now.iter() {
            if !have.iter().any(|p| p.id() == *id) {
                have.push(Box::new(Fake { id: id.clone(), kind: *kind, log: log.clone(), alive: true, lights: *lights }));
            }
        }
    }
}

type Pads = Arc<Mutex<Vec<(String, PadKind, bool, Arc<Mutex<Log>>)>>>;

fn rig(kinds: &[(PadKind, bool)]) -> (Engine<FakeBus>, Vec<Arc<Mutex<Log>>>, Pads, Arc<Mutex<u32>>) {
    let logs: Vec<_> = kinds.iter().map(|_| Arc::new(Mutex::new(Log::default()))).collect();
    let pads: Pads = Arc::new(Mutex::new(kinds.iter().zip(&logs).enumerate().map(|(i, ((k, l), log))| (format!("pad{i}"), *k, *l, log.clone())).collect()));
    let scans = Arc::new(Mutex::new(0));
    let mut e = Engine::new(FakeBus { pads: pads.clone(), scans: scans.clone() });
    e.configure(Level::Normal, LightMode::Keep, Instant::now());
    (e, logs, pads, scans)
}

fn ms(t: Instant, n: u64) -> Instant {
    t + Duration::from_millis(n)
}

#[test]
fn plays_on_every_pad_and_ends_silent() {
    let (mut e, logs, _, _) = rig(&[(PadKind::DualSense, true), (PadKind::Xbox, false)]);
    let t = Instant::now();
    e.play(Pattern::Select, t);
    assert_eq!(logs[0].lock().unwrap().rumble, vec![(70, 210)]);
    assert_eq!(logs[1].lock().unwrap().rumble, vec![(70, 210)]);
    assert_eq!(e.next_wake(), Some(ms(t, 20)));
    e.poll(ms(t, 21));
    assert_eq!(logs[0].lock().unwrap().rumble.last(), Some(&(0, 0)));
    assert_eq!(e.next_wake(), None);
}

#[test]
fn holding_a_direction_is_rate_limited() {
    let (mut e, logs, _, _) = rig(&[(PadKind::DualSense, true)]);
    let t = Instant::now();
    for k in 0..6u64 {
        let at = ms(t, k * 95);
        e.poll(at);
        e.play(Pattern::Focus, at);
    }
    // 6 presses over ~475 ms: only the first, and the ones 150 ms apart or more
    let starts = logs[0].lock().unwrap().rumble.iter().filter(|r| **r != (0, 0)).count();
    assert!(starts <= 3 && starts >= 2, "got {starts}");
}

#[test]
fn a_weak_pattern_never_cuts_a_strong_one() {
    let (mut e, logs, _, _) = rig(&[(PadKind::DualSense, true)]);
    let t = Instant::now();
    e.play(Pattern::Launch, t);
    let n = logs[0].lock().unwrap().rumble.len();
    e.play(Pattern::Focus, ms(t, 10));
    assert_eq!(logs[0].lock().unwrap().rumble.len(), n);
    // an equal or stronger one replaces it
    e.play(Pattern::Error, ms(t, 20));
    assert_eq!(logs[0].lock().unwrap().rumble.last(), Some(&(150, 90)));
}

#[test]
fn off_means_silence_and_no_scan_of_pads() {
    let (mut e, logs, _, _) = rig(&[(PadKind::DualSense, true)]);
    e.play(Pattern::Launch, Instant::now());
    e.configure(Level::Off, LightMode::Keep, Instant::now());
    assert_eq!(logs[0].lock().unwrap().rumble.last(), Some(&(0, 0)));
    let n = logs[0].lock().unwrap().rumble.len();
    e.play(Pattern::Select, Instant::now());
    assert_eq!(logs[0].lock().unwrap().rumble.len(), n);
}

#[test]
fn level_scales_amplitude() {
    let (mut e, logs, _, _) = rig(&[(PadKind::Xbox, false)]);
    e.configure(Level::Soft, LightMode::Keep, Instant::now());
    e.play(Pattern::Select, Instant::now());
    assert_eq!(logs[0].lock().unwrap().rumble[0], (42, 126));
}

#[test]
fn no_pads_no_work_and_a_rescan_finds_a_new_one() {
    let (mut e, _, pads, scans) = rig(&[]);
    let t = Instant::now();
    e.play(Pattern::Select, t);
    assert!(!e.has_pads());
    let log = Arc::new(Mutex::new(Log::default()));
    pads.lock().unwrap().push(("late".into(), PadKind::Xbox, false, log.clone()));
    e.play(Pattern::Back, ms(t, 1000)); // inside the rescan gap: still nothing
    assert!(log.lock().unwrap().rumble.is_empty());
    e.play(Pattern::Back, ms(t, 5000));
    assert_eq!(log.lock().unwrap().rumble[0], (0, 140));
    assert!(*scans.lock().unwrap() >= 2);
}

#[test]
fn light_bar_modes_apply_release_and_reach_new_pads() {
    let (mut e, logs, pads, _) = rig(&[(PadKind::DualSense, true), (PadKind::Xbox, false)]);
    let t = Instant::now();
    e.configure(Level::Normal, LightMode::Dim, t);
    assert!(matches!(logs[0].lock().unwrap().lights[0], Lights::Set { player: 0x04, .. }));
    assert!(logs[1].lock().unwrap().lights.is_empty(), "an Xbox pad has no light bar");
    e.configure(Level::Normal, LightMode::Off, t);
    assert_eq!(logs[0].lock().unwrap().lights[1], Lights::Set { rgb: [0, 0, 0], player: 0 });
    // a pad plugged in later gets the mode too
    let log = Arc::new(Mutex::new(Log::default()));
    pads.lock().unwrap().push(("ds2".into(), PadKind::DualShock4, true, log.clone()));
    e.status(ms(t, 100));
    assert_eq!(log.lock().unwrap().lights, vec![Lights::Set { rgb: [0, 0, 0], player: 0 }]);
    // back to "keep" gives the light back
    e.configure(Level::Normal, LightMode::Keep, t);
    assert_eq!(logs[0].lock().unwrap().lights.last(), Some(&Lights::Release));
}

#[test]
fn shutdown_releases_lights_and_stops_motors() {
    let (mut e, logs, _, _) = rig(&[(PadKind::DualSense, true)]);
    e.configure(Level::Normal, LightMode::Dim, Instant::now());
    e.play(Pattern::Launch, Instant::now());
    e.shutdown();
    let l = logs[0].lock().unwrap();
    assert_eq!(l.rumble.last(), Some(&(0, 0)));
    assert_eq!(l.lights.last(), Some(&Lights::Release));
}

#[test]
fn status_lists_what_is_plugged_in() {
    let (mut e, _, _, _) = rig(&[(PadKind::DualSense, true), (PadKind::Xbox, false)]);
    let s = e.status(Instant::now());
    assert_eq!(s.iter().map(|p| p.kind).collect::<Vec<_>>(), vec!["dualsense", "xbox"]);
}
