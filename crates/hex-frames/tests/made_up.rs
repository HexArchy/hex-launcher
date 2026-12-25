//! Made-up games: what a person would say about them is known, so the words and numbers must match.

use hex_frames::{Api, Meter, Present, Summary, Timeline, Why, Word};

const S: u64 = 1_000_000;

/// Frames of `ms` each for `secs`.
struct Game {
    at: u64,
    m: Meter,
}

impl Game {
    fn new() -> Game {
        let mut g = Game { at: 5 * S, m: Meter::default() };
        g.m.frame(g.at);
        g
    }
    fn frame(&mut self, ms: f64) {
        self.at += (ms * 1000.0) as u64;
        self.m.frame(self.at);
    }
    fn play(&mut self, ms: f64, secs: u64) -> &mut Game {
        let end = self.at + secs * S;
        while self.at < end {
            self.frame(ms);
        }
        self
    }
    fn end(self) -> Summary {
        Summary::of(&self.m.finish())
    }
}

fn near(a: f64, b: f64, by: f64) -> bool {
    (a - b).abs() <= by
}

#[test]
fn a_steady_game_is_smooth_at_any_pace() {
    for ms in [2.0, 4.17, 6.94, 16.67, 25.0, 33.33] {
        let mut g = Game::new();
        g.play(ms, 700);
        let s = g.end();
        assert_eq!((s.word, s.stutters, s.why), (Some(Word::Smooth), 0, None), "{ms}");
        assert!(near(s.fps.unwrap(), 1000.0 / ms, 0.2), "{ms}: {s:?}");
        assert!(near(s.low.unwrap(), 1000.0 / ms, 1000.0 / ms * 0.01), "{ms}: {s:?}");
        assert!((669..=671).contains(&s.secs), "the first 30 s are left out: {s:?}");
    }
    let mut g = Game::new();
    g.play(50.0, 700);
    assert_eq!(g.end().word, Some(Word::Slow), "even, but nobody calls 20 a second smooth");
}

#[test]
fn while_it_runs_the_numbers_come_one_after_the_other() {
    let mut g = Game::new();
    assert_eq!(g.m.live(), None);
    g.play(10.0, 20);
    let l = g.m.live().unwrap();
    assert!(near(l.fps, 100.0, 1.0) && l.lost.is_none() && l.word.is_none(), "{l:?}");
    g.play(10.0, 60);
    let l = g.m.live().unwrap();
    assert!(near(l.lost.unwrap(), 0.0, 1e-9) && l.word.is_none(), "{l:?}");
    g.play(20.0, 600);
    let l = g.m.live().unwrap();
    assert!(near(l.fps, 50.0, 1.0), "of the last second, not of all: {l:?}");
    assert_eq!(l.word, Some(Word::Smooth));
    for _ in 0..60 {
        g.play(10.0, 5);
        g.frame(400.0);
    }
    let l = g.m.live().unwrap();
    let end = Summary::of(&g.m.finish());
    assert_eq!((l.word, near(l.lost.unwrap() * 100.0, end.lost * 100.0, 0.6)), (end.word, true), "{l:?} {end:?}");
}

#[test]
fn stutters_are_counted_and_their_time_is_summed() {
    let mut g = Game::new();
    g.play(10.0, 40);
    for _ in 0..60 {
        g.play(10.0, 10);
        g.frame(100.0);
    }
    g.play(10.0, 1);
    let s = g.end();
    assert_eq!((s.stutters, s.word), (60, Some(Word::Sometimes)));
    assert!(near(s.lost, 0.0088, 0.0002), "60 times 90 ms more than usual: {s:?}");
    assert!(near(s.low.unwrap(), 100.0, 0.6), "one frame in a thousand is not the slowest hundredth: {s:?}");

    // the same evening with twice as long freezes
    let mut g = Game::new();
    g.play(10.0, 40);
    for _ in 0..60 {
        g.play(10.0, 10);
        g.frame(200.0);
    }
    g.play(10.0, 1);
    assert_eq!(g.end().word, Some(Word::Often));
}

