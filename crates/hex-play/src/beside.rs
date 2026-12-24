//! The pictures over the game: the counter, and the overlay while it is open.
//!
//! What costs the game something is a new picture, so a picture is handed over only when it differs from the one that is there. The
//! counter looks for new numbers once a second. While the overlay is closed there is no window, no picture and nothing that draws one;
//! what is left are looks at the pads.

use crate::menu::{Menu, Press};
use crate::paint::{self, Hand, Look};
use crate::wire::{Call, Confirm, Corner, Page, Said, Setup, Tell};
use hex_frames::Live;
use hex_platform::padcall::{CallBy, PadCall};
use hex_platform::padread::{btn, PadFrame, PadReader, PadSession};
use hex_platform::surface::{Area, Artist, Key, Keys, OverlaySurface, Scene, Seen, Surface};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Open: every press is answered at once.
const OPEN: Duration = Duration::from_millis(16);
/// Closed: often enough for [`PadCall`].
const CLOSED: Duration = Duration::from_millis(60);
/// How often a closed overlay looks which window is in front.
const FRONT: Duration = Duration::from_millis(250);
const COUNT: Duration = Duration::from_secs(1);
/// A direction that is held goes on: after this long, then this often.
const HELD: Duration = Duration::from_millis(420);
const AGAIN: Duration = Duration::from_millis(110);

/// A picture that is there, and what is on it.
struct Shown {
    surface: Box<dyn Surface>,
    artist: Box<dyn Artist>,
    area: Area,
    scene: Option<Scene>,
}

impl Shown {
    fn new(desk: &dyn OverlaySurface, area: Area, focus: bool, artist: Box<dyn Artist>) -> hex_platform::Result<Shown> {
        Ok(Shown { surface: desk.open(area, focus)?, artist, area, scene: None })
    }
    fn show(&mut self, scene: Scene) -> hex_platform::Result<()> {
        if self.scene.as_ref() != Some(&scene) {
            let surface = &mut self.surface;
            self.artist.draw(&scene, &mut |p| surface.show(p))?;
            self.scene = Some(scene);
        }
        Ok(())
    }
    fn clear(&mut self) {
        if self.scene.take().is_some() {
            let _ = self.surface.clear();
        }
    }
}

struct Open {
    menu: Menu,
    shown: Shown,
    hand: Hand,
}

struct Counter {
    shown: Shown,
    screen: Area,
    corner: Corner,
}

pub struct Beside<'a> {
    desk: &'a dyn OverlaySurface,
    pads: &'a dyn PadReader,
    /// Seconds since 1970, for the time in the corner.
    wall: fn() -> i64,
    setup: Setup,
    page: Page,
    /// The game, and Hex itself: with the keyboard the open overlay is in front.
    of: Vec<u32>,
    keys: Option<Box<dyn Keys>>,
    session: Option<Box<dyn PadSession>>,
    call: PadCall,
    hands: Hands,
    front: Option<Seen>,
    looked: Option<Instant>,
    counted: Option<Instant>,
    open: Option<Open>,
    counter: Option<Counter>,
    /// The system would not make a counter: it is not asked every second.
    no_counter: bool,
}

