//! Graphics cards by name.
//!
//! The classes are this project's own coarse estimate from public facts about a card (family, generation, place in it, year), written
//! by hand; no benchmark results went in. About 40 is a GeForce GTX 1060, and next to each other lies what a buyer would call "about the
//! same". They only answer "clearly weaker" and "at least as good"; anything closer is left open (see `rank::meets`).

use super::rank::{Maker, Rank, OPEN};
use super::words::{amount_at, plain, words, Word};

#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub rank: Rank,
    /// Shares the computer's memory.
    pub integrated: bool,
    /// Memory written next to the name ("GTX 1060 6 GB").
    pub vram: Option<f32>,
    /// First Direct3D feature level 12_0 hardware or newer.
    pub dx12: bool,
}

fn card(maker: Maker, lo: u16, hi: u16) -> Card {
    Card { rank: Rank { maker, lo, hi }, integrated: false, vram: None, dx12: false }
}

/// What stands behind the number.
#[derive(Default, Clone, Copy)]
struct Tail {
    ti: bool,
    sup: bool,
    x: bool,
    xt: bool,
    xtx: bool,
    gre: bool,
    mobile: bool,
    m: bool,
    series: bool,
}

fn tail(w: &[Word], from: usize) -> Tail {
    let mut t = Tail::default();
    for (n, x) in w.iter().skip(from).take(6).enumerate() {
        match x.s.as_str() {
            "ti" => t.ti = true,
            "super" => t.sup = true,
            "s" if x.glued && n == 0 => t.sup = true,
            "xt" => t.xt = true,
            "xtx" => t.xtx = true,
            "gre" => t.gre = true,
            "x" if x.glued && n == 0 && !w.get(from + 1).is_some_and(|d| d.glued && d.num().is_some()) => t.x = true,
            "m" | "mx" if n == 0 => t.m = true,
            "laptop" | "mobile" | "notebook" | "max" => t.mobile = true,
            "series" | "\u{441}\u{435}\u{440}\u{438}\u{438}" => t.series = true,
            // "RTX 3050 4GB Laptop GPU", "RTX 3050 A Laptop GPU"
            _ if amount_at(w, from + n).is_some() => {}
            "gb" | "a" if n > 0 || x.s == "a" => {}
            "gpu" | "q" | "with" | "graphics" | "boost" | "ghz" | "edition" | "oem" | "le" => {}
            _ => break,
        }
    }
    t
}

/// (number, class, class of the Ti, class of the Super); 0: there was none.
#[rustfmt::skip]
const NVIDIA: [(u32, u16, u16, u16); 101] = [
    (6200, 1, 0, 0), (6600, 2, 0, 0), (6800, 3, 0, 0), (7300, 1, 0, 0), (7600, 3, 0, 0), (7800, 4, 0, 0), (7900, 5, 0, 0), (7950, 5, 0, 0),
    (8400, 2, 0, 0), (8500, 3, 0, 0), (8600, 5, 0, 0), (8800, 9, 0, 0), (9400, 3, 0, 0), (9500, 5, 0, 0), (9600, 8, 0, 0), (9800, 11, 0, 0),
    (210, 2, 0, 0), (220, 5, 0, 0), (240, 7, 0, 0), (250, 11, 0, 0), (260, 13, 0, 0), (275, 14, 0, 0), (280, 15, 0, 0), (285, 15, 0, 0), (295, 16, 0, 0),
    (310, 2, 0, 0), (315, 3, 0, 0), (320, 6, 0, 0), (330, 6, 0, 0), (340, 7, 0, 0),
    (405, 2, 0, 0), (420, 4, 0, 0), (430, 6, 0, 0), (440, 7, 0, 0), (450, 12, 0, 0), (460, 15, 0, 0), (465, 15, 0, 0), (470, 18, 0, 0), (480, 20, 0, 0),
    (510, 3, 0, 0), (520, 4, 0, 0), (530, 5, 0, 0), (545, 9, 0, 0), (550, 13, 13, 0), (560, 17, 19, 0), (570, 21, 0, 0), (580, 23, 0, 0), (590, 26, 0, 0),
    (605, 2, 0, 0), (610, 4, 0, 0), (620, 4, 0, 0), (630, 7, 0, 0), (640, 9, 0, 0), (645, 12, 0, 0), (650, 14, 18, 0), (660, 22, 24, 0), (670, 26, 0, 0), (680, 28, 0, 0), (690, 31, 0, 0),
    (705, 4, 0, 0), (710, 5, 0, 0), (720, 5, 0, 0), (730, 9, 0, 0), (740, 11, 0, 0), (745, 13, 0, 0), (750, 18, 21, 0), (760, 25, 0, 0), (770, 29, 0, 0), (780, 33, 36, 0),
    (950, 26, 0, 0), (960, 30, 0, 0), (970, 38, 0, 0), (980, 41, 47, 0),
    (1010, 9, 0, 0), (1030, 16, 0, 0), (1050, 26, 30, 0), (1060, 40, 0, 0), (1070, 48, 51, 0), (1080, 53, 60, 0),
    (1630, 25, 0, 0), (1650, 33, 38, 40), (1660, 43, 47, 46),
    (2050, 33, 0, 0), (2060, 51, 0, 56), (2070, 57, 0, 62), (2080, 63, 72, 66),
    (3050, 45, 45, 0), (3060, 56, 66, 0), (3070, 70, 73, 0), (3080, 82, 88, 0), (3090, 90, 93, 0),
    (4050, 52, 0, 0), (4060, 62, 69, 0), (4070, 80, 91, 86), (4080, 104, 0, 105), (4090, 120, 0, 0),
    (5050, 52, 0, 0), (5060, 70, 77, 0), (5070, 88, 98, 0), (5080, 106, 0, 0), (5090, 135, 0, 0),
];

