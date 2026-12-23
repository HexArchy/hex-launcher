//! Prices Hex itself has seen, per region and game: `<data>/shop/prices.json`. Local only and bounded. Unlike the wishlist history
//! (which drives the "got cheaper" news) it covers every game whose Steam price was looked up.

use crate::money::Money;
use crate::wishlist::{Point, Wishlist};
use hex_store::persist;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

const DAY: i64 = 86400;
const KEEP_DAYS: i64 = 400;
const LOW_DAYS: i64 = 365;
pub const MAX_GAMES: usize = 1000;
pub const MAX_POINTS: usize = 40;

/// `(since, price, price before the discount)` in minor units; the price holds until the next entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seen(pub i64, pub i64, pub i64);

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Track {
    pub currency: String,
    pub points: Vec<Seen>,
    /// When the last price was confirmed.
    pub seen_at: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PriceBook {
    /// `RU|steam:1245620` -> prices.
    pub tracks: BTreeMap<String, Track>,
    /// The stored file could not be read: never written in this session.
    #[serde(skip)]
    pub read_only: bool,
}

/// What a claimed discount is worth against the prices Hex saw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Judged {
    pub real_discount: u32,
    pub inflated: bool,
}

fn id(region: &str, key: &str) -> String {
    format!("{}|{key}", region.to_ascii_uppercase())
}

impl PriceBook {
    pub fn load(path: &Path) -> PriceBook {
        match persist::read_json_lenient::<PriceBook>(path) {
            Ok((v, _)) => v.unwrap_or_default(),
            Err(_) => PriceBook { read_only: true, ..Default::default() },
        }
    }

    pub fn save(&self, path: &Path) {
        if !self.read_only {
            let _ = persist::write_json_atomic(path, self);
        }
    }

    /// Histories the wishlist collected before this file existed. A track that is already here is left alone.
    pub fn adopt(&mut self, w: &Wishlist) -> bool {
        let mut changed = false;
        for e in &w.items {
            for (region, h) in &e.history {
                let k = id(region, &e.key);
                let Some(last) = h.points.last() else { continue };
                if self.tracks.contains_key(&k) {
                    continue;
                }
                // the old points do not say what was a discount: base = price
                let skip = h.points.len().saturating_sub(MAX_POINTS);
                let points = h.points.iter().skip(skip).map(|p| Seen(p.at, p.minor, p.minor)).collect();
                self.tracks.insert(k, Track { currency: h.currency.clone(), points, seen_at: last.at });
                changed = true;
            }
        }
        changed
    }

    /// Note a price seen at `at`. `true` when the file should be written (a new price, or the first confirmation in a day).
    pub fn record(&mut self, region: &str, key: &str, price: &Money, base: i64, at: i64) -> bool {
        if price.minor < 0 || at <= 0 {
            return false;
        }
        let t = self.tracks.entry(id(region, key)).or_default();
        if t.currency != price.currency {
            *t = Track { currency: price.currency.clone(), ..Default::default() };
        }
        if t.seen_at > at + DAY {
            // written while the clock was ahead: those entries would block every later price
            t.points.retain(|p| p.0 <= at);
            t.seen_at = 0;
        }
        if at <= t.seen_at {
            return false;
        }
        let base = base.max(price.minor);
        let same = t.points.last().is_some_and(|p| p.1 == price.minor && p.2 == base);
        let write = !same || at - t.seen_at > DAY;
        t.seen_at = at;
        if !same {
            t.points.push(Seen(at, price.minor, base));
        }
        // the entry in force at the horizon stays: its price still held inside the window
        while t.points.len() > 1 && at - t.points[1].0 > KEEP_DAYS * DAY {
            t.points.remove(0);
        }
        while t.points.len() > MAX_POINTS {
            // thinning never loses the lowest price
            let low = t.points.iter().map(|p| p.1).min();
            let i = t.points.iter().position(|p| Some(p.1) != low).unwrap_or(0);
            t.points.remove(i);
        }
        write
    }

    /// Drop the games not seen for the longest time when there are too many; `keep` (the wishlist) goes last.
    pub fn trim(&mut self, keep: &dyn Fn(&str) -> bool) {
        if self.tracks.len() <= MAX_GAMES {
            return;
        }
        let mut order: Vec<(bool, i64, String)> =
            self.tracks.iter().map(|(k, t)| (k.split_once('|').is_some_and(|(_, key)| keep(key)), t.seen_at, k.clone())).collect();
        order.sort();
        let extra = self.tracks.len() - MAX_GAMES;
        for (_, _, k) in order.into_iter().take(extra) {
            self.tracks.remove(&k);
        }
    }

