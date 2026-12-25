//! What the user did in the gallery: favourites, and up to when the pictures of a game were looked at. `<profile>/media-marks.json`.

use hex_store::persist;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const MAX_FAVOURITES: usize = 20_000;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Marks {
    /// Full paths.
    pub favourites: BTreeSet<String>,
    /// Game id -> newest picture that was seen.
    pub seen: BTreeMap<String, i64>,
    /// The same for the whole gallery.
    pub seen_all: i64,
}

impl Marks {
    pub fn open(file: &Path) -> Marks {
        persist::read_json_mended::<Marks>(file).ok().and_then(|r| r.0).unwrap_or_default()
    }
    pub fn save(&self, file: &Path) -> Result<(), String> {
        persist::write_json_atomic(file, self).map_err(|e| e.to_string())
    }
    /// False: nothing changed.
    pub fn favourite(&mut self, path: &str, on: bool) -> bool {
        if on {
            self.favourites.len() < MAX_FAVOURITES && self.favourites.insert(path.to_string())
        } else {
            self.favourites.remove(path)
        }
    }
    pub fn see(&mut self, game: Option<&str>, at: i64) -> bool {
        let old = match game {
            Some(id) => self.seen.entry(id.to_string()).or_default(),
            None => &mut self.seen_all,
        };
        let newer = at > *old;
        *old = at.max(*old);
        newer
    }
    /// Pictures newer than this were not looked at.
    pub fn seen(&self, game: &str) -> i64 {
        self.seen.get(game).copied().unwrap_or(0).max(self.seen_all)
    }
}

/// Pictures of the last time the game was played that nobody has looked at. Without a session of Hex there is no "last time": none.
pub fn fresh(times: impl Iterator<Item = i64>, last_start: Option<i64>, seen: i64) -> usize {
    let Some(start) = last_start else { return 0 };
    times.filter(|t| *t >= start && *t > seen).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_and_new_pictures() {
        let d = std::env::temp_dir().join(format!("hex-media-marks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("media-marks.json");
        let mut m = Marks::open(&f);
        assert!(m.favourite("/a.png", true) && !m.favourite("/a.png", true) && m.see(Some("steam:1"), 50) && !m.see(Some("steam:1"), 40));
        m.save(&f).unwrap();
        assert_eq!(Marks::open(&f), m);
        assert_eq!((m.seen("steam:1"), m.seen("steam:2")), (50, 0));
        let shots = [10, 45, 60, 70];
        assert_eq!(fresh(shots.into_iter(), Some(40), m.seen("steam:1")), 2);
        assert_eq!(fresh(shots.into_iter(), Some(40), 0), 3);
        assert_eq!(fresh(shots.into_iter(), None, 0), 0, "never played through Hex");
        m.see(None, 70);
        assert_eq!(fresh(shots.into_iter(), Some(40), m.seen("steam:1")), 0);
        std::fs::write(&f, b"{ broken").unwrap();
        assert_eq!(Marks::open(&f), Marks::default());
        let _ = std::fs::remove_dir_all(&d);
    }
}
