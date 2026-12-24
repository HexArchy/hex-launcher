//! The arrangement of the displays of a Wayland desktop, apart from how it is read and set (`kscreen.rs`, `mutter.rs`): what one change
//! does to the rest of it, and the way back. X11 and Windows do this themselves; KWin and Mutter want the whole arrangement from the
//! program that changes it. Everything here is arithmetic, tested on every system.
//!
//! What the desktop says is not trusted: numbers have limits, and names and modes that are not plain words are left out, because they
//! are given back to a command line.

use crate::caps::{DisplayMode, DisplayPart, Screen};
use serde::{Deserialize, Serialize};

pub const MAX_SCREENS: usize = 16;
pub const MAX_MODES: usize = 1000;

#[derive(Debug, Clone, PartialEq)]
pub struct ModeLine {
    pub id: String,
    pub w: u32,
    pub h: u32,
    pub rate: f64,
    /// With a variable refresh rate (Mutter lists those as modes of their own).
    pub vrr: bool,
    /// Scales this mode may have; empty: any.
    pub scales: Vec<f64>,
}

impl ModeLine {
    pub fn plain(&self) -> DisplayMode {
        DisplayMode { width: self.w, height: self.h, refresh_hz: self.rate.round() as u32 }
    }

    pub fn sane(&self) -> bool {
        (1..=32768).contains(&self.w) && (1..=32768).contains(&self.h) && (1.0..=2000.0).contains(&self.rate) && plain_word(&self.id)
    }
}

/// A second display that shows the same picture (Mutter): handed back as it was found.
#[derive(Debug, Clone, PartialEq)]
pub struct Twin {
    pub id: String,
    pub mode: String,
    pub color: Option<u32>,
    pub range: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Out {
    /// The connector: "DP-1".
    pub id: String,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub scale: f64,
    /// KWin's and Mutter's own number, handed back unchanged.
    pub transform: u32,
    /// Stands on its side.
    pub turned: bool,
    /// 1 is the main display.
    pub rank: u32,
    pub hdr: Option<bool>,
    /// KWin: wide colours, which its settings switch together with HDR.
    pub wide: Option<bool>,
    /// Mutter: the colour mode and range in use, to be said again with every change.
    pub color: Option<u32>,
    pub range: Option<u32>,
    pub underscan: bool,
    pub modes: Vec<ModeLine>,
    pub now: usize,
    pub twins: Vec<Twin>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layout {
    pub outs: Vec<Out>,
    /// Positions count pixels of the mode, whatever the scale is.
    pub physical: bool,
    /// Every display has the same scale.
    pub one_scale: bool,
}

/// What is needed to put a display back exactly. Kept in the record on disk, so it is as untrusted as the rest: only what the desktop
/// offers at that moment is ever set from it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Before {
    id: String,
    w: u32,
    h: u32,
    rate: f64,
    #[serde(default)]
    vrr: bool,
    x: i32,
    y: i32,
    scale: f64,
    rank: u32,
    #[serde(default)]
    hdr: Option<bool>,
    #[serde(default)]
    wide: Option<bool>,
    #[serde(default)]
    color: Option<u32>,
}

/// Who decides about the displays of this Linux session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Desk {
    X11,
    Plasma,
    Gnome,
    /// Game Mode, or a compositor without a way in.
    Other,
}

/// `desktop` is `XDG_CURRENT_DESKTOP`: "KDE", "ubuntu:GNOME".
pub fn desk_of(game_mode: bool, wayland: bool, x11: bool, desktop: &str) -> Desk {
    let is = |n: &str| desktop.split(':').any(|d| d.eq_ignore_ascii_case(n));
    match (wayland, x11) {
        _ if game_mode => Desk::Other,
        (true, _) if is("KDE") => Desk::Plasma,
        (true, _) if is("GNOME") => Desk::Gnome,
        (false, true) => Desk::X11,
        _ => Desk::Other,
    }
}

