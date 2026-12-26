//! Steam's own switch "Enable the Steam Overlay while in-game", in `userdata/<account>/config/localconfig.vdf`:
//!
//! ```text
//! "UserLocalConfigStore"
//! {
//!     "system"
//!     {
//!         "EnableGameOverlay"    "0"    not there: on
//! ```
//! The key as other projects found it, not from a document of Valve's. The file holds names of friends and much else: nothing of it is
//! looked at, and every byte but this one line stays. Text in, text out.

use hex_platform::steam::edit::{items, line_start, Item};
use hex_platform::vdf::{self, Vdf};

const ROOT: &str = "UserLocalConfigStore";
const SYSTEM: &str = "system";
const SHORTCUT: &str = "InGameOverlayShortcutKey";
const OVERLAY: &str = "EnableGameOverlay";
pub const OFF: &str = "0";

/// The one item of that name. `Err`: more than one, and nobody knows which one Steam means.
fn only<'a, 'b>(list: &'b [Item<'a>], key: &str) -> Result<Option<&'b Item<'a>>, ()> {
    let mut found = list.iter().filter(|i| i.key.eq_ignore_ascii_case(key));
    let first = found.next();
    found.next().map_or(Ok(first), |_| Err(()))
}

fn root(text: &str) -> Option<(usize, usize)> {
    let from = if text.starts_with('\u{feff}') { 3 } else { 0 };
    only(&items(text, from, text.len())?, ROOT).ok()??.inside
}

/// The value, `Some(None)`: Steam has written none. None: not a file this code knows.
pub fn read(text: &str) -> Option<Option<String>> {
    vdf::parse_text(text).ok()?;
    let at = root(text)?;
    let Some(system) = only(&items(text, at.0, at.1)?, SYSTEM).ok()?.map(|i| i.inside) else { return Some(None) };
    let (a, b) = system?;
    match only(&items(text, a, b)?, OVERLAY).ok()? {
        None => Some(None),
        Some(i) => i.value.map(|(a, b)| Some(text[a..b].to_string())),
    }
}

/// Whether the overlay opens with Shift+Tab, as it does until somebody chooses another key.
pub fn opens_with_shift_tab(text: &str) -> bool {
    let Ok(tree) = vdf::parse_text(text) else { return false };
    let key = |v: &Vdf| v.get(ROOT)?.get(SYSTEM)?.get_str(SHORTCUT).map(|k| k.split_whitespace().map(str::to_ascii_uppercase).collect::<Vec<_>>());
    key(&tree).is_none_or(|k| k == ["SHIFT", "KEY_TAB"])
}

