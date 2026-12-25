//! "What to play": picks a few games the user owns and gives one plain reason for each. Pure: the caller gathers what is
//! already on this computer (play time, sessions, status, cached time to beat and genres); nothing here asks the network.
//!
//! A reason is only given when the data supports it. "About 2 h left" needs a launcher that reports the whole play time;
//! a launcher that does not can only be said to have no launches seen by Hex.
//!
//! What it learns is small and stays here ([`Memory`]): a game turned down again and again rests longer, a genre turned down in several
//! games comes less often, and a game that was shown for days without being started makes room for others.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    #[default]
    Any,
    /// Something already started.
    Continue,
    /// Something never started.
    New,
    /// Something to play with others.
    Together,
}

/// How a game is played with others; the closest way it has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum With {
    /// At one screen.
    Local,
    /// With each other over the network.
    Coop,
    Online,
}

#[derive(Debug, Clone, Default)]
pub struct Candidate {
    pub id: String,
    pub title: String,
    pub installed: bool,
    pub favorite: bool,
    pub status: Option<String>,
    pub playtime_secs: u64,
    /// The launcher knows the whole play time (Steam does); otherwise it is only what Hex saw.
    pub full_time: bool,
    pub last_played: Option<i64>,
    /// Lengths of the sessions Hex recorded.
    pub sessions: Vec<u64>,
    /// Hours of the main story (HowLongToBeat cache).
    pub story_hours: Option<f32>,
    /// Steam store genres: (id, name).
    pub genres: Vec<(u32, String)>,
    /// Played only with others, so there is no story to finish.
    pub online: bool,
    /// How it is played with others, as far as that is known.
    pub with: Option<With>,
    /// When it came into the library.
    pub added_at: Option<i64>,
    /// The user's own rating, 1 to 5.
    pub rating: Option<u8>,
    /// How often it was turned down, and on how many days it was shown, since it was last played.
    pub skips: u32,
    pub seen: u32,
    /// Lent by the Steam family and not installed: a bought game that fits as well comes first.
    pub lent: bool,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Ask {
    /// How long the user wants to play; `None` = does not matter.
    pub minutes: Option<u32>,
    pub mode: Mode,
    pub now: i64,
}

/// Why this game. The UI words it (`play.why.*`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Reason {
    /// The main story has about this much left.
    Left {
        hours: f32,
    },
    /// Sessions of this game usually take this long.
    Usual {
        minutes: u32,
    },
    LastPlayed {
        at: i64,
    },
    /// Play time without a date. `via_hex`: only what Hex saw.
    Played {
        secs: u64,
        via_hex: bool,
    },
    /// The user marked it "playing".
    Playing,
    /// Not started; the main story takes about this long.
    Story {
        hours: f32,
    },
    /// Not started and marked "planned".
    Planned,
    /// Not started; shares a genre with a game the user played a lot.
    LikeGame {
        genre: String,
        title: String,
    },
    /// Never started. `sure` is false when the launcher does not report launches, so only Hex' own record says so.
    NeverStarted {
        sure: bool,
    },
    /// Not started and new in the library.
    Added,
    /// The user asked for something to play with others.
    Together {
        with: With,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pick {
    pub id: String,
    pub installed: bool,
    pub reason: Reason,
}

/// Genres too broad to say two games are alike: action, casual, indie, free to play, early access, multiplayer.
const BROAD: [u32; 6] = [1, 4, 23, 37, 70, 29];
/// Play time that makes a game a favourite worth comparing with.
const LIKED_SECS: u64 = 5 * 3600;
/// A game that came this lately is new.
const NEW_DAYS: i64 = 30;
/// A game that has to be installed first takes one place of three when it scores at least this: planned, a favourite, a short story, a liked genre.
const WORTH_INSTALLING: f32 = 18.0;
/// ... and when there is time for a download.
const DOWNLOAD_MINUTES: u32 = 180;
/// Games of one genre turned down before the genre counts as unwanted.
const TIRED_GENRE: u32 = 3;

/// Things a library holds that are not a game to spend an evening on, and tries of one. By name: launchers rarely say.
pub fn is_no_game(title: &str) -> bool {
    let t = title.trim().to_lowercase();
    const LAST: [&str; 12] = ["demo", "playtest", "soundtrack", "ost", "artbook", "benchmark", "sdk", "server", "editor", "modkit", "toolkit", "wallpaper"];
    // "Demo" alone may be the name of a game, "Something Demo" is a try of one
    let words: Vec<&str> = t.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    hex_sources::is_non_game_name(title)
        || (words.len() > 1 && words.last().is_some_and(|w| LAST.contains(w)))
        || [
            "(demo)",
            " demo:",
            "mod kit",
            "modding kit",
            "mod tools",
            "modding tools",
            "creation kit",
            "original soundtrack",
            "dedicated server",
            "digital artbook",
        ]
        .iter()
        .any(|w| t.contains(w))
}

pub fn started(c: &Candidate) -> bool {
    c.playtime_secs > 0 || c.last_played.is_some() || !c.sessions.is_empty()
}

/// Story time left in hours; `None` when it cannot be told or the story is behind.
fn left(c: &Candidate) -> Option<f32> {
    let h = c.story_hours.filter(|_| c.full_time && !c.online)? - c.playtime_secs as f32 / 3600.0;
    (h >= 0.5).then_some(h)
}

/// The middle length of the recorded sessions, in minutes. Three at least: one evening is not a habit.
fn usual(c: &Candidate) -> Option<u32> {
    let mut v: Vec<u64> = c.sessions.iter().copied().filter(|s| *s >= 300).collect();
    v.sort_unstable();
    (v.len() >= 3).then(|| (v[v.len() / 2] / 60) as u32)
}

/// Stable during a day, different the next: games without any data do not always come in the same order.
fn shuffle(id: &str, now: i64) -> f32 {
    let seed = 0xcbf2_9ce4_8422_2325u64 ^ now.div_euclid(crate::playlog::DAY) as u64;
    let h = id.bytes().fold(seed, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3));
    ((h >> 20) % 1000) as f32 / 100.0
}

/// Do sessions of this length fit the time there is? A quarter of an hour fits an evening too, but is no reason to choose the game for one.
fn fits_time(usual: u32, minutes: u32) -> bool {
    usual as f32 <= minutes as f32 * 1.15 && (minutes < DOWNLOAD_MINUTES || usual >= 60)
}

/// How well the genres suit a short or a long evening.
fn genre_fit(c: &Candidate, minutes: Option<u32>) -> f32 {
    let has = |ids: &[u32]| c.genres.iter().any(|g| ids.contains(&g.0));
    let (long, short) = (has(&[2, 3, 28, 29]), has(&[4, 9, 18, 23]));
    match minutes {
        Some(m) if m <= 45 => short as u8 as f32 * 8.0 - long as u8 as f32 * 12.0,
        Some(m) if m >= 180 => long as u8 as f32 * 6.0,
        _ => 0.0,
    }
}

struct Taste<'a> {
    /// Genre id -> the most played game of that genre.
    best: HashMap<u32, &'a Candidate>,
    /// Genre id -> games of it that were turned down.
    tired: HashMap<u32, u32>,
}

