//! Game saves that go on on the user's other computer, through the shared folder. The rules, and why, are in `docs/SYNC.md`
//! ("Game saves"): which state follows which is decided in [`line`], the folder is behind [`shelf::Shelf`], what comes out of it is
//! checked in [`state`], and [`spots`] finds the places on this PC. Putting files in place is the ordinary restore of
//! [`SaveStore`](super::SaveStore), with its copy of what was there, its journal and its undo.

pub mod line;
pub mod shelf;
pub mod spots;
pub mod state;
#[cfg(test)]
mod tests;

use super::{guard, hash_file, join, list_all, Env, FileRec, Found, Guard, Kind, Loc, Request, Result, SaveError, SaveStore, KEEP_BEFORE, KEEP_CHOICE};
use line::{chosen, decide, settle, Decision, Line, Side, NOTHING};
use serde::{Deserialize, Serialize};
use shelf::{Absent, Shelf};
use spots::Spot;
use state::{Bad, Head, PlaceRec, State};
use std::collections::HashSet;

/// What one game may bring along. Saves are small; what is larger is something else, and every PC would carry it.
pub const MAX_BYTES: u64 = 256 << 20;
pub const MAX_FILES: usize = 2000;
/// States of this PC whose contents stay in the folder.
const KEEP_STATES: usize = 3;
const MAX_WAIVED: usize = 60;

/// What this PC remembers about one game.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Rec {
    pub line: Option<Line>,
    /// What was being put in place when Hex stopped.
    taking: Option<Line>,
    /// The state here has to go into the folder.
    pub owed: bool,
    /// Played since the last state.
    pub secs: u64,
    /// Heads the user started without.
    waived: Vec<String>,
    /// Contents of the last states sent, the newest first.
    sent: Vec<Vec<(String, u64)>>,
    /// Names, sizes and times after the last look: is another one worth it?
    pub stamp: String,
}

/// One side of the question.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub here: bool,
    /// Name of the PC; empty for this one.
    pub label: String,
    /// When the game last saved; `None` when that cannot be true.
    pub at: Option<i64>,
    /// Played since both PCs had the same.
    pub secs: u64,
    /// 0: there are no saves.
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Look {
    /// Nothing newer elsewhere.
    Go,
    /// The newer state of that PC can be taken.
    Take { label: String },
    /// `token` names the question: an answer counts for exactly this one.
    Ask { cards: [Card; 2], token: String },
    /// Something newer is there that cannot be had now. `why`: "notYet", "unread", "newer", "toobig", "names", "program" or "place".
    Wait { why: &'static str, label: String },
}

struct Scan {
    places: Vec<PlaceRec>,
    locs: Vec<Loc>,
    found: Vec<Vec<Found>>,
    files: Vec<FileRec>,
    hash: Option<String>,
    bytes: u64,
    at: i64,
}

struct Blocked {
    label: String,
    why: &'static str,
    mark: String,
}

struct Seen {
    scan: Scan,
    heads: Vec<Head>,
    /// This PC's own state is in the folder, but only the cloud has its content yet.
    away: bool,
    look: Look,
    decision: Decision,
}

/// One game on this PC and everything a look at it needs. Callers run one at a time (the app holds a lock).
pub struct Kit<'a> {
    pub store: &'a SaveStore,
    pub shelf: &'a dyn Shelf,
    pub guard: &'a Guard,
    pub env: &'a Env<'a>,
    pub game_id: &'a str,
    pub title: &'a str,
    pub device: &'a str,
    pub label: &'a str,
    pub spots: &'a [Spot],
    /// Unix seconds, to leave out times that cannot be.
    pub now: i64,
    /// 32 random hex digits.
    pub uid: &'a dyn Fn() -> String,
    /// Writes the record to the disk.
    pub save: &'a dyn Fn(&Rec) -> Result<()>,
}

impl From<Bad> for SaveError {
    fn from(b: Bad) -> SaveError {
        match b {
            Bad::TooBig => SaveError::TooBig,
            b => SaveError::Unfit(why(b)),
        }
    }
}

fn why(b: Bad) -> &'static str {
    match b {
        Bad::Damaged => "notYet",
        Bad::Newer => "newer",
        Bad::TooBig => "toobig",
        Bad::Names => "names",
        Bad::Program => "program",
    }
}

