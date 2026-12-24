//! Games that were started elsewhere (from their store, a shortcut on the desktop, another launcher) while Hex runs.
//!
//! All it does is read the same list of running programs the launches are followed with, now and then, and look for a program that lies in
//! the install folder of a game of the library. No process is opened, asked or closed. Programs that belong to no game leave no trace:
//! nothing about them is kept, written or shown.
//!
//! In doubt it is no game. Nothing is taken for one when the folder is a shared one, when two different games claim it, when the program
//! is a launcher, a helper, an anti-cheat, an updater or a crash reporter, or (unless the store names it) when it is gone at the next look.
//! Emulators and games in a third-party launcher are left out: their program does not say which game it plays.

use crate::launch::{norm_path, LaunchService, Matcher};
use crate::procs::ProcInfo;
use crate::Store;
use hex_core::{Game, LaunchCmd, Source};
use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

/// Programs that may stand behind many things: a game added by hand never means every one of them.
const GENERAL: &[&str] =
    &["javaw", "explorer", "chrome", "msedge", "firefox", "opera", "brave", "browser", "vivaldi", "love", "nw", "electron", "dosbox", "scummvm", "update"];

/// A game that could be running.
#[derive(Debug)]
struct Known {
    id: String,
    /// All its copies: one of them may be followed already.
    copies: Vec<String>,
    /// The program its store names, as a whole lowercase path.
    main: Option<String>,
    matcher: Matcher,
}

/// Where the games of the library lie.
#[derive(Debug, Default)]
struct Index {
    games: Vec<Known>,
    /// Folder -> its game; `None`: more than one claims it.
    dirs: HashMap<String, Option<usize>>,
    /// Programs of games whose folder is not theirs alone.
    files: HashMap<String, Option<usize>>,
    /// Package name and publisher of Microsoft Store games.
    packages: Vec<(String, String, usize)>,
}

fn general(path: &Path) -> bool {
    let stem = path.file_stem().map_or_else(String::new, |s| s.to_string_lossy().to_lowercase());
    crate::custom::is_interpreter(path) || GENERAL.contains(&stem.as_str())
}

impl Index {
    /// `cmd`: how a Microsoft Store game starts, which names its package.
    fn new(store: &Store, cmd: &dyn Fn(&Game) -> Option<LaunchCmd>) -> Index {
        let mut ix = Index::default();
        for tile in store.whole_tiles() {
            let copies: Vec<String> = tile.iter().map(|g| g.id.clone()).collect();
            let from = ix.games.len();
            for g in tile.iter().filter(|g| g.is_ready()) {
                ix.add(store, g, &copies, from, cmd);
            }
        }
        ix
    }

    fn add(&mut self, store: &Store, g: &Game, copies: &[String], tile: usize, cmd: &dyn Fn(&Game) -> Option<LaunchCmd>) {
        if matches!(g.source, Source::Emulators | Source::Thirdparty) {
            return;
        }
        let Some(dir) = g.install_dir.as_deref() else { return };
        let real = hex_platform::gamefiles::process_path(dir);
        let main = g
            .exe_hint
            .as_deref()
            .map(|h| real.join(h.replace(['\\', '/'], std::path::MAIN_SEPARATOR_STR)))
            .map(|p| norm_path(&p.to_string_lossy()).to_lowercase());
        let own = store.custom_def(&g.id);
        if own.is_some_and(|d| !d.args.is_empty() || general(Path::new(&d.target))) {
            return;
        }
        let command = if g.source == Source::Xbox { cmd(g) } else { None };
        let m = Matcher::for_game(g, &command.unwrap_or_else(|| LaunchCmd::Uri { uri: String::new() })).wary(&g.title);
        let n = self.games.len();
        // two copies of one game in one folder are no contradiction: the better one stands first
        let claim = |map: &mut HashMap<String, Option<usize>>, key: String| {
            map.entry(key).and_modify(|e| *e = e.filter(|old| *old >= tile)).or_insert(Some(n));
        };
        match (m.own_dir().filter(|_| own.is_none()), &main) {
            (Some(d), _) => claim(&mut self.dirs, d.to_string()),
            (None, Some(f)) => claim(&mut self.files, f.clone()),
            (None, None) => {}
        }
        if let Some((name, publisher)) = m.package() {
            self.packages.push((name.clone(), publisher.clone(), n));
        }
        self.games.push(Known { id: g.id.clone(), copies: copies.to_vec(), main, matcher: m });
    }

