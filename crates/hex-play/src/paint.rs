//! How it looks: the counter and the open overlay as lists of plates and words, in the measures of Hex's own page (`ui/css/base.css`,
//! `hints.css`): a unit is 1/1440 of the height of the screen, or 1/2560 of its width where that is less.
//!
//! A picture is cut into sheets: the empty rest of a screen has no memory, and a press draws again only what it changes.

use crate::menu::{Inner, Menu, Spot, CARDS, LINES};
use crate::wire::{Button, Can, Confirm, Corner, Kind, Line, Setup, Words};
use hex_frames::Live;
use hex_platform::padread::PadFamily;
use hex_platform::surface::{Area, Color, Item, Part, Rect, Scene, Sheet, Side};

const fn white(share: f32) -> Color {
    [255, 255, 255, (share * 255.0 + 0.5) as u8]
}
const TEXT: Color = white(1.0);
const SOFT: Color = white(0.88);
const DIM: Color = white(0.8);
const QUIET: Color = white(0.72);
const CARD: Color = [0x1e, 0x20, 0x25, 255];
const ROUND: Color = [0x2b, 0x2e, 0x35, 255];
const HINTS: Color = [0x0a, 0x0d, 0x12, 255];
const PLATE: Color = [0x14, 0x16, 0x1a, 255];
const CHOSEN: Color = [0xf2, 0xf2, 0xf2, 255];
const DARK: Color = [0, 0, 0, 255];

const NOTE: f32 = 28.0;
const READ: f32 = 30.0;
const CTL: f32 = 34.0;
const ROW: f32 = 38.0;
const HEAD: f32 = 48.0;
const EDGE: f32 = 230.0;
/// Room for the ring around what is chosen, and for the soft edge of a line.
const AIR: f32 = 12.0;
/// Every column of the shade is the same.
const COLUMNS: u32 = 8;

// the same drawings as in ui/js/icons.js
const FRIENDS: &str = r##"<circle cx="9" cy="8" r="3.6" fill="currentColor"/><path d="M2.6 19.4c0-3.7 2.8-6 6.4-6s6.4 2.3 6.4 6z" fill="currentColor"/><circle cx="16.6" cy="9" r="2.7" fill="currentColor" fill-opacity=".7"/><path d="M17.2 13.6c2.7.2 4.2 2.1 4.2 4.6h-4.1c0-1.8-.5-3.3-1.5-4.3.4-.2.9-.3 1.4-.3z" fill="currentColor" fill-opacity=".7"/>"##;
const MIC: &str = r##"<rect x="9" y="3" width="6" height="11" rx="3" fill="currentColor"/><path d="M5.6 11.4a6.4 6.4 0 0 0 12.8 0M12 17.8V21" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/>"##;
const TROPHY: &str = r##"<path d="M7 3.5h10V9a5 5 0 0 1-10 0V3.5Z" fill="currentColor"/><path d="M7 5.6H4v1.6a3.8 3.8 0 0 0 3.4 3.8M17 5.6h3v1.6a3.8 3.8 0 0 1-3.4 3.8" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/><rect x="10.9" y="13.6" width="2.2" height="3.6" fill="currentColor"/><rect x="7.8" y="17" width="8.4" height="3.4" rx="1.2" fill="currentColor"/>"##;
const CLOCK: &str = r##"<circle cx="12" cy="12" r="8.6" fill="none" stroke="currentColor" stroke-width="2.2"/><path d="M12 7.4V12l3.2 2.2" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/>"##;
const HOME: &str = r##"<path d="M4 11.4 12 4.6l8 6.8V20h-5.4v-5.2H9.4V20H4Z" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linejoin="round"/>"##;
const PICTURE: &str = r##"<rect x="3" y="4.6" width="18" height="14.8" rx="3" fill="none" stroke="currentColor" stroke-width="2"/><circle cx="8.4" cy="9.8" r="1.7" fill="currentColor"/><path d="m4 17.6 5-4.4 3.2 2.6 4-4.2 4.6 4.6" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round"/>"##;
const CAMERA: &str = r##"<path d="M8.6 5h6.8l1.5 2.4h2.3A1.8 1.8 0 0 1 21 9.2v8a1.8 1.8 0 0 1-1.8 1.8H4.8A1.8 1.8 0 0 1 3 17.2v-8a1.8 1.8 0 0 1 1.8-1.8h2.3Z" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linejoin="round"/><circle cx="12" cy="13" r="3.2" fill="none" stroke="currentColor" stroke-width="2.1"/>"##;
const PEN: &str = r##"<path d="M4.5 19.5l.9-4.2L15.8 4.9a1.9 1.9 0 0 1 2.7 0l.6.6a1.9 1.9 0 0 1 0 2.7L8.7 18.6z" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linejoin="round"/>"##;
const SPEAKER: &str = r##"<rect x="6" y="3" width="12" height="18" rx="2.6" fill="none" stroke="currentColor" stroke-width="2.2"/><circle cx="12" cy="14.5" r="3" fill="none" stroke="currentColor" stroke-width="2.2"/><circle cx="12" cy="7.4" r="1.3" fill="currentColor"/>"##;
const EXIT: &str = r##"<path d="M13.5 4H6.2A1.7 1.7 0 0 0 4.5 5.7v12.6A1.7 1.7 0 0 0 6.2 20h7.3M10 12h10m0 0-3.6-3.6M20 12l-3.6 3.6" fill="none" stroke="currentColor" stroke-width="2.3" stroke-linecap="round" stroke-linejoin="round"/>"##;
const BESIDE: &str = r##"<rect x="2.8" y="5" width="12.4" height="14" rx="2.4" fill="none" stroke="currentColor" stroke-width="2.2"/><path d="M18.4 5.4a2.2 2.2 0 0 1 2.2 2.2v8.8a2.2 2.2 0 0 1-2.2 2.2" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/>"##;
const CROSS: &str = r##"<path d="M7.5 7.5l9 9M16.5 7.5l-9 9" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/>"##;
const CIRCLE: &str = r##"<circle cx="12" cy="12" r="5.1" fill="none" stroke="currentColor" stroke-width="1.8"/>"##;

