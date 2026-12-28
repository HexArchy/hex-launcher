//! What sync learned after the first version, each kind of data as a space of its own in the [`Doc`]: the copies of a game (split,
//! joined, the one that starts), names and pictures the user gave, titles of games other PCs have, and, from outside of
//! `library.json`, settings, Home and the wishlist ([`More`]). Pure functions, like [`crate::libsync`].

use crate::libdata::{good_id, is_blank, slot, Obj};
use crate::libsync::{merge_regs, note, strings, By, Doc, Reg, Regs, Trust};
use hex_core::Settings;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Space -> key -> value.
pub type Spaces = BTreeMap<String, BTreeMap<String, Value>>;
/// Pictures in `useart/` by the SHA-256 of their bytes: file name, width, height.
pub type Pictures = BTreeMap<String, (String, u32, u32)>;

/// id -> title of the games the user did something with.
const NAMES: &str = "names";
/// id -> true.
const SPLIT: &str = "split";
/// id -> true; the newest choice wins inside a tile, so the order of the stamps is the order of the choices.
const FIRST: &str = "first";
/// Smallest id of a join -> its sides.
const JOIN: &str = "join";
/// `<id>|title` -> text, `<id>|cover` ... -> `{ h: sha256, w, t }`.
const LOOK: &str = "look";
const PICTURES: [&str; 4] = ["cover", "hero", "logo", "icon"];

pub const SETTINGS: &str = "set";
pub const PINS: &str = "pins";
pub const ROWS: &str = "rows";
pub const WISHES: &str = "wish";
pub const NOT_WANTED: &str = "wishOff";
pub const SHOP: &str = "wishSet";

/// The settings that travel: how the user likes Hex, on whatever PC. The others belong to one PC (screen, window, start, language,
/// launchers, files, what is open now); [`SETTINGS_THAT_STAY`] names them, and a test wants every setting in one of the lists.
pub const SETTINGS_THAT_TRAVEL: [&str; 19] = [
    "sort",
    "rescanOnStart",
    "reduceMotion",
    "downloadArt",
    "artByTitle",
    "vibration",
    "uiSounds",
    "padConfirm",
    "padDeadZone",
    "padMouse",
    "padMouseSpeed",
    "padMouseHint",
    "lightBar",
    "theme",
    "accent",
    "idleScreen",
    "idleShots",
    "idleFavs",
    "notifyUpdates",
];
/// `homeRows` and `homePins` travel as lists of their own.
pub const SETTINGS_THAT_STAY: [&str; 26] = [
    "view",
    "segment",
    "launcher",
    "coverSize",
    "showHidden",
    "startFullscreen",
    "aiUpscale",
    "setupDone",
    "setupOffer",
    "language",
    "autostart",
    "disabledLaunchers",
    "uiScale",
    "textSize",
    "contrast",
    "readAloud",
    "tray",
    "startMinimized",
    "bigScreen",
    "fullScreenOn",
    "sameScreen",
    "screenEdges",
    "bigScreenOnPad",
    "wallpaper",
    // it is about what this PC looks at
    "noticeOutside",
    // Galaxy may be on one PC and not on the other
    "gogGalaxy",
];
/// A PC that joins with these switched off keeps them off, and the others follow: joining never starts to send something.
const OFF_WINS: [&str; 2] = ["downloadArt", "artByTitle"];

/// What is in the settings file: a restore of it is a choice.
const SETTINGS_SPACES: [&str; 4] = [SETTINGS, PINS, ROWS, SHOP];

/// Ids that only other PCs have and that join a tile by their title: more than there are stores and systems. Each of them gets a copy of
/// what the tile has, so a file with thousands of ids under one title would fill the memory.
const MAX_ELSEWHERE: usize = 32;

/// Room between two places in a list.
const GAP: i64 = 1 << 20;

