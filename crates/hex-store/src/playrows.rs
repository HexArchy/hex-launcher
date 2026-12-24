//! The play log as the statistics read it: every session with the tile it belongs to. Copies of one game are one game, hidden games
//! are not there at all, and a game that has left the library keeps its hours (without a name when nothing knows it any more).
//! What the user corrected (`UserState::corrected`) is worked in here, so nothing after this has to know about it.

use super::{fold_key, tile_hours, Store};
use crate::StoreError;
use hex_core::{Game, Session, UserState};
use serde::Serialize;
use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, HashSet};

/// One game of the log.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct LogGame {
    /// The copy Play starts; for a game that is gone the id it was played under.
    pub id: String,
    /// Empty: nothing knows the name any more.
    pub title: String,
    /// The user marked it as finished.
    pub done: bool,
    /// When Hex first saw it, if it was not there from the start.
    pub added_at: Option<i64>,
    /// What the store counts for it in total (0: it does not say).
    pub store_secs: u64,
    /// Hours were imported from another program: it was played before Hex.
    pub imported: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LogRow {
    /// Index in [`PlayLog::games`].
    pub game: usize,
    pub start: i64,
    pub secs: u64,
    /// The session this is (or is a part of): index in [`PlayLog::copies`], its start, how long it counts and how long it really was.
    pub copy: usize,
    pub session: i64,
    pub now: u64,
    pub full: u64,
}

/// A session with what is needed to correct it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Played {
    /// The copy it was played on.
    pub copy: String,
    pub title: String,
    pub start: i64,
    /// How long it counts; 0: the user took it out.
    pub secs: u64,
    /// How long it was.
    pub full: u64,
}

