//! The press on a pad that calls Hex while a game is in front. Pure: frames of a [`crate::padread::PadSession`] in, "now" out.
//!
//! The game hears the same press, nothing here can keep it from that. So the default is two buttons no game wants held together, and
//! the middle button is a choice: Steam and the Game Bar may answer to it as well.

use crate::padread::{btn, PadFrame};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CallBy {
    /// View and Menu (Create and Options, Minus and Plus) held together, and nothing else.
    #[default]
    Both,
    /// A short press of PS or Home. A long one switches the pad off or belongs to the system.
    Middle,
}

const HOLD: Duration = Duration::from_millis(500);
const SHORT: Duration = Duration::from_millis(700);
/// Nobody looked for this long (the PC slept, the thread stood): how long something was held is not known any more.
const GAP: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy, PartialEq)]
enum State {
    /// Something was down already, or the call was given: all pads have to let go first. Also keeps a pad that is there twice, as itself
    /// and as an Xbox one, from calling twice.
    Wait,
    Ready,
    Down(u64, Instant),
}

#[derive(Debug)]
pub struct PadCall {
    by: CallBy,
    state: State,
    looked: Option<Instant>,
}

impl PadCall {
    pub fn new(by: CallBy) -> PadCall {
        PadCall { by, state: State::Wait, looked: None }
    }

    /// Its buttons are down: the call may come within half a second, and it has to be looked at more often.
    pub fn is_near(&self) -> bool {
        matches!(self.state, State::Down(..))
    }

    /// Every frame of every pad, at least five times a second. True once per call.
    pub fn step(&mut self, now: Instant, pads: &[PadFrame]) -> bool {
        let want = match self.by {
            CallBy::Both => btn::SELECT | btn::START,
            CallBy::Middle => btn::MIDDLE,
        };
        let slept = self.looked.replace(now).is_some_and(|t| now.saturating_duration_since(t) > GAP);
        if slept {
            self.state = State::Wait;
        }
        let touched = pads.iter().any(|p| p.buttons & want != 0);
        match self.state {
            State::Wait if !touched => self.state = State::Ready,
            State::Wait => {}
            State::Ready => {
                if let Some(p) = pads.iter().find(|p| p.buttons & want == want) {
                    self.state = if p.buttons == want { State::Down(p.id, now) } else { State::Wait };
                }
            }
            State::Down(id, since) => {
                let held = now.saturating_duration_since(since);
                let buttons = pads.iter().find(|p| p.id == id).map(|p| p.buttons);
                match (self.by, buttons) {
                    // unplugged, or switched off by the press
                    (_, None) => self.state = State::Wait,
                    (CallBy::Both, Some(b)) if b == want => {
                        if held >= HOLD {
                            self.state = State::Wait;
                            return true;
                        }
                    }
                    (CallBy::Middle, Some(b)) if b == want => {}
                    (CallBy::Middle, Some(0)) => {
                        self.state = State::Wait;
                        return held < SHORT;
                    }
                    _ => self.state = State::Wait,
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOTH: u32 = btn::SELECT | btn::START;

    struct Hand(PadCall, Instant);
    impl Hand {
        fn new(by: CallBy) -> Hand {
            let mut h = Hand(PadCall::new(by), Instant::now());
            assert_eq!(h.hold(&[(1, 0)], 100), 0);
            h
        }
        /// These buttons for that many ms; how often it called.
        fn hold(&mut self, pads: &[(u64, u32)], ms: u64) -> usize {
            let pads: Vec<PadFrame> = pads.iter().map(|(id, buttons)| PadFrame { id: *id, buttons: *buttons, ..Default::default() }).collect();
            (0..ms / 10)
                .filter(|_| {
                    self.1 += Duration::from_millis(10);
                    self.0.step(self.1, &pads)
                })
                .count()
        }
    }

    #[test]
    fn both_held_call_once() {
        let mut h = Hand::new(CallBy::Both);
        assert_eq!(h.hold(&[(1, btn::START)], 200), 0, "one after the other is fine");
        assert!(!h.0.is_near());
        assert_eq!(h.hold(&[(1, BOTH)], 450), 0);
        assert!(h.0.is_near());
        assert_eq!(h.hold(&[(1, BOTH)], 5000), 1);
        assert_eq!(h.hold(&[(1, btn::START)], 100) + h.hold(&[(1, BOTH)], 2000), 0, "both have to be let go");
        assert_eq!(h.hold(&[(1, 0)], 50) + h.hold(&[(1, BOTH)], 600), 1);
    }

    #[test]
    fn what_a_game_asks_for_is_no_call() {
        let mut h = Hand::new(CallBy::Both);
        for press in [btn::START, btn::SELECT, btn::MIDDLE, btn::L3 | btn::R3, BOTH | btn::L1] {
            assert_eq!(h.hold(&[(1, press)], 2000) + h.hold(&[(1, 0)], 50), 0, "{press:#x}");
        }
        assert_eq!(h.hold(&[(1, BOTH)], 300) + h.hold(&[(1, BOTH | btn::L1)], 50) + h.hold(&[(1, BOTH)], 2000), 0, "a third button in between");
        assert_eq!(h.hold(&[(1, 0), (2, 0)], 50) + h.hold(&[(1, btn::START), (2, btn::SELECT)], 2000), 0, "two people, one button each");
    }

    #[test]
    fn a_pad_that_is_there_twice_calls_once() {
        let mut h = Hand::new(CallBy::Both);
        assert_eq!(h.hold(&[(1, BOTH), (100, 0)], 30) + h.hold(&[(1, BOTH), (100, BOTH)], 3000) + h.hold(&[(1, 0), (100, BOTH)], 900), 1);
        let mut h = Hand::new(CallBy::Middle);
        let press = h.hold(&[(1, btn::MIDDLE), (100, btn::MIDDLE)], 200) + h.hold(&[(1, 0), (100, btn::MIDDLE)], 30);
        assert_eq!(press + h.hold(&[(1, 0), (100, 0)], 500), 1);
    }

    #[test]
    fn the_middle_button_only_when_short() {
        let mut h = Hand::new(CallBy::Middle);
        assert_eq!(h.hold(&[(1, btn::MIDDLE)], 200), 0, "it calls when it is let go");
        assert_eq!(h.hold(&[(1, 0)], 100), 1);
        assert_eq!(h.hold(&[(1, btn::MIDDLE)], 1500) + h.hold(&[(1, 0)], 100), 0, "long: the pad goes off");
        assert_eq!(h.hold(&[(1, btn::MIDDLE)], 100) + h.hold(&[], 100) + h.hold(&[(1, 0)], 100), 0, "unplugged");
        assert_eq!(h.hold(&[(1, btn::MIDDLE)], 100) + h.hold(&[(1, btn::MIDDLE | btn::BOTTOM)], 50) + h.hold(&[(1, 0)], 100), 0, "with another");
    }

    #[test]
    fn what_was_down_before_does_not_count() {
        let mut c = PadCall::new(CallBy::Both);
        let (t, p) = (Instant::now(), [PadFrame { buttons: BOTH, ..Default::default() }]);
        assert!((0..100).all(|i| !c.step(t + Duration::from_millis(i * 10), &p)), "held when Hex began to look");
        let mut h = Hand::new(CallBy::Both);
        assert_eq!(h.hold(&[(1, BOTH)], 100), 0);
        h.1 += Duration::from_secs(3600);
        assert_eq!(h.hold(&[(1, BOTH)], 1000), 0, "the PC slept meanwhile");
    }
}