#[test]
fn what_is_close_together_is_one_stutter() {
    let mut g = Game::new();
    g.play(10.0, 340);
    for ms in [60.0, 10.0, 10.0, 45.0, 10.0, 70.0] {
        g.frame(ms);
    }
    g.play(10.0, 60);
    let s = g.end();
    assert_eq!(s.stutters, 1);
    assert!(near(s.lost * s.secs as f64, 0.145, 0.002), "{s:?}");
}

#[test]
fn a_long_frame_needs_both_the_factor_and_the_milliseconds() {
    // 7 ms more at 144: twice as long, hardly seen. 9 ms more at 30: seen by nobody as a jerk either
    for (usual, long) in [(6.94, 14.0), (33.33, 42.0)] {
        let mut g = Game::new();
        g.play(usual, 340);
        for _ in 0..100 {
            g.frame(long);
            g.play(usual, 1);
        }
        assert_eq!(g.end().stutters, 0, "{usual} -> {long}");
    }
}

#[test]
fn a_new_pace_is_no_stutter() {
    // 120, then a heavier scene at 60, and back, over and over
    let mut g = Game::new();
    for _ in 0..12 {
        g.play(8.33, 40);
        g.play(16.67, 40);
    }
    let s = g.end();
    assert_eq!((s.stutters, s.word), (0, Some(Word::Smooth)), "{s:?}");
    // a variable refresh rate wanders
    let mut g = Game::new();
    for i in 0..60_000 {
        g.frame(10.0 + 4.0 * (f64::from(i) / 300.0).sin());
    }
    assert_eq!(g.end().stutters, 0);
}

#[test]
fn another_scene_with_hitches_on_the_way_is_no_stutter_but_the_same_scene_is() {
    let hitches = |after: f64| {
        let mut g = Game::new();
        g.play(8.0, 400);
        for _ in 0..8 {
            g.frame(120.0);
            for _ in 0..60 {
                g.frame(8.0);
            }
        }
        g.play(after, 60);
        g.end()
    };
    assert_eq!(hitches(14.0).stutters, 0, "a level was loaded");
    assert_eq!(hitches(8.0).stutters, 8, "nothing changed, so it did stutter");
}

#[test]
fn loading_is_not_counted_nor_the_freeze_before_it() {
    let mut g = Game::new();
    g.play(10.0, 330);
    g.frame(900.0);
    g.frame(4000.0);
    g.play(10.0, 60);
    let s = g.end();
    assert_eq!(s.stutters, 0, "{s:?}");
    assert!((356..=359).contains(&s.secs), "{s:?}");
}

#[test]
fn a_short_time_says_nothing_and_names_no_number() {
    let mut g = Game::new();
    g.play(10.0, 320);
    let s = g.end();
    assert_eq!((s.why, s.word, s.fps, s.low), (Some(Why::Short), None, None, None));
    assert_eq!(serde_json::to_value(&s).unwrap(), serde_json::json!({ "secs": 290, "why": "short", "stutters": 0, "lost": 0.0 }));
    assert_eq!(Summary::of(&Meter::default().finish()).why, Some(Why::Short));
}

/// Plays through the timeline the way the helper does: looks four times a second, frames told a second late.
struct Desk {
    t: Timeline,
    now: u64,
    told: Vec<Present>,
}

impl Desk {
    fn new() -> Desk {
        Desk { t: Timeline::default(), now: 100 * S, told: Vec::new() }
    }
    /// `drawn`: who draws, how, with frames of how many µs.
    fn run(&mut self, secs: u64, front: Option<u32>, drawn: &[(u32, Api, u64, u64)]) -> &mut Desk {
        for _ in 0..secs * 4 {
            let from = self.now;
            self.now += S / 4;
            for (pid, api, chain, dt) in drawn {
                self.told.extend((from / dt + 1..=self.now / dt).map(|n| n * dt).map(|at| Present { at, pid: *pid, api: *api, chain: *chain }));
            }
            self.told.sort_by_key(|p| p.at);
            let due = self.told.partition_point(|p| p.at + S <= self.now);
            self.told.drain(..due).for_each(|p| self.t.present(p));
            self.t.look(self.now, front);
        }
        self
    }
    fn end(mut self, lost: bool) -> Summary {
        self.told.drain(..).for_each(|p| self.t.present(p));
        self.t.finish(lost)
    }
}