impl<'a> Taste<'a> {
    fn new(all: &'a [Candidate]) -> Taste<'a> {
        let mut best: HashMap<u32, &Candidate> = HashMap::new();
        let mut tired: HashMap<u32, u32> = HashMap::new();
        for g in all.iter().filter(|c| c.skips > 0).flat_map(|c| &c.genres).filter(|g| !BROAD.contains(&g.0)) {
            *tired.entry(g.0).or_default() += 1;
        }
        let liked = |c: &&Candidate| c.playtime_secs >= LIKED_SECS && c.status.as_deref() != Some("dropped") && c.rating.is_none_or(|r| r > 2);
        for c in all.iter().filter(liked) {
            for g in c.genres.iter().filter(|g| !BROAD.contains(&g.0)) {
                let e = best.entry(g.0).or_insert(c);
                if c.playtime_secs > e.playtime_secs {
                    *e = c;
                }
            }
        }
        Taste { best, tired }
    }
    /// What was learned from the user's "another one" and from what was shown in vain.
    fn learned(&self, c: &Candidate) -> f32 {
        let genre = c.genres.iter().filter_map(|g| self.tired.get(&g.0)).max().copied().unwrap_or(0);
        -(c.seen.min(5) as f32 * 7.0 + c.skips.min(4) as f32 * 10.0 + if genre >= TIRED_GENRE { (genre * 4).min(20) as f32 } else { 0.0 })
    }
    fn like(&self, c: &Candidate) -> Option<(&'a Candidate, String)> {
        c.genres.iter().filter_map(|g| self.best.get(&g.0).map(|b| (*b, g.1.clone()))).filter(|(b, _)| b.id != c.id).max_by_key(|(b, _)| b.playtime_secs)
    }
}

fn score_started(c: &Candidate, ask: &Ask) -> (f32, Reason) {
    let playing = c.status.as_deref() == Some("playing");
    let days = c.last_played.map(|t| (ask.now - t).max(0) / crate::playlog::DAY);
    let mut s = match days {
        Some(0..=14) => 30.0,
        Some(15..=60) => 20.0,
        Some(61..=365) => 12.0,
        _ => 5.0,
    };
    s += playing as u8 as f32 * 40.0 + c.favorite as u8 as f32 * 10.0 + genre_fit(c, ask.minutes);
    s += match c.rating {
        Some(1 | 2) => -30.0,
        Some(4 | 5) => 6.0,
        _ => 0.0,
    };
    if !playing && c.full_time && c.playtime_secs < 1800 && days.is_some_and(|d| d > 60) {
        s -= 8.0; // tried for a moment long ago
    }
    let (left, usual) = (left(c), usual(c));
    let budget = ask.minutes.map(|m| m as f32 / 60.0);
    let ends_tonight = matches!((left, budget), (Some(l), Some(b)) if l <= b * 1.1);
    if ends_tonight {
        s += 50.0;
    } else if left.is_some_and(|l| l <= 5.0) {
        s += 25.0;
    } else if !playing && !c.online && c.full_time && c.story_hours.is_some_and(|h| c.playtime_secs as f32 / 3600.0 > h * 1.1) {
        // most likely finished, just not marked so; one that is still played has more to it than its story
        s -= if days.is_some_and(|d| d <= 14) { 10.0 } else { 40.0 };
    }
    let fits = matches!((usual, ask.minutes), (Some(u), Some(m)) if fits_time(u, m));
    if let (Some(u), Some(m)) = (usual, ask.minutes) {
        s += if fits {
            20.0
        } else if u as f32 > m as f32 * 1.5 {
            -20.0
        } else {
            0.0
        };
    }
    let reason = match (left, usual) {
        (Some(hours), _) if ends_tonight || hours <= 15.0 => Reason::Left { hours },
        (_, Some(minutes)) if fits => Reason::Usual { minutes },
        _ => match c.last_played {
            Some(at) => Reason::LastPlayed { at },
            None if c.playtime_secs >= 60 => Reason::Played { secs: c.playtime_secs, via_hex: !c.full_time },
            None if playing => Reason::Playing,
            None => Reason::Played { secs: c.playtime_secs.max(c.sessions.iter().sum()), via_hex: true },
        },
    };
    (s, reason)
}

fn score_new(c: &Candidate, ask: &Ask, taste: &Taste) -> (f32, Reason) {
    let planned = matches!(c.status.as_deref(), Some("planned" | "playing"));
    let mut s = planned as u8 as f32 * 40.0 + c.favorite as u8 as f32 * 20.0 + genre_fit(c, ask.minutes);
    let story = c.story_hours.filter(|_| !c.online);
    let fits = matches!((story, ask.minutes), (Some(h), Some(m)) if h * 60.0 <= m as f32 * 1.1);
    if fits {
        s += 50.0;
    } else if let Some(h) = story {
        s += if h <= 5.0 {
            15.0
        } else if h <= 12.0 {
            8.0
        } else {
            0.0
        };
    }
    let like = taste.like(c);
    s += like.is_some() as u8 as f32 * 18.0;
    let fresh = c.added_at.is_some_and(|t| (0..NEW_DAYS * crate::playlog::DAY).contains(&(ask.now - t)));
    s += fresh as u8 as f32 * 15.0;
    // it needs other people: rarely what someone who asks what to start has in mind
    s -= c.online as u8 as f32 * 15.0;
    let reason = match (story, like) {
        (Some(hours), _) if fits => Reason::Story { hours },
        _ if c.status.as_deref() == Some("planned") => Reason::Planned,
        _ if fresh => Reason::Added,
        (Some(hours), _) => Reason::Story { hours },
        (None, Some((g, genre))) => Reason::LikeGame { genre, title: g.title.clone() },
        _ => Reason::NeverStarted { sure: c.full_time },
    };
    (s, reason)
}

struct Scored<'a> {
    score: f32,
    c: &'a Candidate,
    pick: Pick,
}