/// The text with this value, `None`: without the line. No answer when the file is not what it should be: then it must stay as it is.
pub fn with_overlay(text: &str, to: Option<&str>) -> Option<String> {
    if to.is_some_and(|v| v.is_empty() || v.len() > 8 || !v.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    if read(text)?.as_deref() == to {
        return Some(text.to_string());
    }
    let at = root(text)?;
    let list = items(text, at.0, at.1)?;
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut out = text.to_string();
    // as the line above it is, below the last one
    let below = |last: &Item| (last.end, text[line_start(text, last.start)..last.start].to_string());
    let (inside, system) = match only(&list, SYSTEM).ok()? {
        Some(i) => (items(text, i.inside?.0, i.inside?.1)?, Some(i)),
        None => (Vec::new(), None),
    };
    match (only(&inside, OVERLAY).ok()?, to) {
        (Some(i), Some(v)) => {
            let (a, b) = i.value?;
            out.replace_range(a..b, v);
        }
        (Some(i), None) => {
            let end = i.end + if text[i.end..].starts_with(eol) { eol.len() } else { 0 };
            out.replace_range(line_start(text, i.start)..end, "");
        }
        (None, Some(v)) => match (inside.last(), system) {
            (Some(last), _) => {
                let (end, tabs) = below(last);
                out.insert_str(end, &format!("{eol}{tabs}\"{OVERLAY}\"\t\t\"{v}\""));
            }
            (None, Some(i)) => {
                let tabs = &text[line_start(text, i.start)..i.start];
                out.replace_range(i.inside?.0..i.inside?.1, &format!("{eol}{tabs}\t\"{OVERLAY}\"\t\t\"{v}\"{eol}{tabs}"));
            }
            (None, None) => {
                let (end, tabs) = below(list.last()?);
                out.insert_str(end, &format!("{eol}{tabs}\"{SYSTEM}\"{eol}{tabs}{{{eol}{tabs}\t\"{OVERLAY}\"\t\t\"{v}\"{eol}{tabs}}}"));
            }
        },
        (None, None) => {}
    }
    // read again as Steam would: this is what was asked for, and nothing else is different
    let rest = |t: &str| Some(without(&vdf::parse_text(t).ok()?));
    (read(&out)?.as_deref() == to && rest(&out)? == rest(text)?).then_some(out)
}

/// The tree without the line, and without a block that held nothing else.
fn without(v: &Vdf) -> Vdf {
    let Vdf::Obj(kids) = v else { return v.clone() };
    let is = |k: &str, name: &str| k.eq_ignore_ascii_case(name);
    let system = |v: &Vdf| match v {
        Vdf::Obj(k) => Vdf::Obj(k.iter().filter(|(k, _)| !is(k, OVERLAY)).cloned().collect()),
        v => v.clone(),
    };
    let root = |v: &Vdf| match v {
        Vdf::Obj(k) => Vdf::Obj(
            k.iter()
                .map(|(k, v)| (k.clone(), if is(k, SYSTEM) { system(v) } else { v.clone() }))
                .filter(|(k, v)| !is(k, SYSTEM) || *v != Vdf::Obj(vec![]))
                .collect(),
        ),
        v => v.clone(),
    };
    Vdf::Obj(kids.iter().map(|(k, v)| (k.clone(), if is(k, ROOT) { root(v) } else { v.clone() })).collect())
}

/// Made up; in the form of Steam's files.
#[cfg(test)]
pub(crate) const FILE: &str = "\"UserLocalConfigStore\"\n{\n\t\"friends\"\n\t{\n\t\t\"1\"\n\t\t{\n\t\t\t\"name\"\t\t\"a \\\"b\\\" }\"\n\t\t}\n\t}\n\t\"Software\"\n\t{\n\t\t\"Valve\"\n\t\t{\n\t\t\t\"Steam\"\n\t\t\t{\n\t\t\t\t\"apps\"\n\t\t\t\t{\n\t\t\t\t\t\"7\"\n\t\t\t\t\t{\n\t\t\t\t\t\t\"Playtime\"\t\t\"90\"\n\t\t\t\t\t}\n\t\t\t\t}\n\t\t\t}\n\t\t}\n\t}\n\t\"apps\"\n\t{\n\t\t\"7\"\n\t\t{\n\t\t\t\"UseSteamControllerConfig\"\t\t\"0\"\n\t\t}\n\t\t\"8\"\n\t\t{\n\t\t\t\"OverlayAppEnable\"\t\t\"1\"\n\t\t\t\"UseSteamControllerConfig\"\t\t\"2\"\n\t\t}\n\t}\n\t\"system\"\n\t{\n\t\t\"EnableGameOverlay\"\t\t\"1\"\n\t}\n}\n";

#[cfg(test)]
mod tests {
    use super::*;
    const LINE: &str = "\t\t\"EnableGameOverlay\"\t\t\"1\"\n";

    fn round(text: &str) -> String {
        let off = with_overlay(text, Some(OFF)).unwrap();
        assert_eq!(read(&off), Some(Some(OFF.into())));
        off
    }

    #[test]
    fn there_and_back_byte_for_byte() {
        // as this PC's Steam has it before anybody touched the switch: the block is there with other lines, the key is not
        let other = FILE.replace("\"EnableGameOverlay\"\t\t\"1\"", "\"PushToTalkKey\"\t\t\"0\"");
        for text in [other.clone(), other.replace('\n', "\r\n"), format!("\u{feff}{other}")] {
            assert_eq!(read(&text), Some(None));
            let off = round(&text);
            assert_eq!(off.lines().count(), text.lines().count() + 1);
            assert_eq!(with_overlay(&off, None).unwrap(), text);
        }
        let off = round(FILE);
        assert_eq!((off.len(), with_overlay(&off, Some("1")).unwrap()), (FILE.len(), FILE.to_string()));
    }

    #[test]
    fn a_block_that_is_empty_or_not_there() {
        let empty = FILE.replace(LINE, "");
        assert_eq!(round(&empty), FILE.replace("\"1\"\n\t}\n}", "\"0\"\n\t}\n}"));
        assert_eq!(with_overlay(&round(&empty), None).unwrap(), empty);
        let none = empty.replace("\t\"system\"\n\t{\n\t}\n", "");
        assert_ne!(none, empty);
        assert_eq!(round(&none), round(&empty), "the block as Steam writes it");
        assert_eq!(read(&with_overlay(&round(&none), None).unwrap()), Some(None));
    }

    #[test]
    fn what_is_not_as_expected_is_left_alone() {
        let twice = FILE.replace(LINE, &LINE.repeat(2));
        let two_blocks = FILE.replace("\t\"apps\"\n\t{\n\t\t\"7\"", "\t\"system\"\n\t{\n\t\t\"7\"");
        let a_block = FILE.replace("\"EnableGameOverlay\"\t\t\"1\"", "\"EnableGameOverlay\"\n\t\t{\n\t\t}");
        for t in [&twice, &two_blocks, &a_block] {
            assert_ne!(t, FILE);
            assert_eq!((read(t), with_overlay(t, Some(OFF))), (None, None));
        }
        for cut in (0..FILE.len() - 1).filter(|i| FILE.is_char_boundary(*i)) {
            assert_eq!(with_overlay(&FILE[..cut], Some(OFF)), None, "cut off at {cut}");
        }
        for junk in ["", "junk", "{}", "\"UserLocalConfigStore\"", "\0\0\0\0", "\"a\" \"b"] {
            assert_eq!((read(junk), with_overlay(junk, Some(OFF))), (None, None), "{junk:?}");
        }
        for v in ["", "0\" \"x", "yes", "123456789"] {
            assert_eq!(with_overlay(FILE, Some(v)), None);
        }
    }
}
