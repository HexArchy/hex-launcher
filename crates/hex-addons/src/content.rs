//! What an addon hands back for display is data, never markup: tiles and games with plain text, an image from its own package (or a small
//! data: image) and an optional launch target. These functions turn whatever the addon returned into that shape and drop what does not fit.

use crate::manifest::is_image_path;
use serde::Serialize;
use serde_json::Value;

pub const MAX_ITEMS: usize = 60;
pub const MAX_TITLE: usize = 80;
pub const MAX_SUBTITLE: usize = 120;
pub const MAX_DATA_ART: usize = 150 * 1024;
/// Link schemes a launch target may use: web pages and the stores' own launchers. Nothing else (no `file:`, `javascript:`, `ms-*:` ...).
pub const URL_SCHEMES: [&str; 7] = ["https", "http", "steam", "com.epicgames.launcher", "goggalaxy", "uplay", "battlenet"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Launch {
    Url { url: String },
    Exe { exe: String, args: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: String,
    pub title: String,
    pub subtitle: Option<String>,
    /// A path inside the addon's package, or a `data:image/...;base64,` url.
    pub art: Option<String>,
    pub launch: Option<Launch>,
    /// A library game this entry stands for (the UI then shows that game, with its own art). Only with `games.read`.
    pub game: Option<String>,
}

#[derive(Debug, Clone, Copy)]
pub struct ItemRules {
    /// Library games need something to start; home tiles may be activated by the addon itself.
    pub require_launch: bool,
    /// The addon holds `launch.exe`.
    pub allow_exe: bool,
    /// The addon holds `games.read`: it may point at library games.
    pub allow_game: bool,
    pub max: usize,
}

/// One line of plain text: no control characters, trimmed, cut at `max` characters.
pub fn clean_text(v: &Value, max: usize) -> Option<String> {
    let s = v.as_str()?;
    let s: String = s.chars().filter(|c| !c.is_control()).collect();
    let s = s.trim();
    if s.is_empty() {
        None
    } else {
        Some(s.chars().take(max).collect())
    }
}

fn valid_art(s: &str) -> bool {
    if let Some(rest) = s.strip_prefix("data:image/") {
        let Some((kind, b64)) = rest.split_once(";base64,") else { return false };
        return ["png", "jpeg", "webp", "gif"].contains(&kind) && b64.len() <= MAX_DATA_ART && b64.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='));
    }
    is_image_path(s)
}

fn valid_item_key(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b':' | b'-'))
}

pub fn sanitize_launch(v: &Value, allow_exe: bool) -> Option<Launch> {
    let o = v.as_object()?;
    if let Some(u) = o.get("url").and_then(Value::as_str) {
        if u.len() > 512 || u.chars().any(|c| c.is_control() || c == ' ' || c == '"') {
            return None;
        }
        let parsed = url::Url::parse(u).ok()?;
        if !URL_SCHEMES.contains(&parsed.scheme()) {
            return None;
        }
        if matches!(parsed.scheme(), "http" | "https") {
            match parsed.host() {
                Some(url::Host::Domain(d)) if crate::net::valid_host_rule(&d.to_ascii_lowercase()) => {}
                _ => return None,
            }
            if !parsed.username().is_empty() || parsed.password().is_some() {
                return None;
            }
        }
        return Some(Launch::Url { url: parsed.to_string() });
    }
    if let Some(e) = o.get("exe").and_then(Value::as_str) {
        if !allow_exe || !valid_exe_path(e) {
            return None;
        }
        let args = match o.get("args") {
            None | Some(Value::Null) => String::new(),
            Some(a) => {
                let a = a.as_str()?;
                if a.len() > 300 || a.chars().any(|c| c.is_control()) {
                    return None;
                }
                a.to_string()
            }
        };
        return Some(Launch::Exe { exe: e.to_string(), args });
    }
    None
}

/// `C:\Games\x\game.exe`: an absolute drive path to an .exe, nothing clever in it.
pub fn valid_exe_path(p: &str) -> bool {
    let b = p.as_bytes();
    p.len() >= 8
        && p.len() <= 260
        && b[0].is_ascii_alphabetic()
        && p[1..].starts_with(":\\")
        && p.to_ascii_lowercase().ends_with(".exe")
        && !p.contains("..")
        && !p.contains("\\\\")
        && !p.chars().any(|c| c.is_control() || matches!(c, '"' | '<' | '>' | '|' | '*' | '?' | '%' | '/'))
        && !p[2..].contains(':')
}