    pub fn track(&self, region: &str, key: &str) -> Option<&Track> {
        self.tracks.get(&id(region, key))
    }
}

impl Track {
    /// Price changes of the last year; the price in force when the year began starts it.
    pub fn year(&self, now: i64) -> Vec<Point> {
        let from = now - LOW_DAYS * DAY;
        let first = self.points.iter().rposition(|p| p.0 <= from).unwrap_or(0);
        self.points[first..].iter().map(|p| Point { at: p.0.max(from), minor: p.1 }).collect()
    }

    /// The lowest price seen in a year and when it was last in force. `None` until a second price was seen: nothing to compare with.
    pub fn low(&self, now: i64) -> Option<(i64, i64)> {
        let y = self.year(now);
        let low = y.iter().map(|p| p.minor).min().filter(|_| y.len() > 1)?;
        y.iter().rev().find(|p| p.minor == low).map(|p| (low, p.at))
    }

    /// Checks a store's discount (`fin` instead of `base`) against the last 120 days. With too little data the claim stands.
    pub fn judge(&self, fin: i64, base: i64, claimed: u32, now: i64) -> Judged {
        let from = now - 120 * DAY;
        let (mut known, mut as_low, mut full) = (0i64, 0i64, 0i64);
        for (i, p) in self.points.iter().enumerate() {
            let a = p.0.max(from);
            let b = self.points.get(i + 1).map_or(self.seen_at, |n| n.0);
            if b < from {
                continue;
            }
            known += (b - a).max(0);
            if p.1 as f64 <= fin as f64 * 1.03 {
                as_low += (b - a).max(0);
            }
            if p.1 == p.2 {
                full = full.max(p.1);
            }
        }
        // the crossed-out price is above anything Hex saw without a discount: count from the price that was real
        let raised = full > 0 && base as f64 > full as f64 * 1.1;
        let real_discount = if raised { crate::offers::discount_percent(full, fin).min(claimed) } else { claimed };
        // 30 days: longer than a store sale lasts, so a game first seen during a sale is not blamed
        let usual = known >= 30 * DAY && as_low * 10 >= known * 6;
        Judged { real_discount, inflated: claimed > 0 && (usual || (raised && real_discount < 10)) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rub(m: i64) -> Money {
        Money::rub(m)
    }

    #[test]
    fn same_price_is_one_point_and_cached_answers_are_ignored() {
        let mut b = PriceBook::default();
        assert!(b.record("ru", "steam:1", &rub(100), 100, 1000));
        assert!(!b.record("RU", "steam:1", &rub(100), 100, 1000), "the same cached answer");
        assert!(!b.record("RU", "steam:1", &rub(50), 100, 900), "older than what is known");
        assert!(!b.record("RU", "steam:1", &rub(100), 100, 2000));
        assert!(b.record("RU", "steam:1", &rub(100), 100, 2000 + 2 * DAY), "confirmed a day later");
        let t = b.track("RU", "steam:1").unwrap();
        assert_eq!((t.points.len(), t.seen_at), (1, 2000 + 2 * DAY));
        assert!(t.low(2000 + 2 * DAY).is_none(), "one price: nothing to compare with");
    }

    #[test]
    fn bounded_points_keep_the_low() {
        let mut b = PriceBook::default();
        b.record("RU", "steam:1", &rub(5), 100, DAY);
        for i in 0..200 {
            b.record("RU", "steam:1", &rub(100 + i % 7), 200, DAY * 2 + i * 3600);
        }
        let t = b.track("RU", "steam:1").unwrap();
        assert_eq!(t.points.len(), MAX_POINTS);
        assert_eq!(t.low(DAY * 12).unwrap().0, 5);
    }

    #[test]
    fn old_prices_leave_but_the_one_in_force_stays() {
        let mut b = PriceBook::default();
        b.record("RU", "steam:1", &rub(10), 10, DAY);
        b.record("RU", "steam:1", &rub(90), 90, 2 * DAY);
        b.record("RU", "steam:1", &rub(80), 90, 600 * DAY);
        let t = b.track("RU", "steam:1").unwrap();
        assert_eq!(t.points, vec![Seen(2 * DAY, 90, 90), Seen(600 * DAY, 80, 90)]);
        assert_eq!(t.low(600 * DAY), Some((80, 600 * DAY)));
    }

    #[test]
    fn games_are_bounded_and_the_wishlist_goes_last() {
        let mut b = PriceBook::default();
        for i in 0..(MAX_GAMES as i64 + 50) {
            b.record("RU", &format!("steam:{i}"), &rub(1), 1, 1000 + i);
        }
        b.trim(&|k| k == "steam:0");
        assert_eq!(b.tracks.len(), MAX_GAMES);
        assert!(b.track("RU", "steam:0").is_some() && b.track("RU", "steam:1").is_none());
    }

    #[test]
    fn currency_change_and_a_clock_from_the_future() {
        let mut b = PriceBook::default();
        b.record("RU", "steam:1", &rub(100), 100, DAY);
        b.record("RU", "steam:1", &Money::new(5, "USD"), 5, 2 * DAY);
        let t = b.track("RU", "steam:1").unwrap();
        assert_eq!((t.currency.as_str(), t.points.len()), ("USD", 1), "two currencies are never compared");
        b.record("RU", "steam:1", &Money::new(1, "USD"), 5, 9000 * DAY);
        assert!(b.record("RU", "steam:1", &Money::new(4, "USD"), 5, 3 * DAY));
        assert_eq!(b.track("RU", "steam:1").unwrap().points, vec![Seen(2 * DAY, 5, 5), Seen(3 * DAY, 4, 5)]);
    }

    #[test]
    fn adopts_the_wishlist_history_once() {
        let mut w = Wishlist::default();
        w.add("steam:1", "A", 0);
        w.record_price("steam:1", "RU", &rub(100), DAY);
        w.record_price("steam:1", "RU", &rub(70), 2 * DAY);
        let mut b = PriceBook::default();
        assert!(b.adopt(&w));
        assert_eq!(b.track("RU", "steam:1").unwrap().low(3 * DAY), Some((70, 2 * DAY)));
        b.record("RU", "steam:1", &rub(60), 100, 4 * DAY);
        assert!(!b.adopt(&w));
        assert_eq!(b.track("RU", "steam:1").unwrap().points.len(), 3);
    }

    #[test]
    fn roundtrip_and_damage() {
        let d = std::env::temp_dir().join(format!("hex-shop-book-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let p = d.join("prices.json");
        assert_eq!(PriceBook::load(&p), PriceBook::default());
        let mut b = PriceBook::default();
        b.record("RU", "steam:1", &rub(100), 200, DAY);
        b.save(&p);
        assert_eq!(PriceBook::load(&p), b);
        std::fs::write(&p, br#"{"schemaVersion": 9999, "tracks": {}}"#).unwrap();
        let newer = PriceBook::load(&p);
        assert!(newer.read_only, "a file of a newer version is not overwritten");
        newer.save(&p);
        assert!(std::fs::read_to_string(&p).unwrap().contains("9999"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn discounts_are_checked() {
        let now = 200 * DAY;
        let mut honest = PriceBook::default();
        honest.record("RU", "k", &rub(1000), 1000, now - 90 * DAY);
        honest.record("RU", "k", &rub(500), 1000, now - DAY);
        assert_eq!(honest.track("RU", "k").unwrap().judge(500, 1000, 50, now), Judged { real_discount: 50, inflated: false });
        // sold at the "sale" price nearly all the time
        let mut usual = PriceBook::default();
        usual.record("RU", "k", &rub(500), 1000, now - 90 * DAY);
        usual.record("RU", "k", &rub(500), 1000, now);
        assert!(usual.track("RU", "k").unwrap().judge(500, 1000, 50, now).inflated);
        // raised right before the sale
        let mut raised = PriceBook::default();
        raised.record("RU", "k", &rub(520), 520, now - 20 * DAY);
        raised.record("RU", "k", &rub(500), 1000, now - DAY);
        assert_eq!(raised.track("RU", "k").unwrap().judge(500, 1000, 50, now), Judged { real_discount: 4, inflated: true });
        // first seen during a two-week sale: no verdict against it
        let mut fresh = PriceBook::default();
        fresh.record("RU", "k", &rub(500), 1000, now - 14 * DAY);
        fresh.record("RU", "k", &rub(500), 1000, now);
        assert!(!fresh.track("RU", "k").unwrap().judge(500, 1000, 50, now).inflated);
    }
}
