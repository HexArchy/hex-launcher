//! After the computer slept, and when a memory card or a drive comes or goes.
//!
//! The long waits of the background loops (`thread::sleep` for hours) stand still while the computer sleeps. On a handheld, which is
//! put to sleep rather than switched off, "every six hours" would then never come: [`rest`] counts by the clock on the wall instead.
//! The supervisor of `background.rs` looks at both ([`tick`]); no timer of its own.

use std::sync::{Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};
use tauri::{AppHandle, Emitter, Manager};

/// The page: ask again for what is on the screen, the network is back.
const WOKE: &str = "system-woke";
/// The page: read the libraries again.
const DRIVES: &str = "drives-changed";
/// The page: `true` = the battery is being used.
const POWER: &str = "power-source";

/// A nap that took this much longer by the clock than it was meant to was a sleep (or somebody set the clock, which asks for the same).
const SLEPT: Duration = Duration::from_secs(30);
/// Wi-Fi needs a few seconds after waking up; after this long the loops try anyway.
const NETWORK_WAIT: Duration = Duration::from_secs(60);
/// Ticks for which the drives must stay as they are before the libraries are read: the store writes its own list first.
const SETTLED: u8 = 3;
/// The power source is asked at every n-th tick (30 s): on macOS that is a small program.
const POWER_TICKS: u8 = 15;
/// Between two looks at the names of the installed packages. While Hex is hidden its naps are longer than that.
const PACKAGES: Duration = Duration::from_secs(10);

/// Counts the wake-ups.
static BELL: (Mutex<u64>, Condvar) = (Mutex::new(0), Condvar::new());

fn wakes() -> std::sync::MutexGuard<'static, u64> {
    BELL.0.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Waits `d`. After a sleep of the computer the wait is over as soon as `at_least` has passed by the clock.
pub fn rest(d: Duration, at_least: Duration) {
    // while nobody looks, all of them wake together
    let d = if crate::background::is_background() { crate::pulse::aligned(d) } else { d };
    // what was just done without a network is due again as soon as there is one
    let at_least = if crate::online::cut_off() { Duration::ZERO } else { at_least };
    let (from, wall) = (Instant::now(), SystemTime::now());
    let mut g = wakes();
    let mut seen = *g;
    while let Some(left) = d.checked_sub(from.elapsed()).filter(|l| !l.is_zero()) {
        g = BELL.1.wait_timeout(g, left).unwrap_or_else(PoisonError::into_inner).0;
        if *g != seen {
            seen = *g;
            if wall.elapsed().is_ok_and(|e| e >= at_least) {
                return;
            }
        }
    }
}

fn ring() {
    *wakes() += 1;
    BELL.1.notify_all();
}

/// The network is there again: the loops check whether they are due.
pub fn network_back() {
    ring();
    crate::updater::look_again();
}

/// Something that counts as changed once it has stayed the same for [`SETTLED`] looks.
#[derive(Default)]
struct Settled {
    /// 0: not known yet.
    key: u64,
    /// A new state and for how many looks it has lasted.
    fresh: Option<(u64, u8)>,
}

impl Settled {
    fn changed(&mut self, key: u64) -> bool {
        if key == 0 || key == self.key {
            self.fresh = None;
            return false;
        }
        let n = self.fresh.filter(|f| f.0 == key).map_or(1, |f| f.1 + 1);
        self.fresh = Some((key, n));
        if n < SETTLED {
            return false;
        }
        *self = Settled { key, fresh: None };
        true
    }
}

/// What the supervisor remembers between two looks.
pub struct Watch {
    wall: SystemTime,
    drives: Settled,
    packages: Settled,
    packages_in: Duration,
    power_in: u8,
    battery: Option<bool>,
}

/// What decides whether the packages are looked at.
#[derive(Debug, Clone, Copy, Default)]
struct Sees {
    quiet: bool,
    /// An install that was asked for in Hex has not come yet.
    awaited: bool,
    /// A game runs, or nobody wants Xbox games.
    off: bool,
}