const GAME: &[(u32, Api, u64, u64)] = &[(7, Api::Dxgi, 1, 20_000)];

#[test]
fn only_the_time_in_front_counts() {
    let mut d = Desk::new();
    d.run(200, Some(7), GAME).run(60, None, &[(7, Api::Dxgi, 1, 100_000)]).run(170, Some(7), GAME);
    let s = d.end(false);
    assert_eq!((s.word, s.stutters), (Some(Word::Smooth), 0), "{s:?}");
    assert!(near(s.fps.unwrap(), 50.0, 0.1) && (334..=338).contains(&s.secs), "{s:?}");

    let mut d = Desk::new();
    d.run(100, Some(7), GAME).run(300, None, GAME);
    assert_eq!(d.end(false).why, Some(Why::Away));
}

#[test]
fn one_frame_told_twice_is_one_and_a_second_picture_does_not_mix_in() {
    let mut d = Desk::new();
    let both = [(7, Api::Dxgi, 1, 20_000), (7, Api::Kernel, 9, 20_000), (7, Api::Dxgi, 2, 50_000), (8, Api::Dxgi, 3, 5_000)];
    d.run(340, Some(7), &both);
    let s = d.end(false);
    assert!(near(s.fps.unwrap(), 50.0, 0.1) && s.stutters == 0, "{s:?}");
}

#[test]
fn a_new_picture_after_a_change_of_resolution_goes_on() {
    let mut d = Desk::new();
    d.run(200, Some(7), GAME).run(150, Some(7), &[(7, Api::Dxgi, 2, 10_000)]);
    let s = d.end(false);
    assert_eq!((s.stutters, s.word), (0, Some(Word::Smooth)));
    assert!((314..=318).contains(&s.secs), "{s:?}");
}

#[test]
fn the_reasons_for_unknown() {
    let mut d = Desk::new();
    d.run(90, Some(7), &[]);
    assert!(d.t.is_silent(20 * S));
    assert_eq!(d.end(false).why, Some(Why::NoFrames));

    let mut d = Desk::new();
    d.run(340, Some(7), GAME);
    assert_eq!(d.end(true).why, Some(Why::Lost), "gaps may be ours");

    let mut d = Desk::new();
    d.run(340, Some(7), GAME).t.generated();
    let s = d.end(false);
    assert_eq!((s.why, s.fps), (Some(Why::Generated), None), "the numbers would be those of the card, not of the game");

    // pairs: a real frame and one drawn in between right after it
    let mut m = Desk::new();
    let mut at = 0;
    for _ in 0..340 * 4 {
        let end = m.now + S / 4;
        while at < end {
            at = at.max(m.now) + 2_000;
            m.told.push(Present { at, pid: 7, api: Api::Dxgi, chain: 1 });
            at += 14_000;
            m.told.push(Present { at, pid: 7, api: Api::Dxgi, chain: 1 });
        }
        m.run_look(end);
    }
    assert_eq!(m.end(false).why, Some(Why::Generated));
}

impl Desk {
    fn run_look(&mut self, end: u64) {
        self.now = end;
        self.told.drain(..).for_each(|p| self.t.present(p));
        self.t.look(end, Some(7));
    }
}

#[test]
fn a_computer_that_slept_and_a_clock_that_stands_still_do_no_harm() {
    let mut d = Desk::new();
    d.run(200, Some(7), GAME);
    d.now += 3600 * S;
    d.run(150, Some(7), GAME);
    let at = d.now;
    d.t.look(at, None);
    d.t.look(5, Some(7));
    let s = d.end(false);
    assert!(s.word == Some(Word::Smooth) && (314..=319).contains(&s.secs), "{s:?}");
}
