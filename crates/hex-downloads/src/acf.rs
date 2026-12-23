//! Steam's `appmanifest_<id>.acf`: change single values, everything else stays byte for byte. A file whose shape is not exactly
//! what Hex knows is refused (`None`).

use hex_sources::vdf;
use std::ops::Range;

/// Byte range of the text between the quotes for `key` directly inside `AppState` (first match, ignoring case).
fn value_range(text: &str, key: &str) -> Option<Range<usize>> {
    let b = text.as_bytes();
    let (mut i, mut depth) = (0usize, 0usize);
    let mut pending: Option<Range<usize>> = None;
    while i < b.len() {
        match b[i] {
            b'"' => {
                let start = i + 1;
                i = start;
                while *b.get(i)? != b'"' {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
                let tok = start..i;
                match pending.take() {
                    Some(k) => {
                        if depth == 1 && text.get(k)?.eq_ignore_ascii_case(key) {
                            return Some(tok);
                        }
                    }
                    None => pending = Some(tok),
                }
                i += 1;
            }
            b'{' => {
                pending.take()?;
                depth += 1;
                i += 1;
            }
            b'}' => {
                if pending.is_some() {
                    return None;
                }
                depth = depth.checked_sub(1)?;
                i += 1;
            }
            c if c.is_ascii_whitespace() => i += 1,
            // comments and bare words never appear in a manifest
            _ => return None,
        }
    }
    None
}

/// The manifest with `StateFlags` (and other numbers) set. Keys that are missing are an unknown format, except those marked optional.
pub fn set_numbers(text: &str, appid: u32, changes: &[(&str, u64, bool)]) -> Option<String> {
    let before = vdf::parse_text(text).ok()?;
    if before.children().len() != 1 || before.get("AppState")?.get_u64("appid")? != u64::from(appid) {
        return None;
    }
    let mut out = text.to_string();
    for &(key, value, optional) in changes {
        let Some(r) = value_range(&out, key) else {
            if optional {
                continue;
            }
            return None;
        };
        // only a number is ever replaced by a number
        if r.is_empty() || !out[r.clone()].bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        out.replace_range(r, &value.to_string());
    }
    // read back: only the asked keys differ
    let after = vdf::parse_text(&out).ok()?;
    let (a, b) = (before.get("AppState")?.children(), after.get("AppState")?.children());
    let same = a.len() == b.len()
        && a.iter().zip(b).all(|((ka, va), (kb, vb))| {
            ka == kb && (va == vb || changes.iter().any(|(k, v, _)| ka.eq_ignore_ascii_case(k) && vb.as_str() == Some(&v.to_string())))
        });
    same.then_some(out)
}

/// The smallest manifest Steam accepts as "install this into this library": it fills in the rest itself.
pub fn new_manifest(appid: u32, name: &str, install_dir: &str, flags: u32) -> Option<String> {
    // the folder name comes from Steam's own app info; it becomes a path, so it is checked like any outside text
    let safe = !install_dir.is_empty()
        && install_dir.trim() == install_dir
        && !install_dir.ends_with('.')
        && !install_dir.chars().any(|c| c.is_control() || matches!(c, '"' | '\\' | '/' | ':' | '*' | '?' | '<' | '>' | '|'));
    if !safe {
        return None;
    }
    let name: String = name.chars().filter(|c| !c.is_control() && !matches!(c, '"' | '\\')).collect();
    let text = format!(
        "\"AppState\"\n{{\n\t\"appid\"\t\t\"{appid}\"\n\t\"Universe\"\t\t\"1\"\n\t\"name\"\t\t\"{name}\"\n\t\"StateFlags\"\t\t\"{flags}\"\n\t\"installdir\"\t\t\"{install_dir}\"\n}}\n"
    );
    vdf::parse_text(&text).ok()?;
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const M: &str = "\"AppState\"\r\n{\r\n\t\"appid\"\t\t\"570\"\r\n\t\"name\"\t\t\"A \\\"B\\\" {x}\"\r\n\t\"StateFlags\"\t\t\"518\"\r\n\t\"InstalledDepots\"\r\n\t{\r\n\t\t\"571\"\r\n\t\t{\r\n\t\t\t\"StateFlags\"\t\t\"9\"\r\n\t\t}\r\n\t}\r\n\t\"ScheduledAutoUpdate\"\t\t\"17\"\r\n}\r\n";

    #[test]
    fn only_the_asked_values_change() {
        let out = set_numbers(M, 570, &[("StateFlags", 1030, false), ("ScheduledAutoUpdate", 0, true), ("NotThere", 1, true)]).unwrap();
        assert_eq!(out, M.replace("\"518\"", "\"1030\"").replace("\"17\"", "\"0\""));
    }

    #[test]
    fn unfamiliar_files_are_refused() {
        assert!(set_numbers(M, 571, &[("StateFlags", 4, false)]).is_none(), "another app");
        assert!(set_numbers(M, 570, &[("NotThere", 4, false)]).is_none());
        assert!(set_numbers(M, 570, &[("name", 4, false)]).is_none(), "not a number");
        assert!(set_numbers(&M[..M.len() - 5], 570, &[("StateFlags", 4, false)]).is_none(), "cut off");
        assert!(set_numbers("", 570, &[("StateFlags", 4, false)]).is_none());
        assert!(set_numbers(&format!("{M}\"More\" {{ }}"), 570, &[("StateFlags", 4, false)]).is_none());
        assert!(set_numbers(&M.replace("\t\"appid\"", "// note\n\t\"appid\""), 570, &[("StateFlags", 4, false)]).is_none());
    }

    #[test]
    fn a_new_manifest_reads_back_and_never_leaves_its_folder() {
        let t = new_manifest(570, "Dota \"2\"", "dota 2 beta", 1026).unwrap();
        let m = hex_sources::steam::parse_manifest(&t).unwrap();
        assert_eq!((m.appid, m.state_flags, m.install_dir.as_str(), m.name.as_str()), (570, 1026, "dota 2 beta", "Dota 2"));
        for bad in ["", "..", "a/b", "a\\b", "C:", "x.", " x", "a\"b"] {
            assert!(new_manifest(1, "n", bad, 1026).is_none(), "{bad}");
        }
    }
}
