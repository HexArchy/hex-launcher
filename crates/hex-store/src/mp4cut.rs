//! A piece of an MP4 or MOV clip as a new file, without decoding anything: the samples between two moments are copied and get a new
//! list of contents. A clip can only begin at a key frame ([`Clip::starts`]), so nothing has to be encoded again and the picture stays as
//! it was. The same code on every system; the original is opened for reading only.
//!
//! The files come from other programs: every number in them is checked against the size of the file before it is used. What is not
//! understood completely (files in fragments, several edits, encrypted ones) is refused, never guessed.
//!
//! Format: ISO/IEC 14496-12 (boxes, sample tables, edit lists) and Apple's QuickTime File Format.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

/// The list of contents of a two hour clip has about 20 MB.
const MAX_MOOV: u64 = 64 * 1024 * 1024;
/// Frames and pieces of sound together: twelve hours at 60 frames a second.
const MAX_SAMPLES: usize = 5_000_000;
const MAX_TRACKS: usize = 16;
/// In one box. Empty ones have eight bytes in the file and five times as many in memory.
const MAX_BOXES: usize = 10_000;
/// Seconds before a track starts, or that it lasts: a year.
const MAX_SECS: f64 = 366.0 * 86_400.0;
/// A start is looked for this much later than asked: times come from a page that rounds them.
const NEAR: f64 = 0.02;
/// The shortest piece that is kept.
pub const SHORTEST: f64 = 0.5;

#[derive(Debug)]
pub enum CutError {
    /// Not a clip this can cut; says why, for the log.
    Kind(&'static str),
    Io(io::Error),
}

impl std::fmt::Display for CutError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CutError::Kind(why) => write!(f, "this clip cannot be cut: {why}"),
            CutError::Io(e) => e.fmt(f),
        }
    }
}
impl std::error::Error for CutError {}
impl From<io::Error> for CutError {
    fn from(e: io::Error) -> Self {
        CutError::Io(e)
    }
}

type Result<T> = std::result::Result<T, CutError>;

fn no<T>(why: &'static str) -> Result<T> {
    Err(CutError::Kind(why))
}

// ---- boxes

type Name = [u8; 4];

fn u32_at(b: &[u8], i: usize) -> Result<u32> {
    b.get(i..i + 4).and_then(|s| s.try_into().ok()).map(u32::from_be_bytes).ok_or(CutError::Kind("a box is too short"))
}
fn u64_at(b: &[u8], i: usize) -> Result<u64> {
    Ok(u64::from(u32_at(b, i)?) << 32 | u64::from(u32_at(b, i + 4)?))
}

/// The boxes inside `b`: name, content, and the box with its header.
fn boxes(b: &[u8]) -> Result<Vec<(Name, &[u8], &[u8])>> {
    let mut out = Vec::new();
    let mut i = 0;
    while b.len() - i >= 8 {
        let (small, name) = (u32_at(b, i)?, [b[i + 4], b[i + 5], b[i + 6], b[i + 7]]);
        let (head, len) = match small {
            0 => (8, (b.len() - i) as u64),
            1 => (16, u64_at(b, i + 8)?),
            n => (8, u64::from(n)),
        };
        let Some(end) = usize::try_from(len).ok().filter(|l| *l >= head).and_then(|l| i.checked_add(l)).filter(|e| *e <= b.len()) else {
            return no("a box is longer than what holds it");
        };
        if out.len() == MAX_BOXES {
            return no("too many boxes");
        }
        out.push((name, &b[i + head..end], &b[i..end]));
        i = end;
    }
    Ok(out)
}
fn find<'a>(list: &[(Name, &'a [u8], &'a [u8])], name: &Name) -> Option<&'a [u8]> {
    list.iter().find(|x| x.0 == *name).map(|x| x.1)
}
fn whole<'a>(list: &[(Name, &'a [u8], &'a [u8])], name: &Name) -> Option<&'a [u8]> {
    list.iter().find(|x| x.0 == *name).map(|x| x.2)
}
fn need<'a>(list: &[(Name, &'a [u8], &'a [u8])], name: &Name) -> Result<&'a [u8]> {
    find(list, name).ok_or(CutError::Kind("a box is missing"))
}

