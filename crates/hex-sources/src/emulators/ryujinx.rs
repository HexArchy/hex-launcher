//! Ryujinx and its successors: `game_dirs` of `Config.json`.

use super::env::{text, walk};
use super::find::Emu;
use super::{roots, stem, systems, Ctx, Found};
use std::collections::HashMap;
use std::path::Path;

/// `0100F2C0115B6000` in a file name.
fn title_id(name: &str) -> Option<String> {
    name.split(['[', ']', '(', ')', ' ', '_']).find(|w| w.len() == 16 && w.starts_with("01") && w.bytes().all(|b| b.is_ascii_hexdigit())).map(str::to_lowercase)
}

/// Updates and add-ons lie next to the games: their id does not end in 000, or the name says it.
fn extra(name: &str) -> bool {
    let n = name.to_lowercase();
    title_id(name).is_some_and(|id| !id.ends_with("000")) || ["[upd", "[dlc", "(update", "(dlc", "[update"].iter().any(|t| n.contains(t))
}

pub fn read(c: &mut Ctx<'_>) {
    let e = c.env;
    let Some(s) = systems::by_id("switch") else { return };
    let portable = |dir: &Path| Some(dir.join("portable")).filter(|d| d.is_dir());
    for (i, root) in roots(&c.of(Emu::Ryujinx), e, portable, &[e.config("Ryujinx")], &["config/Ryujinx"]) {
        let Some(t) = text(&root.join("Config.json"), "Config.json", 4 << 20) else { continue };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&t) else {
            crate::report::problem("Config.json", "not JSON");
            continue;
        };
        // name, play time and last start, kept per game under its id
        let mut played: HashMap<String, (Option<String>, u64, Option<i64>)> = HashMap::new();
        for d in std::fs::read_dir(root.join("games")).into_iter().flatten().flatten().take(5000) {
            let Some(m) = text(&d.path().join("gui/metadata.json"), "metadata.json", 1 << 20).and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            else {
                continue;
            };
            let get = |k: &str| m.get(k).and_then(|v| v.as_str()).map(String::from);
            played.insert(
                d.file_name().to_string_lossy().to_lowercase(),
                (
                    get("title").filter(|t| !t.is_empty()),
                    get("timespan_played").map_or(0, |t| span(&t)),
                    get("last_played_utc").and_then(|t| crate::util::unix_seconds(&t)),
                ),
            );
        }
        let dirs: Vec<_> = v.get("game_dirs").and_then(|d| d.as_array()).into_iter().flatten().filter_map(|d| e.path(d.as_str()?, i.dir())).collect();
        for p in dirs.iter().flat_map(|d| walk(d, true, s.files)) {
            let name = stem(&p);
            if extra(&name) {
                continue;
            }
            let m = title_id(&name).and_then(|id| played.get(&id));
            let cmd = i.play(&p);
            if let Some(mut f) = Found::new(s, p, m.and_then(|m| Some((m.0.as_deref()?, true))), (i, cmd)) {
                if let Some(m) = m {
                    (f.secs, f.last) = (m.1, m.2.filter(|t| *t > 0));
                }
                c.push(Some(f));
            }
        }
    }
}

/// `1.02:03:04.5` (days, hours, minutes, seconds) -> seconds.
fn span(s: &str) -> u64 {
    let mut p = s.rsplit(':');
    let n = |x: Option<&str>| x.and_then(|x| x.parse::<u64>().ok()).unwrap_or(0);
    let sec = n(p.next().map(|x| x.split('.').next().unwrap_or(x)));
    let min = n(p.next());
    let (day, hour) = p.next().map_or((0, 0), |h| h.split_once('.').map_or((0, n(Some(h))), |(d, h)| (n(Some(d)), n(Some(h)))));
    day.saturating_mul(86_400).saturating_add(hour * 3600 + min * 60 + sec)
}

#[cfg(test)]
mod tests {
    #[test]
    fn spans_and_updates() {
        assert_eq!((super::span("1.02:03:04.5"), super::span("00:01:00"), super::span("x")), (93_784, 60, 0));
        assert!(super::extra("Game [0100000000010800][v65536]") && super::extra("Game [UPD]") && !super::extra("Game [0100000000010000][v0]"));
    }
}
