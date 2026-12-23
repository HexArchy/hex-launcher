//! Wishlist export / import (the user's own data only: games, target prices, "not interested", shop settings; never price history or caches).

use crate::money::Money;
use crate::service::ShopService;
use crate::types::ShopSettings;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BackupItem {
    pub key: String,
    pub title: String,
    pub added_at: i64,
    pub target: Option<Money>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ShopBackup {
    pub items: Vec<BackupItem>,
    pub ignored: Vec<String>,
    pub settings: Option<ShopSettings>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupMerge {
    pub added: u32,
    pub updated: u32,
}

fn valid_key(k: &str) -> bool {
    k.len() <= 64 && k.starts_with("steam:") && k[6..].chars().all(|c| c.is_ascii_digit()) && k.len() > 6
}

impl ShopService {
    pub fn export_backup(&self) -> ShopBackup {
        let w = self.lock();
        ShopBackup {
            items: w.items.iter().map(|e| BackupItem { key: e.key.clone(), title: e.title.clone(), added_at: e.added_at, target: e.target.clone() }).collect(),
            ignored: w.ignored.clone(),
            settings: Some(w.settings.clone()),
        }
    }

    /// Merge into what is there: new games are added, a target price is filled in where there is none, nothing is removed. With
    /// `replace` the list becomes what the file says; a game that stays keeps its price history. Entries with a bad key or an
    /// absurd target are skipped. Shop settings are replaced when the file has them. An error means it was not saved.
    pub fn import_backup(&self, b: &ShopBackup, replace: bool) -> Result<BackupMerge, String> {
        let mut r = BackupMerge::default();
        let now = self.now();
        let mut w = self.lock();
        if replace {
            w.items.retain(|e| b.items.iter().any(|i| i.key == e.key));
            w.items.iter_mut().for_each(|e| e.target = None);
            w.ignored.clear();
        }
        for it in b.items.iter().take(5000) {
            if !valid_key(&it.key) {
                continue;
            }
            let target = it.target.clone().filter(|m| m.minor > 0 && m.minor < 1_000_000_000 && m.currency.len() <= 4);
            let title: String = it.title.chars().take(200).collect();
            if w.add(&it.key, &title, if it.added_at > 0 { it.added_at } else { now }) {
                r.added += 1;
            } else if target.is_some() && w.find(&it.key).is_some_and(|e| e.target.is_none()) {
                r.updated += 1;
            } else {
                continue;
            }
            if let Some(e) = w.items.iter_mut().find(|e| e.key == it.key) {
                if target.is_some() {
                    e.target = target;
                    e.target_notified = false;
                }
            }
        }
        for k in b.ignored.iter().take(2000) {
            if valid_key(k) {
                w.set_ignored(k, true);
            }
        }
        if let Some(s) = &b.settings {
            if let Some(region) = crate::offers::normalize_region(&s.region) {
                w.settings = ShopSettings { region, ..s.clone() };
            }
        }
        self.try_save(&w)?;
        Ok(r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_store::Paths;

    #[test]
    fn export_import_roundtrip_merges() {
        let d = std::env::temp_dir().join(format!("hex-shop-backup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let a = ShopService::open(&Paths::new(&d));
        let backup = ShopBackup {
            items: vec![
                BackupItem { key: "steam:1245620".into(), title: "Elden Ring".into(), added_at: 5, target: Some(Money::new(150000, "RUB")) },
                BackupItem { key: "evil/../x".into(), title: "bad".into(), ..Default::default() },
                BackupItem { key: "steam:10".into(), title: "Plain".into(), added_at: 0, target: Some(Money::new(-5, "RUB")) },
            ],
            ignored: vec!["steam:99".into(), "nope".into()],
            settings: Some(ShopSettings { region: "kz".into(), ..Default::default() }),
        };
        let r = a.import_backup(&backup, false).unwrap();
        assert_eq!((r.added, r.updated), (2, 0));
        let out = a.export_backup();
        assert_eq!(out.items.len(), 2);
        assert_eq!(out.items[0].target, Some(Money::new(150000, "RUB")));
        assert_eq!(out.items[1].target, None, "a negative target is dropped");
        assert_eq!(out.ignored, vec!["steam:99".to_string()]);
        assert_eq!(out.settings.unwrap().region, "KZ");
        // second import: nothing new, the target set here wins; replacing takes the file's
        let mut again = backup.clone();
        again.items[0].target = Some(Money::new(100000, "RUB"));
        let r2 = a.import_backup(&again, false).unwrap();
        assert_eq!((r2.added, r2.updated), (0, 0));
        again.items.truncate(1);
        again.ignored.clear();
        a.import_backup(&again, true).unwrap();
        assert_eq!((a.export_backup().items.len(), a.export_backup().ignored.len()), (1, 0));
        // the file survives a reopen
        let b = ShopService::open(&Paths::new(&d));
        assert_eq!(b.export_backup().items[0].target, Some(Money::new(100000, "RUB")));
        let _ = std::fs::remove_dir_all(&d);
    }
}