fn io(e: std::io::Error) -> SaveError {
    SaveError::io(std::path::Path::new("shared folder"), &e)
}

/// Names, sizes and times only.
pub fn stamp_of(spots: &[Spot]) -> Result<String> {
    let locs: Vec<Loc> = spots.iter().filter_map(Spot::found).collect();
    let mut text = String::new();
    for (l, list) in locs.iter().zip(list_all(&locs)?) {
        for f in list {
            text += &format!("{}\0{}\0{}\0{}\n", l.dir.display(), f.path, f.size, f.mtime_ms);
        }
    }
    use sha2::Digest;
    Ok(state::hex(&sha2::Sha256::digest(text)[..16]))
}

fn wants(h: &Head) -> Vec<(String, u64)> {
    h.state.files.iter().map(|f| (f.sha256.clone(), f.size)).collect()
}

impl Kit<'_> {
    fn key(&self) -> String {
        state::game_key(self.game_id)
    }

    /// Reads every save file. `Err` when they cannot travel at all, or change right now.
    fn scan(&self) -> Result<Scan> {
        let (mut places, mut locs) = (Vec::new(), Vec::new());
        for s in self.spots {
            let Some(l) = s.found() else { continue };
            let l = self.guard.check(&l)?;
            places.push(PlaceRec { key: s.key.clone(), file: l.files.is_some() });
            locs.push(l);
        }
        self.apart(&locs)?;
        let found = list_all(&locs)?;
        let (n, bytes) = found.iter().flatten().fold((0usize, 0u64), |(n, b), f| (n + 1, b.saturating_add(f.size)));
        if n > MAX_FILES || bytes > MAX_BYTES {
            return Err(SaveError::Large { bytes, files: n });
        }
        let mut files = Vec::new();
        for (i, (l, list)) in locs.iter().zip(&found).enumerate() {
            for f in list {
                let p = join(&l.dir, &f.path);
                let (sha256, size) = hash_file(&p).map_err(|e| SaveError::io(&p, &e))?;
                if size != f.size {
                    return Err(SaveError::Changed(p));
                }
                if state::is_program(&p).map_err(|e| SaveError::io(&p, &e))? {
                    return Err(SaveError::Unfit("program"));
                }
                files.push(FileRec { loc: i, path: f.path.clone(), size, mtime_ms: f.mtime_ms, sha256 });
            }
        }
        self.still(&locs, &found)?;
        state::check(&places, &files)?;
        let hash = (!files.is_empty()).then(|| state::content(&places, &files));
        let at = files.iter().map(|f| f.mtime_ms / 1000).max().unwrap_or(0);
        Ok(Scan { places, locs, found, files, hash, bytes, at })
    }

    fn still(&self, locs: &[Loc], found: &[Vec<Found>]) -> Result<()> {
        if list_all(locs)? != found {
            return Err(SaveError::Changed(locs.first().map(|l| l.dir.clone()).unwrap_or_default()));
        }
        Ok(())
    }

    /// One place inside another would be written twice.
    fn apart(&self, locs: &[Loc]) -> Result<()> {
        for (i, a) in locs.iter().enumerate() {
            for b in &locs[i + 1..] {
                let inside = |x: &Loc, y: &Loc| y.files.is_none() && guard::within(&x.dir, &y.dir);
                if inside(a, b) || inside(b, a) || a.same(b) {
                    return Err(SaveError::Unfit("place"));
                }
            }
        }
        Ok(())
    }

    /// The states, what cannot be read, and whether one of this PC itself is still on its way.
    fn read_heads(&self) -> Result<(Vec<Head>, Vec<Blocked>, bool)> {
        let (mut heads, mut blocked): (Vec<Head>, Vec<Blocked>) = (Vec::new(), Vec::new());
        let mut away = false;
        for r in self.shelf.heads(&self.key()).map_err(io)? {
            away |= r.device == self.device && matches!(r.bytes, Err(Absent::Away));
            let stop = |why| Blocked { label: String::new(), why, mark: format!("{}:{why}:{}", r.device, r.mark) };
            match &r.bytes {
                Ok(b) => match state::read(self.game_id, &r.device, b) {
                    Ok(h) if !heads.iter().any(|x| x.state.line.uid == h.state.line.uid && x.device == h.device) => heads.push(h),
                    Ok(_) => {}
                    Err(b) if r.proper => blocked.push(stop(why(b))),
                    Err(_) => {}
                },
                Err(a) if r.proper => blocked.push(stop(if *a == Absent::Away { "notYet" } else { "unread" })),
                Err(_) => {}
            }
        }
        // what this PC wrote itself is written again when it cannot be read
        blocked.retain(|b| !b.mark.starts_with(self.device));
        // the names on the cards in an order that does not change; the last one that saved first
        heads.sort_by(|a, b| b.state.at.cmp(&a.state.at).then_with(|| a.state.line.uid.cmp(&b.state.line.uid)));
        Ok((heads, blocked, away))
    }

    /// Where the files of a state go here. Every place it has files in has to be one of ours, and it has to know about ours.
    fn fit(&self, s: &State, scan: &Scan) -> Result<(Vec<Loc>, Vec<FileRec>)> {
        let (mut locs, mut map) = (Vec::new(), vec![None; s.places.len()]);
        for (i, p) in s.places.iter().enumerate() {
            let used = s.files.iter().any(|f| f.loc == i);
            // without files there the word of the other PC on what it is counts for nothing: what is here now goes aside
            let ours = self.spots.iter().find(|o| o.key == p.key).and_then(|o| if used { o.as_loc(p.file) } else { o.found() });
            match ours {
                Some(l) => {
                    let l = self.guard.check(&l)?;
                    // single files must be the ones the place is about
                    if s.files.iter().any(|f| f.loc == i && l.files.as_deref().is_some_and(|g| !guard::glob(g, &f.path))) {
                        return Err(SaveError::Unfit("place"));
                    }
                    map[i] = Some(locs.len());
                    locs.push(l);
                }
                None if used => return Err(SaveError::Unfit("place")),
                None => {}
            }
        }
        // files here in a place the other PC says nothing about: its state would not be the whole one
        for (i, p) in scan.places.iter().enumerate() {
            if scan.files.iter().any(|f| f.loc == i) && !s.places.iter().any(|o| o.key == p.key) {
                return Err(SaveError::Unfit("place"));
            }
        }
        self.apart(&locs)?;
        let files = s.files.iter().filter_map(|f| Some(FileRec { loc: map[f.loc]?, ..f.clone() })).collect();
        Ok((locs, files))
    }

    /// Why a head cannot be taken now.
    fn stops(&self, h: &Head, scan: &Scan) -> Option<Blocked> {
        let stop = |why, mark| Some(Blocked { label: h.label.clone(), why, mark });
        if let Err(e) = self.fit(&h.state, scan) {
            // the same with every state of that PC, so it is said once
            return stop(if matches!(e, SaveError::Unfit(_)) { "place" } else { e.code() }, format!("{}:place", h.device));
        }
        if self.shelf.ready(&self.key(), &h.device, &wants(h)) {
            None
        } else {
            stop("notYet", h.state.line.uid.clone())
        }
    }

    /// Asks the cloud program for everything that is new, so that it is here when Play is pressed. `true`: what lies in the
    /// folder for this PC is not what it sent last.
    pub fn fetch_ahead(&self, rec: &Rec) -> Result<bool> {
        let heads = self.read_heads()?.0;
        let same = |h: &Head, last: &[(String, u64)]| wants(h).into_iter().collect::<HashSet<_>>() == last.iter().cloned().collect();
        let lost = rec.sent.first().is_some_and(|last| !heads.iter().any(|h| h.device == self.device && same(h, last)));
        for h in heads {
            if !rec.line.as_ref().is_some_and(|l| l.knows(&h.state.line.uid)) {
                self.shelf.ready(&self.key(), &h.device, &wants(&h));
            }
        }
        Ok(lost)
    }

    fn see(&self, rec: &mut Rec) -> Result<Seen> {
        if !(self.env.may_write)() {
            return Err(SaveError::Running);
        }
        self.store.recover(self.game_id, self.guard, self.env)?;
        let scan = self.scan()?;
        let before = rec.clone();
        let (mut heads, mut blocked, away) = match self.read_heads() {
            Ok(x) => x,
            Err(e) => {
                self.begin_anew(rec, &scan);
                if *rec != before {
                    (self.save)(rec)?;
                }
                return Err(e);
            }
        };
        let lines: Vec<Line> = heads.iter().map(|h| h.state.line.clone()).collect();
        let (line, new) = settle(rec.line.take(), scan.hash.as_deref(), rec.taking.as_ref(), &lines, rec.secs, self.uid);
        // a take that was cut off after its last step: the others may not know the answer it was about
        rec.owed |= rec.taking.is_some() && line == rec.taking;
        rec.line = line;
        rec.taking = None;
        rec.stamp = stamp_of(self.spots)?;
        if new {
            (rec.owed, rec.secs) = (true, 0);
        }
        let waived = |rec: &Rec, b: &Blocked| rec.waived.contains(&b.mark);
        blocked.retain(|b| !waived(rec, b));
        let (decision, look) = loop {
            let lines: Vec<Line> = heads.iter().map(|h| h.state.line.clone()).collect();
            let mut d = decide(rec.line.as_ref(), scan.hash.is_some(), &lines);
            let sides: Vec<usize> = match d {
                Decision::Settled => vec![],
                Decision::Take(i) => vec![i],
                Decision::Ask(a, b) => [a, b].iter().filter_map(|s| if let Side::Head(i) = s { Some(*i) } else { None }).collect(),
            };
            let stop = sides.iter().find_map(|&i| self.stops(&heads[i], &scan).map(|b| (i, b)));
            if let Some((i, b)) = stop {
                if waived(rec, &b) {
                    heads.remove(i);
                    continue;
                }
                blocked.insert(0, b);
            }
            if let Some(b) = blocked.first() {
                break (d, Look::Wait { why: b.why, label: b.label.clone() });
            }
            // far less than is here looks like a game begun anew where the old saves were missing
            if let Decision::Take(i) = d {
                let s = &heads[i].state;
                if s.bytes < scan.bytes / 2 && s.files.len() <= scan.files.len() || s.files.len() < scan.files.len() / 2 {
                    d = Decision::Ask(Side::Here, Side::Head(i));
                }
            }
            break (
                d,
                match d {
                    Decision::Settled => Look::Go,
                    Decision::Take(i) => Look::Take { label: heads[i].label.clone() },
                    Decision::Ask(a, b) => self.question(rec, &scan, &heads, a, b),
                },
            );
        };
        if look == Look::Go {
            self.begin_anew(rec, &scan);
        }
        if look == Look::Go && !rec.owed {
            let there = |l: &Line| heads.iter().any(|h| h.state.line.hash == l.hash);
            rec.owed = scan.hash.is_some() && rec.line.as_ref().is_some_and(|l| !there(l));
        }
        if *rec != before {
            (self.save)(rec)?;
        }
        Ok(Seen { scan, heads, away, look, decision })
    }

    /// The saves are gone and nobody here has them: what is played from now on does not follow them, so no PC takes it unasked.
    fn begin_anew(&self, rec: &mut Rec, scan: &Scan) {
        if scan.hash.is_none() && rec.line.as_ref().is_some_and(|l| l.hash != NOTHING) {
            (rec.line, rec.owed) = (None, false);
        }
    }

    fn side(&self, rec: &Rec, heads: &[Head], s: Side) -> Line {
        match s {
            Side::Head(i) => heads[i].state.line.clone(),
            Side::Here => rec.line.clone().unwrap_or_default(),
        }
    }

    fn question(&self, rec: &Rec, scan: &Scan, heads: &[Head], a: Side, b: Side) -> Look {
        let (x, y) = (self.side(rec, heads, a), self.side(rec, heads, b));
        let time = |t: i64| (t > 0 && t <= self.now + 300).then_some(t);
        let card = |s: Side, me: &Line, other: &Line| match s {
            Side::Here => {
                let secs = if scan.hash.is_some() { me.played_since(other) } else { 0 };
                Card { here: true, label: String::new(), at: time(scan.at), secs, bytes: scan.bytes }
            }
            Side::Head(i) => {
                let h = &heads[i];
                Card { here: h.device == self.device, label: h.label.clone(), at: time(h.state.at), secs: me.played_since(other), bytes: h.state.bytes }
            }
        };
        let token = format!("{}-{}-{}", x.uid, y.uid, scan.hash.is_some());
        Look::Ask { cards: [card(a, &x, &y), card(b, &y, &x)], token }
    }

    /// What is new. Changes only the record (and undoes an interrupted restore).
    pub fn look(&self, rec: &mut Rec) -> Result<Look> {
        Ok(self.see(rec)?.look)
    }

    /// Start without what cannot be had now. It is not mentioned again until it has changed or arrived.
    pub fn waive(&self, rec: &mut Rec) -> Result<()> {
        let scan = self.scan()?;
        let (heads, blocked, _) = self.read_heads()?;
        let stops = heads.iter().filter_map(|h| self.stops(h, &scan));
        let marks: Vec<String> = blocked.into_iter().chain(stops).map(|b| b.mark).filter(|m| !rec.waived.contains(m)).collect();
        rec.waived.extend(marks);
        let over = rec.waived.len().saturating_sub(MAX_WAIVED);
        rec.waived.drain(..over);
        (self.save)(rec)
    }

    /// Takes the newer state, when [`Kit::look`] still says so. `false`: it does not, look again.
    pub fn take(&self, rec: &mut Rec) -> Result<bool> {
        let seen = self.see(rec)?;
        let (Look::Take { .. }, Decision::Take(i)) = (&seen.look, seen.decision) else { return Ok(false) };
        let l = seen.heads[i].state.line.clone();
        // it was asked about on the other PC, and this side lost: then the copy is the only place where it lives on
        let lost = seen.scan.hash.as_ref().is_some_and(|h| l.over.contains(h));
        self.place(rec, &seen, i, l, if lost { Kind::Choice } else { Kind::Before })?;
        Ok(true)
    }

    /// The answer to the question `token`: the first card or the second. `false`: things have changed, look again.
    pub fn choose(&self, rec: &mut Rec, token: &str, second: bool) -> Result<bool> {
        let seen = self.see(rec)?;
        let (Look::Ask { token: now, .. }, Decision::Ask(a, b)) = (&seen.look, seen.decision) else { return Ok(false) };
        if now != token {
            return Ok(false);
        }
        let (kept, other) = if second { (b, a) } else { (a, b) };
        let mut mine = self.side(rec, &seen.heads, kept);
        let mut lost = self.side(rec, &seen.heads, other);
        for (s, l) in [(kept, &mut mine), (other, &mut lost)] {
            if s == Side::Here && seen.scan.hash.is_none() {
                l.hash = NOTHING.into();
            }
        }
        let next = chosen(&mine, &lost, rec.line.as_ref(), (self.uid)());
        // first the copy of what is not chosen, then anything else
        if let Side::Head(i) = other {
            self.bring(&seen, i, Kind::Choice, KEEP_CHOICE)?;
        }
        match kept {
            Side::Here => {
                rec.line = Some(next);
                rec.owed = seen.scan.hash.is_some();
                rec.secs = 0;
                (self.save)(rec)?;
            }
            Side::Head(i) => {
                self.place(rec, &seen, i, next, if other == Side::Here { Kind::Choice } else { Kind::Before })?;
                rec.owed = true;
                (self.save)(rec)?;
            }
        }
        Ok(true)
    }

    /// Copies a state out of the shared folder into a backup of `kind`.
    fn bring(&self, seen: &Seen, i: usize, kind: Kind, keep: usize) -> Result<String> {
        let h = &seen.heads[i];
        let (locs, files) = self.fit(&h.state, &seen.scan)?;
        let latest = (self.now + 86_400).saturating_mul(1000);
        let files: Vec<FileRec> = files.into_iter().map(|f| FileRec { mtime_ms: f.mtime_ms.clamp(0, latest), ..f }).collect();
        let req = Request { game_id: self.game_id, title: self.title, kind, locs: &locs, keep, allow_large: true };
        let key = self.key();
        let fetch = |f: &FileRec, to: &std::path::Path| {
            self.shelf.fetch(&key, &h.device, &f.sha256, f.size, to).map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound | std::io::ErrorKind::TimedOut => SaveError::Unfit("notYet"),
                _ => SaveError::io(to, &e),
            })
        };
        Ok(self.store.import(&req, &files, self.env, &fetch, &state::is_program)?.id)
    }

    /// Puts state `i` in place of what is here. `line`: what the files here are afterwards.
    fn place(&self, rec: &mut Rec, seen: &Seen, i: usize, line: Line, kind: Kind) -> Result<()> {
        let id = self.bring(seen, i, Kind::Incoming, 1)?;
        rec.taking = Some(line.clone());
        let done = (self.save)(rec).and_then(|()| {
            // what the look was about is what is replaced
            self.still(&seen.scan.locs, &seen.scan.found)?;
            let keep = if kind == Kind::Choice { KEEP_CHOICE } else { KEEP_BEFORE };
            self.store.restore_as(self.game_id, &id, self.guard, self.env, kind, keep)
        });
        let _ = self.store.delete(self.game_id, &id);
        if let Err(e) = done {
            // after a failure that could not be undone the next look decides by what it finds
            if !self.store.interrupted(self.game_id) {
                rec.taking = None;
                let _ = (self.save)(rec);
            }
            return Err(e);
        }
        rec.line = Some(line);
        rec.taking = None;
        (rec.owed, rec.secs) = (false, 0);
        rec.stamp = stamp_of(self.spots)?;
        (self.save)(rec)
    }

    /// Sends the state here when it is owed. Contents first, then the word about them.
    pub fn send(&self, rec: &mut Rec) -> Result<bool> {
        let seen = self.see(rec)?;
        let scan = &seen.scan;
        let Some(line) = rec.line.clone().filter(|l| rec.owed && scan.hash.as_deref() == Some(l.hash.as_str())) else {
            return Ok(false);
        };
        // Something this PC does not remember lies there under its own name: its disk was put back from an old image, or a copy of it
        // runs elsewhere. That may be the only copy, so it is taken or asked about before anything is written over it
        if seen.away || seen.heads.iter().any(|h| h.device == self.device && h.state.line.hash != line.hash && !line.knows(&h.state.line.uid)) {
            return Ok(false);
        }
        let key = self.key();
        let mut done = HashSet::new();
        for f in &scan.files {
            let from = join(&scan.locs[f.loc].dir, &f.path);
            if done.insert(f.sha256.as_str()) && !self.shelf.put(&key, self.device, &f.sha256, &from).map_err(io)? {
                return Err(SaveError::Changed(from));
            }
        }
        self.still(&scan.locs, &scan.found)?;
        // also the places without files: a PC that has some there must know that this one looked
        let mut places = scan.places.clone();
        for s in self.spots.iter().filter(|s| !scan.places.iter().any(|p| p.key == s.key)) {
            places.push(PlaceRec { key: s.key.clone(), file: s.as_loc(true).is_some() });
        }
        let state = State { line, at: scan.at.min(self.now), places, files: scan.files.clone(), bytes: scan.bytes };
        let head = Head { device: self.device.into(), label: self.label.chars().take(40).collect(), state };
        let bytes = state::write(self.game_id, &head).map_err(super::store_err)?;
        if bytes.len() as u64 > state::MAX_HEAD {
            return Err(SaveError::TooBig);
        }
        self.shelf.put_head(&key, self.device, &bytes).map_err(io)?;
        let mut now: Vec<(String, u64)> = scan.files.iter().map(|f| (f.sha256.clone(), f.size)).collect();
        now.sort();
        now.dedup();
        rec.sent.retain(|s| *s != now);
        rec.sent.insert(0, now);
        rec.sent.truncate(KEEP_STATES);
        let size = |v: &[Vec<(String, u64)>]| v.iter().flatten().collect::<HashSet<_>>().iter().map(|x| x.1).sum::<u64>();
        while rec.sent.len() > 1 && size(&rec.sent) > 2 * MAX_BYTES {
            rec.sent.pop();
        }
        rec.owed = false;
        (self.save)(rec)?;
        self.shelf.tidy(&key, self.device, &rec.sent.iter().flatten().map(|x| x.0.clone()).collect());
        Ok(true)
    }
}
