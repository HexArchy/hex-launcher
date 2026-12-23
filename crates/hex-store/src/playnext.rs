//! "Play next": the short ordered list the user makes. It is not stored as a list: every game in it carries its own place
//! (`UserState::play_next`), so it joins backup and sync like a status, and two PCs that reorder at the same time end with the same
//! order without losing a game.
use crate::{Store, StoreError};
use hex_core::{UserState, PLAY_NEXT_LIMIT, PLAY_NEXT_MAX};

/// Room between two neighbours: about twenty moves into the same gap before the places are written anew.
const GAP: i64 = 1 << 20;

/// Finished with, one way or the other.
pub(crate) fn is_over(status: Option<&str>) -> bool {
    matches!(status, Some("done" | "dropped"))
}

/// Call before the status of a game becomes `to`: a finished game leaves the list by itself. One that is finished already may be
/// put into it again, to play it once more.
pub(crate) fn status_changes(u: &mut UserState, to: Option<&str>) {
    if is_over(to) {
        u.play_next = None;
    }
}

/// A small number that differs per game: two PCs that put two games into the same gap rarely choose the same place.
fn spread(id: &str, below: i64) -> i64 {
    let h = id.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    ((h >> 20) % below.max(1) as u64) as i64
}

/// A free place between two neighbours; `None` when there is no room left.
fn between(a: Option<i64>, b: Option<i64>, id: &str) -> Option<i64> {
    let extra = spread(id, GAP / 4);
    let p = match (a, b) {
        (None, None) => GAP + extra,
        (Some(a), None) => a + GAP + extra,
        (None, Some(b)) => b - GAP - extra,
        (Some(a), Some(b)) => {
            let span = b - a;
            if span < 2 {
                return None;
            }
            a + span / 2 + spread(id, span / 4)
        }
    };
    // 0 reads as "not set" in backup and sync
    let p = if p == 0 { 1 } else { p };
    (a.is_none_or(|a| a < p) && b.is_none_or(|b| p < b) && p.abs() < PLAY_NEXT_LIMIT / 2).then_some(p)
}

impl Store {
    /// (place, tile id, every copy), in order. Hidden games keep their place but are not in the list.
    fn next_places(&self) -> Vec<(i64, String, Vec<String>)> {
        let mut v: Vec<_> = self.games_with_copies().into_iter().filter(|(g, _)| !g.hidden).filter_map(|(g, ids)| Some((g.play_next?, g.id, ids))).collect();
        v.sort();
        v
    }

    /// Tile ids of the "Play next" list, first one first.
    pub fn play_next(&self) -> Vec<String> {
        self.next_places().into_iter().map(|x| x.1).collect()
    }

    fn put_place(&mut self, ids: &[String], place: Option<i64>) -> Result<(), StoreError> {
        for id in ids {
            self.user_state_mut(id)?.play_next = place;
        }
        Ok(())
    }

