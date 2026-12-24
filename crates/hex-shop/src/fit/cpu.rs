//! Processors by name. The classes follow the same idea as in `gpu`: this project's own coarse estimate from family, generation and
//! place in it, with about 50 for a Core i5-8400, weighed for games (speed of a few cores before their number).

use super::gpu::apple_tier;
use super::rank::{Maker, Rank, OPEN};
use super::words::{words, Word};

/// Core i3, i5, i7, i9 by generation, first to fourteenth. 0: there was none.
const CORE: [[u16; 4]; 14] = [
    [12, 16, 20, 0],
    [18, 26, 31, 0],
    [20, 28, 33, 0],
    [23, 31, 36, 0],
    [23, 32, 37, 0],
    [26, 35, 41, 0],
    [28, 37, 43, 48],
    [38, 50, 57, 60],
    [39, 52, 58, 63],
    [42, 56, 65, 68],
    [46, 62, 68, 70],
    [58, 74, 82, 88],
    [60, 80, 90, 95],
    [60, 82, 92, 96],
];
/// Ryzen 3, 5, 7, 9 for desktops by thousands of the number, first the plain ones. The exceptions stand in `ryzen`.
const RYZEN: [(u32, [u16; 4]); 9] = [
    (1, [28, 42, 46, 46]),
    (2, [30, 46, 52, 52]),
    (3, [42, 57, 61, 65]),
    (4, [40, 48, 56, 60]),
    (5, [48, 70, 76, 80]),
    (6, [48, 70, 76, 80]),
    (7, [70, 84, 88, 93]),
    (8, [66, 74, 80, 84]),
    (9, [76, 88, 92, 97]),
];
const APPLE: [u16; 5] = [68, 74, 80, 90, 96];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cpu {
    pub rank: Rank,
    /// "Core i5" without a number (index of the tier): what it can mean at most depends on the year of the text.
    open: Option<usize>,
}

impl Cpu {
    fn new(maker: Maker, lo: u16, hi: u16) -> Cpu {
        Cpu { rank: Rank { maker, lo, hi }, open: None }
    }
}

/// The strongest generation a text of that year can mean by a bare "Core i5" / "Ryzen 5".
fn newest(maker: Maker, tier: usize, year: u32) -> u16 {
    if maker == Maker::Intel {
        let g = match year {
            0..=2010 => 1,
            2011 => 2,
            2012 => 3,
            2013..=2014 => 4,
            2015..=2016 => 6,
            2017 => 8,
            2018..=2019 => 9,
            2020 => 10,
            2021 => 12,
            2022 => 13,
            _ => 14,
        };
        CORE[g - 1][tier].max(CORE[g - 1][tier.min(2)])
    } else {
        let g = match year {
            0..=2017 => 1,
            2018 => 2,
            2019 => 3,
            2020..=2021 => 5,
            2022..=2023 => 7,
            _ => 9,
        };
        RYZEN.iter().find(|r| r.0 == g).map_or(OPEN, |r| r.1[tier])
    }
}

/// Letters behind a number that tell a power-saving version.
fn factor(suffix: &str) -> (u16, u16) {
    match suffix {
        "u" | "y" | "g" | "p" | "v" => (60, 80),
        "h" | "hq" | "hk" | "hx" | "hs" | "m" | "mq" | "qm" | "xm" => (75, 95),
        "t" | "te" | "ge" => (80, 95),
        _ => (100, 100),
    }
}

fn scaled(maker: Maker, s: u16, suffix: &str) -> Cpu {
    let (a, b) = factor(suffix);
    Cpu::new(maker, s * a / 100, s * b / 100)
}

fn core_i(tier: usize, n: u32, digits: usize, suffix: &str) -> Option<Cpu> {
    let g = match (digits, n) {
        // i7-920, i5-750, i3-330M
        (3, _) => 1,
        // "i7-1165G7", "i5-1035G1"
        (4, 1000..=1099) => 10,
        (4, 1100..=1199) => 11,
        (4, 1200..=1299) => 12,
        (4, 1300..=1399) => 13,
        (4, 2000..=9999) => (n / 1000) as usize,
        (5, 10000..=14999) => (n / 1000) as usize,
        _ => return None,
    };
    let s = CORE[g - 1][tier];
    let s = if s == 0 { CORE[g - 1][2] } else { s };
    let suffix = if digits == 4 && n < 2000 && suffix.is_empty() { "u" } else { suffix };
    Some(scaled(Maker::Intel, s, suffix))
}

