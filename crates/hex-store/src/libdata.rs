//! The part of the library the user made, as one JSON value for backups: favourites, hidden games, statuses, collections, play
//! time and sessions, games added by hand, chosen pictures. What a scan or an account brings back by itself is left out, and so
//! is every path except those of games added by hand.
//!
//! It works on the JSON of `library.json`, not on its types, so a new field of `UserState` travels without any change here.
//! A new top-level key of `library.json` joins with one line in [`KEYS`].

use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub(crate) type Obj = Map<String, Value>;

/// How a key of `library.json` is carried.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Rule {
    /// `user`: game id -> `UserState`.
    User,
    /// A list of names, compared without case.
    Names,
    /// Game id -> Steam app id; merging adds what is missing.
    Links,
    /// `{ items: [{ id }] }`; merging adds the items whose id is missing.
    Items,
    /// Game id -> unix time; the earliest known one.
    Earliest,
    /// Games known from an import, carried without their picture files.
    Imported,
    /// Games added by hand: title and definition.
    Custom,
    /// Which copy starts, split and joined games. Merging adds the choices about games that have none here.
    Copies,
}

const KEYS: &[(&str, Rule)] = &[
    // names before users: a game's collections are matched against the list
    ("collections", Rule::Names),
    ("user", Rule::User),
    ("smartCollections", Rule::Items),
    ("custom", Rule::Custom),
    ("artLinks", Rule::Links),
    ("imported", Rule::Imported),
    ("firstSeen", Rule::Earliest),
    ("copyRules", Rule::Copies),
];

/// With this many sessions the play log may have been compacted (old ones merged or dropped, their time kept in the total).
const MAYBE_COMPACTED: usize = 1000;

/// What the pure functions need to know about this PC.
pub struct Here<'a> {
    pub home: String,
    pub exists: &'a dyn Fn(&str) -> bool,
}

const HOME: &str = "%USERPROFILE%";

impl Here<'_> {
    /// The user's folder is written as a placeholder: the name in it is private and differs on another PC.
    pub fn portable(&self, p: &str) -> String {
        match p.get(..self.home.len()) {
            Some(h) if !self.home.is_empty() && h.eq_ignore_ascii_case(&self.home) && p[h.len()..].starts_with(['\\', '/']) => {
                format!("{HOME}{}", &p[h.len()..])
            }
            _ => p.to_string(),
        }
    }
    pub fn local(&self, p: &str) -> String {
        match p.strip_prefix(HOME) {
            Some(rest) if !self.home.is_empty() => format!("{}{rest}", self.home),
            _ => p.to_string(),
        }
    }
}

fn obj<'a>(v: &'a Value, key: &str) -> Option<&'a Obj> {
    v.get(key).and_then(Value::as_object)
}

fn ids(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_object).into_iter().flatten().map(|(k, _)| k.clone()).collect()
}

fn names_of(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array).into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect()
}

pub(crate) fn slot<'a>(m: &'a mut Obj, key: &str) -> &'a mut Obj {
    let v = m.entry(key).or_insert_with(|| json!({}));
    if !v.is_object() {
        *v = json!({});
    }
    v.as_object_mut().expect("just made an object")
}

/// Nothing set: `false`, `0`, `null`, empty text or list.
pub(crate) fn is_blank(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::Bool(b) => !b,
        Value::Number(n) => n.as_f64() == Some(0.0),
        Value::String(s) => s.is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.is_empty(),
    }
}

/// A field that could hold a secret, whatever a later version calls it. Ids (`steam:1`) are not field names.
pub(crate) fn secret_name(k: &str) -> bool {
    !k.contains(':') && (secret_text(k) || ["cookie", "credential"].iter().any(|w| k.to_ascii_lowercase().contains(w)))
}

/// Removes fields that look like secrets, at any depth. Backups name their contents explicitly; this is the second lock.
pub fn scrub(v: &mut Value) {
    match v {
        Value::Object(o) => {
            o.retain(|k, _| !secret_name(k));
            o.values_mut().for_each(scrub);
        }
        Value::Array(a) => a.iter_mut().for_each(scrub),
        _ => {}
    }
}

