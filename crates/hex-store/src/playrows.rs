//! The play log as the statistics read it: every session with the tile it belongs to. Copies of one game are one game, hidden games
//! are not there at all, and a game that has left the library keeps its hours (without a name when nothing knows it any more).

use super::{fold_key, tile_hours, Store};
use hex_core::Game;
use std::collections::{HashMap, HashSet};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogRow {
    /// Index in [`PlayLog::games`].
    pub game: usize,
    pub start: i64,
    pub secs: u64,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct PlayLog {
    pub games: Vec<LogGame>,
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
        let played: Vec<_> = self.lib.user.iter().filter(|(id, u)| !u.sessions.is_empty() && self.in_view(id)).collect();
        // a copy only another PC has counts for the tile of its title here
        let far = |id: &str| self.lib.elsewhere.get(id).filter(|_| !self.lib.copy_rules.is_split(id)).map(|t| fold_key(id, t));
        let key = |id: &str| self.strongest(id).map(|g| fold_key(id, &g.title)).or_else(|| far(id));
        let keys: Vec<Option<String>> = played.iter().map(|(id, _)| key(id)).collect();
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
        let mut rows: Vec<(usize, LogRow)> = Vec::with_capacity(played.iter().map(|(_, u)| u.sessions.len()).sum());
        for (copy, ((id, user), key)) in played.iter().zip(keys).enumerate() {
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
                    let title = self.given_title(std::slice::from_ref(*id)).or_else(|| self.title_of(id)).unwrap_or_default();
                    log.games.push(LogGame { id: (*id).clone(), title, done: user.status.as_deref() == Some("done"), ..Default::default() });
                    log.games.len() - 1
                }
            };
            rows.extend(user.sessions.iter().filter(|s| s.secs > 0).map(|s| (copy, LogRow { game, start: s.start, secs: s.secs })));
        }
        rows.sort_by_key(|(_, r)| r.start);
        count_once(&mut rows);
        log.rows = rows.into_iter().map(|(_, r)| r).collect();
        log.rows.sort_by_key(|r| r.start);
        log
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
