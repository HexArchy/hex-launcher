//! The named pattern library and the player that steps through a pattern (pure: time comes in as `Instant`s, so it is unit tested).
//! Tuned subtle, like the PS5 system UI: ticks are 12 to 30 ms, nothing in the interface lasts longer than a second.
//! Amplitudes are for "Обычная"; the user's level scales them.

use std::time::{Duration, Instant};

const fn s(ms: u16, strong: u8, weak: u8) -> Step {
    Step { ms, strong, weak }
}

macro_rules! steps {
    ($($x:expr),* $(,)?) => {{
        const A: &[Step] = &[$($x),*];
        A
    }};
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pattern {
    Focus,
    Edge,
    Select,
    Back,
    Open,
    Launch,
    Error,
    Trophy,
    Preview,
}

impl Pattern {
    pub fn parse(s: &str) -> Option<Pattern> {
        Some(match s {
            "focus" => Pattern::Focus,
            "edge" => Pattern::Edge,
            "select" => Pattern::Select,
            "back" => Pattern::Back,
            "open" => Pattern::Open,
            "launch" => Pattern::Launch,
            "error" => Pattern::Error,
            "trophy" => Pattern::Trophy,
            "preview" => Pattern::Preview,
            _ => return None,
        })
    }

    /// A pattern replaces the one that plays now when its priority is the same or higher.
    pub fn priority(self) -> u8 {
        match self {
            Pattern::Focus => 0,
            Pattern::Edge | Pattern::Back => 1,
            Pattern::Select | Pattern::Open => 2,
            Pattern::Launch | Pattern::Error | Pattern::Trophy | Pattern::Preview => 3,
        }
    }

    /// Minimum gap between two starts of the same pattern (holding a direction must not buzz).
    pub fn min_gap(self) -> Duration {
        Duration::from_millis(match self {
            Pattern::Focus => 150,
            Pattern::Edge => 280,
            Pattern::Back | Pattern::Select => 70,
            _ => 120,
        })
    }

    /// Steps of the pattern: (duration ms, strong = low-frequency motor, weak = high-frequency motor), 0..=255.
    pub fn steps(self) -> &'static [Step] {
        match self {
            // a tiny tick
            Pattern::Focus => steps![s(14, 45, 120)],
            // a soft bump against the end of a row or page
            Pattern::Edge => steps![s(28, 110, 50), s(30, 0, 0), s(18, 60, 35)],
            // a crisp click
            Pattern::Select => steps![s(20, 70, 210)],
            // lighter than select
            Pattern::Back => steps![s(16, 45, 140)],
            // a slow swell (opening a game page)
            Pattern::Open => steps![s(40, 35, 30), s(40, 60, 35), s(50, 100, 45), s(50, 130, 55), s(40, 80, 40), s(30, 35, 30)],
            // a rising pulse (Play)
            Pattern::Launch => steps![s(60, 40, 35), s(60, 80, 40), s(60, 120, 70), s(70, 170, 120), s(90, 220, 180), s(25, 0, 0), s(40, 90, 60)],
            // a double tap
            Pattern::Error => steps![s(32, 150, 90), s(70, 0, 0), s(32, 150, 90)],
            // a celebration: three growing pulses and a swell
            Pattern::Trophy => steps![
                s(40, 80, 120),
                s(60, 0, 0),
                s(45, 110, 150),
                s(60, 0, 0),
                s(50, 150, 190),
                s(90, 0, 0),
                s(60, 60, 35),
                s(60, 110, 50),
                s(70, 170, 80),
                s(70, 200, 110),
                s(60, 120, 60),
                s(40, 40, 35),
            ],
            // the settings preview: a click, a pause, a short swell
            Pattern::Preview => steps![s(22, 70, 210), s(140, 0, 0), s(45, 40, 35), s(45, 90, 40), s(55, 140, 60), s(45, 80, 40)],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub ms: u16,
    pub strong: u8,
    pub weak: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Off,
    Soft,
    Normal,
    Strong,
}

impl Level {
    pub fn parse(s: &str) -> Level {
        match s {
            "off" => Level::Off,
            "normal" => Level::Normal,
            "strong" => Level::Strong,
            _ => Level::Soft,
        }
    }

    /// Percent of the "Обычная" amplitudes.
    fn percent(self) -> u32 {
        match self {
            Level::Off => 0,
            Level::Soft => 60,
            Level::Normal => 100,
            Level::Strong => 165,
        }
    }

    /// Motors do not turn below a certain drive: a value that low is dropped instead of whining.
    pub fn scale(self, v: u8) -> u8 {
        let x = (v as u32 * self.percent() / 100).min(255) as u8;
        if x < 18 {
            0
        } else {
            x
        }
    }
}

/// Plays one pattern: `start`, then call `poll(now)` when `next_wake` says. A new rumble value is given only when it changes.
#[derive(Debug)]
pub struct Player {
    pattern: Option<Pattern>,
    level: Level,
    idx: usize,
    step_start: Instant,
    last_out: (u8, u8),
}

/// What a `poll` / `start` wants done now.
#[derive(Debug, PartialEq, Eq)]
pub struct Tick {
    pub rumble: Option<(u8, u8)>,
    pub next_wake: Option<Instant>,
}

impl Player {
    pub fn new() -> Self {
        Player { pattern: None, level: Level::Soft, idx: 0, step_start: Instant::now(), last_out: (0, 0) }
    }

    pub fn playing(&self) -> Option<Pattern> {
        self.pattern
    }

    pub fn start(&mut self, p: Pattern, level: Level, now: Instant) -> Tick {
        self.pattern = Some(p);
        self.level = level;
        self.idx = 0;
        self.step_start = now;
        self.poll(now)
    }

    pub fn stop(&mut self) -> Tick {
        self.pattern = None;
        Tick { rumble: self.change((0, 0)), next_wake: None }
    }

    fn change(&mut self, to: (u8, u8)) -> Option<(u8, u8)> {
        if to == self.last_out {
            None
        } else {
            self.last_out = to;
            Some(to)
        }
    }

    pub fn poll(&mut self, now: Instant) -> Tick {
        let Some(p) = self.pattern else { return Tick { rumble: None, next_wake: None } };
        let steps = p.steps();
        // steps that are already over are skipped (a late wake-up never replays them)
        while self.idx < steps.len() {
            let end = self.step_start + Duration::from_millis(steps[self.idx].ms as u64);
            if end > now {
                break;
            }
            self.step_start = end;
            self.idx += 1;
        }
        if self.idx >= steps.len() {
            self.pattern = None;
            return Tick { rumble: self.change((0, 0)), next_wake: None };
        }
        let st = steps[self.idx];
        let out = self.change((self.level.scale(st.strong), self.level.scale(st.weak)));
        Tick { rumble: out, next_wake: Some(self.step_start + Duration::from_millis(st.ms as u64)) }
    }
}

impl Default for Player {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_parses_and_every_pattern_is_short() {
        for n in ["focus", "edge", "select", "back", "open", "launch", "error", "trophy", "preview"] {
            let p = Pattern::parse(n).unwrap();
            let total: u32 = p.steps().iter().map(|s| s.ms as u32).sum();
            assert!(total > 0 && total <= 900, "{n} lasts {total} ms");
        }
        assert!(Pattern::parse("nope").is_none());
    }

    #[test]
    fn every_step_drives_both_motors_even_on_soft() {
        for n in ["focus", "edge", "select", "back", "open", "launch", "error", "trophy", "preview"] {
            for s in Pattern::parse(n).unwrap().steps() {
                if s.strong == 0 && s.weak == 0 {
                    continue; // a pause between pulses
                }
                let (l, r) = (Level::Soft.scale(s.strong), Level::Soft.scale(s.weak));
                assert!(l > 0 && r > 0, "{n}: step {s:?} drives only one motor on Soft");
            }
        }
    }

    #[test]
    fn levels_scale_and_drop_the_whisper() {
        assert_eq!(Level::Normal.scale(120), 120);
        assert_eq!(Level::Soft.scale(100), 60);
        assert_eq!(Level::Strong.scale(200), 255);
        assert_eq!(Level::Soft.scale(20), 0, "too weak for the motors");
        assert_eq!(Level::Off.scale(255), 0);
        assert_eq!(Level::parse("garbage"), Level::Soft);
    }

    #[test]
    fn player_walks_the_steps_and_ends_in_silence() {
        let t0 = Instant::now();
        let mut pl = Player::new();
        let tk = pl.start(Pattern::Error, Level::Normal, t0);
        assert_eq!(tk.rumble, Some((150, 90)));
        assert_eq!(tk.next_wake, Some(t0 + Duration::from_millis(32)));
        let tk = pl.poll(t0 + Duration::from_millis(33));
        assert_eq!(tk.rumble, Some((0, 0)));
        let tk = pl.poll(t0 + Duration::from_millis(103));
        assert_eq!(tk.rumble, Some((150, 90)));
        let tk = pl.poll(t0 + Duration::from_millis(140));
        assert_eq!(tk, Tick { rumble: Some((0, 0)), next_wake: None });
        assert_eq!(pl.playing(), None);
        // nothing left: polling again is silent
        assert_eq!(pl.poll(t0 + Duration::from_secs(1)), Tick { rumble: None, next_wake: None });
    }

    #[test]
    fn a_late_wake_skips_over_finished_steps() {
        let t0 = Instant::now();
        let mut pl = Player::new();
        pl.start(Pattern::Error, Level::Normal, t0);
        let tk = pl.poll(t0 + Duration::from_millis(110)); // inside the second tap
        assert_eq!(tk.rumble, None, "the pad is already at this value");
        assert_eq!(tk.next_wake, Some(t0 + Duration::from_millis(134)));
    }

    #[test]
    fn stop_silences_once() {
        let t0 = Instant::now();
        let mut pl = Player::new();
        pl.start(Pattern::Select, Level::Normal, t0);
        assert_eq!(pl.stop().rumble, Some((0, 0)));
        assert_eq!(pl.stop().rumble, None);
    }

    #[test]
    fn priorities_order_the_interruptions() {
        assert!(Pattern::Launch.priority() > Pattern::Select.priority());
        assert!(Pattern::Select.priority() > Pattern::Focus.priority());
    }
}