fn boxed(name: &Name, body: &[u8]) -> Vec<u8> {
    let mut b = Vec::with_capacity(body.len() + 8);
    b.extend((body.len() as u32 + 8).to_be_bytes());
    b.extend(name);
    b.extend(body);
    b
}
/// A table: version and flags, the number of rows, the rows.
fn table<const N: usize>(name: &Name, version: u8, rows: &[[u32; N]]) -> Vec<u8> {
    let mut b = vec![version, 0, 0, 0];
    b.extend((rows.len() as u32).to_be_bytes());
    b.extend(rows.iter().flatten().flat_map(|v| v.to_be_bytes()));
    boxed(name, &b)
}
/// The rows of such a table, `n` numbers each.
fn rows(b: &[u8], n: usize) -> Result<impl Iterator<Item = &[u8]>> {
    let count = u32_at(b, 4)? as usize;
    let len = count.checked_mul(n * 4).filter(|l| *l <= b.len() - 8).ok_or(CutError::Kind("a table is longer than its box"))?;
    Ok(b[8..8 + len].chunks_exact(n * 4))
}

// ---- reading

#[derive(Clone, Copy)]
struct Sample {
    at: u64,
    size: u32,
    /// When it is decoded, in ticks of the track.
    time: u64,
    /// How much later it is shown.
    later: i32,
    /// Which description of the track belongs to it (from 1).
    desc: u32,
    key: bool,
}

struct Track {
    video: bool,
    ticks: u32,
    tkhd: Vec<u8>,
    mdhd: Vec<u8>,
    /// `hdlr` and `vmhd` or `smhd`, `stsd`: as they were.
    hdlr: Vec<u8>,
    kind: Vec<u8>,
    stsd: Vec<u8>,
    samples: Vec<Sample>,
    end: u64,
    /// The clip starts this many seconds before the track does, and there at this tick.
    wait: f64,
    from: i64,
    /// Length of the only edit in seconds, 0 = the whole track.
    shown: f64,
}

impl Track {
    /// When a sample is on the screen, in seconds of the clip.
    fn at(&self, s: &Sample) -> f64 {
        (s.time as i64 + i64::from(s.later) - self.from) as f64 / f64::from(self.ticks) + self.wait
    }
    fn tick(&self, secs: f64) -> i64 {
        ((secs - self.wait) * f64::from(self.ticks)).round() as i64 + self.from
    }
}

pub struct Clip {
    file: File,
    len: u64,
    ftyp: Vec<u8>,
    mvhd: Vec<u8>,
    ticks: u32,
    tracks: Vec<Track>,
}

/// Offset of the ticks per second in `mvhd` and `mdhd`, and of the length in all three headers.
fn head(b: &[u8], track: bool) -> Result<(usize, usize, bool)> {
    let long = *b.first().ok_or(CutError::Kind("a box is too short"))? == 1;
    let (ticks, length) = match (long, track) {
        (false, false) => (12, 16),
        (true, false) => (20, 24),
        (false, true) => (0, 20),
        (true, true) => (0, 28),
    };
    // the rest of a header is copied, so it has to be there
    if b.len() < length + if long { 8 } else { 4 } {
        return no("a header is too short");
    }
    Ok((ticks, length, long))
}
fn set_length(b: &mut [u8], track: bool, v: u64) -> Result<()> {
    let (_, at, long) = head(b, track)?;
    if long {
        b[at..at + 8].copy_from_slice(&v.to_be_bytes());
    } else {
        b[at..at + 4].copy_from_slice(&u32::try_from(v).unwrap_or(u32::MAX).to_be_bytes());
    }
    Ok(())
}

