//! What an addon hands back for display is data, never markup: tiles and games with plain text, an image from its own package (or a small
//! data: image) and an optional launch target. These functions turn whatever the addon returned into that shape and drop what does not fit.

use crate::manifest::is_image_path;
use crate::{links, programs};
use serde::Serialize;
use serde_json::Value;

/// Hard ceiling for any list; each kind has its own lower limit in [`ItemRules::max`].
pub const MAX_ITEMS: usize = 500;
/// Tiles of one row on Home.
pub const MAX_TILES: usize = 30;
pub const MAX_TITLE: usize = 80;
pub const MAX_SUBTITLE: usize = 120;
pub const MAX_DATA_ART: usize = 150 * 1024;
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Launch {
    Url {
        url: String,
    },
    /// `args` go to the program as separate arguments (never split on whitespace, never through a shell).
    Exe {
        exe: String,
        args: Vec<String>,
    },
}

impl Launch {
    /// The exact command, as shown to the user before the first start: `"C:\Games\x.exe" "-windowed" "-w 1 2"`.
    pub fn command_line(&self) -> String {
        match self {
            Launch::Url { url } => url.clone(),
            Launch::Exe { exe, args } => {
                std::iter::once(exe).chain(args.iter()).map(|a| format!("\"{}\"", a.replace('"', "\\\""))).collect::<Vec<_>>().join(" ")
            }
        }
    }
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
    /// Its link was a store's link that does more than show a page: a press says so instead of doing nothing.
    pub refused: bool,
    /// A library game this entry stands for (the UI then shows that game, with its own art). Only with `games.read`.
    pub game: Option<String>,
}

#[derive(Debug, Clone, Copy)]
pub struct ItemRules<'a> {
    /// Library games need something to start; home tiles may be activated by the addon itself.
    pub require_launch: bool,
    pub policy: &'a Policy,
    /// The addon holds `games.read`: it may point at library games.
    pub allow_game: bool,
    pub max: usize,
}

/// Characters that show nothing but change what the text around them looks like: writing direction, zero width, line separators, tags.
/// With them a name or a path can be made to read as something else.
pub fn is_invisible(c: char) -> bool {
    // the fillers and the blank Braille cell are "letters" that draw nothing: a name made of them would look empty
    matches!(c, '\u{ad}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{3164}' | '\u{ffa0}' | '\u{2800}' | '\u{180e}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}' | '\u{e0000}'..='\u{e007f}')
}

/// One line of plain text: no control or invisible characters, trimmed, cut at `max` characters.
pub fn clean_text(v: &Value, max: usize) -> Option<String> {
    let s = v.as_str()?;
    let s: String = s.chars().filter(|c| !c.is_control() && !is_invisible(*c)).collect();
    let s = s.trim();
    if s.is_empty() {
        None
    } else {
        Some(s.chars().take(max).collect())
    }
}

/// A path inside the package, or a small `data:image/...;base64,` url.
pub(crate) fn valid_art(s: &str) -> bool {
    if let Some(rest) = s.strip_prefix("data:image/") {
        let Some((kind, b64)) = rest.split_once(";base64,") else { return false };
        return ["png", "jpeg", "webp", "gif"].contains(&kind)
            && b64.len() <= MAX_DATA_ART
            && b64.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='));
    }
    is_image_path(s)
}

pub(crate) fn valid_item_key(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b':' | b'-'))
}

/// What an addon may have opened right now.
#[derive(Debug, Clone, Default)]
pub struct Policy {
    /// Folders the user picked for its programs. Empty: no programs at all (or `launch.exe` is not granted).
    pub roots: Vec<String>,
    /// Integrations it answers for right now (`overrides`): it may start their games with their launcher's own link.
    pub answers_for: Vec<String>,
}

/// Why a launch target was not taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoLaunch {
    /// Not a target Hex knows, or a program outside the folders the user picked.
    Bad,
    /// A store's link that does more than show a page (see [`crate::links`]). The user is told so.
    Refused,
}

/// `{ url }` or `{ exe, args }`, checked against what this addon may do.
pub fn check_launch(v: &Value, policy: &Policy) -> Result<Launch, NoLaunch> {
    let o = v.as_object().ok_or(NoLaunch::Bad)?;
    if let Some(u) = o.get("url").and_then(Value::as_str) {
        return match links::check(u, &policy.answers_for) {
            Ok(url) => Ok(Launch::Url { url }),
            Err(links::LinkError::Refused) => Err(NoLaunch::Refused),
            Err(links::LinkError::Bad) => Err(NoLaunch::Bad),
        };
    }
    program(o, policy).ok_or(NoLaunch::Bad)
}

fn program(o: &serde_json::Map<String, Value>, policy: &Policy) -> Option<Launch> {
    let exe = o.get("exe")?.as_str().filter(|e| programs::valid_program(e) && policy.roots.iter().any(|r| programs::within(e, r)))?;
    let args = match o.get("args") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(a)) if a.len() <= MAX_ARGS => {
            let ok = |s: &&str| s.len() <= MAX_ARG && !s.chars().any(|c| c.is_control() || is_invisible(c));
            a.iter().map(|x| x.as_str().filter(ok).map(str::to_string)).collect::<Option<Vec<_>>>()?
        }
        Some(_) => return None, // a single string would have to be split: not accepted
    };
    Some(Launch::Exe { exe: exe.to_string(), args })
}