/// How wide a line is: `(text, size, bold)`.
pub type Measure<'a> = &'a mut dyn FnMut(&str, f32, bool) -> f32;

/// What the person has in the hands, for the marks at the bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hand {
    Keys,
    Pad(PadFamily),
}

impl Confirm {
    pub fn is_right(self, f: PadFamily) -> bool {
        self == Confirm::Right || self == Confirm::Auto && f == PadFamily::Nintendo
    }
}

fn unit(w: u32, h: u32) -> f32 {
    (w as f32 / 2560.0).min(h as f32 / 1440.0)
}

struct Draw<'a> {
    u: f32,
    /// The unit of text.
    t: f32,
    out: Scene,
    measure: Measure<'a>,
}

impl Draw<'_> {
    /// What is drawn from now on belongs to this part. `area` is all it may need; what lies outside of the screen is left out.
    fn sheet(&mut self, part: Part, area: Rect) {
        let cut = |v: f32, max: u32| v.clamp(0.0, max as f32) as u32;
        let (w, h) = (self.out.width, self.out.height);
        let (left, top) = (cut(area.x.floor(), w), cut(area.y.floor(), h));
        let (right, bottom) = (cut((area.x + area.w).ceil(), w).max(left + 1), cut((area.y + area.h).ceil(), h).max(top + 1));
        let at = Area { left: left as i32, top: top as i32, width: right - left, height: bottom - top };
        self.out.sheets.push(Sheet { part, at, columns: None, items: Vec::new() });
    }
    /// The same with air around it.
    fn around(&mut self, part: Part, r: Rect) {
        let a = AIR * self.u;
        self.sheet(part, Rect { x: r.x - a, y: r.y - a, w: r.w + 2.0 * a, h: r.h + 2.0 * a });
    }
    fn put(&mut self, i: Item) {
        if let Some(s) = self.out.sheets.last_mut() {
            s.items.push(i);
        }
    }
    fn plate(&mut self, area: Rect, round: f32, color: Color) {
        self.put(Item::Plate { area, round, color });
    }
    /// Around what is chosen, as everywhere in Hex.
    fn ring(&mut self, r: Rect, round: f32) {
        let i = 8.0 * self.u;
        let area = Rect { x: r.x - i, y: r.y - i, w: r.w + 2.0 * i, h: r.h + 2.0 * i };
        self.put(Item::Ring { area, round: round + i, width: 4.0 * self.u, color: white(0.94) });
    }
    fn icon(&mut self, area: Rect, svg: &'static str, opacity: f32) {
        self.put(Item::Icon { area, svg, opacity });
    }
    fn words(&mut self, area: Rect, text: &str, (size, bold): (f32, bool), side: Side, color: Color) {
        if !text.is_empty() {
            self.put(Item::Words { area, text: text.into(), size: size * self.t, bold, side, color });
        }
    }
    fn width(&mut self, text: &str, (size, bold): (f32, bool)) -> f32 {
        (self.measure)(text, size * self.t, bold)
    }
    fn title(&mut self, r: Rect, svg: &'static str, text: &str) {
        let (u, i) = (self.u, 40.0 * self.u);
        self.icon(Rect { w: i, h: i, ..r }, svg, 0.72);
        // the letters keep their tails: a line is higher than the picture when the text is large
        let h = (1.4 * NOTE * self.t).max(i);
        self.words(Rect { x: r.x + i + 18.0 * u, y: r.y + (i - h) / 2.0, w: r.w - i - 18.0 * u, h }, text, (NOTE, false), Side::Left, QUIET);
    }
}

fn picture(k: Kind) -> &'static str {
    match k {
        Kind::Friends => FRIENDS,
        Kind::Call => MIC,
        Kind::Trophies => TROPHY,
        Kind::Today => CLOCK,
        Kind::Note => PEN,
        Kind::Beside => BESIDE,
    }
}

/// The time on the wall; `now` in seconds since 1970.
fn clock(now: i64, offset: i32, half_day: bool) -> String {
    let m = (now.div_euclid(60) + i64::from(offset)).rem_euclid(24 * 60);
    let (h, m) = (m / 60, m % 60);
    if half_day {
        return format!("{}:{m:02} {}", (h + 11) % 12 + 1, if h < 12 { "AM" } else { "PM" });
    }
    format!("{h:02}:{m:02}")
}