/// Letters, digits and `-_@+.`: safe as part of an argument. What starts with a dash could be taken for an option.
pub fn plain_word(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && !s.starts_with('-') && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_@+.".contains(&b))
}

struct Rect {
    x: i64,
    y: i64,
    w: i64,
    h: i64,
}

impl Rect {
    fn overlaps(&self, o: &Rect) -> bool {
        self.x < o.x + o.w && o.x < self.x + self.w && self.y < o.y + o.h && o.y < self.y + self.h
    }

    /// They share a part of an edge.
    fn touches(&self, o: &Rect) -> bool {
        let side = (self.x + self.w == o.x || o.x + o.w == self.x) && self.y < o.y + o.h && o.y < self.y + self.h;
        let above = (self.y + self.h == o.y || o.y + o.h == self.y) && self.x < o.x + o.w && o.x < self.x + self.w;
        side || above
    }
}

impl Layout {
    pub fn screens(&self) -> Vec<Screen> {
        let main = self.outs.iter().min_by_key(|o| o.rank).map(|o| o.id.clone());
        self.outs
            .iter()
            .map(|o| Screen { id: o.id.clone(), name: o.name.clone(), main: Some(&o.id) == main.as_ref(), mode: o.modes[o.now].plain(), hdr: o.hdr })
            .collect()
    }

    pub fn out(&self, id: &str) -> Option<&Out> {
        self.outs.iter().find(|o| o.id == id)
    }

    /// The modes that can really be set, the one in use included.
    pub fn modes(&self, id: &str) -> Vec<DisplayMode> {
        let Some(o) = self.out(id) else { return Vec::new() };
        let mut all: Vec<DisplayMode> = Vec::new();
        for m in &o.modes {
            let p = m.plain();
            if !all.contains(&p) && (p == o.modes[o.now].plain() || self.with_mode(id, p).is_some()) {
                all.push(p);
            }
        }
        all
    }

    fn rect(&self, o: &Out) -> Rect {
        let m = &o.modes[o.now];
        let len = |n: u32| if self.physical { i64::from(n) } else { (f64::from(n) / o.scale).round() as i64 };
        let (w, h) = (len(m.w), len(m.h));
        let (w, h) = if o.turned { (h, w) } else { (w, h) };
        Rect { x: o.x.into(), y: o.y.into(), w, h }
    }

    fn overlapping(&self) -> bool {
        let r: Vec<Rect> = self.outs.iter().map(|o| self.rect(o)).collect();
        r.iter().enumerate().any(|(i, a)| r[i + 1..].iter().any(|b| a.overlaps(b)))
    }

    /// Every display can be reached from the first one, and the corner is at 0,0: what Mutter asks for.
    fn joined(&self) -> bool {
        let r: Vec<Rect> = self.outs.iter().map(|o| self.rect(o)).collect();
        let mut seen: Vec<usize> = (0..r.len().min(1)).collect();
        let mut i = 0;
        while i < seen.len() {
            let from = seen[i];
            seen.extend((0..r.len()).filter(|n| !seen.contains(n) && r[*n].touches(&r[from])).collect::<Vec<_>>());
            i += 1;
        }
        seen.len() == r.len() && r.iter().map(|r| r.x).min() == Some(0) && r.iter().map(|r| r.y).min() == Some(0)
    }