fn samples(stbl: &[(Name, &[u8], &[u8])], file: u64, room: usize) -> Result<(Vec<Sample>, u64)> {
    let stsz = need(stbl, b"stsz")?;
    let (same, n) = (u32_at(stsz, 4)?, u32_at(stsz, 8)? as usize);
    let fits = if same == 0 { n <= (stsz.len() - 12) / 4 } else { (n as u64).checked_mul(same.into()).is_some_and(|t| t <= file) };
    if !fits || n > room {
        return no("too many samples");
    }
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        out.push(Sample { at: 0, size: if same == 0 { u32_at(stsz, 12 + i * 4)? } else { same }, time: 0, later: 0, desc: 1, key: true });
    }
    let (mut i, mut t) = (0, 0u64);
    for r in rows(need(stbl, b"stts")?, 2)? {
        let (count, step) = (u32_at(r, 0)? as usize, u32_at(r, 4)?);
        for s in out.iter_mut().skip(i).take(count) {
            s.time = t;
            t += u64::from(step);
        }
        i = i.saturating_add(count).min(n);
    }
    if i < n {
        return no("samples without a time");
    }
    if let Some(b) = find(stbl, b"ctts") {
        let mut i = 0;
        for r in rows(b, 2)? {
            let (count, later) = (u32_at(r, 0)? as usize, u32_at(r, 4)? as i32);
            out.iter_mut().skip(i).take(count).for_each(|s| s.later = later);
            i = i.saturating_add(count).min(n);
        }
    }
    if let Some(b) = find(stbl, b"stss") {
        out.iter_mut().for_each(|s| s.key = false);
        for r in rows(b, 1)? {
            let k = (u32_at(r, 0)? as usize).checked_sub(1).and_then(|k| out.get_mut(k)).ok_or(CutError::Kind("a key frame that is not there"))?;
            k.key = true;
        }
    }
    let (wide, chunks) = match (find(stbl, b"stco"), find(stbl, b"co64")) {
        (Some(b), _) => (1, b),
        (None, Some(b)) => (2, b),
        _ => return no("a box is missing"),
    };
    let runs: Vec<[u32; 3]> = rows(need(stbl, b"stsc")?, 3)?.map(|r| Ok([u32_at(r, 0)?, u32_at(r, 4)?, u32_at(r, 8)?])).collect::<Result<_>>()?;
    let (mut run, mut i) = (0, 0);
    for (c, r) in rows(chunks, wide)?.enumerate() {
        let c = c as u32 + 1;
        while runs.get(run + 1).is_some_and(|r| r[0] <= c) {
            run += 1;
        }
        let Some([first, per, desc]) = runs.get(run).copied().filter(|r| r[0] <= c) else { return no("a chunk without a size") };
        debug_assert!(first <= c);
        let mut at = if wide == 1 { u32_at(r, 0)?.into() } else { u64_at(r, 0)? };
        for s in out.iter_mut().skip(i).take(per as usize) {
            (s.at, s.desc) = (at, desc);
            at = at.checked_add(s.size.into()).filter(|e| *e <= file).ok_or(CutError::Kind("a sample behind the end of the file"))?;
        }
        i = i.saturating_add(per as usize).min(n);
        if i == n {
            break;
        }
    }
    if i < n {
        return no("samples without a place");
    }
    Ok((out, t))
}

/// `(wait, from, shown)`, see [`Track`].
fn edit(b: Option<&[u8]>, clip: u32) -> Result<(f64, i64, f64)> {
    let Some(b) = b else { return Ok((0.0, 0, 0.0)) };
    let long = b.first() == Some(&1);
    let (mut wait, mut from) = (0u64, None);
    for r in rows(b, if long { 5 } else { 3 })? {
        let (length, at, speed) =
            if long { (u64_at(r, 0)?, u64_at(r, 8)? as i64, u32_at(r, 16)?) } else { (u32_at(r, 0)?.into(), i64::from(u32_at(r, 4)? as i32), u32_at(r, 8)?) };
        match (at, from) {
            (-1, None) => wait = wait.saturating_add(length),
            (0.., None) if speed == 0x1_0000 && at < 1 << 48 => from = Some((at, length)),
            _ => return no("more than one edit"),
        }
    }
    let secs = |v: u64| v as f64 / f64::from(clip);
    if secs(wait) > MAX_SECS || from.is_some_and(|f| secs(f.1) > MAX_SECS) {
        return no("an edit without end");
    }
    let Some((from, shown)) = from else { return if wait == 0 { Ok((0.0, 0, 0.0)) } else { no("an empty track") } };
    Ok((secs(wait), from, secs(shown)))
}