/// Best first; the first `n` are also unlike each other: two parts of one series or three of one genre are no choice.
fn rank(mut v: Vec<Scored>, n: usize) -> Vec<Scored> {
    let order = |a: &Scored, b: &Scored| b.score.total_cmp(&a.score).then_with(|| a.pick.id.cmp(&b.pick.id));
    v.sort_by(order);
    let mut out: Vec<Scored> = Vec::with_capacity(n.min(v.len()));
    // the penalty is 32 at most, so nothing further down can win once the gap is larger
    while out.len() < n && !v.is_empty() {
        let mut best = (f32::MIN, 0);
        for (i, x) in v.iter().enumerate() {
            if x.score < best.0 {
                break;
            }
            let s = x.score - out.iter().rev().take(2).map(|o| likeness(o.c, x.c)).fold(0.0, f32::max);
            if s > best.0 {
                best = (s, i);
            }
        }
        out.push(v.remove(best.1));
    }
    out.extend(v);
    out
}

fn likeness(a: &Candidate, b: &Candidate) -> f32 {
    let first = |c: &Candidate| c.title.split(|x: char| !x.is_alphanumeric()).find(|w| w.chars().count() > 3).map(str::to_lowercase);
    let series = first(a).is_some_and(|w| first(b) == Some(w));
    let genre = a.genres.iter().any(|g| !BROAD.contains(&g.0) && b.genres.iter().any(|h| h.0 == g.0));
    series as u8 as f32 * 20.0 + genre as u8 as f32 * 12.0
}