/// Tiles / games from the addon's answer: a JSON array (or `{ "items": [...] }`). Bad entries are dropped, the rest stay.
pub fn sanitize_items(v: &Value, rules: ItemRules) -> Vec<Item> {
    let arr = match v {
        Value::Array(a) => a,
        Value::Object(o) => match o.get("items") {
            Some(Value::Array(a)) => a,
            _ => return Vec::new(),
        },
        _ => return Vec::new(),
    };
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for x in arr.iter().take(rules.max.min(MAX_ITEMS) * 2) {
        let Some(o) = x.as_object() else { continue };
        let Some(id) = o.get("id").and_then(Value::as_str).filter(|s| valid_item_key(s)) else { continue };
        let Some(title) = o.get("title").and_then(|t| clean_text(t, MAX_TITLE)) else { continue };
        if !seen.insert(id.to_string()) {
            continue;
        }
        let game = o.get("game").and_then(Value::as_str).filter(|s| rules.allow_game && valid_item_key(s)).map(str::to_string);
        let launch = o.get("launch").and_then(|l| sanitize_launch(l, rules.allow_exe));
        if rules.require_launch && launch.is_none() {
            continue;
        }
        out.push(Item {
            id: id.to_string(),
            title,
            subtitle: o.get("subtitle").and_then(|s| clean_text(s, MAX_SUBTITLE)),
            art: o.get("art").and_then(Value::as_str).filter(|a| valid_art(a)).map(str::to_string),
            launch,
            game,
        });
        if out.len() >= rules.max.min(MAX_ITEMS) {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const TILES: ItemRules = ItemRules { require_launch: false, allow_exe: false, allow_game: false, max: 30 };
    const GAMES: ItemRules = ItemRules { require_launch: true, allow_exe: false, allow_game: false, max: 60 };

    #[test]
    fn tiles_keep_text_and_drop_markup_channels() {
        let v = json!([
            { "id": "a", "title": "  Hello\u{0}<b>x</b>  ", "subtitle": "s", "art": "img/a.png" },
            { "id": "b", "title": "No art", "art": "http://evil/x.png" },
            { "id": "c", "title": "Script art", "art": "data:text/html;base64,AAAA" },
            { "id": "d", "title": "ok art", "art": "data:image/png;base64,iVBORw0KGgo=" },
            { "id": "bad id", "title": "x" },
            { "id": "e" },
            { "id": "a", "title": "dup" },
            "junk", 5, null,
        ]);
        let out = sanitize_items(&v, TILES);
        let ids: Vec<&str> = out.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, ["a", "b", "c", "d"]);
        assert_eq!(out[0].title, "Hello<b>x</b>"); // markup is just text: the UI only ever sets textContent
        assert_eq!(out[0].art.as_deref(), Some("img/a.png"));
        assert!(out[1].art.is_none() && out[2].art.is_none());
        assert!(out[3].art.is_some());
    }

    #[test]
    fn limits() {
        let many: Vec<Value> = (0..500).map(|i| json!({"id": format!("i{i}"), "title": "t".repeat(500)})).collect();
        let out = sanitize_items(&Value::Array(many), TILES);
        assert_eq!(out.len(), 30);
        assert_eq!(out[0].title.chars().count(), MAX_TITLE);
        assert!(sanitize_items(&json!("x"), TILES).is_empty());
        assert_eq!(sanitize_items(&json!({"items": [{"id":"a","title":"A"}]}), TILES).len(), 1);
    }

    #[test]
    fn launch_urls() {
        let g = |u: &str| json!([{ "id": "g", "title": "G", "launch": { "url": u } }]);
        assert_eq!(sanitize_items(&g("steam://run/730"), GAMES).len(), 1);
        assert_eq!(sanitize_items(&g("https://example.com/play"), GAMES).len(), 1);
        for bad in ["javascript:alert(1)", "file:///c:/Windows/System32/calc.exe", "ms-settings:", "http://127.0.0.1/x", "https://localhost/", "https://u:p@example.com/", "ftp://example.com/", "steam://run/1 --x", "cmd.exe"] {
            assert!(sanitize_items(&g(bad), GAMES).is_empty(), "{bad}");
        }
    }

    #[test]
    fn exe_needs_the_permission_and_a_clean_path() {
        let g = json!([{ "id": "g", "title": "G", "launch": { "exe": "C:\\Games\\Foo\\foo.exe", "args": "-windowed" } }]);
        assert!(sanitize_items(&g, GAMES).is_empty());
        let with = ItemRules { allow_exe: true, ..GAMES };
        let out = sanitize_items(&g, with);
        assert_eq!(out[0].launch, Some(Launch::Exe { exe: "C:\\Games\\Foo\\foo.exe".into(), args: "-windowed".into() }));
        for bad in ["foo.exe", "C:\\Games\\..\\foo.exe", "C:\\Games\\foo.bat", "\\\\server\\share\\a.exe", "C:\\a\\b.exe\" /c calc", "C:/Games/foo.exe", "C:\\%TEMP%\\a.exe", "C:\\a:b\\c.exe", "C:\\a|b\\c.exe"] {
            assert!(!valid_exe_path(bad), "{bad}");
        }
        let ctl = json!([{ "id": "g", "title": "G", "launch": { "exe": "C:\\Games\\Foo\\foo.exe", "args": "a\nb" } }]);
        assert!(sanitize_items(&ctl, with).is_empty());
    }

    #[test]
    fn game_references_need_games_read() {
        let v = json!([{ "id": "a", "title": "A", "game": "steam:730" }, { "id": "b", "title": "B", "game": "bad id" }]);
        let without = sanitize_items(&v, TILES);
        assert!(without.iter().all(|i| i.game.is_none()));
        let with = sanitize_items(&v, ItemRules { allow_game: true, ..TILES });
        assert_eq!(with[0].game.as_deref(), Some("steam:730"));
        assert!(with[1].game.is_none());
    }

    #[test]
    fn tiles_may_have_no_launch() {
        let out = sanitize_items(&json!([{ "id": "a", "title": "A" }]), TILES);
        assert_eq!(out.len(), 1);
        assert!(sanitize_items(&json!([{ "id": "a", "title": "A" }]), GAMES).is_empty());
    }
}