fn ryzen(tier: Option<usize>, n: u32, suffix: &str) -> Option<Cpu> {
    if !(1000..10000).contains(&n) {
        return None;
    }
    let tier = tier.unwrap_or(match n % 1000 {
        0..=399 => 0,
        400..=699 => 1,
        700..=899 => 2,
        _ => 3,
    });
    if suffix == "x" && matches!(n, 5700 | 5800) {
        return Some(Cpu::new(Maker::Amd, 75, 76));
    }
    let exact = |s: u16| Some(Cpu::new(Maker::Amd, s, s));
    match (n, suffix) {
        (5600 | 5700 | 5800, "xd") => return exact(86),
        (7600 | 7800 | 7900 | 7950, "xd") => return exact(100),
        (9800 | 9850 | 9900 | 9950, "xd") => return exact(108),
        (3300, "x") => return exact(48),
        (1300, "x") => return exact(31),
        (2200, "g") => return exact(29),
        (2400 | 3400, "g") => return exact(36),
        (3200, "g") => return exact(31),
        (1400, _) => return exact(36),
        (1500, "x") => return exact(38),
        (3500, "" | "x") => return exact(52),
        (5500, "") => return exact(60),
        (4100, "") => return exact(38),
        _ => {}
    }
    let base = RYZEN.iter().find(|r| r.0 == n / 1000)?.1[tier];
    let g = suffix == "g" || suffix == "gt" || suffix == "ge";
    if g {
        return Some(Cpu::new(Maker::Amd, base * 80 / 100, base * 95 / 100));
    }
    // from 2022 on the third digit of a laptop chip is its real age: 7520U is a Zen 2
    if n >= 7000 && matches!(suffix, "u" | "h" | "hs" | "c") {
        let s = match n / 10 % 10 {
            1 | 2 => 48,
            3 => 66,
            _ => base,
        };
        return Some(scaled(Maker::Amd, s, suffix));
    }
    Some(scaled(Maker::Amd, base, suffix))
}