/// The best `n` games. `all` is the whole library (it also tells the taste); `allowed` leaves out what must not be
/// suggested: hidden, running, turned down, in the list of the user already. Finished and dropped games, demos and tools never appear.
/// Installed games come first; when there is time for a download, one place in three may go to a game that is worth it.
pub fn suggest(all: &[Candidate], allowed: impl Fn(&Candidate) -> bool, ask: &Ask, n: usize) -> Vec<Pick> {
    // an evening with others: how much of the story is left does not matter then, and that it needs other people is the point
    let friends: Vec<Candidate>;
    let all = if ask.mode == Mode::Together {
        friends = all.iter().cloned().map(|c| Candidate { story_hours: None, online: false, ..c }).collect();
        &friends
    } else {
        all
    };
    let taste = Taste::new(all);
    // [installed, not installed] of started and of new games
    let (mut old, mut new): ([Vec<Scored>; 2], [Vec<Scored>; 2]) = Default::default();
    for c in all.iter().filter(|c| !matches!(c.status.as_deref(), Some("done" | "dropped")) && allowed(c) && !is_no_game(&c.title)) {
        let was = started(c);
        if (was && ask.mode == Mode::New) || (!was && ask.mode == Mode::Continue) || (c.with.is_none() && ask.mode == Mode::Together) {
            continue;
        }
        let (s, reason) = if was { score_started(c, ask) } else { score_new(c, ask, &taste) };
        let reason = match (ask.mode, c.with, reason) {
            (Mode::Together, _, usual @ Reason::Usual { .. }) => usual,
            (Mode::Together, Some(with), _) => Reason::Together { with },
            (_, _, reason) => reason,
        };
        let pick = Pick { id: c.id.clone(), installed: c.installed, reason };
        let score = s + if c.lent { -1.0 } else { shuffle(&c.id, ask.now) } + taste.learned(c);
        let kind = if was { &mut old } else { &mut new };
        kind[!c.installed as usize].push(Scored { score, c, pick });
    }
    let [here, away] = [0, 1].map(|i| {
        // "does not matter" shows both kinds in turn
        let (mut a, mut b) = (rank(std::mem::take(&mut old[i]), n).into_iter(), rank(std::mem::take(&mut new[i]), n).into_iter());
        let mut out = Vec::new();
        loop {
            let (x, y) = (a.next(), b.next());
            if x.is_none() && y.is_none() {
                break out;
            }
            out.extend(x.into_iter().chain(y));
        }
    });
    let time = ask.minutes.is_none_or(|m| m >= DOWNLOAD_MINUTES);
    let (worth, rest): (Vec<Scored>, Vec<Scored>) = away.into_iter().partition(|x| time && x.score >= WORTH_INSTALLING);
    let (mut here, mut worth) = (here.into_iter(), worth.into_iter());
    let mut out = Vec::new();
    while out.len() < n {
        let next = if out.len() % 3 == 2 { worth.next().or_else(|| here.next()) } else { here.next().or_else(|| worth.next()) };
        let Some(x) = next else { break };
        out.push(x.pick);
    }
    out.extend(rest.into_iter().map(|x| x.pick));
    out.truncate(n);
    out
}

// ---- what is remembered

const DAY: i64 = crate::playlog::DAY;
/// Days a game stays away after it was turned down once, twice, and more often.
const REST_DAYS: [i64; 3] = [3, 10, 30];
/// A refusal counts for half a year, a game shown in vain for two weeks.
const SKIP_DAYS: i64 = 180;
const SEEN_DAYS: i64 = 14;
const MAX_KEPT: usize = 300;

/// How often, and when last.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Times {
    pub n: u32,
    pub at: i64,
}

/// What the user turned down and what was shown. Only on this PC; `clear` forgets it.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Memory {
    /// Game id (every copy) -> when. The older form, without a count; still written, so going back to an older Hex keeps it.
    pub refused: BTreeMap<String, i64>,
    pub skips: BTreeMap<String, Times>,
    pub seen: BTreeMap<String, Times>,
}