impl Watch {
    pub fn new(now: SystemTime, drives: u64) -> Self {
        Self { wall: now, drives: Settled { key: drives, fresh: None }, packages: Settled::default(), packages_in: Duration::ZERO, power_in: 0, battery: None }
    }

    /// Did the computer sleep since the last look?
    fn slept(&mut self, now: SystemTime, meant: Duration) -> bool {
        let gap = now.duration_since(self.wall).unwrap_or_default();
        self.wall = now;
        gap >= meant + SLEPT
    }

    /// Are the drives others than before, and have they stayed so? A card that is back within that time changed nothing.
    fn drives_changed(&mut self, key: u64) -> bool {
        self.drives.changed(key)
    }

    /// Have Microsoft Store packages come or gone? A change made while nobody looked is seen at the first look after that.
    fn packages_changed(&mut self, meant: Duration, sees: impl FnOnce() -> Sees, key: impl FnOnce() -> u64) -> bool {
        self.packages_in = self.packages_in.saturating_sub(meant);
        if !self.packages_in.is_zero() {
            return false;
        }
        self.packages_in = PACKAGES;
        if self.packages.key == 0 {
            // the libraries are read at the start
            self.packages.key = key();
            return false;
        }
        let s = sees();
        !s.off && (!s.quiet || s.awaited) && self.packages.changed(key())
    }
}

/// One look, after a nap that was `meant` to be that long. `quiet`: nobody looks at Hex (hidden, minimised, a game in front); then a changed drive waits.
pub fn tick(app: &AppHandle, w: &mut Watch, quiet: bool, meant: Duration) {
    if w.slept(SystemTime::now(), meant) {
        crate::diag::step("the computer slept (or the clock was set)");
        // a card can be exchanged and the charger pulled meanwhile
        w.power_in = 0;
        crate::awake::woke(app);
        crate::sysmod::display_look();
        let app = app.clone();
        let _ = std::thread::Builder::new().name("after-sleep".into()).spawn(move || after_sleep(&app));
    }
    crate::xboxinstall::keep_products(app);
    let sees = || Sees { quiet, awaited: crate::xboxinstall::is_awaited(), off: crate::xboxinstall::is_off(app) };
    if w.packages_changed(meant, sees, hex_platform::packages::key) {
        crate::xboxinstall::look(app);
    }
    if quiet {
        return;
    }
    if w.drives_changed(crate::platform::get().system().drives_key()) {
        crate::diag::step("a drive came or went: reading the libraries again");
        let _ = app.emit(DRIVES, ());
    }
    if w.power_in == 0 {
        w.power_in = POWER_TICKS;
        let now = crate::platform::get().status().on_battery();
        if w.battery.replace(now) != Some(now) {
            let _ = app.emit(POWER, now);
        }
        look_for_shares(app);
        crate::online::look();
    }
    w.power_in -= 1;
}