/// A place on this PC. Not a text that merely mentions one.
fn is_path(v: &Value) -> bool {
    let Some(b) = v.as_str().map(str::as_bytes) else { return false };
    b.starts_with(b"\\\\")
        || b.starts_with(b"file:")
        || (b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/'))
        || (b.starts_with(b"/") && b[1..].contains(&b'/'))
}

/// `UserState` fields with the user's own words. They travel whatever they look like: a note may begin with a path.
pub(crate) const OWN_WORDS: &str = "note";

/// Removes fields that hold a path, at any depth: a path of one PC means nothing, or something else, on another.
pub fn drop_paths(v: &mut Value) {
    match v {
        Value::Object(o) => {
            o.retain(|k, v| k == OWN_WORDS || !is_path(v));
            o.values_mut().for_each(drop_paths);
        }
        Value::Array(a) => {
            a.retain(|v| !is_path(v));
            a.iter_mut().for_each(drop_paths);
        }
        _ => {}
    }
}

/// Text (launch arguments, a field name) that may be about a sign-in code or a password.
pub fn secret_text(s: &str) -> bool {
    let s = s.to_ascii_lowercase();
    ["token", "secret", "password", "passwd", "auth", "apikey", "api_key"].iter().any(|w| s.contains(w))
}

// ---- out

pub fn export(lib: &Value, here: &Here) -> Value {
    let mut out = Obj::new();
    for (key, rule) in KEYS {
        let Some(v) = lib.get(*key).filter(|v| !is_blank(v)) else { continue };
        let v = match rule {
            Rule::User => {
                let mut v = Value::Object(v.as_object().into_iter().flatten().filter(|(_, u)| has_data(u)).map(|(k, u)| (k.clone(), u.clone())).collect());
                drop_paths(&mut v);
                v
            }
            Rule::Imported => Value::Object(v.as_object().into_iter().flatten().map(|(k, g)| (k.clone(), imported_only(g))).collect()),
            Rule::Custom => {
                let one = |id: &String, d: &Value| json!({ "title": lib["scanned"][id]["title"], "def": custom_def(d, &|p| here.portable(p)) });
                Value::Object(v.as_object().into_iter().flatten().map(|(id, d)| (id.clone(), one(id, d))).collect())
            }
            _ => v.clone(),
        };
        out.insert((*key).into(), v);
    }
    // which keys this version knows: a known key that is missing was empty, an unknown one says nothing
    out.insert("keys".into(), KEYS.iter().map(|k| k.0).collect::<Vec<_>>().into());
    let mut out = Value::Object(out);
    scrub(&mut out);
    out
}

fn has_data(u: &Value) -> bool {
    u.as_object().is_some_and(|o| o.values().any(|v| !is_blank(v)))
}

fn imported_only(g: &Value) -> Value {
    let mut o = Obj::new();
    for k in ["source", "nativeId", "title", "playtimeSecs", "lastPlayed"] {
        o.insert(k.into(), g[k].clone());
    }
    o.insert("installed".into(), false.into());
    Value::Object(o)
}

fn custom_def(d: &Value, path: &dyn Fn(&str) -> String) -> Value {
    let mut d = d.clone();
    for k in ["target", "cwd", "sourceFile"] {
        if let Some(s) = d.get(k).and_then(Value::as_str) {
            d[k] = path(s).into();
        }
    }
    if let Some(a) = d.get_mut("args").and_then(Value::as_array_mut) {
        if a.iter().any(|x| x.as_str().is_some_and(secret_text)) {
            a.clear();
        }
        for x in a {
            if let Some(s) = x.as_str() {
                *x = path(s).into();
            }
        }
    }
    d
}

// ---- in

pub fn good_id(id: &str) -> bool {
    id.len() <= 300 && id.split_once(':').is_some_and(|(a, b)| !a.is_empty() && !b.is_empty()) && !id.chars().any(char::is_control)
}

pub(crate) fn good_name(s: &str) -> bool {
    !s.trim().is_empty() && s.chars().count() <= 80 && !s.chars().any(char::is_control)
}

/// Puts `part` (made by [`export`], maybe by another version, maybe edited by hand) into `lib`. Merging keeps what is there and
/// adds what is missing; replacing makes these keys exactly what the file says (except where games come from and when they were
/// first seen: that is only added). Entries that make no sense are skipped; the return value is their number.
pub fn restore(lib: &mut Value, part: &Value, replace: bool, here: &Here) -> usize {
    if !lib.is_object() {
        *lib = json!({});
    }
    let top = lib.as_object_mut().expect("just checked");
    let known = names_of(part.get("keys"));
    let mut bad = 0;
    for (key, rule) in KEYS {
        if replace && (part.get(*key).is_some() || known.iter().any(|k| k == key)) {
            clear(top, key, *rule);
        }
    }
    for (key, rule) in KEYS {
        let Some(new) = part.get(*key) else { continue };
        let entries = || new.as_object().into_iter().flatten();
        match rule {
            Rule::Names => {
                let mut names = names_of(top.get(*key));
                for n in new.as_array().into_iter().flatten() {
                    match n.as_str().filter(|n| good_name(n)) {
                        Some(n) => drop(canonical(&mut names, n)),
                        None => bad += 1,
                    }
                }
                top.insert((*key).into(), json!(names));
            }
            Rule::User => {
                let mut names = names_of(top.get("collections"));
                let users = slot(top, key);
                for (id, u) in entries() {
                    let ok = good_id(id) && u.is_object() && serde_json::from_value::<hex_core::UserState>(u.clone()).is_ok();
                    let Some(u) = u.as_object().filter(|_| ok) else {
                        bad += 1;
                        continue;
                    };
                    let mut u = Value::Object(u.clone());
                    drop_paths(&mut u);
                    let Value::Object(mut u) = u else { continue };
                    let mine: Vec<String> = names_of(u.get("collections")).iter().filter(|n| good_name(n)).map(|n| canonical(&mut names, n)).collect();
                    u.insert("collections".into(), json!(mine));
                    merge_user(slot(users, id), &u);
                }
                top.insert("collections".into(), json!(names));
            }
            Rule::Links | Rule::Earliest | Rule::Imported => {
                let cur = slot(top, key);
                for (id, v) in entries() {
                    let ok = good_id(id)
                        && match rule {
                            Rule::Imported => serde_json::from_value::<hex_core::ScannedGame>(imported_only(v)).is_ok_and(|g| g.id() == *id),
                            Rule::Earliest => v.as_i64().is_some_and(|t| t >= 0),
                            _ => v.as_u64().is_some_and(|n| n <= u64::from(u32::MAX)),
                        };
                    if !ok {
                        bad += 1;
                        continue;
                    }
                    let take = match (rule, cur.get(id).map(|o| o.as_i64().unwrap_or(0))) {
                        (_, None) => true,
                        // 0 = "was there before Hex counted"; a real date says more
                        (Rule::Earliest, Some(o)) => v.as_i64().is_some_and(|t| t > 0 && (o == 0 || t < o)),
                        _ => false,
                    };
                    if take {
                        cur.insert(id.clone(), if *rule == Rule::Imported { imported_only(v) } else { v.clone() });
                    }
                }
            }
            Rule::Copies => {
                // the store would read a wrong shape as "no rules" and lose the ones that are here
                match new.as_object().filter(|_| serde_json::from_value::<crate::store::copies::CopyRules>(new.clone()).is_ok()) {
                    Some(new) => merge_copies(slot(top, key), new),
                    None => bad += 1,
                }
            }
            Rule::Items => {
                let Some(add) = new.get("items").and_then(Value::as_array) else {
                    bad += 1;
                    continue;
                };
                let cur = top.entry(*key).or_insert(Value::Null);
                if cur.is_null() {
                    *cur = new.clone();
                    cur["items"] = json!([]);
                }
                // an unknown shape belongs to a newer version: left alone
                let Some(items) = cur.get_mut("items").and_then(Value::as_array_mut) else { continue };
                for it in add {
                    if !items.iter().any(|x| x == it || (x["id"].is_string() && x["id"] == it["id"])) {
                        items.push(it.clone());
                    }
                }
            }
            Rule::Custom => {
                for (id, g) in entries() {
                    let title = g["title"].as_str().map(|t| t.split_whitespace().collect::<Vec<_>>().join(" ")).unwrap_or_default();
                    let def = custom_def(&g["def"], &|p| here.local(p));
                    let ok = id.starts_with("custom:") && good_id(id) && !title.is_empty() && title.chars().count() <= 120;
                    if !ok || !crate::custom::is_valid_def(&def) {
                        bad += 1;
                    } else if !slot(top, key).contains_key(id) {
                        insert_custom(top, id, &title, def);
                    }
                }
            }
        }
    }
    own_smart_names(top);
    bad
}

/// Ordinary and smart collections share one list of names; a smart one that met its name in the file gets a number.
fn own_smart_names(top: &mut Obj) {
    let mut taken: BTreeSet<String> = names_of(top.get("collections")).iter().map(|n| n.to_lowercase()).collect();
    let items = top.get_mut("smartCollections").and_then(|v| v.get_mut("items")).and_then(Value::as_array_mut);
    for it in items.into_iter().flatten() {
        let Some(name) = it["name"].as_str().map(str::to_string) else { continue };
        if !taken.insert(name.to_lowercase()) {
            let free = (2..).map(|i| format!("{name} ({i})")).find(|n| taken.insert(n.to_lowercase()));
            it["name"] = json!(free);
        }
    }
}

/// The name as the list already spells it; a new one is added.
fn canonical(names: &mut Vec<String>, n: &str) -> String {
    let low = n.to_lowercase();
    if let Some(x) = names.iter().find(|x| x.to_lowercase() == low) {
        return x.clone();
    }
    names.push(n.to_string());
    n.to_string()
}

fn clear(top: &mut Obj, key: &str, rule: Rule) {
    match rule {
        // Every known game keeps an entry with nothing set: "cleared" is not the same as "never heard of" (sync relies on it).
        Rule::User => slot(top, key).values_mut().for_each(|u| *u = json!({})),
        Rule::Custom => {
            for id in ids(top.get(key)) {
                let user = slot(top, "user").get(&id).cloned();
                remove_custom(top, &id);
                // the file may bring this game back with the state it has there; without a state it is gone for good
                if user.is_some_and(|u| has_data(&u)) {
                    slot(top, "user").remove(&id);
                }
            }
        }
        // an unknown shape belongs to a newer version: left alone
        Rule::Items => {
            if let Some(items) = top.get_mut(key).and_then(|v| v.get_mut("items")).filter(|v| v.is_array()) {
                *items = json!([]);
            }
        }
        Rule::Names => drop(top.insert(key.into(), json!([]))),
        Rule::Links => {
            // the pictures of a link go with it
            for id in ids(top.get(key)) {
                slot(top, "art").remove(&id);
            }
            top.insert(key.into(), json!({}));
        }
        Rule::Copies => drop(top.remove(key)),
        Rule::Earliest | Rule::Imported => {}
    }
}

/// What the user decided here about a game stays; choices about other games are added, older than the ones here.
fn merge_copies(cur: &mut Obj, new: &Obj) {
    let sides = |v: &Value| -> BTreeSet<String> { v.as_array().into_iter().flatten().flat_map(|s| names_of(Some(s))).collect() };
    let joins = |o: &Obj| o.get("joined").and_then(Value::as_array).cloned().unwrap_or_default();
    let ranks = |o: &Obj| -> Vec<(u64, String)> {
        o.get("preferred").and_then(Value::as_object).into_iter().flatten().map(|(k, n)| (n.as_u64().unwrap_or(0), k.clone())).collect()
    };
    let (mut split, mut joined) = (names_of(cur.get("split")), joins(cur));
    let shaped: BTreeSet<String> = split.iter().cloned().chain(joined.iter().flat_map(sides)).collect();
    // the highest number is the newest choice
    let old = ranks(cur);
    let mut add: Vec<_> = ranks(new).into_iter().filter(|(_, id)| good_id(id) && !old.iter().any(|o| o.1 == *id)).collect();
    add.sort();
    let mut all = Obj::new();
    for (i, (_, id)) in add.iter().enumerate() {
        all.insert(id.clone(), (i as u64 + 1).into());
    }
    for (n, id) in old {
        all.insert(id, n.saturating_add(add.len() as u64).into());
    }
    split.extend(names_of(new.get("split")).into_iter().filter(|id| good_id(id) && !shaped.contains(id)));
    joined.extend(joins(new).into_iter().filter(|j| {
        let ids = sides(j);
        ids.iter().all(|id| good_id(id)) && ids.is_disjoint(&shaped)
    }));
    for (k, v) in new {
        cur.entry(k.clone()).or_insert_with(|| v.clone());
    }
    cur.insert("preferred".into(), Value::Object(all));
    cur.insert("split".into(), split.into());
    cur.insert("joined".into(), joined.into());
}

/// `CopyRules::forget` on the JSON.
fn forget_copy(rules: &mut Obj, id: &str) {
    let drop_id = |v: &mut Value| {
        if let Some(a) = v.as_array_mut() {
            a.retain(|x| x != id);
        }
    };
    if let Some(p) = rules.get_mut("preferred").and_then(Value::as_object_mut) {
        p.remove(id);
    }
    if let Some(s) = rules.get_mut("split") {
        drop_id(s);
    }
    if let Some(all) = rules.get_mut("joined").and_then(Value::as_array_mut) {
        for sides in all.iter_mut().filter_map(Value::as_array_mut) {
            sides.iter_mut().for_each(drop_id);
            sides.retain(|s| !is_blank(s));
        }
        all.retain(|j| j.as_array().is_none_or(|j| j.len() > 1));
    }
}

pub(crate) fn insert_custom(top: &mut Obj, id: &str, title: &str, def: Value) {
    let native = id.trim_start_matches("custom:");
    let mut g = json!({ "source": "custom", "nativeId": native, "title": title, "installed": true });
    if def["kind"] == "exe" {
        let p = Path::new(def["target"].as_str().unwrap_or_default());
        g["installDir"] = json!(p.parent().filter(|d| !d.as_os_str().is_empty()));
        g["exeHint"] = json!(p.file_name().map(|n| n.to_string_lossy()));
    }
    slot(top, "scanned").insert(id.into(), g);
    slot(top, "custom").insert(id.into(), def);
}

/// The same keys as `Store::remove_custom`.
pub(crate) fn remove_custom(top: &mut Obj, id: &str) {
    for k in ["custom", "scanned", "user", "art", "firstSeen", "artLinks", "linkTried", "userEdits"] {
        if let Some(m) = top.get_mut(k).and_then(Value::as_object_mut) {
            m.remove(id);
        }
    }
    if let Some(r) = top.get_mut("copyRules").and_then(Value::as_object_mut) {
        forget_copy(r, id);
    }
}

/// One game's state: what is set here stays, what is missing comes from the file, play time never shrinks and is never counted
/// twice for the same session.
fn merge_user(cur: &mut Obj, new: &Obj) {
    let num = |o: &Obj, k: &str| o.get(k).and_then(Value::as_u64).unwrap_or(0);
    let (total, sessions) = merge_play((num(cur, "playtimeSecs"), sessions_of(cur)), (num(new, "playtimeSecs"), sessions_of(new)));
    let last = cur.get("lastPlayed").and_then(Value::as_i64).max(new.get("lastPlayed").and_then(Value::as_i64));
    let mut names = names_of(cur.get("collections"));
    for n in names_of(new.get("collections")) {
        if !names.contains(&n) {
            names.push(n);
        }
    }
    // finished here since the backup was made: it does not go back into "Play next"
    let over = crate::playnext::is_over(cur.get("status").and_then(Value::as_str));
    for (k, v) in new.iter().filter(|(k, _)| !(over && *k == "playNext")) {
        if cur.get(k).is_none_or(is_blank) {
            cur.insert(k.clone(), v.clone());
        }
    }
    cur.insert("playtimeSecs".into(), total.into());
    cur.insert("lastPlayed".into(), json!(last));
    cur.insert("collections".into(), names.into());
    cur.insert("sessions".into(), sessions_json(&sessions));
}

pub(crate) fn sessions_of(u: &Obj) -> BTreeMap<i64, u64> {
    let mut m = BTreeMap::new();
    for s in u.get("sessions").and_then(Value::as_array).into_iter().flatten() {
        if let (Some(a), Some(n)) = (s["start"].as_i64(), s["secs"].as_u64()) {
            let e = m.entry(a).or_insert(0);
            *e = n.max(*e);
        }
    }
    m
}

pub(crate) fn sessions_json(m: &BTreeMap<i64, u64>) -> Value {
    m.iter().map(|(start, secs)| json!({ "start": start, "secs": secs })).collect::<Vec<_>>().into()
}

pub(crate) fn sum(m: &BTreeMap<i64, u64>) -> u64 {
    m.values().fold(0, |a, s| a.saturating_add(*s))
}

/// Total seconds and the sessions behind them.
type Play = (u64, BTreeMap<i64, u64>);

/// Two histories of one game. A session is known by its start, so the same history restored twice adds nothing.
fn merge_play(a: Play, b: Play) -> Play {
    const DAY: i64 = 86_400;
    let on_day = |m: &BTreeMap<i64, u64>, d: i64| -> BTreeMap<i64, u64> { m.range(d * DAY..(d + 1) * DAY).map(|(s, n)| (*s, *n)).collect() };
    let mut all = a.1.clone();
    let days: BTreeSet<i64> = b.1.keys().map(|s| s.div_euclid(DAY)).collect();
    for d in days {
        let (x, y) = (on_day(&a.1, d), on_day(&b.1, d));
        // the same start with another length: one side merged that day into a single entry, so the fuller day is the truth
        if x.iter().any(|(s, n)| y.get(s).is_some_and(|m| m != n)) {
            if sum(&y) > sum(&x) {
                all.retain(|s, _| !x.contains_key(s));
                all.extend(y);
            }
        } else {
            all.extend(y);
        }
    }
    // Time outside the sessions: an import, or old sessions a long play log dropped. The other side may still list those.
    let rest = |x: &Play, other: &Play| {
        let own = x.0.saturating_sub(sum(&x.1));
        if x.1.len() < MAYBE_COMPACTED {
            return own;
        }
        let first = x.1.keys().next().copied().unwrap_or(i64::MAX);
        own.saturating_sub(other.1.range(..first).fold(0u64, |n, s| n.saturating_add(*s.1)))
    };
    let total = sum(&all).saturating_add(rest(&a, &b).max(rest(&b, &a)));
    (total.max(a.0).max(b.0), all)
}

// ---- what is in it, what would change (for the question before a restore)

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Contents {
    /// Games with anything set or played.
    pub games: usize,
    pub favorites: usize,
    pub statuses: usize,
    pub collections: usize,
    pub play_secs: u64,
    pub custom: usize,
    /// Games added by hand whose file is not on this PC.
    pub custom_missing: usize,
}

pub fn contents(part: &Value, here: &Here) -> Contents {
    let users: Vec<&Obj> = obj(part, "user").into_iter().flatten().filter_map(|(_, u)| u.as_object()).collect();
    let set = |k: &str| users.iter().filter(|u| u.get(k).is_some_and(|v| !is_blank(v))).count();
    let custom: Vec<&Value> = obj(part, "custom").into_iter().flatten().map(|(_, g)| &g["def"]).collect();
    let items = part["smartCollections"]["items"].as_array().map_or(0, Vec::len);
    let missing = |d: &&&Value| d["kind"] == "exe" && !(here.exists)(&here.local(d["target"].as_str().unwrap_or_default()));
    Contents {
        games: users.iter().filter(|u| u.values().any(|v| !is_blank(v))).count(),
        favorites: set("favorite"),
        statuses: set("status"),
        collections: part["collections"].as_array().map_or(0, Vec::len) + items,
        play_secs: users.iter().fold(0, |n, u| n.saturating_add(u.get("playtimeSecs").and_then(Value::as_u64).unwrap_or(0))),
        custom: custom.len(),
        custom_missing: custom.iter().filter(missing).count(),
    }
}

/// A game added by hand as it would be after a restore: what Hex would start for it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct OwnGame {
    pub title: String,
    pub program: String,
    pub args: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Effect {
    /// Games that get something.
    pub games: usize,
    /// Games that lose something they have now.
    pub games_losing: usize,
    pub collections_added: usize,
    pub collections_removed: usize,
    pub custom_added: usize,
    pub custom_removed: usize,
    /// Games added by hand that are new or would start something else than now.
    pub own: Vec<OwnGame>,
}

/// Whether `y` has something `x` has not.
fn gains(x: &Obj, y: &Obj) -> bool {
    y.iter().any(|(k, v)| {
        let old = x.get(k).unwrap_or(&Value::Null);
        match (v, old) {
            _ if v == old || is_blank(v) => false,
            (Value::Number(n), Value::Number(o)) => n.as_f64() > o.as_f64(),
            (Value::Array(n), Value::Array(o)) => n.iter().any(|i| !o.contains(i)),
            _ => true,
        }
    })
}

pub fn effect(before: &Value, after: &Value) -> Effect {
    let none = Obj::new();
    let (a, b) = (obj(before, "user").unwrap_or(&none), obj(after, "user").unwrap_or(&none));
    let mut e = Effect::default();
    for id in a.keys().chain(b.keys()).collect::<BTreeSet<_>>() {
        let (x, y) = (a.get(id).and_then(Value::as_object).unwrap_or(&none), b.get(id).and_then(Value::as_object).unwrap_or(&none));
        e.games += usize::from(gains(x, y));
        e.games_losing += usize::from(gains(y, x));
    }
    let names = |v: &Value| -> BTreeSet<String> {
        let items = v["smartCollections"]["items"].as_array().into_iter().flatten().filter_map(|x| x["id"].as_str()).map(|s| format!("\0{s}"));
        names_of(v.get("collections")).iter().map(|n| n.to_lowercase()).chain(items).collect()
    };
    let (x, y) = (names(before), names(after));
    e.collections_added = y.difference(&x).count();
    e.collections_removed = x.difference(&y).count();
    let set = |v: &Value| -> BTreeSet<String> { ids(v.get("custom")).into_iter().collect() };
    let (x, y) = (set(before), set(after));
    e.custom_added = y.difference(&x).count();
    e.custom_removed = x.difference(&y).count();
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    e.own = obj(after, "custom")
        .into_iter()
        .flatten()
        .filter(|(id, def)| before["custom"].get(id.as_str()) != Some(*def))
        .map(|(id, def)| OwnGame {
            title: text(&after["scanned"][id.as_str()]["title"]),
            program: text(&def["target"]),
            args: def["args"].as_array().into_iter().flatten().map(text).collect(),
        })
        .collect();
    e
}

#[cfg(test)]
mod tests {
    use super::*;

    fn here() -> Here<'static> {
        Here { home: "C:\\Users\\Ann".into(), exists: &|p| p.contains("here") }
    }

    fn lib() -> Value {
        json!({
            "scanned": {
                "steam:1": { "source": "steam", "nativeId": "1", "title": "One", "installed": true, "cover": "C:\\Users\\Ann\\c.png" },
                "custom:aa": { "source": "custom", "nativeId": "aa", "title": "Mine", "installed": true, "installDir": "C:\\Users\\Ann\\g" },
            },
            "owned": {}, "art": { "steam:1": { "cover": "x" } }, "heroChecks": {}, "launchers": [],
            "imported": { "gog:5": { "source": "gog", "nativeId": "5", "title": "Five", "installed": true, "cover": "C:\\p\\5.png", "playtimeSecs": 9 } },
            "collections": ["Co-op", "Empty"],
            "user": {
                "steam:1": { "favorite": true, "hidden": false, "status": "done", "collections": ["Co-op"], "playtimeSecs": 700, "lastPlayed": 500,
                    "sessions": [{ "start": 100, "secs": 200 }, { "start": 400, "secs": 100 }], "note": "from the future", "authToken": "abc" },
                "steam:2": { "favorite": false, "hidden": false, "status": null, "collections": [], "playtimeSecs": 0, "lastPlayed": null, "sessions": [] },
            },
            "smartCollections": { "version": 1, "items": [{ "id": "ff", "name": "Short", "rules": { "genre": 3 } }] },
            "custom": { "custom:aa": { "kind": "exe", "target": "C:\\Users\\Ann\\g\\here.exe", "cwd": "C:\\Users\\Ann\\g", "args": ["-w"], "sourceFile": "C:\\Users\\Ann\\g\\here.exe" } },
            "artLinks": { "custom:aa": 77 }, "firstSeen": { "steam:1": 50, "steam:2": 0 }, "linkTried": {}, "syncRev": 4,
        })
    }

    #[test]
    fn everything_the_user_made_survives_a_round_trip_into_an_empty_library() {
        let part = export(&lib(), &here());
        let text = part.to_string();
        assert!(!text.contains("Ann") && !text.contains("authToken") && !text.contains(".png") && !text.contains("syncRev"), "{text}");
        for replace in [false, true] {
            let mut fresh = json!({});
            let other = Here { home: "D:\\Home\\Bob".into(), exists: &|_| false };
            assert_eq!(restore(&mut fresh, &part, replace, &other), 0);
            let u = &fresh["user"]["steam:1"];
            assert_eq!((&u["favorite"], &u["status"], &u["playtimeSecs"]), (&json!(true), &json!("done"), &json!(700)));
            assert_eq!((&u["lastPlayed"], &u["note"], &u["collections"]), (&json!(500), &json!("from the future"), &json!(["Co-op"])));
            assert_eq!(u["sessions"].as_array().unwrap().len(), 2);
            assert_eq!(fresh["collections"], json!(["Co-op", "Empty"]));
            assert_eq!(fresh["smartCollections"], lib()["smartCollections"]);
            assert_eq!(fresh["custom"]["custom:aa"]["target"], "D:\\Home\\Bob\\g\\here.exe");
            assert_eq!((&fresh["scanned"]["custom:aa"]["title"], &fresh["artLinks"]["custom:aa"]), (&json!("Mine"), &json!(77)));
            assert_eq!(fresh["firstSeen"]["steam:1"], 50);
            assert_eq!((&fresh["imported"]["gog:5"]["title"], &fresh["imported"]["gog:5"]["installed"]), (&json!("Five"), &json!(false)));
            // and once more: nothing changes
            let again = fresh.clone();
            restore(&mut fresh, &part, false, &other);
            assert_eq!(fresh, again);
        }
    }

    #[test]
    fn what_the_steam_family_lends_is_in_no_backup() {
        let mut l = lib();
        l["owned"] = json!({ "steam:9": { "source": "steam", "nativeId": "9", "title": "Lent by Ann", "installed": false, "family": true } });
        l["user"]["steam:9"] = json!({ "favorite": true });
        let text = export(&l, &here()).to_string();
        assert!(text.contains("steam:9") && !text.contains("Lent") && !text.contains("family"), "{text}");
    }

    #[test]
    fn merging_keeps_what_is_here_and_replacing_does_not() {
        let part = export(&lib(), &here());
        let now = json!({
            "collections": ["co-op", "New"],
            "user": { "steam:1": { "status": "playing", "playtimeSecs": 50, "sessions": [{ "start": 900, "secs": 50 }], "collections": ["New"] },
                      "steam:3": { "favorite": true } },
            "custom": { "custom:bb": { "kind": "exe", "target": "D:\\x.exe" } },
            "scanned": { "custom:bb": { "source": "custom", "nativeId": "bb", "title": "B", "installed": true } },
        });
        let mut m = now.clone();
        restore(&mut m, &part, false, &here());
        let u = &m["user"]["steam:1"];
        assert_eq!((&u["status"], &u["favorite"], &u["playtimeSecs"]), (&json!("playing"), &json!(true), &json!(750)));
        assert_eq!(u["collections"], json!(["New", "co-op"]), "the spelling that is here wins");
        assert_eq!(m["collections"], json!(["co-op", "New", "Empty"]));
        assert_eq!(m["custom"].as_object().unwrap().len(), 2);
        let e = effect(&now, &m);
        assert_eq!((e.games, e.games_losing, e.collections_added, e.collections_removed, e.custom_added, e.custom_removed), (1, 0, 2, 0, 1, 0));
        let own = OwnGame { title: "Mine".into(), program: "C:\\Users\\Ann\\g\\here.exe".into(), args: vec!["-w".into()] };
        assert_eq!(e.own, std::slice::from_ref(&own), "not the one that was here before");
        assert!(effect(&m, &m).own.is_empty());
        let mut other = m.clone();
        other["custom"]["custom:aa"]["args"] = json!([]);
        assert_eq!(effect(&other, &m).own, [own], "known, but it would start with other arguments");

        let mut r = now.clone();
        restore(&mut r, &part, true, &here());
        assert_eq!((&r["user"]["steam:1"]["status"], &r["user"]["steam:1"]["playtimeSecs"]), (&json!("done"), &json!(700)));
        assert_eq!(r["user"]["steam:3"], json!({}), "cleared, but still known");
        assert_eq!(r["collections"], json!(["Co-op", "Empty"]));
        assert!(r["custom"].get("custom:bb").is_none() && r["scanned"].get("custom:bb").is_none());
        let e = effect(&now, &r);
        assert_eq!((e.games_losing, e.collections_removed, e.custom_removed), (2, 1, 1));
    }

    #[test]
    fn the_play_next_list_comes_back_but_not_a_game_that_was_finished_since() {
        let was = json!({ "user": { "steam:1": { "playNext": 100 }, "steam:2": { "playNext": 200 }, "steam:3": { "playNext": 300 } } });
        let part = export(&was, &here());
        let mut now = json!({ "user": { "steam:1": { "status": "done" }, "steam:2": { "playNext": -7 } } });
        restore(&mut now, &part, false, &here());
        let place = |l: &Value, id: &str| l["user"][id]["playNext"].as_i64();
        assert_eq!((place(&now, "steam:1"), place(&now, "steam:2"), place(&now, "steam:3")), (None, Some(-7), Some(300)));
        restore(&mut now, &part, true, &here());
        assert_eq!((place(&now, "steam:1"), place(&now, "steam:2")), (Some(100), Some(200)), "made like the backup");
    }

    #[test]
    fn smart_collections_keep_a_name_of_their_own() {
        let mut l = json!({ "collections": ["short"], "smartCollections": { "version": 1, "items": [{ "id": "aa", "name": "Short", "rules": {} }] } });
        restore(&mut l, &export(&lib(), &here()), false, &here());
        let names: Vec<_> = l["smartCollections"]["items"].as_array().unwrap().iter().map(|i| i["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["Short (2)", "Short (3)"]);
    }

    #[test]
    fn copy_rules_merge_per_game_and_the_choices_here_stay_the_newest() {
        let rules = |v: Value| json!({ "copyRules": v });
        let theirs = rules(json!({ "preferred": { "steam:1": 9, "steam:2": 7 }, "split": ["gog:3", "gog:4"],
            "joined": [[["steam:5"], ["gog:5"]], [["steam:6"], ["gog:6"]]] }));
        let part = export(&theirs, &here());
        let mut a = json!({});
        assert_eq!(restore(&mut a, &part, false, &here()), 0);
        assert_eq!((&a["copyRules"]["split"], &a["copyRules"]["joined"]), (&theirs["copyRules"]["split"], &theirs["copyRules"]["joined"]));
        let mut b = rules(json!({ "preferred": { "gog:1": 1, "steam:2": 2 }, "split": ["gog:6"], "joined": [[["gog:3"], ["epic:3"]]] }));
        restore(&mut b, &part, false, &here());
        let r = &b["copyRules"];
        assert_eq!(r["preferred"], json!({ "steam:1": 1, "gog:1": 2, "steam:2": 3 }));
        assert_eq!(r["split"], json!(["gog:6", "gog:4"]));
        assert_eq!(r["joined"], json!([[["gog:3"], ["epic:3"]], [["steam:5"], ["gog:5"]]]));
        restore(&mut b, &part, true, &here());
        assert_eq!(b["copyRules"]["split"], theirs["copyRules"]["split"]);
        let kept = b.clone();
        assert_eq!(restore(&mut b, &rules(json!({ "split": 5 })), false, &here()), 1);
        assert_eq!(b, kept);
        // a game added by hand leaves the rules when it goes
        let mut c = rules(json!({ "preferred": { "custom:x": 1 }, "split": ["custom:x"], "joined": [[["custom:x"], ["gog:5"]]] }));
        remove_custom(c.as_object_mut().unwrap(), "custom:x");
        assert_eq!(c["copyRules"], json!({ "preferred": {}, "split": [], "joined": [] }));
    }

    #[test]
    fn a_path_in_a_field_nobody_knows_yet_stays_home_and_is_not_taken_from_a_file() {
        let mut l = lib();
        l["user"]["steam:1"]["pictures"] = json!({ "cover": "C:\\Users\\Ann\\x.png", "hero": "/home/ann/x.png", "focus": 3, "more": ["\\\\nas\\x.png", "ok"] });
        l["user"]["steam:1"]["memo"] = "see C:\\x, and/or this".into();
        let part = export(&l, &here());
        assert_eq!(part["user"]["steam:1"]["pictures"], json!({ "focus": 3, "more": ["ok"] }));
        assert_eq!(part["user"]["steam:1"]["memo"], l["user"]["steam:1"]["memo"]);
        let mut into = json!({});
        restore(&mut into, &json!({ "user": l["user"] }), false, &here());
        assert_eq!(into["user"]["steam:1"]["pictures"], json!({ "focus": 3, "more": ["ok"] }));
    }

    #[test]
    fn play_time_survives_the_real_compaction_in_both_directions() {
        use hex_core::Session;
        let max = crate::playlog::MAX_SESSIONS as i64;
        // three short sessions a day (merged per day), then one a day for longer than the log holds (the oldest are dropped)
        for (count, gap) in [(max + 1, 28_800), (max + 700, 86_400)] {
            let full: Vec<Session> = (0..count).map(|i| Session { start: 1000 + i * gap, secs: 60 }).collect();
            let mut short = full.clone();
            crate::playlog::compact(&mut short);
            assert!(short.len() < full.len());
            let total = 60 * count as u64 + 500; // 500 s from an import
            let user = |v: &[Session]| json!({ "user": { "steam:1": { "playtimeSecs": total, "sessions": v } } });
            let (full, short) = (user(&full), user(&short));
            for (now, file) in [(&short, &full), (&full, &short), (&short, &short)] {
                let mut lib = now.clone();
                assert_eq!(restore(&mut lib, &export(file, &here()), false, &here()), 0);
                assert_eq!(lib["user"]["steam:1"]["playtimeSecs"], total);
                // and after the log is cut again and the same file is added once more
                let mut again: Vec<Session> = serde_json::from_value(lib["user"]["steam:1"]["sessions"].clone()).unwrap();
                crate::playlog::compact(&mut again);
                let mut lib = user(&again);
                restore(&mut lib, &export(file, &here()), false, &here());
                assert_eq!(lib["user"]["steam:1"]["playtimeSecs"], total);
            }
        }
    }

    /// Sync looks at this number to know that there is something to send.
    #[test]
    fn every_way_to_write_the_library_moves_the_change_count_and_keeps_unknown_keys() {
        use crate::{playlog::OpenSessions, BatchChange, Paths, Store};
        use hex_core::{ScannedGame, Session, Source};
        let d = std::env::temp_dir().join(format!("hex-test-changes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("library.json"), r#"{"schemaVersion":1,"syncRev":7,"later":{"a":1}}"#).unwrap();
        let mut st = Store::open(Paths::new(&d)).unwrap();
        let game = |i: &str| ScannedGame::new(Source::Steam, i, format!("Game {i}"), true);
        let mut last = st.change_count();
        let mut step = |what: &str, st: &Store| {
            assert!(st.change_count() > last, "{what}");
            last = st.change_count();
        };
        st.apply_scan(vec![hex_sources::ScanReport { source: Source::Steam, info: Default::default(), result: Ok(vec![game("1"), game("2")]) }]).unwrap();
        step("scan", &st);
        let b = st.apply_batch(&["steam:1".into()], &BatchChange::Favorite { on: true }).unwrap();
        step("batch", &st);
        st.undo_batch(b.token).unwrap();
        step("batch undone", &st);
        st.join_games("steam:1", "steam:2").unwrap();
        step("join", &st);
        st.set_preferred_copy("steam:2", true).unwrap();
        step("preferred copy", &st);
        st.separate_copy("steam:2").unwrap();
        step("split", &st);
        OpenSessions::new(&d).set("steam:1", Some(Session { start: 50, secs: 60 }));
        assert_eq!(OpenSessions::new(&d).recover(&mut st).unwrap().len(), 1);
        step("recovered session", &st);
        st.save_smart_collection(None, "Short", Obj::new()).unwrap();
        step("smart collections", &st);
        let v = st.library_value().unwrap();
        st.replace_library(v).unwrap();
        step("restore", &st);
        st.reload().unwrap();
        st.flush().unwrap();
        drop(st);
        let text = std::fs::read_to_string(d.join("library.json")).unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!((&v["syncRev"], &v["later"], text.matches("schemaVersion").count()), (&json!(7), &json!({ "a": 1 }), 1));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn replacing_clears_known_empty_keys_and_leaves_unknown_ones() {
        let now = lib();
        let mut a = now.clone();
        restore(&mut a, &export(&json!({}), &here()), true, &here());
        assert_eq!((&a["collections"], &a["custom"], &a["smartCollections"]["items"]), (&json!([]), &json!({}), &json!([])));
        assert_eq!(a["user"]["steam:1"], json!({}));
        // an older version that did not know smart collections must not delete them
        let mut b = now.clone();
        restore(&mut b, &json!({ "keys": ["collections", "user"], "user": {} }), true, &here());
        assert_eq!((&b["smartCollections"], &b["custom"]), (&now["smartCollections"], &now["custom"]));
        // the state of a game added by hand comes back with it
        let mut c = now.clone();
        c["user"]["custom:aa"] = json!({ "favorite": true, "playtimeSecs": 5 });
        let part = export(&c, &here());
        restore(&mut c, &part, true, &here());
        assert_eq!((&c["user"]["custom:aa"]["favorite"], &c["user"]["custom:aa"]["playtimeSecs"]), (&json!(true), &json!(5)));
        assert_eq!((&c["artLinks"]["custom:aa"], c["custom"].as_object().unwrap().len()), (&json!(77), 1));
    }

    #[test]
    fn play_time_is_never_doubled_and_never_shrinks() {
        let play = |total: u64, s: &[(i64, u64)]| (total, s.iter().copied().collect::<BTreeMap<_, _>>());
        let day = 86_400;
        // an older copy of the same history
        assert_eq!(merge_play(play(300, &[(1, 100), (500, 200)]), play(100, &[(1, 100)])).0, 300);
        // another PC
        assert_eq!(merge_play(play(100, &[(1, 100)]), play(200, &[(500, 200)])).0, 300);
        // the same import on both, own sessions on each
        assert_eq!(merge_play(play(1100, &[(1, 100)]), play(1200, &[(500, 200)])).0, 1300);
        // here the day was merged to one entry, the file still lists both sessions (either way round)
        let (merged, full) = (play(300, &[(day, 300)]), play(300, &[(day, 100), (day + 5000, 200)]));
        assert_eq!(merge_play(merged.clone(), full.clone()).0, 300);
        assert_eq!(merge_play(full, merged).0, 300);
        // a long log dropped its oldest sessions but kept their time
        let long: Vec<(i64, u64)> = (0..1500).map(|i| (i * day, 10)).collect();
        let cut = play(15_000, &long[300..]);
        assert_eq!(merge_play(cut.clone(), play(15_000, &long)).0, 15_000);
        assert_eq!(merge_play(play(15_000, &long), cut).0, 15_000);
    }

    #[test]
    fn nonsense_in_a_file_is_skipped_not_applied() {
        let exe = |p: &str| json!({ "title": "X", "def": { "kind": "exe", "target": p } });
        let uri = |p: &str| json!({ "title": "X", "def": { "kind": "uri", "target": p } });
        let part = json!({
            "user": { "noid": { "favorite": true }, "steam:1": { "favorite": "yes" }, "steam:2": { "favorite": true, "collections": ["Ok"] }, "steam:3": 7 },
            "collections": ["Ok", "", 3], "artLinks": { "steam:2": "x" }, "firstSeen": { "steam:2": -4 },
            "imported": { "gog:1": { "source": "nostore", "nativeId": "1", "title": "?", "installed": false } },
            "custom": {
                "custom:1": exe("C:\\Windows\\System32\\cmd.exe"), "custom:2": exe("\\\\srv\\s\\a.exe"), "custom:3": uri("https://x.example"),
                "custom:4": exe("a.exe"), "custom:5": exe("C:\\a.bat"), "custom:6": uri("steam://run/5"), "steam:9": uri("steam://run/5"),
            },
        });
        let mut l = json!({});
        assert_eq!(restore(&mut l, &part, false, &here()), 3 + 2 + 1 + 1 + 1 + 6);
        assert_eq!((&l["user"]["steam:2"]["favorite"], l["user"].as_object().unwrap().len()), (&json!(true), 1));
        assert_eq!(l["custom"].as_object().unwrap().keys().collect::<Vec<_>>(), ["custom:6"]);
        assert_eq!(l["artLinks"], json!({}));
    }

    #[test]
    fn a_smart_collection_block_of_an_unknown_shape_is_left_alone() {
        let mut l = json!({ "smartCollections": ["new", "format"], "user": {} });
        restore(&mut l, &export(&lib(), &here()), true, &here());
        assert_eq!(l["smartCollections"], json!(["new", "format"]));
    }

    #[test]
    fn contents_count_what_is_in_the_file() {
        let c = contents(&export(&lib(), &here()), &Here { home: String::new(), exists: &|_| false });
        assert_eq!(c, Contents { games: 1, favorites: 1, statuses: 1, collections: 3, play_secs: 700, custom: 1, custom_missing: 1 });
    }
}
