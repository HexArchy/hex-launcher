//! Notification centre: what happened while you were away (a wishlist game reached its target price, a new free game, new games
//! found by a scan, an update). Kept in `<profile>\notifications.json` (last 100). Optionally also a Windows toast, only when the
//! window is not in front (off by default; setting `notifyToast` of the store settings).

use hex_store::persist;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Mutex;

pub const MAX_NOTES: usize = 100;
pub const KINDS: [&str; 11] = ["price", "free", "release", "found", "update", "folder", "time", "done", "stayed", "signin", "data"];
/// A price target can come round again after a day (the shop re-arms it); everything else is told once for as long as it is in the list.
const DEDUPE_SECS: i64 = 24 * 3600;

fn dedupe_window(kind: &str) -> i64 {
    match kind {
        "price" => DEDUPE_SECS,
        // the same game can be downloaded again
        "done" => 60,
        // and the same file be damaged again
        "data" => 0,
        _ => i64::MAX,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: u64,
    pub kind: String,
    pub title: String,
    pub body: String,
    pub at: i64,
    pub read: bool,
    /// What it is about (`steam:123`, a version...); used to avoid repeats and to open the right place.
    pub key: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct NoteFile {
    items: Vec<Note>,
    next_id: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteList {
    pub items: Vec<Note>,
    pub unread: u32,
}

impl NoteList {
    /// Without the kinds this profile is not told about.
    pub fn only(mut self, kind: impl Fn(&str) -> bool) -> NoteList {
        self.items.retain(|n| kind(&n.kind));
        self.unread = self.items.iter().filter(|n| !n.read).count() as u32;
        self
    }
}

pub struct Notes {
    path: PathBuf,
    inner: Mutex<NoteFile>,
}

fn clip(s: &str, n: usize) -> String {
    s.chars().filter(|c| !c.is_control()).take(n).collect()
}

impl Notes {
    pub fn open(root: &std::path::Path) -> Notes {
        let path = root.join("notifications.json");
        let f = persist::read_json_lenient::<NoteFile>(&path).ok().and_then(|(v, _)| v).unwrap_or_default();
        Notes { path, inner: Mutex::new(f) }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, NoteFile> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn save(&self, f: &NoteFile) {
        let _ = persist::write_json_atomic(&self.path, f);
    }

    /// Adds a note unless the same (kind, key) was added within the last day. Returns it when it was new.
    pub fn push(&self, kind: &str, key: &str, title: &str, body: &str, now: i64) -> Option<Note> {
        if !KINDS.contains(&kind) {
            return None;
        }
        let key = stable_key(key);
        let key = key.as_str();
        let mut f = self.lock();
        if !key.is_empty() && f.items.iter().any(|n| n.kind == kind && n.key == key && hex_core::age_secs(now, n.at) < dedupe_window(kind)) {
            return None;
        }
        // "1 minute left" makes "10 minutes left" old, and last night the night before
        if kind == "time" || kind == "stayed" {
            f.items.retain(|n| n.kind != kind);
        }
        f.next_id += 1;
        let note = Note { id: f.next_id, kind: kind.into(), title: clip(title, 120), body: clip(body, 240), at: now, read: false, key: key.to_string() };
        f.items.insert(0, note.clone());
        f.items.truncate(MAX_NOTES);
        self.save(&f);
        Some(note)
    }

    /// Takes a note back that is no longer true. False: there was none.
    pub fn remove(&self, kind: &str, key: &str) -> bool {
        let key = stable_key(key);
        let mut f = self.lock();
        let had = f.items.len();
        f.items.retain(|n| n.kind != kind || n.key != key);
        let gone = f.items.len() < had;
        if gone {
            self.save(&f);
        }
        gone
    }

    pub fn list(&self) -> NoteList {
        let f = self.lock();
        NoteList { unread: f.items.iter().filter(|n| !n.read).count() as u32, items: f.items.clone() }
    }

    /// One, or all that `seen` lets through: a message this profile is not shown is not read by opening the list.
    pub fn mark_read(&self, id: Option<u64>, seen: impl Fn(&str) -> bool) {
        let mut f = self.lock();
        let mut changed = false;
        for n in f.items.iter_mut().filter(|n| !n.read && id.map_or_else(|| seen(&n.kind), |i| i == n.id)) {
            n.read = true;
            changed = true;
        }
        if changed {
            self.save(&f);
        }
    }

    pub fn clear(&self) {
        let mut f = self.lock();
        f.items.clear();
        self.save(&f);
    }
}

/// Titles of games a scan found that were not there before (not counting a freshly added launcher: those have `added_at == None`).
/// `after` = (id, title, added_at is set).
pub fn new_games(before: &std::collections::HashSet<String>, after: &[(String, String, bool)]) -> Vec<String> {
    if before.is_empty() {
        return Vec::new(); // the very first scan: everything is "new", nothing is news
    }
    after.iter().filter(|(id, _, fresh)| *fresh && !before.contains(id)).map(|(_, t, _)| t.clone()).collect()
}

/// Price as text: rubles with a space in thousands, other currencies with two decimals and the code.
pub fn money_text(minor: i64, currency: &str) -> String {
    let major = minor / 100;
    let cents = minor % 100;
    let digits = major.abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('\u{a0}');
        }
        out.push(c);
    }
    match currency {
        "RUB" => format!("{out}\u{a0}₽"),
        c => format!("{out}.{cents:02}\u{a0}{c}"),
    }
}

/// Keys up to 80 chars are kept; longer ones keep a readable head plus a hash of the whole, so batches that share a prefix stay distinct.
fn stable_key(key: &str) -> String {
    if key.chars().count() <= 80 {
        return clip(key, 80);
    }
    let mut h: u64 = 0xcbf29ce484222325;
    for b in key.bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    }
    format!("{}~{h:016x}", clip(key, 60))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hex-test-notes-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn push_dedupe_read_clear_persist() {
        let d = tmp("flow");
        let n = Notes::open(&d);
        let a = n.push("price", "steam:1", "Elden Ring", "now 1 999 ₽", 1000).unwrap();
        assert!(n.push("price", "steam:1", "Elden Ring", "again", 1500).is_none(), "same thing within a day");
        assert!(n.push("price", "steam:1", "Elden Ring", "later", 1000 + DEDUPE_SECS + 1).is_some(), "but again the next day");
        assert!(n.push("bogus", "k", "x", "y", 5).is_none(), "unknown kind");
        n.push("free", "epic:a", "Free game", "", 2000).unwrap();
        assert!(n.push("free", "epic:a", "Free game", "", 2000 + 40 * DEDUPE_SECS).is_none(), "a free game is told once");
        n.push("free", "epic:b", "Another free game", "", 2001).unwrap();
        let l = n.list();
        assert_eq!((l.items.len(), l.unread), (4, 4));
        assert_eq!(l.items[0].title, "Another free game", "newest first");
        n.mark_read(Some(a.id), |_| true);
        assert_eq!(n.list().unread, 3);
        // survives a restart
        let again = Notes::open(&d);
        assert_eq!(again.list().items.len(), 4);
        assert_eq!(again.list().unread, 3);
        again.mark_read(None, |kind| kind == "none of these");
        assert_eq!(again.list().unread, 3, "what is not shown is not read");
        again.mark_read(None, |_| true);
        assert_eq!(again.list().unread, 0);
        let b = again.push("update", "0.3.0", "Update", "", 9_999_999).unwrap();
        assert!(b.id > a.id, "ids keep growing after a reopen");
        again.clear();
        assert!(Notes::open(&d).list().items.is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_sign_in_is_asked_for_once_until_it_was_made() {
        let d = tmp("signin");
        let n = Notes::open(&d);
        assert!(!n.remove("signin", "epic"), "nothing to take back");
        n.push("signin", "epic", "Epic Games", "", 1000).unwrap();
        n.push("signin", "gog", "GOG", "", 1000).unwrap();
        n.push("free", "epic", "Free game", "", 1000).unwrap();
        assert!(n.push("signin", "epic", "Epic Games", "", 1000 + 400 * DEDUPE_SECS).is_none(), "told once");
        assert!(n.remove("signin", "epic"));
        let left: Vec<_> = Notes::open(&d).list().items.into_iter().map(|n| (n.kind, n.key)).collect();
        assert_eq!(left, [("free".to_string(), "epic".to_string()), ("signin".to_string(), "gog".to_string())], "only this one, also on the disk");
        assert!(n.push("signin", "epic", "Epic Games", "", 2000).is_some(), "ended again later: told again");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn list_is_capped_and_text_clipped() {
        let d = tmp("cap");
        let n = Notes::open(&d);
        for i in 0..(MAX_NOTES + 20) {
            n.push("found", &format!("k{i}"), &"t".repeat(500), "b\nc", i as i64).unwrap();
        }
        let l = n.list();
        assert_eq!(l.items.len(), MAX_NOTES);
        assert_eq!(l.items[0].title.chars().count(), 120);
        assert_eq!(l.items[0].body, "bc", "control characters are dropped");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn new_games_ignores_first_scan_and_fresh_launchers() {
        let after = vec![
            ("steam:1".to_string(), "Old".to_string(), true),
            ("steam:2".to_string(), "New".to_string(), true),
            ("gog:3".to_string(), "From new launcher".to_string(), false),
        ];
        assert!(new_games(&HashSet::new(), &after).is_empty());
        let before: HashSet<String> = ["steam:1".to_string()].into();
        assert_eq!(new_games(&before, &after), vec!["New".to_string()]);
    }

    #[test]
    fn money_text_formats() {
        assert_eq!(money_text(359900, "RUB"), "3\u{a0}599\u{a0}₽");
        assert_eq!(money_text(99, "RUB"), "0\u{a0}₽");
        assert_eq!(money_text(1999, "USD"), "19.99\u{a0}USD");
        assert_eq!(money_text(10_000_000, "RUB"), "100\u{a0}000\u{a0}₽");
    }
}