pub struct Look<'a> {
    pub menu: &'a Menu,
    pub setup: &'a Setup,
    pub hand: Hand,
    pub live: Option<Live>,
    pub now: i64,
}

/// The open overlay over a whole screen.
pub fn overlay(l: &Look, (width, height): (u32, u32), measure: Measure) -> Scene {
    let u = unit(width, height);
    let mut d = Draw { u, t: u * l.setup.text.clamp(1.0, 1.25), out: Scene { width, height, sheets: Vec::new() }, measure };
    let (w, h) = (width as f32, height as f32);
    let shade = |share: f32| [8, 11, 17, (share * 255.0) as u8];
    let stops = vec![(0.0, shade(0.0)), (0.32, shade(0.5)), (0.62, shade(0.84)), (1.0, shade(0.9))];
    let area = Rect { x: 0.0, y: h * 0.38, w, h: h * 0.62 };
    d.sheet(Part::Shade, area);
    d.put(Item::Shade { area, stops });
    d.out.sheets.iter_mut().for_each(|s| s.columns = Some(COLUMNS));

    // on a very wide screen everything stays together in the middle
    let span = w.min(2560.0 * u) - 2.0 * EDGE * u;
    let left = (w - span) / 2.0;
    let time = clock(l.now, l.setup.offset, l.setup.half_day);
    d.sheet(Part::Clock, Rect { x: left + span - 420.0 * u, y: 50.0 * u, w: 420.0 * u, h: 78.0 * u });
    // the game behind it may be snow; digits have no tails and stand a little higher than letters would
    let (pad, long) = (28.0 * u, d.width(&time, (HEAD, false)));
    let plate = Rect { x: left + span - long - 2.0 * pad, y: 50.0 * u, w: long + 2.0 * pad, h: 78.0 * u };
    d.plate(plate, plate.h / 2.0, HINTS);
    d.words(Rect { x: left + span - 420.0 * u, w: 420.0 * u - pad, h: 73.0 * u, ..plate }, &time, (HEAD, false), Side::Right, TEXT);
    let gap = 28.0 * u;
    let wide = (span - gap * (CARDS - 1) as f32) / CARDS as f32;
    match l.menu.inner() {
        None => {
            cards(&mut d, l, (left, h - 626.0 * u), (span, wide, gap));
            buttons(&mut d, l, (left + span / 2.0, h - 272.0 * u), gap);
        }
        Some(i) => {
            let across = 2.0 * wide + gap;
            inner(&mut d, l, i, Rect { x: left + (span - across) / 2.0, y: h - 176.0 * u, w: across, h: 0.0 });
        }
    }
    hints(&mut d, l, w / 2.0, h - 22.0 * u);
    if l.setup.warn && l.menu.inner().is_none() && matches!(l.hand, Hand::Pad(_)) {
        hears(&mut d, &l.setup.words.hears, left, 50.0 * u);
    }
    d.out
}

fn cards(d: &mut Draw, l: &Look, (left, top): (f32, f32), (span, wide, gap): (f32, f32, f32)) {
    let (u, t, all) = (d.u, d.t, l.menu.cards());
    if all.is_empty() {
        return;
    }
    let used = wide * all.len() as f32 + gap * (all.len() - 1) as f32;
    let first = left + (span - used) / 2.0;
    d.around(Part::Cards, Rect { x: first, y: top, w: used, h: 300.0 * u });
    for (i, c) in all.iter().enumerate() {
        let r = Rect { x: first + (wide + gap) * i as f32, y: top, w: wide, h: 300.0 * u };
        d.plate(r, 26.0 * u, CARD);
        let pad = 36.0 * u;
        let inside = Rect { x: r.x + pad, y: r.y + pad, w: r.w - 2.0 * pad, h: 0.0 };
        d.title(inside, picture(c.kind), &c.title);
        let ran = l.live.and_then(|v| v.word).filter(|_| c.ran).map(|w| l.setup.words.ran(w));
        let note = ran.unwrap_or(&c.note);
        // a card without a note does not hang in the air
        let (low, high) = (r.y + r.h - pad, 1.3 * READ * t);
        d.words(Rect { y: low - high, h: high, ..inside }, note, (READ, false), Side::Left, DIM);
        let low = if note.is_empty() { low } else { low - high - 8.0 * u };
        // two lines before a word is cut
        let each = 1.25 * ROW * t;
        let (first, second) = halves(&c.head, inside.w, &mut |s| d.width(s, (ROW, true)));
        for (n, text) in [second, first].into_iter().filter(|s| !s.is_empty()).enumerate() {
            d.words(Rect { y: low - each * (n + 1) as f32, h: each, ..inside }, text, (ROW, true), Side::Left, TEXT);
        }
        if l.menu.spot() == Spot::Card(i) {
            d.ring(r, 26.0 * u);
        }
    }
}