    fn is_empty(&self) -> bool {
        self.dirs.is_empty() && self.files.is_empty() && self.packages.is_empty()
    }

    /// The game this program is, and whether its store names it as the game's own.
    fn game_of(&self, p: &ProcInfo) -> Option<(&Known, bool)> {
        let img = norm_path(&p.image.as_deref()?.to_string_lossy());
        let low = img.to_lowercase();
        let named = |k: &Known| k.main.as_deref() == Some(low.as_str());
        let k = if let Some(n) = self.files.get(&low) {
            &self.games[(*n)?]
        } else if let Some(n) = parents(&img).find_map(|d| self.dirs.get(d)) {
            // the innermost folder decides, also when it says "nobody knows"
            &self.games[(*n)?]
        } else {
            let mut hits = self.packages.iter().filter(|(name, publisher, _)| in_package(&low, name, publisher));
            let hit = hits.next()?;
            if hits.next().is_some() {
                return None;
            }
            &self.games[hit.2]
        };
        k.matcher.can_be_game(p).then(|| (k, named(k)))
    }
}

/// The folders a path lies in, the innermost first.
fn parents(path: &str) -> impl Iterator<Item = &str> {
    path.char_indices().rev().filter(|(_, c)| *c == std::path::MAIN_SEPARATOR).map(|(i, _)| &path[..i])
}

fn in_package(low: &str, name: &str, publisher: &str) -> bool {
    let folder = low.split_once("\\windowsapps\\").and_then(|(_, rest)| rest.split_once('\\'));
    folder.is_some_and(|(f, _)| f.starts_with(name) && f.ends_with(publisher))
}

/// What a look found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// No game of the library has a folder to look for: the programs were not even listed.
    Rested,
    Nothing,
    /// A program that may be a game: the next look decides.
    Maybe,
}

#[derive(Debug, Default)]
pub struct Watcher {
    index: Index,
    /// The library the index was made of.
    made: Option<u64>,
    /// Programs that may be a game, since the last look.
    maybe: HashMap<u32, String>,
}

impl Watcher {
    /// Is the library another one than at the last look? Then [`Watcher::learn`] is due.
    pub fn is_old(&self, store: &Store) -> bool {
        self.made != Some(store.change_count())
    }

    pub fn learn(&mut self, store: &Store, cmd: &dyn Fn(&Game) -> Option<LaunchCmd>) {
        self.index = Index::new(store, cmd);
        self.made = Some(store.change_count());
    }

    /// Looks once, and hands a game that runs to the launch service.
    pub fn look(&mut self, launch: &LaunchService) -> Look {
        let before = std::mem::take(&mut self.maybe);
        if self.index.is_empty() {
            return Look::Rested;
        }
        let active = launch.active();
        for p in launch.unclaimed() {
            let Some((k, named)) = self.index.game_of(&p) else { continue };
            if k.copies.iter().any(|c| active.contains(c) || launch.is_active(c)) {
                continue;
            }
            if named || before.get(&p.pid) == Some(&k.id) {
                launch.adopt(&k.id, k.matcher.clone());
            } else {
                self.maybe.insert(p.pid, k.id.clone());
            }
        }
        if self.maybe.is_empty() {
            Look::Nothing
        } else {
            Look::Maybe
        }
    }
}

/// How long to rest after a look that took `cost`: a look takes about a three-thousandth of the time at most, whatever the system asks
/// for its list of programs. A program that may be a game is looked at again soon.
pub fn rest(cost: Duration, look: Look) -> Duration {
    if look == Look::Maybe {
        return Duration::from_secs(10);
    }
    (cost * 3000).clamp(Duration::from_secs(30), Duration::from_secs(120))
}

#[cfg(test)]
#[path = "outside_tests.rs"]
mod tests;
