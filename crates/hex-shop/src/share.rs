//! The wishlist for sync between PCs: the user's own data as keyed values. Price history, badges and what was announced stay here.

use crate::money::Money;
use crate::offers::normalize_region;
use crate::service::ShopService;
use crate::types::ShopSettings;
use crate::wishlist::Wishlist;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

type Values = BTreeMap<String, Value>;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shared {
    /// Key -> `{ title, addedAt, target? }`.
    pub wishes: Values,
    /// Key -> true.
    pub ignored: Values,
    pub settings: Values,
}

fn good_key(k: &str) -> bool {
    k.strip_prefix("steam:").is_some_and(|n| !n.is_empty() && n.len() <= 12 && n.bytes().all(|b| b.is_ascii_digit()))
}

fn share(w: &Wishlist) -> Shared {
    let wish = |e: &crate::wishlist::WishEntry| {
        let mut v = json!({ "title": e.title, "addedAt": e.added_at });
        if let Some(t) = &e.target {
            v["target"] = json!(t);
        }
        v
    };
    Shared {
        wishes: w.items.iter().filter(|e| good_key(&e.key)).map(|e| (e.key.clone(), wish(e))).collect(),
        ignored: w.ignored.iter().filter(|k| good_key(k)).map(|k| (k.clone(), true.into())).collect(),
        settings: fields(&w.settings).into_iter().collect(),
    }
}

fn fields(s: &ShopSettings) -> Map<String, Value> {
    let mut o = serde_json::to_value(s).ok().and_then(|v| v.as_object().cloned()).unwrap_or_default();
    o.remove("active"); // follows from the others
    o
}

/// What nobody chose. The region is the country of this computer, so whatever it is counts as such until it is changed.
fn unchosen(s: &ShopSettings) -> Values {
    fields(&ShopSettings { region: s.region.clone(), ..ShopSettings::default() }).into_iter().collect()
}

impl ShopService {
    /// The values, and those of the settings nobody chose. `None`: the file could not be read, so nothing can be said about it.
    pub fn shared(&self) -> Option<(Shared, Values)> {
        let w = self.lock();
        (!w.read_only).then(|| (share(&w), unchosen(&w.settings)))
    }

    /// The list was empty or put back from an older copy when it was opened: a game that is missing was not removed by the user.
    pub fn is_doubtful(&self) -> bool {
        self.lock().doubtful
    }

    pub fn trust(&self) {
        self.lock().doubtful = false;
    }

    /// Makes the values `want`. A game that stays keeps its price history. Returns what is there then. `Ok(None)`:
    /// they are not `seen` any more, nothing was done.
    pub fn take_shared(&self, seen: &Shared, want: &Shared) -> Result<Option<Shared>, String> {
        let mut w = self.lock();
        if w.read_only || share(&w) != *seen {
            return Ok(None);
        }
        let mut new = w.clone();
        new.items.retain(|e| !good_key(&e.key) || want.wishes.contains_key(&e.key));
        for (key, v) in want.wishes.iter().filter(|(k, _)| good_key(k)).take(5000) {
            if seen.wishes.get(key) == Some(v) {
                continue;
            }
            let Some(title) = v["title"].as_str().map(|t| t.chars().filter(|c| !c.is_control()).take(200).collect::<String>()) else { continue };
            let target = serde_json::from_value::<Money>(v["target"].clone()).ok().filter(|m| m.minor > 0 && m.minor < 1_000_000_000 && m.currency.len() <= 4);
            new.add(key, &title, 0);
            if let Some(e) = new.items.iter_mut().find(|e| e.key == *key) {
                (e.title, e.added_at) = (title, v["addedAt"].as_i64().unwrap_or(0).max(0));
                if e.target != target {
                    (e.target, e.target_notified) = (target, false);
                }
            }
        }
        new.ignored.retain(|k| !good_key(k) || want.ignored.contains_key(k));
        for k in want.ignored.keys().filter(|k| good_key(k) && !seen.ignored.contains_key(*k)) {
            new.set_ignored(k, true);
        }
        for (k, v) in want.settings.iter().filter(|(k, v)| seen.settings.get(*k).is_some_and(|s| s != *v)) {
            let mut o = fields(&new.settings);
            o.insert(k.clone(), v.clone());
            let Ok(s) = serde_json::from_value::<ShopSettings>(Value::Object(o)) else { continue };
            let currency = s.currency.is_empty() || s.currency.len() == 3 && s.currency.bytes().all(|c| c.is_ascii_uppercase());
            if currency && normalize_region(&s.region).as_ref() == Some(&s.region) {
                new.settings = s;
            }
        }
        if new != *w {
            self.try_save(&new)?;
            *w = new;
        }
        Ok(Some(share(&w)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_store::Paths;

    #[test]
    fn what_comes_from_elsewhere_keeps_the_price_history_and_bad_values_out() {
        let d = std::env::temp_dir().join(format!("hex-shop-share-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let s = ShopService::open(&Paths::new(&d));
        assert!(s.is_doubtful(), "no file: an empty list says nothing");
        s.trust();
        s.lock().add("steam:1", "One", 5);
        s.lock().add("steam:2", "Two", 6);
        s.lock().record_price("steam:1", "RU", &Money::rub(100), 10);
        let (seen, plain) = s.shared().unwrap();
        assert!(seen.settings.contains_key("region") && plain["region"] == seen.settings["region"] && !seen.settings.contains_key("active"));
        let mut want = seen.clone();
        want.wishes.remove("steam:2");
        want.wishes.get_mut("steam:1").unwrap()["target"] = json!(Money::rub(50));
        want.wishes.insert("steam:3".into(), json!({ "title": "Three", "addedAt": 9 }));
        want.wishes.insert("epic:x".into(), json!({ "title": "bad" }));
        want.ignored.insert("steam:7".into(), true.into());
        want.settings.insert("region".into(), "russia".into());
        want.settings.insert("epicCatalog".into(), true.into());
        want.settings.insert("later".into(), 1.into());
        assert!(s.take_shared(&Shared::default(), &want).unwrap().is_none(), "changed meanwhile");
        assert!(s.take_shared(&seen, &want).unwrap().is_some());
        let w = Wishlist::load(&d.join("shop").join("wishlist.json"));
        assert_eq!(w.items.iter().map(|e| e.key.as_str()).collect::<Vec<_>>(), ["steam:1", "steam:3"]);
        assert_eq!((w.items[0].target.clone(), w.points("steam:1", "RU").len(), w.ignored.len()), (Some(Money::rub(50)), 1, 1));
        assert!(w.settings.epic_catalog && w.settings.region == seen.settings["region"]);
        assert!(!w.doubtful);
        let _ = std::fs::remove_dir_all(&d);
    }
}