impl Memory {
    /// Drops what is over. An entry from the future (the clock was wrong) would never expire.
    pub fn tidy(&mut self, now: i64) {
        let live = |at: i64, days: i64| (now - days * DAY..=now + 3600).contains(&at);
        self.skips.retain(|_, t| t.n > 0 && live(t.at, SKIP_DAYS));
        self.seen.retain(|_, t| t.n > 0 && live(t.at, SEEN_DAYS));
        self.refused.retain(|_, at| live(*at, SKIP_DAYS));
        while self.refused.len() > MAX_KEPT {
            let Some(oldest) = self.refused.iter().min_by_key(|x| *x.1).map(|x| x.0.clone()) else { break };
            self.refused.remove(&oldest);
        }
        for m in [&mut self.skips, &mut self.seen] {
            while m.len() > MAX_KEPT {
                let Some(oldest) = m.iter().min_by_key(|x| x.1.at).map(|x| x.0.clone()) else { break };
                m.remove(&oldest);
            }
        }
    }
    pub fn refuse(&mut self, ids: &[String], now: i64) {
        for id in ids {
            self.refused.insert(id.clone(), now);
            let t = self.skips.entry(id.clone()).or_default();
            *t = Times { n: t.n.saturating_add(1), at: now };
        }
        self.tidy(now);
    }
    /// These games are on the screen. Counts once a day; true when something changed.
    pub fn show(&mut self, ids: &[String], now: i64) -> bool {
        let mut new = false;
        for id in ids {
            let t = self.seen.entry(id.clone()).or_default();
            if t.n == 0 || t.at.div_euclid(DAY) != now.div_euclid(DAY) {
                *t = Times { n: t.n.saturating_add(1), at: now };
                new = true;
            }
        }
        new
    }
    /// Is one of these copies still resting? Playing it ends the rest.
    pub fn rests(&self, ids: &[String], played: Option<i64>, now: i64) -> bool {
        ids.iter().any(|id| {
            let Some(at) = self.refused.get(id).filter(|at| played.is_none_or(|p| p < **at)) else { return false };
            let n = self.skips.get(id).map_or(1, |t| t.n).max(1) as usize;
            now - at <= REST_DAYS[(n - 1).min(2)] * DAY
        })
    }
    /// (times turned down, days shown) since the game was last played.
    pub fn counts(&self, ids: &[String], played: Option<i64>) -> (u32, u32) {
        let of =
            |m: &BTreeMap<String, Times>| ids.iter().filter_map(|id| m.get(id)).filter(|t| played.is_none_or(|p| p < t.at)).map(|t| t.n).max().unwrap_or(0);
        (of(&self.skips), of(&self.seen))
    }
    pub fn is_empty(&self) -> bool {
        self.refused.is_empty() && self.skips.is_empty()
    }
    pub fn clear(&mut self) {
        *self = Memory::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_797_076_800;

    fn c(id: &str) -> Candidate {
        Candidate { id: id.into(), title: id.to_uppercase(), installed: true, full_time: true, ..Default::default() }
    }
    fn run(all: &[Candidate], minutes: Option<u32>, mode: Mode) -> Vec<Pick> {
        suggest(all, |_| true, &Ask { minutes, mode, now: NOW }, 6)
    }

    #[test]
    fn finished_dropped_and_refused_games_never_appear_and_installed_come_first() {
        assert!(run(&[], Some(60), Mode::Any).is_empty());
        let st = |id: &str, s: &str| Candidate { status: Some(s.into()), ..c(id) };
        let away = Candidate { installed: false, status: Some("planned".into()), ..c("away") };
        let all = [st("done", "done"), st("dropped", "dropped"), away, c("no"), c("here")];
        let p = suggest(&all, |c| c.id != "no", &Ask { now: NOW, ..Default::default() }, 6);
        assert_eq!(p.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), ["here", "away"]);
        assert_eq!(p[0].reason, Reason::NeverStarted { sure: true });
    }

    #[test]
    fn time_left_is_said_only_when_the_launcher_knows_the_whole_time() {
        let g = Candidate { playtime_secs: 8 * 3600, last_played: Some(NOW - 86_400), story_hours: Some(10.0), ..c("a") };
        assert_eq!(run(std::slice::from_ref(&g), Some(120), Mode::Continue)[0].reason, Reason::Left { hours: 2.0 });
        let epic = Candidate { full_time: false, ..g.clone() };
        assert_eq!(run(&[epic], Some(120), Mode::Continue)[0].reason, Reason::LastPlayed { at: NOW - 86_400 });
        let over = Candidate { playtime_secs: 30 * 3600, ..g };
        assert_eq!(run(&[over], None, Mode::Continue)[0].reason, Reason::LastPlayed { at: NOW - 86_400 });
    }

    #[test]
    fn a_short_evening_prefers_short_sessions() {
        let long = Candidate { sessions: vec![9000; 4], last_played: Some(NOW), playtime_secs: 36_000, ..c("long") };
        let short = Candidate { sessions: vec![1500; 4], last_played: Some(NOW), playtime_secs: 6000, ..c("short") };
        let p = run(&[long, short], Some(30), Mode::Continue);
        assert_eq!((p[0].id.as_str(), &p[0].reason), ("short", &Reason::Usual { minutes: 25 }));
    }