/// What travels besides the library.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct More {
    pub spaces: Spaces,
    /// Lists whose order matters: key and what is kept with it.
    pub lists: BTreeMap<String, Vec<(String, Value)>>,
    /// Values nobody chose. A PC that joins does not tell them: a choice made elsewhere is worth more.
    pub defaults: Spaces,
    /// Spaces whose file was damaged and reset or put back from an older copy: they only fill gaps.
    pub doubtful: BTreeSet<String>,
}

impl More {
    pub fn has(&self, space: &str) -> bool {
        self.spaces.contains_key(space) || self.lists.contains_key(space)
    }

    /// Everything as keyed values: an entry of a list has its place in it.
    pub(crate) fn facts(&self, doc: &Doc) -> Spaces {
        let none = Regs::new();
        let lists = self.lists.iter().map(|(name, list)| (name.clone(), places(list, doc.spaces.get(name).unwrap_or(&none))));
        self.spaces.clone().into_iter().chain(lists).collect()
    }

    /// `fresh`: the spaces this PC has not told about yet, after the others' files were read; else those it has, before.
    pub(crate) fn capture(&self, doc: &mut Doc, told: &Spaces, by: By, fresh: bool) {
        let none = BTreeMap::new();
        for (space, vals) in self.facts(doc) {
            // a library that was put back from a backup came with its lists: like the library, they only fill up
            let doubt = told.contains_key(&space) && (self.doubtful.contains(&space) || by.how == Trust::Old && !SETTINGS_SPACES.contains(&space.as_str()));
            let known = told.contains_key(&space) && !doubt;
            if known == fresh {
                continue;
            }
            let was = told.get(&space).filter(|_| known).unwrap_or(&none);
            let defaults = self.defaults.get(&space);
            let regs = doc.spaces.entry(space.clone()).or_default();
            for key in vals.keys().chain(was.keys()).collect::<BTreeSet<_>>() {
                let (w, v) = (was.get(key), vals.get(key));
                let mut by = By {
                    how: if doubt {
                        Trust::Old
                    } else if known {
                        Trust::Known
                    } else {
                        Trust::New
                    },
                    ..by
                };
                // a setting this Hex has just learned is no edit either
                if by.how == Trust::Known && w.is_none() && defaults.is_some_and(|d| d.contains_key(key)) {
                    by.how = Trust::New;
                }
                if by.how == Trust::New && space == SETTINGS && OFF_WINS.contains(&key.as_str()) && v == Some(&Value::Bool(false)) {
                    by = By { how: Trust::Known, now: 1, ..by };
                } else if by.how != Trust::Known && v.is_some() && defaults.and_then(|d| d.get(key)) == v {
                    continue;
                }
                note(regs, key, w, v, by, 0, |r, v| r.2 == *v);
            }
        }
    }

    pub(crate) fn wanted(&self, doc: &Doc) -> More {
        let set = |s: &String| doc.spaces.get(s).into_iter().flatten().filter(|(_, r)| !r.2.is_null());
        let spaces = self.spaces.keys().map(|s| (s.clone(), set(s).map(|(k, r)| (k.clone(), r.2.clone())).collect())).collect();
        let list = |s: &String| {
            let mut v: Vec<(i64, &String, Value)> = set(s).map(|(k, r)| (r.2["p"].as_i64().unwrap_or(0), k, r.2["v"].clone())).collect();
            v.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));
            v.into_iter().map(|(_, k, v)| (k.clone(), v)).collect()
        };
        More { spaces, lists: self.lists.keys().map(|s| (s.clone(), list(s))).collect(), ..Default::default() }
    }
}

