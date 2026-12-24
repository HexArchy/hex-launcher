//! From buttons and sticks to what a hand on a mouse would do. Pure: the time and the pads come in, a list of actions comes out.

use hex_platform::padread::{btn, PadFamily, PadFrame};
use hex_platform::pointer::Button;
use std::collections::HashSet;
use std::time::{Duration, Instant};

/// Which face button means "yes".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confirm {
    /// The right one on a Nintendo pad, the bottom one on every other.
    Auto,
    Bottom,
    Right,
}

impl Confirm {
    pub fn parse(s: &str) -> Confirm {
        match s {
            "bottom" => Confirm::Bottom,
            "right" => Confirm::Right,
            _ => Confirm::Auto,
        }
    }
    pub fn on_the_right(self, f: PadFamily) -> bool {
        self == Confirm::Right || (self == Confirm::Auto && f == PadFamily::Nintendo)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Act {
    /// Share of the screen's height.
    Move(f32, f32),
    Down(Button),
    Up(Button),
    Scroll(i32, i32),
    Escape,
    Keyboard,
    /// Back to Hex.
    Home,
}

const LEFT: u8 = 1;
const RIGHT: u8 = 2;
const BACK: u8 = 4;
const TYPE: u8 = 8;
const HOME: u8 = 16;

/// A new window: a press meant for the last one must not land in it.
const SETTLE: Duration = Duration::from_millis(350);
/// Screen heights per second with the stick all the way.
const SPEED: f32 = 1.25;
const NOTCHES: f32 = 14.0;

/// How the setting changes [`SPEED`]; the wheel stays as it is.
pub fn speed(s: &str) -> f32 {
    match s {
        "slow" => 0.6,
        "fast" => 1.7,
        _ => 1.0,
    }
}

/// Nothing up to `dead`, then rising from zero, so the smallest push past it is a small move. Round: a stick held straight stays straight.
pub fn past_dead_zone((x, y): (f32, f32), dead: f32) -> (f32, f32) {
    let len = x.hypot(y);
    if !len.is_finite() || len <= dead {
        return (0.0, 0.0);
    }
    let k = ((len.min(1.0) - dead) / (1.0 - dead)) / len;
    (x * k, y * k)
}

/// Slow near the middle for small buttons, fast at the edge to cross a television.
fn curve((x, y): (f32, f32)) -> (f32, f32) {
    let len = x.hypot(y);
    (x * len, y * len)
}

#[derive(Default)]
pub struct Hands {
    window: Option<u64>,
    since: Option<Instant>,
    /// Every button was up since this window is in front.
    ready: bool,
    was: u8,
    held: u8,
    wheel: (f32, f32),
    /// Sticks that have been at rest: one that never is has drifted, or lies on something.
    rested: HashSet<(u64, bool)>,
}

impl Hands {
    pub fn holds(&self) -> bool {
        self.held != 0
    }

    fn stick(&mut self, pads: &[PadFrame], left: bool, dead: f32) -> (f32, f32) {
        let mut best = (0.0f32, 0.0f32);
        for p in pads {
            let v = past_dead_zone(if left { p.left } else { p.right }, dead);
            if v == (0.0, 0.0) {
                self.rested.insert((p.id, left));
            } else if self.rested.contains(&(p.id, left)) && v.0.hypot(v.1) > best.0.hypot(best.1) {
                best = v;
            }
        }
        best
    }

    /// `window`: the store's window in front, `None` when the pad may do nothing. `dt` in seconds, `speed` from [`speed`].
    pub fn step(&mut self, now: Instant, dt: f32, window: Option<u64>, pads: &[PadFrame], confirm: Confirm, dead: f32, speed: f32) -> Vec<Act> {
        let mut out = Vec::new();
        self.rested.retain(|(id, _)| pads.iter().any(|p| p.id == *id));
        let (look, roll) = (self.stick(pads, false, dead), self.stick(pads, true, dead));
        let mut on = 0u8;
        for p in pads {
            let (yes, no) = if confirm.on_the_right(p.family) { (btn::RIGHT, btn::BOTTOM) } else { (btn::BOTTOM, btn::RIGHT) };
            for (mask, what) in [(yes | btn::R2, LEFT), (btn::L2, RIGHT), (no, BACK), (btn::LEFT, TYPE), (btn::START, HOME)] {
                if p.buttons & mask != 0 {
                    on |= what;
                }
            }
        }
        if window != self.window || window.is_none() {
            self.let_go(&mut out);
            (self.window, self.since, self.ready, self.wheel) = (window, Some(now), false, (0.0, 0.0));
        }
        let was = std::mem::replace(&mut self.was, on);
        if window.is_none() {
            return out;
        }
        if look != (0.0, 0.0) {
            let (x, y) = curve(look);
            out.push(Act::Move(x * SPEED * speed * dt, y * SPEED * speed * dt));
        }
        if !self.ready {
            self.ready = on == 0 && self.since.is_some_and(|t| now.duration_since(t) >= SETTLE);
            return out;
        }
        let (x, y) = curve(roll);
        self.wheel = (self.wheel.0 + x * NOTCHES * dt, self.wheel.1 + y * NOTCHES * dt);
        if roll == (0.0, 0.0) {
            self.wheel = (0.0, 0.0);
        }
        let notch = (self.wheel.0.trunc(), self.wheel.1.trunc());
        if notch != (0.0, 0.0) {
            self.wheel = (self.wheel.0 - notch.0, self.wheel.1 - notch.1);
            out.push(Act::Scroll(notch.0 as i32, notch.1 as i32));
        }
        let (new, gone) = (on & !was, was & !on);
        for (bit, b) in [(LEFT, Button::Left), (RIGHT, Button::Right)] {
            if gone & self.held & bit != 0 {
                self.held &= !bit;
                out.push(Act::Up(b));
            }
            if new & bit != 0 {
                self.held |= bit;
                out.push(Act::Down(b));
            }
        }
        for (bit, act) in [(BACK, Act::Escape), (HOME, Act::Home), (TYPE, Act::Keyboard)] {
            if new & bit != 0 {
                out.push(act);
            }
        }
        out
    }

    /// A press that was not let through needs no release.
    pub fn refused(&mut self, b: Button) {
        self.held &= !(if b == Button::Left { LEFT } else { RIGHT });
    }

    fn let_go(&mut self, out: &mut Vec<Act>) {
        for (bit, b) in [(LEFT, Button::Left), (RIGHT, Button::Right)] {
            if self.held & bit != 0 {
                out.push(Act::Up(b));
            }
        }
        self.held = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 0.01;

    fn pad(buttons: u32) -> PadFrame {
        PadFrame { id: 1, buttons, ..Default::default() }
    }

    struct Sofa {
        h: Hands,
        t: Instant,
        confirm: Confirm,
        speed: f32,
    }
    impl Sofa {
        fn new() -> Sofa {
            Sofa { h: Hands::default(), t: Instant::now(), confirm: Confirm::Auto, speed: 1.0 }
        }
        fn go(&mut self, w: Option<u64>, p: &[PadFrame]) -> Vec<Act> {
            self.t += Duration::from_millis(10);
            self.h.step(self.t, DT, w, p, self.confirm, 0.15, self.speed)
        }
        fn rest(&mut self, w: u64) {
            for _ in 0..40 {
                assert_eq!(self.go(Some(w), &[pad(0)]), []);
            }
        }
    }

    #[test]
    fn dead_zone_is_round_and_starts_at_zero() {
        assert_eq!(past_dead_zone((0.1, 0.1), 0.15), (0.0, 0.0));
        let (x, y) = past_dead_zone((0.151, 0.0), 0.15);
        assert!(x > 0.0 && x < 0.01 && y == 0.0);
        assert!((past_dead_zone((1.0, 0.0), 0.15).0 - 1.0).abs() < 1e-5);
        let (x, y) = past_dead_zone((1.0, 1.0), 0.15); // some pads reach the corner
        assert!((x.hypot(y) - 1.0).abs() < 1e-5 && (x - y).abs() < 1e-6);
        assert_eq!(past_dead_zone((f32::NAN, 0.0), 0.15), (0.0, 0.0));
    }

    #[test]
    fn buttons_click_and_release() {
        let mut s = Sofa::new();
        s.rest(5);
        assert_eq!(s.go(Some(5), &[pad(btn::BOTTOM)]), [Act::Down(Button::Left)]);
        assert_eq!(s.go(Some(5), &[pad(btn::BOTTOM)]), [], "held");
        assert_eq!(s.go(Some(5), &[pad(btn::BOTTOM | btn::R2)]), [], "both are the same button");
        assert_eq!(s.go(Some(5), &[pad(btn::R2)]), []);
        assert_eq!(s.go(Some(5), &[pad(0)]), [Act::Up(Button::Left)]);
        assert_eq!(s.go(Some(5), &[pad(btn::L2)]), [Act::Down(Button::Right)]);
        assert_eq!(s.go(Some(5), &[pad(btn::RIGHT)]), [Act::Up(Button::Right), Act::Escape]);
        assert_eq!(s.go(Some(5), &[pad(btn::RIGHT)]), [], "one press, one Escape");
        assert_eq!(s.go(Some(5), &[pad(btn::LEFT)]), [Act::Keyboard]);
        assert_eq!(s.go(Some(5), &[pad(btn::START)]), [Act::Home]);
    }

    /// The press that made Hex show the window is still down when it comes up.
    #[test]
    fn a_press_never_reaches_the_next_window() {
        let mut s = Sofa::new();
        for _ in 0..200 {
            assert_eq!(s.go(Some(5), &[pad(btn::BOTTOM)]), []);
        }
        s.go(Some(5), &[pad(0)]);
        assert_eq!(s.go(Some(5), &[pad(btn::BOTTOM)]), [Act::Down(Button::Left)]);
        // the click closed it and another one is there: let go at once, and nothing until a new press
        assert_eq!(s.go(Some(6), &[pad(btn::BOTTOM)]), [Act::Up(Button::Left)]);
        assert_eq!(s.go(Some(6), &[pad(0)]), []);
        assert_eq!(s.go(Some(6), &[pad(btn::BOTTOM)]), [], "too soon to be meant for it");
        s.rest(6);
        assert_eq!(s.go(Some(6), &[pad(btn::BOTTOM)]), [Act::Down(Button::Left)]);
        assert_eq!(s.go(None, &[pad(btn::BOTTOM)]), [Act::Up(Button::Left)]);
        assert_eq!(s.go(None, &[pad(btn::BOTTOM | btn::RIGHT | btn::START)]), []);
        assert!(!s.h.holds());
    }

    #[test]
    fn nintendo_pads_say_yes_on_the_right() {
        let mut s = Sofa::new();
        s.rest(5);
        let n = |b| PadFrame { family: PadFamily::Nintendo, id: 2, ..pad(b) };
        assert_eq!(s.go(Some(5), &[pad(0), n(btn::RIGHT)]), [Act::Down(Button::Left)]);
        assert_eq!(s.go(Some(5), &[pad(0), n(btn::BOTTOM)]), [Act::Up(Button::Left), Act::Escape]);
        s.go(Some(5), &[pad(0)]);
        assert_eq!(s.go(Some(5), &[pad(btn::BOTTOM), n(0)]), [Act::Down(Button::Left)], "each pad by its own rule");
        s.confirm = Confirm::Bottom;
        s.go(Some(5), &[n(0)]);
        assert_eq!(s.go(Some(5), &[n(btn::BOTTOM)]), [Act::Down(Button::Left)]);
        assert_eq!((Confirm::parse("right"), Confirm::parse("?")), (Confirm::Right, Confirm::Auto));
    }

    #[test]
    fn sticks_move_and_scroll() {
        let mut s = Sofa::new();
        s.rest(5);
        let p = |l, r| [PadFrame { left: l, right: r, ..pad(0) }];
        let Act::Move(x, y) = s.go(Some(5), &p((0.0, 0.0), (1.0, 0.0)))[0] else { panic!() };
        assert!((x - SPEED * DT).abs() < 1e-5 && y == 0.0);
        let Act::Move(slow, _) = s.go(Some(5), &p((0.0, 0.0), (0.5, 0.0)))[0] else { panic!() };
        assert!(slow > 0.0 && slow < x * 0.25, "fine near the middle");
        for name in ["slow", "fast"] {
            s.speed = speed(name);
            let Act::Move(v, _) = s.go(Some(5), &p((0.0, 0.0), (1.0, 0.0)))[0] else { panic!() };
            assert!(if name == "slow" { v < x * 0.8 } else { v > x * 1.3 }, "{name}");
        }
        let mut n = 0;
        for _ in 0..100 {
            for a in s.go(Some(5), &p((0.0, 1.0), (0.0, 0.0))) {
                assert_eq!(a, Act::Scroll(0, 1));
                n += 1;
            }
        }
        assert!((13..=14).contains(&n), "{n}");
    }

    /// A pad that lies on its stick when it connects, or is worn out.
    #[test]
    fn a_stick_that_never_rested_does_nothing() {
        let mut s = Sofa::new();
        let drift = PadFrame { right: (0.6, 0.0), left: (0.0, 0.6), ..pad(0) };
        for _ in 0..300 {
            assert_eq!(s.go(Some(5), &[drift]), []);
        }
        let push = PadFrame { id: 2, right: (1.0, 0.0), ..pad(0) };
        s.go(Some(5), &[drift, PadFrame { id: 2, ..pad(0) }]);
        assert!(matches!(s.go(Some(5), &[drift, push])[..], [Act::Move(..)]), "another pad still works");
        s.go(Some(5), &[pad(0)]);
        assert!(matches!(s.go(Some(5), &[drift])[..], [Act::Move(..), ..]), "it has been at rest now");
    }
}