fn track(b: &[u8], clip: u32, file: u64, room: usize) -> Result<Option<Track>> {
    let trak = boxes(b)?;
    let mdia = boxes(need(&trak, b"mdia")?)?;
    let hdlr = need(&mdia, b"hdlr")?;
    let video = match hdlr.get(8..12) {
        Some(b"vide") => true,
        Some(b"soun") => false,
        _ => return Ok(None), // time codes, chapters, subtitles
    };
    let minf = boxes(need(&mdia, b"minf")?)?;
    let own = find(&minf, b"dinf").map(boxes).transpose()?.and_then(|d| find(&d, b"dref")).is_some_and(|d| {
        // every source of data has to be this file itself
        boxes(d.get(8..).unwrap_or_default()).is_ok_and(|l| !l.is_empty() && l.iter().all(|e| e.1.get(3).is_some_and(|f| f & 1 == 1)))
    });
    if !own {
        return no("its data is in another file");
    }
    let stbl = boxes(need(&minf, b"stbl")?)?;
    let stsd = need(&stbl, b"stsd")?;
    let kinds = boxes(stsd.get(8..).unwrap_or_default())?;
    if kinds.is_empty() || kinds.iter().any(|k| k.0.starts_with(b"enc")) {
        return no("encrypted, or of no known kind");
    }
    let (tkhd, mdhd) = (need(&trak, b"tkhd")?, need(&mdia, b"mdhd")?);
    head(tkhd, true)?;
    let ticks = u32_at(mdhd, head(mdhd, false)?.0)?;
    let (samples, end) = samples(&stbl, file, room)?;
    if ticks == 0 || samples.iter().any(|s| s.desc == 0 || s.desc as usize > kinds.len()) || end > 1 << 48 {
        return no("a track that says nothing true");
    }
    let edts = find(&trak, b"edts").map(boxes).transpose()?;
    let (wait, from, shown) = edit(edts.as_deref().and_then(|e| find(e, b"elst")), clip)?;
    let kind = whole(&minf, if video { b"vmhd" } else { b"smhd" }).ok_or(CutError::Kind("a box is missing"))?;
    Ok(Some(Track {
        video,
        ticks,
        tkhd: tkhd.to_vec(),
        mdhd: mdhd.to_vec(),
        hdlr: boxed(b"hdlr", hdlr),
        kind: kind.to_vec(),
        stsd: boxed(b"stsd", stsd),
        samples,
        end,
        wait,
        from,
        shown,
    }))
}