impl<'a> Beside<'a> {
    pub fn new(desk: &'a dyn OverlaySurface, pads: &'a dyn PadReader, wall: fn() -> i64) -> Beside<'a> {
        Beside {
            desk,
            pads,
            wall,
            setup: Setup::default(),
            page: Page::default(),
            of: Vec::new(),
            keys: None,
            session: None,
            call: PadCall::new(CallBy::Both),
            hands: Hands::default(),
            front: None,
            looked: None,
            counted: None,
            open: None,
            counter: None,
            no_counter: false,
        }
    }

    pub fn tell(&mut self, t: Tell) {
        match t {
            Tell::Page(p) => {
                if let Some(o) = &mut self.open {
                    o.menu.renew(p.clone());
                }
                self.page = p;
            }
            Tell::Setup(s) => {
                self.close();
                self.counter = None;
                self.setup = *s;
                self.no_counter = false;
                let by = if self.setup.call == Call::Middle { CallBy::Middle } else { CallBy::Both };
                self.call = PadCall::new(by);
                (self.keys, self.session) = (None, None);
                if self.is_wanted() && self.desk.support().is_usable() {
                    // for the counter alone as well: a window of this thread has to be served
                    self.keys = self.desk.keys(self.setup.open).ok();
                }
                if self.keys.is_some() && self.setup.open {
                    self.session = self.pads.open().ok();
                }
            }
        }
    }

    pub fn of(&mut self, game: &[u32]) {
        self.of = game.to_vec();
        self.of.push(std::process::id());
        self.looked = None;
    }

    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }
    /// Whether anything here can ever be shown.
    pub fn is_wanted(&self) -> bool {
        self.setup.open || self.setup.counter.is_some()
    }
    /// How long nobody has to look, `None`: there is nothing to look for.
    pub fn wait(&self) -> Option<Duration> {
        match () {
            () if self.open.is_some() => Some(OPEN),
            () if self.setup.open => Some(CLOSED),
            () => self.setup.counter.map(|_| FRONT),
        }
    }

    pub fn step(&mut self, now: Instant, live: Option<Live>, say: &mut dyn FnMut(Said)) {
        let keys = self.keys.as_mut().map(|k| k.take()).unwrap_or_default();
        let pads = self.session.as_mut().map(|s| s.read()).unwrap_or_default();
        let presses = self.hands.step(now, &pads, self.setup.confirm);
        let called = self.call.step(now, &pads) | keys.contains(&Key::Call);
        if called || self.open.is_some() || self.looked.is_none_or(|t| now.saturating_duration_since(t) >= FRONT) {
            self.looked = Some(now);
            self.front = self.desk.front(&self.of);
        }
        if called && self.open.is_some() || self.front.is_none() {
            self.close();
        } else if called && self.setup.open {
            self.show(live, pads.first().filter(|_| !keys.contains(&Key::Call)), say);
        } else {
            self.steer(&keys, &presses, say);
        }
        self.paint(live);
        self.count(now, live);
    }

    fn show(&mut self, live: Option<Live>, pad: Option<&PadFrame>, say: &mut dyn FnMut(Said)) {
        // over a game that owns the screen nothing would be seen, and the keys would be gone
        let Some(seen) = self.front.filter(|s| !s.exclusive) else { return };
        let hand = pad.map_or(Hand::Keys, |p| Hand::Pad(p.family));
        let menu = Menu::new(self.page.clone());
        let look = Look { menu: &menu, setup: &self.setup, hand, live, now: (self.wall)() };
        // drawn before there is a window: it appears with its picture, never empty
        let made = self.desk.artist().and_then(|mut artist| {
            let scene = paint::overlay(&look, (seen.screen.width, seen.screen.height), &mut |t, s, b| artist.width(t, s, b));
            let mut shown = Shown::new(self.desk, seen.screen, self.setup.focus, artist)?;
            shown.show(scene)?;
            Ok(shown)
        });
        let Ok(shown) = made else { return };
        if let Some(c) = &mut self.counter {
            c.shown.clear();
        }
        if let Some(k) = &mut self.keys {
            k.steer(true);
        }
        self.open = Some(Open { menu, shown, hand });
        say(Said::Opened);
    }

    fn close(&mut self) {
        if self.open.take().is_some() {
            if let Some(k) = &mut self.keys {
                k.steer(false);
            }
        }
    }

    fn steer(&mut self, keys: &[Key], pads: &[(Press, hex_platform::padread::PadFamily)], say: &mut dyn FnMut(Said)) {
        let keys = keys.iter().filter_map(|k| {
            Some(match k {
                Key::Call => return None,
                Key::Left => Press::Left,
                Key::Right => Press::Right,
                Key::Up => Press::Up,
                Key::Down => Press::Down,
                Key::Yes => Press::Yes,
                Key::No => Press::No,
            })
        });
        for (press, hand) in keys.map(|p| (p, Hand::Keys)).chain(pads.iter().map(|(p, f)| (*p, Hand::Pad(*f)))) {
            let Some(o) = &mut self.open else { return };
            o.hand = hand;
            let out = o.menu.press(press);
            if out.close {
                self.close();
            }
            if let Some(s) = out.say {
                say(s);
            }
        }
    }

    fn paint(&mut self, live: Option<Live>) {
        let Some(o) = &mut self.open else { return };
        let look = Look { menu: &o.menu, setup: &self.setup, hand: o.hand, live, now: (self.wall)() };
        let (size, artist) = ((o.shown.area.width, o.shown.area.height), &mut o.shown.artist);
        let scene = paint::overlay(&look, size, &mut |t, s, b| artist.width(t, s, b));
        let moved = self.front.is_some_and(|s| s.screen != o.shown.area);
        if moved || o.shown.show(scene).is_err() {
            self.close();
        }
    }

    fn count(&mut self, now: Instant, live: Option<Live>) {
        let Some(corner) = self.setup.counter.filter(|_| !self.no_counter) else { return };
        // half of the numbers over a menu of ours would only be in the way
        let (Some(seen), Some(live), false) = (self.front.filter(|s| !s.exclusive), live, self.open.is_some()) else {
            if let Some(c) = &mut self.counter {
                c.shown.clear();
            }
            self.counted = None;
            return;
        };
        if self.counted.is_some_and(|t| now.saturating_duration_since(t) < COUNT) {
            return;
        }
        self.counted = Some(now);
        if self.counter.as_ref().is_none_or(|c| (c.screen, c.corner) != (seen.screen, corner)) {
            self.counter = None;
            let made = self.desk.artist().and_then(|mut artist| {
                let area = paint::counter_area(seen.screen, corner, &self.setup, &mut |t, s, b| artist.width(t, s, b));
                Shown::new(self.desk, area, false, artist)
            });
            match made {
                Ok(shown) => self.counter = Some(Counter { shown, screen: seen.screen, corner }),
                Err(_) => self.no_counter = true,
            }
        }
        let Some(c) = &mut self.counter else { return };
        let (area, artist) = (c.shown.area, &mut c.shown.artist);
        let scene = paint::counter(&live, seen.screen, corner, area, &self.setup, &mut |t, s, b| artist.width(t, s, b));
        if c.shown.show(scene).is_err() {
            (self.counter, self.no_counter) = (None, true);
        }
    }
}

