//! "Will it run here?": the published requirements of a game next to this computer, as one judgement.
//!
//! Pure: no network, no files, no operating system. It would rather say "not sure" than promise something: a yes needs every part the
//! text asks for to be understood and at least as good, a no needs a clear distance. Nothing here speaks about frames per second.

pub mod anticheat;
pub mod cpu;
pub mod gpu;
pub mod rank;
pub mod req;
pub mod riot;
pub mod words;

use rank::{meets, Maker, Rank};
use req::{Block, Feature, Graphics};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Windows,
    Macos,
    Linux,
}

/// This computer, as far as it is known.
#[derive(Debug, Clone)]
pub struct Machine {
    pub os: Os,
    /// Windows: 10.0.build. macOS: the product version.
    pub os_version: (u32, u32, u32),
    pub arm: bool,
    pub ram_gb: Option<u32>,
    pub cpu: Option<Rank>,
    pub cards: Vec<OwnCard>,
    /// There is a card this table does not know: nobody can call the computer too weak then.
    pub strange_card: bool,
    /// Parts from after the tables were written ([`rank::OPEN`]): what is said about them is a "probably".
    pub newer: Vec<Part>,
    /// Most free space on one drive that games can go to, in GB.
    pub free_gb: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct OwnCard {
    pub card: gpu::Card,
    pub vram_gb: Option<f32>,
}

/// Memory as it was sold: the system keeps a part for itself and reports less.
pub fn sold_memory(bytes: u64) -> Option<u32> {
    const SIZES: [u32; 17] = [1, 2, 3, 4, 6, 8, 12, 16, 20, 24, 32, 40, 48, 64, 96, 128, 256];
    let gb = bytes as f64 / f64::from(1u32 << 30);
    let up = SIZES.iter().copied().find(|s| f64::from(*s) >= gb - 0.05 && gb >= f64::from(*s) * 0.86);
    up.or(Some(gb.round() as u32)).filter(|g| *g > 0)
}

impl Machine {
    /// Takes the parts by the names the system gives them.
    pub fn new(os: Os, cpu: Option<&str>, gpus: &[(String, Option<u64>)]) -> Machine {
        let mut m = Machine {
            os,
            os_version: (0, 0, 0),
            arm: false,
            ram_gb: None,
            cpu: cpu.and_then(cpu::own),
            cards: Vec::new(),
            strange_card: false,
            newer: Vec::new(),
            free_gb: None,
        };
        if m.cpu.is_some_and(|c| c.hi == rank::OPEN) {
            m.newer.push(Part::Processor);
        }
        if gpus.iter().any(|g| gpu::newer(&g.0).is_some()) {
            m.newer.push(Part::Graphics);
        }
        for (name, vram) in gpus {
            let card = gpu::own(name).map(|mut c| {
                gpu::unnamed_chip(&mut c, cpu.unwrap_or_default());
                c
            });
            match card {
                // what is set aside for graphics in the processor is not a limit: it takes more when it needs it
                Some(card) => m.cards.push(OwnCard { vram_gb: vram.filter(|_| !card.integrated).map(|b| b as f32 / (1u64 << 30) as f32), card }),
                None => m.strange_card = true,
            }
        }
        m
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Level {
    /// Everything recommended is there.
    Well,
    /// Everything of the minimum is there, more is not known.
    Enough,
    /// The minimum is there, `parts` are below what is recommended.
    Below,
    /// Part of the minimum is there (`fine`), `parts` cannot be compared.
    Partly,
    /// Nothing could be compared.
    Unsure,
    /// `parts[0]` is clearly under the minimum.
    No,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Part {
    Memory,
    Graphics,
    VideoMemory,
    Processor,
    Disk,
    System,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Verdict {
    pub level: Level,
    pub parts: Vec<Part>,
    #[serde(default)]
    pub fine: Vec<Part>,
    /// GB for memory and disk, the version for the system.
    pub need: Option<f32>,
    pub have: Option<f32>,
}

impl Verdict {
    fn of(level: Level, parts: Vec<Part>) -> Verdict {
        Verdict { level, parts, fine: Vec::new(), need: None, have: None }
    }
    fn short(part: Part, need: f32, have: f32) -> Verdict {
        Verdict { need: Some(need), have: Some(have), ..Verdict::of(Level::No, vec![part]) }
    }
}

/// What the game's page says.
#[derive(Debug, Clone, Default)]
pub struct Asks {
    pub min: Block,
    pub rec: Block,
    /// Year of the release: tells what "a Core i5" could mean.
    pub year: Option<u32>,
}

impl Asks {
    pub fn read(min: &[String], rec: &[String], os: Os, year: Option<u32>) -> Asks {
        Asks { min: req::read(min, os), rec: req::read(rec, os), year }
    }
    /// Nothing in it that could be compared.
    pub fn is_empty(&self) -> bool {
        [&self.min, &self.rec].iter().all(|b| b.memory.is_none() && b.cpus.is_empty() && b.graphics.is_none())
    }
}

/// `Some(true)` is enough, `Some(false)` is not, `None` cannot be said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Answers {
    memory: Option<bool>,
    graphics: Option<bool>,
    video_memory: Option<bool>,
    processor: Option<bool>,
}

fn compare(m: &Machine, b: &Block, year: Option<u32>) -> Answers {
    let (graphics, video_memory) = b.graphics.as_ref().map_or((None, None), |g| graphics(m, g));
    Answers {
        memory: b.memory.zip(m.ram_gb).map(|(need, have)| have as f32 + 0.1 >= need),
        graphics,
        video_memory,
        processor: m.cpu.and_then(|c| meets(c, &cpu::needs(&b.cpus, year))),
    }
}

/// What a card has to be at least to go with so much memory of its own: a text that says only "4 GB" means more than the number.
fn class_of_vram(gb: f32) -> u16 {
    match gb {
        g if g <= 0.26 => 4,
        g if g <= 0.6 => 8,
        g if g <= 1.1 => 14,
        g if g <= 2.1 => 24,
        g if g <= 3.1 => 30,
        g if g <= 4.1 => 36,
        g if g <= 6.1 => 45,
        g if g <= 8.1 => 57,
        _ => 80,
    }
}

/// Every card of the computer is tried: the best answer counts, and an unknown one turns a no into "not sure".
fn graphics(m: &Machine, g: &Graphics) -> (Option<bool>, Option<bool>) {
    let one = |own: &OwnCard| -> (Option<bool>, Option<bool>) {
        let c = &own.card;
        // memory is asked of the own maker's card where the text tells them apart
        let named = |all: bool| g.cards.iter().filter(move |x| all || x.rank.maker == c.rank.maker).filter_map(|x| x.vram).reduce(f32::min);
        let need = named(false).or_else(|| named(true)).or(g.vram);
        let memory = need.zip(own.vram_gb).map(|(n, h)| h + 0.3 >= n);
        let strong = if !g.cards.is_empty() {
            let needs: Vec<Rank> = g.cards.iter().map(|x| x.rank).collect();
            meets(c.rank, &needs)
        } else if g.any {
            Some(true)
        } else if let Some(v) = g.vram {
            // an amount alone never makes a no: that is what `memory` is for
            let fast = c.rank.lo >= class_of_vram(v) && (!c.integrated || v <= 2.1);
            (fast && g.feature.is_none_or(|f| f == Feature::Old || c.dx12)).then_some(true)
        } else {
            g.feature.and_then(|f| (c.rank.lo >= 6 && (f == Feature::Old || c.dx12)).then_some(true))
        };
        let strong = if g.no_integrated && c.integrated { strong.filter(|ok| !ok) } else { strong };
        (strong, memory)
    };
    let best = m.cards.iter().map(one).max_by_key(|(s, v)| (*s != Some(false), *v != Some(false), *s == Some(true), *v == Some(true)));
    match best {
        Some((s, v)) if m.strange_card => (s.filter(|ok| *ok && v != Some(false)), v.filter(|ok| *ok)),
        Some(x) => x,
        None => (None, None),
    }
}

/// This computer has so much more than the minimum that a missing or half understood recommendation does not matter.
fn far_above(m: &Machine, a: &Asks) -> bool {
    let twice = a.min.memory.zip(m.ram_gb).is_some_and(|(need, have)| have as f32 >= need * 2.0);
    let above = |own: Rank, need: &[Rank]| !need.is_empty() && need.iter().all(|n| n.hi != rank::OPEN && u32::from(own.lo) >= u32::from(n.hi) * 7 / 4 + 4);
    let card = a.min.graphics.as_ref().is_some_and(|g| {
        let need: Vec<Rank> = g.cards.iter().map(|c| c.rank).collect();
        let room = |c: &OwnCard| g.cards.iter().filter_map(|x| x.vram).chain(g.vram).all(|v| c.vram_gb.is_some_and(|h| h >= v * 1.4));
        m.cards.iter().any(|c| above(c.card.rank, &need) && room(c) && !(g.no_integrated && c.card.integrated))
    });
    twice && card && (!a.min.says_cpu || m.cpu.is_some_and(|c| above(c, &cpu::needs(&a.min.cpus, a.year))))
}

/// Judges a game that has a version for this system. `None`: the page asks for nothing that can be read.
pub fn judge(m: &Machine, a: &Asks) -> Option<Verdict> {
    if a.is_empty() {
        return None;
    }
    let min = compare(m, &a.min, a.year);
    if let Some(v) = too_little(m, a, &min) {
        return Some(v);
    }
    // Programs for other chips run through a translator here; how well is not written on any page.
    if m.arm && m.os == Os::Windows {
        return Some(Verdict::of(Level::Unsure, vec![Part::System]));
    }
    // Macs since 10.15 do not start 32-bit programs, and a page that names only older systems does not say which kind it is.
    if m.os == Os::Macos && a.min.os.is_some_and(|v| v < (10, 12)) && a.rec.os.is_none_or(|v| v < (10, 15)) {
        return Some(Verdict::of(Level::Unsure, vec![Part::System]));
    }

    let mut fine = Vec::new();
    let mut open = Vec::new();
    let mut note = |part: Part, asked: bool, answer: Option<bool>| match answer {
        Some(_) => fine.push(part),
        None if asked => open.push(part),
        None => {}
    };
    note(Part::Memory, a.min.says_memory, min.memory);
    // memory of the card that is not known does not matter once the card itself is good enough by name
    note(Part::Graphics, a.min.says_graphics, min.graphics);
    note(Part::Processor, a.min.says_cpu, min.processor);
    if fine.is_empty() && open.is_empty() {
        // only a recommendation is published: it can say yes, but falling short of it is no shortage
        let rec = compare(m, &a.rec, a.year);
        let all = (rec.memory, rec.graphics) == (Some(true), Some(true)) && rec.video_memory != Some(false) && (!a.rec.says_cpu || rec.processor == Some(true));
        return Some(Verdict::of(if all { Level::Well } else { Level::Unsure }, Vec::new()));
    }
    if fine.is_empty() {
        return Some(Verdict::of(Level::Unsure, open));
    }
    if !open.is_empty() {
        // above the recommended card is above the minimum too, whatever the minimum says
        let rec = compare(m, &a.rec, a.year);
        open.retain(|p| match p {
            Part::Graphics => rec.graphics != Some(true),
            Part::Processor => rec.processor != Some(true),
            _ => rec.memory != Some(true),
        });
    }
    if !open.is_empty() {
        return Some(Verdict { fine, ..Verdict::of(Level::Partly, open) });
    }

    let rec = compare(m, &a.rec, a.year);
    let below: Vec<Part> =
        [(Part::Memory, rec.memory), (Part::Graphics, rec.graphics), (Part::VideoMemory, rec.video_memory), (Part::Processor, rec.processor)]
            .into_iter()
            .filter(|(p, x)| *x == Some(false) && !(*p == Part::VideoMemory && rec.graphics == Some(false)))
            .map(|x| x.0)
            .collect();
    if !below.is_empty() {
        let numbers = (below == [Part::Memory]).then(|| (a.rec.memory, m.ram_gb.map(|g| g as f32)));
        let (need, have) = numbers.unwrap_or((None, None));
        return Some(Verdict { need, have, ..Verdict::of(Level::Below, below) });
    }
    let asked = [(a.rec.says_memory, rec.memory), (a.rec.says_graphics, rec.graphics), (a.rec.says_cpu, rec.processor)];
    let all = a.rec.says_memory && a.rec.says_graphics && asked.iter().all(|(says, x)| !says || *x == Some(true));
    let well = all && rec.video_memory != Some(false) && sensible(a) || far_above(m, a);
    Some(Verdict::of(if well { Level::Well } else { Level::Enough }, Vec::new()))
}

/// A "recommended" block weaker than the minimum is a mistake on the page, and not a base for "runs well".
fn sensible(a: &Asks) -> bool {
    let top = |b: &Block| b.graphics.as_ref().and_then(|g| g.cards.iter().map(|c| c.rank.hi).max());
    let low = |b: &Block| b.graphics.as_ref().and_then(|g| g.cards.iter().map(|c| c.rank.lo).min());
    let cards = top(&a.rec).zip(low(&a.min)).is_none_or(|(r, m)| r >= m);
    cards && a.rec.memory.zip(a.min.memory).is_none_or(|(r, m)| r >= m)
}

/// The first clear shortage, the ones a purchase cannot get around first; space can be made.
fn too_little(m: &Machine, a: &Asks, min: &Answers) -> Option<Verdict> {
    if let Some(v) = old_system(m, &a.min) {
        return Some(v);
    }
    if let (Some(false), Some(need), Some(have)) = (min.memory, a.min.memory, m.ram_gb) {
        return Some(Verdict::short(Part::Memory, need, have as f32));
    }
    if min.graphics == Some(false) {
        return Some(Verdict::of(Level::No, vec![Part::Graphics]));
    }
    if min.processor == Some(false) {
        return Some(Verdict::of(Level::No, vec![Part::Processor]));
    }
    if min.video_memory == Some(false) {
        return Some(Verdict::of(Level::No, vec![Part::VideoMemory]));
    }
    no_room(m, a)
}

fn no_room(m: &Machine, a: &Asks) -> Option<Verdict> {
    let (need, have) = a.min.disk.or(a.rec.disk).zip(m.free_gb)?;
    (need > have as f32 + 1.0).then(|| Verdict::short(Part::Disk, need, have as f32))
}

fn old_system(m: &Machine, b: &Block) -> Option<Verdict> {
    let need = b.os?;
    match m.os {
        // Windows 11 is told apart by its build
        Os::Windows if need.0 == 11 && (1..22000).contains(&m.os_version.2) => Some(Verdict::short(Part::System, 11.0, 10.0)),
        Os::Macos if m.os_version.0 > 0 && need > (m.os_version.0, m.os_version.1) => {
            let v = |a: u32, b: u32| a as f32 + b as f32 / 100.0;
            Some(Verdict::short(Part::System, v(need.0, need.1), v(m.os_version.0, m.os_version.1)))
        }
        _ => None,
    }
}

/// A Windows game that would run through Proton or CrossOver: only what is clearly missing for the game itself. Whether the layer copes
/// with it is known from reports, not from this page.
pub fn shortage(m: &Machine, a: &Asks) -> Option<Verdict> {
    let mut min = compare(m, &a.min, a.year);
    if m.os == Os::Macos && m.cards.iter().all(|c| c.card.rank.maker == Maker::Apple) {
        // other chips, other memory: the PC's names do not translate
        (min.processor, min.video_memory) = (None, None);
    }
    let layer = Asks { min: Block { os: None, ..a.min.clone() }, rec: a.rec.clone(), year: a.year };
    too_little(m, &layer, &min)
}

/// "11 Sep, 2017", "2017-09-11", "11 сен. 2017 г."
pub fn year_of(date: &str) -> Option<u32> {
    words::words(date).iter().filter_map(words::Word::num).find(|y| (1980..2100).contains(y))
}

#[cfg(test)]
mod tests;
