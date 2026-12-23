//! Smart collections: a named library filter that updates itself.
//!
//! Kept in `library.json` as `smartCollections: { "version": 1, "items": [{ "id", "name", "rules": { .. } }] }`. The block stays raw
//! JSON here: rules are evaluated by the UI (`ui/js/rules.js`), and whatever this build does not understand (a rule, a field of an
//! item, a whole item) is written back as it was, so switching between builds never loses a collection.
use crate::StoreError;
use hex_core::SmartCollection;
use serde_json::{json, Map, Value};

const VERSION: u64 = 1;
const MAX_ITEMS: usize = 50;
const MAX_RULES: usize = 40;
const MAX_RULES_BYTES: usize = 8 * 1024;

fn items(v: &Value) -> &[Value] {
    v.get("items").and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn read(v: &Value) -> Option<SmartCollection> {
    let s = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_string).filter(|s| !s.is_empty());
    Some(SmartCollection { id: s("id")?, name: s("name")?, rules: v.get("rules").and_then(Value::as_object).cloned().unwrap_or_default() })
}

/// The collections this build can read, in creation order.
pub fn list(v: &Value) -> Vec<SmartCollection> {
    items(v).iter().filter_map(read).collect()
}

/// The item list for writing. A block whose shape is unknown (a newer build) is refused, never replaced.
fn items_mut(v: &mut Value) -> Result<&mut Vec<Value>, StoreError> {
    if v.is_null() {
        *v = json!({ "version": VERSION, "items": [] });
    }
    v.get_mut("items").and_then(Value::as_array_mut).ok_or_else(|| StoreError::Other("smart collections were saved by a newer version".into()))
}

/// Creates (`id` = None) or changes a collection. `name` must already be cleaned; `new_id` seeds the id of a new one.
pub fn save(v: &mut Value, id: Option<&str>, name: &str, rules: Map<String, Value>, new_id: i64) -> Result<SmartCollection, StoreError> {
    if rules.len() > MAX_RULES || serde_json::to_string(&rules)?.len() > MAX_RULES_BYTES {
        return Err(StoreError::Other("too many rules".into()));
    }
    let list = items_mut(v)?;
    let has = |list: &[Value], id: &str| list.iter().any(|x| x.get("id").and_then(Value::as_str) == Some(id));
    let id = match id {
        Some(id) => {
            let it = list.iter_mut().find(|x| x.get("id").and_then(Value::as_str) == Some(id)).and_then(Value::as_object_mut);
            let it = it.ok_or_else(|| StoreError::Other("unknown smart collection".into()))?;
            it.insert("name".into(), name.into());
            it.insert("rules".into(), Value::Object(rules.clone()));
            id.to_string()
        }
        None => {
            if list.len() >= MAX_ITEMS {
                return Err(StoreError::Other("too many collections".into()));
            }
            let mut n = new_id;
            while has(list, &format!("{n:x}")) {
                n += 1;
            }
            let id = format!("{n:x}");
            list.push(json!({ "id": id, "name": name, "rules": rules }));
            id
        }
    };
    Ok(SmartCollection { id, name: name.to_string(), rules })
}

pub fn remove(v: &mut Value, id: &str) -> Result<(), StoreError> {
    if !v.is_null() {
        items_mut(v)?.retain(|x| x.get("id").and_then(Value::as_str) != Some(id));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(v: Value) -> Map<String, Value> {
        v.as_object().cloned().unwrap()
    }

    #[test]
    fn create_change_remove() {
        let mut v = Value::Null;
        let a = save(&mut v, None, "Short", rules(json!({ "genre": 3 })), 255).unwrap();
        let b = save(&mut v, None, "Big", rules(json!({})), 255).unwrap();
        assert_eq!((a.id.as_str(), b.id.as_str()), ("ff", "100"), "ids never repeat");
        save(&mut v, Some("ff"), "Shorter", rules(json!({ "genre": 4 })), 0).unwrap();
        assert_eq!(list(&v)[0].name, "Shorter");
        assert_eq!(list(&v)[0].rules["genre"], 4);
        assert!(save(&mut v, Some("nope"), "x", Map::new(), 0).is_err());
        remove(&mut v, "ff").unwrap();
        assert_eq!(list(&v).len(), 1);
    }

    #[test]
    fn data_of_another_build_survives_an_edit() {
        let mut v = json!({ "version": 7, "sharing": true, "items": [
            { "id": "1", "name": "A", "rules": { "genre": 3, "mood": "calm" }, "icon": "star" },
            { "kind": "folder", "children": [1, 2] },
        ] });
        assert_eq!(list(&v).len(), 1, "an item that can not be read is skipped, not an error");
        let mut r = list(&v)[0].rules.clone();
        assert_eq!(r["mood"], "calm", "unknown rules reach the UI, which sends them back");
        r.insert("genre".into(), 4.into());
        save(&mut v, Some("1"), "B", r, 0).unwrap();
        assert_eq!(v["version"], 7);
        assert_eq!(v["sharing"], true);
        assert_eq!(v["items"][0], json!({ "id": "1", "name": "B", "rules": { "genre": 4, "mood": "calm" }, "icon": "star" }));
        assert_eq!(v["items"][1]["kind"], "folder");
        let mut odd = json!({ "version": 9, "items": { "a": 1 } });
        let before = odd.clone();
        assert!(list(&odd).is_empty());
        assert!(save(&mut odd, None, "x", Map::new(), 1).is_err() && remove(&mut odd, "a").is_err());
        assert_eq!(odd, before, "an unknown shape is never overwritten");
    }
}