/// Buttons of pads turned into steps.
#[derive(Default)]
struct Hands {
    before: HashMap<u64, u32>,
    held: Option<(u64, u32, Instant)>,
}

const WAYS: [(u32, Press); 4] = [(btn::PAD_LEFT, Press::Left), (btn::PAD_RIGHT, Press::Right), (btn::UP, Press::Up), (btn::DOWN, Press::Down)];

impl Hands {
    fn step(&mut self, now: Instant, pads: &[PadFrame], confirm: Confirm) -> Vec<(Press, hex_platform::padread::PadFamily)> {
        self.before.retain(|id, _| pads.iter().any(|p| p.id == *id));
        let mut out = Vec::new();
        for p in pads {
            let known = self.before.get(&p.id).copied();
            let buttons = p.buttons | stick(p.left, known.unwrap_or(0));
            self.before.insert(p.id, buttons);
            // what is down on a pad that has just come was not pressed for us
            let new = buttons & !known.unwrap_or(u32::MAX);
            let (yes, no) = if confirm.is_right(p.family) { (btn::RIGHT, btn::BOTTOM) } else { (btn::BOTTOM, btn::RIGHT) };
            out.extend([(yes, Press::Yes), (no, Press::No)].into_iter().filter(|(b, _)| new & b != 0).map(|(_, k)| (k, p.family)));
            for (way, press) in WAYS {
                if new & way != 0 {
                    self.held = Some((p.id, way, now + HELD));
                    out.push((press, p.family));
                }
                if let Some((id, held, next)) = &mut self.held {
                    if (*id, *held) == (p.id, way) && buttons & way != 0 && now >= *next {
                        *next = now + AGAIN;
                        out.push((press, p.family));
                    }
                }
            }
        }
        self.held = self.held.filter(|(id, way, _)| self.before.get(id).is_some_and(|b| b & way != 0));
        out
    }
}

