//! Games somebody would call smooth, with everything that happens around them: none of them may be called stuttering. And beside each
//! rule that forgives something a game that does stutter, so that the rule does not forgive too much.
//!
//! The kinds of traces follow what Stuttometer (<https://github.com/xdr0p/stuttometer>, GPL-3.0-only) is tested with; the frames are made here.

use hex_frames::{Api, Meter, Present, Summary, Timeline, Why, Word};

const S: u64 = 1_000_000;

/// The same "random" numbers on every run, 0 to 1.
struct Dice(u64);
impl Dice {
    fn roll(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

struct Game {
    at: u64,
    m: Meter,
    dice: Dice,
}

impl Game {
    fn new() -> Game {
        let mut g = Game { at: 5 * S, m: Meter::default(), dice: Dice(0x9E37_79B9_7F4A_7C15) };
        g.m.frame(g.at);
        g
    }
    fn frame(&mut self, ms: f64) -> &mut Game {
        self.at += (ms * 1000.0) as u64;
        self.m.frame(self.at);
        self
    }
    fn frames(&mut self, all: &[f64]) -> &mut Game {
        all.iter().for_each(|ms| {
            self.frame(*ms);
        });
        self
    }
    /// `secs` of frames of `ms`, up to a tenth longer or shorter.
    fn play(&mut self, ms: f64, secs: f64) -> &mut Game {
        let end = self.at + (secs * S as f64) as u64;
        while self.at < end {
            let by = 0.9 + 0.2 * self.dice.roll();
            self.frame(ms * by);
        }
        self
    }
    fn end(self) -> Summary {
        Summary::of(&self.m.finish())
    }
}

/// `what` every `every` seconds of a game at `ms`, for eleven minutes.
fn with(ms: f64, every: f64, what: &[f64]) -> Summary {
    let mut g = Game::new();
    g.play(ms, 35.0);
    for _ in 0..(660.0 / every) as u32 {
        g.play(ms, every).frames(what);
    }
    g.play(ms, 12.0);
    g.end()
}

#[track_caller]
fn smooth(name: &str, s: &Summary) {
    assert_eq!(s.word, Some(Word::Smooth), "{name}: {s:?}");
}
#[track_caller]
fn stutters(name: &str, s: &Summary) {
    assert!(matches!(s.word, Some(Word::Sometimes | Word::Often)), "{name}: {s:?}");
}

#[test]
fn one_missed_picture_now_and_then_is_smooth() {
    smooth("60, one picture missed every 30 s", &with(16.667, 30.0, &[33.333]));
    smooth("120, the same", &with(8.333, 20.0, &[16.667]));
    stutters("60, one missed every 3 s", &with(16.667, 3.0, &[33.333]));
}

#[test]
fn a_fast_game_on_any_screen() {
    // twelve milliseconds are more than ten usual frames here, and still 80 pictures a second
    smooth("900 with frames of 12 ms", &with(1.1, 2.0, &[12.0]));
    smooth("400 with frames of 14 ms", &with(2.5, 2.0, &[14.0]));
    stutters("400 with frames of 45 ms", &with(2.5, 5.0, &[45.0]));
}

#[test]
fn a_late_frame_the_next_ones_make_good() {
    smooth("60, a queue that takes it", &with(16.667, 2.0, &[29.0, 4.4]));
    smooth("30, a limiter that finds its beat again", &with(33.333, 4.0, &[50.0, 16.667]));
    smooth("60, made good over three frames", &with(16.667, 2.0, &[34.0, 10.0, 10.0, 13.0]));
    stutters("60, four pictures missed", &with(16.667, 5.0, &[83.0, 3.0, 3.0]));
    stutters("60, not made good", &with(16.667, 3.0, &[33.333, 16.667]));
}

#[test]
fn a_slower_moment_is_no_jerk() {
    let dip = vec![22.0; 18];
    smooth("120, looks at a town for 0.4 s", &with(8.333, 6.0, &dip));
    smooth("60, a picture in two for 0.3 s", &with(16.667, 6.0, &[33.333; 9]));
    stutters("60, down to 12 for half a second", &with(16.667, 6.0, &[83.0; 6]));
}

#[test]
fn a_menu_without_a_limit() {
    let mut g = Game::new();
    g.play(16.667, 40.0);
    for _ in 0..40 {
        // the menu, a short black picture, the game again
        g.play(0.7, 5.0).frames(&[180.0]).play(16.667, 15.0);
    }
    let s = g.end();
    assert_eq!(s.stutters, 40, "only the black pictures: {s:?}");
    assert!(s.lost < 0.0125, "and nothing of the frames after them: {s:?}");
    let mut g = Game::new();
    g.play(16.667, 40.0);
    for _ in 0..60 {
        g.play(0.7, 5.0).play(16.667, 10.0);
    }
    smooth("in and out of a menu", &g.end());
}

#[test]
fn a_freeze_of_a_second_is_loading() {
    smooth("a door every two minutes", &with(16.667, 120.0, &[1500.0]));
    // the hitches of a loading screen that ends in a long still picture
    let mut load = vec![16.667; 400];
    (0..400).step_by(60).for_each(|i| load[i] = 300.0);
    load.push(2600.0);
    smooth("a loading screen every minute", &with(16.667, 60.0, &load));
}

#[test]
fn once_or_twice_an_evening_is_smooth() {
    smooth("saves twice", &with(16.667, 300.0, &[700.0]));
    let s = with(16.667, 120.0, &[800.0]);
    assert_ne!(s.word, Some(Word::Often), "five in eleven minutes: {s:?}");
    stutters("the same", &s);
}

#[test]
fn a_program_that_draws_only_what_changed() {
    // Ren'Py: five pictures a second while nobody does anything, sixty while a picture comes in
    let mut g = Game::new();
    for _ in 0..200 {
        g.play(16.667, 1.5).play(200.0, 4.0);
    }
    let s = g.end();
    assert!(!matches!(s.word, Some(Word::Sometimes | Word::Often)), "{s:?}");
    // others draw nothing at all until something moves
    let mut g = Game::new();
    for i in 0..1200 {
        g.play(16.667, 0.4).frame(f64::from(150 + i * 37 % 700));
    }
    let s = g.end();
    assert!(!matches!(s.word, Some(Word::Sometimes | Word::Often)), "{s:?}");
}

#[test]
fn frames_drawn_in_between() {
    // three of four are drawn by the card and all four are shown at once
    let burst = |real: f64, made: usize| {
        let mut g = Game::new();
        while g.at < 700 * S {
            g.frames(&vec![1.2; made]).frame(real - 1.2 * made as f64);
        }
        g.end()
    };
    for made in 1..=3 {
        assert_eq!(burst(30.0, made).why, Some(Why::Generated), "{made} in between");
    }
    // switched on in the middle of the evening
    let mut g = Game::new();
    g.play(16.667, 500.0);
    while g.at < 800 * S {
        g.frames(&[2.0, 30.0]);
    }
    assert_eq!(g.end().why, Some(Why::Generated));
}

#[test]
fn an_uneven_pace_is_called_one_and_not_a_drawn_one() {
    // 45 on a screen of 60 that waits: two short, one long, all the time
    let mut g = Game::new();
    while g.at < 700 * S {
        g.frames(&[16.667, 16.667, 33.333]);
    }
    stutters("45 on 60", &g.end());
    // 30 with every second picture late
    let mut g = Game::new();
    while g.at < 700 * S {
        g.frames(&[16.667, 50.0]);
    }
    assert_ne!(g.end().why, Some(Why::Generated), "nobody drew a frame in between here");
}

#[test]
fn a_shader_storm_is_still_one() {
    let mut g = Game::new();
    g.play(11.0, 60.0);
    for i in 0..400 {
        let storm = [f64::from(40 + i * 53 % 160), 11.0, 30.0, 11.0, 11.0, f64::from(60 + i * 31 % 90)];
        g.frames(&storm).play(11.0, 1.2);
    }
    let s = g.end();
    assert_eq!(s.word, Some(Word::Often), "{s:?}");
}

#[test]
fn a_variable_screen_with_a_wandering_and_noisy_game() {
    let mut g = Game::new();
    let mut slow = 0.0f64;
    while g.at < 700 * S {
        slow += 0.004;
        let ms = 14.0 + 5.0 * slow.sin();
        // two dice: small differences often, larger ones seldom
        let noise = 0.8 + 0.2 * (g.dice.roll() + g.dice.roll());
        g.frame(ms * noise);
    }
    smooth("48 to 110 a second", &g.end());
}

#[test]
fn a_cap_is_smooth_wherever_it_stands() {
    for fps in [30.0, 36.0, 40.0, 48.0, 60.0, 90.0, 117.0, 141.0, 237.0] {
        smooth(&format!("cap at {fps}"), &with(1000.0 / fps, 10.0, &[]));
    }
}

/// A game that may draw `cap` pictures a second on a screen that shows them at its own beat only.
fn on_a_screen(cap: f64, hz: f64) -> Summary {
    let mut g = Game::new();
    let (mut n, mut shown) = (0.0, 0.0);
    while g.at < 700 * S {
        n += 1.0;
        let next = (n * hz / cap - 1e-6_f64).ceil();
        let shaky = 0.4 * g.dice.roll() - 0.2;
        g.frame((next - shown) * 1000.0 / hz + shaky);
        shown = next;
    }
    g.end()
}

#[test]
fn a_cap_that_does_not_divide_a_fast_screen() {
    // one refresh more or less is all the difference: 8.3 ms at 120, 7 ms at 144
    for (hz, caps) in [(120.0, [40.0, 45.0, 50.0, 70.0]), (144.0, [40.0, 50.0, 60.0, 90.0])] {
        for cap in caps {
            smooth(&format!("{cap} on {hz}"), &on_a_screen(cap, hz));
        }
    }
    stutters("50 on 60", &on_a_screen(50.0, 60.0));
}

#[test]
fn a_pc_that_is_too_weak_does_not_draw_on_demand() {
    for ms in [90.0, 110.0] {
        let mut g = Game::new();
        while g.at < 900 * S {
            let by = 0.8 + 0.4 * g.dice.roll();
            g.frame(ms * by);
        }
        let s = g.end();
        assert_eq!((s.word, s.why), (Some(Word::Slow), None), "around {ms} ms: {s:?}");
    }
}

#[test]
fn a_whole_evening_with_everything_in_it() {
    let mut t = Timeline::default();
    let (mut now, mut at, mut dice) = (100 * S, 100 * S, Dice(0x5DEE_CE66_D1CE_4E5B));
    // for `secs`: a frame of so many ms, seen or behind another window
    let mut go = |secs: f64, front: bool, ms: f64| {
        let end = now + (secs * S as f64) as u64;
        while now < end {
            now += S / 4;
            loop {
                let next = at + (ms * 1000.0 * (0.92 + 0.16 * dice.roll())) as u64;
                if next > now {
                    break;
                }
                at = next;
                t.present(Present { at, pid: 7, api: Api::Dxgi, chain: 1 });
            }
            t.look(now, front.then_some(7));
        }
    };
    go(40.0, true, 1.3); // the first menu, without a limit
    for round in 0..30 {
        go(1.0, true, 900.0); // a door
        go(5.0, true, 33.333); // a loading screen
        go(4.0, true, 3000.0);
        go(25.0, true, 11.111);
        go(4.0, true, 17.0); // a town
        go(30.0, true, 11.111);
        if round % 3 == 0 {
            // to another window and back: the picture stands still on the way, and the game draws less behind it
            go(0.75, true, 700.0);
            go(20.0, false, 100.0);
            go(1.0, true, 600.0);
        }
        go(20.0, true, 16.667); // a scene that was filmed
        go(6.0, true, 0.9); // the menu
    }
    let s = t.finish(false);
    smooth("an evening", &s);
    assert!(s.stutters <= 2 && s.secs > 40 * 60, "{s:?}");
}

/// The helper beside a computer that is fully busy: events reach it `late` µs after they happened.
fn told_late(late: u64) -> Summary {
    let mut t = Timeline::default();
    let (mut now, mut told, step) = (100 * S, 100 * S, 16_667);
    // now and then everything is held back for a while, then comes at once
    while now < 900 * S {
        now += S / 4;
        let held = now % (60 * S) < 8 * S;
        let until = now.saturating_sub(if held { late } else { S });
        while told + step <= until {
            told += step;
            t.present(Present { at: told, pid: 7, api: Api::Dxgi, chain: 1 });
        }
        t.look(now, Some(7));
    }
    t.finish(false)
}

#[test]
fn frames_told_late_are_not_frames_shown_late() {
    for late in [S, 2 * S, 4 * S, 7 * S] {
        let s = told_late(late);
        assert_eq!((s.word, s.stutters), (Some(Word::Smooth), 0), "told {} s late: {s:?}", late / S);
    }
}

#[test]
fn a_freeze_is_seen_although_a_second_picture_was_there_first_and_goes_on() {
    let mut t = Timeline::default();
    let (mut now, mut game, mut other) = (100 * S, 105 * S, 100 * S);
    while now < 900 * S {
        now += S / 4;
        loop {
            let next = game + if game % (20 * S) < 16_667 { 700_000 } else { 16_667 };
            if next > now {
                break;
            }
            game = next;
            t.present(Present { at: game, pid: 7, api: Api::Dxgi, chain: 1 });
        }
        while other + 50_000 <= now {
            other += 50_000;
            t.present(Present { at: other, pid: 7, api: Api::Dxgi, chain: 2 });
        }
        t.look(now, Some(7));
    }
    let s = t.finish(false);
    assert!((30..=40).contains(&s.stutters), "{s:?}");
}