/// What a handler answers to something the user pressed: nothing, a message, a place to open, a game of the library to start.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Answer {
    pub toast: Option<String>,
    pub launch: Option<Launch>,
    /// The link was a store's link that does more than show a page.
    pub refused: bool,
    /// Id of a library game, only with `games.read`. Hex starts it like the user's own press on that game.
    pub play: Option<String>,
}

pub fn sanitize_answer(v: &Value, policy: &Policy, may_play: bool) -> Answer {
    let launch = v.get("launch").map(|l| check_launch(l, policy));
    Answer {
        toast: v.get("toast").and_then(|t| clean_text(t, 120)),
        refused: launch == Some(Err(NoLaunch::Refused)),
        launch: launch.and_then(Result::ok),
        play: v.get("play").and_then(Value::as_str).filter(|s| may_play && valid_item_key(s)).map(str::to_string),
    }
}

pub const MAX_ARGS: usize = 16;
pub const MAX_ARG: usize = 200;

/// The list in an answer: a bare JSON array, or `{ "items": [...] }`. Anything else is an empty list.
pub(crate) fn items_of(v: &Value) -> &[Value] {
    match v {
        Value::Array(a) => a,
        Value::Object(o) => match o.get("items") {
            Some(Value::Array(a)) => a,
            _ => &[],
        },
        _ => &[],
    }
}

/// Tiles / games from the addon's answer: a JSON array (or `{ "items": [...] }`). Bad entries are dropped, the rest stay.
pub fn sanitize_items(v: &Value, rules: ItemRules) -> Vec<Item> {
    let arr = items_of(v);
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
        let launch = o.get("launch").map(|l| check_launch(l, rules.policy));
        let refused = launch == Some(Err(NoLaunch::Refused));
        let launch = launch.and_then(Result::ok);
        if rules.require_launch && launch.is_none() && !refused {
            continue;
        }
        out.push(Item {
            id: id.to_string(),
            title,
            subtitle: o.get("subtitle").and_then(|s| clean_text(s, MAX_SUBTITLE)),
            art: o.get("art").and_then(Value::as_str).filter(|a| valid_art(a)).map(str::to_string),
            launch,
            refused,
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

    const NONE: Policy = Policy { roots: Vec::new(), answers_for: Vec::new() };
    const TILES: ItemRules = ItemRules { require_launch: false, policy: &NONE, allow_game: false, max: 30 };

    fn games(policy: &Policy) -> ItemRules<'_> {
        ItemRules { require_launch: true, policy, allow_game: false, max: 60 }
    }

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

    fn game(launch: Value) -> Value {
        json!([{ "id": "g", "title": "G", "launch": launch }])
    }

    #[test]
    fn a_refused_store_link_keeps_the_tile_and_says_so() {
        let g = |u: &str| sanitize_items(&game(json!({ "url": u })), games(&NONE));
        assert_eq!(g("steam://store/730")[0].launch, Some(Launch::Url { url: "steam://store/730".into() }));
        assert!(!g("https://example.com/play")[0].refused);
        let old = g("com.epicgames.launcher://apps/Sugar?action=launch");
        assert!(old[0].refused && old[0].launch.is_none());
        for bad in ["javascript:alert(1)", "file:///c:/x.exe", "ms-settings:", "cmd.exe"] {
            assert!(g(bad).is_empty(), "{bad}");
        }
    }

    #[test]
    fn a_program_needs_a_picked_folder_and_separate_arguments() {
        let run = |l: Value, p: &Policy| check_launch(&l, p).ok();
        let p = Policy { roots: vec!["C:\\Games".into(), "/home/me/Games".into()], ..Policy::default() };
        let ok = json!({ "exe": "C:\\Games\\Foo\\foo.exe", "args": ["-windowed", "-w 1 2"] });
        assert!(run(ok.clone(), &NONE).is_none());
        // arguments stay separate: "-w 1 2" is ONE argument
        assert_eq!(run(ok, &p), Some(Launch::Exe { exe: "C:\\Games\\Foo\\foo.exe".into(), args: vec!["-windowed".into(), "-w 1 2".into()] }));
        assert!(run(json!({ "exe": "/home/me/Games/x/run" }), &p).is_some());
        for bad in [
            json!({ "exe": "C:\\Games\\Foo\\foo.exe", "args": "-windowed" }),
            json!({ "exe": "C:\\Games\\Foo\\foo.exe", "args": ["a\nb"] }),
            json!({ "exe": "C:\\Games\\Foo\\foo.exe", "args": ["a\u{202e}b"] }),
            json!({ "exe": "C:\\Games\\Foo\\foo.exe", "args": vec!["x"; MAX_ARGS + 1] }),
            json!({ "exe": "C:\\Other\\foo.exe" }),
            json!({ "exe": "/home/me/other/run" }),
            json!({ "exe": "/home/me/Games/bash" }),
        ] {
            assert!(run(bad.clone(), &p).is_none(), "{bad}");
        }
    }

    #[test]
    fn text_cannot_hide_what_it_says() {
        assert_eq!(clean_text(&json!("a\u{202e}b\u{200b}c\u{2028}d\u{feff}"), 80).as_deref(), Some("abcd"));
        assert_eq!(clean_text(&json!("\u{200b}\u{2066}"), 80), None);
        assert_eq!(clean_text(&json!("👨\u{200d}👩 Привет"), 80).as_deref(), Some("👨\u{200d}👩 Привет"));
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
        assert!(sanitize_items(&json!([{ "id": "a", "title": "A" }]), games(&NONE)).is_empty());
    }
}