/// Every processor in a text that went through `plain`; without one, what "quad core 3 GHz" comes to.
pub fn processors(text: &str) -> Vec<Cpu> {
    let w = words(text);
    let is = |i: usize, s: &str| w.get(i).is_some_and(|x| x.s == s);
    let num = |i: usize| w.get(i).and_then(Word::num);
    let clock = |i: usize| w.get(i + 1).is_some_and(|x| matches!(x.s.as_str(), "ghz" | "mhz" | "\u{433}\u{433}\u{446}" | "\u{43c}\u{433}\u{446}"));
    // letters glued to the number, "5800x3d" as "xd"
    let suffix = |i: usize| {
        let mut s = String::new();
        for x in w.iter().skip(i + 1).take(3).take_while(|x| x.glued) {
            if x.num().is_none() {
                s.push_str(&x.s);
            }
        }
        if s.is_empty() && is(i + 1, "x") && is(i + 2, "3") {
            s.push_str("xd");
        } else if s.is_empty() && ["x", "xt", "k", "u", "h", "hq"].iter().any(|x| is(i + 1, x)) {
            s = w[i + 1].s.clone();
        }
        s
    };
    // "8th gen", "4th generation"
    let gen = (0..w.len()).find_map(|i| {
        let th = w.get(i + 1).filter(|x| matches!(x.s.as_str(), "st" | "nd" | "rd" | "th")).map_or(i, |_| i + 1);
        let near =
            w.get(th + 1).is_some_and(|x| x.s.starts_with("gen")) || (th > i && (th + 2..th + 4).any(|k| w.get(k).is_some_and(|x| x.s.starts_with("gen"))));
        num(i).filter(|g| near && (1..=14).contains(g))
    });
    let mut out: Vec<Cpu> = Vec::new();
    let mut last: Option<(Maker, Option<usize>)> = None;
    let mut i = 0;
    while i < w.len() {
        let c = |maker, lo, hi| Cpu::new(maker, lo, hi);
        let tier_at = |k: usize| num(k).and_then(|n| [3, 5, 7, 9].iter().position(|t| *t == n));
        // a number behind another family is not a Core i or a Ryzen any more
        if matches!(w[i].s.as_str(), "fx" | "phenom" | "athlon" | "pentium" | "celeron" | "xeon" | "snapdragon") {
            last = None;
        }
        match w[i].s.as_str() {
            "i" | "corei" | "\u{456}" if tier_at(i + 1).is_some() && (w[i + 1].glued || is(i.wrapping_sub(1), "core") || is(i.wrapping_sub(1), "intel")) => {
                let tier = tier_at(i + 1).unwrap_or(0);
                last = Some((Maker::Intel, Some(tier)));
                let n = w.get(i + 2).filter(|_| !clock(i + 2)).and_then(|x| x.num().map(|n| (n, x.s.len())));
                match n.and_then(|(n, d)| core_i(tier, n, d, &suffix(i + 2))) {
                    Some(x) => {
                        out.push(x);
                        i += 1;
                    }
                    None => match gen {
                        Some(g) if g >= 1 => {
                            let s = CORE[g as usize - 1][tier].max(if tier == 3 { CORE[g as usize - 1][2] } else { 0 });
                            out.push(c(Maker::Intel, s, s));
                        }
                        _ => out.push(Cpu { open: Some(tier), ..c(Maker::Intel, CORE[0][tier.min(2)], OPEN) }),
                    },
                }
                i += 1;
            }
            "ultra" if tier_at(i + 1).is_some() => {
                let t = tier_at(i + 1).unwrap_or(1);
                let n = num(i + 2).unwrap_or(0);
                let s = suffix(i + 2);
                // the desktop ones of the 200 series, the rest are laptop chips
                let desk = n >= 200 && (s.is_empty() || s.starts_with('k'));
                // after the 200 series the tables end: at least the last known class
                let lo = if s.starts_with('k') { 76 + 6 * t as u16 } else { 52 + 5 * t as u16 };
                out.push(if n >= 300 {
                    c(Maker::Intel, lo, OPEN)
                } else if desk {
                    c(Maker::Intel, 76 + 6 * t as u16, 78 + 6 * t as u16)
                } else {
                    c(Maker::Intel, 52 + 5 * t as u16, 66 + 6 * t as u16)
                });
                i += 2;
            }
            // Core 5 120U, Core 7 150U
            "core" if tier_at(i + 1).is_some() && num(i + 2).is_some_and(|n| (100..1000).contains(&n)) => {
                out.push(c(Maker::Intel, 45, if num(i + 2).is_some_and(|n| n >= 300) { OPEN } else { 62 }));
                i += 2;
            }
            "core" if (is(i + 1, "2") && !clock(i + 1)) || is(i + 1, "duo") => {
                let quad = (i + 1..i + 4).any(|k| is(k, "quad") || is(k, "q") || is(k, "extreme"));
                out.push(if quad {
                    c(Maker::Intel, 14, 17)
                } else if is(i + 1, "2") {
                    c(Maker::Intel, 8, 11)
                } else {
                    c(Maker::Intel, 6, 7)
                });
                i += if quad && !is(i + 2, "q") { 2 } else { 1 };
            }
            "pentium" => {
                let s = if is(i + 1, "4") || is(i + 1, "iv") {
                    (2, 4)
                } else if (i + 1..i + 3).any(|k| ["ii", "iii", "3", "2", "mmx", "m"].iter().any(|s| is(k, s))) {
                    (1, 2)
                } else if is(i + 1, "d") {
                    (4, 5)
                } else if is(i + 1, "dual") || is(i + 1, "e") {
                    (6, 8)
                } else if is(i + 1, "g") || is(i + 1, "gold") {
                    (12, 26)
                } else {
                    (1, 12)
                };
                out.push(c(Maker::Intel, s.0, s.1));
            }
            "celeron" => out.push(c(Maker::Intel, 2, 12)),
            "atom" => out.push(c(Maker::Intel, 2, 5)),
            // the small chips of cheap laptops and mini PCs
            "n" if w.get(i + 1).is_some_and(|x| x.glued) && num(i + 1).is_some_and(|n| matches!(n, 95 | 97 | 100 | 150 | 200 | 305)) => {
                out.push(c(Maker::Intel, 24, 30));
            }
            "athlon" => {
                let win = |s: &str| (i + 1..i + 5).any(|k| is(k, s));
                let s = if win("ii") {
                    (8, 14)
                } else if win("ge") || num(i + 1).is_some_and(|n| n == 200 || n == 3000) {
                    (20, 24)
                } else if (win("x") && win("4")) || win("quad") {
                    (13, 18)
                } else if win("x") || win("dual") {
                    (6, 8)
                } else {
                    (2, 5)
                };
                out.push(c(Maker::Amd, s.0, s.1));
            }
            "phenom" => {
                let ii = is(i + 1, "ii") || is(i + 1, "2");
                let cores = (i + 1..i + 5).find_map(|k| num(k + 1).filter(|n| is(k, "x") && matches!(n, 2..=6)));
                out.push(match (ii, cores) {
                    (true, Some(6)) => c(Maker::Amd, 18, 21),
                    (true, Some(2 | 3)) => c(Maker::Amd, 10, 13),
                    (true, _) => c(Maker::Amd, 14, 18),
                    (false, _) => c(Maker::Amd, 8, 12),
                });
            }
            "sempron" | "turion" | "duron" => out.push(c(Maker::Amd, 1, 5)),
            "fx" => {
                let k = if is(i + 1, "series") { i + 2 } else { i + 1 };
                let s = match num(k).unwrap_or(0) {
                    4000..=4170 => (15, 16),
                    4171..=4999 | 4 => (18, 20),
                    6000..=6200 => (19, 20),
                    6201..=6999 | 6 => (22, 24),
                    8000..=8170 => (23, 25),
                    8171..=8999 | 8 => (26, 28),
                    9000..=9999 => (29, 31),
                    50..=79 => (5, 7),
                    _ => (15, 28),
                };
                out.push(c(Maker::Amd, s.0, s.1));
            }
            "a" if num(i + 1).is_some_and(|n| matches!(n, 4 | 6 | 8 | 10 | 12)) && w[i + 1].glued => {
                let s = match num(i + 1) {
                    Some(4) => (6, 9),
                    Some(6) => (8, 11),
                    Some(8) => (12, 15),
                    _ => (14, 18),
                };
                out.push(c(Maker::Amd, s.0, s.1));
                i += 2;
            }
            "threadripper" => out.push(c(Maker::Amd, 45, 80)),
            "ryzen" | "rizen" | "razen" | "rayzen" => {
                if is(i + 1, "threadripper") {
                    i += 1;
                    continue;
                }
                if is(i + 1, "z") {
                    out.push(c(Maker::Amd, 48, 72));
                    i += 2;
                    continue;
                }
                if is(i + 1, "ai") {
                    let t = (i + 2..i + 5).find_map(tier_at).unwrap_or(1) as u16;
                    let new = (i + 3..i + 7).find_map(num).is_some_and(|n| (500..1000).contains(&n));
                    out.push(c(Maker::Amd, 56 + 4 * t, if new { OPEN } else { 66 + 6 * t }));
                    i += 2;
                    continue;
                }
                let r = usize::from(is(i + 1, "r"));
                let tier = tier_at(i + 1 + r);
                let k = i + 1 + r + usize::from(tier.is_some());
                let k = if is(k, "pro") { k + 1 } else { k };
                last = Some((Maker::Amd, tier));
                match num(k).filter(|_| !clock(k)).and_then(|n| ryzen(tier, n, &suffix(k))) {
                    Some(x) => {
                        out.push(x);
                        i = k;
                    }
                    None => {
                        let t = tier.unwrap_or(0);
                        out.push(Cpu { open: Some(tier.unwrap_or(1)), ..c(Maker::Amd, RYZEN[0].1[t], OPEN) });
                        i = k - 1;
                    }
                }
            }
            // "R5 3600", "AMD 5 3600"
            "r" if tier_at(i + 1).is_some() && num(i + 2).is_some_and(|n| n >= 1000) && !clock(i + 2) => {
                let tier = tier_at(i + 1);
                last = Some((Maker::Amd, tier));
                out.extend(num(i + 2).and_then(|n| ryzen(tier, n, &suffix(i + 2))));
                i += 2;
            }
            // Steam Deck: "AMD Custom APU 0405"
            "custom" if is(i + 1, "apu") => {
                out.push(c(Maker::Amd, 44, 48));
                i += 2;
            }
            "snapdragon" => out.push(c(Maker::Other, 40, 70)),
            "silicon" => out.push(c(Maker::Apple, APPLE[0], APPLE[0])),
            "m" if !is(i.wrapping_sub(1), "core") && is(i.wrapping_sub(1), "apple")
                || !is(i.wrapping_sub(1), "core") && (w.get(i + 1).is_some_and(|x| x.glued) && text.contains("apple")) =>
            {
                if let Some(g) = num(i + 1).filter(|n| (1..=APPLE.len() as u32).contains(n)) {
                    let s = APPLE[g as usize - 1] + 2 * apple_tier(&w, i + 2).min(1) as u16;
                    out.push(c(Maker::Apple, s, s));
                } else if num(i + 1).is_some_and(|n| (APPLE.len() as u32 + 1..100).contains(&n)) {
                    out.push(c(Maker::Apple, APPLE[APPLE.len() - 1], OPEN));
                }
                i += 1;
            }
            _ => {
                // "i5-4460 / 4590", "Ryzen 5 3600 or 5600"
                if let (Some(n), Some((maker, tier))) = (w[i].num().filter(|n| *n >= 1000 && !clock(i) && !w[i].glued), last) {
                    out.extend(match (maker, tier) {
                        (Maker::Intel, Some(t)) => core_i(t, n, w[i].s.len(), &suffix(i)),
                        (Maker::Amd, t) => ryzen(t, n, &suffix(i)),
                        _ => None,
                    });
                }
            }
        }
        i += 1;
    }
    if let (true, Some(g), true) = (out.is_empty(), gen, text.contains("intel") || text.contains("core")) {
        out.push(Cpu::new(Maker::Intel, CORE[g as usize - 1][0], CORE[g as usize - 1][2]));
    }
    // "Apple Silicon or Intel": any Intel Mac will do
    if !out.is_empty() && out.iter().all(|c| c.rank.maker == Maker::Apple) && w.iter().any(|x| x.s == "intel") {
        out.push(Cpu::new(Maker::Intel, 1, 12));
    }
    if out.is_empty() {
        out.extend(by_clock(text, &w));
    }
    if out.is_empty() && ["any", "x64", "x86", "64-bit", "64 bit", "sse", "\u{43b}\u{44e}\u{431}\u{43e}\u{439}"].iter().any(|s| text.contains(s)) {
        out.push(Cpu::new(Maker::Other, 1, 12));
    }
    out
}