/// Cards sold for laptops only: (number, class). The 800 and 900 series with an M are here because their numbers promise more.
#[rustfmt::skip]
const NVIDIA_M: [(u32, u16); 27] = [
    (720, 4), (730, 6), (740, 7), (750, 10), (755, 11), (760, 13), (765, 15), (770, 18), (780, 24), (820, 5), (830, 8), (840, 10), (850, 15), (860, 18), (870, 22), (880, 25), (920, 6),
    (930, 9), (940, 10), (945, 11), (950, 20), (960, 22), (965, 25), (970, 30), (980, 36), (610, 3), (640, 6),
];
#[rustfmt::skip]
const NVIDIA_MX: [(u32, u16); 10] =
    [(110, 11), (130, 13), (150, 16), (230, 16), (250, 17), (330, 17), (350, 23), (450, 27), (550, 29), (570, 30)];

fn nvidia(n: u32, t: Tail, mx: bool) -> Option<Card> {
    if mx {
        return NVIDIA_MX.iter().find(|x| x.0 == n).map(|x| card(Maker::Nvidia, x.1, x.1 + 2)).map(|c| Card { dx12: true, ..c });
    }
    if t.m || (800..900).contains(&n) {
        if let Some(x) = NVIDIA_M.iter().find(|x| x.0 == n) {
            return Some(Card { dx12: n >= 900, ..card(Maker::Nvidia, x.1, x.1 + 1) });
        }
    }
    if t.series || matches!(n, 1000 | 1600 | 2000 | 3000 | 4000 | 5000) || (n < 1000 && n.is_multiple_of(100)) {
        // "GTX 900 series": the weakest of it to the strongest
        let g = if n < 100 {
            n
        } else if n >= 1000 {
            n / 100
        } else {
            n / 100 * 100
        };
        let of = |x: u32| if (100..1000).contains(&n) { x / 100 * 100 == g && x < 1000 } else { x / 100 == g && x >= 1000 };
        let all = || NVIDIA.iter().filter(|x| of(x.0) && x.1 >= 2);
        if let Some(lo) = all().map(|x| x.1).min() {
            return Some(Card { dx12: !(100..900).contains(&n), ..card(Maker::Nvidia, lo, all().map(|x| x.1.max(x.2)).max().unwrap_or(lo)) });
        }
    }
    let x = NVIDIA.iter().find(|x| x.0 == n)?;
    let mut s = match t {
        Tail { ti: true, sup: true, .. } if n == 4070 => 95,
        Tail { ti: true, .. } if x.2 > 0 => x.2,
        Tail { sup: true, .. } if x.3 > 0 => x.3,
        _ => x.1,
    };
    let mut hi = s;
    if t.mobile || t.m {
        // the same name with a smaller power budget: how much smaller is the laptop maker's choice
        (s, hi) = (s * 7 / 10, s * 9 / 10);
    }
    Some(Card { dx12: (900..1000).contains(&n) || (1000..5999).contains(&n), ..card(Maker::Nvidia, s, hi) })
}

/// Radeon HD: (number, class).
#[rustfmt::skip]
const RADEON_HD: [(u32, u16); 60] = [
    (2400, 2), (2600, 4), (2900, 9), (3450, 2), (3470, 2), (3650, 5), (3850, 8), (3870, 9), (4350, 2), (4550, 3), (4650, 6), (4670, 7), (4770, 11), (4830, 11), (4850, 13), (4870, 15),
    (4890, 16), (5450, 3), (5550, 6), (5570, 7), (5670, 10), (5750, 13), (5770, 14), (5830, 16), (5850, 19), (5870, 21), (5970, 26), (6450, 4), (6470, 4), (6490, 5), (6520, 6), (6570, 8),
    (6670, 9), (6750, 13), (6770, 14), (6790, 16), (6850, 18), (6870, 20), (6950, 22), (6970, 24), (6990, 28), (7350, 3), (7450, 4), (7470, 4), (7570, 8), (7650, 8), (7670, 9), (7730, 10),
    (7750, 15), (7770, 18), (7790, 22), (7850, 24), (7870, 27), (7950, 30), (7970, 33), (7990, 38), (8570, 9), (8670, 10), (8770, 20), (4200, 2),
];
/// R5, R7, R9: (number, class, class of the X).
#[rustfmt::skip]
const RADEON_R: [(u32, u16, u16); 25] = [
    (220, 4, 0), (230, 4, 0), (235, 5, 0), (240, 8, 0), (250, 13, 18), (260, 20, 22), (265, 24, 0), (270, 27, 28), (280, 31, 34), (285, 32, 0), (290, 38, 41), (295, 50, 0), (330, 5, 0),
    (340, 8, 0), (350, 13, 18), (360, 20, 0), (370, 25, 27), (380, 33, 35), (390, 41, 43), (430, 9, 0), (435, 9, 0), (450, 15, 0), (455, 18, 0), (460, 22, 0), (470, 36, 0),
];
/// RX: (number, class, class of the XT, class of the XTX).
#[rustfmt::skip]
const RADEON_RX: [(u32, u16, u16, u16); 40] = [
    (460, 22, 0, 0), (470, 36, 0, 0), (480, 40, 0, 0), (550, 16, 0, 0), (560, 23, 0, 0), (570, 37, 0, 0), (580, 41, 0, 0), (590, 44, 0, 0),
    (5300, 32, 0, 0), (5500, 38, 41, 0), (5600, 50, 52, 0), (5700, 57, 62, 0),
    (6300, 18, 0, 0), (6400, 31, 0, 0), (6500, 37, 37, 0), (6600, 57, 63, 0), (6650, 64, 64, 0), (6700, 66, 71, 0), (6750, 74, 74, 0), (6800, 82, 91, 0), (6850, 80, 80, 0), (6900, 95, 95, 0), (6950, 98, 98, 0),
    (7400, 40, 0, 0), (7600, 66, 68, 0), (7650, 67, 0, 0), (7700, 79, 79, 0), (7800, 86, 86, 0), (7900, 90, 102, 110),
    (8060, 0, 0, 0), (9060, 68, 75, 0), (9070, 93, 100, 0),
    (400, 22, 0, 0), (500, 16, 0, 0), (5000, 32, 0, 0), (6000, 18, 0, 0), (7000, 40, 0, 0), (9000, 68, 0, 0), (540, 14, 0, 0), (640, 18, 0, 0),
];
/// The Radeon Pro of Macs: (number, class).
#[rustfmt::skip]
const RADEON_PRO: [(u32, u16); 10] = [(450, 13), (455, 15), (460, 18), (555, 18), (560, 21), (570, 30), (575, 32), (580, 36), (5300, 26), (5500, 31)];
/// Graphics inside AMD's laptop processors: (number, class).
#[rustfmt::skip]
const RADEON_IGPU: [(u32, u16); 16] =
    [(610, 6), (660, 21), (680, 28), (740, 19), (760, 26), (780, 32), (820, 12), (840, 22), (860, 29), (880, 34), (890, 37), (530, 9), (520, 7), (535, 11), (8050, 52), (8060, 58)];