/// Every entry's place. As many entries as possible keep the one they have, so moving one is one change and two PCs that moved
/// different ones both get their way.
fn places(list: &[(String, Value)], regs: &Regs) -> BTreeMap<String, Value> {
    let old: Vec<Option<i64>> =
        list.iter().map(|(k, _)| regs.get(k).and_then(|r| r.2["p"].as_i64()).filter(|p| p.unsigned_abs() < i64::MAX as u64 / 4)).collect();
    // the longest run of entries that are in order already
    let n = list.len();
    let (mut len, mut prev) = (vec![0usize; n], vec![usize::MAX; n]);
    for i in 0..n {
        let Some(p) = old[i] else { continue };
        len[i] = 1;
        for j in 0..i {
            // equal places are told apart by the key
            if old[j].is_some_and(|q| (q, &list[j].0) < (p, &list[i].0)) && len[j] + 1 > len[i] {
                (len[i], prev[i]) = (len[j] + 1, j);
            }
        }
    }
    let mut keep = vec![false; n];
    let mut at = (0..n).filter(|i| len[*i] > 0).max_by_key(|i| (len[*i], n - i)).unwrap_or(usize::MAX);
    while at != usize::MAX {
        keep[at] = true;
        at = prev[at];
    }
    let mut p: Vec<i64> = vec![0; n];
    let mut i = 0;
    let mut low: Option<i64> = None;
    let mut full = false;
    while i < n {
        if keep[i] {
            p[i] = old[i].unwrap_or(0);
            low = Some(p[i]);
            i += 1;
            continue;
        }
        let end = (i..n).find(|j| keep[*j]).unwrap_or(n);
        let (count, high) = ((end - i) as i64, (end < n).then(|| old[end].unwrap_or(0)));
        let (from, step) = match (low, high) {
            (Some(l), Some(h)) => (l, (h - l) / (count + 1)),
            (Some(l), None) => (l, GAP),
            (None, Some(h)) => (h - GAP * (count + 1), GAP),
            (None, None) => (0, GAP),
        };
        full |= step < 1;
        for (k, x) in p[i..end].iter_mut().enumerate() {
            *x = from + step * (k as i64 + 1);
        }
        low = p[..end].last().copied();
        i = end;
    }
    if full {
        p = (1..=n as i64).map(|k| k * GAP).collect();
    }
    list.iter().zip(p).map(|((k, v), p)| (k.clone(), json!({ "p": p, "v": v }))).collect()
}

// ---- settings

/// The settings as [`More`] has them.
pub fn settings_out(s: &Settings, more: &mut More) {
    let pick = |s: &Settings| -> BTreeMap<String, Value> {
        let all = serde_json::to_value(s).unwrap_or_default();
        SETTINGS_THAT_TRAVEL.iter().map(|k| (k.to_string(), all[*k].clone())).filter(|(_, v)| !v.is_null()).collect()
    };
    more.spaces.insert(SETTINGS.into(), pick(s));
    more.defaults.insert(SETTINGS.into(), pick(&Settings::default()));
    more.lists.insert(PINS.into(), s.home_pins.iter().map(|id| (id.clone(), Value::Null)).collect());
    more.lists.insert(ROWS.into(), s.home_rows.iter().map(|r| (r.id.clone(), r.on.into())).collect());
}

/// `cur` with what travels. A value this version cannot read leaves that one setting as it is.
pub fn settings_in(cur: &Settings, want: &More) -> Settings {
    let mut s = cur.clone();
    for k in SETTINGS_THAT_TRAVEL {
        let Some(v) = want.spaces.get(SETTINGS).and_then(|m| m.get(k)) else { continue };
        let Ok(mut all) = serde_json::to_value(&s) else { continue };
        all[k] = v.clone();
        // the rules of a value (a known theme, a range) are in `clamped`: one it would change is of another version
        if let Some(new) = serde_json::from_value::<Settings>(all).ok().map(Settings::clamped) {
            if serde_json::to_value(&new).is_ok_and(|n| n[k] == *v) {
                s = new;
            }
        }
    }
    if let Some(l) = want.lists.get(PINS) {
        s.home_pins = l.iter().map(|x| x.0.clone()).filter(|id| good_id(id)).collect();
    }
    if let Some(l) = want.lists.get(ROWS) {
        s.home_rows = l.iter().filter_map(|(id, on)| serde_json::from_value(json!({ "id": id, "on": on.as_bool()? })).ok()).collect();
    }
    s.clamped()
}

