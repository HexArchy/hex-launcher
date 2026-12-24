//! Which copies of a game share one library tile, and which of them starts.
//!
//! Titles fold copies by themselves ([`crate::normalize_title`]); [`CopyRules`] hold what the user changed about that. The rules
//! name copy ids, never titles, so a store renaming a game changes nothing, and they are kept while a copy is away (uninstalled,
//! signed out, launcher switched off). Joining and choosing write no per-copy user state: undoing them brings back exactly
//! what each copy had, and play time stays with the copy it was played on.

use super::{pref_cmp, Store};
use crate::{normalize_title, StoreError};
use hex_core::{Game, Source};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The parts a join was made of, the main game first. Each side is a set of copy ids that belong together without the join.
type Sides = Vec<BTreeSet<String>>;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CopyRules {
    /// Copies chosen to be the one that starts; the highest number is the newest choice and wins inside a tile.
    preferred: BTreeMap<String, u64>,
    /// Copies shown as a game of their own although the title matches another one.
    split: BTreeSet<String>,
    joined: Vec<Sides>,
}

/// One copy as the "Copies" screen lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CopyInfo {
    pub id: String,
    pub source: Source,
    pub title: String,
    pub installed: bool,
    /// Installed on a drive that is not connected now.
    pub away: bool,
    pub install_dir: Option<std::path::PathBuf>,
    pub size_bytes: Option<u64>,
    pub playtime_secs: u64,
    pub playtime_from: hex_core::PlayedFrom,
    pub last_played: Option<i64>,
    /// Play starts this one.
    pub front: bool,
    /// The user's choice (it is not `front` while it is not installed and another copy is).
    pub preferred: bool,
}

/// A damaged or newer rule list must not cost the user the whole library.
pub(super) fn lenient<'de, D: Deserializer<'de>>(d: D) -> Result<CopyRules, D::Error> {
    Ok(serde_json::from_value(serde_json::Value::deserialize(d)?).unwrap_or_default())
}

fn own_key(id: &str) -> String {
    format!("\u{0}{id}")
}

impl CopyRules {
    pub(super) fn is_empty(&self) -> bool {
        *self == CopyRules::default()
    }

    pub(super) fn is_split(&self, id: &str) -> bool {
        self.split.contains(id)
    }

    /// Whether tiles differ from what the titles alone give.
    pub(super) fn shapes_tiles(&self) -> bool {
        !self.split.is_empty() || !self.joined.is_empty()
    }

    /// Copies with the same key are together without any join.
    fn key(&self, id: &str, title: &str) -> String {
        let n = normalize_title(title);
        if n.is_empty() || self.split.contains(id) || crate::group::own_tile(id) {
            own_key(id)
        } else {
            n
        }
    }

    /// Every title key the joins can tie to `start` (more than needed when copies are split or away, never less).
    pub(super) fn linked_keys(&self, start: String, key_of: impl Fn(&str) -> Option<String>) -> BTreeSet<String> {
        let mut keys = BTreeSet::from([start]);
        let joins: Vec<BTreeSet<String>> = self.joined.iter().map(|j| j.iter().flatten().filter_map(|id| key_of(id)).collect()).collect();
        loop {
            let before = keys.len();
            for j in &joins {
                if !j.is_disjoint(&keys) {
                    keys.extend(j.iter().cloned());
                }
            }
            if keys.len() == before {
                return keys;
            }
        }
    }

    /// Title groups in, tiles out: split copies leave, joined groups become one, each sorted with the copy that starts first.
    pub(super) fn apply(&self, groups: Vec<Vec<Game>>) -> Vec<Vec<Game>> {
        let mut out = groups;
        if self.shapes_tiles() {
            let mut alone = Vec::new();
            for g in &mut out {
                if g.len() > 1 {
                    let (gone, stay) = std::mem::take(g).into_iter().partition(|c| self.split.contains(&c.id));
                    *g = stay;
                    alone.extend(Vec::into_iter(gone).map(|c| vec![c]));
                }
            }
            out.append(&mut alone);
            for sides in &self.joined {
                let member = |g: &Vec<Game>| g.iter().any(|c| sides.iter().any(|s| s.contains(&c.id)));
                let (hit, mut rest): (Vec<_>, Vec<_>) = out.into_iter().partition(member);
                let mut one: Vec<Game> = hit.into_iter().flatten().collect();
                one.sort_by(pref_cmp);
                rest.push(one);
                out = rest;
            }
            out.retain(|g| !g.is_empty());
        }
        for g in &mut out {
            self.put_front(g);
        }
        out
    }

    /// Moves the copy that starts to the front of a sorted tile. A copy that is not installed, or whose drive is not connected, never
    /// hides one that can be played.
    pub(super) fn put_front(&self, g: &mut [Game]) {
        if g.len() < 2 || self.is_empty() {
            return;
        }
        let ready = |c: &Game| (c.installed && !c.away, c.installed);
        let best = g.iter().map(ready).max();
        let pool = || g.iter().enumerate().filter(|(_, c)| Some(ready(c)) == best);
        let chosen = pool().filter_map(|(i, c)| Some((*self.preferred.get(&c.id)?, i))).max().map(|x| x.1);
        // without a choice, a join keeps showing the game it was started from
        let main = || {
            let here = |s: &&BTreeSet<String>| g.iter().any(|c| s.contains(&c.id));
            let side = self.joined.iter().find(|j| j.iter().any(|s| here(&s)))?.iter().find(here)?;
            pool().find(|(_, c)| side.contains(&c.id)).map(|x| x.0)
        };
        if let Some(i) = chosen.or_else(main) {
            g[..=i].rotate_right(1);
        }
    }

