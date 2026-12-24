//! Whose picture it is, and whether it may be seen. Pictures follow the rules of their games: those of a hidden game are only on its own
//! page, those of a game behind the PIN (or not allowed to a child) are nowhere, and a child does not see what belongs to no game.
//!
//! The game of a file, best clue first: Steam's app id in the folder, the title in the name, a folder with the name of a game, what was
//! played through Hex at that time.

use super::scan::{self, Dir, Entry, Index, Kind};
use hex_store::{CaptureGame, Sight};
use std::collections::HashMap;

/// A file is written a little after its game was closed: a clip is saved, a replay is cut.
const LATE: i64 = 120;
const EARLY: i64 = 5;

/// What an entry of the index belongs to.
pub const OTHER: i32 = -1;
pub const NEVER: i32 = -2;

#[derive(Default)]
pub struct Games {
    pub list: Vec<CaptureGame>,
    by_title: HashMap<String, usize>,
    by_app: HashMap<u32, usize>,
    /// `(start, end, game)`, by start.
    times: Vec<(i64, i64, usize)>,
    /// What belongs to no game is not shown.
    strict: bool,
}

impl Games {
    pub fn new(list: Vec<CaptureGame>, strict: bool) -> Games {
        let mut g = Games { strict, ..Default::default() };
        for (i, c) in list.iter().enumerate() {
            for t in &c.titles {
                let n = hex_store::normalize_title(t);
                if !n.is_empty() {
                    g.by_title.entry(n).or_insert(i);
                }
            }
            for a in &c.apps {
                g.by_app.entry(*a).or_insert(i);
            }
            g.times.extend(c.sessions.iter().map(|(s, n)| (s - EARLY, s.saturating_add_unsigned(*n).saturating_add(LATE), i)));
        }
        g.times.sort_unstable();
        g.list = list;
        g
    }

    /// The game that was played at `t`; the one started last when there were two.
    pub fn at(&self, t: i64) -> Option<usize> {
        let n = self.times.partition_point(|x| x.0 <= t);
        // sessions hardly overlap, so a few steps back are enough
        self.times[..n].iter().rev().take(8).find(|x| x.1 >= t).map(|x| x.2)
    }

    fn title(&self, t: &str) -> Option<usize> {
        self.by_title.get(&hex_store::normalize_title(t)).copied()
    }

    /// For every entry: an index into `list`, [`OTHER`] or [`NEVER`].
    pub fn resolve(&self, ix: &Index) -> Vec<i32> {
        let dirs: Vec<Option<usize>> = ix.dirs.iter().map(|d| self.of_dir(ix, d)).collect();
        let mut seen: HashMap<&str, Option<usize>> = HashMap::new();
        ix.entries
            .iter()
            .map(|e| match self.of_entry(ix, e, dirs[e.dir], &mut seen) {
                Some(g) if self.list[g].sight == Sight::Veiled => NEVER,
                Some(g) => i32::try_from(g).unwrap_or(OTHER),
                None if self.strict || matches!(ix.roots[ix.dirs[e.dir].root].kind, Kind::Obs | Kind::System) => NEVER,
                None => OTHER,
            })
            .collect()
    }

    fn of_entry<'a>(&self, ix: &Index, e: &'a Entry, dir: Option<usize>, seen: &mut HashMap<&'a str, Option<usize>>) -> Option<usize> {
        let kind = ix.roots[ix.dirs[e.dir].root].kind;
        if matches!(kind, Kind::Steam | Kind::SteamClips) {
            return dir;
        }
        let mut name = "";
        if !matches!(kind, Kind::Obs | Kind::System) {
            name = title_in(kind, scan::uncut(scan::stem(&e.name)));
            if !name.is_empty() {
                if let Some(g) = *seen.entry(name).or_insert_with(|| self.title(name)) {
                    return Some(g);
                }
            }
            if dir.is_some() {
                return dir;
            }
        }
        let g = self.at(e.at)?;
        // a window's title says something else than the game (a browser was in front): only a title that goes on counts, "Hades v1.38".
        // While a hidden game runs nothing is guessed in the other direction: it may be a picture of it.
        let ok = name.is_empty() || kind == Kind::Emulator || self.list[g].sight != Sight::Shown || self.goes_on(g, name);
        ok.then_some(g)
    }

    fn goes_on(&self, g: usize, name: &str) -> bool {
        let n = hex_store::normalize_title(name);
        self.list[g].titles.iter().map(|t| hex_store::normalize_title(t)).any(|t| {
            let (long, short) = if n.len() > t.len() { (&n, &t) } else { (&t, &n) };
            short.chars().count() >= 4 && long.strip_prefix(short.as_str()).is_some_and(|r| r.starts_with(' '))
        })
    }

    fn of_dir(&self, ix: &Index, d: &Dir) -> Option<usize> {
        let root = &ix.roots[d.root];
        match root.kind {
            Kind::Steam | Kind::SteamClips => self.by_app.get(&d.appid?).copied(),
            Kind::Gamebar | Kind::Obs | Kind::System => None,
            _ => {
                // the nearest folder named like a game, below the capture folder
                let mut p = Some(d.path.as_path());
                while let Some(x) = p.filter(|x| *x != root.path) {
                    if let Some(g) = x.file_name().and_then(|n| n.to_str()).and_then(|n| self.title(n)) {
                        return Some(g);
                    }
                    p = x.parent();
                }
                None
            }
        }
    }
}

