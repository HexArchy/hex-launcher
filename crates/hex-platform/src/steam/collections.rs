//! What a player sorted in Steam's own library: favourites, hidden games and collections of one account. Only read, never written.
//!
//! Steam keeps them in `userdata/<account>/config/cloudstorage/cloud-storage-namespace-<n>.json`: an array of
//! `[key, {timestamp, value, is_deleted}]`, where `value` is JSON in a text. The shape is Valve's own and may change: whatever is not
//! understood is left out, and nothing of it (names, numbers) belongs in a log.

use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;

const MAX_FILE: u64 = 16 * 1024 * 1024;
const MAX_LISTS: usize = 500;
const MAX_IDS: usize = 20_000;
/// As long as a collection of Hex may be called.
const MAX_NAME: usize = 40;
const KEY: &str = "user-collections.";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SteamShelves {
    pub favorite: Vec<u32>,
    pub hidden: Vec<u32>,
    pub lists: Vec<Shelf>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shelf {
    pub name: String,
    pub ids: Vec<u32>,
    /// Steam fills it by a rule: only the games added by hand are known.
    pub partly: bool,
}

/// `account`: the 32-bit account id. `None`: nothing there that could be read.
pub fn read(root: &Path, account: u32) -> Option<SteamShelves> {
    if account == 0 {
        return None;
    }
    let dir = root.join("userdata").join(account.to_string()).join("config").join("cloudstorage");
    let file = |n: u64| small_text(&dir.join(format!("cloud-storage-namespace-{n}.json")));
    let spaces = small_text(&dir.join("cloud-storage-namespaces.json")).map(|t| namespaces(&t)).unwrap_or_default();
    let mark = format!("\"{KEY}");
    let text = spaces.into_iter().filter_map(file).find(|t| t.contains(&mark)).or_else(|| file(1))?;
    parse(&text)
}

fn small_text(p: &Path) -> Option<String> {
    let m = std::fs::metadata(p).ok()?;
    if !m.is_file() || m.len() > MAX_FILE {
        return None;
    }
    std::fs::read_to_string(p).ok()
}

/// `[[1,"12"],[3,"7"]]` -> 1, 3
fn namespaces(text: &str) -> Vec<u64> {
    let v: Value = serde_json::from_str(text).unwrap_or_default();
    v.as_array().into_iter().flatten().filter_map(|x| x.get(0)?.as_u64()).take(32).collect()
}

/// One file of the storage.
pub fn parse(text: &str) -> Option<SteamShelves> {
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let mut out = SteamShelves::default();
    for e in v.as_array()? {
        let Some(c) = collection(e) else { continue };
        let ids = numbers(&c["added"]);
        match c["id"].as_str() {
            Some("favorite") => out.favorite = ids,
            Some("hidden") => out.hidden = ids,
            _ if out.lists.len() < MAX_LISTS => {
                if let Some(name) = c["name"].as_str().and_then(tidy) {
                    out.lists.push(Shelf { name, ids, partly: c["filterSpec"].is_object() });
                }
            }
            _ => {}
        }
    }
    Some(out)
}

/// The collection in one entry, unless it was deleted or is something else.
fn collection(entry: &Value) -> Option<Value> {
    let (key, e) = (entry.get(0)?.as_str()?, entry.get(1)?);
    if !key.starts_with(KEY) || e["is_deleted"] == true {
        return None;
    }
    serde_json::from_str::<Value>(e["value"].as_str()?).ok().filter(Value::is_object)
}

fn numbers(v: &Value) -> Vec<u32> {
    let ids: BTreeSet<u32> = v.as_array().into_iter().flatten().take(MAX_IDS).filter_map(|n| u32::try_from(n.as_u64()?).ok()).filter(|n| *n > 0).collect();
    ids.into_iter().collect()
}

fn tidy(name: &str) -> Option<String> {
    let clean: String = name.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let one = crate::files::nfc(&clean.split_whitespace().collect::<Vec<_>>().join(" "));
    let cut: String = one.chars().take(MAX_NAME).collect();
    let cut = cut.trim_end();
    (!cut.is_empty()).then(|| cut.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn entry(key: &str, value: Value) -> Value {
        json!([key, { "key": key, "timestamp": 1_700_000_000, "value": value.to_string(), "version": "1" }])
    }
    fn storage(entries: &[Value]) -> String {
        Value::Array(entries.to_vec()).to_string()
    }

    #[test]
    fn favourites_hidden_games_and_named_lists() {
        let text = storage(&[
            entry("user-collections.favorite", json!({ "id": "favorite", "name": "Favorites", "added": [30, 10, 10], "removed": [] })),
            entry("user-collections.hidden", json!({ "id": "hidden", "name": "Hidden", "added": [20] })),
            entry("user-collections.uc-a", json!({ "id": "uc-a", "name": "  Co-op \n evening ", "added": [10, 20], "removed": [5] })),
            entry("user-collections.uc-b", json!({ "id": "uc-b", "name": "Rogue", "added": [40], "filterSpec": { "nFormatVersion": 2 } })),
            entry("user-collections.uc-c", json!({ "id": "uc-c", "name": "No games" })),
            entry("showcases.1", json!({ "id": "x", "name": "Other", "added": [1] })),
        ]);
        let list = |name: &str, ids: &[u32], partly| Shelf { name: name.into(), ids: ids.into(), partly };
        let want = vec![list("Co-op evening", &[10, 20], false), list("Rogue", &[40], true), list("No games", &[], false)];
        assert_eq!(parse(&text), Some(SteamShelves { favorite: vec![10, 30], hidden: vec![20], lists: want }));
    }

    #[test]
    fn what_is_deleted_or_broken_is_left_out_and_the_rest_counts() {
        let text = storage(&[
            json!(["user-collections.uc-a", { "timestamp": 1, "is_deleted": true }]),
            json!(["user-collections.uc-b", { "is_deleted": true, "value": "{\"id\":\"uc-b\",\"name\":\"Old\",\"added\":[1]}" }]),
            json!(["user-collections.uc-c", { "value": "{\"id\":" }]),
            json!(["user-collections.uc-d", { "value": "[1]" }]),
            json!(["user-collections.uc-e", { "value": 5 }]),
            json!("user-collections.uc-f"),
            json!([]),
            entry("user-collections.uc-g", json!({ "id": "uc-g", "name": "  ", "added": [1] })),
            entry("user-collections.uc-h", json!({ "id": "uc-h", "name": "x".repeat(60), "added": ["1", -4, 0, 1.5, 99999999999u64, 7] })),
        ]);
        let got = parse(&text).unwrap();
        assert_eq!(got.lists, [Shelf { name: "x".repeat(40), ids: vec![7], partly: false }]);
        for odd in ["", "{}", "{\"a\":1}", "7", "[[["] {
            assert_eq!(parse(odd), None, "{odd}");
        }
    }

    #[test]
    fn the_file_is_found_through_steams_list_of_namespaces_or_without_it() {
        let root = std::env::temp_dir().join(format!("hex-shelves-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("userdata/77/config/cloudstorage");
        std::fs::create_dir_all(&dir).unwrap();
        let put = |n: &str, t: &str| std::fs::write(dir.join(n), t).unwrap();
        let fav = |id: u32| storage(&[entry("user-collections.favorite", json!({ "id": "favorite", "added": [id] }))]);
        assert_eq!(read(&root, 77), None);
        put("cloud-storage-namespace-1.json", &fav(1));
        put("cloud-storage-namespace-3.json", &fav(3));
        assert_eq!(read(&root, 77).unwrap().favorite, [1], "no list of namespaces");
        put("cloud-storage-namespaces.json", "[[2,\"9\"],[3,\"5\"],[1,\"5\"]]");
        assert_eq!(read(&root, 77).unwrap().favorite, [3], "the first one that has collections");
        for odd in ["{", "{\"1\":2}", "[1,[\"x\"],[],null]"] {
            put("cloud-storage-namespaces.json", odd);
            assert_eq!(read(&root, 77).unwrap().favorite, [1], "{odd}");
        }
        assert!(read(&root, 78).is_none() && read(&root, 0).is_none());
        let _ = std::fs::remove_dir_all(&root);
    }
}