    #[test]
    fn new_and_started_games_are_told_apart_and_mixed() {
        let old = Candidate { playtime_secs: 20 * 3600, genres: vec![(3, "RPG".into()), (1, "Action".into())], ..c("old") };
        let rpg = Candidate { genres: vec![(3, "RPG".into())], ..c("rpg") };
        let act = Candidate { genres: vec![(1, "Action".into())], full_time: false, ..c("act") };
        let all = [old, rpg, act];
        assert_eq!(run(&all, None, Mode::Continue).len(), 1);
        let new = run(&all, None, Mode::New);
        assert_eq!(new[0].reason, Reason::LikeGame { genre: "RPG".into(), title: "OLD".into() });
        assert_eq!(new[1].reason, Reason::NeverStarted { sure: false }, "action is too broad to compare");
        assert_eq!(run(&all, None, Mode::Any)[0].id, "old");
        let v = serde_json::to_value(&run(&all, None, Mode::Any)[0]).unwrap();
        assert_eq!(v["reason"], serde_json::json!({ "kind": "played", "secs": 72_000, "viaHex": false }));
    }

    #[test]
    fn demos_and_tools_are_no_games_but_a_game_may_carry_such_a_word() {
        for t in [
            "Some Game Demo",
            "Foo (Demo)",
            "Bar Playtest",
            "Baz Soundtrack",
            "Quux OST",
            "Foo Dedicated Server",
            "3DMark Benchmark",
            "Skyrim Creation Kit",
            "Half-Life SDK",
        ] {
            assert!(is_no_game(t), "{t}");
        }
        for t in ["Demolition", "Lost", "Democracy 4", "Demon's Souls", "Ghost", "Demo", "Host Master", "Server Tycoon", "Wallpaper Hero"] {
            assert!(!is_no_game(t), "{t}");
        }
    }

    #[test]
    fn a_game_played_only_with_others_has_no_story_to_tell_of() {
        let shooter = Candidate { online: true, story_hours: Some(8.0), ..c("shooter") };
        let quiet = c("quiet");
        let p = run(&[shooter.clone(), quiet], None, Mode::New);
        assert_eq!((p[0].id.as_str(), &p[1].reason), ("quiet", &Reason::NeverStarted { sure: true }));
        let played = Candidate { playtime_secs: 7 * 3600, last_played: Some(NOW - DAY), ..shooter };
        assert_eq!(run(&[played], None, Mode::Any)[0].reason, Reason::LastPlayed { at: NOW - DAY });
    }

    #[test]
    fn one_hour_takes_games_whose_sessions_fit_into_it() {
        let of = |id: &str, minutes: u64| Candidate { sessions: vec![minutes * 60; 5], last_played: Some(NOW), playtime_secs: minutes * 300, ..c(id) };
        let all = [of("raid", 150), of("round", 20), of("chapter", 55), of("two", 115)];
        let first = |m| run(&all, Some(m), Mode::Any).into_iter().map(|p| (p.id, p.reason)).collect::<Vec<_>>();
        let hour = first(60);
        assert!(hour[..2].iter().all(|p| ["round", "chapter"].contains(&p.0.as_str()) && matches!(p.1, Reason::Usual { .. })), "{hour:?}");
        assert!(hour[2..].iter().all(|p| matches!(p.1, Reason::LastPlayed { .. })));
        // a whole evening: short rounds are not left out, but they are no reason
        let evening = first(240);
        assert!(evening[..2].iter().all(|p| ["raid", "two"].contains(&p.0.as_str())), "{evening:?}");
        assert!(evening[2..].iter().all(|p| p.1 == Reason::LastPlayed { at: NOW }));
    }

    #[test]
    fn an_evening_with_friends_has_only_games_for_several() {
        let with = |id: &str, w| Candidate { with: Some(w), ..c(id) };
        let shooter = Candidate { online: true, ..with("shooter", With::Online) };
        let coop = Candidate { story_hours: Some(2.0), playtime_secs: 3600, last_played: Some(NOW - DAY), ..with("coop", With::Coop) };
        let habit = Candidate { sessions: vec![3000; 4], last_played: Some(NOW), playtime_secs: 12_000, ..with("habit", With::Local) };
        let done = Candidate { status: Some("done".into()), ..with("done", With::Coop) };
        let mut p = run(&[c("alone"), shooter, coop, habit, done], Some(60), Mode::Together);
        p.sort_by(|a, b| a.id.cmp(&b.id));
        let got: Vec<_> = p.iter().map(|p| (p.id.as_str(), p.reason.clone())).collect();
        let want =
            [("coop", Reason::Together { with: With::Coop }), ("habit", Reason::Usual { minutes: 50 }), ("shooter", Reason::Together { with: With::Online })];
        assert_eq!(got, want);
    }

