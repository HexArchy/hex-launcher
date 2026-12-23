//! The play log: how recorded sessions are kept in bounds, survive a crash, and are cut into local days.
//!
//! Sessions live with their game in `library.json` (`UserState::sessions`). The only extra file is `open-sessions.json`, a
//! small journal of the games running right now. It exists only while something runs; what a crash or a power cut leaves
//! behind is put into the library at the next start.

use crate::{persist, Store, StoreError};
use hex_core::Session;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Mutex;

pub const DAY: i64 = 86_400;
/// Sessions kept per game. Above it the older half is merged to one entry per day, then the oldest go.
pub const MAX_SESSIONS: usize = 2000;
/// Shorter leftovers of a crash are dropped, like short sessions are (`LaunchOptions::min_session_secs`).
const MIN_RECOVERED: u64 = 5;
/// A leftover longer than this is a damaged file, not a session.
const MAX_RECOVERED: u64 = 14 * DAY as u64;

/// Keeps a game's log within [`MAX_SESSIONS`]. Day totals survive the merge. The game's play time is a separate counter and never changes here.
pub fn compact(sessions: &mut Vec<Session>) {
    if sessions.len() <= MAX_SESSIONS {
        return;
    }
    sessions.sort_by_key(|s| s.start);
    let recent = sessions.split_off(sessions.len() - MAX_SESSIONS / 2);
    let mut old: Vec<Session> = Vec::new();
    for s in sessions.drain(..) {
        match old.last_mut() {
            Some(o) if o.start.div_euclid(DAY) == s.start.div_euclid(DAY) => o.secs = o.secs.saturating_add(s.secs),
            _ => old.push(s),
        }
    }
    let over = (old.len() + recent.len()).saturating_sub(MAX_SESSIONS);
    old.drain(..over);
    old.extend(recent);
    *sessions = old;
}

/// The part of a session that falls on one local day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DayPart {
    /// Days since 1970-01-01, local.
    pub day: i64,
    /// Unix time this part starts at.
    pub start: i64,
    pub secs: u64,
}

