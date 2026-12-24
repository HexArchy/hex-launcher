//! Steam's settings for one game, in `userdata/<account>/config/localconfig.vdf`:
//!
//! ```text
//! "UserLocalConfigStore"
//! {
//!     "apps"                                     this one, not the "apps" with the play times below "Software"
//!     {
//!         "1145360"
//!         {
//!             "OverlayAppEnable"            "0"  the box "Steam overlay" in the game's properties; not there: on
//!             "UseSteamControllerConfig"    "0"  Steam Input: 0 off, 1 or not there as Steam decides, 2 on
//! ```
//! Both keys as other projects found them (ValveSoftware/steam-for-linux#2804, OpenH1/OpenH1#641), not from a document of Valve's. The
//! file holds names of friends and much else: nothing of it is looked at, and every byte but this one line stays. Text in, text out.

use hex_platform::steam::edit::{items, line_start, Item};
use hex_platform::vdf::{self, Vdf};

const ROOT: &str = "UserLocalConfigStore";
const APPS: &str = "apps";
const OVERLAY: &str = "OverlayAppEnable";
const INPUT: &str = "UseSteamControllerConfig";
/// The switch for all games: `system` / `EnableGameOverlay`.
const ALL: [&str; 2] = ["system", "EnableGameOverlay"];
pub const OFF: &str = "0";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settings {
    pub overlay: Option<String>,
    /// Steam Input: known only when somebody has set it for this game.
    pub input: Option<bool>,
    /// The overlay is off for all games: then the switch of one game does nothing.
    pub all_off: bool,
}

/// The one item of that name. None: there is none, or more than one, and nobody knows which one Steam means.
fn only<'a, 'b>(list: &'b [Item<'a>], key: &str) -> Option<&'b Item<'a>> {
    let mut found = list.iter().filter(|i| i.key.eq_ignore_ascii_case(key));
    found.next().filter(|_| found.next().is_none())
}

/// The inside of the block of this game. Hex makes none: without one, nothing is known about the game either.
fn game(text: &str, appid: u32) -> Option<(usize, usize)> {
    let from = if text.starts_with('\u{feff}') { 3 } else { 0 };
    let id = appid.to_string();
    [ROOT, APPS, &id].iter().try_fold((from, text.len()), |at, k| only(&items(text, at.0, at.1)?, k)?.inside)
}

/// None: not a file this code knows, or nothing in it about this game.
pub fn read(text: &str, appid: u32) -> Option<Settings> {
    let at = game(text, appid)?;
    let list = items(text, at.0, at.1)?;
    let value = |key: &str| match list.iter().filter(|i| i.key.eq_ignore_ascii_case(key)).count() {
        0 => Some(None),
        _ => only(&list, key)?.value.map(|(a, b)| Some(text[a..b].to_string())),
    };
    let whole = vdf::parse_text(text).ok()?;
    let input = match value(INPUT)?.as_deref() {
        Some("0") => Some(false),
        Some("2") => Some(true),
        _ => None,
    };
    Some(Settings { overlay: value(OVERLAY)?, input, all_off: whole.get(ROOT)?.path(&ALL).and_then(Vdf::as_str) == Some(OFF) })
}

