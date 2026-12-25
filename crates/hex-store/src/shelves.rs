//! Favourites, hidden games and collections taken over from Steam's own library (`hex_platform::steam::collections` reads them). It only
//! adds: nothing is ever switched off or removed, and a second time brings only what is new there.
use crate::store::{collection_name, MAX_COLLECTIONS, MAX_COLLECTION_NAME};
use crate::{Store, StoreError};
use hex_platform::steam::collections::SteamShelves;
use serde::Serialize;
use std::collections::{BTreeSet, HashMap};

/// What taking the shelves over would add, in tiles of the library.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShelvesPreview {
    pub favorites: usize,
    pub hidden: usize,
    pub collections: Vec<ShelfPreview>,
    /// Games of these shelves that the library does not have.
    pub left_out: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShelfPreview {
    pub name: String,
    pub games: usize,
    /// Steam fills it by a rule, only the games added by hand are known.
    pub partly: bool,
}

/// What was added.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Taken {
    pub favorites: usize,
    pub hidden: usize,
    pub collections: usize,
    /// Tiles that got anything.
    pub games: usize,
}

struct List {
    name: String,
    partly: bool,
    tiles: Vec<usize>,
}

/// Tiles by their place in `groups`, only those where something changes.
#[derive(Default)]
struct Plan {
    groups: Vec<Vec<String>>,
    favorites: Vec<usize>,
    hidden: Vec<usize>,
    lists: Vec<List>,
    left_out: usize,
}

/// What was off before, per copy: exactly this is switched off again.
enum Was {
    Favorite,
    Hidden,
    InCollection(String),
}

pub(crate) struct ShelvesUndo {
    off: Vec<(String, Was)>,
    created: Vec<String>,
    games: usize,
}

fn low(s: &str) -> String {
    s.to_lowercase()
}

impl Store {
    fn plan_shelves(&self, s: &SteamShelves) -> Plan {
        let tiles = self.tiles_whatever_the_view();
        let groups: Vec<Vec<String>> = tiles.iter().map(|t| t.iter().map(|g| g.id.clone()).collect()).collect();
        let index: HashMap<&str, usize> = groups.iter().enumerate().flat_map(|(i, g)| g.iter().map(move |id| (id.as_str(), i))).collect();
        let mut out: BTreeSet<u32> = BTreeSet::new();
        let mut of = |ids: &[u32]| -> BTreeSet<usize> {
            let mut found = BTreeSet::new();
            for id in ids {
                match index.get(format!("steam:{id}").as_str()) {
                    Some(i) => drop(found.insert(*i)),
                    None => drop(out.insert(*id)),
                }
            }
            found
        };
        let favorites = of(&s.favorite).into_iter().filter(|i| !tiles[*i].iter().any(|g| g.favorite)).collect();
        let hidden = of(&s.hidden).into_iter().filter(|i| !tiles[*i].iter().all(|g| g.hidden)).collect();

        let smart: Vec<String> = self.smart_collections().iter().map(|c| low(&c.name)).collect();
        let mut lists: Vec<List> = Vec::new();
        for l in &s.lists {
            let found = of(&l.ids);
            let Ok(mut name) = collection_name(&l.name) else { continue };
            if smart.contains(&low(&name)) {
                // a smart collection fills itself: a list of the same name stands beside it
                const MARK: &str = " (Steam)";
                let short: String = name.chars().take(MAX_COLLECTION_NAME - MARK.len()).collect();
                name = short.trim_end().to_string() + MARK;
                if smart.contains(&low(&name)) {
                    continue;
                }
            }
            if let Some(own) = self.collections().iter().find(|c| low(c) == low(&name)) {
                name = own.clone();
            }
            match lists.iter_mut().find(|x| low(&x.name) == low(&name)) {
                Some(same) => {
                    same.partly |= l.partly;
                    same.tiles.extend(found);
                    same.tiles.sort_unstable();
                    same.tiles.dedup();
                }
                None => lists.push(List { name, partly: l.partly, tiles: found.into_iter().collect() }),
            }
        }
        for l in &mut lists {
            l.tiles.retain(|i| !tiles[*i].iter().any(|g| g.collections.contains(&l.name)));
        }
        let mut room = MAX_COLLECTIONS.saturating_sub(self.collections().len());
        lists.retain(|l| {
            if l.tiles.is_empty() {
                return false;
            }
            if self.collections().contains(&l.name) {
                return true;
            }
            let fits = room > 0;
            room = room.saturating_sub(1);
            fits
        });
        drop(index);
        Plan { groups, favorites, hidden, lists, left_out: out.len() }
    }

