//! How it looks: the counter and the open overlay as lists of plates and words, in the measures of Hex's own page (`ui/css/base.css`,
//! `hints.css`): a unit is 1/1440 of the height of the screen, or 1/2560 of its width where that is less.

use crate::menu::{Inner, Menu, Spot, CARDS};
use crate::wire::{Button, Confirm, Corner, Kind, Setup};
use hex_frames::Live;
use hex_platform::padread::PadFamily;
use hex_platform::surface::{Area, Color, Item, Rect, Scene, Side};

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

// the same drawings as in ui/js/icons.js
const FRIENDS: &str = r##"<circle cx="9" cy="8" r="3.6" fill="currentColor"/><path d="M2.6 19.4c0-3.7 2.8-6 6.4-6s6.4 2.3 6.4 6z" fill="currentColor"/><circle cx="16.6" cy="9" r="2.7" fill="currentColor" fill-opacity=".7"/><path d="M17.2 13.6c2.7.2 4.2 2.1 4.2 4.6h-4.1c0-1.8-.5-3.3-1.5-4.3.4-.2.9-.3 1.4-.3z" fill="currentColor" fill-opacity=".7"/>"##;
const MIC: &str = r##"<rect x="9" y="3" width="6" height="11" rx="3" fill="currentColor"/><path d="M5.6 11.4a6.4 6.4 0 0 0 12.8 0M12 17.8V21" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/>"##;
const TROPHY: &str = r##"<path d="M7 3.5h10V9a5 5 0 0 1-10 0V3.5Z" fill="currentColor"/><path d="M7 5.6H4v1.6a3.8 3.8 0 0 0 3.4 3.8M17 5.6h3v1.6a3.8 3.8 0 0 1-3.4 3.8" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/><rect x="10.9" y="13.6" width="2.2" height="3.6" fill="currentColor"/><rect x="7.8" y="17" width="8.4" height="3.4" rx="1.2" fill="currentColor"/>"##;
const CLOCK: &str = r##"<circle cx="12" cy="12" r="8.6" fill="none" stroke="currentColor" stroke-width="2.2"/><path d="M12 7.4V12l3.2 2.2" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/>"##;
const HOME: &str = r##"<path d="M4 11.4 12 4.6l8 6.8V20h-5.4v-5.2H9.4V20H4Z" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linejoin="round"/>"##;
const CHAT: &str = r##"<path d="M4 5.4h16a1.6 1.6 0 0 1 1.6 1.6v8.4a1.6 1.6 0 0 1-1.6 1.6h-8.4L7 21v-4H4a1.6 1.6 0 0 1-1.6-1.6V7A1.6 1.6 0 0 1 4 5.4Z" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linejoin="round"/>"##;
const PICTURE: &str = r##"<rect x="3" y="4.6" width="18" height="14.8" rx="3" fill="none" stroke="currentColor" stroke-width="2"/><circle cx="8.4" cy="9.8" r="1.7" fill="currentColor"/><path d="m4 17.6 5-4.4 3.2 2.6 4-4.2 4.6 4.6" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round"/>"##;
const SPEAKER: &str = r##"<rect x="6" y="3" width="12" height="18" rx="2.6" fill="none" stroke="currentColor" stroke-width="2.2"/><circle cx="12" cy="14.5" r="3" fill="none" stroke="currentColor" stroke-width="2.2"/><circle cx="12" cy="7.4" r="1.3" fill="currentColor"/>"##;
const EXIT: &str = r##"<path d="M13.5 4H6.2A1.7 1.7 0 0 0 4.5 5.7v12.6A1.7 1.7 0 0 0 6.2 20h7.3M10 12h10m0 0-3.6-3.6M20 12l-3.6 3.6" fill="none" stroke="currentColor" stroke-width="2.3" stroke-linecap="round" stroke-linejoin="round"/>"##;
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
    fn plate(&mut self, area: Rect, round: f32, color: Color) {
        self.out.items.push(Item::Plate { area, round, color });
    }
    /// Around what is chosen, as everywhere in Hex.
    fn ring(&mut self, r: Rect, round: f32) {
        let i = 8.0 * self.u;
        let area = Rect { x: r.x - i, y: r.y - i, w: r.w + 2.0 * i, h: r.h + 2.0 * i };
        self.out.items.push(Item::Ring { area, round: round + i, width: 4.0 * self.u, color: white(0.94) });
    }
    fn icon(&mut self, area: Rect, svg: &'static str, opacity: f32) {
        self.out.items.push(Item::Icon { area, svg, opacity });
    }
    fn words(&mut self, area: Rect, text: &str, (size, bold): (f32, bool), side: Side, color: Color) {
        if !text.is_empty() {
            self.out.items.push(Item::Words { area, text: text.into(), size: size * self.t, bold, side, color });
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
    let mut d = Draw { u, t: u * l.setup.text.clamp(1.0, 1.25), out: Scene { width, height, items: Vec::new() }, measure };
    let (w, h) = (width as f32, height as f32);
    let shade = |share: f32| [8, 11, 17, (share * 255.0) as u8];
    let stops = vec![(0.0, shade(0.0)), (0.32, shade(0.5)), (0.62, shade(0.84)), (1.0, shade(0.9))];
    d.out.items.push(Item::Shade { area: Rect { x: 0.0, y: h * 0.38, w, h: h * 0.62 }, stops });

    // on a very wide screen everything stays together in the middle
    let span = w.min(2560.0 * u) - 2.0 * EDGE * u;
    let left = (w - span) / 2.0;
    let time = clock(l.now, l.setup.offset, l.setup.half_day);
    for (by, color) in [(2.0 * u, [0, 0, 0, 120]), (0.0, TEXT)] {
        d.words(Rect { x: left, y: 53.0 * u + by, w: span, h: 70.0 * u }, &time, (HEAD, false), Side::Right, color);
    }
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
    d.out
}

fn cards(d: &mut Draw, l: &Look, (left, top): (f32, f32), (span, wide, gap): (f32, f32, f32)) {
    let (u, t, all) = (d.u, d.t, l.menu.cards());
    let used = wide * all.len() as f32 + gap * all.len().saturating_sub(1) as f32;
    for (i, c) in all.iter().enumerate() {
        let r = Rect { x: left + (span - used) / 2.0 + (wide + gap) * i as f32, y: top, w: wide, h: 300.0 * u };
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
        // large text gives way, down to the usual size, before a word is cut
        let size = ROW * (inside.w / d.width(&c.head, (ROW, true)).max(1.0)).clamp(u / t, 1.0);
        d.words(Rect { y: low - 1.25 * ROW * t, h: 1.25 * ROW * t, ..inside }, &c.head, (size, true), Side::Left, TEXT);
        if l.menu.spot() == Spot::Card(i) {
            d.ring(r, 26.0 * u);
        }
    }
}

fn buttons(d: &mut Draw, l: &Look, (middle, top): (f32, f32), gap: f32) {
    let (u, all) = (d.u, l.menu.buttons());
    let size = 96.0 * u;
    let used = size * all.len() as f32 + gap * all.len().saturating_sub(1) as f32;
    for (i, b) in all.iter().enumerate() {
        let r = Rect { x: middle - used / 2.0 + (size + gap) * i as f32, y: top, w: size, h: size };
        d.plate(r, size / 2.0, ROUND);
        let svg = match b {
            Button::Home => HOME,
            Button::Chat => CHAT,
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

/// One plate in place of both rows; `at.y` is its lower edge.
fn inner(d: &mut Draw, l: &Look, what: Inner, at: Rect) {
    let (u, t, words) = (d.u, d.t, &l.setup.words);
    let (pad, line) = (44.0 * u, 68.0 * t);
    let plate = |d: &mut Draw, high: f32| {
        let r = Rect { y: at.y - high - 2.0 * pad, h: high + 2.0 * pad, ..at };
        d.plate(r, 26.0 * u, CARD);
        Rect { x: r.x + pad, y: r.y + pad, w: r.w - 2.0 * pad, h: line }
    };
    match what {
        Inner::Lines(i) => {
            let Some(c) = l.menu.cards().get(i) else { return };
            let mut r = plate(d, 76.0 * u + line * c.lines.len() as f32);
            d.title(r, picture(c.kind), &c.title);
            r.y += 76.0 * u;
            for (a, b) in &c.lines {
                let right = if b.is_empty() { 0.0 } else { (d.width(b, (READ, false)) + 24.0 * u).min(r.w / 2.0) };
                d.words(Rect { w: r.w - right, ..r }, a, (READ, false), Side::Left, SOFT);
                d.words(Rect { x: r.x + r.w - right, w: right, ..r }, b, (READ, false), Side::Right, QUIET);
                r.y += line;
            }
        }
        Inner::Sound => {
            let Some(s) = l.menu.sound() else { return };
            let r = plate(d, 76.0 * u + 84.0 * t + 34.0 * u);
            d.title(r, SPEAKER, &words.sound);
            let now = words.percent.replace("{n}", &s.percent.to_string());
            let color = if s.muted { QUIET } else { TEXT };
            d.words(Rect { y: r.y + 60.0 * u, h: 84.0 * t, ..r }, &now, (HEAD, true), Side::Left, color);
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
                if on {
                    d.plate(r, 20.0 * u, CHOSEN);
                }
                let i = 28.0 * u;
                d.words(Rect { x: r.x + i, w: r.w - 2.0 * i, ..r }, text, (CTL, on), Side::Left, if on { DARK } else { TEXT });
                r.y += high;
            }
        }
    }
}

fn hints(d: &mut Draw, l: &Look, middle: f32, low: f32) {
    let (u, t, words) = (d.u, d.t, &l.setup.words);
    let yes = match (l.menu.inner(), l.menu.spot()) {
        (Some(Inner::Sound), _) if l.menu.sound().is_some_and(|s| s.muted) => &words.unmute,
        (Some(Inner::Sound), _) => &words.mute,
        (Some(_), _) => &words.choose,
        (None, Spot::Card(_)) => &words.open,
        // the round buttons have no words of their own, so the one that is chosen says here what it does
        (None, Spot::Button(i)) => match l.menu.buttons().get(i) {
            Some(Button::Home) => &words.home,
            Some(Button::Chat) => &words.chat,
            Some(Button::Pictures) => &words.pictures,
            Some(Button::Sound) => &words.sound,
            Some(Button::Quit) | None => &words.quit,
        },
    };
    let no = if l.menu.inner().is_some() { &words.back } else { &words.to_game };
    let all: Vec<(bool, &String)> = [(true, yes), (false, no)].into_iter().filter(|(y, _)| !y || l.menu.has_yes()).collect();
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
    d.plate(Rect { x: middle - used / 2.0 - pad, y: low - high, w: used + 2.0 * pad, h: high }, high / 2.0, HINTS);
    let mut x = middle - used / 2.0;
    for ((y, text), (mark, w)) in all.iter().zip(sizes) {
        let r = Rect { x, y: low - high + 12.0 * u, w: mark, h: cap };
        match l.hand {
            Hand::Keys => {
                d.out.items.push(Item::Ring { area: r, round: 9.0 * u, width: 2.5 * u, color: white(0.7) });
                d.words(r, key(*y), (24.0, true), Side::Middle, TEXT);
            }
            Hand::Pad(f) => {
                d.out.items.push(Item::Ring { area: r, round: cap / 2.0, width: 2.5 * u, color: white(0.7) });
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
    let mut d = Draw { u, t, out: Scene { width: area.width, height: area.height, items: Vec::new() }, measure };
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
    use crate::wire::{Page, Words};

    fn plain(text: &str, size: f32, _: bool) -> f32 {
        text.chars().count() as f32 * size / 2.0
    }
    fn setup() -> Setup {
        let words =
            Words { fps: "{n} к/с".into(), stutters: "рывки {n} %".into(), comma: ",".into(), smooth: "плавно".into(), ..Words::default() };
        Setup { words, ..Setup::default() }
    }
    fn texts(s: &Scene) -> Vec<&str> {
        s.items
            .iter()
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
                    for i in &p.items {
                        let (Item::Plate { area, .. } | Item::Words { area, .. }) = i else { panic!("{i:?}") };
                        assert!(area.x >= -0.5 && area.w <= a.width as f32 + 0.5, "{fps} {area:?} in {a:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn everything_stays_on_every_screen() {
        let mut m = Menu::new(crate::menu::tests::page());
        let s = Setup { text: 1.25, ..setup() };
        for keys in [&[][..], &[Press::Yes], &[Press::No, Press::Down, Press::Right, Press::Yes], &[Press::No, Press::Right, Press::Yes]] {
            keys.iter().for_each(|k| {
                if m.inner().is_some() || *k != Press::No {
                    m.press(*k);
                }
            });
            for (w, h) in [(1920, 1080), (1280, 800), (3440, 1440), (3840, 2160), (1080, 1920)] {
                for hand in [Hand::Keys, Hand::Pad(PadFamily::Sony), Hand::Pad(PadFamily::Nintendo)] {
                    let p = overlay(&Look { menu: &m, setup: &s, hand, live: None, now: 0 }, (w, h), &mut plain);
                    for i in &p.items {
                        let (Item::Shade { area, .. }
                        | Item::Plate { area, .. }
                        | Item::Ring { area, .. }
                        | Item::Icon { area, .. }
                        | Item::Words { area, .. }) = i;
                        let inside = area.x >= 0.0 && area.y >= 0.0 && area.x + area.w <= w as f32 + 1.0 && area.y + area.h <= h as f32 + 1.0;
                        assert!(inside && area.w > 0.0 && area.h > 0.0, "{w}x{h} {:?}: {i:?}", m.inner());
                    }
                }
            }
        }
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
        let plates = p.items.iter().filter(|i| matches!(i, Item::Plate { .. })).count();
        assert_eq!(plates, 2, "one button and the hints: {p:?}");
    }

    #[test]
    fn which_button_means_yes() {
        use PadFamily::*;
        assert_eq!([Xbox, Sony, Nintendo].map(|f| Confirm::Auto.is_right(f)), [false, false, true]);
        assert_eq!([Xbox, Nintendo].map(|f| Confirm::Bottom.is_right(f)), [false, false]);
        assert!(Confirm::Right.is_right(Sony));
    }
}