/// Radeons before the HD names (X800 and older).
#[rustfmt::skip]
const RADEON_OLD: [(u32, u16); 16] =
    [(7000, 0), (7500, 0), (8500, 1), (9200, 1), (9500, 1), (9600, 1), (9700, 1), (9800, 1), (300, 1), (550, 1), (600, 1), (700, 1), (800, 2), (1300, 2), (1600, 3), (1800, 4)];

#[derive(Clone, Copy, PartialEq)]
enum Line {
    None,
    Hd,
    R,
    Rx,
    Vega,
    OldX,
}

fn radeon(n: u32, t: Tail, line: Line) -> Option<Card> {
    let c = |lo: u16, hi: u16| card(Maker::Amd, lo, hi);
    // "HD 7000 series"
    let hds = || {
        let of = || RADEON_HD.iter().filter(|x| n >= 2000 && n.is_multiple_of(1000) && x.0 / 1000 == n / 1000).map(|x| x.1);
        // "HD 7800" is the 7850 and the 7870
        let near = || RADEON_HD.iter().filter(|x| n >= 2000 && n.is_multiple_of(100) && x.0 / 100 == n / 100).map(|x| x.1);
        of().min().zip(of().max()).or_else(|| near().min().zip(near().max())).map(|(a, b)| c(a, b))
    };
    let hd = || RADEON_HD.iter().find(|x| x.0 == n).map(|x| if t.m { c(x.1 * 6 / 10, x.1 * 7 / 10) } else { c(x.1, x.1) });
    let r = || {
        RADEON_R.iter().find(|x| x.0 == n).map(|x| {
            let s = if t.x && x.2 > 0 { x.2 } else { x.1 };
            // "R9 M380X" is another, weaker card
            if t.m {
                c(s * 5 / 10, s * 7 / 10)
            } else {
                c(s, s)
            }
        })
    };
    let rx = || {
        let x = RADEON_RX.iter().find(|x| x.0 == n && x.1 > 0)?;
        let s = match t {
            Tail { xtx: true, .. } if x.3 > 0 => x.3,
            Tail { gre: true, .. } => x.1,
            Tail { xt: true, .. } if x.2 > 0 => x.2,
            _ => x.1,
        };
        let c = if t.m || t.mobile || t.sup { c(s * 7 / 10, s * 9 / 10) } else { c(s, if t.series { s + 40 } else { s }) };
        Some(Card { dx12: true, ..c })
    };
    let igpu = || RADEON_IGPU.iter().find(|x| x.0 == n).map(|x| Card { integrated: true, dx12: n >= 610, ..c(x.1.saturating_sub(2), x.1 + 2) });
    match line {
        Line::Vega => Some(match n {
            56 => Card { dx12: true, ..c(49, 49) },
            64 => Card { dx12: true, ..c(53, 53) },
            3 | 5 | 6 | 7 | 8 | 9 | 10 | 11 => Card { integrated: true, dx12: true, ..c(7 + n as u16, 10 + n as u16) },
            _ => return None,
        }),
        Line::OldX => RADEON_OLD.iter().find(|x| x.0 == n).map(|x| c(x.1, x.1)).or_else(|| (n == 1900 || n == 1950).then(|| c(5, 5))),
        Line::Hd => hd().or_else(hds),
        Line::R => r(),
        Line::Rx => rx().or_else(r),
        Line::None if t.m && igpu().is_some() => igpu(),
        Line::None if t.xt || t.xtx => rx(),
        // "Radeon 7850" was an HD, "Radeon 7800" is an RX; no number is both except the 6950
        Line::None => hd().or_else(rx).or_else(r).or_else(igpu).or_else(|| RADEON_OLD.iter().find(|x| x.0 == n).map(|x| c(x.1, x.1))),
    }
}

/// Intel HD, UHD: (number, class).
#[rustfmt::skip]
const INTEL_HD: [(u32, u16); 31] = [
    (2000, 3), (2500, 4), (3000, 6), (4000, 8), (4200, 7), (4400, 8), (4600, 10), (5000, 9), (5300, 6), (5500, 9), (5600, 11), (6000, 10), (400, 4), (500, 4), (505, 5), (510, 6), (515, 7),
    (520, 9), (530, 11), (600, 5), (605, 6), (610, 6), (615, 8), (617, 9), (620, 11), (630, 12), (710, 8), (730, 13), (750, 15), (770, 16), (1000, 3),
];
#[rustfmt::skip]
const INTEL_IRIS: [(u32, u16); 12] =
    [(5100, 11), (5200, 14), (540, 13), (550, 14), (555, 14), (580, 18), (6100, 11), (6200, 14), (640, 14), (645, 14), (650, 15), (655, 15)];
