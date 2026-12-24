//! Games on a drive that is not connected stay installed, in their place, until somebody can look again.
//!
//! Who says that such a game is still there: the store's own record, which nearly always lies on another drive (the adapters report what
//! it names, `ScannedGame::away` set). Where the record is on the missing drive too (the store's client itself, a Steam library its list
//! has no apps for, EA's and Wargaming's folders), what the library knew last. A game its store's record no longer names was removed
//! and leaves; one whose drive stays away for [`HELD`] counts as not installed. Nothing is ever written to a store's files.

use super::{now_unix, Store};
use hex_core::{ScannedGame, Source};
use hex_platform::drives::{detached_root, is_away, key_within, path_key};
use hex_platform::Os;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// A drive that was not seen for half a year is taken for gone. What the user set for its games stays, as for every removed game.
const HELD: i64 = 180 * 86_400;

fn key(g: &ScannedGame) -> Option<String> {
    g.install_dir.as_deref().map(|d| path_key(Os::current(), d))
}

/// Is the game in this folder (a [`path_key`]) or below it?
fn is_in(g: &ScannedGame, folder: &str) -> bool {
    key(g).is_some_and(|k| key_within(&k, folder))
}

/// The time the drive was missed first, and whether the game still counts as installed.
fn since(old: Option<i64>, now: i64) -> (i64, bool) {
    let t = old.map_or(now, |t| t.min(now));
    (t, now - t <= HELD)
}

/// What a source reports now, joined with what the library knew of it before (`old`: its games that were installed). `no_client`: the
/// store's program was on a drive that is away too, so that the report says nothing.
fn settle(source: Source, old: &[&ScannedGame], games: Vec<ScannedGame>, no_client: bool, away: &dyn Fn(&Path) -> bool, now: i64) -> Vec<ScannedGame> {
    let (missing, here): (Vec<_>, Vec<_>) = games.into_iter().partition(|g| g.away.is_some());
    let mut out: BTreeMap<String, ScannedGame> = here.into_iter().map(|g| (g.native_id.clone(), g)).collect();
    // Steam takes a missing library out of its list, or empties the list: then the list says nothing about a removed game
    let listed: Vec<String> = missing.iter().filter_map(key).collect();
    let says_nothing = |o: &ScannedGame| no_client || (source == Source::Steam && !listed.iter().any(|l| is_in(o, l)));

    let mut held: Vec<ScannedGame> = Vec::new();
    for g in missing {
        let Some(dir) = key(&g) else { continue };
        if g.native_id.is_empty() {
            held.extend(old.iter().filter(|o| is_in(o, &dir)).map(|o| (*o).clone()));
            continue;
        }
        let known = old.iter().find(|o| o.native_id == g.native_id).or_else(|| old.iter().find(|o| key(o).as_ref() == Some(&dir)));
        match known {
            Some(o) => held.push(ScannedGame {
                // the report may only know the library's folder
                install_dir: if is_in(o, &dir) { o.install_dir.clone() } else { g.install_dir },
                size_bytes: g.size_bytes.or(o.size_bytes),
                playtime_secs: g.playtime_secs.max(o.playtime_secs),
                last_played: g.last_played.max(o.last_played),
                installed: true,
                ..(*o).clone()
            }),
            None if g.title.is_empty() => {}
            None => held.push(g),
        }
    }
    held.extend(old.iter().filter(|o| says_nothing(o) && o.install_dir.as_deref().is_some_and(away)).map(|o| (*o).clone()));

    for mut g in held {
        if out.get(&g.native_id).is_some_and(|o| o.installed || o.away.is_some()) {
            continue;
        }
        // not among `here` as installed, but perhaps as a game that was played on this computer once
        if let Some(o) = out.get(&g.native_id) {
            g.playtime_secs = g.playtime_secs.max(o.playtime_secs);
            g.last_played = g.last_played.max(o.last_played);
        }
        let before = old.iter().find(|o| o.native_id == g.native_id).and_then(|o| o.away);
        let (t, installed) = since(before, now);
        (g.away, g.installed) = (Some(t), installed);
        out.insert(g.native_id.clone(), g);
    }
    out.into_values().collect()
}

impl Store {
    fn games_of(&self, source: Source) -> impl Iterator<Item = &ScannedGame> {
        let prefix = format!("{}:", source.as_str());
        self.lib.scanned.range(prefix.clone()..).take_while(move |(id, _)| id.starts_with(&prefix)).map(|(_, g)| g)
    }

    /// The report of a source, with its games on missing drives as the library knows them. `client`: the store's program at the last scan.
    pub(super) fn with_away(&self, source: Source, games: Vec<ScannedGame>, found: bool, client: Option<PathBuf>) -> Vec<ScannedGame> {
        let old: Vec<&ScannedGame> = self.games_of(source).filter(|g| g.installed || g.away.is_some()).collect();
        let no_client = !found && client.is_none_or(|c| is_away(&c));
        settle(source, &old, games, no_client, &is_away, now_unix())
    }

    /// The source could not be read: its games stay as they are, only their drives are looked at. Says whether anything changed.
    pub(super) fn look_for_drives(&mut self, source: Source) -> bool {
        let mut changed = false;
        if source == Source::Emulators {
            return changed;
        }
        let ids: Vec<String> = self.games_of(source).filter(|g| g.installed || g.away.is_some()).map(ScannedGame::id).collect();
        for id in ids {
            let Some(g) = self.lib.scanned.get_mut(&id) else { continue };
            let state = if g.install_dir.as_deref().is_some_and(is_away) {
                let (t, installed) = since(g.away, now_unix());
                (Some(t), installed)
            } else {
                (None, true)
            };
            changed |= state != (g.away, g.installed);
            (g.away, g.installed) = state;
        }
        changed
    }

    /// A publisher's client also lists the copies bought on Steam or Epic. Their adapters see that in the game's folder; with the drive
    /// away only the same folder in both reports tells.
    pub(super) fn drop_second_reports(&mut self) {
        const PUBLISHERS: [Source; 11] = [
            Source::Ea,
            Source::Ubisoft,
            Source::Rockstar,
            Source::VkPlay,
            Source::Wargaming,
            Source::Lesta,
            Source::Hoyoplay,
            Source::Humble,
            Source::Indiegala,
            Source::Gamejolt,
            Source::Legacy,
        ];
        let away = |s: &'static [Source]| s.iter().flat_map(|s| self.games_of(*s)).filter(|g| g.away.is_some());
        let stores: BTreeSet<String> = away(&[Source::Steam, Source::Epic]).filter_map(key).collect();
        let second: Vec<String> = away(&PUBLISHERS).filter(|g| key(g).is_some_and(|k| stores.contains(&k))).map(ScannedGame::id).collect();
        for id in second {
            self.lib.scanned.remove(&id);
        }
    }

    /// The missing drives and shares with games on them. A share that answers again is no new drive to the system: somebody has to ask.
    pub fn away_roots(&self) -> Vec<PathBuf> {
        let dirs = self.lib.scanned.values().filter(|g| g.away.is_some()).filter_map(|g| g.install_dir.as_deref());
        let roots: BTreeSet<PathBuf> = dirs.filter_map(|d| detached_root(Os::current(), d)).collect();
        roots.into_iter().collect()
    }
}

#[cfg(test)]
#[path = "away_tests.rs"]
mod tests;