/// One line where it fits, else two as even as can be: no word stands alone under a full line.
fn halves<'a>(s: &'a str, wide: f32, width: &mut dyn FnMut(&str) -> f32) -> (&'a str, &'a str) {
    if width(s) <= wide {
        return (s, "");
    }
    let (mut best, mut full) = (None, None);
    for (i, _) in s.match_indices(' ') {
        let (first, second) = (width(&s[..i]), width(&s[i + 1..]));
        if first > wide {
            break;
        }
        full = Some(i);
        let longer = first.max(second);
        if longer <= wide && best.is_none_or(|(_, w)| longer < w) {
            best = Some((i, longer));
        }
    }
    best.map(|(i, _)| i).or(full).map_or((s, ""), |i| (&s[..i], &s[i + 1..]))
}

fn buttons(d: &mut Draw, l: &Look, (middle, top): (f32, f32), gap: f32) {
    let (u, all) = (d.u, l.menu.buttons());
    if all.is_empty() {
        return;
    }
    let size = 96.0 * u;
    let used = size * all.len() as f32 + gap * (all.len() - 1) as f32;
    d.around(Part::Buttons, Rect { x: middle - used / 2.0, y: top, w: used, h: size });
    for (i, b) in all.iter().enumerate() {
        let r = Rect { x: middle - used / 2.0 + (size + gap) * i as f32, y: top, w: size, h: size };
        d.plate(r, size / 2.0, ROUND);
        let svg = match b {
            Button::Home => HOME,
            Button::Shot => CAMERA,
            Button::Pictures => PICTURE,
            Button::Sound => SPEAKER,
            Button::Quit => EXIT,
        };
        let i2 = 26.0 * u;
        d.icon(Rect { x: r.x + i2, y: r.y + i2, w: 44.0 * u, h: 44.0 * u }, svg, 1.0);
        if l.menu.spot() == Spot::Button(i) {
            d.ring(r, size / 2.0);
        }
    }
}

fn wish(c: Can, w: &Words) -> &str {
    match c {
        Can::Join => &w.join,
        Can::Invite => &w.invite,
        Can::Write => &w.write,
        Can::Open => &w.open,
        Can::Mic | Can::Ear => &w.switch,
        Can::Leave => &w.leave,
    }
}

/// The lines that are seen, the chosen one among them in the middle.
fn seen(all: usize, at: usize) -> std::ops::Range<usize> {
    let from = at.saturating_sub(LINES / 2).min(all.saturating_sub(LINES));
    from..(from + LINES).min(all)
}

/// A row that can be chosen, as in the menus of Hex. The place for its words.
fn choice(d: &mut Draw, r: Rect, on: bool) -> Rect {
    let (out, round) = (28.0 * d.u, 20.0 * d.u);
    if on {
        d.plate(Rect { x: r.x - out, w: r.w + 2.0 * out, ..r }, round, CHOSEN);
    }
    r
}