/// The left stick as a cross: over at 0.6, back at 0.4, so that a hand that trembles does not step twice.
fn stick((x, y): (f32, f32), before: u32) -> u32 {
    let far = |v: f32, way: u32| if v > if before & way != 0 { 0.4 } else { 0.6 } { way } else { 0 };
    // the main direction only
    if x.abs() > y.abs() {
        far(-x, btn::PAD_LEFT) | far(x, btn::PAD_RIGHT)
    } else {
        far(-y, btn::UP) | far(y, btn::DOWN)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::{Button, Sound, Words};
    use hex_platform::padread::PadFamily;
    use hex_platform::surface::FakeSurface;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct Pads(Arc<Mutex<Vec<PadFrame>>>);
    impl PadSession for Pads {
        fn read(&mut self) -> Vec<PadFrame> {
            self.0.lock().unwrap().clone()
        }
    }
    impl PadReader for Pads {
        fn support(&self) -> hex_platform::Support {
            hex_platform::Support::Full
        }
        fn open(&self) -> hex_platform::Result<Box<dyn PadSession>> {
            Ok(Box::new(self.clone()))
        }
    }

    const SCREEN: Area = Area { left: 0, top: 0, width: 1920, height: 1080 };
    const GAME: Option<Seen> = Some(Seen { pid: 7, screen: SCREEN, exclusive: false });
    const LIVE: Live = Live { fps: 60.0, lost: Some(0.0), word: None };

    struct Room<'a> {
        b: Beside<'a>,
        desk: FakeSurface,
        pads: Pads,
        now: Instant,
        live: Option<Live>,
        said: Vec<Said>,
    }
    impl Room<'_> {
        fn pass(&mut self, ms: u64) {
            let end = self.now + Duration::from_millis(ms);
            while self.now < end {
                self.now += self.b.wait().unwrap_or(FRONT);
                self.b.step(self.now, self.live, &mut |s| self.said.push(s));
            }
        }
        fn key(&mut self, k: Key) {
            self.desk.desk().keys.push(k);
            self.pass(1);
        }
        fn pad(&mut self, buttons: u32) {
            *self.pads.0.lock().unwrap() = vec![PadFrame { id: 1, family: PadFamily::Sony, buttons, ..PadFrame::default() }];
        }
        fn counts(&self) -> (usize, usize, usize, usize) {
            let d = self.desk.desk();
            (d.shown, d.cleared, d.surfaces, d.artists)
        }
    }

    fn room(setup: Setup, test: impl FnOnce(&mut Room)) {
        let (desk, pads) = (FakeSurface::default(), Pads::default());
        desk.desk().front = GAME;
        let mut b = Beside::new(&desk, &pads, || 1_000_000_000);
        b.tell(Tell::Setup(Box::new(setup)));
        b.of(&[7]);
        b.tell(Tell::Page(Page { buttons: vec![Button::Home, Button::Sound], sound: Some(Sound { percent: 50, muted: false }), ..Page::default() }));
        test(&mut Room { b, desk: desk.clone(), pads: pads.clone(), now: Instant::now(), live: None, said: vec![] });
        let d = desk.desk();
        assert_eq!((d.surfaces, d.artists), (0, 0), "nothing is left at the end");
    }
    fn on() -> Setup {
        Setup { open: true, ..Setup::default() }
    }

    #[test]
    fn a_still_picture_is_handed_over_once() {
        room(on(), |r| {
            r.pass(5000);
            assert_eq!(r.counts(), (0, 0, 0, 0), "closed: no window, no picture, nothing that draws");
            r.key(Key::Call);
            assert_eq!((r.counts(), r.said.as_slice()), ((1, 0, 1, 1), &[Said::Opened][..]));
            r.pass(60_000);
            assert_eq!(r.counts().0, 1, "a minute of looking at it: not one picture more");
            r.key(Key::Left);
            assert_eq!(r.counts().0, 1, "nothing to the left, nothing new");
            r.key(Key::Right);
            assert_eq!(r.counts().0, 2);
            r.key(Key::No);
            assert_eq!(r.counts(), (2, 0, 0, 0));
            assert!(!r.desk.desk().steer, "the arrows are the game's again");
        });
    }

    #[test]
    fn the_counter_shows_a_number_once() {
        let words = Words { fps: "{n}".into(), ..Words::default() };
        room(Setup { counter: Some(Corner::TopRight), words, ..Setup::default() }, |r| {
            r.pass(3000);
            assert_eq!(r.counts(), (0, 0, 0, 0), "no numbers, no counter");
            r.live = Some(LIVE);
            r.pass(60_000);
            assert_eq!(r.counts(), (1, 0, 1, 1), "a steady 60 for a minute");
            for i in 0..100 {
                r.live = Some(Live { fps: 100.0 + f64::from(i), ..LIVE });
                r.pass(250);
            }
            let shown = r.counts().0 - 1;
            assert!((24..=26).contains(&shown), "at most one a second: {shown} in 25 s");
            r.desk.desk().front = None;
            r.pass(5000);
            assert_eq!((r.counts().1, r.counts().2), (1, 1), "away: emptied once, the window stays");
            r.desk.desk().front = GAME;
            r.live = None;
            r.pass(2000);
            assert_eq!(r.counts().1, 1);
        });
    }

    #[test]
    fn the_counter_gives_way_to_the_open_overlay() {
        room(Setup { counter: Some(Corner::TopLeft), ..on() }, |r| {
            r.live = Some(LIVE);
            r.pass(2000);
            r.key(Key::Call);
            assert_eq!(r.counts(), (2, 1, 2, 2));
            r.pass(3000);
            assert_eq!(r.counts().0, 2);
            r.key(Key::Call);
            r.pass(1200);
            assert_eq!(r.counts(), (3, 1, 1, 1), "closed by the same key, and the numbers are back");
        });
    }

    #[test]
    fn leaving_the_game_or_another_screen_closes_it() {
        room(on(), |r| {
            r.key(Key::Call);
            r.desk.desk().front = None;
            r.pass(20);
            assert!(!r.b.is_open());
            r.key(Key::Call);
            assert!(!r.b.is_open(), "not over another program");
            r.desk.desk().front = GAME.map(|s| Seen { exclusive: true, ..s });
            r.key(Key::Call);
            assert!(!r.b.is_open() && r.counts().0 == 1, "nothing can be shown over it, so the keys stay the game's");
            r.desk.desk().front = GAME;
            r.key(Key::Call);
            assert!(r.b.is_open());
            r.desk.desk().front = GAME.map(|s| Seen { screen: Area { width: 1280, ..SCREEN }, ..s });
            r.pass(20);
            assert!(!r.b.is_open(), "the resolution has changed");
        });
    }

    #[test]
    fn a_pad_calls_steers_and_closes() {
        room(on(), |r| {
            r.pad(0);
            r.pass(200);
            r.pad(btn::SELECT | btn::START);
            r.pass(800);
            assert!(r.b.is_open());
            r.pass(3000);
            assert!(r.b.is_open(), "still held: no second call");
            for b in [0, btn::PAD_RIGHT, 0, btn::BOTTOM, 0, btn::PAD_RIGHT] {
                r.pad(b);
                r.pass(40);
            }
            assert_eq!(r.said, [Said::Opened, Said::Volume { percent: 55 }]);
            r.pass(1000);
            assert!((3..=8).contains(&(r.said.len() - 1)), "held, it goes on: {:?}", r.said);
            for b in [0, btn::RIGHT, 0, btn::RIGHT, 0] {
                r.pad(b);
                r.pass(40);
            }
            assert!(!r.b.is_open(), "back, and back to the game");
        });
    }

    #[test]
    fn what_was_down_before_does_nothing_and_a_stick_is_a_cross() {
        let (mut h, t) = (Hands::default(), Instant::now());
        let pad = |buttons, left| [PadFrame { id: 3, buttons, left, ..PadFrame::default() }];
        let mut step = |p: &[PadFrame]| h.step(t, p, Confirm::Auto).into_iter().map(|x| x.0).collect::<Vec<_>>();
        assert_eq!(step(&pad(btn::BOTTOM, (0.0, 0.0))), []);
        assert_eq!(step(&pad(0, (0.9, 0.3))), [Press::Right]);
        assert_eq!(step(&pad(0, (0.5, 0.3))), [], "trembling");
        assert_eq!(step(&pad(btn::RIGHT, (0.0, -0.7))), [Press::No, Press::Up]);
        assert_eq!(step(&[]), []);
    }

    #[test]
    fn switched_off_while_open() {
        room(on(), |r| {
            r.key(Key::Call);
            r.b.tell(Tell::Setup(Box::default()));
            assert!(!r.b.is_open() && r.b.wait().is_none());
            r.key(Key::Call);
            assert!(!r.b.is_open());
        });
    }

    #[test]
    fn a_window_the_system_refuses() {
        room(Setup { counter: Some(Corner::TopLeft), ..on() }, |r| {
            r.desk.desk().refuse = true;
            r.live = Some(LIVE);
            r.key(Key::Call);
            r.pass(5000);
            assert_eq!((r.counts(), r.said.len()), ((0, 0, 0, 0), 0));
            assert!(!r.desk.desk().steer);
        });
    }
}