    fn change_mode(&self, id: &str, pick: usize, scale: Option<f64>) -> Option<Layout> {
        let i = self.outs.iter().position(|o| o.id == id)?;
        let o = &self.outs[i];
        if pick == o.now && scale.is_none_or(|s| same(s, o.scale)) {
            return Some(self.clone());
        }
        // both show one picture and need the same size
        if !o.twins.is_empty() {
            return None;
        }
        let mut new = self.clone();
        let scales = &o.modes[pick].scales;
        let want = scale.unwrap_or(o.scale);
        let fits = scales.iter().copied().min_by(|a, b| (a - want).abs().total_cmp(&(b - want).abs())).unwrap_or(want);
        if self.one_scale && self.outs.len() > 1 && !same(fits, o.scale) {
            return None;
        }
        (new.outs[i].now, new.outs[i].scale) = (pick, fits);
        let (was, is) = (self.rect(o), new.rect(&new.outs[i]));
        // what stood to the right or below moves along
        for (n, other) in self.outs.iter().enumerate().filter(|(n, _)| *n != i) {
            let r = self.rect(other);
            if r.x >= was.x + was.w {
                new.outs[n].x = i32::try_from(r.x + is.w - was.w).ok()?;
            } else if r.y >= was.y + was.h {
                new.outs[n].y = i32::try_from(r.y + is.h - was.h).ok()?;
            }
        }
        if new.overlapping() || (self.joined() && !new.joined()) {
            new.line_up()?;
        }
        Some(new)
    }

    /// The last resort: all in one row, in the order they had.
    fn line_up(&mut self) -> Option<()> {
        let mut order: Vec<usize> = (0..self.outs.len()).collect();
        order.sort_by_key(|i| (self.outs[*i].x, self.outs[*i].y));
        let mut x = 0;
        for i in order {
            (self.outs[i].x, self.outs[i].y) = (x, 0);
            x = i32::try_from(i64::from(x) + self.rect(&self.outs[i]).w).ok()?;
        }
        Some(())
    }

    /// `None`: this display does not have that mode, or cannot take it beside the others.
    pub fn with_mode(&self, id: &str, mode: DisplayMode) -> Option<Layout> {
        let o = self.out(id)?;
        let far = |m: &ModeLine| (m.rate - f64::from(mode.refresh_hz)).abs();
        // 59.94 and 60.00 are one choice: the one in use first, then a variable rate where there is one now
        let pick = (0..o.modes.len()).filter(|i| o.modes[*i].plain() == mode).min_by(|a, b| {
            let key = |i: usize| (i != o.now, o.modes[i].vrr != o.modes[o.now].vrr);
            key(*a).cmp(&key(*b)).then(far(&o.modes[*a]).total_cmp(&far(&o.modes[*b])))
        })?;
        self.change_mode(id, pick, None)
    }

    pub fn with_main(&self, id: &str) -> Option<Layout> {
        self.out(id)?;
        let mut new = self.clone();
        let mut order: Vec<usize> = (0..new.outs.len()).collect();
        order.sort_by_key(|i| (new.outs[*i].id != id, new.outs[*i].rank));
        for (n, i) in order.into_iter().enumerate() {
            new.outs[i].rank = n as u32 + 1;
        }
        Some(new)
    }

    pub fn with_hdr(&self, id: &str, on: bool) -> Option<Layout> {
        let mut new = self.clone();
        let o = new.outs.iter_mut().find(|o| o.id == id)?;
        o.hdr?;
        o.hdr = Some(on);
        o.wide = o.wide.map(|_| on);
        o.color = o.color.map(|_| u32::from(on));
        Some(new)
    }

    pub fn snapshot(&self) -> Option<String> {
        let all: Vec<Before> = self
            .outs
            .iter()
            .map(|o| {
                let m = &o.modes[o.now];
                let (hdr, wide, color) = (o.hdr, o.wide, o.color);
                Before { id: o.id.clone(), w: m.w, h: m.h, rate: m.rate, vrr: m.vrr, x: o.x, y: o.y, scale: o.scale, rank: o.rank, hdr, wide, color }
            })
            .collect();
        serde_json::to_string(&all).ok()
    }