/// "Dual core 2.4 GHz": such texts mean the chips of their time, so the range is wide.
fn by_clock(text: &str, w: &[Word]) -> Option<Cpu> {
    let ghz = (0..w.len()).filter_map(|i| {
        let n = w[i].float()?;
        match w.get(i + 1)?.s.as_str() {
            "ghz" | "\u{433}\u{433}\u{446}" | "ghtz" | "gz" | "gigahertz" => Some(n),
            "mhz" | "\u{43c}\u{433}\u{446}" => Some(n / 1000.0),
            _ => None,
        }
    });
    let ghz = ghz.filter(|g| (0.1..6.0).contains(g)).reduce(f32::min);
    let has = |l: &[&str]| l.iter().any(|x| text.contains(x));
    let counted = (0..w.len()).find_map(|i| {
        let n = w[i].num().filter(|n| matches!(n, 1..=16))?;
        (i + 1..i + 3).any(|k| w.get(k).is_some_and(|x| x.s.starts_with("core") || x.s.starts_with("\u{44f}\u{434}"))).then_some(n)
    });
    let cores =
        if has(&["quad", "4-core", "\u{447}\u{435}\u{442}\u{44b}\u{440}\u{435}\u{445}\u{44a}", "\u{447}\u{435}\u{442}\u{44b}\u{440}\u{451}\u{445}\u{44a}"]) {
            4
        } else if has(&["dual", "dual-core", "duo", "\u{434}\u{432}\u{443}\u{445}\u{44a}", "\u{434}\u{432}\u{443}\u{445}\u{44f}", "zweikern", "double c"]) {
            2
        } else if has(&["hexa", "six core", "six-core"]) {
            6
        } else if has(&["octa", "eight core", "eight-core"]) {
            8
        } else {
            counted.unwrap_or(0)
        };
    // per GHz: at least a chip of 2006, at most one of 2013
    let (lo, hi) = match (cores, ghz) {
        (0, None) => return None,
        (0 | 1, Some(g)) => (g * 0.8, g * 5.0),
        (2 | 3, Some(g)) => (g * 3.0, g * 7.0),
        (2 | 3, None) => (7.0, 22.0),
        (4 | 5, Some(g)) => (g * 4.5, g * 11.0),
        (4 | 5, None) => (13.0, 36.0),
        (6 | 7, _) => (22.0, 57.0),
        (_, _) => (26.0, 66.0),
    };
    Some(Cpu::new(Maker::Other, lo as u16, hi.ceil() as u16))
}

