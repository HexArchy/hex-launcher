//! What the gallery of captures needs to know of the library: which game a name or a time belongs to, and whether its pictures may be
//! shown. The answer covers every game, also those the current view leaves out, because their pictures have to be recognised to be kept away.

use super::{fold_key, Store};
use hex_core::Game;
use std::collections::{HashMap, HashSet};

/// May the pictures of a game be shown?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sight {
    Shown,
    /// The user hid the game: its pictures are on its own page, not among everybody's.
    Hidden,
    /// Behind the PIN, or not a game of this child: nowhere.
    Veiled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureGame {
    /// The id of the tile in the library.
    pub id: String,
    /// Every name a store or the user gives it.
    pub titles: Vec<String>,
    /// Its ids in Steam.
    pub apps: Vec<u32>,
    pub sight: Sight,
    /// `(start, seconds)` of what was played through Hex.
    pub sessions: Vec<(i64, u64)>,
}

fn steam_app(id: &str) -> Option<u32> {
    id.strip_prefix("steam:")?.parse().ok()
}

impl Store {
    pub fn capture_games(&self) -> Vec<CaptureGame> {
        let tiles = self.groups();
        let mut taken: HashSet<String> = HashSet::new();
        let mut keys: HashMap<String, usize> = HashMap::new();
        let mut out: Vec<CaptureGame> = Vec::with_capacity(tiles.len());
        for t in &tiles {
            let sight = if t.iter().all(|g| g.hidden) { Sight::Hidden } else { Sight::Shown };
            for g in t {
                taken.insert(g.id.clone());
                keys.entry(fold_key(&g.id, &g.title)).or_insert(out.len());
            }
            out.push(self.capture_game(t, sight));
        }
        for g in self.all_copies_raw().into_iter().filter(|g| !taken.contains(&g.id)) {
            // one more copy of a game that is shown (a switched-off launcher, a copy this child may not start)
            if let Some(n) = keys.get(&fold_key(&g.id, &g.title)) {
                let more = self.capture_game(std::slice::from_ref(&g), out[*n].sight);
                out[*n].apps.extend(more.apps);
                out[*n].sessions.extend(more.sessions);
                continue;
            }
            if self.is_veiled(&g.id) {
                out.push(self.capture_game(std::slice::from_ref(&g), Sight::Veiled));
            } else if g.hidden {
                out.push(self.capture_game(std::slice::from_ref(&g), Sight::Hidden));
            }
        }
        out
    }

    fn capture_game(&self, copies: &[Game], sight: Sight) -> CaptureGame {
        let mut titles: Vec<String> = Vec::new();
        for g in copies {
            for t in [Some(g.title.clone()), self.title_of(&g.id)].into_iter().flatten().filter(|t| !t.is_empty()) {
                if !titles.contains(&t) {
                    titles.push(t);
                }
            }
        }
        CaptureGame {
            id: copies[0].id.clone(),
            titles,
            apps: copies.iter().filter_map(|g| steam_app(&g.id)).collect(),
            sight,
            sessions: copies.iter().filter_map(|g| self.lib.user.get(&g.id)).flat_map(|u| u.sessions.iter().map(|s| (s.start, s.secs))).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{store::View, Paths};
    use hex_core::{ScannedGame, Session, Source};

    #[test]
    fn hidden_and_forbidden_games_are_named_but_marked() {
        let d = std::env::temp_dir().join(format!("hex-test-captures-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut st = Store::open(Paths::new(&d)).unwrap();
        let g = |s, id: &str, t: &str| ScannedGame::new(s, id, t, true);
        let rep = |source, games| hex_sources::ScanReport { source, info: Default::default(), result: Ok(games) };
        st.apply_scan(vec![
            rep(Source::Steam, vec![g(Source::Steam, "1", "Hades"), g(Source::Steam, "2", "Secret Game")]),
            rep(Source::Epic, vec![g(Source::Epic, "h", "HADES")]),
        ])
        .unwrap();
        st.set_hidden("steam:2", true).unwrap();
        st.record_session("epic:h", Session { start: 1000, secs: 600 }).unwrap();
        let see = |st: &Store| {
            let mut v: Vec<_> = st.capture_games().into_iter().map(|g| (g.apps.clone(), g.sight, g.sessions.len())).collect();
            v.sort_by_key(|x| x.0.clone());
            v
        };
        assert_eq!(see(&st), [(vec![1], Sight::Shown, 1), (vec![2], Sight::Hidden, 0)]);
        st.set_view(View::NoHidden);
        assert_eq!(see(&st)[1].1, Sight::Veiled);
        // a child that may play the Epic copy: the Steam copy's pictures are of the same game
        st.set_view(View::Only(["epic:h".to_string()].into()));
        assert_eq!(see(&st), [(vec![1], Sight::Shown, 1), (vec![2], Sight::Veiled, 0)]);
        assert_eq!(st.capture_games()[0].id, "epic:h");
        st.set_view(View::Only(Default::default()));
        assert!(st.capture_games().iter().all(|g| g.sight == Sight::Veiled));
        drop(st);
        let _ = std::fs::remove_dir_all(&d);
    }
}