    pub fn shelves_preview(&self, s: &SteamShelves) -> ShelvesPreview {
        let p = self.plan_shelves(s);
        let collections = p.lists.into_iter().map(|l| ShelfPreview { name: l.name, games: l.tiles.len(), partly: l.partly }).collect();
        ShelvesPreview { favorites: p.favorites.len(), hidden: p.hidden.len(), collections, left_out: p.left_out }
    }

    /// Adds what [`Store::shelves_preview`] names, to every copy of each game.
    pub fn take_shelves(&mut self, s: &SteamShelves) -> Result<Taken, StoreError> {
        let p = self.plan_shelves(s);
        let mut undo = ShelvesUndo { off: Vec::new(), created: Vec::new(), games: 0 };
        let mut touched: BTreeSet<usize> = BTreeSet::new();
        let copies = |tiles: &[usize]| tiles.iter().flat_map(|i| p.groups[*i].iter()).cloned().collect::<Vec<_>>();
        for l in &p.lists {
            let before = self.collections().len();
            let name = self.create_collection(&l.name)?;
            if self.collections().len() > before {
                undo.created.push(name.clone());
            }
            for id in copies(&l.tiles) {
                let u = self.any_user_mut(&id)?;
                if !u.collections.contains(&name) {
                    u.collections.push(name.clone());
                    undo.off.push((id, Was::InCollection(name.clone())));
                }
            }
            touched.extend(&l.tiles);
        }
        for id in copies(&p.favorites) {
            if !std::mem::replace(&mut self.any_user_mut(&id)?.favorite, true) {
                undo.off.push((id, Was::Favorite));
            }
        }
        for id in copies(&p.hidden) {
            if !std::mem::replace(&mut self.any_user_mut(&id)?.hidden, true) {
                undo.off.push((id, Was::Hidden));
            }
        }
        touched.extend(p.favorites.iter().chain(&p.hidden));
        let done = Taken { favorites: p.favorites.len(), hidden: p.hidden.len(), collections: p.lists.len(), games: touched.len() };
        if done.games > 0 {
            undo.games = done.games;
            self.last_shelves = Some(undo);
            self.mark_dirty();
        }
        Ok(done)
    }