impl Clip {
    pub fn open(path: &Path) -> Result<Clip> {
        let mut file = File::open(path)?;
        let len = file.metadata()?.len();
        let (mut ftyp, mut moov) = (None, None);
        let mut at = 0u64;
        for _ in 0..10_000 {
            if len.saturating_sub(at) < 8 {
                break;
            }
            let mut b = [0u8; 16];
            file.seek(SeekFrom::Start(at))?;
            let got = (len - at).min(16) as usize;
            file.read_exact(&mut b[..got])?;
            let name = [b[4], b[5], b[6], b[7]];
            let (head, size) = match u32_at(&b, 0)? {
                0 => (8, len - at),
                1 => (16, u64_at(&b, 8)?),
                n => (8, u64::from(n)),
            };
            let Some(end) = at.checked_add(size).filter(|e| size >= head && *e <= len) else { return no("not a whole file") };
            let take = |file: &mut File, max: u64| -> Result<Vec<u8>> {
                if size > max {
                    return no("a box is too big");
                }
                let mut v = vec![0; (size - head) as usize];
                file.seek(SeekFrom::Start(at + head))?;
                file.read_exact(&mut v)?;
                Ok(v)
            };
            match &name {
                b"ftyp" if ftyp.is_none() => ftyp = Some(take(&mut file, 4096)?),
                b"moov" if moov.is_none() => moov = Some(take(&mut file, MAX_MOOV)?),
                _ => {}
            }
            at = end;
        }
        let Some(moov) = moov else { return no("no list of contents") };
        let top = boxes(&moov)?;
        if find(&top, b"mvex").is_some() {
            return no("written in fragments");
        }
        let mvhd = need(&top, b"mvhd")?;
        let ticks = u32_at(mvhd, head(mvhd, false)?.0)?;
        if ticks == 0 {
            return no("no clock");
        }
        let mut tracks = Vec::new();
        let mut room = MAX_SAMPLES;
        for t in top.iter().filter(|x| x.0 == *b"trak") {
            if let Some(t) = track(t.1, ticks, len, room)? {
                room -= t.samples.len();
                tracks.push(t);
            }
            if tracks.len() > MAX_TRACKS {
                return no("too many tracks");
            }
        }
        tracks.retain(|t| !t.samples.is_empty());
        if tracks.iter().filter(|t| t.video).count() != 1 {
            return no("not one picture");
        }
        // a file without `ftyp` is an old QuickTime one
        let ftyp = boxed(b"ftyp", &ftyp.unwrap_or_else(|| b"qt  \0\0\0\0qt  ".to_vec()));
        Ok(Clip { file, len, ftyp, mvhd: mvhd.to_vec(), ticks, tracks })
    }

    fn video(&self) -> &Track {
        self.tracks.iter().find(|t| t.video).expect("checked in open")
    }

    /// Length of the picture in seconds.
    pub fn secs(&self) -> f64 {
        let v = self.video();
        // the last one on the screen need not be the last one in the file
        let step = v.samples.last().map_or(0, |s| v.end - s.time) as f64 / f64::from(v.ticks);
        let end = v.samples.iter().map(|s| v.at(s)).fold(0.0, f64::max) + step;
        if v.shown > 0.0 {
            end.min(v.wait + v.shown)
        } else {
            end
        }
    }

    /// The moments a piece can begin at, in seconds, rising; the first is where the clip begins. Closer ones than a fifth of a second are left out.
    pub fn starts(&self) -> Vec<f64> {
        let (v, end) = (self.video(), self.secs());
        let mut out: Vec<f64> = Vec::new();
        for s in v.samples.iter().filter(|s| s.key) {
            let t = v.at(s).max(0.0);
            if t < end && out.last().is_none_or(|l| t - l >= 0.2) {
                out.push(t);
            }
        }
        out
    }

    /// Writes the piece from the last key frame before `from` up to `to` into `out`; answers with its length in seconds.
    pub fn save(&mut self, from: f64, to: f64, out: &mut (impl Write + ?Sized)) -> Result<f64> {
        let v = self.video();
        let key = |s: &&Sample| s.key;
        let first = v.samples.iter().filter(key).take_while(|s| v.at(s) <= from + NEAR).last().or_else(|| v.samples.iter().find(key));
        let begin = v.at(first.ok_or(CutError::Kind("no key frame"))?).max(0.0);
        if !from.is_finite() || !to.is_finite() {
            return no("no moment");
        }
        let to = to.min(self.secs());
        if to - begin < SHORTEST {
            return no("too short");
        }
        let parts: Vec<Part> = self.tracks.iter().filter_map(|t| Part::of(t, begin, to)).collect();
        // in the order of the original, so picture and sound stay side by side
        let mut runs: Vec<(usize, Run)> = parts.iter().enumerate().flat_map(|(i, p)| p.runs.iter().map(move |r| (i, *r))).collect();
        runs.sort_by_key(|r| r.1.at);
        let total =
            runs.iter().try_fold(0u64, |n, r| n.checked_add(r.1.size)).filter(|t| *t <= self.len).ok_or(CutError::Kind("samples lie over each other"))?;
        let wide = total + MAX_MOOV * 2 > u64::from(u32::MAX);
        let mdat = if wide { 16 } else { 8 };
        let places = |start: u64| {
            let mut at = start;
            let mut of: Vec<Vec<(u64, Run)>> = vec![Vec::new(); parts.len()];
            for (i, r) in &runs {
                of[*i].push((at, *r));
                at += r.size;
            }
            // a track's list follows its own samples, wherever they lie
            of.iter_mut().for_each(|l| l.sort_by_key(|x| x.1.first));
            of
        };
        let empty = self.moov(&parts, &places(0), to - begin, wide)?.len();
        let moov = self.moov(&parts, &places((self.ftyp.len() + empty + mdat) as u64), to - begin, wide)?;
        out.write_all(&self.ftyp)?;
        out.write_all(&moov)?;
        if wide {
            out.write_all(&[0, 0, 0, 1])?;
            out.write_all(b"mdat")?;
            out.write_all(&(total + 16).to_be_bytes())?;
        } else {
            out.write_all(&(total as u32 + 8).to_be_bytes())?;
            out.write_all(b"mdat")?;
        }
        let mut buf = vec![0u8; 1024 * 1024];
        for (_, r) in &runs {
            self.file.seek(SeekFrom::Start(r.at))?;
            let mut left = r.size;
            while left > 0 {
                let n = left.min(buf.len() as u64) as usize;
                self.file.read_exact(&mut buf[..n])?;
                out.write_all(&buf[..n])?;
                left -= n as u64;
            }
        }
        out.flush()?;
        Ok(to - begin)
    }