/// One plate in place of both rows; `at.y` is its lower edge.
fn inner(d: &mut Draw, l: &Look, what: Inner, at: Rect) {
    let (u, t, words) = (d.u, d.t, &l.setup.words);
    let (pad, line) = (44.0 * u, 68.0 * t);
    let plate = |d: &mut Draw, high: f32| {
        let r = Rect { y: at.y - high - 2.0 * pad, h: high + 2.0 * pad, ..at };
        d.sheet(Part::Panel, r);
        d.plate(r, 26.0 * u, CARD);
        Rect { x: r.x + pad, y: r.y + pad, w: r.w - 2.0 * pad, h: line }
    };
    match what {
        Inner::Lines { card, at } => {
            let Some(c) = l.menu.card(card) else { return };
            let (seen, walks) = (seen(c.lines.len(), at), l.menu.walks(card));
            let mut r = plate(d, 76.0 * u + line * seen.len() as f32);
            d.title(r, picture(c.kind), &c.title);
            if c.lines.len() > LINES {
                let of = words.of.replace("{n}", &(at + 1).to_string()).replace("{m}", &c.lines.len().to_string());
                d.words(Rect { x: r.x + r.w - 300.0 * u, y: r.y - 6.0 * u, w: 300.0 * u, h: 52.0 * u }, &of, (NOTE, false), Side::Right, QUIET);
            }
            r.y += 76.0 * u;
            for (i, Line { name, note, .. }) in c.lines.iter().enumerate().skip(seen.start).take(seen.len()) {
                let on = walks && i == at;
                let r2 = choice(d, r, on);
                let right = if note.is_empty() { 0.0 } else { (d.width(note, (READ, false)) + 24.0 * u).min(r2.w / 2.0) };
                d.words(Rect { w: r2.w - right, ..r2 }, name, (READ, on), Side::Left, if on { DARK } else { SOFT });
                d.words(Rect { x: r2.x + r2.w - right, w: right, ..r2 }, note, (READ, false), Side::Right, if on { DARK } else { QUIET });
                r.y += line;
            }
        }
        Inner::Friend { card, who, at } => {
            let Some(f) = l.menu.friend(card, who) else { return };
            let (first, each) = (64.0 * t, 84.0 * t);
            let top = first + if f.note.is_empty() { 0.0 } else { 52.0 * t } + 28.0 * u;
            let r = plate(d, top + each * f.can.len() as f32);
            d.words(Rect { h: first, ..r }, &f.name, (ROW, true), Side::Left, TEXT);
            d.words(Rect { y: r.y + first, h: 52.0 * t, ..r }, &f.note, (READ, false), Side::Left, DIM);
            for (i, c) in f.can.iter().enumerate() {
                let r = choice(d, Rect { y: r.y + top + each * i as f32, h: each, ..r }, i == at);
                d.words(r, wish(*c, words), (CTL, i == at), Side::Left, if i == at { DARK } else { TEXT });
            }
        }
        Inner::Wait { .. } => {
            let r = plate(d, 64.0 * t);
            d.words(Rect { h: 64.0 * t, ..r }, &words.wait, (ROW, true), Side::Left, TEXT);
        }
        Inner::Answer { .. } => {
            let a = l.menu.answered();
            let (note, write) = (if a.note.is_empty() { 0.0 } else { 52.0 * t }, if a.write { 84.0 * t + 28.0 * u } else { 0.0 });
            let r = plate(d, 64.0 * t + note + write);
            d.words(Rect { h: 64.0 * t, ..r }, &a.head, (ROW, true), Side::Left, TEXT);
            d.words(Rect { y: r.y + 64.0 * t, h: 52.0 * t, ..r }, &a.note, (READ, false), Side::Left, DIM);
            if a.write {
                let r = choice(d, Rect { y: r.y + 64.0 * t + note + 28.0 * u, h: 84.0 * t, ..r }, true);
                d.words(r, &words.to_chat, (CTL, true), Side::Left, DARK);
            }
        }
        Inner::Sound => {
            let Some(s) = l.menu.sound() else { return };
            let r = plate(d, 76.0 * u + 84.0 * t + 34.0 * u);
            d.title(r, SPEAKER, &words.sound);
            let now = words.percent.replace("{n}", &s.percent.to_string());
            let color = if s.muted { QUIET } else { TEXT };
            let r2 = Rect { y: r.y + 60.0 * u, h: 84.0 * t, ..r };
            d.words(r2, &now, (HEAD, true), Side::Left, color);
            d.words(r2, &words.louder, (READ, false), Side::Right, QUIET);
            let bar = Rect { y: r.y + 76.0 * u + 84.0 * t + 8.0 * u, h: 12.0 * u, ..r };
            d.plate(bar, bar.h / 2.0, white(0.2));
            if s.percent > 0 {
                let w = (bar.w * f32::from(s.percent.min(100)) / 100.0).max(bar.h);
                d.plate(Rect { w, ..bar }, bar.h / 2.0, if s.muted { white(0.4) } else { TEXT });
            }
        }
        Inner::Quit { leave } => {
            let high = 96.0 * t;
            let mut r = plate(d, 64.0 * t + 52.0 * t + 28.0 * u + 2.0 * high);
            d.words(Rect { h: 64.0 * t, ..r }, &words.quit_ask, (HEAD, true), Side::Left, TEXT);
            d.words(Rect { y: r.y + 64.0 * t, h: 52.0 * t, ..r }, &words.quit_note, (READ, false), Side::Left, DIM);
            r = Rect { y: r.y + 116.0 * t + 28.0 * u, h: high, ..r };
            for (text, on) in [(&words.quit_stay, !leave), (&words.quit, leave)] {
                let r2 = choice(d, r, on);
                d.words(r2, text, (CTL, on), Side::Left, if on { DARK } else { TEXT });
                r.y += high;
            }
        }
    }
}

/// Opposite the clock: the pad moves the game behind the overlay as well.
fn hears(d: &mut Draw, text: &str, left: f32, top: f32) {
    let (pad, high) = (28.0 * d.u, 78.0 * d.u);
    let r = Rect { x: left, y: top, w: d.width(text, (READ, false)) + 2.0 * pad + 4.0 * d.u, h: high };
    d.sheet(Part::Note, r);
    d.plate(r, high / 2.0, HINTS);
    d.words(Rect { x: r.x + pad, w: r.w - 2.0 * pad, ..r }, text, (READ, false), Side::Left, SOFT);
}