    /// One thing of one display as the snapshot has it. `None`: it does not say, or that is not offered any more.
    pub fn put_back(&self, part: DisplayPart, id: &str, snapshot: &str) -> Option<Layout> {
        let all: Vec<Before> = serde_json::from_str(snapshot).ok().filter(|a: &Vec<Before>| a.len() <= MAX_SCREENS)?;
        let was = all.iter().find(|b| b.id == id)?;
        match part {
            DisplayPart::Mode => {
                let o = self.out(id)?;
                let pick = (0..o.modes.len())
                    .filter(|i| (o.modes[*i].w, o.modes[*i].h, o.modes[*i].plain().refresh_hz) == (was.w, was.h, was.rate.round() as u32))
                    .min_by(|a, b| {
                        let key = |i: usize| (o.modes[i].vrr != was.vrr, (o.modes[i].rate - was.rate).abs());
                        key(*a).0.cmp(&key(*b).0).then(key(*a).1.total_cmp(&key(*b).1))
                    })?;
                let scale = (0.25..=10.0).contains(&was.scale).then_some(was.scale);
                let moved = self.change_mode(id, pick, scale)?;
                // the exact places, if the same displays are there and everything still fits
                let mut exact = moved.clone();
                let same_ones = all.len() == exact.outs.len() && exact.outs.iter().all(|o| all.iter().any(|b| b.id == o.id));
                for (o, b) in exact.outs.iter_mut().filter_map(|o| all.iter().find(|b| b.id == o.id).map(|b| (o, b))) {
                    (o.x, o.y) = (b.x.clamp(-200_000, 200_000), b.y.clamp(-200_000, 200_000));
                }
                Some(if same_ones && !exact.overlapping() && (exact.joined() || !moved.joined()) { exact } else { moved })
            }
            DisplayPart::Main => {
                self.out(id)?;
                let mut new = self.clone();
                // a display that was not there then goes to the end
                let place = |o: &Out| (o.id != id, all.iter().find(|b| b.id == o.id).map_or(u32::MAX, |b| b.rank), o.rank);
                let mut order: Vec<usize> = (0..new.outs.len()).collect();
                order.sort_by_key(|i| place(&new.outs[*i]));
                for (n, i) in order.into_iter().enumerate() {
                    new.outs[i].rank = n as u32 + 1;
                }
                Some(new)
            }
            DisplayPart::Hdr => {
                let mut new = self.with_hdr(id, was.hdr?)?;
                let o = new.outs.iter_mut().find(|o| o.id == id)?;
                o.wide = o.wide.and(was.wide.or(o.wide));
                o.color = o.color.and(was.color.filter(|c| *c <= 2).or(o.color));
                Some(new)
            }
        }
    }
}