// ---- in library.json

fn title_here<'a>(lib: &'a Value, id: &str) -> Option<&'a str> {
    ["scanned", "owned", "imported"].iter().find_map(|k| lib.get(*k)?.get(id)?.get("title")?.as_str())
}

fn min_id(sides: &Value) -> Option<String> {
    sides.as_array()?.iter().flat_map(|s| strings(Some(s))).min().map(str::to_string)
}

/// What the library holds of these spaces.
pub(crate) fn view(lib: &Value) -> Spaces {
    let mut out = Spaces::new();
    let entries = |k: &str| lib.get(k).and_then(Value::as_object).into_iter().flatten();
    let edits = || entries("userEdits").filter(|(id, _)| good_id(id));

    let touched = entries("user").filter(|(_, u)| u.as_object().is_some_and(|o| o.values().any(|v| !is_blank(v)))).map(|x| x.0);
    let names = touched.chain(edits().map(|x| x.0)).filter(|id| good_id(id) && !id.starts_with("custom:"));
    // what only the Steam family lends says something about other people: its name stays here. The scan also lists what was
    // played here once and is not installed: that alone is no reason to tell it
    let lent = |id: &str| lib["owned"][id]["family"] == true && lib["scanned"][id]["installed"] != true && lib["imported"].get(id).is_none();
    out.insert(NAMES.into(), names.filter(|id| !lent(id)).filter_map(|id| Some((id.clone(), title_here(lib, id)?.into()))).collect());

    let rules = &lib["copyRules"];
    out.insert(SPLIT.into(), strings(rules.get("split")).filter(|id| good_id(id)).map(|id| (id.to_string(), true.into())).collect());
    let first = rules["preferred"].as_object().into_iter().flatten().filter(|(id, n)| good_id(id) && n.is_u64());
    out.insert(FIRST.into(), first.map(|(id, n)| (id.clone(), n.clone())).collect());
    let joins = rules["joined"].as_array().into_iter().flatten();
    out.insert(JOIN.into(), joins.filter_map(|j| Some((min_id(j)?, j.clone()))).collect());

    let mut look = BTreeMap::new();
    for (id, e) in edits() {
        // the name of a game added by hand goes with the game
        if let Some(t) = e["title"].as_str().filter(|_| !id.starts_with("custom:")) {
            look.insert(format!("{id}|title"), t.into());
        }
        for f in PICTURES.iter().filter(|f| e[**f]["file"].is_string()) {
            let p = &e[*f];
            // without its checksum the picture cannot be named to others: that is no deletion
            let v = if p["sha"].is_string() { json!({ "h": p["sha"], "t": e_type(&p["file"]) }) } else { json!({ "file": p["file"] }) };
            look.insert(format!("{id}|{f}"), v);
        }
    }
    out.insert(LOOK.into(), look);
    out
}

fn e_type(file: &Value) -> &'static str {
    if file.as_str().is_some_and(|f| f.ends_with(".png")) {
        "png"
    } else {
        "jpg"
    }
}

/// Writes one of the spaces of [`view`] into the doc. `false`: not one of these.
pub(crate) fn capture(doc: &mut Doc, space: &str, was: &BTreeMap<String, Value>, is: &BTreeMap<String, Value>, by: By) -> bool {
    if ![NAMES, SPLIT, FIRST, JOIN, LOOK].contains(&space) {
        return false;
    }
    let regs = doc.spaces.entry(space.to_string()).or_default();
    for key in is.keys().chain(was.keys()).collect::<BTreeSet<_>>() {
        let (w, v) = (was.get(key), is.get(key));
        match space {
            // a game that left this PC still has its name
            NAMES if v.is_none() => {}
            FIRST => {
                if w == v {
                    continue;
                }
                let on = v.map(|_| Value::Bool(true));
                // choices made between two runs keep their order
                let n = v.and_then(Value::as_i64).unwrap_or(0).clamp(0, 1_000_000);
                note(regs, key, None, on.as_ref(), By { now: by.now.saturating_add(n), ..by }, n, |r, v| r.2.is_null() && v.is_null());
                if on.is_none() {
                    note(regs, key, Some(&Value::Bool(true)), None, by, 0, |r, _| r.2.is_null());
                }
            }
            LOOK if v.is_some_and(|v| v["file"].is_string()) => {}
            _ => note(regs, key, w, v, by, 0, |r, v| r.2 == *v),
        }
    }
    true
}

