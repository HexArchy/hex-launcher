//! One tick: look at the desktop, take the pads, send what is allowed. Before every single event [`Driver::look`] looks at the desktop once
//! more; only letting go of a button needs no permission. Nothing else in Hex calls `PointerControl`'s input methods.

use super::gate::{may, End, Gate, Hits, Now, Seen};
use super::hands::{Act, Confirm, Hands};
use hex_platform::padread::PadFrame;
use hex_platform::pointer::Button;
use hex_platform::{ClientWindows, PointerControl};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy)]
pub struct Wish {
    pub confirm: Confirm,
    /// 0..1
    pub dead: f32,
    /// Times the usual speed of the pointer.
    pub speed: f32,
}

/// What the tick leaves to the caller, because it takes long or belongs to Hex's own window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Out {
    Keyboard,
    Home,
    /// The system ignores Hex here: the window belongs to a program with administrator rights.
    Deaf,
    Over(Stop),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    Left(End),
    /// Something else moves the pointer with the same stick (a desktop layout of Steam or another program): both would click twice.
    Rival,
}

/// A pointer that did not move for this many moves in a row hits an edge, or nobody listens.
const STILL: u32 = 25;
/// Moves by somebody else while the stick is held, out of the last [`WINDOW`].
const FOREIGN: u32 = 8;
const WINDOW: u32 = 24;

pub struct Driver<'a> {
    desk: &'a dyn ClientWindows,
    hand: &'a dyn PointerControl,
    me: u32,
    gate: Gate,
    hands: Hands,
    /// The pointer has been put over this window.
    homed: Option<u64>,
    /// Parts of a step that are not a whole pixel yet.
    rest: (f32, f32),
    put: Option<((i32, i32), (i32, i32))>,
    still: u32,
    probe: Option<(i32, i32)>,
    foreign: u32,
    moves: u32,
    deaf: bool,
    /// Hex has opened the system's keyboard.
    pub keyboard: bool,
}

