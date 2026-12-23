//! What addons are told (`contributes.events`, `hex.events.on`). The app reports what happened; this decides who may hear it and how much of
//! it: names of games only with `games.read`, nothing without the event's own permission.

use crate::content::{clean_text, valid_item_key};
use crate::host::AddonHost;
use crate::perms::{event_need, Permission};
use serde_json::{json, Map, Value};
use std::collections::HashSet;

const MAX_IDS: usize = 100;

fn count(v: Option<&Value>) -> u64 {
    v.and_then(Value::as_u64).unwrap_or(0).min(1_000_000)
}

/// Without `games.read` a listener hears that a game started, not which one: an id like `steam:730` names it as well as its title does.
fn game(v: Option<&Value>, titles: bool) -> Option<Value> {
    let o = v?.as_object()?;
    let id = o.get("id")?.as_str().filter(|s| !s.is_empty() && s.len() <= 200 && !s.chars().any(char::is_control))?;
    if !titles {
        return Some(Value::Null);
    }
    let text = |k: &str| o.get(k).and_then(|t| clean_text(t, 120));
    Some(json!({ "id": id, "title": text("title"), "source": text("source"), "installed": o.get("installed").and_then(Value::as_bool).unwrap_or(false) }))
}

fn payload(name: &str, data: &Value, titles: bool, hidden: &HashSet<String>) -> Option<Value> {
    match name {
        "library.changed" => {
            let mut out = Map::new();
            out.insert("total".into(), count(data.get("total")).into());
            out.insert("installed".into(), count(data.get("installed")).into());
            if titles {
                for k in ["added", "removed"] {
                    // a game that was just hidden is still named in `removed`: the addon knew it
                    let shown = |id: &&str| k == "removed" || !hidden.contains(*id);
                    let ids: Vec<&str> =
                        data.get(k).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).filter(shown).take(MAX_IDS).collect();
                    out.insert(k.into(), json!(ids));
                }
            }
            Some(Value::Object(out))
        }
        "game.started" => Some(json!({ "game": game(data.get("game"), titles)? })),
        "game.stopped" => Some(json!({ "game": game(data.get("game"), titles)?, "seconds": count(data.get("seconds")) })),
        "download.changed" => {
            // the same reduction as an addon's own answer, so every listener sees one shape whoever the download belongs to
            let from = data.as_object()?;
            let id = from.get("id")?.as_str().filter(|s| !s.is_empty() && s.len() <= 200 && !s.chars().any(char::is_control))?;
            let mut v = serde_json::to_value(crate::store::sanitize_download(from, id)?).ok()?;
            let o = v.as_object_mut()?;
            o.remove("game");
            if titles {
                o.insert("id".into(), json!(id));
            } else {
                o.remove("title");
                o.insert("id".into(), Value::Null);
            }
            o.insert("source".into(), json!(from.get("source").and_then(Value::as_str).filter(|s| valid_item_key(s))));
            Some(v)
        }
        _ => None,
    }
}

impl AddonHost {
    /// Who hears about `name`, and what each of them gets: enabled addons that declared the event and hold its permission.
    /// `hidden`: ids of the games the user hid. No addon hears of those, as in `hex.games.list`.
    pub fn event_targets(&self, name: &str, data: &Value, hidden: &HashSet<String>) -> Vec<(String, Value)> {
        let Some(need) = event_need(name) else { return Vec::new() };
        let about = [data.pointer("/game/id"), data.get("id")];
        if about.into_iter().flatten().filter_map(Value::as_str).any(|id| hidden.contains(id)) {
            return Vec::new();
        }
        let g = self.lock();
        g.addons
            .iter()
            .filter(|(id, m)| m.entry.is_some() && Self::is_on(&g, id) && m.contributes.events.iter().any(|e| e == name))
            .filter_map(|(id, _)| {
                let granted = Self::declared_granted(&g, id);
                if !granted.contains(&need) {
                    return None;
                }
                Some((id.clone(), payload(name, data, granted.contains(&Permission::GamesRead), hidden)?))
            })
            .collect()
    }
}