    #[test]
    fn a_new_game_is_said_to_be_new_and_a_finished_story_stays_behind() {
        let new = Candidate { added_at: Some(NOW - 3 * DAY), ..c("new") };
        let p = run(&[c("a"), new, c("b")], None, Mode::New);
        assert_eq!((p[0].id.as_str(), &p[0].reason), ("new", &Reason::Added));
        assert_eq!(serde_json::to_value(&p[0].reason).unwrap(), serde_json::json!({ "kind": "added" }));
        let over = Candidate { playtime_secs: 13 * 3600, story_hours: Some(10.0), last_played: Some(NOW - 40 * DAY), ..c("over") };
        let old = Candidate { playtime_secs: 5 * 3600, last_played: Some(NOW - 800 * DAY), ..c("old") };
        assert_eq!(run(&[over, old], None, Mode::Continue)[0].id, "old");
    }

    #[test]
    fn of_two_games_that_fit_alike_the_bought_one_comes_before_the_lent_one() {
        for day in 0..20 {
            let away = |id: &str, lent| Candidate { installed: false, lent, ..c(id) };
            let all = [away("a", true), away("b", false), away("d", true), away("e", false)];
            let p = suggest(&all, |_| true, &Ask { minutes: None, mode: Mode::New, now: NOW + day * DAY }, 8);
            let mut first = [p[0].id.as_str(), p[1].id.as_str()];
            first.sort_unstable();
            assert_eq!((first, p.len()), (["b", "e"], 4));
        }
    }

    #[test]
    fn one_place_in_three_goes_to_a_game_worth_installing_when_there_is_time() {
        let away = |id: &str, s: Option<&str>| Candidate { installed: false, status: s.map(str::to_string), ..c(id) };
        let all = [c("a"), c("b"), c("d"), c("e"), away("plan", Some("planned")), away("dull", None)];
        let ids = |m| run(&all, m, Mode::New).iter().map(|p| p.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(None)[2], "plan");
        assert_eq!(ids(Some(240))[2], "plan");
        assert_eq!(ids(Some(30))[4..], ["plan".to_string(), "dull".into()], "no time for a download: after everything installed");
        assert_eq!(ids(None)[5], "dull");
    }

    #[test]
    fn what_was_turned_down_rests_longer_each_time_and_playing_it_forgives() {
        let ids = ["steam:1".to_string(), "epic:1".into()];
        let mut m = Memory::default();
        m.refuse(&ids, NOW);
        assert!(m.rests(&ids[1..], None, NOW + 3 * DAY) && !m.rests(&ids, None, NOW + 3 * DAY + 1));
        m.refuse(&ids, NOW + 4 * DAY);
        assert!(m.rests(&ids, None, NOW + 14 * DAY) && !m.rests(&ids, None, NOW + 15 * DAY));
        for _ in 0..5 {
            m.refuse(&ids, NOW + 20 * DAY);
        }
        assert!(m.rests(&ids, None, NOW + 50 * DAY) && !m.rests(&ids, None, NOW + 51 * DAY));
        assert_eq!((m.counts(&ids, None).0, m.counts(&ids, Some(NOW + 21 * DAY)).0), (7, 0));
        assert!(!m.rests(&ids, Some(NOW + 21 * DAY), NOW + 22 * DAY));
        // shown: once a day, forgotten after two weeks without
        assert!(m.show(&ids, NOW + 20 * DAY) && !m.show(&ids, NOW + 20 * DAY + 60) && m.show(&ids, NOW + 21 * DAY));
        assert_eq!(m.counts(&ids, None).1, 2);
        m.tidy(NOW + 40 * DAY);
        assert_eq!(m.counts(&ids, None), (7, 0));
        m.tidy(NOW + 400 * DAY);
        assert_eq!(m, Memory::default());
        // a file of 0.4.9 has only the dates; a clock that was wrong does not keep a game away for good
        let mut old: Memory = serde_json::from_value(serde_json::json!({ "refused": { "a:1": NOW, "a:2": NOW + 900 * DAY } })).unwrap();
        old.tidy(NOW);
        assert!(old.rests(&["a:1".into()], None, NOW + DAY) && !old.refused.contains_key("a:2"));
        old.clear();
        assert!(old.is_empty());
    }

    #[test]
    fn a_genre_turned_down_in_several_games_comes_less_often() {
        let of = |id: &str, genre: u32, skips| Candidate { genres: vec![(genre, "G".into())], skips, ..c(id) };
        let mut all: Vec<Candidate> = (0..4).map(|i| of(&format!("no{i}"), 9, 1)).collect();
        all.extend((0..20).map(|i| of(&format!("race{i}"), 9, 0)).chain((0..20).map(|i| of(&format!("other{i}"), 3, 0))));
        let first =
            |all: &[Candidate]| suggest(all, |c| c.skips == 0, &Ask { now: NOW, ..Default::default() }, 8).iter().filter(|p| p.id.starts_with("race")).count();
        let before = first(&all[4..]);
        let after = first(&all);
        assert!(after < before, "{before} -> {after}");
    }

