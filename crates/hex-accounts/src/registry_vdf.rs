//! Steam's "registry" on Linux and macOS: `registry.vdf`, the text file that stands in for `HKCU\Software\Valve\Steam`.
//!
//! The account switcher needs the same few values on every OS: `AutoLoginUser`, `RememberPassword` (written while Steam is shut
//! down), and `ActiveProcess\{pid,ActiveUser}` + `RunningAppID` (read while it runs). Pure text in, text out; the file IO and the
//! process side are in hex-app (`steamswitch.rs`).
//!
//! ```text
//! "Registry"
//! {
//!     "HKCU"
//!     {
//!         "Software"
//!         {
//!             "Valve"
//!             {
//!                 "Steam"
//!                 {
//!                     "AutoLoginUser"     "knight_acc"
//!                     "RememberPassword"  "1"
//!                     "ActiveProcess"     { "pid" "4242"  "ActiveUser" "1039" }
//! ```

use hex_sources::vdf;
use std::path::{Path, PathBuf};

/// The values of the Steam key that the switcher reads.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RegistryState {
    pub auto_login_user: Option<String>,
    /// `ActiveProcess\pid` of the running client (0 = none).
    pub pid: u32,
    /// `ActiveProcess\ActiveUser`: the signed-in account id (0 = nobody).
    pub active_user: u32,
    /// `RunningAppID`: the game Steam runs now (0 = none).
    pub running_app_id: u32,
}

const PATH: [&str; 5] = ["Registry", "HKCU", "Software", "Valve", "Steam"];

pub fn parse(text: &str) -> RegistryState {
    let Ok(v) = vdf::parse_text(text) else { return RegistryState::default() };
    let Some(steam) = v.path(&PATH).or_else(|| v.children().first().and_then(|(_, r)| r.path(&PATH[1..]))) else { return RegistryState::default() };
    let num = |o: Option<&vdf::Vdf>, k: &str| o.and_then(|n| n.get_u64(k)).and_then(|n| u32::try_from(n).ok()).unwrap_or(0);
    let active = steam.get("ActiveProcess");
    RegistryState {
        auto_login_user: steam.get_str("AutoLoginUser").filter(|s| !s.is_empty()).map(str::to_string),
        pid: num(active, "pid"),
        active_user: num(active, "ActiveUser"),
        running_app_id: steam.get_u64("RunningAppID").and_then(|n| u32::try_from(n).ok()).unwrap_or(0),
    }
}

/// Where Steam keeps `registry.vdf`. `root` is the Steam folder Hex found (the one holding `steamapps`).
/// Linux: `~/.steam/registry.vdf` (Flatpak: its own `.steam`); macOS: inside the Steam folder.
pub fn candidates(root: &Path, home: &Path, macos: bool) -> Vec<PathBuf> {
    if macos {
        return vec![root.join("registry.vdf")];
    }
    let flatpak = home.join(".var/app/com.valvesoftware.Steam");
    if root.starts_with(&flatpak) {
        return vec![flatpak.join(".steam/registry.vdf")];
    }
    vec![home.join(".steam/registry.vdf"), root.join("registry.vdf")]
}

/// Account names are `[A-Za-z0-9_.-]` in Steam; anything else is refused instead of being written into a text file.
pub fn valid_account(name: &str) -> bool {
    !name.is_empty() && name.len() <= 64 && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
}

/// `AutoLoginUser = account` and `RememberPassword = 1` inside the Steam key; every other line is kept byte for byte.
/// `None` when the file has no Steam key or the account name is odd.
pub fn with_auto_login(text: &str, account: &str) -> Option<String> {
    if !valid_account(account) {
        return None;
    }
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let lines: Vec<&str> = text.split(eol).collect();
    let mut out: Vec<String> = Vec::with_capacity(lines.len() + 2);
    let mut stack: Vec<String> = Vec::new();
    let mut pending: Option<String> = None;
    let (mut set_user, mut set_remember, mut in_steam_done) = (false, false, false);
    let (mut indent_seen, mut key_indent) = (false, String::new());
    for line in &lines {
        let t = line.trim();
        let in_steam = stack.len() == PATH.len() && stack.iter().zip(PATH).all(|(a, b)| a.eq_ignore_ascii_case(b));
        if t == "{" {
            stack.push(pending.take().unwrap_or_default());
        } else if t == "}" {
            if in_steam {
                // leaving the Steam key: add what was missing, indented like the keys of this block
                let ind = if indent_seen { key_indent.clone() } else { format!("{}\t", leading(line)) };
                if !set_user {
                    out.push(format!("{ind}\"AutoLoginUser\"\t\t\"{account}\""));
                }
                if !set_remember {
                    out.push(format!("{ind}\"RememberPassword\"\t\t\"1\""));
                }
                set_user = true;
                set_remember = true;
                in_steam_done = true;
            }
            stack.pop();
            pending = None;
        } else if in_steam {
            match quoted(t).as_slice() {
                [k, _] if k.eq_ignore_ascii_case("AutoLoginUser") => {
                    key_indent = leading(line).to_string();
                    indent_seen = true;
                    out.push(format!("{}\"{k}\"\t\t\"{account}\"", leading(line)));
                    set_user = true;
                    continue;
                }
                [k, _] if k.eq_ignore_ascii_case("RememberPassword") => {
                    key_indent = leading(line).to_string();
                    indent_seen = true;
                    out.push(format!("{}\"{k}\"\t\t\"1\"", leading(line)));
                    set_remember = true;
                    continue;
                }
                [_, _] => {
                    key_indent = leading(line).to_string();
                    indent_seen = true;
                }
                [k] => pending = Some(k.clone()),
                _ => {}
            }
        } else if let [k] = quoted(t).as_slice() {
            pending = Some(k.clone());
        }
        out.push((*line).to_string());
    }
    in_steam_done.then(|| out.join(eol))
}

