//! The numbers out of a stream of frames of one game, without keeping the frames.

use crate::{Live, Summary, Why, BACK, EVEN, GAP, IDLE, LONGER, MS, ONE, SEC, SEEN, SHARE_AFTER, WARM};
use std::collections::VecDeque;

/// Fewer frames than this in the last second have no usual length.
const USUAL: usize = 8;
/// This many frames before and after a long one say whether it stands alone.
const SIDE: usize = 5;
/// A screen's queue holds three pictures at most: what is made good within so many frames never got to the eye.
const QUEUE: usize = 3;
/// The card draws up to three frames in between, in no more time than this each. Nothing a game draws itself comes that fast in turn with long ones.
const MADE: usize = 3;
const MADE_IN: u64 = 6 * MS;
/// An uneven pace goes on and on; it is counted in pieces of this length.
const LONGEST: u64 = 2 * SEC;
/// Stutters this close together may be the way into another scene.
const NEAR: u64 = 10 * SEC;
/// More stutters than this within [`NEAR`], and another pace after them: a scene was loaded.
const SOME: u32 = 5;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Numbers {
    pub counted: u64,
    pub frames: u64,
    pub stutters: u32,
    /// What the frames of all stutters took longer than usual.
    pub lost: u64,
    /// The frame length that 99 of 100 frames keep.
    pub slowest: u64,
    /// Frames that came in bursts, a long one and up to three very short ones in turn: the card draws those.
    pub made: u64,
    /// Time in frames of [`IDLE`] and more.
    pub still: u64,
    pub still_frames: u64,
}

/// Frame lengths by how often they came: steps of 10 µs up to 100 ms, of 1 ms above.
struct Lengths(Vec<u32>);

const FINE: u64 = 10;
const FINE_TO: u64 = 100 * MS;
const FINE_STEPS: usize = (FINE_TO / FINE) as usize;

impl Lengths {
    fn new() -> Lengths {
        Lengths(vec![0; FINE_STEPS + ((GAP - FINE_TO) / MS) as usize + 1])
    }
    fn at(dt: u64) -> usize {
        if dt < FINE_TO {
            (dt / FINE) as usize
        } else {
            FINE_STEPS + ((dt.min(GAP) - FINE_TO) / MS) as usize
        }
    }
    fn add(&mut self, dt: u64) {
        let n = &mut self.0[Self::at(dt)];
        *n = n.saturating_add(1);
    }
    fn remove(&mut self, dt: u64) {
        let n = &mut self.0[Self::at(dt)];
        *n = n.saturating_sub(1);
    }
    fn percentile99(&self) -> u64 {
        let all: u64 = self.0.iter().map(|n| u64::from(*n)).sum();
        let want = (all * 99).div_ceil(100);
        let mut seen = 0;
        for (i, n) in self.0.iter().enumerate() {
            seen += u64::from(*n);
            if seen >= want && seen > 0 {
                return if i < FINE_STEPS { i as u64 * FINE + FINE / 2 } else { FINE_TO + (i - FINE_STEPS) as u64 * MS + MS / 2 };
            }
        }
        0
    }
}

/// The frame lengths of the last second, sorted beside their order, so the median costs one look.
#[derive(Default)]
struct Recent {
    order: VecDeque<(u64, u64)>,
    sorted: Vec<u64>,
}

impl Recent {
    /// A menu without a limit draws thousands of frames a second; the median of this many is as good.
    const MOST: usize = 512;

    fn push(&mut self, at: u64, dt: u64) {
        while self.order.len() >= Self::MOST || self.order.front().is_some_and(|(t, _)| at - t > SEC) {
            let Some((_, old)) = self.order.pop_front() else { break };
            if let Ok(i) = self.sorted.binary_search(&old) {
                self.sorted.remove(i);
            }
        }
        self.order.push_back((at, dt));
        let i = self.sorted.partition_point(|x| *x < dt);
        self.sorted.insert(i, dt);
    }
    fn median(&self) -> Option<u64> {
        self.median_of(USUAL)
    }
    fn median_of(&self, least: usize) -> Option<u64> {
        (self.sorted.len() >= least).then(|| self.sorted[self.sorted.len() / 2])
    }
    /// Frames a second, over what is kept.
    fn pace(&self) -> Option<f64> {
        let ((first, dt), (last, _)) = (*self.order.front()?, *self.order.back()?);
        (self.order.len() >= USUAL).then(|| self.order.len() as f64 * SEC as f64 / (last + dt - first) as f64)
    }
    fn clear(&mut self) {
        self.order.clear();
        self.sorted.clear();
    }
}