/// What the text asks for, with the open ends closed by the year it was written in.
pub fn needs(list: &[Cpu], year: Option<u32>) -> Vec<Rank> {
    list.iter()
        .map(|c| match (c.open, year) {
            // a game without a date is one that is still to come: today's chips
            (Some(tier), y) => Rank { hi: newest(c.rank.maker, tier, y.unwrap_or(u32::MAX)).max(c.rank.lo), ..c.rank },
            (None, _) => c.rank,
        })
        .collect()
}

/// The processor of this computer; `None` when the table does not know it.
pub fn own(name: &str) -> Option<Rank> {
    let text = super::words::plain(name);
    // "... @ 3.60GHz" and "8-Core Processor" say nothing about the age
    let named = processors(&text).into_iter().find(|c| c.rank.maker != Maker::Other || text.contains("snapdragon"))?;
    (named.open.is_none()).then_some(named.rank)
}

#[cfg(test)]
mod tests {
    use super::super::words::plain;
    use super::*;

    fn at(s: &str) -> Vec<(u16, u16)> {
        processors(&plain(s)).iter().map(|c| (c.rank.lo, c.rank.hi)).collect()
    }

    #[test]
    fn a_processor_newer_than_the_tables_has_no_upper_end() {
        for s in [
            "Intel(R) Core(TM) Ultra 7 355",
            "Intel(R) Core(TM) Ultra 9 485K",
            "Intel(R) Core(TM) 5 330",
            "AMD Ryzen AI 9 HX 570",
            "AMD Ryzen AI 7 550",
            "Apple M6 Pro",
        ] {
            assert_eq!(own(s).map(|r| r.hi), Some(OPEN), "{s}");
        }
        for s in
            ["Intel(R) Core(TM) Ultra 7 265K", "Intel(R) Core(TM) Ultra 5 125H", "AMD Ryzen AI 9 HX 370", "AMD Ryzen 7 6800U with Radeon Graphics", "Apple M5"]
        {
            assert!(own(s).is_some_and(|r| r.hi != OPEN), "{s}");
        }
        // no class at all is not a "no" either
        assert_eq!(own("AMD Ryzen 7 10700X 8-Core Processor"), None);
        assert_eq!(own("Intel(R) Core(TM) i7-15700K"), None);
    }