#[rustfmt::skip]
const INTEL_ARC: [(u32, u16); 15] =
    [(310, 23), (350, 23), (370, 28), (380, 31), (530, 34), (550, 38), (570, 44), (580, 52), (730, 44), (750, 56), (770, 60), (1370, 32), (1390, 38), (1570, 66), (1580, 72)];

fn intel(maker_line: &str, n: Option<u32>) -> Option<Card> {
    let c = |lo: u16, hi: u16| Card { integrated: true, dx12: true, ..card(Maker::Intel, lo, hi) };
    let of = |list: &[(u32, u16)]| n.and_then(|n| list.iter().find(|x| x.0 == n).map(|x| x.1));
    Some(match maker_line {
        "hd" => match of(&INTEL_HD) {
            Some(s) => Card { dx12: n.is_some_and(|n| (500..1000).contains(&n)), ..c(s.saturating_sub(1), s) },
            // the first ones had no number
            None if n.is_none() => Card { dx12: false, ..c(2, 11) },
            None => return None,
        },
        "uhd" => of(&INTEL_HD).map_or(c(8, 16), |s| c(s, s)),
        "iris" => of(&INTEL_IRIS).map_or(c(11, 18), |s| c(s, s)),
        "xe" => c(17, 24),
        "gma" => Card { dx12: false, ..c(1, 1) },
        _ => return None,
    })
}

/// Apple's chips: generation, then the plain one, Pro, Max, Ultra.
const APPLE: [[u16; 4]; 5] = [[28, 47, 60, 74], [34, 52, 68, 84], [37, 53, 76, 92], [42, 61, 86, 100], [50, 70, 96, 110]];

pub(super) fn apple_tier(w: &[Word], i: usize) -> usize {
    match w.get(i).map(|x| x.s.as_str()) {
        Some("pro") => 1,
        Some("max") => 2,
        Some("ultra") => 3,
        _ => 0,
    }
}