/// The text with this value of the overlay for this game, `None`: without the line. No answer when the file is not what it should be:
/// then it must stay as it is.
pub fn with_overlay(text: &str, appid: u32, to: Option<&str>) -> Option<String> {
    if to.is_some_and(|v| v.is_empty() || v.len() > 8 || !v.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    let old = read(text, appid)?.overlay;
    if old.as_deref() == to {
        return Some(text.to_string());
    }
    let at = game(text, appid)?;
    let list = items(text, at.0, at.1)?;
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut out = text.to_string();
    match (only(&list, OVERLAY), to) {
        (Some(i), Some(v)) => {
            let (a, b) = i.value?;
            out.replace_range(a..b, v);
        }
        (Some(i), None) => {
            let end = i.end + if text[i.end..].starts_with(eol) { eol.len() } else { 0 };
            out.replace_range(line_start(text, i.start)..end, "");
        }
        (None, Some(v)) => {
            // as the line above it is, below the last one
            let last = list.last()?;
            let tabs = &text[line_start(text, last.start)..last.start];
            out.insert_str(last.end, &format!("{eol}{tabs}\"{OVERLAY}\"\t\t\"{v}\""));
        }
        (None, None) => {}
    }
    // read again as Steam would: this is what was asked for, and nothing else is different
    let rest = |t: &str| Some(without(&vdf::parse_text(t).ok()?, &[ROOT, APPS, &appid.to_string()]));
    (read(&out, appid)?.overlay.as_deref() == to && rest(&out)? == rest(text)?).then_some(out)
}

/// The tree without this game's line.
fn without(v: &Vdf, path: &[&str]) -> Vdf {
    let Vdf::Obj(kids) = v else { return v.clone() };
    let Some((first, more)) = path.split_first() else { return Vdf::Obj(kids.iter().filter(|(k, _)| !k.eq_ignore_ascii_case(OVERLAY)).cloned().collect()) };
    Vdf::Obj(kids.iter().map(|(k, x)| (k.clone(), if k.eq_ignore_ascii_case(first) { without(x, more) } else { x.clone() })).collect())
}

/// Made up; in the form of Steam's files.
#[cfg(test)]
pub(crate) const FILE: &str = "\"UserLocalConfigStore\"\n{\n\t\"friends\"\n\t{\n\t\t\"1\"\n\t\t{\n\t\t\t\"name\"\t\t\"a \\\"b\\\" }\"\n\t\t}\n\t}\n\t\"Software\"\n\t{\n\t\t\"Valve\"\n\t\t{\n\t\t\t\"Steam\"\n\t\t\t{\n\t\t\t\t\"apps\"\n\t\t\t\t{\n\t\t\t\t\t\"7\"\n\t\t\t\t\t{\n\t\t\t\t\t\t\"Playtime\"\t\t\"90\"\n\t\t\t\t\t}\n\t\t\t\t}\n\t\t\t}\n\t\t}\n\t}\n\t\"apps\"\n\t{\n\t\t\"7\"\n\t\t{\n\t\t\t\"UseSteamControllerConfig\"\t\t\"0\"\n\t\t}\n\t\t\"8\"\n\t\t{\n\t\t\t\"OverlayAppEnable\"\t\t\"1\"\n\t\t\t\"UseSteamControllerConfig\"\t\t\"2\"\n\t\t}\n\t}\n\t\"system\"\n\t{\n\t\t\"EnableGameOverlay\"\t\t\"1\"\n\t}\n}\n";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_right_apps() {
        assert_eq!(read(FILE, 7), Some(Settings { overlay: None, input: Some(false), all_off: false }));
        assert_eq!(read(FILE, 8), Some(Settings { overlay: Some("1".into()), input: Some(true), all_off: false }));
        assert_eq!(read(FILE, 9), None, "nothing is known about it");
        assert!(read(&FILE.replace("\"EnableGameOverlay\"\t\t\"1\"", "\"EnableGameOverlay\"\t\t\"0\""), 7).unwrap().all_off);
        let as_steam_decides = FILE.replace("\"UseSteamControllerConfig\"\t\t\"0\"", "\"UseSteamControllerConfig\"\t\t\"1\"");
        assert_eq!(read(&as_steam_decides, 7).unwrap().input, None);
    }

    #[test]
    fn there_and_back_byte_for_byte() {
        for text in [FILE.to_string(), FILE.replace('\n', "\r\n"), format!("\u{feff}{FILE}")] {
            let off = with_overlay(&text, 7, Some(OFF)).unwrap();
            assert_eq!(read(&off, 7).unwrap().overlay.as_deref(), Some(OFF));
            let lines = |t: &str| t.lines().count();
            assert_eq!(lines(&off), lines(&text) + 1);
            assert!(off.contains("\t\t\t\"OverlayAppEnable\"\t\t\"0\""));
            assert_eq!(with_overlay(&off, 7, None).unwrap(), text);
            let set = with_overlay(&text, 8, Some(OFF)).unwrap();
            assert_eq!(set.len(), text.len());
            assert_eq!(with_overlay(&set, 8, Some("1")).unwrap(), text);
        }
    }

    #[test]
    fn another_order_other_letters_all_in_one_line() {
        let odd =
            "\"userlocalconfigstore\" { \"system\" { } \"Apps\" { \"8\" { } \"7\" { \"overlayappenable\" \"1\" \"x\" { \"OverlayAppEnable\" \"1\" } } } }";
        let off = with_overlay(odd, 7, Some(OFF)).unwrap();
        assert_eq!(off, odd.replace("\"overlayappenable\" \"1\"", "\"overlayappenable\" \"0\""));
        assert_eq!(with_overlay(odd, 8, Some(OFF)), None, "an empty block: nothing is known about the game");
    }

    #[test]
    fn what_is_not_as_expected_is_left_alone() {
        let twice = FILE.replace("\"8\"", "\"7\"");
        let two_lines = FILE.replace("\"OverlayAppEnable\"\t\t\"1\"", "\"OverlayAppEnable\"\t\t\"1\"\n\t\t\t\"OverlayAppEnable\"\t\t\"0\"");
        let a_block = FILE.replace("\"OverlayAppEnable\"\t\t\"1\"", "\"OverlayAppEnable\"\n\t\t\t{\n\t\t\t}");
        assert_eq!((with_overlay(&twice, 7, Some(OFF)), read(&two_lines, 8), read(&a_block, 8)), (None, None, None));
        for cut in (0..FILE.len() - 1).filter(|i| FILE.is_char_boundary(*i)) {
            assert_eq!(with_overlay(&FILE[..cut], 7, Some(OFF)), None, "cut off at {cut}");
        }
        for junk in ["", "junk", "{}", "\"UserLocalConfigStore\"", "\0\0\0\0", "\"a\" \"b"] {
            assert_eq!((read(junk, 7), with_overlay(junk, 7, Some(OFF))), (None, None), "{junk:?}");
        }
        for v in ["", "0\" \"x", "yes", "123456789"] {
            assert_eq!(with_overlay(FILE, 7, Some(v)), None);
        }
    }
}
