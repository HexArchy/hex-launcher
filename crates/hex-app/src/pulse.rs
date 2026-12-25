//! When the loops of Hex wake up. While somebody looks at Hex each keeps its own pace; while nobody does (`background.rs`) they rest longer
//! and wake together, on the same half minutes, so that a laptop in the tray is woken twice a minute and not once per loop.
//! Every loop is listed in docs/performance.md, "At rest"; tests/js/atrest.test.mjs asks for a new one.

use std::cell::Cell;
use std::sync::{Condvar, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

/// The moments at which hidden loops wake.
const GRID: Duration = Duration::from_secs(30);

/// Counts the rings.
static BELL: (Mutex<u64>, Condvar) = (Mutex::new(0), Condvar::new());

thread_local! {
    /// How many of them this loop has heard: one that came during its work ends the next rest at once.
    static HEARD: Cell<Option<u64>> = const { Cell::new(None) };
}

/// Something changed that a resting loop should not sleep through: Hex is looked at again, a game came or went, a switch was turned.
pub fn ring() {
    *BELL.0.lock().unwrap_or_else(PoisonError::into_inner) += 1;
    BELL.1.notify_all();
}

/// Rests until the end of `d` or the next [`ring`]; true = rung.
pub fn rest(d: Duration) -> bool {
    rest_for(|| d).0
}

/// Rests until `over` when a ring says so, `d` at most.
pub fn rest_until(d: Duration, over: impl Fn() -> bool) {
    let end = Instant::now() + d;
    while !over() && Instant::now() < end {
        rest(end.saturating_duration_since(Instant::now()));
    }
}

/// Rests `seen` while Hex is looked at, about `away` while it is not. Says whether it was rung and how long it meant to rest.
pub fn nap(seen: Duration, away: Duration) -> (bool, Duration) {
    rest_for(|| if crate::background::is_background() { aligned(away) } else { seen })
}

fn rest_for(d: impl FnOnce() -> Duration) -> (bool, Duration) {
    let g = BELL.0.lock().unwrap_or_else(PoisonError::into_inner);
    // asked under the lock: whoever changes the answer rings after it
    let (d, from) = (d(), HEARD.get().unwrap_or(*g));
    let (g, _) = BELL.1.wait_timeout_while(g, d, |n| *n == from).unwrap_or_else(PoisonError::into_inner);
    HEARD.set(Some(*g));
    (*g != from, d)
}

/// `d`, moved to the next common moment. Short waits stay as they are.
pub fn aligned(d: Duration) -> Duration {
    static START: OnceLock<Instant> = OnceLock::new();
    align(START.get_or_init(Instant::now).elapsed(), d)
}

fn align(now: Duration, d: Duration) -> Duration {
    if d < GRID {
        return d;
    }
    // a timer that comes a moment early or late still means the same mark
    let marks = ((now + d).as_secs_f64() / GRID.as_secs_f64()).round();
    Duration::from_secs_f64(marks * GRID.as_secs_f64()).saturating_sub(now)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_loops_meet_on_the_same_half_minutes() {
        let s = Duration::from_secs_f64;
        for (now, d, end) in [(0.0, 30.0, 30.0), (30.02, 30.0, 60.0), (29.99, 30.0, 60.0), (41.0, 60.0, 90.0), (47.0, 60.0, 120.0), (7.0, 300.0, 300.0)] {
            assert!((s(now) + align(s(now), s(d))).abs_diff(s(end)) < Duration::from_millis(1), "{now} + {d}");
        }
        for now in 0..600 {
            let r = align(s(f64::from(now) / 7.0), GRID);
            assert!(r >= GRID / 2 && r <= GRID * 3 / 2, "{r:?}");
        }
        assert_eq!(align(s(7.0), s(5.0)), s(5.0), "a short wait has its reason");
    }

    #[test]
    fn a_ring_ends_every_rest() {
        let from = Instant::now();
        let t: Vec<_> = (0..2).map(|_| std::thread::spawn(|| rest(Duration::from_secs(60)))).collect();
        std::thread::sleep(Duration::from_millis(50));
        while !t.iter().all(|t| t.is_finished()) && from.elapsed() < Duration::from_secs(20) {
            ring();
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(t.into_iter().all(|t| t.join().unwrap()));
        assert!(from.elapsed() < Duration::from_secs(20));
    }

    #[test]
    fn what_waits_for_the_first_look_starts_with_it_or_after_its_time() {
        use std::sync::atomic::{AtomicBool, Ordering};
        static SEEN: AtomicBool = AtomicBool::new(false);
        let from = Instant::now();
        rest_until(Duration::from_millis(300), || false);
        assert!(from.elapsed() >= Duration::from_millis(300), "the rings of other tests do not end it");
        let t = std::thread::spawn(|| rest_until(Duration::from_secs(60), || SEEN.load(Ordering::SeqCst)));
        ring();
        std::thread::sleep(Duration::from_millis(100));
        assert!(!t.is_finished(), "a ring for something else");
        SEEN.store(true, Ordering::SeqCst);
        ring();
        t.join().unwrap();
        assert!(from.elapsed() < Duration::from_secs(20));
    }

    #[test]
    fn a_ring_during_the_work_is_not_lost() {
        rest(Duration::ZERO);
        ring();
        let from = Instant::now();
        assert!(rest(Duration::from_secs(60)));
        assert!(from.elapsed() < Duration::from_secs(20));
    }
}
