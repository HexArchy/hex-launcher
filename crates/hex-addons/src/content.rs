//! What an addon hands back for display is data, never markup: tiles and games with plain text, an image from its own package (or a small
//! data: image) and an optional launch target. These functions turn whatever the addon returned into that shape and drop what does not fit.

use crate::manifest::is_image_path;
use serde::Serialize;
use serde_json::Value;

/// Hard ceiling for any list; each kind has its own lower limit in [`ItemRules::max`].
pub const MAX_ITEMS: usize = 500;
pub const MAX_TITLE: usize = 80;
pub const MAX_SUBTITLE: usize = 120;
pub const MAX_DATA_ART: usize = 150 * 1024;
/// Link schemes a launch target may use: web pages and the stores' own launchers. Nothing else (no `file:`, `javascript:`, `ms-*:` ...).
pub const URL_SCHEMES: [&str; 7] = ["https", "http", "steam", "com.epicgames.launcher", "goggalaxy", "uplay", "battlenet"];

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
            Launch::Exe { exe, args } => std::iter::once(exe).chain(args.iter()).map(|a| format!("\"{a}\"")).collect::<Vec<_>>().join(" "),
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

pub fn sanitize_launch(v: &Value, allow_exe: bool) -> Option<Launch> {
    let o = v.as_object()?;
    if let Some(u) = o.get("url").and_then(Value::as_str) {
        if u.len() > 512 || u.chars().any(|c| c.is_control() || c == ' ' || c == '"') {
            return None;
        }
        let parsed = url::Url::parse(u).ok()?;
        if !URL_SCHEMES.contains(&parsed.scheme()) || !scheme_target_ok(u, &parsed) {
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
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(a)) if a.len() <= MAX_ARGS => {
                let mut v = Vec::new();
                for x in a {
                    let s = x.as_str()?;
                    if s.len() > 200 || s.chars().any(|c| c.is_control()) {
                        return None;
                    }
                    v.push(s.to_string());
                }
                v
            }
            Some(_) => return None, // a single string would have to be split: not accepted
        };
        return Some(Launch::Exe { exe: e.to_string(), args });
    }
    None
}

pub const MAX_ARGS: usize = 16;

/// Programs an addon may never start, wherever they sit: shells, script hosts and other things that run what they are told.
pub const BLOCKED_PROGRAMS: [&str; 14] =
    ["cmd", "powershell", "powershell_ise", "pwsh", "wscript", "cscript", "mshta", "rundll32", "regsvr32", "msiexec", "bash", "wsl", "wslhost", "conhost"];

/// Folders an addon may never start anything from (and the user cannot pick as its program folder).
pub fn forbidden_dir(p: &str) -> bool {
    let l = p.to_ascii_lowercase().replace('/', "\\");
    let rest = l.get(2..).unwrap_or("");
    rest.starts_with("\\windows\\")
        || rest == "\\windows"
        || ["\\system32", "\\syswow64", "\\windowsapps", "\\sysnative"].iter().any(|d| rest.contains(&format!("{d}\\")) || rest.ends_with(d))
}

/// The program's file name without extension, lower case.
fn program_name(p: &str) -> String {
    let f = p.rsplit('\\').next().unwrap_or(p).to_ascii_lowercase();
    f.strip_suffix(".exe").unwrap_or(&f).to_string()
}

/// Is `exe` inside `root` (a folder the user picked)? Case-insensitive, whole path components only.
pub fn within_root(exe: &str, root: &str) -> bool {
    let (e, r) = (exe.to_ascii_lowercase(), root.trim_end_matches(['\\', '/']).to_ascii_lowercase());
    !r.is_empty() && e.len() > r.len() + 1 && e.starts_with(&r) && e.as_bytes()[r.len()] == b'\\'
}

/// An absolute drive path (`C:\...`) with nothing clever in it, outside the system folders.
fn plain_drive_path(p: &str) -> bool {
    let b = p.as_bytes();
    b.len() >= 3
        && b[0].is_ascii_alphabetic()
        && p[1..].starts_with(":\\")
        && !p[2..].contains(':')
        && !p.contains("..")
        && !p.contains("\\\\")
        && !p.chars().any(|c| c.is_control() || matches!(c, '"' | '<' | '>' | '|' | '*' | '?' | '%' | '/'))
        && !forbidden_dir(p)
}

/// A folder the user may pick for an addon's programs: an absolute drive path, not a system place.
pub fn valid_exe_root(p: &str) -> bool {
    // the last check: not a bare drive root
    p.len() >= 4 && p.len() <= 240 && plain_drive_path(p) && p[3..].trim_end_matches('\\').contains(|c: char| c != '\\')
}

/// Store links only: `steam://store/<id>`, `steam://nav/...`; nothing that starts a game or passes arguments (`steam://run/..`,
/// `rungameid`, the `//` argument form), for any scheme.
fn scheme_target_ok(raw: &str, u: &url::Url) -> bool {
    let l = raw.to_ascii_lowercase();
    if matches!(u.scheme(), "http" | "https") {
        return true;
    }
    if l.contains("rungameid") || l.contains("/run/") || l.ends_with("/run") || l.contains("-applaunch") {
        return false;
    }
    let after = l.split_once("://").map(|x| x.1).unwrap_or("");
    if after.contains("//") {
        return false;
    }
    if u.scheme() == "steam" {
        return matches!(u.host_str(), Some("store" | "nav"));
    }
    true
}

