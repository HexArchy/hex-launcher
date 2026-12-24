//! Merging the libraries of several PCs without a server. Pure functions; files and timing are in `hex-app/src/sync.rs`.
//!
//! Every PC keeps a [`Replica`]: the merged state of all PCs ([`Doc`]) and what its own library looked like then ([`View`]).
//! A run is: what changed in the library since the view is written into the doc ([`capture`]), docs of other PCs are merged in
//! ([`Doc::merge`]), and what is new in the doc is put into the library ([`apply`]).
//!
//! The rules, and why they are safe:
//! - Each value (a favourite, a status, one game in one collection...) is a register: last change wins, a tie goes to the larger
//!   device id. A change is always stamped later than the value it replaces, so a clock that is wrong cannot make an edit lose
//!   against the state the user was looking at. Merging is a maximum: order, repetition and old files do not matter.
//! - A deletion is a value too (`null`) and stays, so an old file cannot bring the thing back.
//! - Play time is the union of sessions (known by their start) plus the time that has no session (the larger one). It never
//!   counts a session twice and never goes down.
//! - A space this PC has never told about (it joins, or its Hex just learned the space) is written with the lowest stamp and only where
//!   the others have nothing: an update of Hex never overrules what somebody chose elsewhere.
//! - One game may have another id on another PC (Steam there, GOG here). Ids with the same title are one tile (`syncmore::kin`).
//! - **A new kind of data is a new space, never a new field of [`GameDoc`] or [`Doc`]**: an older Hex carries spaces it does not know
//!   and would drop fields.
//! - A library that is older than the replica (reset, or put back from `.bak`) never counts as "the user deleted all this".

use crate::custom::{is_valid_def, AWAY};
use crate::libdata::{good_id, good_name, insert_custom, is_blank, remove_custom, secret_name, sessions_json, sessions_of, slot, sum, Obj, OWN_WORDS};
use crate::syncmore::{self, More, Pictures, Spaces};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// Stamps after this (year 2200, in ms) are garbage.
const LIMIT: i64 = 7_258_118_400_000;
const DAY: i64 = 86_400;
/// Longer than any session (a compacted log keeps a day in one) and any play time. The merged time never goes down, so one damaged
/// number from another PC would stay on all of them for good.
const MAX_SESSION: u64 = 31 * 86_400;
const MAX_PLAY: u64 = 40 * 366 * 86_400;
/// Characters in one value. The longest one of the user's is a note, 1000 of them; a smart collection has 8 KB of rules.
const MAX_VALUE: usize = 64 * 1024;
/// Written into `library.json` with every run that changed it: tells whether the library is the one the replica knows.
pub const REV: &str = "syncRev";

/// One value: when it was set (ms), by which PC, and to what (`null` = removed).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reg(pub i64, pub String, pub Value);

impl Reg {
    pub(crate) fn newer_than(&self, o: &Reg) -> bool {
        (self.0, &self.1).cmp(&(o.0, &o.1)).then_with(|| self.2.to_string().cmp(&o.2.to_string())).is_gt()
    }
    fn ok(&self) -> bool {
        (0..LIMIT).contains(&self.0) && self.1.len() <= 64 && fits(&self.2, &mut { MAX_VALUE })
    }
}

fn fits(v: &Value, left: &mut usize) -> bool {
    let own = 1 + v.as_str().map_or(0, str::len);
    let Some(rest) = left.checked_sub(own) else { return false };
    *left = rest;
    match v {
        Value::Array(a) => a.iter().all(|x| fits(x, left)),
        Value::Object(o) => o.iter().all(|(k, x)| {
            *left = left.saturating_sub(k.len());
            fits(x, left)
        }),
        _ => true,
    }
}

pub(crate) type Regs = BTreeMap<String, Reg>;

pub(crate) fn merge_regs(a: &mut Regs, b: &Regs) {
    for (k, r) in b {
        if r.ok() && a.get(k).is_none_or(|x| r.newer_than(x)) {
            a.insert(k.clone(), r.clone());
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GameDoc {
    /// `favorite`, `hidden`, `status`, `in:<collection>` and whatever else a `UserState` has.
    f: Regs,
    /// Sessions: start -> seconds.
    s: BTreeMap<i64, u64>,
    /// Seconds outside the sessions (an import).
    b: u64,
    /// Last played.
    l: i64,
}

/// The merged state. A space this version does not know is carried along.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Doc {
    games: BTreeMap<String, GameDoc>,
    pub(crate) spaces: BTreeMap<String, Regs>,
}

const COL: &str = "col";
const SMART: &str = "smart";
const CUSTOM: &str = "custom";
const ART: &str = "art";
/// Fields that belong to a tile, not to one copy of a game: `Store` sets them on all copies, so must a change from elsewhere.
fn of_tile(f: &str) -> bool {
    matches!(f, "favorite" | "hidden" | "status" | "rating" | "note" | "playNext" | "trophyPins") || f.starts_with("in:")
}

impl Doc {
    pub fn merge(&mut self, o: &Doc) {
        for (id, g) in o.games.iter().filter(|(id, _)| good_id(id)) {
            let m = self.games.entry(id.clone()).or_default();
            merge_regs(&mut m.f, &g.f);
            for (start, secs) in g.s.iter().filter(|(t, n)| (0..LIMIT / 1000).contains(*t) && **n <= MAX_SESSION) {
                let e = m.s.entry(*start).or_insert(0);
                *e = (*e).max(*secs);
            }
            if g.b <= MAX_PLAY {
                m.b = m.b.max(g.b);
            }
            if g.l < LIMIT / 1000 {
                m.l = m.l.max(g.l);
            }
        }
        for (name, regs) in &o.spaces {
            merge_regs(self.spaces.entry(name.clone()).or_default(), regs);
        }
    }

    fn reg(&self, space: &str, key: &str) -> Option<&Reg> {
        self.spaces.get(space)?.get(key)
    }
}

/// The collection's name when the game is in it: the collection exists, and the game was put there after it was last deleted.
fn member(cols: Option<&Regs>, key: &str, r: &Reg) -> Option<String> {
    let c = cols?.get(key)?;
    (r.2 == Value::Bool(true) && r.0 > c.2["g"].as_i64().unwrap_or(0)).then(|| c.2["n"].as_str().map(str::to_string)).flatten()
}

/// What a library holds, in the terms of the doc. Only what is set; nothing here is a path.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct View {
    fields: BTreeMap<String, BTreeMap<String, Value>>,
    spaces: Spaces,
    /// Games added by hand on another PC, shown here as not installed. Removing such an entry is about this PC only.
    away: BTreeSet<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Replica {
    pub rev: u64,
    mine: View,
    /// What travels besides the library, as it was here after the last run (see [`More`]).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    more: Spaces,
    pub doc: Doc,
    #[serde(skip_serializing_if = "Option::is_none")]
    before: Option<Box<Before>>,
}

/// What the last change of the library started from, in case the library could not be written.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Before {
    lib_rev: u64,
    /// `None`: this PC was joining.
    replica: Option<Replica>,
}

impl Replica {
    /// What is really here after the run: a value this version did not take is no edit of the user.
    pub fn settle(&mut self, more: &More) {
        for (space, vals) in more.facts(&self.doc) {
            self.more.insert(space, vals);
        }
    }
}

pub fn is_path(s: &str) -> bool {
    s.contains(":\\") || s.contains(":/") && !s.contains("://") || s.starts_with(['/', '\\'])
}

fn looks_like_path(v: &Value) -> bool {
    match v {
        Value::String(s) => is_path(s),
        Value::Array(a) => a.iter().any(looks_like_path),
        Value::Object(o) => o.values().any(looks_like_path),
        _ => false,
    }
}

pub(crate) fn strings(v: Option<&Value>) -> impl Iterator<Item = &str> {
    v.and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str)
}