    #[test]
    fn intel_names() {
        assert_eq!(at("Intel\u{ae} Core\u{2122} i5-8400"), [(50, 50)]);
        assert_eq!(at("INTEL CORE I5 8400 2.8GHz"), [(50, 50)]);
        assert_eq!(at("i7 4770K"), [(36, 36)]);
        assert_eq!(at("Intel Core i5-4460 / 6600K"), [(31, 31), (35, 35)]);
        assert_eq!(at("Core i7-920"), [(20, 20)]);
        assert_eq!(at("4th generation Intel Core i5"), [(31, 31)]);
        assert_eq!(at("i5 (8th gen)"), [(50, 50)]);
        assert_eq!(at("Core2Duo 2.4 GHz"), [(8, 11)]);
        assert_eq!(at("Intel Core 2 Quad Q6600"), [(14, 17)]);
        let u = at("Intel Core i5-1135G7")[0];
        assert!(u.0 < 40 && u.1 < 52);
        assert_eq!(at("Intel Core i5"), [(16, OPEN)]);
        assert_eq!(at("Intel corei5-8500"), [(50, 50)]);
        assert_eq!(at("Dual Core 2 GHz"), [(6, 14)]);
        assert_eq!(at("Apple Silicon or Intel"), [(68, 68), (1, 12)]);
    }