/// `C:\Games\x\game.exe`: an absolute drive path to an .exe, nothing clever in it, not a system folder, not an interpreter.
pub fn valid_exe_path(p: &str) -> bool {
    p.len() >= 8 && p.len() <= 260 && plain_drive_path(p) && p.to_ascii_lowercase().ends_with(".exe") && !BLOCKED_PROGRAMS.contains(&program_name(p).as_str())
}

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
        assert_eq!(sanitize_items(&g("steam://store/730"), GAMES).len(), 1);
        assert_eq!(sanitize_items(&g("steam://nav/games"), GAMES).len(), 1);
        assert_eq!(sanitize_items(&g("https://example.com/play"), GAMES).len(), 1);
        for bad in [
            "steam://run/730",
            "steam://run/730//-console",
            "steam://rungameid/730",
            "steam://rungameid/730//-windowed",
            "steam://store/730//-x",
            "steam://open/console",
            "com.epicgames.launcher://apps/x//-y",
            "uplay://launch/1/0//x",
            "steam://store/1/-applaunch",
            "javascript:alert(1)",
            "file:///c:/Windows/System32/calc.exe",
            "ms-settings:",
            "http://127.0.0.1/x",
            "https://localhost/",
            "https://u:p@example.com/",
            "ftp://example.com/",
            "steam://run/1 --x",
            "cmd.exe",
        ] {
            assert!(sanitize_items(&g(bad), GAMES).is_empty(), "{bad}");
        }
    }

    #[test]
    fn exe_needs_the_permission_and_a_clean_path() {
        let g = json!([{ "id": "g", "title": "G", "launch": { "exe": "C:\\Games\\Foo\\foo.exe", "args": ["-windowed", "-w 1 2"] } }]);
        assert!(sanitize_items(&g, GAMES).is_empty());
        let with = ItemRules { allow_exe: true, ..GAMES };
        let out = sanitize_items(&g, with);
        // arguments stay separate: "-w 1 2" is ONE argument
        assert_eq!(out[0].launch, Some(Launch::Exe { exe: "C:\\Games\\Foo\\foo.exe".into(), args: vec!["-windowed".into(), "-w 1 2".into()] }));
        // a single string (it would need splitting) is not accepted
        let s = json!([{ "id": "g", "title": "G", "launch": { "exe": "C:\\Games\\Foo\\foo.exe", "args": "-windowed" } }]);
        assert!(sanitize_items(&s, with).is_empty());
        for bad in [
            "foo.exe",
            "C:\\Games\\..\\foo.exe",
            "C:\\Games\\foo.bat",
            "\\\\server\\share\\a.exe",
            "C:\\a\\b.exe\" /c calc",
            "C:/Games/foo.exe",
            "C:\\%TEMP%\\a.exe",
            "C:\\a:b\\c.exe",
            "C:\\a|b\\c.exe",
        ] {
            assert!(!valid_exe_path(bad), "{bad}");
        }
        let ctl = json!([{ "id": "g", "title": "G", "launch": { "exe": "C:\\Games\\Foo\\foo.exe", "args": ["a\nb"] } }]);
        assert!(sanitize_items(&ctl, with).is_empty());
        let many = json!([{ "id": "g", "title": "G", "launch": { "exe": "C:\\Games\\Foo\\foo.exe", "args": vec!["x"; 17] } }]);
        assert!(sanitize_items(&many, with).is_empty());
    }

    #[test]
    fn system_folders_and_interpreters_are_refused() {
        for bad in [
            "C:\\Windows\\System32\\calc.exe",
            "C:\\Windows\\notepad.exe",
            "C:\\WINDOWS\\SysWOW64\\x.exe",
            "D:\\Games\\System32\\x.exe",
            "C:\\Program Files\\WindowsApps\\a\\b.exe",
            "C:\\Games\\cmd.exe",
            "C:\\Games\\PowerShell.exe",
            "C:\\Games\\pwsh.exe",
            "C:\\Games\\wscript.exe",
            "C:\\Games\\cscript.exe",
            "C:\\Games\\mshta.exe",
            "C:\\Games\\rundll32.exe",
            "C:\\Games\\regsvr32.exe",
            "C:\\Games\\msiexec.exe",
            "C:\\Games\\bash.exe",
            "C:\\Games\\wsl.exe",
            "C:\\Games\\CMD.EXE",
        ] {
            assert!(!valid_exe_path(bad), "{bad}");
        }
        assert!(valid_exe_path("C:\\Games\\Windows Tycoon\\game.exe"));
        assert!(valid_exe_path("D:\\Games\\cmdr\\cmdr.exe"));
    }

    #[test]
    fn program_folders_are_whole_components() {
        assert!(within_root("C:\\Games\\Foo\\foo.exe", "C:\\Games"));
        assert!(within_root("c:\\games\\foo\\foo.exe", "C:\\Games\\"));
        assert!(!within_root("C:\\GamesEvil\\foo.exe", "C:\\Games"));
        assert!(!within_root("C:\\Games", "C:\\Games"));
        assert!(!within_root("D:\\Games\\foo.exe", "C:\\Games"));
        assert!(!within_root("C:\\a.exe", ""));
        for ok in ["D:\\Games", "C:\\Users\\me\\Games\\"] {
            assert!(valid_exe_root(ok), "{ok}");
        }
        for bad in ["C:\\", "C:", "C:\\Windows", "C:\\Windows\\Temp", "C:\\x\\System32", "D:\\a\\..\\b", "\\\\srv\\share", "Games", "C:/Games"] {
            assert!(!valid_exe_root(bad), "{bad}");
        }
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