fn view(lib: &Value) -> View {
    let mut out = View::default();
    let entries = |k: &str| lib.get(k).and_then(Value::as_object).into_iter().flatten();
    for (id, u) in entries("user") {
        let Some(u) = u.as_object().filter(|_| good_id(id)) else { continue };
        let f = out.fields.entry(id.clone()).or_default();
        for (k, v) in u {
            let own = matches!(k.as_str(), "playtimeSecs" | "sessions" | "lastPlayed" | "collections");
            if !own && !is_blank(v) && !k.starts_with("in:") && !secret_name(k) && (k == OWN_WORDS || !looks_like_path(v)) {
                f.insert(k.clone(), v.clone());
            }
        }
        for n in strings(u.get("collections")) {
            f.insert(format!("in:{}", n.to_lowercase()), true.into());
        }
    }
    out.spaces.insert(COL.into(), strings(lib.get("collections")).filter(|n| good_name(n)).map(|n| (n.to_lowercase(), n.into())).collect());
    // no block: this version of Hex, or this library, does not know smart collections. That says nothing about the others'.
    if let Some(items) = lib["smartCollections"]["items"].as_array() {
        out.spaces.insert(SMART.into(), items.iter().filter_map(|x| Some((x["id"].as_str()?.to_string(), x.clone()))).collect());
    }
    out.spaces.insert(ART.into(), entries("artLinks").map(|(k, v)| (k.clone(), v.clone())).collect());
    let mut custom = BTreeMap::new();
    for (id, d) in entries("custom") {
        let target = d["target"].as_str().unwrap_or_default();
        let named = &lib["userEdits"][id]["title"];
        let title = if named.is_string() { named } else { &lib["scanned"][id]["title"] };
        if d["kind"] == "uri" {
            custom.insert(id.clone(), json!({ "title": title, "uri": target }));
        } else {
            custom.insert(id.clone(), json!({ "title": title, "exe": target.rsplit(['\\', '/']).next() }));
        }
        if target.starts_with(AWAY) {
            out.away.insert(id.clone());
        }
    }
    out.spaces.insert(CUSTOM.into(), custom);
    out.spaces.extend(syncmore::view(lib));
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Trust {
    /// The library follows from the replica: every difference is the user's doing.
    Known,
    /// This PC joins: its library adds to the others', and a thing deleted elsewhere long ago is not taken from it.
    New,
    /// The library was reset or put back from an older copy: it only fills gaps.
    Old,
}

/// Who writes, when, and how far the library is trusted.
#[derive(Clone, Copy)]
pub(crate) struct By<'a> {
    pub how: Trust,
    pub dev: &'a str,
    pub now: i64,
}

/// One value of the library against the doc. `was`: its value at the last run. `above`: the stamp has to be later than this.
pub(crate) fn note(regs: &mut Regs, key: &str, was: Option<&Value>, is: Option<&Value>, by: By, above: i64, same: impl Fn(&Reg, &Value) -> bool) {
    let old = regs.get(key);
    let is = is.unwrap_or(&Value::Null);
    if was.unwrap_or(&Value::Null) == is || old.is_some_and(|r| same(r, is)) || (old.is_none() && is.is_null()) {
        return;
    }
    let after = old.map_or(0, |r| r.0).max(above).saturating_add(1).min(LIMIT - 1);
    let t = match by.how {
        Trust::Known => after.max(by.now.clamp(1, LIMIT - 1)),
        Trust::New if old.is_none_or(|r| r.2.is_null()) => after,
        Trust::Old if old.is_none() => after,
        _ => return,
    };
    regs.insert(key.to_string(), Reg(t, by.dev.to_string(), is.clone()));
}

/// The spaces of the library that this replica knows, or (`fresh`) those it has never told about.
fn capture_spaces(doc: &mut Doc, mine: &View, is: &View, by: By, fresh: bool) {
    let none = BTreeMap::new();
    for (space, vals) in is.spaces.iter().filter(|(s, _)| mine.spaces.contains_key(*s) != fresh) {
        if syncmore::capture(doc, space, mine.spaces.get(space).unwrap_or(&none), vals, by) {
            continue;
        }
        let was = mine.spaces.get(space).unwrap_or(&none);
        let regs = doc.spaces.entry(space.clone()).or_default();
        for key in vals.keys().chain(was.keys()).collect::<BTreeSet<_>>() {
            if vals.get(key).is_none() && mine.away.contains(key) {
                continue;
            }
            if space == COL {
                let before = regs.get(key).cloned();
                note(regs, key, was.get(key), vals.get(key), by, 0, |r, v| r.2["n"] == *v);
                // a new collection remembers when the old one with this name was deleted, or last got a game: those do not come back
                if let Some(r) = regs.get_mut(key).filter(|r| r.2.is_string()) {
                    let field = format!("in:{key}");
                    let g = before.map_or(0, |b| match b.2["g"].as_i64() {
                        Some(g) => g,
                        None => doc.games.values().filter_map(|x| x.f.get(&field)).map(|x| x.0).fold(b.0, i64::max),
                    });
                    r.2 = json!({ "n": r.2, "g": g });
                }
            } else {
                note(regs, key, was.get(key), vals.get(key), by, 0, |r, v| r.2 == *v);
            }
        }
    }
}

fn capture(doc: &mut Doc, mine: &View, is: &View, lib: &Value, by: By) {
    let none = BTreeMap::new();
    let cols = doc.spaces.get(COL);
    for (id, vals) in &is.fields {
        let was = mine.fields.get(id).unwrap_or(&none);
        let g = doc.games.entry(id.clone()).or_default();
        for key in vals.keys().chain(was.keys()).collect::<BTreeSet<_>>() {
            // "in the collection" from before the collection was deleted is not the same as being in the new one
            let col = key.strip_prefix("in:");
            let same = |r: &Reg, v: &Value| r.2 == *v && (v.is_null() || col.is_none_or(|c| member(cols, c, r).is_some()));
            // so it has to be stamped after that deletion, which a faster clock may have dated in our future
            let deleted = col.and_then(|c| cols?.get(c)?.2["g"].as_i64()).filter(|_| by.how != Trust::Old).unwrap_or(0);
            note(&mut g.f, key, was.get(key), vals.get(key), by, deleted, same);
        }
    }
    // Play time. A start that is known is never looked at again: a long log is compacted by merging a day into its first session.
    for (id, u) in lib["user"].as_object().into_iter().flatten().filter_map(|(id, u)| Some((id, u.as_object()?))) {
        let total = u.get("playtimeSecs").and_then(Value::as_u64).unwrap_or(0);
        let sessions = sessions_of(u);
        let last = u.get("lastPlayed").and_then(Value::as_i64).filter(|t| *t <= by.now / 1000 + DAY).unwrap_or(0);
        if !good_id(id) || (total == 0 && sessions.is_empty() && last == 0) {
            continue;
        }
        let g = doc.games.entry(id.clone()).or_default();
        for (start, secs) in &sessions {
            g.s.entry(*start).or_insert(*secs);
        }
        g.b = g.b.max(total.saturating_sub(sum(&g.s)));
        g.l = g.l.max(last);
    }
    doc.games.retain(|_, g| *g != GameDoc::default());
}