/// Whether a frame is a jerk beside frames of the length `usual`.
fn is_slow(dt: u64, usual: u64) -> bool {
    dt >= SEEN && 2 * dt >= 3 * usual && dt >= usual + LONGER
}

/// A frame that waits for the ones after it.
#[derive(Clone, Copy)]
struct Frame {
    at: u64,
    dt: u64,
    /// The median of the second before it.
    usual: Option<u64>,
    /// Drawn by the card, or the real one between those.
    made: bool,
    counts: bool,
}

/// A frame that was a jerk.
#[derive(Clone, Copy)]
struct Slow {
    dt: u64,
    over: u64,
}

/// Slow frames less than [`ONE`] apart.
struct Run {
    /// The usual length before it.
    before: u64,
    from: u64,
    last: u64,
    slow: Vec<Slow>,
}

/// Stutters of the last [`NEAR`], not decided yet.
struct Near {
    from: u64,
    before: u64,
    stutters: u32,
    slow: Vec<Slow>,
}

pub struct Meter {
    last: Option<u64>,
    /// Frames until then are looked at, but do not count.
    quiet_until: Option<u64>,
    n: Numbers,
    lengths: Lengths,
    recent: Recent,
    /// The last frames; the one [`SIDE`] before the end is the next to be judged.
    window: VecDeque<Frame>,
    run: Option<Run>,
    near: Option<Near>,
}

impl Default for Meter {
    fn default() -> Self {
        Meter {
            last: None,
            quiet_until: None,
            n: Numbers::default(),
            lengths: Lengths::new(),
            recent: Recent::default(),
            window: VecDeque::with_capacity(2 * SIDE + 2),
            run: None,
            near: None,
        }
    }
}

impl Meter {
    pub fn frame(&mut self, at: u64) {
        let Some(last) = self.last else {
            self.last = Some(at);
            let until = at + if self.quiet_until.is_none() { WARM } else { BACK };
            self.quiet_until = Some(self.quiet_until.unwrap_or(0).max(until));
            return;
        };
        let Some(dt) = at.checked_sub(last).filter(|d| *d > 0) else { return };
        if dt >= GAP {
            // a loading screen that ends in a still picture: its hitches belong to it as well
            self.forget_near();
            self.pause();
            return self.frame(at);
        }
        self.last = Some(at);
        let counts = self.quiet_until.is_none_or(|q| last >= q);
        if counts {
            self.n.counted += dt;
            self.n.frames += 1;
            if dt >= IDLE {
                self.n.still += dt;
                self.n.still_frames += 1;
            }
            self.lengths.add(dt);
        }
        self.window.push_back(Frame { at, dt, usual: self.recent.median(), made: false, counts });
        self.recent.push(at, dt);
        self.find_made();
        if self.window.len() > 2 * SIDE + 1 {
            self.window.pop_front();
        }
        if self.window.len() > SIDE {
            self.judge(self.window.len() - 1 - SIDE);
        }
        if self.near.as_ref().is_some_and(|c| at - c.from >= NEAR) {
            self.close_near();
        }
    }

    /// Three long frames of about one length with the same number of very short ones between them: everything of it was drawn in turn.
    fn find_made(&mut self) {
        let w = &mut self.window;
        let end = w.len() - 1;
        let long = w[end].dt;
        let few = (1..=MADE.min(end)).take_while(|i| w[end - i].dt <= MADE_IN).count();
        let step = few + 1;
        if few == 0 || end < 2 * step {
            return;
        }
        let far = |a: u64, b: u64| 2 * a > 5 * b;
        let alike = |a: u64, b: u64| 2 * a <= 3 * b && 2 * b <= 3 * a;
        let is_one = (end - 2 * step..=end).all(|i| match (end - i) % step {
            0 => alike(w[i].dt, long),
            _ => w[i].dt <= MADE_IN && far(long, w[i].dt),
        });
        if is_one {
            for f in w.range_mut(end - 2 * step..).filter(|f| !f.made) {
                f.made = true;
                self.n.made += u64::from(f.counts);
            }
        }
    }

