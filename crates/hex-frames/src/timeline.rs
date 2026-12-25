//! Puts together what comes from two sides: frames, told by the system with a delay, and looks at the window in front, made on time.

use crate::{Live, Meter, Summary, Why, SEC};
use std::collections::{HashMap, VecDeque};

/// The system hands events over about once a second; a stretch is judged when nothing of it can be on its way any more.
const LATE: u64 = 2 * SEC + SEC / 2;
/// Looks further apart than this: the helper, or the whole computer, stood still.
const STILL: u64 = 5 * SEC;
/// More frames than a stretch can hold: nothing real.
const MOST: usize = 200_000;
/// In front this long without one frame: this game cannot be seen this way.
const SILENT: u64 = 60 * SEC;

/// Which part of the system told of a frame, the most reliable one first. One frame may be told by two of them; only one is counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Api {
    Dxgi,
    DxgiPlanes,
    D3d9,
    /// The graphics part of the system core: Vulkan and OpenGL.
    Kernel,
}

/// One frame handed to the system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Present {
    pub at: u64,
    pub pid: u32,
    pub api: Api,
    /// The picture it belongs to; a game may have more than one.
    pub chain: u64,
}

#[derive(Default)]
pub struct Timeline {
    meter: Meter,
    frames: VecDeque<Present>,
    looks: VecDeque<(u64, Option<u32>)>,
    chain: Option<(Api, u32, u64)>,
    /// How long another picture has been drawn much more often than that one.
    behind: u64,
    front: u64,
    away: u64,
    any: bool,
    generated: bool,
}

impl Timeline {
    pub fn present(&mut self, p: Present) {
        if self.frames.len() < MOST {
            // two threads of a game may be told in the wrong order
            let i = self.frames.iter().rposition(|q| q.at <= p.at).map_or(0, |i| i + 1);
            self.frames.insert(i, p);
        }
    }

    /// A program said itself that it draws frames in between.
    pub fn generated(&mut self) {
        self.generated = true;
    }

    /// Now, `front` = the process of the game whose window is in front.
    pub fn look(&mut self, at: u64, front: Option<u32>) {
        if self.looks.back().is_some_and(|(t, _)| at <= *t) {
            return;
        }
        self.looks.push_back((at, front));
        self.settle(at.saturating_sub(LATE));
    }

    /// In front for a while, and not one frame came.
    pub fn is_silent(&self, after: u64) -> bool {
        !self.any && self.front >= after
    }

    /// How it runs, as of two or three seconds ago.
    pub fn live(&self) -> Option<Live> {
        self.meter.live().filter(|_| !self.generated)
    }

    fn settle(&mut self, until: u64) {
        while self.looks.len() >= 2 && self.looks[1].0 <= until {
            let (Some((from, a)), (to, b)) = (self.looks.pop_front(), self.looks[0]) else { return };
            // in front at both ends, or it does not count: somebody may have switched in between
            let front = a.filter(|_| a == b && to - from <= STILL);
            self.stretch(to, front, to - from);
        }
    }

    fn stretch(&mut self, to: u64, front: Option<u32>, length: u64) {
        let n = self.frames.partition_point(|p| p.at <= to);
        let mine: Vec<Present> = self.frames.drain(..n).collect();
        let Some(pid) = front else {
            self.away += length;
            self.meter.pause();
            return;
        };
        self.front += length;
        // of the process whose window it is, or, when that one draws nothing, of another one of the game
        let own = mine.iter().any(|p| p.pid == pid);
        let mut by: HashMap<(Api, u32, u64), usize> = HashMap::new();
        for p in mine.iter().filter(|p| !own || p.pid == pid) {
            *by.entry((p.api, p.pid, p.chain)).or_default() += 1;
        }
        let Some(best) = by.iter().min_by_key(|(k, n)| (k.0, std::cmp::Reverse(**n), k.1, k.2)).map(|(k, _)| *k) else { return };
        self.any = true;
        // the same picture as before: one that stands still for a moment is a freeze, not another picture. It changes when the system has a
        // better source, or another one goes on without it
        let has = |c| by.get(&c).copied().unwrap_or(0);
        let pick = match self.chain {
            Some(c) if c.0 <= best.0 => {
                self.behind = if 2 * has(c) < has(best) { self.behind + length } else { 0 };
                if self.behind < if has(c) == 0 { SEC } else { 3 * SEC } {
                    c
                } else {
                    best
                }
            }
            _ => best,
        };
        if pick == best {
            self.behind = 0;
        }
        if self.chain.replace(pick).is_some_and(|c| c != pick) {
            self.meter.pause();
        }
        mine.iter().filter(|p| (p.api, p.pid, p.chain) == pick).for_each(|p| self.meter.frame(p.at));
    }

    /// `lost`: events the system had to throw away.
    pub fn finish(mut self, lost: bool) -> Summary {
        self.settle(u64::MAX);
        let n = self.meter.finish();
        let s = Summary::of(&n);
        let why = if self.generated || s.why == Some(Why::Generated) {
            Why::Generated
        } else if lost {
            Why::Lost
        } else if !self.any && self.front >= SILENT {
            Why::NoFrames
        } else if s.why == Some(Why::Short) && self.away > self.front {
            Why::Away
        } else {
            return s;
        };
        Summary::unknown(why, s.secs)
    }
}