fn leading(line: &str) -> &str {
    &line[..line.len() - line.trim_start().len()]
}

/// The quoted tokens of one line (`"a"  "b"` -> [a, b]); anything else on the line is ignored.
fn quoted(t: &str) -> Vec<String> {
    let (mut out, mut cur, mut inq, mut esc) = (Vec::new(), String::new(), false, false);
    for c in t.chars() {
        if inq {
            if esc {
                cur.push(c);
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                out.push(std::mem::take(&mut cur));
                inq = false;
            } else {
                cur.push(c);
            }
        } else if c == '"' {
            inq = true;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\"Registry\"\n{\n\t\"HKCU\"\n\t{\n\t\t\"Software\"\n\t\t{\n\t\t\t\"Valve\"\n\t\t\t{\n\t\t\t\t\"Steam\"\n\t\t\t\t{\n\t\t\t\t\t\"language\"\t\t\"english\"\n\t\t\t\t\t\"AutoLoginUser\"\t\t\"old_acc\"\n\t\t\t\t\t\"ActiveProcess\"\n\t\t\t\t\t{\n\t\t\t\t\t\t\"pid\"\t\t\"4242\"\n\t\t\t\t\t\t\"ActiveUser\"\t\t\"1039\"\n\t\t\t\t\t}\n\t\t\t\t\t\"RunningAppID\"\t\t\"570\"\n\t\t\t\t}\n\t\t\t\t\"Other\"\n\t\t\t\t{\n\t\t\t\t\t\"AutoLoginUser\"\t\t\"not_ours\"\n\t\t\t\t}\n\t\t\t}\n\t\t}\n\t}\n}\n";

    #[test]
    fn reads_the_values_the_switcher_needs() {
        let s = parse(SAMPLE);
        assert_eq!(s, RegistryState { auto_login_user: Some("old_acc".into()), pid: 4242, active_user: 1039, running_app_id: 570 });
        assert_eq!(parse("garbage {"), RegistryState::default());
        assert_eq!(parse("\"Registry\"\n{\n}\n"), RegistryState::default());
    }

    #[test]
    fn replaces_the_login_and_adds_remember_inside_the_steam_key_only() {
        let new = with_auto_login(SAMPLE, "knight_acc").unwrap();
        let s = parse(&new);
        assert_eq!(s.auto_login_user.as_deref(), Some("knight_acc"));
        assert_eq!((s.pid, s.active_user, s.running_app_id), (4242, 1039, 570), "the rest is untouched");
        assert!(new.contains("\"RememberPassword\"\t\t\"1\""));
        assert!(new.contains("\"not_ours\""), "a same-named key of another block stays");
        assert_eq!(new.matches("AutoLoginUser").count(), 2);
        // a second run changes nothing
        assert_eq!(with_auto_login(&new, "knight_acc").unwrap(), new);
        // CRLF files stay CRLF
        let crlf = SAMPLE.replace('\n', "\r\n");
        let n = with_auto_login(&crlf, "x_y").unwrap();
        assert!(n.contains("\r\n") && !n.replace("\r\n", "").contains('\n'));
        assert_eq!(parse(&n).auto_login_user.as_deref(), Some("x_y"));
    }

    #[test]
    fn adds_the_login_when_the_file_has_none_and_refuses_odd_names() {
        let bare = SAMPLE.replace("\t\t\t\t\t\"AutoLoginUser\"\t\t\"old_acc\"\n", "");
        assert_eq!(parse(&bare).auto_login_user, None);
        assert_eq!(parse(&with_auto_login(&bare, "bob").unwrap()).auto_login_user.as_deref(), Some("bob"));
        for bad in ["", "a b", "a\"b", "a\nb", "x\\y", &"a".repeat(65)] {
            assert!(with_auto_login(SAMPLE, bad).is_none(), "{bad:?}");
        }
        assert!(with_auto_login("\"Registry\"\n{\n}\n", "bob").is_none(), "no Steam key to edit");
    }

    #[test]
    fn registry_file_locations() {
        let home = Path::new("/home/u");
        assert_eq!(
            candidates(Path::new("/home/u/.local/share/Steam"), home, false),
            vec![PathBuf::from("/home/u/.steam/registry.vdf"), PathBuf::from("/home/u/.local/share/Steam/registry.vdf")]
        );
        assert_eq!(
            candidates(Path::new("/home/u/.var/app/com.valvesoftware.Steam/.local/share/Steam"), home, false),
            vec![PathBuf::from("/home/u/.var/app/com.valvesoftware.Steam/.steam/registry.vdf")]
        );
        let mac = Path::new("/Users/u/Library/Application Support/Steam");
        assert_eq!(candidates(mac, Path::new("/Users/u"), true), vec![mac.join("registry.vdf")]);
    }
}