/// Puts what `new` has over `old` into the library. `all`: the whole doc, not only the difference.
fn apply(lib: &mut Value, old: &Doc, new: &mut Doc, groups: &[Vec<String>], all: bool, now: i64, pics: &Pictures) {
    let groups = &syncmore::kin(lib, new, groups);
    // a tile is one game: the newest value of any of its copies is the value of all
    for ids in groups {
        let mut best = Regs::new();
        for id in ids {
            if let Some(g) = new.games.get(id) {
                merge_regs(&mut best, &g.f.iter().filter(|(k, _)| of_tile(k)).map(|(k, r)| (k.clone(), r.clone())).collect());
            }
        }
        for id in ids.iter().filter(|_| !best.is_empty()) {
            merge_regs(&mut new.games.entry(id.clone()).or_default().f, &best);
        }
    }
    let Some(top) = lib.as_object_mut() else { return };
    let changed = |space: &str| -> Vec<(String, Value)> {
        let regs = new.spaces.get(space).into_iter().flatten();
        regs.filter(|(k, r)| all || old.reg(space, k) != Some(*r)).map(|(k, r)| (k.clone(), r.2.clone())).collect()
    };

    let mut added = BTreeSet::new();
    for (id, v) in changed(CUSTOM) {
        let here = top.get("custom").and_then(|c| c.get(&id)).cloned();
        if v.is_null() {
            // a file on this PC is this PC's business: only links and entries without a file go
            if here.is_some_and(|d| d["kind"] == "uri" || d["target"].as_str().is_some_and(|t| t.starts_with(AWAY))) {
                remove_custom(top, &id);
            }
            continue;
        }
        let title = v["title"].as_str().unwrap_or_default();
        if !id.starts_with("custom:") || !good_id(&id) || !syncmore::good_title(title) {
            continue;
        }
        if here.is_some() {
            rename_custom(top, &id, title);
            continue;
        }
        let def = match (v["uri"].as_str(), v["exe"].as_str()) {
            (Some(u), _) => json!({ "kind": "uri", "target": u }),
            (_, Some(e)) if !e.contains(['\\', '/']) => json!({ "kind": "exe", "target": format!("{AWAY}/{e}") }),
            _ => continue,
        };
        if is_valid_def(&def) {
            insert_custom(top, &id, title, def);
            added.insert(id);
        }
    }

    let cols = changed(COL);
    if !cols.is_empty() {
        let mut names: Vec<String> = strings(top.get("collections")).map(str::to_string).collect();
        for (key, v) in &cols {
            let at = names.iter().position(|n| n.to_lowercase() == *key);
            match (v["n"].as_str().filter(|n| good_name(n) && n.to_lowercase() == *key), at) {
                (Some(n), Some(i)) => names[i] = n.to_string(),
                (Some(n), None) => names.push(n.to_string()),
                (None, Some(i)) if v.is_null() => drop(names.remove(i)),
                _ => {}
            }
        }
        top.insert("collections".into(), json!(names));
    }

    let smart = changed(SMART);
    if !smart.is_empty() {
        let v = top.entry("smartCollections").or_insert(Value::Null);
        if v.is_null() {
            *v = json!({ "version": 1, "items": [] });
        }
        // another shape belongs to a newer version: left alone
        if let Some(items) = v.get_mut("items").and_then(Value::as_array_mut) {
            for (id, v) in smart {
                let at = items.iter().position(|x| x["id"] == *id);
                match (v["id"] == *id, at) {
                    (true, Some(i)) => items[i] = v,
                    (true, None) => items.push(v),
                    (false, Some(i)) if v.is_null() => drop(items.remove(i)),
                    _ => {}
                }
            }
        }
    }

    for (id, v) in changed(ART) {
        let app = v.as_u64().filter(|n| *n <= u64::from(u32::MAX));
        if !good_id(&id) || (app.is_none() && !v.is_null()) || slot(top, "artLinks").get(&id).and_then(Value::as_u64) == app {
            continue;
        }
        match app {
            Some(n) => drop(slot(top, "artLinks").insert(id.clone(), n.into())),
            None => drop(slot(top, "artLinks").remove(&id)),
        }
        slot(top, "art").remove(&id);
    }

    syncmore::apply(top, old, new, all, pics);

    for (id, g) in &new.games {
        let before = if all || added.contains(id) { None } else { old.games.get(id) };
        if (before == Some(g) && cols.is_empty()) || !good_id(id) {
            continue;
        }
        // the state of a game added by hand goes with the game
        if id.starts_with("custom:") && !slot(top, "custom").contains_key(id) {
            continue;
        }
        let had = slot(top, "user").get(id).and_then(Value::as_object).cloned();
        let mut u = had.clone().unwrap_or_default();
        apply_fields(&mut u, before, g, new);
        apply_play(&mut u, before, g, now);
        let ok = serde_json::from_value::<hex_core::UserState>(Value::Object(u.clone())).is_ok();
        if ok && had.as_ref() != Some(&u) && (had.is_some() || u.values().any(|v| !is_blank(v))) {
            slot(top, "user").insert(id.clone(), Value::Object(u));
        }
    }
}

/// Another PC renamed a game added by hand. The name is an edit (see `useredits`): the title it was added with still groups it.
fn rename_custom(top: &mut Obj, id: &str, title: &str) {
    let own = top.get("scanned").is_some_and(|s| s[id]["title"] == title);
    let edits = slot(top, "userEdits");
    let now = edits.get(id).cloned().unwrap_or_else(|| json!({}));
    if now["title"] == title || (own && now["title"].is_null()) {
        return;
    }
    let n = now["n"].as_u64();
    let next = edits.values().filter_map(|e| e["n"].as_u64()).max().unwrap_or(0) + 1;
    // copies with the same number share one edit
    let mut ids: Vec<String> = edits.iter().filter(|(_, e)| n.is_some() && e["n"].as_u64() == n).map(|(i, _)| i.clone()).collect();
    if ids.is_empty() {
        ids.push(id.to_string());
    }
    for i in ids {
        let e = slot(edits, &i);
        e.insert("n".into(), next.into());
        if own {
            e.remove("title");
        } else {
            e.insert("title".into(), title.into());
        }
        if e.len() == 1 {
            edits.remove(&i);
        }
    }
}

fn apply_fields(u: &mut Obj, before: Option<&GameDoc>, g: &GameDoc, doc: &Doc) {
    let mut names: Vec<String> = strings(u.get("collections")).map(str::to_string).collect();
    let had = names.clone();
    for (k, r) in &g.f {
        if let Some(key) = k.strip_prefix("in:") {
            let at = names.iter().position(|n| n.to_lowercase() == key);
            match (member(doc.spaces.get(COL), key, r), at) {
                (Some(n), Some(i)) => names[i] = n,
                (Some(n), None) => names.push(n),
                (None, Some(i)) => drop(names.remove(i)),
                (None, None) => {}
            }
        } else if before.and_then(|b| b.f.get(k)) != Some(r)
            && !secret_name(k)
            && !matches!(k.as_str(), "playtimeSecs" | "sessions" | "lastPlayed" | "collections")
        {
            // a value this version cannot read is not taken: it would be lost on the next save, and that would look like a deletion
            let old = u.insert(k.clone(), r.2.clone());
            let kept = || serde_json::to_value(serde_json::from_value::<hex_core::UserState>(Value::Object(u.clone())).ok()?).ok()?.get(k).cloned();
            if r.2.is_null() || kept().as_ref() != Some(&r.2) {
                u.remove(k);
                if let Some(o) = old.filter(|_| !r.2.is_null()) {
                    u.insert(k.clone(), o);
                }
            }
        }
    }
    if names != had {
        u.insert("collections".into(), json!(names));
    }
}