    fn judge(&mut self, i: usize) {
        let f = self.window[i];
        if self.run.as_ref().is_some_and(|r| f.at - r.last >= ONE || f.at - r.from >= LONGEST) {
            self.close_run(f.at);
        }
        let Some(before) = f.usual.filter(|u| f.counts && !f.made && is_slow(f.dt, *u)) else { return };
        let side = |a: usize, b: usize| {
            let mut d: Vec<u64> = self.window.range(a..b).map(|f| f.dt).collect();
            d.sort_unstable();
            d.get(d.len() / 2).copied().unwrap_or(0)
        };
        // a slower stretch is a slower stretch, not a row of jerks, as long as it still moves
        let usual = before.max(side(i.saturating_sub(SIDE), i).max(side(i + 1, i + 1 + SIDE)).min(EVEN));
        if !is_slow(f.dt, usual) || self.is_made_good(i, usual) {
            return;
        }
        let r = self.run.get_or_insert_with(|| Run { before, from: f.at, last: f.at, slow: Vec::new() });
        r.last = f.at;
        r.slow.push(Slow { dt: f.dt, over: f.dt - usual });
    }

    /// Together with the frames beside it the long one kept the beat: the queue in front of the screen took it.
    fn is_made_good(&self, i: usize, usual: u64) -> bool {
        self.window[i].dt <= QUEUE as u64 * usual
            && (0..=QUEUE.min(i)).any(|a| {
                (1..=QUEUE - a).chain((a > 0).then_some(0)).any(|b| {
                    let n = (a + b + 1) as u64;
                    self.window.range(i - a..=i + b).map(|f| f.dt).sum::<u64>() <= n * usual + usual / 4
                })
            })
    }

    /// The game is out of sight, or no frame came for long: the time until the next frame belongs to nothing.
    pub fn pause(&mut self) {
        // what froze right before loading or leaving belongs to it
        self.run = None;
        self.close_near();
        self.last = None;
        self.window.clear();
        self.recent.clear();
    }

    fn close_run(&mut self, at: u64) {
        let Some(mut r) = self.run.take() else { return };
        // the game goes on at the length of these frames: a new pace, and only what is long beside that was a jerk
        if let Some(after) = self.recent.median_of(3) {
            r.slow.retain(|s| is_slow(s.dt, after));
        }
        if r.slow.is_empty() {
            return;
        }
        let c = self.near.get_or_insert_with(|| Near { from: at, before: r.before, stutters: 0, slow: Vec::new() });
        c.stutters += 1;
        c.slow.extend(r.slow);
    }

    fn close_near(&mut self) {
        let other = |c: &Near| self.recent.median().is_some_and(|m| 4 * m > 5 * c.before || 5 * m < 4 * c.before);
        if self.near.as_ref().is_some_and(|c| c.stutters > SOME && other(c)) {
            return self.forget_near();
        }
        let Some(c) = self.near.take() else { return };
        self.n.stutters += c.stutters;
        self.n.lost += c.slow.iter().map(|s| s.over).sum::<u64>();
    }

    /// Something was loaded in between: these frames say nothing about playing.
    fn forget_near(&mut self) {
        let Some(c) = self.near.take() else { return };
        for s in c.slow {
            self.lengths.remove(s.dt);
            self.n.counted -= s.dt;
            if s.dt >= IDLE {
                self.n.still -= s.dt;
                self.n.still_frames -= 1;
            }
            self.n.frames -= 1;
        }
    }

    /// None: no frames right now, or too many of them are drawn in between by the graphics card.
    pub fn live(&self) -> Option<Live> {
        let (n, fps) = (&self.n, self.recent.pace().filter(|_| self.last.is_some())?);
        let word = Summary::of(n);
        if word.why == Some(Why::Generated) {
            return None;
        }
        // stutters that may still turn out to be a new scene are not told yet
        let lost = (n.counted >= SHARE_AFTER).then(|| (n.lost as f64 / n.counted as f64).min(1.0));
        // the same rules as after the game: the line on its page must not say something else
        Some(Live { fps, lost, word: word.word })
    }

    pub fn finish(mut self) -> Numbers {
        self.pause();
        self.n.slowest = self.lengths.percentile99();
        self.n
    }
}
