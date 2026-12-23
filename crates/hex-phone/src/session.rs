//! An open page of a paired phone.
use crate::command::Action;
use crate::crypto::SessionKeys;
use std::time::{Duration, Instant};

pub const IDLE: Duration = Duration::from_secs(600);
const ASK_LIFE: Duration = Duration::from_secs(20);
const RATE: f32 = 60.0;
const BURST: f32 = 120.0;

/// Accepts every number once. Requests of one page overtake each other on their connections, so the last 64 are remembered.
#[derive(Default)]
pub struct Window {
    top: u64,
    seen: u64,
}

impl Window {
    pub fn fresh(&self, n: u64) -> bool {
        if n == 0 {
            false
        } else if n > self.top {
            true
        } else {
            let back = self.top - n;
            back < 64 && self.seen & (1 << back) == 0
        }
    }

    pub fn take(&mut self, n: u64) -> bool {
        if !self.fresh(n) {
            return false;
        }
        if n > self.top {
            let step = n - self.top;
            self.seen = if step >= 64 { 0 } else { self.seen << step };
            self.top = n;
            self.seen |= 1;
        } else {
            self.seen |= 1 << (self.top - n);
        }
        true
    }
}

pub struct Session {
    pub device: String,
    pub keys: SessionKeys,
    pub window: Window,
    /// A first valid message came: this is the phone, not a repeated greeting.
    pub proven: bool,
    pub used: Instant,
    /// The newest `wait`; an older one still held open ends.
    pub wait: u64,
    tokens: f32,
    refill: Instant,
    ask: Option<(u32, Action, bool, Instant)>,
}

impl Session {
    pub fn new(device: &str, keys: SessionKeys, now: Instant) -> Session {
        Session { device: device.into(), keys, window: Window::default(), proven: false, used: now, wait: 0, tokens: BURST, refill: now, ask: None }
    }

    /// One command; false: too many.
    pub fn spend(&mut self, now: Instant) -> bool {
        self.tokens = (self.tokens + now.saturating_duration_since(self.refill).as_secs_f32() * RATE).min(BURST);
        self.refill = now;
        if self.tokens < 1.0 {
            return false;
        }
        self.tokens -= 1.0;
        true
    }

    /// The question before sleep or shutdown. `game`: what the user was told about a running game.
    pub fn ask(&mut self, number: u32, a: Action, game: bool, now: Instant) {
        self.ask = Some((number, a, game, now + ASK_LIFE));
    }

    /// The yes: once, for this action, in time, and while it is still as true as when it was asked.
    pub fn answer(&mut self, number: u32, a: Action, game: bool, now: Instant) -> bool {
        self.ask.take().is_some_and(|(n, act, g, until)| n == number && act == a && (g || !game) && now < until)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_count_once() {
        let mut w = Window::default();
        assert!(!w.take(0));
        assert!(w.take(1) && !w.take(1));
        assert!(w.take(5) && w.take(3) && w.take(4) && !w.take(3) && !w.take(5));
        assert!(w.take(100) && !w.take(5), "too old");
        assert!(w.take(37) && !w.take(36), "64 back at most");
        assert!(w.take(u64::MAX) && !w.take(u64::MAX) && !w.take(100));
    }

    #[test]
    fn a_yes_fits_its_question_only() {
        let t = Instant::now();
        let mut s = Session::new("d", SessionKeys::new(&[0; 32], &[0; 16]), t);
        assert!(!s.answer(1, Action::Sleep, false, t), "nothing asked");
        s.ask(1, Action::Sleep, false, t);
        assert!(!s.answer(1, Action::Shutdown, false, t));
        assert!(!s.answer(1, Action::Sleep, false, t), "a wrong yes ends the question");
        s.ask(2, Action::Sleep, false, t);
        assert!(!s.answer(2, Action::Sleep, true, t), "a game started meanwhile");
        s.ask(3, Action::Sleep, true, t);
        assert!(!s.answer(3, Action::Sleep, true, t + ASK_LIFE));
        s.ask(4, Action::Sleep, true, t);
        assert!(s.answer(4, Action::Sleep, true, t) && !s.answer(4, Action::Sleep, true, t));
    }

    #[test]
    fn a_flood_is_cut() {
        let t = Instant::now();
        let mut s = Session::new("d", SessionKeys::new(&[0; 32], &[0; 16]), t);
        assert_eq!((0..200).filter(|_| s.spend(t)).count(), 120);
        assert_eq!((0..200).filter(|_| s.spend(t + Duration::from_secs(1))).count(), 60);
    }
}