    /// Takes the tile of `id` out of the list, or puts it there: before the tile of `before`, or last. One that is in the list moves.
    pub fn set_play_next(&mut self, id: &str, on: bool, before: Option<&str>) -> Result<(), StoreError> {
        let mine: Vec<String> = self.copies(id).into_iter().map(|g| g.id).collect();
        if mine.is_empty() {
            return Err(StoreError::UnknownGame(id.to_string()));
        }
        if !on {
            self.put_place(&mine, None)?;
            self.mark_dirty();
            return Ok(());
        }
        let mut list = self.next_places();
        let is_new = list.iter().position(|x| mine.contains(&x.1)).map(|i| list.remove(i)).is_none();
        if is_new && list.len() >= PLAY_NEXT_MAX {
            return Err(StoreError::Other("full".into()));
        }
        let at = before.and_then(|b| list.iter().position(|x| x.2.iter().any(|c| c == b))).unwrap_or(list.len());
        // the same on every PC, whichever copy the tile shows
        let key = mine.iter().min().cloned().unwrap_or_default();
        let left = at.checked_sub(1).map(|i| list[i].0);
        match between(left, list.get(at).map(|x| x.0), &key) {
            Some(p) => self.put_place(&mine, Some(p))?,
            None => {
                list.insert(at, (0, id.to_string(), mine));
                for (i, (_, _, ids)) in list.iter().enumerate() {
                    self.put_place(ids, Some((i as i64 + 1) * GAP))?;
                }
            }
        }
        self.mark_dirty();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Paths;
    use hex_core::{LauncherInfo, ScannedGame, Source};
    use hex_sources::ScanReport;

    fn store(name: &str, n: usize) -> (Store, std::path::PathBuf) {
        let d = std::env::temp_dir().join(format!("hex-test-next-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut st = Store::open(Paths::new(&d)).unwrap();
        let games = (1..=n).map(|i| ScannedGame::new(Source::Steam, i.to_string(), format!("Game {}", "x".repeat(i)), i % 2 == 0)).collect();
        st.apply_scan(vec![ScanReport { source: Source::Steam, info: LauncherInfo { installed: true, exe: None }, result: Ok(games) }]).unwrap();
        (st, d)
    }
    fn order(st: &Store) -> String {
        st.play_next().iter().map(|id| id.trim_start_matches("steam:").to_string()).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn games_are_added_moved_and_removed_and_the_list_has_a_limit() {
        let (mut st, d) = store("order", 12);
        for i in 1..=10 {
            st.set_play_next(&format!("steam:{i}"), true, None).unwrap();
        }
        assert_eq!(order(&st), "1 2 3 4 5 6 7 8 9 10");
        assert_eq!(st.set_play_next("steam:11", true, None).unwrap_err().to_string(), "full");
        st.set_play_next("steam:10", true, Some("steam:1")).unwrap();
        st.set_play_next("steam:1", true, Some("steam:4")).unwrap();
        st.set_play_next("steam:5", true, None).unwrap();
        assert_eq!(order(&st), "10 2 3 1 4 6 7 8 9 5");
        st.set_play_next("steam:2", false, None).unwrap();
        st.set_play_next("steam:12", true, Some("gone:1")).unwrap();
        assert_eq!(order(&st), "10 3 1 4 6 7 8 9 5 12");
        assert!(st.set_play_next("nope:1", true, None).is_err());
        st.flush().unwrap();
        drop(st);
        assert_eq!(order(&Store::open(Paths::new(&d)).unwrap()), "10 3 1 4 6 7 8 9 5 12", "saved");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn many_moves_into_one_gap_never_run_out_of_room() {
        let (mut st, d) = store("gap", 4);
        for i in 1..=4 {
            st.set_play_next(&format!("steam:{i}"), true, None).unwrap();
        }
        for i in 0..200 {
            let (a, b) = if i % 2 == 0 { ("steam:3", "steam:2") } else { ("steam:2", "steam:3") };
            st.set_play_next(a, true, Some(b)).unwrap();
            assert_eq!(order(&st), if i % 2 == 0 { "1 3 2 4" } else { "1 2 3 4" });
        }
        for _ in 0..200 {
            let last = st.play_next().pop().unwrap();
            let first = st.play_next()[0].clone();
            st.set_play_next(&last, true, Some(&first)).unwrap();
            assert_eq!(st.play_next()[0], last);
            assert!(st.play_next().iter().all(|id| st.tile(id).unwrap().play_next != Some(0)));
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_finished_game_leaves_a_hidden_one_waits_and_a_replay_is_allowed() {
        let (mut st, d) = store("over", 3);
        for i in 1..=3 {
            st.set_play_next(&format!("steam:{i}"), true, None).unwrap();
        }
        st.set_status("steam:1", Some("playing")).unwrap();
        assert_eq!(order(&st), "1 2 3");
        st.set_status("steam:1", Some("done")).unwrap();
        st.set_hidden("steam:2", true).unwrap();
        assert_eq!(order(&st), "3");
        st.set_hidden("steam:2", false).unwrap();
        assert_eq!(order(&st), "2 3", "back in its place");
        st.set_play_next("steam:1", true, None).unwrap();
        assert_eq!((order(&st).as_str(), st.tile("steam:1").unwrap().status.as_deref()), ("2 3 1", Some("done")));
        let _ = std::fs::remove_dir_all(&d);
    }
}