impl<'a> Driver<'a> {
    pub fn new(desk: &'a dyn ClientWindows, hand: &'a dyn PointerControl, me: u32, now: Instant) -> Driver<'a> {
        Driver {
            desk,
            hand,
            me,
            gate: Gate::new(now),
            hands: Hands::default(),
            homed: None,
            rest: (0.0, 0.0),
            put: None,
            still: 0,
            probe: None,
            foreign: 0,
            moves: 0,
            deaf: false,
            keyboard: false,
        }
    }

    /// Hex brought another window of the store forward.
    pub fn renew(&mut self, now: Instant) {
        self.gate = Gate::new(now);
    }

    pub fn tick(&mut self, now: Instant, dt: f32, pads: &[PadFrame], seen: &Seen, wish: Wish) -> Vec<Out> {
        let mut out = Vec::new();
        let window = match self.gate.judge(now, self.me, self.desk.foreground(), seen) {
            Now::Go(w) => Some(w),
            Now::Hold => None,
            Now::Over(e) => {
                self.finish();
                return vec![Out::Over(Stop::Left(e))];
            }
        };
        let mut moved = false;
        for a in self.hands.step(now, dt, window, pads, wish.confirm, wish.dead, wish.speed) {
            match a {
                // letting go is never refused: a button that stays down would be worse
                Act::Up(b) => self.hand.button(b, false),
                Act::Down(b) => {
                    if !self.press(now, seen, b, window) {
                        self.hands.refused(b);
                    }
                }
                Act::Move(x, y) => {
                    moved = true;
                    match self.glide(now, seen, (x, y), window) {
                        Some(o @ Out::Over(_)) => {
                            self.finish();
                            return vec![o];
                        }
                        o => out.extend(o),
                    }
                }
                Act::Scroll(x, y) => {
                    if self.look(now, seen, true) {
                        self.hand.scroll(x, y);
                    }
                }
                Act::Escape => {
                    if self.look(now, seen, false) {
                        self.hand.escape();
                    }
                }
                Act::Keyboard if self.look(now, seen, false) => out.push(Out::Keyboard),
                Act::Home if self.look(now, seen, false) => out.push(Out::Home),
                Act::Keyboard | Act::Home => {}
            }
        }
        if !moved {
            (self.put, self.still, self.probe) = (None, 0, None);
        }
        out
    }

    /// The last look: what is in front and under the pointer at this very moment.
    fn look(&self, now: Instant, seen: &Seen, under: bool) -> bool {
        let hits = if under { Hits::Under(self.hand.under()) } else { Hits::Front };
        may(now, self.me, self.desk.foreground(), seen, hits, self.keyboard)
    }

    fn press(&mut self, now: Instant, seen: &Seen, b: Button, window: Option<u64>) -> bool {
        if self.look(now, seen, true) {
            self.hand.button(b, true);
            return true;
        }
        // beside the window: the first press only shows where the pointer is
        self.home(now, seen, window);
        false
    }

    /// Puts the pointer on the window when it is somewhere else.
    fn home(&mut self, now: Instant, seen: &Seen, window: Option<u64>) {
        if self.look(now, seen, true) {
            return;
        }
        if let Some((x, y)) = window.and_then(|w| self.hand.centre(w)).filter(|_| self.look(now, seen, false)) {
            self.hand.move_to(x, y);
            self.put = None;
        }
    }

    fn glide(&mut self, now: Instant, seen: &Seen, (x, y): (f32, f32), window: Option<u64>) -> Option<Out> {
        if !self.look(now, seen, false) {
            return None;
        }
        if self.homed != window {
            self.homed = window;
            if !self.hands.holds() {
                self.home(now, seen, window);
            }
        }
        let at = self.hand.position()?;
        let near = |a: (i32, i32), b: (i32, i32)| (a.0 - b.0).abs() <= 2 && (a.1 - b.1).abs() <= 2;
        if let Some((from, to)) = self.put {
            self.moves += 1;
            if at == from && at != to {
                self.still += 1;
            } else {
                self.still = 0;
                self.foreign += u32::from(!near(at, to) && !near(at, from) && !between(at, from, to));
            }
            if self.foreign >= FOREIGN {
                return Some(Out::Over(Stop::Rival));
            }
            if self.moves >= WINDOW {
                (self.moves, self.foreign) = (0, 0);
            }
        }
        if let Some(back) = self.probe.take() {
            // one step the other way: at an edge it works
            (self.still, self.put) = (0, None);
            if at == back && !self.deaf {
                self.deaf = true;
                return Some(Out::Deaf);
            }
        } else if self.still >= STILL && !self.deaf {
            let away = |v: f32| if v > 0.0 { -6 } else { 6 };
            self.probe = Some(at);
            self.hand.move_to(at.0 + away(x), at.1 + away(y));
            return None;
        }
        let h = self.hand.screen_height() as f32;
        let (fx, fy) = (self.rest.0 + x * h, self.rest.1 + y * h);
        self.rest = (fx.fract(), fy.fract());
        let (dx, dy) = (fx.trunc() as i32, fy.trunc() as i32);
        if (dx, dy) == (0, 0) {
            return None;
        }
        let to = (at.0 + dx, at.1 + dy);
        self.hand.move_to(to.0, to.1);
        self.put = Some((at, to));
        // with a button held a window beside the store's would become the place where something is dropped
        if self.hands.holds() && !self.look(now, seen, true) {
            self.hand.move_to(at.0, at.1);
            self.put = None;
        }
        None
    }

    /// Lets go of every button.
    pub fn finish(&mut self) {
        for a in self.hands.step(Instant::now(), 0.0, None, &[], Confirm::Auto, 0.5, 1.0) {
            if let Act::Up(b) = a {
                self.hand.button(b, false);
            }
        }
    }
}

fn between(p: (i32, i32), a: (i32, i32), b: (i32, i32)) -> bool {
    let on = |p: i32, a: i32, b: i32| p >= a.min(b) - 2 && p <= a.max(b) + 2;
    on(p.0, a.0, b.0) && on(p.1, a.1, b.1)
}

/// How often the pads are read. A television shows 60 pictures a second; twice that is smooth and costs next to nothing.
pub const TICK: Duration = Duration::from_millis(8);

#[cfg(test)]
mod tests {
    use super::*;
    use hex_platform::clientwin::{FakeWindows, Front};
    use hex_platform::padread::{btn, PadFamily};
    use hex_platform::pointer::{FakePointer, Sent};

    const HEX: u32 = 1;
    const STEAM: u32 = 10;
    const INSTALLER: u32 = 11;
    const KEYS: u32 = 20;
    const GAME: u32 = 30;
    const WISH: Wish = Wish { confirm: Confirm::Auto, dead: 0.15, speed: 1.0 };

    fn f(pid: u32) -> Option<Front> {
        Some(Front { id: u64::from(pid) * 100, pid })
    }
    fn seen(at: Instant) -> Seen {
        Seen { at, ours: [STEAM, INSTALLER].into(), keyboards: [KEYS].into(), game: false, permission: false }
    }
    fn pad(buttons: u32) -> PadFrame {
        PadFrame { id: 1, buttons, ..Default::default() }
    }
    fn stick(x: f32, y: f32) -> PadFrame {
        PadFrame { right: (x, y), ..pad(0) }
    }