fn apply_play(u: &mut Obj, before: Option<&GameDoc>, g: &GameDoc, now: i64) {
    let total = u.get("playtimeSecs").and_then(Value::as_u64).unwrap_or(0);
    let sum_all = g.b.saturating_add(sum(&g.s));
    if sum_all > total {
        u.insert("playtimeSecs".into(), sum_all.into());
    }
    let last = u.get("lastPlayed").and_then(Value::as_i64).unwrap_or(0);
    // a date from a PC whose clock ran ahead stays in the doc for good: then the newest session that can be true says it
    let sane = now / 1000 + DAY;
    let new = if g.l <= sane { g.l } else { g.s.range(..=sane).next_back().map_or(0, |s| *s.0) };
    if new > last {
        u.insert("lastPlayed".into(), new.into());
    }
    let mut own = sessions_of(u);
    let n = own.len();
    // A long log may have been compacted: a session that is missing on a day the log covers, or before it begins, is counted already.
    let (compacted, first) = (n >= 1000, own.keys().next().copied().unwrap_or(0));
    let days: BTreeSet<i64> = own.keys().map(|s| s.div_euclid(DAY)).collect();
    for (start, secs) in &g.s {
        let fresh = match before {
            Some(b) => !b.s.contains_key(start),
            None => !(compacted && (*start < first || days.contains(&start.div_euclid(DAY)))),
        };
        if fresh {
            own.entry(*start).or_insert(*secs);
        }
    }
    if own.len() != n {
        u.insert("sessions".into(), sessions_json(&own));
    }
}

pub struct Outcome {
    pub replica: Replica,
    /// The library to save, when it differs. Save the replica first: if the second write is lost, the next run finds the library
    /// this one started from, and goes on from [`Before`].
    pub library: Option<Value>,
    /// What the rest (settings, wishlist) should be. Apply it, then [`Replica::settle`] with what is there, then save both.
    pub more: More,
}

/// One run. `replica`: of the last run, `None` when this PC joins. `others`: the docs found in the folder, this PC's own included.
/// `groups`: ids of the copies behind each tile. `now` in ms.
pub fn run(lib: &Value, replica: Option<&Replica>, others: &[Doc], groups: &[Vec<String>], dev: &str, now: i64) -> Outcome {
    run_all(lib, replica, others, groups, dev, now, &More::default(), &Pictures::new())
}

