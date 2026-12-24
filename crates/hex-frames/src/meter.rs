//! The numbers out of a stream of frames of one game, without keeping the frames.

use crate::{word, Live, BACK, ENOUGH_SECS, GAP, LONGER, MS, ONE, SEC, SHARE_AFTER, WARM};
use std::collections::VecDeque;

/// Fewer frames than this in the last second have no usual length.
const USUAL: usize = 8;
/// Longer runs of slow frames may be a new pace; shorter ones are stutters whatever comes after.
const RUN: usize = 5;
/// Stutters this close together may be the way into another scene.
const NEAR: u64 = 10 * SEC;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Numbers {
    pub counted: u64,
    pub frames: u64,
    pub stutters: u32,
    pub lost: u64,
    /// The frame length that 99 of 100 frames keep.
    pub slowest: u64,
    /// Frames that came in pairs, a short and a long one in turn.
    pub paired: u64,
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
        (self.sorted.len() >= USUAL).then(|| self.sorted[self.sorted.len() / 2])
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

/// Slow frames less than [`ONE`] apart.
struct Run {
    /// The usual length before it.
    before: u64,
    last: u64,
    slow: Vec<u64>,
}

/// Stutters of the last [`NEAR`], not decided yet.
struct Near {
    from: u64,
    before: u64,
    stutters: u32,
    slow: Vec<u64>,
}

pub struct Meter {
    last: Option<u64>,
    /// Frames until then are looked at, but do not count.
    quiet_until: Option<u64>,
    n: Numbers,
    lengths: Lengths,
    recent: Recent,
    run: Option<Run>,
    near: Option<Near>,
    /// The two lengths before, for frames in pairs.
    prev: (u64, u64),
}

impl Default for Meter {
    fn default() -> Self {
        Meter { last: None, quiet_until: None, n: Numbers::default(), lengths: Lengths::new(), recent: Recent::default(), run: None, near: None, prev: (0, 0) }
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
            self.pause();
            return self.frame(at);
        }
        self.last = Some(at);
        if self.quiet_until.is_some_and(|q| last < q) {
            self.recent.push(at, dt);
            return;
        }
        self.n.counted += dt;
        self.n.frames += 1;
        self.lengths.add(dt);
        let (a, b) = self.prev;
        if a > 0 && b > 0 && (2 * a > 5 * b && 2 * dt > 5 * b || 5 * a < 2 * b && 5 * dt < 2 * b) {
            self.n.paired += 1;
        }
        self.prev = (b, dt);
        let usual = self.recent.median();
        self.recent.push(at, dt);
        match usual.filter(|m| 2 * dt >= 3 * m && dt >= m + LONGER) {
            Some(m) => {
                if self.run.as_ref().is_some_and(|r| last.saturating_sub(r.last) >= ONE) {
                    self.close_run(at);
                }
                let r = self.run.get_or_insert_with(|| Run { before: m, last: at, slow: Vec::new() });
                r.last = at;
                r.slow.push(dt);
            }
            None if self.run.as_ref().is_some_and(|r| at - r.last >= ONE) => self.close_run(at),
            None => {}
        }
        if self.near.as_ref().is_some_and(|c| at - c.from >= NEAR) {
            self.close_near();
        }
    }

    /// The game is out of sight, or no frame came for long: the time until the next frame belongs to nothing.
    pub fn pause(&mut self) {
        // what froze right before loading or leaving belongs to it
        self.run = None;
        self.close_near();
        self.last = None;
        self.prev = (0, 0);
        self.recent.clear();
    }

    fn close_run(&mut self, at: u64) {
        let Some(r) = self.run.take() else { return };
        let sum: u64 = r.slow.iter().sum();
        // the game goes on at the length of these frames: a new pace
        if r.slow.len() > RUN && self.recent.median().is_some_and(|m| 4 * m * r.slow.len() as u64 >= 3 * sum) {
            return;
        }
        let c = self.near.get_or_insert_with(|| Near { from: at, before: r.before, stutters: 0, slow: Vec::new() });
        c.stutters += 1;
        c.slow.extend(r.slow);
    }

    fn close_near(&mut self) {
        let Some(c) = self.near.take() else { return };
        let other = self.recent.median().is_some_and(|m| 4 * m > 5 * c.before || 5 * m < 4 * c.before);
        let sum: u64 = c.slow.iter().sum();
        if c.stutters as usize > RUN && other {
            // another scene was loaded in between: these frames say nothing about playing
            c.slow.iter().for_each(|dt| self.lengths.remove(*dt));
            self.n.counted -= sum;
            self.n.frames -= c.slow.len() as u64;
            return;
        }
        self.n.stutters += c.stutters;
        self.n.lost += sum;
    }

    /// None: no frames right now, or half of them are drawn in between by the graphics card.
    pub fn live(&self) -> Option<Live> {
        let (n, fps) = (&self.n, self.recent.pace().filter(|_| self.last.is_some())?);
        if n.paired * 2 > n.frames.max(1) {
            return None;
        }
        // stutters that may still turn out to be a new scene are not told yet
        let lost = (n.counted >= SHARE_AFTER).then(|| (n.lost as f64 / n.counted as f64).min(1.0));
        let all = n.frames as f64 * SEC as f64 / n.counted.max(1) as f64;
        Some(Live { fps, lost, word: lost.filter(|_| n.counted >= ENOUGH_SECS * SEC).map(|l| word(all, l)) })
    }

    pub fn finish(mut self) -> Numbers {
        self.pause();
        self.n.slowest = self.lengths.percentile99();
        self.n
    }
}