/// Cuts a session at local midnights. The parts always add up to the whole session.
pub fn split_days(s: Session, tz_min: i32) -> Vec<DayPart> {
    let tz = tz_min as i64 * 60;
    let mut out = Vec::new();
    let (mut start, mut left) = (s.start, s.secs);
    loop {
        let local = start.saturating_add(tz);
        let day = local.div_euclid(DAY);
        let room = (DAY - local.rem_euclid(DAY)) as u64;
        // a damaged entry of absurd length does not become thousands of days
        if left <= room || out.len() >= 30 {
            out.push(DayPart { day, start, secs: left });
            return out;
        }
        out.push(DayPart { day, start, secs: room });
        start += room as i64;
        left -= room;
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct OpenFile {
    #[serde(default)]
    open: BTreeMap<String, Session>,
}

/// The journal of running games (`open-sessions.json` in the profile's data folder).
pub struct OpenSessions {
    path: PathBuf,
    open: Mutex<BTreeMap<String, Session>>,
}

impl OpenSessions {
    pub fn new(root: &std::path::Path) -> OpenSessions {
        OpenSessions { path: root.join("open-sessions.json"), open: Mutex::default() }
    }

    /// Notes how far a running game has got; `None` when it has ended. Best effort: a failed write only costs crash recovery.
    pub fn set(&self, id: &str, session: Option<Session>) {
        let mut g = self.open.lock().unwrap_or_else(|e| e.into_inner());
        let changed = match session {
            Some(s) => g.insert(id.to_string(), s) != Some(s),
            None => g.remove(id).is_some(),
        };
        if !changed {
            return;
        }
        if g.is_empty() {
            self.clear();
        } else {
            let _ = persist::write_json_atomic(&self.path, &OpenFile { open: g.clone() });
        }
    }

    fn clear(&self) {
        let _ = std::fs::remove_file(&self.path);
        let _ = std::fs::remove_file(persist::backup_path(&self.path));
    }

    /// Records what a crash left open. Call once at start, before any game is tracked. Running it twice adds nothing: a session
    /// that is already in the log (the crash came between the two writes) is recognised by its start.
    pub fn recover(&self, store: &mut Store) -> Vec<(String, Session)> {
        let Ok((Some(file), _)) = persist::read_json_lenient::<OpenFile>(&self.path) else { return Vec::new() };
        let mut done = Vec::new();
        for (id, s) in file.open {
            if s.start <= 0 || !(MIN_RECOVERED..=MAX_RECOVERED).contains(&s.secs) || store.has_session_at(&id, s.start) {
                continue;
            }
            match store.record_session(&id, s) {
                Ok(()) => done.push((id, s)),
                Err(StoreError::UnknownGame(_)) => {}
                // the library could not be written: keep the journal, the next start tries again
                Err(_) => return done,
            }
        }
        self.clear();
        done
    }
}

/// One session, or the part of it that was played on this day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryItem {
    pub id: String,
    pub title: String,
    pub start: i64,
    pub secs: u64,
    /// The session began the day before: this is the part after midnight.
    pub continued: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryDay {
    /// Local date, `YYYY-MM-DD`.
    pub date: String,
    /// The same total the day has in the statistics.
    pub secs: u64,
    /// Newest first.
    pub items: Vec<HistoryItem>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayHistory {
    /// Days with games, newest first.
    pub days: Vec<HistoryDay>,
    /// There are older days than the ones returned.
    pub more: bool,
}

/// The latest `max_days` days on which something was played. `date` turns a day number into `YYYY-MM-DD`.
pub fn history(rows: &[(String, String, Session)], tz_min: i32, max_days: usize, date: impl Fn(i64) -> String) -> PlayHistory {
    let mut by: BTreeMap<i64, Vec<HistoryItem>> = BTreeMap::new();
    for (id, title, s) in rows {
        for (i, p) in split_days(*s, tz_min).into_iter().enumerate() {
            by.entry(p.day).or_default().push(HistoryItem { id: id.clone(), title: title.clone(), start: p.start, secs: p.secs, continued: i > 0 });
        }
    }
    let more = by.len() > max_days;
    let days = by
        .into_iter()
        .rev()
        .take(max_days)
        .map(|(day, mut items)| {
            items.sort_by(|a, b| b.start.cmp(&a.start).then_with(|| a.title.cmp(&b.title)));
            HistoryDay { date: date(day), secs: items.iter().map(|i| i.secs).sum(), items }
        })
        .collect();
    PlayHistory { days, more }
}

/// The play log of one game (all its copies).
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameSessions {
    pub count: u32,
    pub secs: u64,
    /// The latest ones, newest first.
    pub sessions: Vec<Session>,
}

pub fn game_sessions(rows: &[(String, String, Session)], ids: &BTreeSet<String>, max: usize) -> GameSessions {
    let mut v: Vec<Session> = rows.iter().filter(|r| ids.contains(&r.0)).map(|r| r.2).collect();
    v.sort_by_key(|s| std::cmp::Reverse(s.start));
    let (count, secs) = (v.len() as u32, v.iter().map(|s| s.secs).sum());
    v.truncate(max);
    GameSessions { count, secs, sessions: v }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Paths;
    use hex_core::{ScannedGame, Source};

    fn s(start: i64, secs: u64) -> Session {
        Session { start, secs }
    }

    fn store(name: &str) -> (PathBuf, Store) {
        let d = std::env::temp_dir().join(format!("hex-test-playlog-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        (d.clone(), open(&d))
    }

    fn open(d: &std::path::Path) -> Store {
        let mut st = Store::open(Paths::new(d)).unwrap();
        st.apply_scan(vec![hex_sources::ScanReport {
            source: Source::Steam,
            info: Default::default(),
            result: Ok(vec![ScannedGame::new(Source::Steam, "1", "T", true)]),
        }])
        .unwrap();
        st
    }

    #[test]
    fn a_long_log_keeps_recent_sessions_and_old_day_totals() {
        // three sessions a day
        let mut v: Vec<Session> = (0..MAX_SESSIONS as i64 + 1).map(|i| s(i / 3 * DAY + i % 3 * 3600, 60)).collect();
        let (total, newest) = (v.iter().map(|x| x.secs).sum::<u64>(), *v.last().unwrap());
        compact(&mut v);
        assert!(v.len() < MAX_SESSIONS);
        assert_eq!(v.iter().map(|x| x.secs).sum::<u64>(), total);
        assert_eq!((v[0], *v.last().unwrap()), (s(0, 180), newest));
        // one a day cannot be merged: the oldest go
        let mut v: Vec<Session> = (0..MAX_SESSIONS as i64 + 50).map(|i| s(i * DAY, 60)).collect();
        compact(&mut v);
        assert_eq!((v.len(), v[0].start), (MAX_SESSIONS, 50 * DAY));
        // a normal log is untouched
        let mut v = vec![s(9, 1), s(5, 1)];
        compact(&mut v);
        assert_eq!(v, vec![s(9, 1), s(5, 1)]);
    }

    #[test]
    fn sessions_are_cut_at_local_midnight() {
        let late = s(DAY - 1800, 5400);
        let p = split_days(late, 0);
        assert_eq!(p, vec![DayPart { day: 0, start: DAY - 1800, secs: 1800 }, DayPart { day: 1, start: DAY, secs: 3600 }]);
        assert_eq!(split_days(late, 180).len(), 1, "at UTC+3 it is one day");
        assert_eq!(split_days(s(DAY - 60, 60), 0).len(), 1, "ending at midnight is not the next day");
        let p = split_days(s(0, u64::MAX / 2), 0);
        assert!(p.len() < 40 && p.iter().map(|x| x.secs).sum::<u64>() == u64::MAX / 2);
    }

    #[test]
    fn a_crash_leaves_the_session_in_the_journal_and_the_next_start_records_it_once() {
        let (d, st) = store("crash");
        let j = OpenSessions::new(&d);
        j.set("steam:1", Some(s(1000, 0)));
        j.set("steam:1", Some(s(1000, 600)));
        j.set("steam:404", Some(s(1000, 600)));
        drop((j, st)); // crash
        let mut st = open(&d);
        assert_eq!(OpenSessions::new(&d).recover(&mut st), vec![("steam:1".to_string(), s(1000, 600))]);
        assert!(!d.join("open-sessions.json").exists() && !d.join("open-sessions.json.bak").exists());
        assert!(OpenSessions::new(&d).recover(&mut st).is_empty());
        // the crash came after the session was recorded, before the journal was cleared
        OpenSessions::new(&d).set("steam:1", Some(s(1000, 540)));
        assert!(OpenSessions::new(&d).recover(&mut st).is_empty());
        let g = open(&d).game("steam:1").unwrap();
        assert_eq!((g.playtime_secs, g.last_played), (600, Some(1000)));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_journal_goes_when_the_last_game_ends_and_damage_is_harmless() {
        let (d, mut st) = store("journal");
        let j = OpenSessions::new(&d);
        j.set("steam:1", Some(s(10, 60)));
        j.set("steam:2", Some(s(20, 60)));
        j.set("steam:1", None);
        assert!(d.join("open-sessions.json").exists());
        j.set("steam:2", None);
        assert!(!d.join("open-sessions.json").exists());
        std::fs::write(d.join("open-sessions.json"), b"{ not json").unwrap();
        assert!(j.recover(&mut st).is_empty());
        std::fs::write(d.join("open-sessions.json"), br#"{"schemaVersion":1,"open":{"steam:1":{"start":5,"secs":99999999999}}}"#).unwrap();
        assert!(j.recover(&mut st).is_empty());
        assert_eq!(st.game("steam:1").unwrap().playtime_secs, 0);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn history_groups_by_day_and_counts_the_part_after_midnight_there() {
        let r = |id: &str, x: Session| (id.to_string(), id.to_uppercase(), x);
        let rows = vec![r("a", s(100, 60)), r("b", s(DAY - 600, 1200)), r("a", s(DAY + 5000, 30))];
        let h = history(&rows, 0, 10, |d| d.to_string());
        assert_eq!(h.days.iter().map(|d| (d.date.as_str(), d.secs, d.items.len())).collect::<Vec<_>>(), vec![("1", 630, 2), ("0", 660, 2)]);
        assert!(h.days[0].items[1].continued && !h.days[1].items[0].continued && !h.more);
        assert!(history(&rows, 0, 1, |d| d.to_string()).more);
        let g = game_sessions(&rows, &BTreeSet::from(["a".to_string()]), 1);
        assert_eq!((g.count, g.secs, g.sessions), (2, 90, vec![s(DAY + 5000, 30)]));
    }
}