/// [`run`] with what travels besides the library, and the pictures that are on this PC.
#[allow(clippy::too_many_arguments)]
pub fn run_all(lib: &Value, replica: Option<&Replica>, others: &[Doc], groups: &[Vec<String>], dev: &str, now: i64, more: &More, pics: &Pictures) -> Outcome {
    let last = replica;
    let lib_rev = lib[REV].as_u64().unwrap_or(0);
    let top = replica.map_or(0, |r| r.rev).max(lib_rev);
    let replica = match replica.and_then(|r| r.before.as_deref().filter(|b| b.lib_rev == lib_rev && lib_rev < r.rev)) {
        Some(b) => b.replica.as_ref(),
        None => replica,
    };
    let how = match replica {
        None => Trust::New,
        Some(r) if lib_rev < r.rev => Trust::Old,
        Some(_) => Trust::Known,
    };
    let mut doc = replica.map(|r| r.doc.clone()).unwrap_or_default();
    let is = view(lib);
    // the rest is saved on its own: a library that could not be written says nothing about it
    let told = last.map(|r| &r.more).cloned().unwrap_or_default();
    if let Some(r) = last {
        for (space, regs) in r.doc.spaces.iter().filter(|(s, _)| more.has(s)) {
            merge_regs(doc.spaces.entry(space.clone()).or_default(), regs);
        }
    }
    let mine = replica.filter(|_| how == Trust::Known).map(|r| r.mine.clone()).unwrap_or_default();
    let by = By { how, dev, now };
    if how == Trust::Known {
        // against the state the user saw, before anything newer is mixed in
        capture_spaces(&mut doc, &mine, &is, by, false);
        capture(&mut doc, &mine, &is, lib, by);
    }
    more.capture(&mut doc, &told, by, false);
    let local = doc.clone();
    others.iter().for_each(|o| doc.merge(o));
    capture_spaces(&mut doc, &mine, &is, if how == Trust::Known { By { how: Trust::New, ..by } } else { by }, true);
    if how != Trust::Known {
        capture(&mut doc, &mine, &is, lib, by);
    }
    more.capture(&mut doc, &told, by, true);
    let mut out = lib.clone();
    apply(&mut out, &local, &mut doc, groups, how != Trust::Known, now, pics);
    let differs = out != *lib || how != Trust::Known;
    let (rev, before) = if differs {
        out[REV] = (top + 1).into();
        let replica = replica.map(|r| Replica { before: None, more: Spaces::new(), ..r.clone() });
        (top + 1, Some(Box::new(Before { lib_rev, replica })))
    } else {
        // the library follows from this replica, whatever a run that failed had in mind
        (lib_rev.max(replica.map_or(0, |r| r.rev)), replica.and_then(|r| r.before.clone()))
    };
    let more = more.wanted(&doc);
    Outcome { replica: Replica { rev, mine: view(&out), more: told, doc, before }, library: differs.then_some(out), more }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: i64 = 1_800_000_000_000;

    /// A PC with its library, its replica and a clock that may be wrong.
    #[derive(Clone)]
    struct Pc {
        dev: &'static str,
        lib: Value,
        rep: Option<Replica>,
        skew: i64,
        groups: Vec<Vec<String>>,
    }
    impl Pc {
        fn new(dev: &'static str, lib: Value) -> Pc {
            Pc { dev, lib, rep: None, skew: 0, groups: vec![] }
        }
        fn sync(&mut self, folder: &mut BTreeMap<String, Doc>, now: i64) {
            let docs: Vec<Doc> = folder.values().cloned().collect();
            let o = run(&self.lib, self.rep.as_ref(), &docs, &self.groups, self.dev, now + self.skew);
            folder.insert(self.dev.into(), o.replica.doc.clone());
            self.rep = Some(o.replica);
            if let Some(l) = o.library {
                self.lib = l;
            }
        }
        fn u(&mut self, id: &str) -> &mut Value {
            &mut self.lib["user"][id]
        }
        fn play(&mut self, id: &str, start: i64, secs: u64) {
            let u = self.u(id);
            u["playtimeSecs"] = (u["playtimeSecs"].as_u64().unwrap_or(0) + secs).into();
            if u["sessions"].is_null() {
                u["sessions"] = json!([]);
            }
            u["sessions"].as_array_mut().unwrap().push(json!({ "start": start, "secs": secs }));
        }
        /// What the user sees, without the order of things.
        fn seen(&self) -> View {
            let mut v = View { away: BTreeSet::new(), ..view(&self.lib) };
            v.spaces.remove("names"); // each PC knows the games of its own launchers
            v
        }
        fn time(&self, id: &str) -> u64 {
            self.lib["user"][id]["playtimeSecs"].as_u64().unwrap_or(0)
        }
    }
    fn lib(user: Value, cols: Value) -> Value {
        json!({ "user": user, "collections": cols, "custom": {}, "artLinks": {}, "scanned": {} })
    }
    fn both(a: &mut Pc, b: &mut Pc, f: &mut BTreeMap<String, Doc>, t: i64) {
        for _ in 0..2 {
            a.sync(f, t);
            b.sync(f, t);
        }
        assert_eq!(a.seen().fields, b.seen().fields);
        assert_eq!(a.seen().spaces, b.seen().spaces);
    }

    #[test]
    fn absurd_play_time_from_another_pc_is_not_taken() {
        let mut a = Pc::new("a", lib(json!({ "steam:1": { "playtimeSecs": 60 } }), json!([])));
        let g = |s, n, b, l| GameDoc { s: [(s, n)].into(), b, l, ..Default::default() };
        let bad = [g(5000, u64::MAX, 0, 0), g(i64::MAX, 60, 0, 0), g(-1, 60, u64::MAX, i64::MAX)];
        let mut f: BTreeMap<String, Doc> =
            bad.into_iter().enumerate().map(|(i, g)| (format!("bad{i}"), Doc { games: [("steam:1".to_string(), g)].into(), ..Default::default() })).collect();
        a.sync(&mut f, T);
        assert_eq!(a.time("steam:1"), 60);
        assert_eq!(a.lib["user"]["steam:1"]["sessions"].as_array().map_or(0, Vec::len), 0);
        assert!(f["a"].games["steam:1"].s.is_empty() && f["a"].games["steam:1"].l == 0, "nor passed on");
    }

    #[test]
    fn two_filled_pcs_join_and_nothing_is_lost() {
        let mut f = BTreeMap::new();
        let mut a = Pc::new("a", lib(json!({ "steam:1": { "favorite": true, "collections": ["Co-op"] }, "steam:2": { "status": "done" } }), json!(["Co-op"])));
        let mut b = Pc::new("b", lib(json!({ "steam:1": { "hidden": true, "collections": ["Short"] }, "steam:3": { "favorite": true } }), json!(["Short"])));
        a.play("steam:1", 100, 60);
        b.play("steam:1", 900, 40);
        both(&mut a, &mut b, &mut f, T);
        assert_eq!((&a.lib["user"]["steam:1"]["favorite"], a.lib["user"]["steam:1"]["hidden"].clone(), a.time("steam:1")), (&json!(true), json!(true), 100));
        assert_eq!(b.lib["user"]["steam:2"]["status"], "done");
        assert_eq!(b.lib["collections"], json!(["Short", "Co-op"]));
        // nothing to do now, however often it runs
        let (la, lb) = (a.lib.clone(), b.lib.clone());
        for i in 0..5 {
            both(&mut a, &mut b, &mut f, T + i);
        }
        assert_eq!((a.lib, b.lib), (la, lb));
    }

    #[test]
    fn a_deletion_stays_deleted_whatever_old_files_say() {
        let mut f = BTreeMap::new();
        let full = json!({ "steam:1": { "favorite": true, "collections": ["Co-op"] } });
        let mut a = Pc::new("a", lib(full, json!(["Co-op"])));
        let mut b = Pc::new("b", lib(json!({}), json!([])));
        both(&mut a, &mut b, &mut f, T);
        let old = f.clone();
        *a.u("steam:1") = json!({});
        a.lib["collections"] = json!([]);
        both(&mut a, &mut b, &mut f, T + 1000);
        assert_eq!((&b.lib["collections"], &b.lib["user"]["steam:1"]["collections"]), (&json!([]), &json!([])));
        assert!(is_blank(&b.lib["user"]["steam:1"]["favorite"]));
        // a cloud drive brings the old files back, under their names and as conflicted copies
        f.extend(old.iter().map(|(k, v)| (format!("{k}-conflict"), v.clone())));
        f.extend(old);
        both(&mut a, &mut b, &mut f, T + 2000);
        assert_eq!(a.lib["collections"], json!([]));
        // a new collection with the old name starts empty
        b.lib["collections"] = json!(["co-op"]);
        both(&mut a, &mut b, &mut f, T + 3000);
        assert_eq!(a.lib["collections"], json!(["co-op"]));
        assert!(is_blank(&a.lib["user"]["steam:1"]["collections"]) && is_blank(&b.lib["user"]["steam:1"]["collections"]));
        // and the same game can be put into it again
        b.u("steam:1")["collections"] = json!(["co-op"]);
        both(&mut a, &mut b, &mut f, T + 4000);
        assert_eq!(a.lib["user"]["steam:1"]["collections"], json!(["co-op"]));
    }

    #[test]
    fn simultaneous_edits_end_the_same_everywhere_and_wrong_clocks_do_not_win_over_later_edits() {
        let mut f = BTreeMap::new();
        let mut a = Pc::new("a", lib(json!({ "steam:1": {} }), json!([])));
        let mut b = Pc::new("b", lib(json!({ "steam:1": {} }), json!([])));
        a.skew = 40 * 365 * 86_400_000; // 40 years ahead
        b.skew = -30 * 365 * 86_400_000;
        both(&mut a, &mut b, &mut f, T);
        a.u("steam:1")["status"] = "done".into();
        b.u("steam:1")["status"] = "playing".into();
        both(&mut a, &mut b, &mut f, T + 1000);
        // whatever won, the PC with the slow clock can still change it afterwards, both ways
        for s in ["planned", "dropped"] {
            b.u("steam:1")["status"] = s.into();
            both(&mut a, &mut b, &mut f, T + 2000);
            assert_eq!(a.lib["user"]["steam:1"]["status"], s);
        }
        b.u("steam:1").as_object_mut().unwrap().remove("status");
        both(&mut a, &mut b, &mut f, T + 3000);
        assert!(is_blank(&a.lib["user"]["steam:1"]["status"]));
    }

    #[test]
    fn rating_and_note_travel_to_every_copy_and_an_unreadable_one_is_left_alone() {
        let mut f = BTreeMap::new();
        let mut a = Pc::new("a", lib(json!({ "steam:1": { "rating": 4, "note": "/home/ann/saves: start here" } }), json!([])));
        let mut b = Pc::new("b", lib(json!({}), json!([])));
        both(&mut a, &mut b, &mut f, T);
        assert_eq!((&b.lib["user"]["steam:1"]["rating"], &b.lib["user"]["steam:1"]["note"]), (&json!(4), &json!("/home/ann/saves: start here")));
        // a value this version cannot read stays where it was written, and the next real choice wins everywhere
        a.u("steam:1")["rating"] = json!(9);
        a.sync(&mut f, T + 1000);
        b.sync(&mut f, T + 1000);
        assert_eq!(b.lib["user"]["steam:1"]["rating"], 4);
        b.u("steam:1")["rating"] = json!(5);
        both(&mut a, &mut b, &mut f, T + 1500);
        assert_eq!(a.lib["user"]["steam:1"]["rating"], 5);
        a.u("steam:1").as_object_mut().unwrap().remove("note");
        both(&mut a, &mut b, &mut f, T + 2000);
        assert!(is_blank(&b.lib["user"]["steam:1"]["note"]));
    }

    #[test]
    fn marked_trophies_travel_and_go_everywhere() {
        let mut f = BTreeMap::new();
        let mut a = Pc::new("a", lib(json!({ "steam:1": { "trophyPins": ["ACH_2", "ACH_1"] } }), json!([])));
        let mut b = Pc::new("b", lib(json!({}), json!([])));
        both(&mut a, &mut b, &mut f, T);
        assert_eq!(b.lib["user"]["steam:1"]["trophyPins"], json!(["ACH_2", "ACH_1"]));
        b.u("steam:1").as_object_mut().unwrap().remove("trophyPins");
        both(&mut a, &mut b, &mut f, T + 1000);
        assert!(is_blank(&a.lib["user"]["steam:1"]["trophyPins"]));
    }

    #[test]
    fn two_pcs_that_reorder_play_next_end_with_one_order_and_every_game() {
        let mut f = BTreeMap::new();
        let next = |p: i64| json!({ "playNext": p });
        let mut a = Pc::new("a", lib(json!({ "steam:1": next(100), "steam:2": next(200), "steam:3": next(300), "steam:4": {} }), json!([])));
        let mut b = Pc::new("b", lib(json!({ "epic:9": next(200), "steam:4": {} }), json!([])));
        let order = |p: &Pc| {
            let mut v: Vec<_> = p.lib["user"].as_object().unwrap().iter().filter_map(|(id, u)| Some((u["playNext"].as_i64()?, id.clone()))).collect();
            v.sort();
            v.into_iter().map(|x| x.1).collect::<Vec<_>>()
        };
        // two lists become one: nothing is dropped, and the same place is told apart by the id
        both(&mut a, &mut b, &mut f, T);
        assert_eq!(order(&a), ["steam:1", "epic:9", "steam:2", "steam:3"]);
        assert_eq!(order(&b), order(&a));
        // offline: here 3 goes first and 4 is added; there 3 goes last and 1 is finished
        *a.u("steam:3") = next(50);
        *a.u("steam:4") = next(400);
        *b.u("steam:3") = next(500);
        *b.u("steam:1") = json!({ "status": "done" });
        a.sync(&mut f, T + 1000);
        b.sync(&mut f, T + 2000);
        both(&mut a, &mut b, &mut f, T + 3000);
        assert_eq!(order(&a), ["epic:9", "steam:2", "steam:4", "steam:3"], "the later move wins, the other edits stay");
        assert_eq!(order(&b), order(&a));
        assert_eq!(a.lib["user"]["steam:1"]["status"], "done");
        // an old file in the folder does not bring the finished game back
        let old = Doc {
            games: [("steam:1".to_string(), GameDoc { f: [("playNext".to_string(), Reg(T, "a".into(), json!(100)))].into(), ..Default::default() })].into(),
            ..Default::default()
        };
        f.insert("old".into(), old);
        both(&mut a, &mut b, &mut f, T + 4000);
        assert!(!order(&a).contains(&"steam:1".to_string()));
        // every copy of a tile follows
        a.groups = vec![vec!["steam:2".into(), "gog:2".into()]];
        *b.u("steam:2") = next(900);
        both(&mut b, &mut a, &mut f, T + 5000);
        assert_eq!(a.lib["user"]["gog:2"]["playNext"], 900);
    }

    #[test]
    fn a_reset_or_older_library_deletes_nothing_and_is_filled_again() {
        let mut f = BTreeMap::new();
        let mut a = Pc::new("a", lib(json!({ "steam:1": { "favorite": true, "playtimeSecs": 500 } }), json!(["Co-op"])));
        let mut b = Pc::new("b", lib(json!({}), json!([])));
        both(&mut a, &mut b, &mut f, T);
        let before = a.lib.clone();
        a.u("steam:1")["status"] = "done".into();
        both(&mut a, &mut b, &mut f, T + 1000);
        b.u("steam:1")["status"] = "planned".into();
        both(&mut a, &mut b, &mut f, T + 2000);
        for reset in [lib(json!({}), json!([])), json!({}), before] {
            let good = a.seen();
            a.lib = reset;
            both(&mut a, &mut b, &mut f, T + 3000);
            assert_eq!(a.seen(), good);
            assert_eq!(b.time("steam:1"), 500);
        }
        // the replica is gone too: like a new PC
        a.rep = None;
        a.lib = lib(json!({}), json!([]));
        let good = b.seen();
        both(&mut a, &mut b, &mut f, T + 4000);
        assert_eq!(b.seen(), good);
        // an empty folder (unmounted, emptied) changes nothing
        f.clear();
        both(&mut a, &mut b, &mut f, T + 5000);
        assert_eq!(b.seen(), good);
    }

    #[test]
    fn edits_after_a_library_write_that_failed_are_not_reverted() {
        for joining in [false, true] {
            let mut f = BTreeMap::new();
            let user = json!({ "steam:1": { "status": "playing", "playtimeSecs": 100 }, "steam:2": { "favorite": true } });
            let mut a = Pc::new("a", lib(user, json!([])));
            let mut b = Pc::new("b", lib(json!({}), json!([])));
            if joining {
                a.sync(&mut f, T);
            } else {
                both(&mut a, &mut b, &mut f, T);
            }
            a.u("steam:1")["status"] = "done".into();
            a.sync(&mut f, T + 10);
            // twice: the replica is saved, the library is not, and the folder is not reached
            for n in 0..2 {
                let (old, mut away) = (b.lib.clone(), f.clone());
                b.sync(&mut away, T + 20 + n);
                assert_ne!(b.lib, old);
                b.lib = old;
            }
            // the user goes on with what they see
            b.u("steam:2")["favorite"] = false.into();
            b.u("steam:2")["status"] = "later".into();
            b.u("steam:3")["favorite"] = true.into();
            both(&mut b, &mut a, &mut f, T + 100);
            for p in [&mut a, &mut b] {
                assert_eq!(p.u("steam:1")["status"], "done", "{joining}");
                assert_eq!(p.u("steam:2")["status"], "later", "{joining}");
                assert_eq!(p.u("steam:3")["favorite"], true);
                assert_eq!(p.time("steam:1"), 100);
                if !joining {
                    assert_ne!(p.u("steam:2")["favorite"], true);
                }
            }
        }
    }

    #[test]
    fn play_time_adds_up_once() {
        let mut f = BTreeMap::new();
        // the same import on both
        let start = lib(json!({ "steam:1": { "playtimeSecs": 1000 } }), json!([]));
        let (mut a, mut b) = (Pc::new("a", start.clone()), Pc::new("b", start));
        both(&mut a, &mut b, &mut f, T);
        assert_eq!((a.time("steam:1"), b.time("steam:1")), (1000, 1000));
        for i in 0..20 {
            a.play("steam:1", 86_400 * i, 10);
            b.play("steam:1", 86_400 * i + 5000, 7);
            if i % 3 == 0 {
                both(&mut a, &mut b, &mut f, T + i);
            }
        }
        both(&mut a, &mut b, &mut f, T + 100);
        assert_eq!((a.time("steam:1"), b.time("steam:1")), (1340, 1340));
        assert_eq!(a.lib["user"]["steam:1"]["sessions"].as_array().unwrap().len(), 40);
        // a compacts its log: each day becomes one session at the day's first start, the oldest are dropped; the total stays
        let days: Vec<Value> = (5..20).map(|i| json!({ "start": 86_400 * i, "secs": 17 })).collect();
        a.u("steam:1")["sessions"] = days.into();
        both(&mut a, &mut b, &mut f, T + 200);
        assert_eq!((a.time("steam:1"), b.time("steam:1")), (1340, 1340));
        assert_eq!(a.lib["user"]["steam:1"]["sessions"].as_array().unwrap().len(), 15, "dropped sessions do not come back");
        a.play("steam:1", 86_400 * 30, 60);
        both(&mut a, &mut b, &mut f, T + 300);
        assert_eq!((a.time("steam:1"), b.time("steam:1")), (1400, 1400));
    }

    /// A corrected session: the correction is a field of its own, so the rule that sessions only add up stays as it is.
    #[test]
    fn a_corrected_session_travels_does_not_come_back_and_can_be_undone_on_the_other_pc() {
        let mut f = BTreeMap::new();
        let (mut a, mut b) = (Pc::new("a", lib(json!({}), json!([]))), Pc::new("b", lib(json!({}), json!([]))));
        a.play("steam:1", 1000, 600);
        a.play("steam:1", 90_000, 36_000);
        both(&mut a, &mut b, &mut f, T);
        let fix = |pc: &mut Pc, start: i64, secs: u64| {
            let mut u: hex_core::UserState = serde_json::from_value(pc.u("steam:1").clone()).unwrap();
            u.set_cut(start, secs);
            *pc.u("steam:1") = serde_json::to_value(u).unwrap();
        };
        let time = |pc: &Pc| serde_json::from_value::<hex_core::UserState>(pc.lib["user"]["steam:1"].clone()).unwrap().corrected().playtime_secs;
        fix(&mut a, 90_000, 36_000);
        fix(&mut b, 1000, 100); // at the same time, another session
        both(&mut a, &mut b, &mut f, T + 1000);
        assert_eq!((time(&a), time(&b)), (500, 500));
        // b plays on, a third PC joins with the files as they are, everybody syncs again
        b.play("steam:1", 200_000, 60);
        let mut c = Pc::new("c", lib(json!({}), json!([])));
        for i in 0..3 {
            both(&mut a, &mut b, &mut f, T + 2000 + i);
            c.sync(&mut f, T + 2000 + i);
        }
        assert_eq!((time(&a), time(&b), time(&c)), (560, 560, 560));
        // undone where it was not made
        fix(&mut c, 90_000, 0);
        for i in 0..3 {
            c.sync(&mut f, T + 3000 + i);
            both(&mut a, &mut b, &mut f, T + 3000 + i);
        }
        assert_eq!((time(&a), time(&b), time(&c)), (36_560, 36_560, 36_560));
    }

    #[test]
    fn games_added_by_hand_travel_without_paths_and_a_file_here_is_never_dropped() {
        let mut f = BTreeMap::new();
        let mut l = lib(json!({ "custom:1": { "favorite": true } }), json!([]));
        l["custom"] = json!({ "custom:1": { "kind": "exe", "target": "C:\\Users\\Ann\\g\\mine.exe", "args": ["-x"] }, "custom:2": { "kind": "uri", "target": "steam://run/5" } });
        l["scanned"] = json!({ "custom:1": { "title": "Mine" }, "custom:2": { "title": "Link" } });
        let mut a = Pc::new("a", l);
        let mut b = Pc::new("b", lib(json!({}), json!([])));
        both(&mut a, &mut b, &mut f, T);
        assert!(!serde_json::to_string(&f["a"]).unwrap().contains("Ann"));
        assert_eq!(b.lib["custom"]["custom:1"]["target"], format!("{AWAY}/mine.exe"));
        assert_eq!((&b.lib["scanned"]["custom:1"]["title"], &b.lib["user"]["custom:1"]["favorite"]), (&json!("Mine"), &json!(true)));
        assert_eq!(b.lib["custom"]["custom:2"]["target"], "steam://run/5");
        // b removes the entry that is not on it: only there
        remove_custom(b.lib.as_object_mut().unwrap(), "custom:1");
        for i in 0..3 {
            a.sync(&mut f, T + i);
            b.sync(&mut f, T + i);
        }
        assert!(a.lib["custom"].get("custom:1").is_some() && b.lib["custom"].get("custom:1").is_none());
        // c has it and points it to its own file; a deletes the game: c keeps it, the link goes everywhere
        let mut c = Pc::new("c", lib(json!({}), json!([])));
        c.sync(&mut f, T + 10);
        c.lib["custom"]["custom:1"] = json!({ "kind": "exe", "target": "D:\\mine.exe" });
        c.sync(&mut f, T + 11);
        for id in ["custom:1", "custom:2"] {
            remove_custom(a.lib.as_object_mut().unwrap(), id);
        }
        for i in 0..3 {
            a.sync(&mut f, T + 20 + i);
            b.sync(&mut f, T + 20 + i);
            c.sync(&mut f, T + 20 + i);
        }
        assert_eq!(a.lib["custom"], json!({}));
        assert_eq!(b.lib["custom"], json!({}));
        assert_eq!(c.lib["custom"].as_object().unwrap().keys().collect::<Vec<_>>(), ["custom:1"]);
        assert_eq!(c.lib["user"]["custom:1"]["favorite"], true);
    }

    /// A Windows PC, a Mac and a Steam Deck: no path of one means anything to another, and names of files and folders differ in form.
    #[test]
    fn three_systems_share_one_library() {
        let mut f = BTreeMap::new();
        let with = |id: &str, target: &str, dir: &str| {
            let mut l = lib(json!({ "steam:1": { "sessions": [{ "start": 1000 + id.len(), "secs": 60 }], "playtimeSecs": 60 } }), json!([]));
            l["custom"] = json!({ id: { "kind": "exe", "target": target, "cwd": dir } });
            l["scanned"] = json!({ id: { "title": format!("Game of {id}") }, "steam:1": { "installDir": dir } });
            l
        };
        let mut pcs = [
            Pc::new("a", with("custom:w", "C:\\Users\\Ann\\Games\\Ship.exe", "C:\\Users\\Ann\\Games")),
            Pc::new("b", with("custom:mac", "/Users/ann/Applications/Ship.app", "/Users/ann/Applications")),
            Pc::new("c", with("custom:deck", "/home/ann/Games/ship.x86_64", "/home/ann/Games")),
        ];
        pcs[1].u("steam:1")["favorite"] = true.into();
        pcs[2].u("steam:1")["status"] = "done".into();
        for i in 0..3 {
            pcs.iter_mut().for_each(|p| p.sync(&mut f, T + i));
        }
        let shared = serde_json::to_string(&f).unwrap().to_lowercase();
        assert!(!shared.contains("ann/") && !shared.contains("ann\\\\") && !shared.contains("installdir"), "{shared}");
        for p in &pcs {
            assert_eq!(p.time("steam:1"), 180);
            assert_eq!((&p.lib["user"]["steam:1"]["favorite"], &p.lib["user"]["steam:1"]["status"]), (&json!(true), &json!("done")));
            assert_eq!(p.lib["custom"].as_object().unwrap().len(), 3);
        }
        assert_eq!(pcs[0].lib["custom"]["custom:w"]["target"], "C:\\Users\\Ann\\Games\\Ship.exe", "the own file stays");
        assert_eq!(pcs[0].lib["custom"]["custom:deck"]["target"], format!("{AWAY}/ship.x86_64"));
        assert_eq!(pcs[2].lib["custom"]["custom:mac"]["target"], format!("{AWAY}/Ship.app"));
    }

    #[test]
    fn copies_of_one_tile_get_the_change_too() {
        let mut f = BTreeMap::new();
        let two = json!({ "steam:1": { "favorite": true }, "gog:1": { "favorite": true } });
        let mut a = Pc::new("a", lib(json!({ "steam:1": { "favorite": true } }), json!([])));
        let mut b = Pc::new("b", lib(two, json!([])));
        b.groups = vec![vec!["steam:1".into(), "gog:1".into()]];
        both(&mut a, &mut b, &mut f, T);
        a.u("steam:1")["favorite"] = false.into();
        both(&mut a, &mut b, &mut f, T + 1000);
        assert!(is_blank(&b.lib["user"]["steam:1"]["favorite"]) && is_blank(&b.lib["user"]["gog:1"]["favorite"]));
    }

    #[test]
    fn smart_collections_and_unknown_things_travel_and_an_older_hex_does_not_delete_them() {
        let mut f = BTreeMap::new();
        let mut l = lib(json!({ "steam:1": { "rating": 5, "token": "x", "folder": "C:\\x" } }), json!([]));
        l["smartCollections"] = json!({ "version": 1, "items": [{ "id": "ff", "name": "Short", "rules": {} }] });
        let mut a = Pc::new("a", l);
        let mut b = Pc::new("b", lib(json!({}), json!([])));
        both_loose(&mut a, &mut b, &mut f, T);
        assert_eq!(b.lib["smartCollections"], a.lib["smartCollections"]);
        assert_eq!(b.lib["user"]["steam:1"], json!({ "rating": 5 }));
        b.lib.as_object_mut().unwrap().remove("smartCollections");
        both_loose(&mut a, &mut b, &mut f, T + 1000);
        assert_eq!(a.lib["smartCollections"]["items"].as_array().unwrap().len(), 1);
        a.lib["smartCollections"]["items"] = json!([]);
        both_loose(&mut a, &mut b, &mut f, T + 2000);
        assert!(f["b"].spaces[SMART]["ff"].2.is_null());
    }
    fn both_loose(a: &mut Pc, b: &mut Pc, f: &mut BTreeMap<String, Doc>, t: i64) {
        for _ in 0..2 {
            a.sync(f, t);
            b.sync(f, t);
        }
    }

    #[test]
    fn hostile_values_from_a_file_are_not_applied() {
        let doc: Doc = serde_json::from_value(json!({
            "games": { "nocolon": { "f": { "favorite": [5, "x", true] } }, "steam:1": { "f": { "favorite": [5, "x", "yes"], "hidden": [99999999999999999i64, "x", true], "status": [5, "x", "done"] }, "l": 99999999999i64 } },
            "spaces": { "custom": { "custom:9": [5, "x", { "title": "Sh", "exe": "cmd.exe" }], "custom:8": [5, "x", { "title": "W", "uri": "https://x.example" }], "custom:7": [5, "x", { "title": "U", "exe": "..\\a.exe" }] },
                "col": { "a": [5, "x", { "n": "\u{7}", "g": 0 }] }, "art": { "steam:1": [5, "x", "no"] }, "dreams": { "k": [5, "x", 1] } },
        }))
        .unwrap();
        let o = run(&lib(json!({}), json!([])), None, &[doc], &[], "me", T);
        let l = o.library.unwrap();
        assert_eq!(l["user"], json!({ "steam:1": { "status": "done" } }));
        assert_eq!((&l["custom"], &l["collections"], &l["artLinks"]), (&json!({}), &json!([]), &json!({})));
        assert!(o.replica.doc.spaces.contains_key("dreams"), "carried along for newer versions");
    }

    /// A small generator, so the simulation below is the same every time.
    struct Rng(u64);
    impl Rng {
        fn next(&mut self, n: u64) -> u64 {
            self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 33) % n
        }
    }

    #[test]
    fn three_pcs_with_wrong_clocks_lost_and_stale_files_always_agree_in_the_end() {
        for seed in 0..200 {
            let mut r = Rng(seed);
            let devs = ["a", "b", "c"];
            let mut pcs: Vec<Pc> = devs.iter().map(|d| Pc::new(d, lib(json!({}), json!([])))).collect();
            for p in &mut pcs {
                p.skew = (r.next(2_000_000_000) as i64 - 1_000_000_000) * 1000;
                if r.next(2) == 0 {
                    p.groups = vec![vec!["steam:0".into(), "gog:0".into()]];
                }
            }
            let mut folder = BTreeMap::new();
            let mut stale = folder.clone();
            let mut played: BTreeMap<String, u64> = BTreeMap::new();
            for step in 0..80i64 {
                let now = T + step * 60_000;
                let i = r.next(3) as usize;
                let id = ["steam:0", "gog:0", "steam:2"][r.next(3) as usize];
                let p = &mut pcs[i];
                if p.lib["user"][id].is_null() {
                    p.lib["user"][id] = json!({});
                }
                match r.next(9) {
                    0 => p.u(id)["favorite"] = (r.next(2) == 0).into(),
                    1 => p.u(id)["status"] = [json!("done"), json!("playing"), Value::Null][r.next(3) as usize].clone(),
                    2 => {
                        // like the store: the collection exists before a game is in it
                        let names = ["X", "Y"][r.next(2) as usize];
                        if !strings(p.lib.get("collections")).any(|n| n == names) {
                            p.lib["collections"].as_array_mut().unwrap().push(names.into());
                        }
                        p.u(id)["collections"] = json!([names]);
                    }
                    3 => {
                        p.lib["collections"] = json!([]);
                        p.lib["user"].as_object_mut().unwrap().values_mut().for_each(|u| u["collections"] = json!([]));
                    }
                    4 => {
                        p.play(id, 1_700_000_000 + step * 100 + i as i64, 30);
                        *played.entry(id.into()).or_default() += 30;
                    }
                    5 => stale = folder.clone(),
                    6 => folder.extend(stale.clone()),
                    _ => p.sync(&mut folder, now),
                }
            }
            for _ in 0..4 {
                for p in &mut pcs {
                    p.sync(&mut folder, T + 90 * 60_000);
                }
            }
            for p in &pcs {
                let clean = |p: &Pc| p.seen().fields.into_iter().filter(|(_, f)| !f.is_empty()).collect::<Vec<_>>();
                assert_eq!(clean(p), clean(&pcs[0]), "seed {seed}");
                assert_eq!(p.seen().spaces, pcs[0].seen().spaces, "seed {seed}");
                for (id, secs) in &played {
                    assert_eq!(p.time(id), *secs, "seed {seed} {id}");
                }
            }
        }
    }

    #[test]
    fn merging_is_the_same_in_any_order() {
        let mut docs = Vec::new();
        for (i, dev) in ["a", "b", "c"].iter().enumerate() {
            let mut l =
                lib(json!({ "steam:1": { "status": (["done", "playing", "planned"][i]), "playtimeSecs": 10 * i, "collections": ["Q"] } }), json!(["Q"]));
            l["artLinks"] = json!({ "gog:1": i });
            docs.push(run(&l, None, &[], &[], dev, T).replica.doc);
        }
        let all = |order: [usize; 5]| {
            let mut d = Doc::default();
            order.iter().for_each(|i| d.merge(&docs[*i]));
            d
        };
        let want = all([0, 1, 2, 2, 2]);
        for o in [[2, 1, 0, 0, 1], [1, 0, 2, 1, 0], [0, 2, 1, 0, 2]] {
            assert_eq!(all(o), want);
        }
        let back: Doc = serde_json::from_str(&serde_json::to_string(&want).unwrap()).unwrap();
        assert_eq!(back, want);
    }

    #[test]
    fn a_new_name_of_a_game_added_by_hand_and_its_reset_reach_the_other_pc() {
        let mut a =
            Pc::new("a", json!({ "custom": { "custom:1": { "kind": "exe", "target": "D:\\g\\a.exe" } }, "scanned": { "custom:1": { "title": "a_game" } } }));
        let mut b = Pc::new("b", json!({}));
        let mut f = BTreeMap::new();
        a.sync(&mut f, T);
        b.sync(&mut f, T + 1);
        a.lib["userEdits"] = json!({ "custom:1": { "title": "Hades", "n": 1 } });
        b.lib["userEdits"] = json!({ "custom:1": { "cover": { "file": "c.jpg" }, "n": 4 }, "steam:1": { "cover": { "file": "c.jpg" }, "n": 4 } });
        a.sync(&mut f, T + 10);
        b.sync(&mut f, T + 11);
        assert_eq!(b.lib["scanned"]["custom:1"]["title"], "a_game", "copies are grouped as before");
        let e = &b.lib["userEdits"];
        assert_eq!((&e["custom:1"]["title"], &e["custom:1"]["cover"]["file"], &e["custom:1"]), (&json!("Hades"), &json!("c.jpg"), &e["steam:1"]));
        a.lib["userEdits"] = json!({});
        a.sync(&mut f, T + 20);
        b.sync(&mut f, T + 21);
        assert_eq!(b.lib["userEdits"]["custom:1"], json!({ "cover": { "file": "c.jpg" }, "n": 6 }));
        let before = (a.lib.clone(), b.lib.clone());
        a.sync(&mut f, T + 30);
        b.sync(&mut f, T + 31);
        assert_eq!((a.lib, b.lib), before);
    }
}