    /// Takes back what the last [`Store::take_shelves`] added, and only that; returns how many games it was.
    pub fn undo_shelves(&mut self) -> Result<usize, StoreError> {
        let Some(undo) = self.last_shelves.take() else { return Err(StoreError::Other("nothing to undo".into())) };
        for (id, was) in undo.off {
            let Ok(u) = self.any_user_mut(&id) else { continue };
            match was {
                Was::Favorite => u.favorite = false,
                Was::Hidden => u.hidden = false,
                Was::InCollection(name) => u.collections.retain(|c| *c != name),
            }
        }
        for name in undo.created {
            // somebody may have put a game of their own into it meanwhile
            if !self.collection_used(&name) {
                self.delete_collection(&name)?;
            }
        }
        self.mark_dirty();
        Ok(undo.games)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Paths;
    use hex_core::{LauncherInfo, ScannedGame, Source};
    use hex_platform::steam::collections::Shelf;
    use hex_sources::ScanReport;

    fn store(name: &str) -> (Store, std::path::PathBuf) {
        let d = std::env::temp_dir().join(format!("hex-test-shelves-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut st = Store::open(Paths::new(&d)).unwrap();
        let report = |source: Source, games: &[(&str, &str)]| ScanReport {
            source,
            info: LauncherInfo { installed: true, exe: None },
            result: Ok(games.iter().map(|(id, t)| ScannedGame::new(source, *id, *t, true)).collect()),
        };
        st.apply_scan(vec![report(Source::Steam, &[("1", "A"), ("2", "B"), ("3", "C"), ("4", "D")]), report(Source::Epic, &[("a", "A")])]).unwrap();
        (st, d)
    }
    fn list(name: &str, ids: &[u32]) -> Shelf {
        Shelf { name: name.into(), ids: ids.into(), partly: false }
    }
    type Marks = Vec<(String, bool, bool, Vec<String>)>;
    fn marks(st: &Store) -> (Marks, Vec<String>) {
        (st.every_copy().into_iter().map(|g| (g.id, g.favorite, g.hidden, g.collections)).collect(), st.collections().to_vec())
    }

    #[test]
    fn shelves_are_added_once_to_all_copies_and_taken_back_exactly() {
        let (mut st, d) = store("take");
        st.set_favorite("steam:2", true).unwrap();
        st.create_collection("Co-op").unwrap();
        st.set_in_collection("steam:3", "Co-op", true).unwrap();
        st.set_status("steam:4", Some("done")).unwrap();
        let before = marks(&st);
        let shelves = SteamShelves {
            favorite: vec![1, 2, 99],
            hidden: vec![4, 98],
            lists: vec![list("co-OP", &[2, 3]), list("Rogue", &[1, 99]), list("Nothing of mine", &[97]), list("Empty", &[])],
        };
        let p = st.shelves_preview(&shelves);
        let shelf = |name: &str, games| ShelfPreview { name: name.into(), games, partly: false };
        assert_eq!((p.favorites, p.hidden, p.left_out), (1, 1, 3));
        assert_eq!(p.collections, [shelf("Co-op", 1), shelf("Rogue", 1)], "what is there already is not counted, and nothing empty is made");
        assert_eq!(marks(&st), before, "looking changes nothing");

        let t = st.take_shelves(&shelves).unwrap();
        assert_eq!(t, Taken { favorites: 1, hidden: 1, collections: 2, games: 3 });
        assert!(st.flush().unwrap() && !st.is_dirty(), "one save");
        assert!(st.any_game("epic:a").unwrap().favorite, "every copy of the tile");
        assert_eq!(st.any_game("steam:2").unwrap().collections, ["Co-op"]);
        assert_eq!(st.collections(), ["Co-op", "Rogue"]);
        assert_eq!(st.shelves_preview(&shelves), ShelvesPreview { left_out: 3, ..Default::default() });
        assert_eq!(st.take_shelves(&shelves).unwrap(), Taken::default(), "the second press changes nothing");
        assert!(!st.is_dirty());

        assert_eq!(st.undo_shelves().unwrap(), 3, "the empty second press is not what is undone");
        assert_eq!(marks(&st), before);
        assert_eq!(st.any_game("steam:4").unwrap().status.as_deref(), Some("done"));
        assert!(st.undo_shelves().is_err(), "only once");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_smart_collection_of_the_same_name_keeps_it() {
        let (mut st, d) = store("smart");
        st.save_smart_collection(None, "Short", Default::default()).unwrap();
        let long = "n".repeat(40);
        st.save_smart_collection(None, &long, Default::default()).unwrap();
        let shelves = SteamShelves { lists: vec![list("short", &[1]), list(&long, &[2]), Shelf { partly: true, ..list("SHORT", &[2]) }], ..Default::default() };
        let names: Vec<_> = st.shelves_preview(&shelves).collections.into_iter().map(|c| (c.name, c.games, c.partly)).collect();
        assert_eq!(names, [("short (Steam)".to_string(), 2, true), (format!("{} (Steam)", "n".repeat(32)), 1, false)]);
        st.take_shelves(&shelves).unwrap();
        assert_eq!(st.any_game("steam:1").unwrap().collections, ["short (Steam)"]);
        assert_eq!(st.shelves_preview(&shelves), ShelvesPreview::default());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn hidden_games_out_of_sight_are_no_hindrance_and_the_limit_of_collections_holds() {
        let (mut st, d) = store("view");
        st.set_hidden("steam:3", true).unwrap();
        st.set_view(crate::View::NoHidden);
        let shelves = SteamShelves { hidden: vec![1, 3], lists: vec![list("Both", &[1, 3])], ..Default::default() };
        assert_eq!(st.take_shelves(&shelves).unwrap(), Taken { hidden: 1, collections: 1, games: 2, ..Default::default() });
        st.undo_shelves().unwrap();
        assert!(st.game("steam:1").is_some() && st.game("steam:3").is_none());
        for i in 1..MAX_COLLECTIONS {
            st.create_collection(&format!("c{i}")).unwrap();
        }
        let many = SteamShelves { lists: vec![list("x", &[1]), list("y", &[1]), list("c1", &[1])], ..Default::default() };
        let names: Vec<_> = st.shelves_preview(&many).collections.into_iter().map(|c| c.name).collect();
        assert_eq!(names, ["x", "c1"]);
        assert_eq!(st.take_shelves(&many).unwrap().collections, 2);
        let _ = std::fs::remove_dir_all(&d);
    }
}