/// Every card named in a text that went through [`plain`]. The flag says that a card stands there which this table does not know.
pub fn cards(text: &str) -> (Vec<Card>, bool) {
    let w = words(text);
    let is = |i: usize, s: &str| w.get(i).is_some_and(|x| x.s == s);
    let mut out: Vec<Card> = Vec::new();
    let mut unknown = false;
    let (mut maker, mut line, mut mx) = (None::<Maker>, Line::None, false);
    let mut i = 0;
    while i < w.len() {
        let next_num = |k: usize| w.get(k).and_then(Word::num);
        if let Some(gb) = amount_at(&w, i) {
            if let Some(c) = out.last_mut().filter(|c| c.vram.is_none() && !c.integrated) {
                c.vram = Some(gb);
            }
            i += 2;
            continue;
        }
        match w[i].s.as_str() {
            "nvidia" | "geforce" | "nvida" | "nvdia" | "gforce" => (maker, line, mx) = (Some(Maker::Nvidia), Line::None, false),
            "gtx" | "rtx" | "gts" | "gt" => (maker, line, mx) = (Some(Maker::Nvidia), Line::None, false),
            // "Vega" and "Fury" without the R9 in front
            "fury" if maker == Some(Maker::Amd) => out.push(Card { dx12: true, ..card(Maker::Amd, 44, 47) }),
            "mx" if next_num(i + 1).is_some_and(|n| n < 600) => (maker, mx) = (Some(Maker::Nvidia), true),
            "amd" | "ati" | "radeon" => (maker, line) = (Some(Maker::Amd), Line::None),
            "rx" => (maker, line) = (Some(Maker::Amd), Line::Rx),
            "vega" => {
                (maker, line) = (Some(Maker::Amd), Line::Vega);
                if next_num(i + 1).is_none_or(|n| amount_at(&w, i + 1).is_some() || radeon(n, Tail::default(), Line::Vega).is_none()) {
                    out.push(Card { integrated: true, dx12: true, ..card(Maker::Amd, 10, 53) });
                    line = Line::None;
                }
            }
            "r" if w.get(i + 1).is_some_and(|x| x.glued && matches!(x.s.as_str(), "5" | "7" | "9")) => {
                (maker, line) = (Some(Maker::Amd), Line::R);
                i += 1;
                if is(i + 1, "m") {
                    // R9 M380
                    if let Some(c) = next_num(i + 2).and_then(|n| radeon(n, Tail { m: true, ..tail(&w, i + 3) }, Line::R)) {
                        out.push(c);
                        i += 2;
                    }
                }
                if is(i + 1, "nano") {
                    out.push(Card { dx12: true, ..card(Maker::Amd, 44, 47) });
                }
            }
            "x" if maker == Some(Maker::Amd) && w.get(i + 1).is_some_and(|x| x.glued) && next_num(i + 1).is_some_and(|n| n >= 300) => line = Line::OldX,
            "intel" => (maker, line) = (Some(Maker::Intel), Line::None),
            "hd" | "uhd" => {
                let kind = w[i].s.clone();
                // "Intel HD Graphics 4000", "HD 4000"
                let mut k = i + 1;
                while ["graphics", "graphic", "family", "gpu", "intel"].iter().any(|s| is(k, s)) {
                    k += 1;
                }
                let n = next_num(k).filter(|_| amount_at(&w, k).is_none());
                let radeon_hd = kind == "hd" && n.is_some_and(|n| radeon(n, Tail::default(), Line::Hd).is_some());
                if radeon_hd && maker != Some(Maker::Intel) {
                    (maker, line) = (Some(Maker::Amd), Line::Hd);
                } else if let Some(c) = n.and_then(|n| intel(&kind, Some(n))) {
                    out.push(c);
                    i = k;
                } else if radeon_hd {
                    (maker, line) = (Some(Maker::Amd), Line::Hd);
                } else if maker == Some(Maker::Intel) || kind == "uhd" || is(i + 1, "graphics") {
                    out.extend(intel(&kind, None));
                } else {
                    line = Line::Hd;
                }
            }
            "iris" | "gma" => {
                let kind = if (i + 1..i + 4).any(|k| is(k, "xe")) { "xe" } else { w[i].s.as_str() };
                let k = (i + 1..i + 5).find(|k| next_num(*k).is_some_and(|n| n >= 500));
                out.extend(intel(kind, k.and_then(next_num)));
                i = k.unwrap_or(i);
            }
            "arc" => {
                maker = Some(Maker::Intel);
                let k = (i + 1..i + 4).find(|k| (is(*k, "a") || is(*k, "b")) && w.get(k + 1).is_some_and(|x| x.glued && x.num().is_some()));
                let igpu = (i + 1..i + 4).find_map(|k| next_num(k).filter(|n| matches!(n, 130 | 140) && !is(k - 1, "a")));
                if let Some(k) = k {
                    let n = next_num(k + 1).unwrap_or(0) + if is(k, "b") { 1000 } else { 0 };
                    match INTEL_ARC.iter().find(|x| x.0 == n) {
                        // the B370 and B390 sit in the processor
                        Some(x) => out.push(Card {
                            integrated: matches!(n, 1370 | 1390),
                            dx12: true,
                            ..card(Maker::Intel, x.1, if is(k + 2, "m") { x.1 + 3 } else { x.1 })
                        }),
                        None => unknown = true,
                    }
                    i = k + 1;
                } else if let Some(n) = igpu {
                    let s = if n == 130 { 30 } else { 34 };
                    out.push(Card { integrated: true, dx12: true, ..card(Maker::Intel, s, s + 3) });
                } else {
                    out.push(Card { integrated: true, dx12: true, ..card(Maker::Intel, 23, 60) });
                }
            }
            "a" | "b" if maker == Some(Maker::Intel) && w.get(i + 1).is_some_and(|x| x.glued) => {
                let n = next_num(i + 1).unwrap_or(0) + if is(i, "b") { 1000 } else { 0 };
                if let Some(x) = INTEL_ARC.iter().find(|x| x.0 == n) {
                    out.push(Card { dx12: true, ..card(Maker::Intel, x.1, x.1) });
                    i += 1;
                }
            }
            "titan" => out.push(Card { dx12: true, ..card(Maker::Nvidia, 35, 75) }),
            "adreno" => out.push(Card { integrated: true, dx12: true, ..card(Maker::Other, 12, 30) }),
            // Steam Deck
            "custom" if maker == Some(Maker::Amd) && is(i + 1, "gpu") => {
                out.push(Card { integrated: true, dx12: true, ..card(Maker::Amd, 22, 26) });
                i += 2;
            }
            "quadro" | "firepro" | "nvs" | "tesla" => {
                unknown = true;
                maker = None;
            }
            "m" if (maker == Some(Maker::Apple) || is(i.wrapping_sub(1), "apple")) && w.get(i + 1).is_some_and(|x| x.glued) => {
                if let Some(g) = next_num(i + 1).filter(|n| (1..=APPLE.len() as u32).contains(n)) {
                    let s = APPLE[g as usize - 1][apple_tier(&w, i + 2)];
                    out.push(Card { integrated: true, dx12: true, ..card(Maker::Apple, s, s) });
                } else {
                    unknown = true;
                }
                i += 1;
            }
            // the R9 M295X of an iMac, written without its line
            "m" if maker == Some(Maker::Amd) && line == Line::None && w.get(i + 1).is_some_and(|x| x.glued) => {
                if let Some(c) = next_num(i + 1).and_then(|n| radeon(n, Tail { m: true, ..tail(&w, i + 2) }, Line::R)) {
                    out.push(c);
                    i += 1;
                }
            }
            "apple" => maker = Some(Maker::Apple),
            "silicon" => out.push(Card { integrated: true, dx12: true, ..card(Maker::Apple, APPLE[0][0], APPLE[0][0]) }),
            _ => {
                let glued_x = |k: usize| w.get(k).is_some_and(|x| x.s == "x" && x.glued) && w.get(k + 1).is_some_and(|x| x.glued && x.num().is_some());
                let screen = glued_x(i + 1) || (i >= 2 && w[i].glued && is(i - 1, "x") && next_num(i - 2).is_some_and(|n| n >= 600));
                let what = w.get(i + 1).filter(|x| x.glued || matches!(x.s.as_str(), "mhz" | "fps" | "hz")).map(|x| x.s.as_str());
                let skip = screen || matches!(what, Some("p" | "hz" | "mhz" | "fps" | "k" | "bit" | "i"));
                if let Some(n) = w[i].num().filter(|n| (*n >= 10 || line == Line::Vega) && !skip && w[i].s.len() <= 4) {
                    let t = tail(&w, i + 1);
                    if n < 100 && !t.series && line != Line::Vega {
                        i += 1;
                        continue;
                    }
                    let pro = is(i.wrapping_sub(1), "pro") && maker == Some(Maker::Amd);
                    // "RTX 4080 or 7900 XTX", "GeForce 110MX"
                    let other_maker = (t.xt || t.xtx) && maker == Some(Maker::Nvidia);
                    let mx = mx || (is(i + 1, "mx") && w[i + 1].glued);
                    let found = match maker {
                        Some(Maker::Nvidia) if other_maker => radeon(n, t, Line::Rx),
                        Some(Maker::Nvidia) => nvidia(n, t, mx),
                        Some(Maker::Amd) if pro => RADEON_PRO.iter().find(|x| x.0 == n).map(|x| Card { dx12: true, ..card(Maker::Amd, x.1, x.1 + 2) }),
                        Some(Maker::Amd) => radeon(n, t, line),
                        Some(Maker::Intel) => intel("hd", Some(n)),
                        _ => None,
                    };
                    match found {
                        Some(mut c) => {
                            // the 3 GB version is a weaker card, not only one with less memory
                            if n == 1060 && maker == Some(Maker::Nvidia) && amount_at(&w, i + 1) == Some(3.0) {
                                c.rank = Rank { lo: 38, hi: 38, ..c.rank };
                            }
                            out.push(c);
                        }
                        None => unknown |= matches!(maker, Some(Maker::Nvidia | Maker::Amd)) && n >= 100,
                    }
                    if line == Line::Vega {
                        line = Line::None;
                    }
                }
            }
        }
        i += 1;
    }
    (out, unknown)
}