pub fn same(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.005
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn line(id: &str, w: u32, h: u32, rate: f64) -> ModeLine {
        ModeLine { id: id.into(), w, h, rate, vrr: false, scales: Vec::new() }
    }

    fn out(id: &str, x: i32, rank: u32, modes: Vec<ModeLine>) -> Out {
        Out {
            id: id.into(),
            name: id.into(),
            x,
            y: 0,
            scale: 1.0,
            transform: 0,
            turned: false,
            rank,
            hdr: Some(false),
            wide: Some(true),
            color: Some(0),
            range: None,
            underscan: false,
            modes,
            now: 0,
            twins: Vec::new(),
        }
    }

    fn tv_and_desk() -> Layout {
        let tv = vec![line("1", 3840, 2160, 59.94), line("2", 3840, 2160, 60.0), line("3", 1920, 1080, 120.0)];
        let mut l = Layout { outs: vec![out("TV", 0, 2, tv), out("DESK", 1920, 1, vec![line("1", 2560, 1440, 164.96)])], ..Default::default() };
        l.outs[0].scale = 2.0;
        l
    }

    const FHD120: DisplayMode = DisplayMode { width: 1920, height: 1080, refresh_hz: 120 };

    #[test]
    fn a_smaller_picture_pulls_its_neighbour_along_and_the_way_back_is_exact() {
        let was = tv_and_desk();
        let game = was.with_mode("TV", FHD120).unwrap();
        assert_eq!((game.outs[0].now, game.outs[1].x), (2, 960));
        assert_eq!(game.put_back(DisplayPart::Mode, "TV", &was.snapshot().unwrap()).unwrap(), was, "59.94, not 60");
        // the neighbour was taken away meanwhile
        let mut alone = game.clone();
        alone.outs.pop();
        let back = alone.put_back(DisplayPart::Mode, "TV", &was.snapshot().unwrap()).unwrap();
        assert_eq!((back.outs[0].now, back.outs[0].x), (0, 0));
    }

    #[test]
    fn displays_never_overlap_or_fall_apart() {
        let mut l = tv_and_desk();
        // the desk stands to the right of the lower part of the TV
        l.outs[0].scale = 1.0;
        (l.outs[1].x, l.outs[1].y) = (3840, 1500);
        assert!(l.joined());
        let new = l.with_mode("TV", FHD120).unwrap();
        assert!(new.joined() && !new.overlapping());
        assert_eq!((new.outs[1].x, new.outs[1].y), (1920, 0));
        // on top of each other
        (l.outs[1].x, l.outs[1].y) = (0, 2160);
        let new = l.with_mode("TV", FHD120).unwrap();
        assert_eq!((new.outs[1].x, new.outs[1].y), (0, 1080));
    }

    #[test]
    fn a_scale_the_mode_does_not_have() {
        let mut l = tv_and_desk();
        l.outs[0].modes[2].scales = vec![1.0, 1.25, 1.5];
        assert!(same(l.with_mode("TV", FHD120).unwrap().outs[0].scale, 1.5));
        l.one_scale = true;
        assert!(l.with_mode("TV", FHD120).is_none());
        assert_eq!(l.modes("TV").len(), 1, "what cannot be set is not offered");
    }

    #[test]
    fn main_and_hdr_go_and_come_back() {
        let was = tv_and_desk();
        let snap = was.snapshot().unwrap();
        let game = was.with_main("TV").unwrap().with_hdr("TV", true).unwrap();
        assert!(game.screens()[0].main && game.outs[0].hdr == Some(true) && game.outs[0].color == Some(1));
        let back = game.put_back(DisplayPart::Hdr, "TV", &snap).unwrap().put_back(DisplayPart::Main, "DESK", &snap).unwrap();
        assert_eq!(back, was, "wide colours that were on stay on");
        let mut none = was.clone();
        none.outs[0].hdr = None;
        assert!(none.with_hdr("TV", true).is_none());
    }

    #[test]
    fn a_mirrored_display_keeps_its_mode() {
        let mut l = tv_and_desk();
        l.outs[0].twins.push(Twin { id: "HDMI-2".into(), mode: "x".into(), color: None, range: None });
        assert!(l.with_mode("TV", FHD120).is_none());
        assert_eq!(l.modes("TV").len(), 1);
    }

    #[test]
    fn a_damaged_snapshot_sets_nothing() {
        let l = tv_and_desk();
        for s in ["", "[]", "{}", "[{\"id\":\"TV\"}]", &"[".repeat(5000)] {
            assert!(l.put_back(DisplayPart::Mode, "TV", s).is_none());
        }
        let s = l.snapshot().unwrap().replace("3840", "5000");
        assert!(l.put_back(DisplayPart::Mode, "TV", &s).is_none());
    }

    #[test]
    fn who_is_asked() {
        assert_eq!(desk_of(false, true, true, "KDE"), Desk::Plasma);
        assert_eq!(desk_of(false, true, true, "ubuntu:GNOME"), Desk::Gnome);
        assert_eq!(desk_of(false, false, true, "KDE"), Desk::X11);
        assert_eq!(desk_of(false, true, true, "sway"), Desk::Other);
        assert_eq!(desk_of(true, true, true, "KDE"), Desk::Other);
        assert_eq!(desk_of(false, false, false, ""), Desk::Other);
    }

    #[test]
    fn words_for_a_command_line() {
        for ok in ["DP-1", "HDMI-A-1", "3840x2160@119.880+vrr", "71"] {
            assert!(plain_word(ok), "{ok}");
        }
        for bad in ["", "-o", "a b", "a;b", "a/b", "é", &"x".repeat(65)] {
            assert!(!plain_word(bad), "{bad}");
        }
    }
}
