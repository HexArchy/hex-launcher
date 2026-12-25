//! The screen stays on while somebody browses with a pad. No system counts a pad as activity, so the page says that one is used, and the
//! minutes until the screen goes off start again, as after a key. Nothing is held: put the pad down, and the system does what it is set to.

use hex_platform::awake::KeepAwake;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The page tells it every 30 s at most; a call that comes sooner is dropped.
const APART: Duration = Duration::from_secs(20);

struct Pace(Option<Instant>);

impl Pace {
    fn touched(&mut self, awake: &dyn KeepAwake, now: Instant) {
        if self.0.is_none_or(|t| now.saturating_duration_since(t) >= APART) {
            self.0 = Some(now);
            awake.touched();
        }
    }
}

static PACE: Mutex<Pace> = Mutex::new(Pace(None));

#[tauri::command(async)]
pub fn pad_touched() {
    if crate::devenv::is_set("HEX_DRY_RUN") {
        return;
    }
    PACE.lock().unwrap_or_else(std::sync::PoisonError::into_inner).touched(crate::platform::get().awake(), Instant::now());
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_platform::awake::FakeAwake;

    #[test]
    fn two_calls_in_twenty_seconds_are_one() {
        let (mut p, a, t) = (Pace(None), FakeAwake::default(), Instant::now());
        p.touched(&a, t);
        p.touched(&a, t + Duration::from_secs(19));
        assert_eq!(a.touches(), 1);
        p.touched(&a, t + Duration::from_secs(20));
        assert_eq!((a.touches(), a.held()), (2, 0));
    }
}