    #[test]
    fn amd_names() {
        assert_eq!(at("AMD Ryzen 5 3600"), [(57, 57)]);
        assert_eq!(at("Ryzen R5 1600X"), [(42, 42)]);
        assert_eq!(at("AMD Ryzen 7 5800X3D"), [(86, 86)]);
        assert_eq!(at("R5 3600"), [(57, 57)]);
        assert_eq!(at("AMD Ryzen 2400G (3.6 GHz)"), [(36, 36)]);
        assert_eq!(at("AMD FX-6300"), [(22, 24)]);
        assert_eq!(at("Intel Core I5 2400 / AMD FX 8350"), [(26, 26), (26, 28)]);
        assert_eq!(at("AMD Phenom II X4 940"), [(14, 18)]);
        assert_eq!(at("Ryzen 5")[0].1, OPEN);
        assert!(at("AMD Ryzen 5 7520U")[0].1 < 42);
    }

    #[test]
    fn a_bare_family_is_bounded_by_the_year() {
        let i5 = processors("intel core i5");
        assert_eq!(needs(&i5, Some(2013))[0].hi, 31);
        assert_eq!(needs(&i5, None)[0].hi, 82);
        assert_eq!(needs(&processors("ryzen 5"), Some(2018))[0].hi, 46);
    }

    #[test]
    fn cores_and_clock() {
        assert_eq!(at("2.4 GHz Dual Core"), [(7, 17)]);
        assert_eq!(at("1.7 GHz"), [(1, 9)]);
        assert_eq!(at("Quad core"), [(13, 36)]);
        assert_eq!(at("\u{434}\u{432}\u{443}\u{445}\u{44a}\u{44f}\u{434}\u{435}\u{440}\u{43d}\u{44b}\u{439} 2,4 \u{413}\u{413}\u{446}"), [(7, 17)]);
        assert_eq!(at("Any"), [(1, 12)]);
        assert!(at("A good one").is_empty());
        assert_eq!(at("10th gen intel core"), [(42, 65)]);
    }

    #[test]
    fn this_computers_name() {
        assert_eq!(own("AMD Ryzen 7 5800X 8-Core Processor").unwrap().lo, 75);
        assert_eq!(own("Intel(R) Core(TM) i7-8700K CPU @ 3.70GHz").unwrap().lo, 57);
        assert_eq!(own("Intel(R) Core(TM) Ultra 7 265K").unwrap().lo, 88);
        assert_eq!(own("13th Gen Intel(R) Core(TM) i5-13600K").unwrap().lo, 80);
        assert_eq!(own("AMD Custom APU 0405").unwrap().lo, 44);
        assert_eq!(own("Apple M2 Pro").unwrap().lo, 76);
        assert!(own("Intel(R) Xeon(R) CPU E5-2680 v4 @ 2.40GHz").is_none());
        assert!(own("QEMU Virtual CPU version 2.5+ 8-Core 3 GHz").is_none());
    }
}