    /// Runs `n` ticks with the same input and returns what was sent and wished.
    fn run(d: &mut Driver, hand: &FakePointer, t: &mut Instant, n: u32, p: PadFrame) -> (Vec<Sent>, Vec<Out>) {
        let mut out = Vec::new();
        for _ in 0..n {
            *t += TICK;
            out.extend(d.tick(*t, 0.008, &[p], &seen(*t), WISH));
        }
        (std::mem::take(&mut hand.state().sent), out)
    }

    #[test]
    fn from_the_sofa_to_a_click_and_back() {
        let (desk, hand, mut t) = (FakeWindows::default(), FakePointer::default(), Instant::now());
        let mut d = Driver::new(&desk, &hand, HEX, t);
        desk.state().front = f(HEX);
        assert_eq!(run(&mut d, &hand, &mut t, 60, pad(btn::BOTTOM)), (vec![], vec![]), "still Hex");
        desk.state().front = f(STEAM);
        hand.state().under = f(99);
        run(&mut d, &hand, &mut t, 60, pad(0));
        // the pointer lies on another monitor: the first push puts it on the window
        let (sent, _) = run(&mut d, &hand, &mut t, 1, stick(1.0, 0.0));
        assert_eq!(sent, [Sent::Move(500, 500), Sent::Move(510, 500)]);
        hand.state().under = f(STEAM);
        let (sent, _) = run(&mut d, &hand, &mut t, 10, stick(1.0, 0.0));
        assert_eq!(sent.len(), 10);
        assert_eq!(run(&mut d, &hand, &mut t, 3, pad(btn::BOTTOM)).0, [Sent::Button(Button::Left, true)]);
        assert_eq!(run(&mut d, &hand, &mut t, 3, pad(0)).0, [Sent::Button(Button::Left, false)]);
        assert_eq!(run(&mut d, &hand, &mut t, 1, pad(btn::RIGHT)).0, [Sent::Escape]);
        assert_eq!(run(&mut d, &hand, &mut t, 1, pad(btn::LEFT)).1, [Out::Keyboard]);
        hand.state().under = f(KEYS);
        assert_eq!(run(&mut d, &hand, &mut t, 1, pad(btn::BOTTOM)).0, [Sent::Move(500, 500)], "a keyboard Hex did not open");
        run(&mut d, &hand, &mut t, 1, pad(0));
        d.keyboard = true;
        assert_eq!(run(&mut d, &hand, &mut t, 1, pad(btn::BOTTOM)).0, [Sent::Button(Button::Left, true)]);
        // the window closed under the finger, and Hex is back
        desk.state().front = f(HEX);
        assert_eq!(run(&mut d, &hand, &mut t, 1, pad(btn::BOTTOM)), (vec![Sent::Button(Button::Left, false)], vec![Out::Over(Stop::Left(End::Hex))]));
    }

    #[test]
    fn a_held_button_never_leaves_the_window() {
        let (desk, hand, mut t) = (FakeWindows::default(), FakePointer::default(), Instant::now());
        desk.state().front = f(STEAM);
        hand.state().under = f(STEAM);
        hand.state().at = (300, 300);
        let mut d = Driver::new(&desk, &hand, HEX, t);
        run(&mut d, &hand, &mut t, 60, pad(0));
        run(&mut d, &hand, &mut t, 1, pad(btn::BOTTOM));
        hand.state().under = f(99);
        let (sent, _) = run(&mut d, &hand, &mut t, 1, PadFrame { buttons: btn::BOTTOM, ..stick(1.0, 0.0) });
        assert_eq!(sent.last(), Some(&Sent::Move(300, 300)));
        assert_eq!(hand.state().at, (300, 300));
    }

    #[test]
    fn a_window_of_an_administrator_is_told_from_the_edge_of_the_screen() {
        for deaf in [false, true] {
            let (desk, hand, mut t) = (FakeWindows::default(), FakePointer::default(), Instant::now());
            desk.state().front = f(STEAM);
            hand.state().under = f(STEAM);
            hand.state().deaf = deaf;
            hand.state().at = (1999, 500);
            let mut d = Driver::new(&desk, &hand, HEX, t);
            run(&mut d, &hand, &mut t, 60, pad(0));
            let (_, out) = run(&mut d, &hand, &mut t, 400, stick(1.0, 0.0));
            assert_eq!(out, if deaf { vec![Out::Deaf] } else { vec![] }, "said once");
        }
    }