fn title_key(id: &str, title: &str) -> Option<String> {
    let k = crate::normalize_title(title);
    (!k.is_empty() && !crate::group::own_tile(id)).then_some(k)
}

/// Copies of one tile over all PCs: the groups of this library, and the ids other PCs have for the same titles. As a side effect the
/// names and pictures of a title become those of all its ids.
pub(crate) fn kin(lib: &Value, doc: &mut Doc, groups: &[Vec<String>]) -> Vec<Vec<String>> {
    let is_on = |space: &str, id: &str| doc.spaces.get(space).and_then(|s| s.get(id)).is_some_and(|r| r.2 == Value::Bool(true));
    let mut by_title: HashMap<String, (BTreeSet<String>, usize)> = HashMap::new();
    let here: BTreeSet<&String> = ["scanned", "owned", "imported"].iter().filter_map(|k| lib.get(*k)?.as_object()).flatten().map(|x| x.0).collect();
    let local = here.iter().filter_map(|id| Some((id.as_str(), title_here(lib, id)?, 0)));
    let names = doc.spaces.get(NAMES).into_iter().flatten().filter(|(id, _)| !here.contains(id)).filter_map(|(id, r)| Some((id.as_str(), r.2.as_str()?, 1)));
    for (id, title, elsewhere) in local.chain(names).filter(|(id, ..)| !is_on(SPLIT, id)) {
        let Some(k) = title_key(id, title) else { continue };
        let (ids, n) = by_title.entry(k).or_default();
        *n += elsewhere;
        if *n <= MAX_ELSEWHERE {
            ids.insert(id.to_string());
        }
    }
    let titles: Vec<BTreeSet<String>> = by_title.into_values().map(|x| x.0).filter(|s| s.len() > 1).collect();

    // the groups of the library were made before what is new in the doc about splitting and joining
    let joins = view(lib).remove(JOIN).unwrap_or_default();
    let regs = doc.spaces.get(JOIN);
    let set = regs.into_iter().flatten().filter(|(_, r)| !r.2.is_null()).count();
    let same = set == joins.len() && joins.iter().all(|(k, v)| regs.and_then(|r| r.get(k)).is_some_and(|r| r.2 == *v));
    let mut all: Vec<BTreeSet<String>> = titles.clone();
    if same {
        for g in groups {
            // a copy that was split elsewhere is still in its old group here
            let mut g: BTreeSet<String> = g.iter().filter(|id| !is_on(SPLIT, id) || is_in(&joins, id)).cloned().collect();
            all.retain(|x| {
                let hit = !x.is_disjoint(&g);
                if hit {
                    g.extend(x.iter().cloned());
                }
                !hit
            });
            if g.len() > 1 {
                all.push(g);
            }
        }
    }

    // a join keeps the looks of its games apart, a title does not
    if let Some(look) = doc.spaces.get_mut(LOOK).filter(|l| !l.is_empty()) {
        for ids in &titles {
            for f in PICTURES.iter().chain(&["title"]) {
                let mut best = Regs::new();
                for r in ids.iter().filter_map(|id| look.get(&format!("{id}|{f}"))) {
                    merge_regs(&mut best, &Regs::from([(String::new(), r.clone())]));
                }
                let Some(r) = best.remove("") else { continue };
                for id in ids.iter().filter(|id| *f != "title" || !id.starts_with("custom:")) {
                    merge_regs(look, &Regs::from([(format!("{id}|{f}"), r.clone())]));
                }
            }
        }
    }
    all.into_iter().map(|s| s.into_iter().collect()).collect()
}

