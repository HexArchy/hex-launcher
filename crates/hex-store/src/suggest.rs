//! "What to play": picks a few games the user owns and gives one plain reason for each. Pure: the caller gathers what is
//! already on this computer (play time, sessions, status, cached time to beat and genres); nothing here asks the network.
//!
//! A reason is only given when the data supports it. "About 2 h left" needs a launcher that reports the whole play time;
//! a launcher that does not can only be said to have no launches seen by Hex.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    #[default]
    Any,
    /// Something already started.
    Continue,
    /// Something never started.
    New,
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

pub fn started(c: &Candidate) -> bool {
    c.playtime_secs > 0 || c.last_played.is_some() || !c.sessions.is_empty()
}

/// Story time left in hours; `None` when it cannot be told or the story is behind.
fn left(c: &Candidate) -> Option<f32> {
    let h = c.story_hours.filter(|_| c.full_time)? - c.playtime_secs as f32 / 3600.0;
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
}

impl<'a> Taste<'a> {
    fn new(all: &'a [Candidate]) -> Taste<'a> {
        let mut best: HashMap<u32, &Candidate> = HashMap::new();
        for c in all.iter().filter(|c| c.playtime_secs >= LIKED_SECS && c.status.as_deref() != Some("dropped")) {
            for g in c.genres.iter().filter(|g| !BROAD.contains(&g.0)) {
                let e = best.entry(g.0).or_insert(c);
                if c.playtime_secs > e.playtime_secs {
                    *e = c;
                }
            }
        }
        Taste { best }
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
    let (left, usual) = (left(c), usual(c));
    let budget = ask.minutes.map(|m| m as f32 / 60.0);
    let ends_tonight = matches!((left, budget), (Some(l), Some(b)) if l <= b * 1.1);
    if ends_tonight {
        s += 50.0;
    } else if left.is_some_and(|l| l <= 5.0) {
        s += 25.0;
    } else if !playing && c.full_time && c.story_hours.is_some_and(|h| c.playtime_secs as f32 / 3600.0 > h * 1.3) {
        s -= 15.0; // most likely finished, just not marked so
    }
    let fits = matches!((usual, ask.minutes), (Some(u), Some(m)) if u as f32 <= m as f32 * 1.15);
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
    let fits = matches!((c.story_hours, ask.minutes), (Some(h), Some(m)) if h * 60.0 <= m as f32 * 1.1);
    if fits {
        s += 50.0;
    } else if let Some(h) = c.story_hours {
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
    let reason = match (c.story_hours, like) {
        (Some(hours), _) if fits => Reason::Story { hours },
        _ if c.status.as_deref() == Some("planned") => Reason::Planned,
        (Some(hours), _) => Reason::Story { hours },
        (None, Some((g, genre))) => Reason::LikeGame { genre, title: g.title.clone() },
        _ => Reason::NeverStarted { sure: c.full_time },
    };
    (s, reason)
}

/// The best `n` games. `all` is the whole library (it also tells the taste); `allowed` leaves out what must not be
/// suggested: hidden, running, turned down. Finished and dropped games never appear. Installed games always come first.
pub fn suggest(all: &[Candidate], allowed: impl Fn(&Candidate) -> bool, ask: &Ask, n: usize) -> Vec<Pick> {
    let taste = Taste::new(all);
    let (mut old, mut new): (Vec<(f32, Pick)>, Vec<(f32, Pick)>) = (Vec::new(), Vec::new());
    for c in all.iter().filter(|c| !matches!(c.status.as_deref(), Some("done" | "dropped")) && allowed(c)) {
        let was = started(c);
        if (was && ask.mode == Mode::New) || (!was && ask.mode == Mode::Continue) {
            continue;
        }
        let (s, reason) = if was { score_started(c, ask) } else { score_new(c, ask, &taste) };
        let pick = Pick { id: c.id.clone(), installed: c.installed, reason };
        if was { &mut old } else { &mut new }.push((s + shuffle(&c.id, ask.now), pick));
    }
    let rank = |v: &mut Vec<(f32, Pick)>| v.sort_by(|a, b| b.1.installed.cmp(&a.1.installed).then(b.0.total_cmp(&a.0)).then_with(|| a.1.id.cmp(&b.1.id)));
    rank(&mut old);
    rank(&mut new);
    // "does not matter" shows both kinds in turn
    let (mut old, mut new) = (old.into_iter(), new.into_iter());
    let mut out: Vec<Pick> = Vec::new();
    loop {
        let (a, b) = (old.next(), new.next());
        if a.is_none() && b.is_none() {
            break;
        }
        out.extend(a.into_iter().chain(b).map(|x| x.1));
    }
    out.sort_by_key(|p| !p.installed);
    out.truncate(n);
    out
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
}