    #[test]
    fn it_stands_down_when_another_program_uses_the_same_stick() {
        let (desk, hand, mut t) = (FakeWindows::default(), FakePointer::default(), Instant::now());
        desk.state().front = f(STEAM);
        hand.state().under = f(STEAM);
        let mut d = Driver::new(&desk, &hand, HEX, t);
        run(&mut d, &hand, &mut t, 60, pad(0));
        let mut out = Vec::new();
        for _ in 0..40 {
            out.extend(run(&mut d, &hand, &mut t, 1, stick(0.7, 0.0)).1);
            hand.state().at.0 += 15;
            if !out.is_empty() {
                break;
            }
        }
        assert_eq!(out, [Out::Over(Stop::Rival)]);
    }

    /// The proof: hours of a restless desktop and restless thumbs. Whatever is sent, at that moment the store's window is in front, a click
    /// or the wheel hits the store or the keyboard Hex opened, no game runs, and the picture of the desktop is fresh.
    #[test]
    fn nothing_ever_goes_into_a_wrong_window() {
        let mut r = 0x2545_F491_4F6C_DD1Du64;
        let mut rnd = move |n: u64| {
            r ^= r << 13;
            r ^= r >> 7;
            r ^= r << 17;
            (r >> 11) % n
        };
        let any = [None, f(HEX), f(STEAM), f(STEAM), f(STEAM), f(INSTALLER), f(KEYS), f(GAME), f(99)];
        let (mut clicks, mut escapes, mut moves, mut wheel, mut ends) = (0, 0, 0, 0, 0);
        for _ in 0..1500 {
            let (desk, hand, mut t) = (FakeWindows::default(), FakePointer::default(), Instant::now());
            let mut d = Driver::new(&desk, &hand, HEX, t);
            let mut s = seen(t);
            let (mut p, mut held) = (pad(0), 0i32);
            for step in 0..600 {
                t += TICK;
                if step == 0 || rnd(60) == 0 {
                    desk.state().front = any[rnd(9) as usize];
                }
                if rnd(25) == 0 {
                    hand.state().under = any[rnd(9) as usize];
                }
                if rnd(400) == 0 {
                    s.permission = !s.permission;
                }
                if rnd(900) == 0 {
                    s.game = !s.game;
                }
                if rnd(300) == 0 {
                    d.keyboard = !d.keyboard;
                }
                if rnd(12) == 0 {
                    p.buttons = [0, 0, btn::BOTTOM, btn::RIGHT, btn::R2, btn::L2, btn::LEFT, btn::START][rnd(8) as usize];
                    p.family = [PadFamily::Xbox, PadFamily::Nintendo][rnd(2) as usize];
                }
                if rnd(20) == 0 {
                    p.right = [(0.0, 0.0), (1.0, 0.3), (-0.4, 0.9)][rnd(3) as usize];
                    p.left = [(0.0, 0.0), (0.0, 1.0)][rnd(2) as usize];
                }
                if rnd(5) != 0 {
                    s.at = t; // now and then the looking thread is late
                }
                let over = d.tick(t, 0.008, &[p], &s, WISH).iter().any(|o| matches!(o, Out::Over(_)));
                let (front, under) = (desk.state().front, hand.state().under);
                let store = |x: Option<Front>| x == f(STEAM) || x == f(INSTALLER);
                let calm = store(front) && !s.game && !s.permission && t.duration_since(s.at) <= super::super::gate::STALE;
                let target = store(under) || (d.keyboard && under == f(KEYS));
                for e in std::mem::take(&mut hand.state().sent) {
                    match e {
                        Sent::Button(_, false) => held -= 1,
                        Sent::Button(_, true) => {
                            assert!(calm && target, "click with {front:?} in front, {under:?} below");
                            (clicks, held) = (clicks + 1, held + 1);
                        }
                        Sent::Scroll(..) => {
                            assert!(calm && target, "wheel with {front:?} in front, {under:?} below");
                            wheel += 1;
                        }
                        Sent::Escape => {
                            assert!(calm, "Escape with {front:?} in front");
                            escapes += 1;
                        }
                        Sent::Move(..) => {
                            assert!(calm, "moved with {front:?} in front");
                            moves += 1;
                        }
                        Sent::Keyboard(_) => panic!("only the caller opens it"),
                    }
                    assert!((0..=2).contains(&held));
                }
                if !calm || over {
                    assert_eq!(held, 0, "nothing stays pressed");
                }
                if over {
                    ends += 1;
                    break;
                }
            }
        }
        // and it was not silent all the time
        assert!(clicks > 300 && escapes > 100 && moves > 5000 && wheel > 100 && ends > 1000, "{clicks} {escapes} {moves} {wheel} {ends}");
    }
}