    /// Takes a copy out of every join and drops joins that no longer hold anything together.
    fn unlink(&mut self, id: &str) {
        for j in &mut self.joined {
            j.iter_mut().for_each(|s| {
                s.remove(id);
            });
        }
        self.tidy();
    }

    fn tidy(&mut self) {
        self.joined.iter_mut().for_each(|j| j.retain(|s| !s.is_empty()));
        self.joined.retain(|j| j.len() > 1);
    }

    /// The sides of the joins that touch these copies, main game first, with copies that are away.
    pub(super) fn sides_of(&self, ids: &[String]) -> Vec<Vec<String>> {
        let hit = |j: &&Sides| j.iter().any(|s| ids.iter().any(|i| s.contains(i)));
        self.joined.iter().filter(hit).flatten().map(|s| s.iter().cloned().collect()).collect()
    }

    pub(super) fn forget(&mut self, id: &str) {
        self.preferred.remove(id);
        self.split.remove(id);
        self.unlink(id);
    }

    /// Lets new copies of a joined game (bought later, same title) belong to its side, so the join holds when the older ones go.
    fn absorb<'a>(&mut self, all: impl Iterator<Item = (&'a str, &'a str)>) {
        if self.joined.is_empty() {
            return;
        }
        let mut by_key: HashMap<String, Vec<&str>> = HashMap::new();
        let mut key_of: HashMap<&str, String> = HashMap::new();
        for (id, title) in all {
            let k = self.key(id, title);
            by_key.entry(k.clone()).or_default().push(id);
            key_of.insert(id, k);
        }
        for j in &mut self.joined {
            for i in 0..j.len() {
                let keys: BTreeSet<&String> = j[i].iter().filter_map(|id| key_of.get(id.as_str())).collect();
                let new: Vec<&str> = keys.into_iter().flat_map(|k| &by_key[k]).copied().filter(|id| !j.iter().any(|s| s.contains(*id))).collect();
                j[i].extend(new.into_iter().map(str::to_string));
            }
        }
    }

    /// Makes one tile of two.
    fn join(&mut self, a: &[Game], b: &[Game]) {
        let all: Vec<&Game> = a.iter().chain(b).collect();
        let touches = |j: &Sides, g: &[Game]| g.iter().any(|c| j.iter().any(|s| s.contains(&c.id)));
        let joined = self.joined.iter().any(|j| touches(j, a) || touches(j, b));
        let title = normalize_title(&all[0].title);
        // a split taken back: the titles do the rest
        if !joined
            && !title.is_empty()
            && !all.iter().any(|g| crate::group::own_tile(&g.id))
            && all.iter().all(|g| normalize_title(&g.title) == title)
            && all.iter().any(|g| !self.split.contains(&g.id))
        {
            all.iter().for_each(|g| {
                self.split.remove(&g.id);
            });
            return;
        }
        let mut sides: Sides = Vec::new();
        for part in [a, b] {
            let (hit, rest) = std::mem::take(&mut self.joined).into_iter().partition(|j| touches(j, part));
            self.joined = rest;
            sides.extend(Vec::into_iter(hit).flatten());
            let mut own: Vec<(String, BTreeSet<String>)> = Vec::new();
            for g in part.iter().filter(|g| !sides.iter().any(|s| s.contains(&g.id))) {
                let k = self.key(&g.id, &g.title);
                match own.iter_mut().find(|o| o.0 == k) {
                    Some(o) => drop(o.1.insert(g.id.clone())),
                    None => own.push((k, BTreeSet::from([g.id.clone()]))),
                }
            }
            sides.extend(own.into_iter().map(|o| o.1));
        }
        self.joined.push(sides);
        self.tidy();
    }

    /// Takes `id`'s side out of the join that holds this tile; false when no join does (the title alone keeps the copies together).
    fn unjoin(&mut self, id: &str, tile: &[Game]) -> bool {
        let here = |s: &BTreeSet<String>| tile.iter().any(|g| s.contains(&g.id));
        let Some(j) = self.joined.iter_mut().find(|j| j.iter().any(|s| s.contains(id)) && j.iter().filter(|s| here(s)).count() > 1) else { return false };
        j.retain(|s| !s.contains(id));
        self.tidy();
        true
    }
}