fn is_in(joins: &BTreeMap<String, Value>, id: &str) -> bool {
    joins.values().any(|j| j.as_array().into_iter().flatten().any(|s| strings(Some(s)).any(|x| x == id)))
}

pub(crate) fn good_title(t: &str) -> bool {
    !t.trim().is_empty() && t.chars().count() <= 120 && !t.chars().any(char::is_control)
}

/// Puts these spaces of the doc into the library.
pub(crate) fn apply(top: &mut Obj, old: &Doc, new: &Doc, all: bool, pics: &Pictures) {
    apply_names(top, new);
    apply_rules(top, old, new, all);
    apply_looks(top, new, pics);
}

/// Titles of games only other PCs have: the play log and the hours of a tile need them.
fn apply_names(top: &mut Obj, new: &Doc) {
    let here = |id: &str| ["scanned", "owned", "imported"].iter().any(|k| top.get(*k).and_then(|m| m.get(id)).is_some());
    let regs = new.spaces.get(NAMES).into_iter().flatten();
    let names: Obj = regs
        .filter(|(id, r)| good_id(id) && !here(id) && r.2.as_str().is_some_and(|t| t.chars().count() <= 300))
        .map(|(id, r)| (id.clone(), r.2.clone()))
        .collect();
    if names.is_empty() {
        top.remove("elsewhere");
    } else {
        top.insert("elsewhere".into(), Value::Object(names));
    }
}

fn apply_rules(top: &mut Obj, old: &Doc, new: &Doc, all: bool) {
    let none = Regs::new();
    let regs = |s: &str| new.spaces.get(s).unwrap_or(&none);
    let changed = |s: &'static str| {
        let before = old.spaces.get(s);
        regs(s).iter().filter(move |(k, r)| all || before.and_then(|b| b.get(*k)) != Some(*r)).map(|(k, r)| (k.clone(), r.2.clone())).collect::<Vec<_>>()
    };
    let (split, join, first) = (changed(SPLIT), changed(JOIN), changed(FIRST));
    if split.is_empty() && join.is_empty() && first.is_empty() {
        return;
    }
    let before = top.get("copyRules").cloned();
    let mut rules = before.clone().filter(Value::is_object).unwrap_or_else(|| json!({}));
    let r = rules.as_object_mut().expect("just made an object");

    let mut ids: BTreeSet<String> = strings(r.get("split")).map(str::to_string).collect();
    for (id, v) in split.into_iter().filter(|(id, _)| good_id(id)) {
        if v == Value::Bool(true) {
            ids.insert(id);
        } else {
            ids.remove(&id);
        }
    }
    let mut joined = r.get("joined").and_then(Value::as_array).cloned().unwrap_or_default();
    for (key, v) in join {
        let at = joined.iter().position(|j| min_id(j).as_deref() == Some(&key));
        let ok = min_id(&v).as_deref() == Some(&key) && v.as_array().is_some_and(|s| s.len() > 1 && s.iter().flat_map(|x| strings(Some(x))).all(good_id));
        match at {
            Some(i) if ok => joined[i] = v,
            None if ok => joined.push(v),
            Some(i) if v.is_null() => drop(joined.remove(i)),
            _ => {}
        }
    }
    r.insert("split".into(), json!(ids));
    r.insert("joined".into(), joined.into());

    if !first.is_empty() {
        let mut order: Vec<(&String, &Reg)> = regs(FIRST).iter().filter(|(id, r)| good_id(id) && r.2 == Value::Bool(true)).collect();
        order.sort_by(|a, b| (a.1 .0, &a.1 .1, a.0).cmp(&(b.1 .0, &b.1 .1, b.0)));
        let mut now: Vec<(u64, &String)> =
            r.get("preferred").and_then(Value::as_object).into_iter().flatten().map(|(id, n)| (n.as_u64().unwrap_or(0), id)).collect();
        now.sort();
        if !now.iter().map(|x| x.1).eq(order.iter().map(|x| x.0)) {
            let ranks: Obj = order.iter().enumerate().map(|(i, (id, _))| ((*id).clone(), (i as u64 + 1).into())).collect();
            r.insert("preferred".into(), Value::Object(ranks));
        }
    }
    let empty = r.values().all(is_blank);
    if empty {
        top.remove("copyRules");
    } else if serde_json::from_value::<crate::store::copies::CopyRules>(rules.clone()).is_ok() && before.as_ref() != Some(&rules) {
        top.insert("copyRules".into(), rules);
    }
}

