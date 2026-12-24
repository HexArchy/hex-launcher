//! The play log: how recorded sessions are kept in bounds, survive a crash, and are cut into local days.
//!
//! Sessions live with their game in `library.json` (`UserState::sessions`). The only extra file is `open-sessions.json`, a
//! small journal of the games running right now. It exists only while something runs; what a crash or a power cut leaves
//! behind is put into the library at the next start.

use crate::zone::{date_text, Zone};
use crate::{persist, PlayLog, Played, Store, StoreError};
use hex_core::Session;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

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
pub fn split_days(s: Session, zone: &Zone) -> Vec<DayPart> {
    let mut out = Vec::with_capacity(1);
    let (mut start, mut left) = (s.start, s.secs);
    loop {
        let day = zone.day(start);
        let next = zone.midnight(day + 1);
        // the guard is for dates so far out that the arithmetic stands still
        let room = if next > start { (next - start) as u64 } else { DAY as u64 };
        // a damaged entry of absurd length does not become thousands of days
        if left <= room || out.len() >= 30 {
            out.push(DayPart { day, start, secs: left });
            return out;
        }
        out.push(DayPart { day, start, secs: room });
        start = start.saturating_add(room as i64);
        left -= room;
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Journal {
    /// Games running now, each with how far it has got.
    open: BTreeMap<String, Session>,
    /// Ended, but not known to be in `library.json` (the disk refused it).
    unsaved: Vec<(String, Session)>,
    /// What the last run left could not be read (another program holds the file, a newer build wrote it): it must not be overwritten.
    #[serde(skip)]
    unread: bool,
}

/// `live-sessions.json`: the same journal of builds between 0.4.9 and this one. Only read, so nothing is lost or counted twice.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct OldJournal {
    sessions: BTreeMap<String, Session>,
}

/// The journal of running games (`open-sessions.json` in the profile's data folder).
pub struct OpenSessions {
    path: PathBuf,
    old: PathBuf,
    journal: Mutex<Journal>,
}

impl OpenSessions {
    /// Call [`OpenSessions::recover`] before the first game is tracked.
    pub fn new(root: &Path) -> OpenSessions {
        OpenSessions { path: root.join("open-sessions.json"), old: root.join("live-sessions.json"), journal: Mutex::default() }
    }

    fn lock(&self) -> MutexGuard<'_, Journal> {
        self.journal.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Notes how far a running game has got; `None` when it has ended. Best effort: a failed write only costs crash recovery.
    pub fn set(&self, id: &str, session: Option<Session>) {
        let mut j = self.lock();
        let changed = match session {
            Some(s) => j.open.insert(id.to_string(), s) != Some(s),
            None => j.open.remove(id).is_some(),
        };
        if changed {
            self.write(&mut j);
        }
    }

    /// Puts a finished session into the library. It leaves the journal only when the library is on disk.
    pub fn record(&self, store: &mut Store, id: &str, session: Session) -> Result<(), StoreError> {
        let mut j = self.lock();
        j.open.remove(id);
        j.unsaved.push((id.to_string(), session));
        // first the final form: a crash between the two writes then leaves exactly the session the library has
        self.write(&mut j);
        let r = store.record_session(id, session);
        match &r {
            // the whole library was written, with every earlier session that had to wait
            Ok(()) => j.unsaved.retain(|(id, s)| !store.has_session(id, *s)),
            Err(StoreError::UnknownGame(_)) => j.unsaved.retain(|x| x.0 != id),
            Err(_) => return r,
        }
        self.write(&mut j);
        r
    }

    fn write(&self, j: &mut Journal) {
        if j.unread {
            let Ok((left, _)) = persist::read_json_lenient::<Journal>(&self.path) else { return };
            let left = left.unwrap_or_default();
            j.unsaved.extend(left.open.into_iter().chain(left.unsaved));
            j.unread = false;
        }
        if j.open.is_empty() && j.unsaved.is_empty() {
            clear(&self.path);
        } else {
            let _ = persist::write_json_atomic(&self.path, j);
        }
    }

    /// Records what a crash left open. Call once at start, before any game is tracked. Running it twice adds nothing: a session
    /// that is already in the log is recognised. After an error the sessions count in this run and the journal stays for the next.
    pub fn recover(&self, store: &mut Store) -> Result<Vec<(String, Session)>, StoreError> {
        let mut j = self.lock();
        let (mut left, mut error) = (Vec::new(), None);
        match persist::read_json_lenient::<Journal>(&self.path) {
            Ok((f, _)) => left.extend(f.into_iter().flat_map(|f| f.open.into_iter().chain(f.unsaved))),
            Err(e) => (j.unread, error) = (true, Some(e)),
        }
        let old = persist::read_json_lenient::<OldJournal>(&self.old);
        let old_read = old.is_ok();
        match old {
            Ok((f, _)) => left.extend(f.into_iter().flat_map(|f| f.sessions)),
            Err(e) => error = Some(e),
        }
        left.retain(|(_, s)| s.start > 0 && (MIN_RECOVERED..=MAX_RECOVERED).contains(&s.secs));
        // of two notes of one session the longer counts
        left.sort_by_key(|(_, s)| std::cmp::Reverse(s.secs));
        let mut done = Vec::new();
        for (id, s) in left {
            if store.has_session(&id, s) {
                continue;
            }
            match store.record_session(&id, s) {
                Ok(()) => j.unsaved.clear(),
                Err(StoreError::UnknownGame(_)) => continue, // a game added by hand and removed since
                Err(e) => {
                    j.unsaved.push((id.clone(), s));
                    error = Some(e);
                }
            }
            done.push((id, s));
        }
        if !j.unsaved.is_empty() {
            return Err(error.unwrap_or_else(|| std::io::Error::other("library not written").into()));
        }
        if !j.unread {
            clear(&self.path);
        }
        if old_read {
            clear(&self.old);
        }
        if let Some(e) = error.filter(|_| j.unread || !old_read) {
            return Err(e);
        }
        Ok(done)
    }
}

fn clear(path: &Path) {
    let _ = std::fs::remove_file(path);
    let _ = std::fs::remove_file(persist::backup_path(path));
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
    /// The whole session, to correct it: the copy it was played on, its start, how long it counts and how long it was.
    pub copy: String,
    pub session: i64,
    pub now: u64,
    pub full: u64,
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
    /// Sessions the user took out, newest first: the way back to them.
    pub removed: Vec<Played>,
}

/// The latest `max_days` days on which something was played. With `to` (a day of the log) every day down to that one, and `max_days` before it.
pub fn history(log: &PlayLog, zone: &Zone, max_days: usize, to: Option<i64>) -> PlayHistory {
    let to = to.unwrap_or(i64::MAX);
    let mut by: BTreeMap<i64, Vec<HistoryItem>> = BTreeMap::new();
    for r in log.rows.iter().rev() {
        let parts = split_days(Session { start: r.start, secs: r.secs }, zone);
        // newest first: once enough days are there, only a session that ran for days could still reach into them
        let before = by.range(..to).count();
        if before > max_days && by.keys().nth(before - max_days).is_some_and(|oldest| zone.day(r.start) < oldest - 31) {
            break;
        }
        let g = &log.games[r.game];
        for (i, p) in parts.into_iter().enumerate() {
            by.entry(p.day).or_default().push(HistoryItem {
                id: g.id.clone(),
                title: g.title.clone(),
                start: p.start,
                secs: p.secs,
                continued: i > 0,
                copy: log.copies.get(r.copy).cloned().unwrap_or_default(),
                session: r.session,
                now: r.now,
                full: r.full,
            });
        }
    }
    let before = by.range(..to).count();
    let (more, shown) = (before > max_days, by.len() - before.saturating_sub(max_days));
    let days = by
        .into_iter()
        .rev()
        .take(shown)
        .map(|(day, mut items)| {
            items.sort_by(|a, b| b.start.cmp(&a.start).then_with(|| a.title.cmp(&b.title)));
            HistoryDay { date: date_text(day), secs: items.iter().map(|i| i.secs).sum(), items }
        })
        .collect();
    PlayHistory { days, more, removed: Vec::new() }
}

/// The play log of one game (all its copies).
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameSessions {
    pub count: u32,
    pub secs: u64,
    /// The latest ones, newest first.
    pub sessions: Vec<Played>,
    /// Those the user took out.
    pub removed: Vec<Played>,
}

/// `v`: newest first, as [`Store::sessions_of`] returns them.
pub fn game_sessions((mut v, mut removed): (Vec<Played>, Vec<Played>), max: usize) -> GameSessions {
    let (count, secs) = (v.len() as u32, v.iter().map(|s| s.secs).sum());
    v.truncate(max);
    removed.truncate(max);
    GameSessions { count, secs, sessions: v, removed }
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

    fn open(d: &Path) -> Store {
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
        let p = split_days(late, &Zone::fixed(0));
        assert_eq!(p, vec![DayPart { day: 0, start: DAY - 1800, secs: 1800 }, DayPart { day: 1, start: DAY, secs: 3600 }]);
        assert_eq!(split_days(late, &Zone::fixed(180)).len(), 1, "at UTC+3 it is one day");
        assert_eq!(split_days(s(DAY - 60, 60), &Zone::fixed(0)).len(), 1, "ending at midnight is not the next day");
        let p = split_days(s(0, u64::MAX / 2), &Zone::fixed(0));
        assert!(p.len() < 40 && p.iter().map(|x| x.secs).sum::<u64>() == u64::MAX / 2);
    }

    #[test]
    fn a_crash_leaves_the_session_in_the_journal_and_the_next_start_records_it_once() {
        let (d, st) = store("crash");
        let j = OpenSessions::new(&d);
        j.set("steam:1", Some(s(1000, 0)));
        j.set("steam:1", Some(s(1000, 600)));
        j.set("custom:404", Some(s(1000, 600)));
        drop((j, st)); // crash
        let mut st = open(&d);
        assert_eq!(OpenSessions::new(&d).recover(&mut st).unwrap(), vec![("steam:1".to_string(), s(1000, 600))]);
        assert!(!d.join("open-sessions.json").exists() && !d.join("open-sessions.json.bak").exists());
        assert!(OpenSessions::new(&d).recover(&mut st).unwrap().is_empty());
        // the crash came after the session was recorded, before the journal was cleared
        OpenSessions::new(&d).set("steam:1", Some(s(1000, 540)));
        assert!(OpenSessions::new(&d).recover(&mut st).unwrap().is_empty());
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
        assert!(j.recover(&mut st).unwrap().is_empty());
        std::fs::write(d.join("open-sessions.json"), br#"{"schemaVersion":1,"open":{"steam:1":{"start":5,"secs":99999999999}}}"#).unwrap();
        assert!(j.recover(&mut st).unwrap().is_empty());
        assert_eq!(st.game("steam:1").unwrap().playtime_secs, 0);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_journal_of_the_other_build_is_recovered_and_never_doubles_a_session() {
        let (d, mut st) = store("other-build");
        let old = d.join("live-sessions.json");
        // both files know the same play, the other build's note is older; it alone knows a second game, gone from the scan
        OpenSessions::new(&d).set("steam:1", Some(s(1000, 600)));
        let text = br#"{"schemaVersion":1,"sessions":{"steam:1":{"start":1000,"secs":540},"epic:x":{"start":5000,"secs":300}}}"#;
        std::fs::write(&old, text).unwrap();
        assert_eq!(OpenSessions::new(&d).recover(&mut st).unwrap().len(), 2);
        assert!(!old.exists() && !d.join("open-sessions.json").exists());
        // it comes back (a restored backup), once with a start moved by a corrected clock
        std::fs::write(&old, text).unwrap();
        assert!(OpenSessions::new(&d).recover(&mut st).unwrap().is_empty());
        std::fs::write(&old, br#"{"sessions":{"steam:1":{"start":1130,"secs":400}}}"#).unwrap();
        assert!(OpenSessions::new(&d).recover(&mut st).unwrap().is_empty());
        let st = open(&d);
        assert_eq!((st.game("steam:1").unwrap().playtime_secs, st.all_sessions().len()), (600, 2));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_session_the_disk_refused_stays_in_the_journal_until_the_library_has_it() {
        let (d, mut st) = store("refused");
        let j = OpenSessions::new(&d);
        // a folder in the way of library.json refuses every write to it
        let lib = d.join("library.json");
        let good = std::fs::read(&lib).unwrap();
        std::fs::remove_file(&lib).unwrap();
        std::fs::create_dir_all(lib.join("x")).unwrap();
        j.set("steam:1", Some(s(1000, 60)));
        assert!(j.record(&mut st, "steam:1", s(1000, 600)).is_err());
        j.set("steam:1", None);
        j.set("steam:1", Some(s(9000, 60))); // played again
        j.set("steam:1", None);
        drop((j, st)); // power cut before the flusher got through
        std::fs::remove_dir_all(&lib).unwrap();
        std::fs::write(&lib, &good).unwrap();
        let mut st = open(&d);
        let j = OpenSessions::new(&d);
        assert_eq!(j.recover(&mut st).unwrap(), vec![("steam:1".to_string(), s(1000, 600))]);
        // a normal end leaves no file
        j.set("steam:1", Some(s(20_000, 60)));
        j.record(&mut st, "steam:1", s(20_000, 90)).unwrap();
        assert!(!d.join("open-sessions.json").exists());
        assert_eq!(open(&d).game("steam:1").unwrap().playtime_secs, 690);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_journal_that_cannot_be_read_is_not_overwritten() {
        let (d, mut st) = store("newer-journal");
        let p = d.join("open-sessions.json");
        let newer = br#"{"schemaVersion":99,"open":{"steam:1":{"start":5,"secs":600}}}"#;
        std::fs::write(&p, newer).unwrap();
        let j = OpenSessions::new(&d);
        assert!(j.recover(&mut st).is_err());
        j.set("steam:1", Some(s(1000, 60)));
        j.record(&mut st, "steam:1", s(1000, 90)).unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), newer);
        // readable again: what was in it is carried along
        std::fs::write(&p, br#"{"schemaVersion":1,"open":{"steam:1":{"start":5,"secs":600}}}"#).unwrap();
        j.set("steam:1", Some(s(2000, 60)));
        assert_eq!(OpenSessions::new(&d).recover(&mut st).unwrap().len(), 2);
        assert_eq!(st.game("steam:1").unwrap().playtime_secs, 750);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn history_reaches_down_to_the_day_asked_for() {
        let log = PlayLog {
            games: vec![crate::LogGame { id: "a".into(), title: "A".into(), ..Default::default() }],
            rows: (0..200).map(|d| crate::LogRow { start: d * DAY + 3600, secs: 60, ..Default::default() }).collect(),
            ..Default::default()
        };
        let dates = |to| {
            let h = history(&log, &Zone::fixed(0), 5, to);
            (h.days.len(), h.days.last().unwrap().date.clone(), h.more)
        };
        assert_eq!(dates(None), (5, date_text(195), true));
        assert_eq!(dates(Some(100)), (105, date_text(95), true), "every day down to it, and five before");
        assert_eq!(dates(Some(3)), (200, date_text(0), false));
        assert_eq!(dates(Some(900)), (5, date_text(195), true), "a day after the last one changes nothing");
    }

    #[test]
    fn history_groups_by_day_and_counts_the_part_after_midnight_there() {
        let g = |id: &str| crate::LogGame { id: id.into(), title: id.to_uppercase(), ..Default::default() };
        let r = |game, x: Session| crate::LogRow { game, start: x.start, secs: x.secs, copy: game, session: x.start, now: x.secs, full: x.secs + 9 };
        let log = PlayLog {
            copies: vec!["a1".into(), "b1".into()],
            games: vec![g("a"), g("b")],
            rows: vec![r(0, s(100, 60)), r(1, s(DAY - 600, 1200)), r(0, s(DAY + 5000, 30))],
        };
        let utc = Zone::fixed(0);
        let h = history(&log, &utc, 10, None);
        assert_eq!(h.days.iter().map(|d| (d.date.as_str(), d.secs, d.items.len())).collect::<Vec<_>>(), vec![("1970-01-02", 630, 2), ("1970-01-01", 660, 2)]);
        assert!(h.days[0].items[1].continued && !h.days[1].items[0].continued && !h.more);
        assert!(history(&log, &utc, 1, None).more);
        // both halves of a night say which session they are
        for i in [&h.days[0].items[1], &h.days[1].items[0]] {
            assert_eq!((i.id.as_str(), i.copy.as_str(), i.session, i.now, i.full), ("b", "b1", DAY - 600, 1200, 1209));
        }
        let p = |start, secs| Played { copy: "a".into(), title: "A".into(), start, secs, full: 60 };
        let g = game_sessions((vec![p(DAY + 5000, 30), p(100, 60)], vec![p(7, 0)]), 1);
        assert_eq!((g.count, g.secs, g.sessions, g.removed.len()), (2, 90, vec![p(DAY + 5000, 30)], 1));
    }
}