/// The sessions as they count, each with its real length.
fn counted<'a>(user: &'a UserState, now: &'a UserState) -> impl Iterator<Item = (Session, u64)> + 'a {
    let mut real = user.sessions.iter();
    // corrected sessions keep their order; some are missing
    now.sessions.iter().filter(|s| s.secs > 0).map(move |s| (*s, real.find(|r| r.start == s.start).map_or(s.secs, |r| r.secs)))
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct PlayLog {
    pub games: Vec<LogGame>,
    /// Ids of the copies that were played.
    pub copies: Vec<String>,
    /// Oldest first.
    pub rows: Vec<LogRow>,
}

/// Two copies of a game cannot be played at once by one person: where their sessions overlap (two PCs that share a library, a copy
/// started from another one) the time counts once. Sessions of the same copy are left as they are, see `playlog::OpenSessions::record`.
fn count_once(rows: &mut Vec<(usize, LogRow)>) {
    let mut last: HashMap<usize, (i64, usize)> = HashMap::new();
    rows.retain_mut(|(copy, r)| {
        let end = r.start.saturating_add_unsigned(r.secs);
        let seen = last.entry(r.game).or_insert((i64::MIN, *copy));
        if seen.1 != *copy && r.start < seen.0 {
            r.secs = end.saturating_sub(seen.0).max(0) as u64;
            r.start = seen.0;
        }
        if end > seen.0 {
            *seen = (end, *copy);
        }
        r.secs > 0
    });
}

impl Store {
    pub fn play_log(&self) -> PlayLog {
        let played: Vec<(&String, &UserState, Cow<UserState>)> =
            self.lib.user.iter().filter(|(id, _)| self.in_view(id)).map(|(id, u)| (id, u, u.corrected())).filter(|x| !x.2.sessions.is_empty()).collect();
        // a copy only another PC has counts for the tile of its title here
        let far = |id: &str| self.lib.elsewhere.get(id).filter(|_| !self.lib.copy_rules.is_split(id)).map(|t| fold_key(id, t));
        let key = |id: &str| self.strongest(id).map(|g| fold_key(id, &g.title)).or_else(|| far(id));
        let keys: Vec<Option<String>> = played.iter().map(|(id, ..)| key(id)).collect();
        // only the tiles that were played are put together, not the whole library
        let tiles: Vec<Vec<Game>> = if self.lib.copy_rules.shapes_tiles() {
            self.groups()
        } else {
            let wanted: HashSet<&str> = keys.iter().flatten().map(String::as_str).collect();
            self.fold(self.shown_ids().filter(|i| key(i).is_some_and(|k| wanted.contains(k.as_str()))).filter_map(|i| self.merged(i)))
        };
        let mut by_id: HashMap<&str, usize> = HashMap::new();
        let mut by_key: HashMap<String, usize> = HashMap::new();
        for (n, t) in tiles.iter().enumerate() {
            by_id.extend(t.iter().map(|c| (c.id.as_str(), n)));
            by_key.entry(fold_key(&t[0].id, &t[0].title)).or_insert(n);
        }

        let mut log = PlayLog::default();
        let mut place: HashMap<usize, usize> = HashMap::new();
        let mut rows: Vec<(usize, LogRow)> = Vec::with_capacity(played.iter().map(|x| x.2.sessions.len()).sum());
        for (copy, ((id, user, now), key)) in played.iter().zip(keys).enumerate() {
            // a copy of a switched-off launcher still belongs to the tile of the same title
            let tile = by_id.get(id.as_str()).or_else(|| by_key.get(key.as_ref()?)).copied();
            let game = match tile {
                Some(n) if tiles[n].iter().all(|c| c.hidden) => continue,
                None if user.hidden => continue,
                Some(n) => *place.entry(n).or_insert_with(|| {
                    log.games.push(self.log_game(&tiles[n]));
                    log.games.len() - 1
                }),
                None => {
                    log.games.push(LogGame {
                        id: (*id).clone(),
                        title: self.log_title(id),
                        done: user.status.as_deref() == Some("done"),
                        ..Default::default()
                    });
                    log.games.len() - 1
                }
            };
            rows.extend(counted(user, now).map(|(s, full)| (copy, LogRow { game, start: s.start, secs: s.secs, copy, session: s.start, now: s.secs, full })));
        }
        log.copies = played.iter().map(|(id, ..)| (*id).clone()).collect();
        rows.sort_by_key(|(_, r)| r.start);
        count_once(&mut rows);
        log.rows = rows.into_iter().map(|(_, r)| r).collect();
        log.rows.sort_by_key(|r| r.start);
        log
    }

    fn log_title(&self, id: &String) -> String {
        self.given_title(std::slice::from_ref(id)).or_else(|| self.title_of(id)).unwrap_or_default()
    }

    /// The sessions of these copies, newest first, and apart from them those the user took out. `None`: of every game that is shown.
    pub fn sessions_of(&self, ids: Option<&BTreeSet<String>>) -> (Vec<Played>, Vec<Played>) {
        let (mut on, mut out) = (Vec::new(), Vec::new());
        for (id, u) in self.lib.user.iter().filter(|(id, u)| ids.map_or(!u.hidden, |ids| ids.contains(*id)) && self.in_view(id)) {
            // of every game only what was taken out is asked for
            if ids.is_none() && u.cuts().next().is_none() {
                continue;
            }
            let (title, now) = (self.log_title(id), u.corrected());
            let row = |s: Session, full| Played { copy: id.clone(), title: title.clone(), start: s.start, secs: s.secs, full };
            let there: HashSet<i64> = now.sessions.iter().map(|s| s.start).collect();
            on.extend(counted(u, &now).map(|(s, full)| row(s, full)));
            out.extend(u.sessions.iter().filter(|s| s.secs > 0 && !there.contains(&s.start)).map(|s| row(Session { start: s.start, secs: 0 }, s.secs)));
        }
        on.sort_by_key(|s| std::cmp::Reverse(s.start));
        out.sort_by_key(|s| std::cmp::Reverse(s.start));
        (on, out)
    }

    /// Lets the session of this copy that began at `start` count `secs`: 0 takes it out, its real length or more brings it back whole.
    /// What was recorded stays recorded, and what the store itself counts is not touched.
    pub fn fix_session(&mut self, id: &str, start: i64, secs: u64) -> Result<(), StoreError> {
        let unknown = || StoreError::Other("unknown session".into());
        if !self.in_view(id) {
            return Err(unknown());
        }
        let u = self.lib.user.get_mut(id).ok_or_else(unknown)?;
        let full = u.sessions.iter().find(|s| s.start == start).ok_or_else(unknown)?.secs;
        u.set_cut(start, 0);
        // a day a long log merged into one entry can have corrections of its own
        let others = full - u.corrected().sessions.iter().find(|s| s.start == start).map_or(0, |s| s.secs).min(full);
        u.set_cut(start, full.saturating_sub(secs).saturating_sub(others));
        self.save_library()
    }

    fn log_game(&self, tile: &[Game]) -> LogGame {
        let ids: Vec<String> = tile.iter().map(|g| g.id.clone()).collect();
        let hours = tile_hours(tile);
        LogGame {
            id: tile[0].id.clone(),
            title: self.given_title(&ids).unwrap_or_else(|| tile[0].title.clone()),
            done: tile.iter().find_map(|g| g.status.as_deref()) == Some("done"),
            added_at: tile.iter().filter_map(|g| g.added_at).min().filter(|_| tile.iter().all(|g| g.added_at.is_some())),
            // any copy: a game played for years in one store is not new because it was bought in another
            store_secs: tile.iter().map(|g| g.hours.store).max().unwrap_or(0),
            imported: hours.imported || tile.iter().any(|g| g.hours.imported && g.hours.counter > g.hours.sessions),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Paths;
    use hex_core::{ScannedGame, Session, Source};

    fn store(name: &str) -> Store {
        let d = std::env::temp_dir().join(format!("hex-test-playrows-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut st = Store::open(Paths::new(&d)).unwrap();
        let g = |s, id: &str, t: &str| ScannedGame::new(s, id, t, true);
        let rep = |source, games| hex_sources::ScanReport { source, info: Default::default(), result: Ok(games) };
        st.apply_scan(vec![
            rep(Source::Steam, vec![g(Source::Steam, "1", "Hades"), g(Source::Steam, "2", "Secret Game")]),
            rep(Source::Epic, vec![g(Source::Epic, "h", "HADES")]),
        ])
        .unwrap();
        st
    }

    fn add(st: &mut Store, id: &str, start: i64, secs: u64) {
        st.user_state_mut(id).unwrap().sessions.push(Session { start, secs });
    }

    fn rows(l: &PlayLog) -> Vec<(&str, i64, u64)> {
        l.rows.iter().map(|r| (l.games[r.game].title.as_str(), r.start, r.secs)).collect()
    }

    #[test]
    fn copies_are_one_game_and_overlaps_count_once() {
        let mut st = store("copies");
        add(&mut st, "steam:1", 1000, 600);
        add(&mut st, "epic:h", 1300, 600); // half of it is the same evening on another PC
        add(&mut st, "steam:1", 1700, 100); // wholly inside: nothing left of it
        add(&mut st, "steam:1", 9000, 60);
        let l = st.play_log();
        assert_eq!(l.games.len(), 1);
        assert_eq!(rows(&l), [("Hades", 1000, 600), ("Hades", 1600, 300), ("Hades", 9000, 60)]);
    }

    #[test]
    fn hidden_games_are_not_in_the_log() {
        let mut st = store("hidden");
        add(&mut st, "steam:1", 1000, 600);
        add(&mut st, "steam:2", 2000, 600);
        st.set_hidden("steam:2", true).unwrap();
        let l = st.play_log();
        assert_eq!(rows(&l), [("Hades", 1000, 600)]);
        assert!(!format!("{l:?}").contains("Secret"));
    }

    #[test]
    fn a_narrowed_view_leaves_other_games_out_everywhere() {
        use crate::View;
        let mut st = store("view");
        add(&mut st, "steam:1", 1000, 600);
        add(&mut st, "steam:2", 2000, 600);
        st.set_hidden("steam:2", true).unwrap();
        st.set_view(View::NoHidden);
        assert!(st.has_hidden() && st.is_veiled("steam:2") && !st.is_veiled("steam:1"));
        assert!(st.game("steam:2").is_none() && st.set_hidden("steam:2", false).is_err());
        st.set_view(View::Only(["steam:1".to_string()].into()));
        assert_eq!(rows(&st.play_log()), [("Hades", 1000, 600)]);
        assert_eq!(st.all_sessions().len(), 1);
        let shown = format!("{:?}{:?}", st.library(), st.source_counts());
        assert!(!shown.contains("Secret") && !shown.contains("epic:h"), "{shown}");
        assert!(st.game("epic:h").is_none() && st.tile("epic:h").is_none() && st.copies("steam:2").is_empty());
        assert!(st.set_favorite("steam:2", true).is_err() && st.set_status("steam:2", Some("done")).is_err());
        // a game that runs is still recognised, and what is written stays whole
        assert_eq!(st.every_copy().len(), 3);
        assert!(st.is_narrowed() && st.any_game("steam:2").is_some_and(|g| g.hidden) && st.any_game("steam:9").is_none());
        assert_eq!(st.copy_groups(), [["steam:1", "epic:h"]]);
        st.record_session("steam:2", Session { start: 5000, secs: 60 }).unwrap();
        st.set_view(View::All);
        assert!(!st.is_narrowed());
        assert_eq!(st.all_sessions().len(), 3);
        assert!(st.game("steam:2").unwrap().hidden && !st.game("steam:2").unwrap().favorite);
    }

    fn hades(st: &Store) -> (u64, Option<i64>) {
        let g = st.game("steam:1").unwrap();
        (g.playtime_secs, g.last_played)
    }

    #[test]
    fn a_corrected_session_counts_less_everywhere_and_comes_back_whole() {
        let mut st = store("fix");
        for (start, secs) in [(1000, 600), (100_000, 36_000)] {
            st.record_session("steam:1", Session { start, secs }).unwrap();
        }
        // the PC was left on: an hour was real
        st.fix_session("steam:1", 100_000, 3600).unwrap();
        let r = *st.play_log().rows.last().unwrap();
        assert_eq!((r.secs, r.now, r.full, r.session), (3600, 3600, 36_000, 100_000));
        assert_eq!(hades(&st), (4200, Some(100_000)));
        assert_eq!(st.all_sessions().iter().map(|x| x.2.secs).sum::<u64>(), 4200);
        // out: the day before it is the last time again
        st.fix_session("steam:1", 100_000, 0).unwrap();
        assert_eq!((rows(&st.play_log()), hades(&st)), (vec![("Hades", 1000, 600)], (600, Some(1000))));
        let (on, out) = st.sessions_of(Some(&["steam:1".to_string()].into()));
        assert_eq!((on.len(), out.len(), out[0].secs, out[0].full), (1, 1, 0, 36_000));
        assert_eq!(st.sessions_of(None).1, out);
        // written and read again, and played on
        let mut st = Store::open(st.paths().clone()).unwrap();
        assert_eq!(hades(&st).0, 600);
        st.record_session("steam:1", Session { start: 200_000, secs: 60 }).unwrap();
        assert_eq!(hades(&st), (660, Some(200_000)));
        assert!(st.has_session("steam:1", Session { start: 100_500, secs: 10 }), "a journal does not record it a second time");
        // never longer than it was
        st.fix_session("steam:1", 100_000, 999_999).unwrap();
        assert_eq!((hades(&st).0, st.sessions_of(None).1.len()), (36_660, 0));
        assert!(!serde_json::to_string(&st.library_value().unwrap()).unwrap().contains("cut:"));
        assert!(st.fix_session("steam:1", 5, 0).is_err() && st.fix_session("steam:9", 1000, 0).is_err());
    }

    #[test]
    fn the_only_session_taken_out_leaves_no_game_in_the_log_and_the_stores_hours_stay() {
        let mut st = store("only");
        st.record_session("steam:1", Session { start: 1000, secs: 600 }).unwrap();
        let mut g = ScannedGame::new(Source::Steam, "1", "Hades", true);
        (g.playtime_secs, g.last_played) = (7200, Some(900));
        st.apply_scan(vec![hex_sources::ScanReport { source: Source::Steam, info: Default::default(), result: Ok(vec![g]) }]).unwrap();
        st.fix_session("steam:1", 1000, 0).unwrap();
        assert_eq!((st.play_log().games.len(), hades(&st)), (0, (7200, Some(900))));
        st.set_view(crate::View::Only(["epic:h".to_string()].into()));
        assert!(st.fix_session("steam:1", 1000, 600).is_err() && st.sessions_of(None).1.is_empty());
    }

    #[test]
    fn corrections_survive_a_log_that_merges_its_old_days() {
        const DAY: i64 = 86_400;
        let mut st = store("merged");
        let u = st.user_state_mut("steam:1").unwrap();
        // two sessions a day; the second one of day 1 is wrong
        u.sessions = (0..2000).map(|i| Session { start: i / 2 * DAY + i % 2 * 3600, secs: 100 }).collect();
        u.playtime_secs = 200_000;
        st.fix_session("steam:1", DAY + 3600, 30).unwrap();
        assert_eq!(hades(&st).0, 199_930);
        st.record_session("steam:1", Session { start: 1000 * DAY, secs: 100 }).unwrap();
        let raw = st.user_state_mut("steam:1").unwrap().sessions.clone();
        assert!(raw.len() < 1600 && raw.contains(&Session { start: DAY, secs: 200 }), "the day is one entry now");
        assert_eq!(hades(&st).0, 200_030);
        assert_eq!(st.play_log().rows[1].secs, 130);
        // the whole day is corrected: the older correction is part of it
        st.fix_session("steam:1", DAY, 50).unwrap();
        assert_eq!((st.play_log().rows[1].secs, hades(&st).0), (50, 199_950));
    }

    #[test]
    fn a_game_that_left_keeps_its_hours_without_a_name() {
        let mut st = store("gone");
        add(&mut st, "steam:2", 1000, 600);
        st.apply_scan(vec![hex_sources::ScanReport { source: Source::Steam, info: Default::default(), result: Ok(vec![]) }]).unwrap();
        let l = st.play_log();
        assert_eq!(l.rows.len(), 1);
        assert_eq!((l.games[0].id.as_str(), l.games[0].title.as_str()), ("steam:2", ""));
    }

    #[test]
    fn the_users_own_name_and_status_are_used() {
        let mut st = store("named");
        add(&mut st, "epic:h", 1000, 600);
        st.set_status("steam:1", Some("done")).unwrap();
        let l = st.play_log();
        assert_eq!((l.games[0].title.as_str(), l.games[0].done, l.games[0].store_secs), ("Hades", true, 0));
    }
}