/// The part of a file name that names the game; empty when there is none.
fn title_in(kind: Kind, stem: &str) -> &str {
    let t = scan::split_stamp(stem).map_or("", |x| x.0);
    if kind != Kind::Emulator {
        return t;
    }
    // `Title-240501-210411` of RetroArch, `Title (USA)`, `Title_SLUS-20312` of PCSX2
    let digits = |s: &str| s.len() == 6 && s.bytes().all(|b| b.is_ascii_digit());
    let short = || {
        let (a, time) = stem.rsplit_once('-')?;
        let (a, day) = a.rsplit_once('-')?;
        (digits(time) && digits(day)).then_some(a)
    };
    let t = if t.is_empty() { short().unwrap_or("") } else { t };
    t.split(['(', '[', '_']).next().unwrap_or("").trim()
}

#[cfg(test)]
mod tests {
    use super::*;
    use scan::Root;

    fn game(id: &str, title: &str, app: Option<u32>, sight: Sight, sessions: &[(i64, u64)]) -> CaptureGame {
        CaptureGame { id: id.into(), titles: vec![title.into()], apps: app.into_iter().collect(), sight, sessions: sessions.to_vec() }
    }

    fn index(files: &[(Kind, &str, Option<u32>, &str, i64)]) -> Index {
        let mut ix = Index::default();
        for (i, (kind, dir, appid, name, at)) in files.iter().enumerate() {
            ix.roots.push(Root { kind: *kind, path: "/r".into() });
            ix.dirs.push(Dir { path: format!("/r{dir}").into(), root: i, appid: *appid });
            ix.entries.push(Entry { dir: i, name: (*name).into(), at: *at, size: 1 });
        }
        assert!(ix.is_sound());
        ix
    }

    #[test]
    fn best_clue_first() {
        let g = Games::new(
            vec![
                game("steam:1", "Hades", Some(1), Sight::Shown, &[(1000, 600)]),
                game("gog:2", "Metroid Prime", None, Sight::Shown, &[(5000, 600)]),
                game("epic:3", "Secret", None, Sight::Hidden, &[(9000, 600)]),
            ],
            false,
        );
        let ix = index(&[
            (Kind::Steam, "/1", Some(1), "a.jpg", 0),
            (Kind::Steam, "/2", Some(2), "a.jpg", 1100), // another Steam game, whatever Hex started then
            (Kind::Gamebar, "", None, "Hades 2024-05-01 10-11-12.png", 0),
            (Kind::Gamebar, "", None, "Hades II 2024-05-01 10-11-12.png", 0),
            (Kind::Gamebar, "", None, "Hades v1.38 2024-05-01 10-11-12.png", 1200),
            (Kind::Gamebar, "", None, "Mail - Browser 2024-05-01 10-11-12.png", 1200),
            (Kind::Amd, "/HADES/best", None, "x.png", 0),
            (Kind::Amd, "", None, "Hades.png", 0),
            (Kind::Emulator, "", None, "Metroid Prime (USA)-240501-210411.png", 0),
            (Kind::Emulator, "/GM8E01", None, "GM8E01_2024-05-01_10-11-12.png", 5300),
            (Kind::System, "", None, "Screenshot (3).png", 1700), // written after the game was closed
            (Kind::System, "", None, "Screenshot (4).png", 1800),
            (Kind::Obs, "", None, "2024-05-01 21-04-11.mp4", 5300),
            (Kind::Gamebar, "", None, "Mail - Browser 2024-05-01 10-11-12.png", 9100), // may show the hidden game
        ]);
        assert_eq!(g.resolve(&ix), [0, OTHER, 0, OTHER, 0, OTHER, 0, OTHER, 1, 1, 0, NEVER, 1, 2]);
    }

    #[test]
    fn a_child_sees_its_own_games_only() {
        let g = Games::new(vec![game("steam:1", "Hades", Some(1), Sight::Shown, &[]), game("steam:2", "Doom", Some(2), Sight::Veiled, &[(1000, 60)])], true);
        let ix = index(&[
            (Kind::Steam, "/1", Some(1), "a.jpg", 0),
            (Kind::Steam, "/2", Some(2), "a.jpg", 0),
            (Kind::Steam, "/3", Some(3), "a.jpg", 0),
            (Kind::Gamebar, "", None, "Doom 2024-05-01 10-11-12.png", 0),
            (Kind::Gamebar, "", None, "Photo 2024-05-01 10-11-12.png", 1010),
        ]);
        assert_eq!(g.resolve(&ix), [0, NEVER, NEVER, NEVER, NEVER]);
    }
}