    fn moov(&self, parts: &[Part], places: &[Vec<(u64, Run)>], secs: f64, wide: bool) -> Result<Vec<u8>> {
        let clip = |s: f64| (s * f64::from(self.ticks)).round().max(0.0) as u64;
        let mut mvhd = self.mvhd.clone();
        set_length(&mut mvhd, false, clip(secs))?;
        let mut body = boxed(b"mvhd", &mvhd);
        for (p, at) in parts.iter().zip(places) {
            body.extend(boxed(b"trak", &p.trak(at, &clip, secs, wide)?));
        }
        Ok(boxed(b"moov", &body))
    }
}

// ---- writing

/// Samples that lie behind each other in the original.
#[derive(Clone, Copy)]
struct Run {
    at: u64,
    size: u64,
    first: usize,
    count: u32,
    desc: u32,
}

/// What is kept of a track.
struct Part<'a> {
    track: &'a Track,
    kept: &'a [Sample],
    end: u64,
    runs: Vec<Run>,
    /// Seconds of nothing before it starts, and the tick (from the first kept sample) it starts at.
    wait: f64,
    from: u64,
    /// Added to every `later`, so none is negative.
    shift: i64,
}

impl Part<'_> {
    fn of(t: &Track, begin: f64, to: f64) -> Option<Part<'_>> {
        let (a, b) = (t.tick(begin), t.tick(to));
        let all = &t.samples;
        let (first, end) = if t.video {
            let first = all.iter().rposition(|s| s.key && t.at(s) <= begin + 1e-6).or_else(|| all.iter().position(|s| s.key))?;
            // a frame may need others that are shown after it: the piece ends behind the last one that is needed
            (first, all.iter().rposition(|s| s.time as i64 + i64::from(s.later) < b)? + 1)
        } else {
            // a decoder of sound needs the piece before the first one to get going
            let n = all.partition_point(|s| (s.time as i64) <= a);
            (n.saturating_sub(2), all.partition_point(|s| (s.time as i64) < b))
        };
        let kept = all.get(first..end).filter(|k| !k.is_empty())?;
        let shift = -i64::from(kept.iter().map(|s| s.later).min().unwrap_or(0).min(0));
        let base = kept[0].time as i64;
        let start = a - base + shift;
        let mut runs: Vec<Run> = Vec::new();
        for (i, s) in kept.iter().enumerate() {
            match runs.last_mut().filter(|r| r.at + r.size == s.at && r.desc == s.desc) {
                Some(r) => {
                    r.size += u64::from(s.size);
                    r.count += 1;
                }
                None => runs.push(Run { at: s.at, size: s.size.into(), first: i, count: 1, desc: s.desc }),
            }
        }
        Some(Part {
            track: t,
            kept,
            end: all.get(end).map_or(t.end, |s| s.time),
            runs,
            wait: (-start).max(0) as f64 / f64::from(t.ticks),
            from: start.max(0) as u64,
            shift,
        })
    }

    fn trak(&self, at: &[(u64, Run)], clip: &dyn Fn(f64) -> u64, secs: f64, wide: bool) -> Result<Vec<u8>> {
        let t = self.track;
        let kept = self.kept;
        let steps = kept.iter().zip(kept.iter().skip(1).map(|s| s.time).chain([self.end])).map(|(s, next)| (next - s.time) as u32);
        let laters: Vec<u32> = kept.iter().map(|s| (i64::from(s.later) + self.shift).clamp(0, i64::from(u32::MAX)) as u32).collect();
        let mut stbl = t.stsd.clone();
        stbl.extend(table(b"stts", 0, &counted(steps)));
        if laters.iter().any(|l| *l != 0) {
            stbl.extend(table(b"ctts", 0, &counted(laters.into_iter())));
        }
        if kept.iter().any(|s| !s.key) {
            stbl.extend(table(b"stss", 0, &kept.iter().enumerate().filter(|(_, s)| s.key).map(|(i, _)| [i as u32 + 1]).collect::<Vec<_>>()));
        }
        let mut stsc: Vec<[u32; 3]> = Vec::new();
        for (i, (_, r)) in at.iter().enumerate() {
            if stsc.last().is_none_or(|l| l[1] != r.count || l[2] != r.desc) {
                stsc.push([i as u32 + 1, r.count, r.desc]);
            }
        }
        stbl.extend(table(b"stsc", 0, &stsc));
        let mut stsz = vec![0; 8];
        stsz.extend((kept.len() as u32).to_be_bytes());
        stsz.extend(kept.iter().flat_map(|s| s.size.to_be_bytes()));
        stbl.extend(boxed(b"stsz", &stsz));
        stbl.extend(if wide {
            table(b"co64", 0, &at.iter().map(|x| [(x.0 >> 32) as u32, x.0 as u32]).collect::<Vec<_>>())
        } else {
            table(b"stco", 0, &at.iter().map(|x| [x.0 as u32]).collect::<Vec<_>>())
        });

        // "in this very file"
        let mut minf = t.kind.clone();
        minf.extend(boxed(b"dinf", &boxed(b"dref", &[&[0, 0, 0, 0, 0, 0, 0, 1], &boxed(b"url ", &[0, 0, 0, 1])[..]].concat())));
        minf.extend(boxed(b"stbl", &stbl));
        let mut mdhd = t.mdhd.clone();
        set_length(&mut mdhd, false, self.end - kept[0].time)?;
        let mut mdia = boxed(b"mdhd", &mdhd);
        mdia.extend(&t.hdlr);
        mdia.extend(boxed(b"minf", &minf));

        let mut edits = Vec::new();
        let waits = clip(self.wait);
        if waits > 0 {
            edits.push([waits as u32, u32::MAX, 0x1_0000]);
        }
        let from = u32::try_from(self.from).map_err(|_| CutError::Kind("a start that is too late"))?;
        edits.push([(clip(secs).saturating_sub(waits)) as u32, from, 0x1_0000]);
        let mut tkhd = t.tkhd.clone();
        set_length(&mut tkhd, true, clip(secs))?;
        let mut trak = boxed(b"tkhd", &tkhd);
        trak.extend(boxed(b"edts", &table(b"elst", 0, &edits)));
        trak.extend(boxed(b"mdia", &mdia));
        Ok(trak)
    }
}

/// `[how many, value]` for equal values behind each other.
fn counted(values: impl Iterator<Item = u32>) -> Vec<[u32; 2]> {
    let mut out: Vec<[u32; 2]> = Vec::new();
    for v in values {
        match out.last_mut().filter(|l| l[1] == v) {
            Some(l) => l[0] += 1,
            None => out.push([1, v]),
        }
    }
    out
}

#[cfg(test)]
#[path = "mp4cut_tests.rs"]
mod tests;