/// A card of a generation that came after the tables: at least what the same place in the last known one was (a tenth less, to be
/// safe), without an upper end. So it can get a "probably", and never a "too weak". Without this, a new number would be unknown at
/// best and at worst be read as an old card of the same number (GeForce 6600, Radeon X800).
pub fn newer(name: &str) -> Option<Card> {
    let text = plain(name);
    let w = words(&text);
    let at = |s: &str| w.iter().position(|x| x.s == s);
    let num = |i: usize| w.get(i).and_then(Word::num);
    let c = |maker, lo: u16, integrated| Some(Card { integrated, dx12: true, ..card(maker, lo, OPEN) });
    let safe = |class: u16, t: Tail| if t.mobile || t.m { class * 6 / 10 } else { class * 9 / 10 };
    if let Some(i) = at("rtx") {
        let n = num(i + 1).filter(|n| (6000..100_000).contains(n))?;
        let last = NVIDIA.iter().find(|x| x.0 == 5000 + n % 100)?;
        return c(Maker::Nvidia, safe(last.1, tail(&w, i + 2)), false);
    }
    if let Some(i) = at("rx") {
        let n = num(i + 1).filter(|n| (9000..100_000).contains(n) && !RADEON_RX.iter().any(|x| x.0 == *n))?;
        let class = match n % 100 {
            50 => 40,
            60 => 68,
            70 | 80 | 90 => 93,
            _ => return None,
        };
        return c(Maker::Amd, safe(class, tail(&w, i + 2)), false);
    }
    if let Some(i) = at("arc") {
        let k = (i + 1..i + 4).find(|k| w.get(*k).is_some_and(|x| x.s.len() == 1 && x.s.as_str() >= "b") && w.get(k + 1).is_some_and(|x| x.glued))?;
        let n = num(k + 1).filter(|n| (100..1000).contains(n))?;
        if w[k].s == "b" && INTEL_ARC.iter().any(|x| x.0 == n + 1000) {
            return None;
        }
        return c(Maker::Intel, if n >= 500 { 59 } else { 28 }, n < 500);
    }
    if let (Some(_), Some(i)) = (at("apple"), at("m")) {
        num(i + 1).filter(|n| (APPLE.len() as u32 + 1..100).contains(n))?;
        return c(Maker::Apple, APPLE[APPLE.len() - 1][apple_tier(&w, i + 2)], true);
    }
    // "Radeon 990M": graphics in the processor; the small ones of a new generation are small
    let i = at("radeon")? + 1;
    let n = num(i).filter(|n| (800..2000).contains(n) && !RADEON_IGPU.iter().any(|x| x.0 == *n))?;
    (w.get(i + 1).is_some_and(|x| x.glued && x.s == "m") && n % 10 == 0).then(|| c(Maker::Amd, 12, true))?
}

/// The card of this computer. A chip whose list of names covers several models counts as all of them.
pub fn own(name: &str) -> Option<Card> {
    if let Some(c) = newer(name) {
        return Some(c);
    }
    let text = plain(name);
    let (mut list, unknown) = cards(&text);
    if list.is_empty() && !unknown {
        // graphics in the processor, sold without a number
        if text.contains("radeon") && text.contains("graphics") {
            // from the two units of a desktop Ryzen 7000 to a Ryzen Z1 Extreme; `unnamed_chip` narrows it down by the processor
            list.push(Card { integrated: true, dx12: true, ..card(Maker::Amd, 5, 37) });
        } else if text.contains("intel") && text.contains("graphics") {
            // Linux lists a card of its own like this until it gets a name ("Battlemage G31 [Intel Graphics]")
            let own_card = text.contains("battlemage") || text.contains("celestial");
            list.push(Card { integrated: !own_card, dx12: true, ..if own_card { card(Maker::Intel, 23, OPEN) } else { card(Maker::Intel, 9, 34) } });
        }
    }
    let first = list.first()?.clone();
    let lo = list.iter().map(|c| c.rank.lo).min()?;
    let hi = list.iter().map(|c| c.rank.hi).max()?;
    Some(Card { rank: Rank { lo, hi, ..first.rank }, ..first })
}