    /// A made-up library: few games with much data, many with none, like a real one.
    fn library(n: usize, installed: usize) -> Vec<Candidate> {
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        let mut r = move |m: u64| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x % m
        };
        let genre = [(3, "RPG"), (2, "Strategy"), (28, "Simulation"), (25, "Adventure"), (9, "Racing"), (18, "Sports"), (1, "Action"), (23, "Indie")];
        (0..n)
            .map(|i| {
                let known = r(10) < 6;
                let (plays, online, bad) = (r(100) < 35, r(100) < 12, r(100) < 6);
                let hours = [0, 0, 1, 3, 9, 25, 60, 300][r(8) as usize];
                Candidate {
                    id: format!("steam:{i}"),
                    title: if bad {
                        format!("Thing{i} {}", ["Demo", "Soundtrack", "Dedicated Server"][r(3) as usize])
                    } else {
                        format!("Series{} Part {i}", r(n as u64 / 3 + 1))
                    },
                    installed: i % (n / installed) == 0,
                    favorite: r(100) < 4,
                    status: [None, Some("done"), Some("dropped"), Some("planned"), Some("playing")][if r(100) < 15 { 1 + r(4) as usize } else { 0 }]
                        .map(str::to_string),
                    playtime_secs: if plays { hours * 3600 + 600 } else { 0 },
                    full_time: r(10) < 7,
                    last_played: plays.then(|| NOW - r(1500) as i64 * DAY),
                    story_hours: (known && !online).then(|| 1.0 + r(60) as f32),
                    genres: if known { (0..1 + r(3)).map(|_| genre[r(8) as usize]).map(|g| (g.0, g.1.into())).collect() } else { vec![] },
                    online,
                    ..Default::default()
                }
            })
            .collect()
    }

    /// Two weeks with a library of 30, 300 and 3000 games: three picks a day, "another one" four times. `cargo test -- --nocapture` prints them.
    #[test]
    fn two_weeks_with_a_small_a_usual_and_a_huge_library() {
        for (n, installed) in [(30, 12), (300, 25), (3000, 40)] {
            let base = library(n, installed);
            let mut m = Memory::default();
            let mut last: HashMap<String, i64> = HashMap::new();
            let (mut unlike, mut took) = (std::collections::HashSet::new(), std::time::Duration::ZERO);
            for day in 0..14 {
                let now = NOW + day * DAY;
                let mut turned = std::collections::HashSet::new();
                for press in 0..=4 {
                    let key = |c: &Candidate| [c.id.clone()];
                    let games: Vec<Candidate> = base
                        .iter()
                        .map(|c| {
                            let (skips, seen) = m.counts(&key(c), c.last_played);
                            Candidate { skips, seen, ..c.clone() }
                        })
                        .collect();
                    let t = std::time::Instant::now();
                    let p = suggest(&games, |c| !m.rests(&key(c), c.last_played, now), &Ask { minutes: None, mode: Mode::Any, now }, 8);
                    took = took.max(t.elapsed());
                    let of = |p: &Pick| base.iter().find(|c| c.id == p.id).unwrap();
                    for x in &p {
                        let g = of(x);
                        assert!(!is_no_game(&g.title) && !matches!(g.status.as_deref(), Some("done" | "dropped")), "{}", g.title);
                        assert!(!turned.contains(&x.id), "{n}: a game turned down today came again");
                        assert!(!(g.online && matches!(x.reason, Reason::Left { .. } | Reason::Story { .. })));
                    }
                    assert!(p.len() >= 3 || n == 30, "{n} games, day {day}: only {}", p.len());
                    if p.len() < 3 {
                        break;
                    }
                    assert!(p[0].installed || p.iter().all(|x| !x.installed), "something to play at once comes first");
                    if day == 0 && press == 0 {
                        println!("{n} games:");
                        p.iter().take(3).for_each(|x| println!("  {} {:?} installed={} {:?}", of(x).title, of(x).status, x.installed, x.reason));
                    }
                    m.show(&p[..3].iter().map(|x| x.id.clone()).collect::<Vec<_>>(), now);
                    unlike.extend(p[..3].iter().map(|x| x.id.clone()));
                    if press < 4 {
                        let id = p[press % 3].id.clone();
                        if let Some(d) = last.insert(id.clone(), day) {
                            assert!(day - d > 3, "{n}: turned down on day {d}, back on day {day}");
                        }
                        m.refuse(std::slice::from_ref(&id), now);
                        turned.insert(id);
                    }
                }
            }
            println!("  {} different games in two weeks, slowest answer {took:?}", unlike.len());
            assert!(unlike.len() >= [10, 40, 60][[30, 300, 3000].iter().position(|x| *x == n).unwrap()], "{n}: only {} different", unlike.len());
        }
    }
}
