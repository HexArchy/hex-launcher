//! Which of two states of a game's saves came from which, and what to do about it. Pure rules, written down in `docs/SYNC.md`
//! ("Game saves"). No clock is ever compared: a state follows another when it has that one's id in its past.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Ids a state remembers. Two PCs further apart than this are asked about.
pub const MAX_PAST: usize = 1000;
const MAX_OVER: usize = 16;
/// The "content" of a PC whose user chose to go on without saves.
pub const NOTHING: &str = "";

/// An earlier state: its id and how long was played to get to it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step(pub String, pub u64);

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    /// Random and new for every change, so one id never means two contents.
    pub uid: String,
    /// Checksum of all names and contents, [`NOTHING`] for "no saves, on purpose".
    pub hash: String,
    /// Every state this one came from, the newest first.
    #[serde(default)]
    pub past: Vec<Step>,
    /// Played between the last of them and this one.
    #[serde(default)]
    pub secs: u64,
    /// Contents that were not chosen when the user was asked: whoever still has one keeps it as "not chosen".
    #[serde(default)]
    pub over: Vec<String>,
}

fn weave(lists: &[&[Step]]) -> Vec<Step> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    // in turns: cutting the end off then takes the oldest of all, never the newest of one
    for i in 0..lists.iter().map(|l| l.len()).max().unwrap_or(0) {
        for s in lists.iter().filter_map(|l| l.get(i)) {
            if seen.insert(s.0.as_str()) {
                out.push(s.clone());
            }
        }
    }
    out.truncate(MAX_PAST);
    out
}

fn joined(lists: &[&[String]]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for s in lists.iter().flat_map(|l| l.iter()) {
        if !out.contains(s) {
            out.push(s.clone());
        }
    }
    out.truncate(MAX_OVER);
    out
}

impl Line {
    fn step(&self) -> Step {
        Step(self.uid.clone(), self.secs)
    }

    /// `uid` is this state or in its past.
    pub fn knows(&self, uid: &str) -> bool {
        self.uid == uid || self.past.iter().any(|s| s.0 == uid)
    }

    /// This state came from `o`. Two that claim each other are neither (only a broken or forged file does that).
    pub fn follows(&self, o: &Line) -> bool {
        self.uid != o.uid && self.knows(&o.uid) && !o.knows(&self.uid)
    }

    /// The past of a state that comes after all of `from`.
    fn past_of(from: &[&Line]) -> Vec<Step> {
        let own: Vec<Vec<Step>> = from.iter().map(|l| std::iter::once(l.step()).chain(l.past.iter().cloned()).collect()).collect();
        weave(&own.iter().map(Vec::as_slice).collect::<Vec<_>>())
    }

    /// Play time since the two parted.
    pub fn played_since(&self, o: &Line) -> u64 {
        std::iter::once(self.step()).chain(self.past.iter().cloned()).filter(|s| !o.knows(&s.0)).fold(0u64, |n, s| n.saturating_add(s.1))
    }

    /// The same content came about twice: one line from now on, the same one on both PCs.
    fn meet(&mut self, h: &Line) {
        if self.uid != h.uid && self.knows(&h.uid) {
            return; // an older state had this content too
        }
        let both = [&*self, h];
        let (uid, secs) = if self.uid == h.uid || h.uid < self.uid || h.knows(&self.uid) { (h.uid.clone(), h.secs) } else { (self.uid.clone(), self.secs) };
        let mut past = Self::past_of(&both);
        past.retain(|s| s.0 != uid);
        *self = Line { uid, hash: self.hash.clone(), past, secs, over: joined(&[&self.over, &h.over]) };
    }
}

/// What the files here are now. `here`: checksum of the files, `None` when there are none. `taking`: what was being put in place when
/// Hex was cut off. The second value is true for a state nobody else can know yet.
pub fn settle(line: Option<Line>, here: Option<&str>, taking: Option<&Line>, heads: &[Line], secs: u64, uid: &dyn Fn() -> String) -> (Option<Line>, bool) {
    let Some(here) = here else { return (line, false) };
    let mut new = false;
    let mut l = match (line, taking) {
        (Some(l), _) if l.hash == here => l,
        (_, Some(t)) if t.hash == here => t.clone(),
        (l, _) => {
            // equal to an older state of ours is a step back on purpose, not that state
            let equal = heads.iter().find(|h| h.hash == here && !l.as_ref().is_some_and(|l| l.knows(&h.uid)));
            match (equal, l) {
                (Some(h), None) => h.clone(),
                (Some(h), Some(l)) => {
                    let mut past = Line::past_of(&[h, &l]);
                    past.retain(|s| s.0 != h.uid);
                    Line { past, over: joined(&[&h.over, &l.over]), ..h.clone() }
                }
                (None, l) => {
                    new = true;
                    let past = l.iter().collect::<Vec<_>>();
                    Line { uid: uid(), hash: here.into(), past: Line::past_of(&past), secs, over: l.as_ref().map(|l| l.over.clone()).unwrap_or_default() }
                }
            }
        }
    };
    for h in heads {
        if h.hash == l.hash {
            l.meet(h);
        }
    }
    (Some(l), new)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Here,
    Head(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// Nothing is new in the folder.
    Settled,
    Take(usize),
    Ask(Side, Side),
}

/// `line` is the outcome of [`settle`], `present` whether there are files here. `heads`: the one to be named first comes first.
pub fn decide(line: Option<&Line>, present: bool, heads: &[Line]) -> Decision {
    let follows = |h: &Line| line.is_none_or(|l| h.follows(l));
    let known = |h: &Line| line.is_some_and(|l| l.hash == h.hash || l.uid == h.uid || l.follows(h));
    let mut new: Vec<usize> = (0..heads.len()).filter(|i| !known(&heads[*i])).collect();
    let all = new.clone();
    new.retain(|&i| !all.iter().any(|&j| heads[j].follows(&heads[i])));
    // of equal ones the one that came from here counts
    let all = new.clone();
    new.retain(|&i| {
        let same = || all.iter().filter(|&&j| heads[j].hash == heads[i].hash);
        let best = same().find(|&&j| follows(&heads[j])).or_else(|| same().next());
        best == Some(&i)
    });
    // files that were here and are gone: deleted on purpose, or with the game
    let gone = !present && line.is_some_and(|l| l.hash != NOTHING);
    let Some(&first) = new.first() else {
        let lost = line.filter(|_| gone).and_then(|l| heads.iter().position(|h| h.hash == l.hash));
        return lost.map_or(Decision::Settled, |i| Decision::Ask(Side::Here, Side::Head(i)));
    };
    if gone {
        return Decision::Ask(Side::Here, Side::Head(first));
    }
    let behind = new.iter().any(|&i| follows(&heads[i]));
    match (behind, new.get(1)) {
        (true, None) => Decision::Take(first),
        (true, Some(&second)) => Decision::Ask(Side::Head(first), Side::Head(second)),
        (false, _) => Decision::Ask(Side::Here, Side::Head(first)),
    }
}

/// The user chose `kept` over `other`. The new state comes after both, so no PC asks about them again.
pub fn chosen(kept: &Line, other: &Line, line: Option<&Line>, uid: String) -> Line {
    let from: Vec<&Line> = [Some(kept), Some(other), line].into_iter().flatten().collect();
    let lost = [other.hash.clone()];
    let mut over = joined(&[if other.hash == NOTHING { &[] } else { &lost }, &kept.over, &other.over]);
    over.retain(|h| *h != kept.hash);
    Line { uid, hash: kept.hash.clone(), past: Line::past_of(&from), secs: 0, over }
}