/// "AMD Radeon Graphics" says nothing about the size; the processor it sits in does. Where it does not, a later chip may be bigger than
/// any known one.
pub fn unnamed_chip(card: &mut Card, cpu: &str) {
    if (card.integrated, card.rank.maker, card.rank.lo, card.rank.hi) == (true, Maker::Intel, 9, 34) && super::cpu::own(cpu).is_none_or(|c| c.hi == OPEN) {
        card.rank.hi = OPEN;
    }
    if !card.integrated || (card.rank.maker, card.rank.lo, card.rank.hi) != (Maker::Amd, 5, 37) {
        return;
    }
    card.rank.hi = OPEN;
    let text = plain(cpu);
    // chips of handhelds: 12 units of the 780M class, and the small one with 4
    if text.contains("ryzen z") {
        let (lo, hi) = if text.contains("z1 extreme") || text.contains("z2 extreme") {
            (27, 34)
        } else if text.contains("z1") {
            (16, 22)
        } else {
            return;
        };
        card.rank = Rank { lo, hi, ..card.rank };
        return;
    }
    let w = words(&text);
    let Some(i) = w.iter().position(|x| x.num().is_some_and(|n| (2000..10000).contains(&n))) else { return };
    let (n, laptop) = (w[i].num().unwrap_or(0), w.get(i + 1).is_some_and(|x| x.glued && matches!(x.s.as_str(), "u" | "h" | "hs" | "hx" | "g" | "ge")));
    let (lo, hi) = match n {
        2000..=5999 => (9, 20),
        7000..=7999 if laptop && matches!(n / 10 % 10, 2 | 3) => (6, 20),
        7000..=9999 if !laptop => (5, 7),
        _ => return,
    };
    card.rank = Rank { lo, hi, ..card.rank };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `tools/data.mjs` renews the list. Fails for a card Hex can make nothing of: give it a row, or name it here. The ones that are only newer than the table are printed.
    #[test]
    fn every_card_on_the_list_is_understood() {
        let list = include_str!("../../tests/fixtures/cards.txt");
        let names: Vec<&str> = list.lines().filter(|l| !l.starts_with('#')).collect();
        assert!(names.len() > 200, "{}", names.len());
        let of = |maker| names.iter().filter(|n| n.starts_with(maker)).count();
        assert!(of("NVIDIA ") > 150 && of("AMD ") > 20 && of("Intel ") > 10);
        // no place in the table yet: Hex says nothing about them
        const LEFT_OUT: [&str; 1] = ["AMD Radeon RX 7500"];
        let unknown: Vec<_> = names.iter().filter(|n| own(n).is_none() && !LEFT_OUT.contains(n)).collect();
        assert!(unknown.is_empty(), "neither in the table nor newer: {unknown:#?}");
        for n in names.iter().filter(|n| newer(n).is_some()) {
            println!("newer than the table: {n}");
        }
    }

    fn at(s: &str) -> Vec<(u16, u16)> {
        cards(&plain(s)).0.iter().map(|c| (c.rank.lo, c.rank.hi)).collect()
    }
    fn one(s: &str) -> u16 {
        let v = at(s);
        assert_eq!(v.len(), 1, "{s}: {v:?}");
        v[0].0
    }

    #[test]
    fn an_unnamed_chip_is_as_big_as_its_processor_says() {
        for (cpu, want) in [
            ("AMD Ryzen Z1 Extreme", (27, 34)),
            ("AMD Ryzen Z1", (16, 22)),
            ("AMD Ryzen Z2 Go", (5, OPEN)),
            ("AMD Ryzen AI 9 HX 670", (5, OPEN)),
            ("AMD Ryzen 7 9700X 8-Core Processor", (5, 7)),
        ] {
            let mut c = own("AMD Radeon(TM) Graphics").unwrap();
            unnamed_chip(&mut c, cpu);
            assert_eq!((c.rank.lo, c.rank.hi), want, "{cpu}");
        }
    }

    #[test]
    fn the_same_card_however_it_is_written() {
        for s in [
            "NVIDIA GeForce GTX 1060",
            "GTX1060",
            "Nvidia 1060",
            "NVIDIA GEFORCE GTX 1060 6 GB",
            "geforce\u{ae} gtx\u{2122} 1060 (6GB)",
            "GTX 1060 at 1920x1080",
            "GTX 1060 @ 1080p 60fps",
        ] {
            assert_eq!(one(s), 40, "{s}");
        }
        assert_eq!(one("RTX 3060ti"), 66);
        assert_eq!(one("Nvidia 2060 Super"), 56);
        assert_eq!(one("GTX 1660S"), 46);
        assert_eq!(one("GeForce GTX 1060 3 GB"), 38);
        assert_eq!(at("GeForce RTX 3060 / 3070"), [(56, 56), (70, 70)]);
    }

    #[test]
    fn radeons_of_all_ages() {
        assert_eq!(one("AMD Radeon HD 7850"), 24);
        assert_eq!(one("Radeon 7850"), 24);
        assert_eq!(one("AMD Radeon 5600XT (6 GB)"), 52);
        assert_eq!(one("RX 7800 XT"), 86);
        assert_eq!(one("Radeon R9 290X"), 41);
        assert_eq!(one("RX Vega 56 8GB"), 49);
        assert_eq!(one("ATI Radeon X1300"), 2);
        assert_eq!(one("Radeon HD 6950"), 22);
        assert_eq!(one("RX 6950 XT"), 98);
        assert_eq!(one("AMD R7 370"), 25);
        assert_eq!(one("RX 7900 XTX"), 110);
        assert_eq!(at("RX580 / RX 5700 XT"), [(41, 41), (62, 62)]);
        assert_eq!(at("NVIDIA RTX 4080 or 7900 XTX"), [(104, 104), (110, 110)]);
        assert_eq!(at("AMD Fury or GTX 1070"), [(44, 47), (48, 48)]);
        assert_eq!(at("AMD R9 Fury X"), [(44, 47)]);
        assert_eq!(at("AMD Radeon RX Vega 6 / Intel HD 630"), [(13, 16), (11, 12)]);
        assert_eq!(at("Radeon HD 7800 or better"), [(24, 27)]);
        assert_eq!(at("AMD M295X"), [(25, 35)]);
        assert_eq!(at("NVIDIA GeForce 110MX"), [(11, 13)]);
    }

    #[test]
    fn graphics_inside_the_processor() {
        assert_eq!(at("Intel HD Graphics 4000"), [(7, 8)]);
        assert_eq!(at("Intel HD 4600 / GeForce 9600"), [(9, 10), (8, 8)]);
        assert_eq!(at("Intel HD Graphics"), [(2, 11)]);
        assert!(own("Intel(R) UHD Graphics 770").unwrap().integrated);
        assert!(own("AMD Radeon(TM) Graphics").unwrap().integrated);
        let sized = |cpu: &str| {
            let mut c = own("AMD Radeon(TM) Graphics").unwrap();
            unnamed_chip(&mut c, cpu);
            (c.rank.lo, c.rank.hi)
        };
        assert_eq!(sized("AMD Ryzen 7 5800H with Radeon Graphics"), (9, 20));
        assert_eq!(sized("AMD Ryzen 7 7800X3D 8-Core Processor"), (5, 7));
        assert_eq!(sized("AMD Ryzen Z1 Extreme"), (27, 34));
        assert_eq!(own("AMD Radeon 780M Graphics").unwrap().rank.lo, 30);
        assert_eq!(own("NVIDIA GeForce GTX 860M").unwrap().rank.lo, 18, "not AMD's 860M");
        assert_eq!(own("AMD Custom GPU 0405").unwrap().rank.lo, 22);
        assert_eq!(own("Apple M3 Pro").unwrap().rank.lo, 53);
    }

    #[test]
    fn laptop_versions_are_weaker() {
        let l = own("NVIDIA GeForce RTX 3070 Laptop GPU").unwrap().rank;
        assert!(l.hi < 70 && l.lo == 49);
        assert!(own("NVIDIA GeForce RTX 2070 with Max-Q Design").unwrap().rank.hi < 57);
        for s in ["NVIDIA GeForce RTX 3050 4GB Laptop GPU", "NVIDIA GeForce RTX 3050 6GB Laptop GPU", "NVIDIA GeForce RTX 3050 A Laptop GPU"] {
            assert_eq!(own(s).unwrap().rank.hi, 40, "{s}");
        }
        assert_eq!(own("NVIDIA GeForce RTX 3050 6GB").unwrap().rank.lo, 45);
        assert_eq!(own("Intel Battlemage G31 Graphics").unwrap().rank.hi, OPEN);
        assert_eq!(own("Intel Arrow Lake-S Graphics").unwrap().rank.hi, 34);
        assert!(own("AMD Radeon RX 6600M").unwrap().rank.hi < 57);
    }

    #[test]
    fn several_names_for_one_chip_and_unknown_ones() {
        let c = own("AMD Radeon RX 6800/6800 XT / 6900 XT").unwrap();
        assert_eq!((c.rank.lo, c.rank.hi), (82, 95));
        assert!(own("NVIDIA Quadro P2000").is_none());
        assert!(own("PCI 10de:9999").is_none());
        assert_eq!(cards(&plain("GeForce GTX 1060, Quadro K2000")).0.len(), 1);
    }

    /// Extend the tables, not this test: a card that is in them now moves to a later made-up number.
    #[test]
    fn a_card_newer_than_the_tables_has_no_upper_end() {
        for s in [
            "NVIDIA GeForce RTX 6060",
            "NVIDIA GeForce RTX 6070 Ti",
            "NVIDIA GeForce RTX 6050 Laptop GPU",
            "NVIDIA GeForce RTX 7090",
            "NVIDIA GeForce RTX 10070",
            "AMD Radeon RX 9080 XT",
            "AMD Radeon RX 9050",
            "AMD Radeon RX 10070 XT Graphics",
            "AMD Radeon 990M Graphics",
            "AMD Radeon(TM) 960M",
            "Intel(R) Arc(TM) B770 Graphics",
            "Intel(R) Arc(TM) C580 Graphics",
            "Apple M6",
            "Apple M7 Max",
        ] {
            assert_eq!(own(s).map(|c| c.rank.hi), Some(OPEN), "{s}");
        }
        let lo = |s: &str| own(s).unwrap().rank.lo;
        assert!(lo("NVIDIA GeForce RTX 6070") > lo("NVIDIA GeForce RTX 6070 Laptop GPU"));
        assert!(lo("NVIDIA GeForce RTX 6060") < lo("NVIDIA GeForce RTX 5060"));
    }

    #[test]
    fn a_known_or_an_unreadable_card_is_not_called_new() {
        for s in [
            "NVIDIA GeForce RTX 5090",
            "AMD Radeon RX 9070 XT",
            "Intel(R) Arc(TM) B580 Graphics",
            "Intel(R) Arc(TM) B390 GPU",
            "Apple M5 Pro",
            "AMD Radeon 890M Graphics",
            "NVIDIA GeForce 6600",
            "ATI Radeon X800",
        ] {
            assert!(own(s).is_some_and(|c| c.rank.hi != OPEN), "{s}");
        }
        for s in
            ["NVIDIA RTX 6000 Ada Generation", "NVIDIA RTX PRO 6000 Blackwell", "Intel(R) Arc(TM) Pro B60 Graphics", "Moore Threads S80", "NVIDIA GeForce RTX"]
        {
            assert!(own(s).is_none(), "{s}");
        }
    }

    #[test]
    fn numbers_that_are_no_cards() {
        for s in ["DirectX 11 compatible with 1024 MB", "1920x1080 display", "OpenGL 3.3", "Nvidia card with 2048 MB VRAM", "AMD Radeon at 1080p"] {
            assert!(at(s).is_empty(), "{s}: {:?}", at(s));
        }
        assert_eq!(cards(&plain("GTX 970 4GB / RX 480 8 GB")).0.iter().map(|c| c.vram).collect::<Vec<_>>(), [Some(4.0), Some(8.0)]);
    }
}
