//! Wishlist, price history (wishlist games only) and shop settings: one local JSON file, `<data>/shop/wishlist.json`.

use crate::money::Money;
use crate::types::{DropInfo, ShopSettings};
use hex_store::persist;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

const DAY: i64 = 86400;
const KEEP_DAYS: i64 = 400;
/// A release found later than this (the app was not open for weeks) is no news.
const RELEASE_NEWS_DAYS: i64 = 14;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Point {
    pub at: i64,
    pub minor: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PriceHistory {
    pub currency: String,
    pub points: Vec<Point>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WishEntry {
    pub key: String,
    pub title: String,
    pub added_at: i64,
    /// Per region (`RU`, `US`...): one point per price change.
    pub history: BTreeMap<String, PriceHistory>,
    /// "Ждать ≤ N": notify when the price is at or below this (same currency as the history).
    pub target: Option<Money>,
    /// The current dip below the target was already announced (re-armed when the price goes back above).
    pub target_notified: bool,
    /// Seen on the wishlist while it was not out yet: the day it comes out is told, once.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub awaited: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Wishlist {
    pub items: Vec<WishEntry>,
    pub settings: ShopSettings,
    /// Set when a wishlist game got cheaper / a new free game appeared; cleared when the Store tab is opened.
    pub badge_since: Option<i64>,
    /// Free games (keys) the user has already seen.
    pub seen_free: Vec<String>,
    pub last_check_at: i64,
    /// "Не интересует": store keys the user hid from the catalogue.
    pub ignored: Vec<String>,
    /// Recently opened store pages, newest first (capped).
    pub recent: Vec<RecentEntry>,
    /// Giveaways of wishlist games already announced (`key|end`, capped).
    pub free_told: Vec<String>,
    /// The stored file could not be read: never written in this session.
    #[serde(skip)]
    pub read_only: bool,
    /// There was no file, or a damaged one was replaced: what is missing was not removed by the user (see `share`).
    #[serde(skip)]
    pub doubtful: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RecentEntry {
    pub key: String,
    pub title: String,
    pub at: i64,
}

pub const RECENT_MAX: usize = 12;

/// A fall seen in the history: price before and now.
pub fn last_drop(entry: &WishEntry, region: &str, now: i64) -> Option<(Money, Money, i64)> {
    let h = entry.history.get(region)?;
    let n = h.points.len();
    if n < 2 {
        return None;
    }
    let (prev, last) = (h.points[n - 2], h.points[n - 1]);
    (last.minor < prev.minor && hex_core::age_secs(now, last.at) <= 7 * DAY)
        .then(|| (Money::new(prev.minor, &h.currency), Money::new(last.minor, &h.currency), last.at))
}

impl Wishlist {
    /// Load the file. When it exists but cannot be read (newer schema, locked by an antivirus...) the list starts empty and
    /// `read_only` is set: it is never saved over the real file in this session.
    pub fn load(path: &Path) -> Wishlist {
        let mut res = persist::read_json_lenient::<Wishlist>(path);
        if res.is_err() {
            std::thread::sleep(std::time::Duration::from_millis(200));
            res = persist::read_json_lenient::<Wishlist>(path);
        }
        match res {
            Ok((v, warning)) => {
                let doubtful = v.is_none() || warning.is_some();
                Wishlist { doubtful, ..v.unwrap_or_default() }
            }
            Err(_) => Wishlist { read_only: true, ..Default::default() },
        }
    }

    pub fn save(&self, path: &Path) {
        if self.read_only {
            return;
        }
        let _ = persist::write_json_atomic(path, self);
    }

    pub fn find(&self, key: &str) -> Option<&WishEntry> {
        self.items.iter().find(|e| e.key == key)
    }

    pub fn contains(&self, key: &str) -> bool {
        self.find(key).is_some()
    }

    /// `false` when it was already there.
    pub fn add(&mut self, key: &str, title: &str, now: i64) -> bool {
        if self.contains(key) {
            return false;
        }
        self.items.push(WishEntry { key: key.into(), title: title.into(), added_at: now, ..Default::default() });
        true
    }

    pub fn is_ignored(&self, key: &str) -> bool {
        self.ignored.iter().any(|k| k == key)
    }

    /// "Не интересует" on / off; `false` when nothing changed. The list is capped (oldest dropped).
    pub fn set_ignored(&mut self, key: &str, on: bool) -> bool {
        let had = self.is_ignored(key);
        if on && !had {
            self.ignored.push(key.into());
            if self.ignored.len() > 2000 {
                self.ignored.remove(0);
            }
        } else if !on && had {
            self.ignored.retain(|k| k != key);
        } else {
            return false;
        }
        true
    }

    pub fn remove(&mut self, key: &str) -> bool {
        let n = self.items.len();
        self.items.retain(|e| e.key != key);
        self.items.len() != n
    }

    /// Append a point when the price changed. Ignored for games that are not on the wishlist (no history for them).
    pub fn record_price(&mut self, key: &str, region: &str, price: &Money, at: i64) -> bool {
        let Some(e) = self.items.iter_mut().find(|e| e.key == key) else { return false };
        let h = e.history.entry(region.to_string()).or_default();
        if h.currency != price.currency {
            h.currency = price.currency.clone();
            h.points.clear();
        }
        h.points.retain(|p| at - p.at <= KEEP_DAYS * DAY);
        if h.points.last().is_some_and(|p| p.minor == price.minor) {
            return false;
        }
        h.points.push(Point { at, minor: price.minor });
        true
    }

    pub fn points(&self, key: &str, region: &str) -> &[Point] {
        self.find(key).and_then(|e| e.history.get(region)).map(|h| h.points.as_slice()).unwrap_or(&[])
    }

    pub fn currency(&self, key: &str, region: &str) -> Option<&str> {
        self.find(key).and_then(|e| e.history.get(region)).map(|h| h.currency.as_str())
    }

    /// Drops that happened since the previous check, plus wishlist games that reached their target price (once per dip).
    /// Sets the badge when there are some.
    pub fn check_drops(&mut self, region: &str, now: i64) -> Vec<DropInfo> {
        let since = self.last_check_at;
        let mut drops: Vec<DropInfo> = self
            .items
            .iter()
            .filter_map(|e| {
                let (from, to, at) = last_drop(e, region, now)?;
                (at > since).then(|| DropInfo { key: e.key.clone(), title: e.title.clone(), from, to, target: false })
            })
            .collect();
        for e in &mut self.items {
            let Some(t) = e.target.clone() else { continue };
            let Some(h) = e.history.get(region).filter(|h| h.currency == t.currency) else { continue };
            let Some(last) = h.points.last().copied() else { continue };
            if last.minor <= t.minor {
                if !e.target_notified {
                    e.target_notified = true;
                    let cur = Money::new(last.minor, &h.currency);
                    match drops.iter_mut().find(|d| d.key == e.key) {
                        Some(d) => d.target = true,
                        None => drops.push(DropInfo { key: e.key.clone(), title: e.title.clone(), from: t.clone(), to: cur, target: true }),
                    }
                }
            } else {
                e.target_notified = false;
            }
        }
        self.last_check_at = now;
        if !drops.is_empty() {
            self.badge_since = Some(now);
        }
        drops
    }

    /// "Ждать ≤ N": `None` clears it. `false` when the game is not on the wishlist.
    pub fn set_target(&mut self, key: &str, target: Option<Money>) -> bool {
        let Some(e) = self.items.iter_mut().find(|e| e.key == key) else { return false };
        e.target = target;
        e.target_notified = false;
        true
    }

    /// Remember an opened store page (newest first, no duplicates, capped).
    pub fn record_recent(&mut self, key: &str, title: &str, now: i64) {
        self.recent.retain(|r| r.key != key);
        self.recent.insert(0, RecentEntry { key: key.into(), title: title.into(), at: now });
        self.recent.truncate(RECENT_MAX);
    }

    /// `true` the first time this giveaway of a wishlist game is seen; sets the badge.
    pub fn note_wish_free(&mut self, key: &str, ends_at: Option<i64>, now: i64) -> bool {
        let id = format!("{key}|{}", ends_at.unwrap_or(0));
        if self.free_told.contains(&id) {
            return false;
        }
        self.free_told.push(id);
        if self.free_told.len() > 100 {
            self.free_told.remove(0);
        }
        self.badge_since = Some(now);
        true
    }

    /// The game is not out yet: from now on its release is worth a notice. `false` when that was known.
    pub fn await_release(&mut self, key: &str) -> bool {
        match self.items.iter_mut().find(|e| e.key == key && !e.awaited) {
            Some(e) => {
                e.awaited = true;
                true
            }
            None => false,
        }
    }

    /// The game is out since `at`. `true` once, when it was awaited and the day is recent.
    pub fn note_release(&mut self, key: &str, at: i64, now: i64) -> bool {
        let Some(e) = self.items.iter_mut().find(|e| e.key == key && e.awaited) else { return false };
        if at > now {
            return false;
        }
        e.awaited = false;
        now - at <= RELEASE_NEWS_DAYS * DAY
    }

    /// Free games not seen yet; sets the badge when there are some.
    pub fn note_free(&mut self, now_free_keys: &[String], now: i64) -> Vec<String> {
        let fresh: Vec<String> = now_free_keys.iter().filter(|k| !self.seen_free.contains(k)).cloned().collect();
        if !fresh.is_empty() {
            self.badge_since = Some(now);
        }
        fresh
    }

    /// The user opened the Store tab: the badge goes, current free games count as seen.
    pub fn mark_seen(&mut self, now_free_keys: &[String]) {
        self.badge_since = None;
        for k in now_free_keys {
            if !self.seen_free.contains(k) {
                self.seen_free.push(k.clone());
            }
        }
        // keep the list from growing for ever: only keys that are still around matter
        if self.seen_free.len() > 200 {
            let n = self.seen_free.len();
            self.seen_free.drain(..n - 200);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_only_for_wishlist_and_deduped() {
        let mut w = Wishlist::default();
        assert!(!w.record_price("steam:1", "RU", &Money::rub(100), 10), "not on the wishlist: nothing recorded");
        assert!(w.items.is_empty());
        assert!(w.add("steam:1", "A", 1));
        assert!(!w.add("steam:1", "A", 2));
        assert!(w.record_price("steam:1", "RU", &Money::rub(100), 10));
        assert!(!w.record_price("steam:1", "RU", &Money::rub(100), 20), "same price twice");
        assert!(w.record_price("steam:1", "RU", &Money::rub(80), 30));
        assert!(w.record_price("steam:1", "US", &Money::new(500, "USD"), 30));
        assert_eq!(w.points("steam:1", "RU").len(), 2);
        assert_eq!(w.points("steam:1", "US").len(), 1);
        assert!(w.points("steam:2", "RU").is_empty());
    }

    #[test]
    fn old_points_pruned_and_currency_change_resets() {
        let mut w = Wishlist::default();
        w.add("steam:1", "A", 0);
        w.record_price("steam:1", "RU", &Money::rub(100), 0);
        w.record_price("steam:1", "RU", &Money::rub(90), 500 * DAY);
        assert_eq!(w.points("steam:1", "RU").len(), 1);
        w.record_price("steam:1", "RU", &Money::new(5, "USD"), 501 * DAY);
        assert_eq!(w.points("steam:1", "RU"), &[Point { at: 501 * DAY, minor: 5 }]);
    }

    #[test]
    fn drop_detection_and_badge() {
        let mut w = Wishlist::default();
        w.add("steam:1", "A", 0);
        w.record_price("steam:1", "RU", &Money::rub(1000), 100);
        assert!(w.check_drops("RU", 200).is_empty(), "first point is not a drop");
        assert!(w.badge_since.is_none());
        w.record_price("steam:1", "RU", &Money::rub(800), 300);
        let d = w.check_drops("RU", 400);
        assert_eq!(d.len(), 1);
        assert_eq!((d[0].from.minor, d[0].to.minor), (1000, 800));
        assert!(w.badge_since.is_some());
        assert!(w.check_drops("RU", 500).is_empty(), "reported once");
        // a rise is not a drop
        w.record_price("steam:1", "RU", &Money::rub(900), 600);
        assert!(w.check_drops("RU", 700).is_empty());
        assert!(last_drop(w.find("steam:1").unwrap(), "RU", 700).is_none());
    }

    #[test]
    fn target_price_fires_once_per_dip() {
        let mut w = Wishlist::default();
        w.add("steam:1", "A", 0);
        assert!(w.set_target("steam:1", Some(Money::rub(900))));
        assert!(!w.set_target("steam:9", None), "not on the wishlist");
        w.record_price("steam:1", "RU", &Money::rub(1000), 100);
        assert!(w.check_drops("RU", 150).is_empty());
        w.record_price("steam:1", "RU", &Money::rub(850), 200);
        let d = w.check_drops("RU", 250);
        assert_eq!(d.len(), 1);
        assert!(d[0].target);
        assert_eq!(d[0].to.minor, 850);
        w.record_price("steam:1", "RU", &Money::rub(800), 300);
        assert!(w.check_drops("RU", 350).iter().all(|d| !d.target), "same dip: announced once");
        w.record_price("steam:1", "RU", &Money::rub(1000), 400);
        w.check_drops("RU", 450);
        w.record_price("steam:1", "RU", &Money::rub(700), 500);
        assert!(w.check_drops("RU", 550).iter().any(|d| d.target), "re-armed after a rise");
    }

    #[test]
    fn a_release_is_told_once_and_only_when_it_was_awaited() {
        let mut w = Wishlist::default();
        w.add("steam:1", "A", 0);
        w.add("steam:2", "Old", 0);
        let now = 100 * DAY;
        assert!(!w.note_release("steam:2", 50 * DAY, now), "it was out when it was added");
        assert!(w.await_release("steam:1") && !w.await_release("steam:1") && !w.await_release("steam:9"));
        assert!(!w.note_release("steam:1", now + 5, now), "a date ahead");
        assert!(w.note_release("steam:1", now - DAY, now));
        assert!(!w.note_release("steam:1", now - DAY, now + DAY), "once");
        assert!(w.await_release("steam:2"));
        assert!(!w.note_release("steam:2", now - 60 * DAY, now), "found after weeks: no news");
        assert!(w.badge_since.is_none());
    }

    #[test]
    fn recent_is_newest_first_deduped_and_capped() {
        let mut w = Wishlist::default();
        for i in 0..20 {
            w.record_recent(&format!("steam:{i}"), "T", i);
        }
        assert_eq!(w.recent.len(), RECENT_MAX);
        assert_eq!(w.recent[0].key, "steam:19");
        w.record_recent("steam:15", "T", 99);
        assert_eq!(w.recent[0].key, "steam:15");
        assert_eq!(w.recent.iter().filter(|r| r.key == "steam:15").count(), 1);
    }

    #[test]
    fn free_games_badge_and_mark_seen() {
        let mut w = Wishlist::default();
        let keys = vec!["epic:a".to_string()];
        assert_eq!(w.note_free(&keys, 5), keys);
        assert_eq!(w.badge_since, Some(5));
        w.mark_seen(&keys);
        assert!(w.badge_since.is_none());
        assert!(w.note_free(&keys, 6).is_empty());
        assert!(w.badge_since.is_none());
    }

    #[test]
    fn persistence_roundtrip_and_corruption() {
        let d = std::env::temp_dir().join(format!("hex-shop-wl-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let p = d.join("wishlist.json");
        assert_eq!(Wishlist::load(&p), Wishlist { doubtful: true, ..Default::default() });
        let mut w = Wishlist::default();
        w.add("steam:1", "A", 3);
        w.record_price("steam:1", "RU", &Money::rub(7), 4);
        w.settings.region = "KZ".into();
        w.save(&p);
        w.save(&p); // the second save keeps the first as .bak
        assert_eq!(Wishlist::load(&p), w);
        assert!(std::fs::read_to_string(&p).unwrap().contains("schemaVersion"));
        std::fs::write(&p, b"{broken").unwrap();
        assert_eq!(Wishlist::load(&p), Wishlist { doubtful: true, ..w }, "damaged file is restored from the last good copy, never bricks the shop");
        let _ = std::fs::remove_dir_all(&d);
    }
}