/// Every look is compared, not only what is new: a picture may arrive later than the word of it.
fn apply_looks(top: &mut Obj, new: &Doc, pics: &Pictures) {
    let Some(regs) = new.spaces.get(LOOK) else { return };
    let mut by_id: BTreeMap<&str, Vec<(&str, &Value)>> = BTreeMap::new();
    for (k, r) in regs {
        if let Some((id, f)) = k.rsplit_once('|').filter(|(id, _)| good_id(id)) {
            by_id.entry(id).or_default().push((f, &r.2));
        }
    }
    let edits = slot(top, "userEdits");
    let mut changes: BTreeMap<&str, Value> = BTreeMap::new();
    for (id, fields) in by_id {
        let cur = edits.get(id).cloned().unwrap_or_else(|| json!({}));
        let mut e = cur.clone();
        let Some(o) = e.as_object_mut() else { continue };
        for (f, v) in fields {
            if f == "title" {
                match v.as_str() {
                    Some(t) if good_title(t) && !id.starts_with("custom:") => drop(o.insert(f.into(), t.into())),
                    None if v.is_null() && !id.starts_with("custom:") => drop(o.remove(f)),
                    _ => {}
                }
            } else if PICTURES.contains(&f) {
                if v.is_null() {
                    o.remove(f);
                } else if let Some((h, (file, w, height))) = v["h"].as_str().and_then(|h| Some((h, pics.get(h)?))) {
                    if o.get(f).is_none_or(|p| p["sha"] != h) {
                        o.insert(f.into(), json!({ "file": file, "width": w, "height": height, "sha": h }));
                    }
                }
            }
        }
        if e != cur {
            changes.insert(id, e);
        }
    }
    // copies with the same edit share its number
    let mut next = edits.values().filter_map(|e| e["n"].as_u64()).max().unwrap_or(0);
    let mut numbers: HashMap<String, u64> = HashMap::new();
    for (id, mut e) in changes {
        let o = e.as_object_mut().expect("made of an object");
        o.remove("n");
        if o.is_empty() {
            edits.remove(id);
            continue;
        }
        let n = *numbers.entry(Value::Object(o.clone()).to_string()).or_insert_with(|| {
            next += 1;
            next
        });
        o.insert("n".into(), n.into());
        edits.insert(id.to_string(), e);
    }
    if edits.is_empty() {
        top.remove("userEdits");
    }
}

/// Checksums of the pictures any of the docs names, also in a word that is not the newest.
pub fn pictures_in_use(docs: &[&Doc]) -> BTreeSet<String> {
    docs.iter().filter_map(|d| d.spaces.get(LOOK)).flatten().filter_map(|(_, r)| r.2["h"].as_str().map(str::to_string)).collect()
}

/// The pictures the docs name, newest word per game only: checksum and kind. What is not in `have` has to be fetched.
pub fn pictures_named(docs: &[&Doc]) -> BTreeMap<String, String> {
    let mut regs = Regs::new();
    docs.iter().filter_map(|d| d.spaces.get(LOOK)).for_each(|r| merge_regs(&mut regs, r));
    let good = |h: &str| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase());
    regs.values()
        .filter_map(|r| Some((r.2["h"].as_str().filter(|h| good(h))?.to_string(), if r.2["t"] == "png" { "png" } else { "jpg" }.to_string())))
        .collect()
}

#[cfg(test)]
#[path = "syncmore_tests.rs"]
mod tests;