fn hints(d: &mut Draw, l: &Look, middle: f32, low: f32) {
    let (u, t, words) = (d.u, d.t, &l.setup.words);
    let yes = match (l.menu.inner(), l.menu.spot()) {
        (Some(Inner::Sound), _) if l.menu.sound().is_some_and(|s| s.muted) => &words.unmute,
        (Some(Inner::Sound), _) => &words.mute,
        (Some(Inner::Lines { card, at }), _) => match l.menu.card(card).and_then(|c| c.lines.get(at)).map(|l| &l.can[..]) {
            Some([one]) => wish(*one, words),
            _ => &words.choose,
        },
        // the one button says itself what it does
        (Some(_), _) => &words.choose,
        (None, Spot::Card(_)) => &words.open,
        // the round buttons have no words of their own, so the one that is chosen says here what it does
        (None, Spot::Button(i)) => match l.menu.buttons().get(i) {
            Some(Button::Home) => &words.home,
            Some(Button::Shot) => &words.shot,
            Some(Button::Pictures) => &words.pictures,
            Some(Button::Sound) => &words.sound,
            Some(Button::Quit) | None => &words.quit,
        },
    };
    let no = if l.menu.inner().is_some() { &words.back } else { &words.to_game };
    let all: Vec<(bool, &str)> = [(true, yes), (false, no)].into_iter().filter(|(y, _)| !y || l.menu.has_yes()).collect();
    let cap = 40.0 * t;
    let key = |y: bool| if y { "Enter" } else { "Esc" };
    let mut sizes = Vec::new();
    for (y, text) in &all {
        let mark = if l.hand == Hand::Keys { (d.width(key(*y), (24.0, true)) + 24.0 * u).max(cap) } else { cap };
        sizes.push((mark, d.width(text, (READ, false))));
    }
    let (between, near, pad) = (44.0 * u, 12.0 * u, 34.0 * u);
    let used: f32 = sizes.iter().map(|(m, w)| m + near + w).sum::<f32>() + between * (all.len() - 1) as f32;
    let high = cap + 24.0 * u;
    // as wide for every hint of usual length: another word is no new sheet
    let sheet = (used + 2.0 * pad).max(1000.0 * u);
    d.sheet(Part::Hints, Rect { x: middle - sheet / 2.0, y: low - high, w: sheet, h: high });
    d.plate(Rect { x: middle - used / 2.0 - pad, y: low - high, w: used + 2.0 * pad, h: high }, high / 2.0, HINTS);
    let mut x = middle - used / 2.0;
    for ((y, text), (mark, w)) in all.iter().zip(sizes) {
        let r = Rect { x, y: low - high + 12.0 * u, w: mark, h: cap };
        match l.hand {
            Hand::Keys => {
                d.put(Item::Ring { area: r, round: 9.0 * u, width: 2.5 * u, color: white(0.7) });
                d.words(r, key(*y), (24.0, true), Side::Middle, TEXT);
            }
            Hand::Pad(f) => {
                d.put(Item::Ring { area: r, round: cap / 2.0, width: 2.5 * u, color: white(0.7) });
                let right = l.setup.confirm.is_right(f) == *y;
                match (f, right) {
                    (PadFamily::Sony, false) => d.icon(r, CROSS, 1.0),
                    (PadFamily::Sony, true) => d.icon(r, CIRCLE, 1.0),
                    (PadFamily::Xbox, false) | (PadFamily::Nintendo, true) => d.words(r, "A", (22.0, true), Side::Middle, TEXT),
                    (PadFamily::Xbox, true) | (PadFamily::Nintendo, false) => d.words(r, "B", (22.0, true), Side::Middle, TEXT),
                }
            }
        }
        d.words(Rect { x: x + mark + near, w: w + 4.0 * u, ..r }, text, (READ, false), Side::Left, SOFT);
        x += mark + near + w + between;
    }
}

fn tenths(v: f64, comma: &str) -> String {
    let n = (v * 10.0).round() as u64;
    format!("{}{comma}{}", n / 10, n % 10)
}

/// The words of the counter: frames, and the share of time in stutters once it is known.
pub fn counted(l: &Live, setup: &Setup) -> (String, String) {
    let words = &setup.words;
    let lost = l.lost.map(|v| words.stutters.replace("{n}", &tenths(v * 100.0, &words.comma)));
    (words.fps.replace("{n}", &format!("{:.0}", l.fps)), lost.unwrap_or_default())
}

/// Where the counter lies on a screen; as wide as its longest words, so that it never has to be made anew.
pub fn counter_area(screen: Area, corner: Corner, setup: &Setup, measure: Measure) -> Area {
    let u = unit(screen.width, screen.height).max(0.5);
    let t = u * setup.text.clamp(1.0, 1.25);
    let (a, b) = counted(&Live { fps: 8888.0, lost: Some(8.888), word: None }, setup);
    let wide = measure(&a, READ * t, true) + measure(&b, READ * t, false) + (28.0 + 48.0) * u;
    let (w, h) = (wide.ceil() as u32, (1.35 * READ * t + 20.0 * u).ceil() as u32);
    let (x, y) = ((40.0 * u) as i32, (36.0 * u) as i32);
    let (right, bottom) = (screen.left + screen.width as i32 - x - w as i32, screen.top + screen.height as i32 - y - h as i32);
    let (left, top) = match corner {
        Corner::TopLeft => (screen.left + x, screen.top + y),
        Corner::TopRight => (right, screen.top + y),
        Corner::BottomLeft => (screen.left + x, bottom),
        Corner::BottomRight => (right, bottom),
    };
    Area { left, top, width: w, height: h }
}