impl Store {
    /// The copies of the tile `id` is in, the one that starts first.
    pub fn copy_infos(&self, id: &str) -> Vec<CopyInfo> {
        let all = self.copies(id);
        let rules = &self.lib.copy_rules;
        let chosen = all.iter().filter_map(|g| Some((*rules.preferred.get(&g.id)?, g.id.clone()))).max().map(|x| x.1);
        all.into_iter()
            .enumerate()
            .map(|(i, g)| CopyInfo {
                front: i == 0,
                preferred: chosen.as_deref() == Some(&g.id),
                id: g.id,
                source: g.source,
                title: g.title,
                installed: g.installed,
                away: g.away,
                install_dir: g.install_dir,
                size_bytes: g.size_bytes,
                playtime_secs: g.playtime_secs,
                playtime_from: g.playtime_from,
                last_played: g.last_played,
            })
            .collect()
    }

    /// Makes this copy the one Play starts; `false` forgets every choice made for its tile. Persists.
    pub fn set_preferred_copy(&mut self, id: &str, on: bool) -> Result<(), StoreError> {
        let tile = self.group_ids(id)?;
        let p = &mut self.lib.copy_rules.preferred;
        if on {
            let next = p.values().max().map_or(1, |n| n + 1);
            p.insert(id.to_string(), next);
        } else {
            tile.iter().for_each(|i| {
                p.remove(i);
            });
        }
        self.rules_changed()
    }

    /// Shows a copy as a game of its own. A copy that came in by a join leaves with everything it came with (the join is undone);
    /// one that is here because of its title leaves alone. Persists.
    pub fn separate_copy(&mut self, id: &str) -> Result<(), StoreError> {
        let tile = self.group_of(id).filter(|_| self.known(id)).ok_or_else(|| StoreError::UnknownGame(id.to_string()))?;
        if tile.len() < 2 || !tile.iter().any(|g| g.id == id) {
            return Ok(());
        }
        let undone = self.lib.copy_rules.unjoin(id, &tile) && self.group_ids(id)?.len() < tile.len();
        if !undone {
            self.keep_tile_state(id, &tile);
            self.split_edit(id, &tile);
            self.lib.copy_rules.unlink(id);
            self.lib.copy_rules.split.insert(id.to_string());
        }
        self.rules_changed()
    }

    /// Makes one tile of the games `id` and `other` belong to; without a choice it keeps showing `id`'s. Persists.
    pub fn join_games(&mut self, id: &str, other: &str) -> Result<(), StoreError> {
        let find = |i: &str| self.group_of(i).filter(|g| g.iter().any(|c| c.id == i)).ok_or_else(|| StoreError::UnknownGame(i.to_string()));
        let (a, b) = (find(id)?, find(other)?);
        if a.iter().any(|g| g.id == other) {
            return Ok(());
        }
        self.lib.copy_rules.join(&a, &b);
        if self.lib.copy_rules.sides_of(&[id.to_string()]).is_empty() {
            self.merge_edits(&a, &b);
        }
        self.rules_changed()
    }

    fn rules_changed(&mut self) -> Result<(), StoreError> {
        self.rev += 1;
        self.absorb_new_copies();
        self.write_library()
    }

    /// After a scan or an account sync, before it is saved.
    pub(super) fn absorb_new_copies(&mut self) {
        let mut rules = std::mem::take(&mut self.lib.copy_rules);
        if !rules.joined.is_empty() {
            let all: Vec<(String, String)> = self.all_ids().into_iter().filter_map(|id| Some((id.clone(), self.title_of(id)?))).collect();
            rules.absorb(all.iter().map(|(i, t)| (i.as_str(), t.as_str())));
        }
        self.lib.copy_rules = rules;
        self.spread_edits();
    }

    /// A tile shows a favourite, status, rating, note or collection even when only one copy carries it (the others were bought later). Before copies
    /// with one title part, each gets what the tile showed for that title, so neither half loses it.
    fn keep_tile_state(&mut self, id: &str, tile: &[Game]) {
        let key = |g: &Game| self.lib.copy_rules.key(&g.id, &g.title);
        let Some(mine) = tile.iter().find(|g| g.id == id).map(key) else { return };
        let part: Vec<Game> = tile.iter().filter(|g| key(g) == mine).cloned().collect();
        let shown = super::make_tile(&part);
        let ids: Vec<String> = part.iter().map(|g| g.id.clone()).collect();
        let note = self.note_of(&ids);
        let pins = self.pins_of(&ids);
        for g in &part {
            let same_note = self.lib.user.get(&g.id).and_then(|u| u.note.as_ref()) == note.as_ref();
            let same_pins = self.lib.user.get(&g.id).map_or(pins.is_empty(), |u| u.trophy_pins == pins);
            if !same_note
                || !same_pins
                || (g.favorite, g.hidden, &g.status, g.rating, g.play_next, &g.collections)
                    != (shown.favorite, shown.hidden, &shown.status, shown.rating, shown.play_next, &shown.collections)
            {
                let u = self.lib.user.entry(g.id.clone()).or_default();
                u.favorite = shown.favorite;
                u.hidden = shown.hidden;
                u.status = shown.status.clone();
                u.rating = shown.rating;
                u.play_next = shown.play_next;
                u.note = note.clone();
                u.trophy_pins = pins.clone();
                u.collections = shown.collections.clone();
            }
        }
    }
}

#[cfg(test)]
#[path = "copies_tests.rs"]
mod tests;
