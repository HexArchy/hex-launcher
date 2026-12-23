//! One change for many games at once (multi-select in the library), with an undo of the last one.
use crate::{Store, StoreError};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

const MAX_GAMES: usize = 50_000;

/// What to do with every chosen game.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum BatchChange {
    Favorite {
        on: bool,
    },
    Hidden {
        on: bool,
    },
    /// `None` clears the status.
    Status {
        status: Option<String>,
    },
    /// Adding to a collection that does not exist creates it.
    Collection {
        name: String,
        on: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchResult {
    /// Pass it to [`Store::undo_batch`]; only the newest batch can be undone.
    pub token: u64,
    /// Library tiles changed.
    pub count: usize,
}

/// The value the change replaced, per copy. Only that field is put back, so later edits of other fields stay.
enum Old {
    Favorite(bool),
    Hidden(bool),
    /// With the place in "Play next", which a finished game loses.
    Status(Option<String>, Option<i64>),
    InCollection(bool),
}

pub(crate) struct Undo {
    token: u64,
    count: usize,
    old: Vec<(String, Old)>,
    collection: Option<String>,
    created: bool,
}

fn put(list: &mut Vec<String>, name: &str, on: bool) {
    if !on {
        list.retain(|c| c != name);
    } else if !list.iter().any(|c| c == name) {
        list.push(name.to_string());
    }
}

impl Store {
    /// Applies `change` to the tiles of `ids` (every copy of each title). Unknown ids are skipped; none known is an error and changes nothing.
    pub fn apply_batch(&mut self, ids: &[String], change: &BatchChange) -> Result<BatchResult, StoreError> {
        if ids.len() > MAX_GAMES {
            return Err(StoreError::Other("too many games".into()));
        }
        // the groups are built once: asking for each game's copies would fold the whole library per game
        let groups: Vec<Vec<String>> = self.groups().into_iter().map(|g| g.into_iter().map(|c| c.id).collect()).collect();
        let index: HashMap<&str, usize> = groups.iter().enumerate().flat_map(|(i, g)| g.iter().map(move |id| (id.as_str(), i))).collect();
        let mut tiles: Vec<usize> = ids.iter().filter_map(|id| index.get(id.as_str()).copied()).collect();
        tiles.sort_unstable();
        tiles.dedup();
        if tiles.is_empty() {
            return Err(StoreError::Other("no known games".into()));
        }
        let (mut collection, mut created) = (None, false);
        match change {
            BatchChange::Status { status: Some(s) } if !hex_core::STATUSES.contains(&s.as_str()) => {
                return Err(StoreError::Other(format!("unknown status {s}")))
            }
            BatchChange::Collection { name, on } => {
                let before = self.collections().len();
                let known = self.collections().iter().any(|c| c == name);
                if !known && !on {
                    return Err(StoreError::Other("unknown collection".into()));
                }
                collection = Some(if known { name.clone() } else { self.create_collection(name)? });
                created = self.collections().len() > before;
            }
            _ => {}
        }
        let mut old = Vec::new();
        for id in tiles.iter().flat_map(|t| &groups[*t]) {
            let u = self.user_state_mut(id)?;
            old.push((
                id.clone(),
                match change {
                    BatchChange::Favorite { on } => Old::Favorite(std::mem::replace(&mut u.favorite, *on)),
                    BatchChange::Hidden { on } => Old::Hidden(std::mem::replace(&mut u.hidden, *on)),
                    BatchChange::Status { status } => {
                        let place = u.play_next;
                        crate::playnext::status_changes(u, status.as_deref());
                        Old::Status(std::mem::replace(&mut u.status, status.clone()), place)
                    }
                    BatchChange::Collection { on, .. } => {
                        let name = collection.as_deref().unwrap_or_default();
                        let was = u.collections.iter().any(|c| c == name);
                        put(&mut u.collections, name, *on);
                        Old::InCollection(was)
                    }
                },
            ));
        }
        let token = self.last_batch.as_ref().map_or(1, |b| b.token + 1);
        let count = tiles.len();
        self.last_batch = Some(Undo { token, count, old, collection, created });
        self.mark_dirty();
        Ok(BatchResult { token, count })
    }

    /// Puts back what the batch `token` changed; returns how many tiles it was. Games that vanished since are skipped.
    pub fn undo_batch(&mut self, token: u64) -> Result<usize, StoreError> {
        // an emptied entry stays behind so that tokens never repeat
        let Some(b) = self.last_batch.as_mut().filter(|b| b.token == token && !b.old.is_empty()) else {
            return Err(StoreError::Other("nothing to undo".into()));
        };
        let (old, count, collection, created) = (std::mem::take(&mut b.old), b.count, b.collection.take(), b.created);
        // a collection deleted meanwhile must not come back as a name on games only
        let live = collection.as_deref().is_some_and(|n| self.collections().iter().any(|c| c == n));
        for (id, v) in old {
            // also a game this very change took out of the view
            let Ok(u) = self.any_user_mut(&id) else { continue };
            match v {
                Old::Favorite(x) => u.favorite = x,
                Old::Hidden(x) => u.hidden = x,
                Old::Status(x, place) => (u.status, u.play_next) = (x, place),
                Old::InCollection(x) => put(&mut u.collections, collection.as_deref().unwrap_or_default(), x && live),
            }
        }
        if let Some(name) = collection.filter(|n| created && !self.collection_used(n)) {
            self.delete_collection(&name)?;
        }
        self.mark_dirty();
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Paths;
    use hex_core::{LauncherInfo, ScannedGame, Source};
    use hex_sources::ScanReport;

    fn report(source: Source, games: &[(&str, &str)]) -> ScanReport {
        let games = games.iter().map(|(id, t)| ScannedGame::new(source, *id, *t, true)).collect();
        ScanReport { source, info: LauncherInfo { installed: true, exe: None }, result: Ok(games) }
    }

    #[test]
    fn batch_applies_to_every_copy_persists_and_undoes_only_its_own_field() {
        let d = std::env::temp_dir().join(format!("hex-test-batch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut st = Store::open(Paths::new(&d)).unwrap();
        st.apply_scan(vec![report(Source::Steam, &[("1", "A"), ("2", "B"), ("3", "C")]), report(Source::Epic, &[("a", "A")])]).unwrap();
        let ids: Vec<String> = ["steam:1", "epic:a", "steam:2", "nope:1"].map(String::from).into();
        st.set_status("steam:2", Some("planned")).unwrap();
        st.flush().unwrap();

        let r = st.apply_batch(&ids, &BatchChange::Status { status: Some("done".into()) }).unwrap();
        assert_eq!(r.count, 2, "two copies are one tile, unknown ids are skipped");
        assert!(st.flush().unwrap() && !st.is_dirty(), "one save");
        assert_eq!(st.game("epic:a").unwrap().status.as_deref(), Some("done"));
        assert_eq!(st.game("steam:3").unwrap().status, None);
        st.set_favorite("steam:2", true).unwrap();
        assert_eq!(st.undo_batch(r.token).unwrap(), 2);
        assert_eq!(st.game("steam:2").unwrap().status.as_deref(), Some("planned"));
        assert_eq!(st.game("steam:1").unwrap().status, None);
        assert!(st.game("steam:2").unwrap().favorite, "a later edit of another field stays");
        assert!(st.undo_batch(r.token).is_err(), "only once");

        // finished games leave "Play next" together and come back to their places together
        st.set_play_next("steam:3", true, None).unwrap();
        st.set_play_next("steam:1", true, Some("steam:3")).unwrap();
        let place = st.tile("steam:1").unwrap().play_next;
        let r = st.apply_batch(&["steam:1".into(), "steam:3".into()], &BatchChange::Status { status: Some("done".into()) }).unwrap();
        assert!(st.play_next().is_empty());
        st.undo_batch(r.token).unwrap();
        assert_eq!((st.play_next(), st.tile("epic:a").unwrap().play_next), (vec!["steam:1".to_string(), "steam:3".into()], place));

        let add = BatchChange::Collection { name: "New  one".into(), on: true };
        let r2 = st.apply_batch(&ids, &add).unwrap();
        assert!(r2.token > r.token && st.undo_batch(r.token).is_err());
        assert_eq!(st.collections(), ["New one".to_string()]);
        drop(st);
        let mut st = Store::open(Paths::new(&d)).unwrap();
        assert_eq!(st.game("epic:a").unwrap().collections, ["New one".to_string()], "saved");
        assert!(st.undo_batch(r2.token).is_err(), "the undo lives in memory only");
        let r = st.apply_batch(&ids[2..], &BatchChange::Collection { name: "New one".into(), on: false }).unwrap();
        st.undo_batch(r.token).unwrap();
        assert_eq!(st.game("steam:2").unwrap().collections, ["New one".to_string()]);
        let r = st.apply_batch(&ids, &BatchChange::Collection { name: "Temp".into(), on: true }).unwrap();
        st.undo_batch(r.token).unwrap();
        assert_eq!(st.collections(), ["New one".to_string()], "a collection the batch created goes with it");
        assert!(st.apply_batch(&ids, &BatchChange::Status { status: Some("bogus".into()) }).is_err());
        assert!(st.apply_batch(&["x:1".into()], &add).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