fn after_sleep(app: &AppHandle) {
    let (from, back) = (Instant::now(), crate::online::times_back());
    while from.elapsed() < NETWORK_WAIT {
        // `None`: this system cannot tell
        if crate::platform::get().status().network().is_none_or(|n| n.internet) {
            break;
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    // connected is not yet reachable: names are looked up a moment later
    std::thread::sleep(Duration::from_secs(2));
    // the network went away with the sleep and is back: everybody has been told by `online.rs`
    if crate::online::times_back() != back {
        return;
    }
    ring();
    crate::updater::look_again();
    let _ = app.emit(WOKE, ());
}

/// A network share that answers again is no new drive to the system. Only while games wait for one; off this thread, because a dead
/// server takes its time.
fn look_for_shares(app: &AppHandle) {
    let Some(roots) = app.try_state::<crate::state::AppState>().and_then(|s| s.store.try_lock().ok().map(|st| st.away_roots())) else { return };
    if roots.is_empty() {
        return;
    }
    let app = app.clone();
    let _ = std::thread::Builder::new().name("away-drives".into()).spawn(move || {
        if roots.iter().any(|r| !hex_platform::drives::is_away(r)) {
            crate::diag::step("a missing drive answers again: reading the libraries again");
            let _ = app.emit(DRIVES, ());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_nap_was_a_sleep() {
        let t = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        let mut w = Watch::new(t, 1);
        let nap = Duration::from_secs(2);
        assert!(!w.slept(t + Duration::from_secs(2), nap));
        assert!(!w.slept(t + Duration::from_secs(12), nap), "a busy computer");
        assert!(!w.slept(t + Duration::from_secs(56), Duration::from_secs(30)), "a long nap in the tray");
        assert!(w.slept(t + Duration::from_secs(8 * 3600), nap));
        assert!(!w.slept(t + Duration::from_secs(8 * 3600 + 2), nap), "once");
        assert!(!w.slept(t, nap), "the clock was set back");
        assert!(!w.slept(t + Duration::from_secs(2), nap));
    }

    #[test]
    fn a_card_counts_once_it_stays() {
        let mut w = Watch::new(SystemTime::now(), 7);
        let mut see = |keys: &[u64]| keys.iter().map(|k| w.drives_changed(*k)).collect::<Vec<_>>();
        assert_eq!(see(&[7, 7]), [false, false]);
        assert_eq!(see(&[9, 9, 9, 9]), [false, false, true, false], "put in");
        assert_eq!(see(&[7, 9, 9]), [false; 3], "a loose contact");
        assert_eq!(see(&[7, 8, 7, 7, 7]), [false, false, false, false, true], "another one, then out");
        assert_eq!(see(&[0, 0, 0, 0]), [false; 4], "cannot tell");
    }

    #[test]
    fn new_packages_count_once_and_only_when_somebody_looks_or_waits() {
        const NAP: Duration = Duration::from_secs(2);
        const AWAY: Duration = Duration::from_secs(30);
        let (here, tray) = (Sees::default(), Sees { quiet: true, ..Default::default() });
        let (waits, game) = (Sees { awaited: true, ..tray }, Sees { off: true, awaited: true, quiet: false });
        let mut w = Watch::new(SystemTime::now(), 7);
        let mut see = |nap: Duration, s: Sees, keys: &[u64]| -> Vec<bool> {
            let each = if nap == NAP { 5 } else { 1 };
            keys.iter().map(|k| (0..each).filter(|_| w.packages_changed(nap, || s, || *k)).count() == 1).collect()
        };
        assert_eq!(see(NAP, here, &[4, 4]), [false; 2], "what is there at the start");
        assert_eq!(see(NAP, here, &[5, 5, 5, 5]), [false, false, true, false]);
        assert_eq!(see(NAP, here, &[6, 7, 8, 9, 6]), [false; 5], "still being installed");
        assert_eq!(see(NAP, game, &[6; 5]), [false; 5]);
        assert_eq!(see(AWAY, tray, &[6; 5]), [false; 5]);
        assert_eq!(see(NAP, here, &[6, 6]), [false, true], "seen on return");
        assert_eq!(see(AWAY, waits, &[7, 7, 7, 7]), [false, false, true, false]);
        assert_eq!(see(NAP, here, &[0, 0, 0]), [false; 3], "cannot tell");
    }

    #[test]
    fn a_wait_ends_early_only_after_a_sleep_that_was_long_enough() {
        let from = Instant::now();
        rest(Duration::from_millis(60), Duration::ZERO);
        assert!(from.elapsed() >= Duration::from_millis(60));
        // it rings for as long as somebody listens, however late a busy PC lets them
        let over = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let done = over.clone();
        let bell = std::thread::spawn(move || {
            while !done.load(std::sync::atomic::Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(25));
                ring();
            }
        });
        let from = Instant::now();
        rest(Duration::from_secs(30), Duration::from_millis(100));
        assert!((Duration::from_millis(100)..Duration::from_secs(10)).contains(&from.elapsed()));
        let from = Instant::now();
        rest(Duration::from_millis(200), Duration::from_secs(3600));
        assert!(from.elapsed() >= Duration::from_millis(200), "not due yet");
        over.store(true, std::sync::atomic::Ordering::SeqCst);
        bell.join().unwrap();
    }
}