pub fn counter(l: &Live, screen: Area, corner: Corner, area: Area, setup: &Setup, measure: Measure) -> Scene {
    let u = unit(screen.width, screen.height).max(0.5);
    let t = u * setup.text.clamp(1.0, 1.25);
    let mut d = Draw { u, t, out: Scene { width: area.width, height: area.height, sheets: Vec::new() }, measure };
    d.sheet(Part::Counter, Rect { x: 0.0, y: 0.0, w: area.width as f32, h: area.height as f32 });
    let (a, b) = counted(l, setup);
    let (first, second) = (d.width(&a, (READ, true)), if b.is_empty() { 0.0 } else { d.width(&b, (READ, false)) + 28.0 * u });
    let wide = first + second + 48.0 * u;
    let x = if matches!(corner, Corner::TopRight | Corner::BottomRight) { area.width as f32 - wide } else { 0.0 };
    let r = Rect { x, y: 0.0, w: wide, h: area.height as f32 };
    d.plate(r, 20.0 * u, PLATE);
    let slack = 4.0 * u;
    d.words(Rect { x: x + 24.0 * u, w: first + slack, ..r }, &a, (READ, true), Side::Left, TEXT);
    d.words(Rect { x: x + 24.0 * u + first + 28.0 * u, w: second + slack, ..r }, &b, (READ, false), Side::Left, SOFT);
    d.out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menu::Press;
    use crate::wire::{Answer, Page};

    fn plain(text: &str, size: f32, _: bool) -> f32 {
        text.chars().count() as f32 * size / 2.0
    }
    fn setup() -> Setup {
        let words =
            Words { fps: "{n} к/с".into(), stutters: "рывки {n} %".into(), comma: ",".into(), smooth: "плавно".into(), ..Words::default() };
        Setup { words, ..Setup::default() }
    }
    fn items(s: &Scene) -> impl Iterator<Item = &Item> {
        s.sheets.iter().flat_map(|s| &s.items)
    }
    fn texts(s: &Scene) -> Vec<&str> {
        items(s)
            .filter_map(|i| match i {
                Item::Words { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_time() {
        assert_eq!(clock(0, 180, false), "03:00");
        assert_eq!(clock(-60, 0, false), "23:59");
        assert_eq!([clock(0, 0, true), clock(43_200, 5, true), clock(46_800, 0, true)], ["12:00 AM", "12:05 PM", "1:00 PM"]);
    }

    #[test]
    fn the_counter_in_every_corner() {
        let (s, live) = (setup(), Live { fps: 117.6, lost: Some(0.0041), word: None });
        assert_eq!(counted(&live, &s), ("118 к/с".into(), "рывки 0,4 %".into()));
        assert_eq!(counted(&Live { lost: None, ..live }, &s).1, "", "nothing is said before it is known");
        for (width, height) in [(1920, 1080), (1280, 800), (3440, 1440), (640, 480)] {
            let screen = Area { left: -1920, top: 40, width, height };
            for c in [Corner::TopLeft, Corner::TopRight, Corner::BottomLeft, Corner::BottomRight] {
                let a = counter_area(screen, c, &s, &mut plain);
                assert!(a.left >= screen.left && a.top >= screen.top, "{a:?}");
                assert!(a.left + a.width as i32 <= screen.left + width as i32 && a.top + a.height as i32 <= screen.top + height as i32, "{a:?}");
                assert!(a.width * a.height < width * height / 8, "it stays small: {a:?}");
                for fps in [1.0, 60.0, 9999.0] {
                    let p = counter(&Live { fps, lost: Some(1.0), word: None }, screen, c, a, &s, &mut plain);
                    for i in items(&p) {
                        let (Item::Plate { area, .. } | Item::Words { area, .. }) = i else { panic!("{i:?}") };
                        assert!(area.x >= -0.5 && area.w <= a.width as f32 + 0.5, "{fps} {area:?} in {a:?}");
                    }
                }
            }
        }
    }

    fn area(i: &Item) -> Rect {
        let (Item::Shade { area, .. } | Item::Plate { area, .. } | Item::Ring { area, .. } | Item::Icon { area, .. } | Item::Words { area, .. }) = i;
        *area
    }

    /// What would be cut off, or drawn for nothing: every item inside its own sheet, every sheet on the screen, none over another but
    /// over the shade.
    fn is_whole(p: &Scene, what: &str) {
        let side = |s: &Sheet| (s.at.left as f32, s.at.top as f32, s.at.left as f32 + s.at.width as f32, s.at.top as f32 + s.at.height as f32);
        for (n, s) in p.sheets.iter().enumerate() {
            let (left, top, right, bottom) = side(s);
            assert!(left >= 0.0 && top >= 0.0 && right <= p.width as f32 && bottom <= p.height as f32, "{what}: {:?} {:?}", s.part, s.at);
            for i in &s.items {
                let a = area(i);
                let inside = a.x >= left - 0.01 && a.y >= top - 0.01 && a.x + a.w <= right + 0.01 && a.y + a.h <= bottom + 0.01;
                assert!(inside && a.w > 0.0 && a.h > 0.0, "{what} {:?} {:?}: {i:?}", s.part, s.at);
            }
            for o in p.sheets[n + 1..].iter().filter(|_| s.part != Part::Shade) {
                let (l, t, r, b) = side(o);
                assert!(l >= right || r <= left || t >= bottom || b <= top, "{what}: {:?} {:?} over {:?} {:?}", s.part, s.at, o.part, o.at);
            }
        }
    }

    const SCREENS: [(u32, u32); 6] = [(1920, 1080), (1280, 800), (3440, 1440), (3840, 2160), (1080, 1920), (640, 480)];

    #[test]
    fn everything_stays_on_every_screen() {
        use Press::{Down, Right, Yes};
        let mut page = crate::menu::tests::page();
        page.cards[0] = crate::menu::tests::friends(30);
        let words = Words {
            join: "Присоединиться".into(), invite: "Позвать".into(), write: "Написать".into(), of: "{n} из {m}".into(), ..setup().words
        };
        let s = Setup { text: 1.25, half_day: true, words, ..setup() };
        let long = Answer {
            who: 1, head: "Приглашение готово".into(), note: "Вставьте его в чат и отправьте".into(), write: true
        };
        for (keys, answer) in [
            (&[][..], None),
            (&[Yes, Down, Down][..], None),
            (&[Yes, Yes, Down], None),
            (&[Yes, Yes, Yes], None),
            (&[Yes, Yes, Yes], Some(long)),
            (&[Right, Yes], None),
            (&[Down, Right, Right, Yes], None),
            (&[Down, Right, Right, Right, Yes], None),
        ] {
            let mut m = Menu::new(page.clone());
            keys.iter().for_each(|k| _ = m.press(*k));
            answer.map(|a| m.answer(a));
            for size in SCREENS {
                for hand in [Hand::Keys, Hand::Pad(PadFamily::Sony), Hand::Pad(PadFamily::Nintendo)] {
                    let p = overlay(&Look { menu: &m, setup: &s, hand, live: None, now: 0 }, size, &mut plain);
                    is_whole(&p, &format!("{size:?} {:?}", m.inner()));
                }
            }
        }
    }

    /// Every pixel is there three times: drawn once, and twice for the screen.
    #[test]
    fn a_picture_needs_little_memory() {
        for (keys, most) in [(&[][..], 9), (&[Press::Yes], 9)] {
            let mut page = crate::menu::tests::page();
            page.cards = vec![crate::menu::tests::friends(6), page.cards[1].clone(), page.cards[2].clone(), page.cards[1].clone()];
            let mut m = Menu::new(page);
            keys.iter().for_each(|k| _ = m.press(*k));
            let p = overlay(&Look { menu: &m, setup: &setup(), hand: Hand::Keys, live: None, now: 0 }, (3840, 2160), &mut plain);
            let bytes: u64 = p.sheets.iter().map(|s| u64::from(s.size().0) * u64::from(s.size().1) * 4).sum();
            assert!(bytes < most << 20, "{bytes} of {}", 3840 * 2160 * 4);
        }
    }

    #[test]
    fn a_step_changes_only_what_it_has_to() {
        let mut m = Menu::new(crate::menu::tests::page());
        let s = Setup { words: Words { open: "o".into(), home: "h".into(), pictures: "p".into(), ..setup().words }, ..setup() };
        let mut after = |k: Option<Press>| {
            k.map(|k| m.press(k));
            overlay(&Look { menu: &m, setup: &s, hand: Hand::Keys, live: None, now: 0 }, (3840, 2160), &mut plain).sheets
        };
        let changed = |a: &[Sheet], b: &[Sheet]| b.iter().filter(|s| !a.contains(s)).map(|s| s.part).collect::<Vec<_>>();
        let (first, second) = (after(None), after(Some(Press::Right)));
        assert_eq!(changed(&first, &second), [Part::Cards]);
        assert_eq!(changed(&second, &after(Some(Press::Down))), [Part::Cards, Part::Buttons, Part::Hints]);
    }

    #[test]
    fn a_long_list_shows_the_chosen_line() {
        assert_eq!([seen(3, 2), seen(6, 5), seen(40, 0), seen(40, 20), seen(40, 39)], [0..3, 0..6, 0..6, 17..23, 34..40]);
    }

    #[test]
    fn how_it_runs_takes_the_place_of_the_note_when_it_is_known() {
        let mut page = crate::menu::tests::page();
        page.cards[2].ran = true;
        let (m, s) = (Menu::new(page), setup());
        let at = |live| {
            let p = overlay(&Look { menu: &m, setup: &s, hand: Hand::Keys, live, now: 0 }, (1920, 1080), &mut plain);
            texts(&p).contains(&"плавно")
        };
        let live = Live { fps: 60.0, lost: Some(0.0), word: Some(hex_frames::Word::Smooth) };
        assert_eq!([at(None), at(Some(Live { word: None, ..live })), at(Some(live))], [false, false, true]);
    }

    #[test]
    fn nothing_to_say_is_no_card_and_no_hint() {
        let (m, s) = (Menu::new(Page { buttons: vec![Button::Home], ..Page::default() }), setup());
        let p = overlay(&Look { menu: &m, setup: &s, hand: Hand::Keys, live: None, now: 0 }, (1920, 1080), &mut plain);
        let plates = items(&p).filter(|i| matches!(i, Item::Plate { .. })).count();
        assert_eq!(plates, 3, "one button, the hints and the time: {p:?}");
    }

    #[test]
    fn which_button_means_yes() {
        use PadFamily::*;
        assert_eq!([Xbox, Sony, Nintendo].map(|f| Confirm::Auto.is_right(f)), [false, false, true]);
        assert_eq!([Xbox, Nintendo].map(|f| Confirm::Bottom.is_right(f)), [false, false]);
        assert!(Confirm::Right.is_right(Sony));
    }
}
