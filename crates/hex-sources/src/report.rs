//! Detection report: what every adapter looked at during its last probe and scan (paths and registry keys checked, whether they
//! exist, how many entries were read, which ones were dropped and why). Made for diagnosing a friend's PC remotely: the app writes
//! it to its startup log after every library scan and the user can copy it from Settings.
//!
//! Adapters record into the report of the scan running on their thread ([`crate::scan_one`] opens and closes it); outside a scan
//! every call is a no-op. The text holds paths and game titles only: no account names, ids, tokens or e-mail addresses, and the
//! user's profile folder is written as `%USERPROFILE%`.

use hex_core::{LauncherInfo, ScannedGame, Source, SourceError};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;

/// Most lines kept per source (a huge library or a folder full of junk cannot blow the log up).
const MAX_LINES: usize = 120;

#[derive(Debug, Default)]
struct Current {
    lines: Vec<String>,
    read: usize,
    dropped: usize,
    cut: usize,
}

thread_local! {
    static CUR: RefCell<Option<Current>> = const { RefCell::new(None) };
}

static LAST: Mutex<BTreeMap<usize, String>> = Mutex::new(BTreeMap::new());

fn push(line: String) {
    CUR.with(|c| {
        if let Some(c) = c.borrow_mut().as_mut() {
            if c.lines.len() < MAX_LINES {
                if !c.lines.contains(&line) {
                    c.lines.push(line);
                }
            } else {
                c.cut += 1;
            }
        }
    });
}

/// Start recording for one source on this thread.
pub fn begin() {
    CUR.with(|c| *c.borrow_mut() = Some(Current::default()));
}

/// Is a report being recorded on this thread?
pub fn active() -> bool {
    CUR.with(|c| c.borrow().is_some())
}

/// A file or folder that was looked at; returns whether it exists.
pub fn path(what: &str, p: &Path) -> bool {
    let exists = p.exists();
    if active() {
        push(format!("  {what}: {} [{}]", p.display(), if exists { "exists" } else { "missing" }));
    }
    exists
}

/// A registry key or value that was looked at (`found` = it exists / has a value).
pub fn key(what: &str, key: &str, found: bool) {
    if active() {
        push(format!("  {what}: {key} [{}]", if found { "found" } else { "not found" }));
    }
}

/// Free text (counts, which file won, ...).
pub fn note(s: impl AsRef<str>) {
    if active() {
        push(format!("  {}", s.as_ref()));
    }
}

/// `n` entries were read from a list (manifests, registry keys, database rows...).
pub fn read(n: usize) {
    CUR.with(|c| {
        if let Some(c) = c.borrow_mut().as_mut() {
            c.read += n;
        }
    });
}

/// An entry that was read but not taken, and why (`no exe`, `incomplete install`, `DLC`, ...).
pub fn dropped(name: &str, why: &str) {
    CUR.with(|c| {
        if let Some(c) = c.borrow_mut().as_mut() {
            c.dropped += 1;
        }
    });
    push(format!("  dropped: {name} ({why})"));
}

/// Close the report of this thread's scan and keep it as the source's latest.
pub fn finish(source: Source, info: &LauncherInfo, result: &Result<Vec<ScannedGame>, SourceError>) {
    let Some(cur) = CUR.with(|c| c.borrow_mut().take()) else { return };
    let mut out = String::new();
    let exe = info.exe.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "-".into());
    let res = match result {
        Ok(g) => format!("{} games, {} installed", g.len(), g.iter().filter(|g| g.installed).count()),
        Err(SourceError::NotInstalled) => "not installed".into(),
        Err(e) => format!("ERROR {e}"),
    };
    out.push_str(&format!("== {}: launcher {} (exe {exe}); result: {res}", source.display_name(), if info.installed { "found" } else { "not found" }));
    if cur.read > 0 || cur.dropped > 0 {
        out.push_str(&format!("; entries read {}, dropped {}", cur.read, cur.dropped));
    }
    out.push('\n');
    for l in &cur.lines {
        out.push_str(l);
        out.push('\n');
    }
    if cur.cut > 0 {
        out.push_str(&format!("  ... {} more lines\n", cur.cut));
    }
    if let Ok(g) = result {
        for x in g.iter().filter(|g| g.installed).take(60) {
            let dir = x.install_dir.as_ref().map(|d| d.display().to_string()).unwrap_or_default();
            out.push_str(&format!("  game: {} [{}] {dir}\n", x.title, x.native_id));
        }
    }
    let idx = Source::ALL.iter().position(|s| *s == source).unwrap_or(usize::MAX);
    if let Ok(mut m) = LAST.lock() {
        m.insert(idx, out);
    }
}

/// Has any source been reported yet (since the start of the program)?
pub fn is_empty() -> bool {
    LAST.lock().map(|m| m.is_empty()).unwrap_or(true)
}

/// The latest report of every source, in launcher order, with the profile folder hidden.
pub fn render() -> String {
    let body: String = LAST.lock().map(|m| m.values().cloned().collect()).unwrap_or_default();
    anonymize(&body, std::env::var("USERPROFILE").ok().or_else(|| std::env::var("HOME").ok()).as_deref())
}

/// Replace the profile folder (any case, `\` or `/`) with `%USERPROFILE%`, and the bare user name in `\Users\<name>` paths.
pub fn anonymize(text: &str, profile: Option<&str>) -> String {
    let Some(p) = profile.map(|p| p.trim_end_matches(['\\', '/'])).filter(|p| p.len() > 3) else { return text.to_string() };
    let mut out = text.to_string();
    for needle in [p.to_string(), p.replace('\\', "/"), p.replace('\\', "\\\\")] {
        out = replace_ci(&out, &needle, "%USERPROFILE%");
    }
    // the same profile seen from another drive letter or spelled with forward slashes inside a JSON string
    if let Some(name) = p.rsplit(['\\', '/']).next().filter(|n| n.len() > 1) {
        for sep in ["\\", "/"] {
            out = replace_ci(&out, &format!("{sep}Users{sep}{name}"), &format!("{sep}Users{sep}%USERNAME%"));
        }
    }
    out
}

fn replace_ci(hay: &str, needle: &str, with: &str) -> String {
    if needle.is_empty() {
        return hay.to_string();
    }
    let lower_hay = hay.to_lowercase();
    let lower_needle = needle.to_lowercase();
    // lowercasing may change byte lengths for some scripts: fall back to an exact replace then
    if lower_hay.len() != hay.len() || lower_needle.len() != needle.len() {
        return hay.replace(needle, with);
    }
    let mut out = String::with_capacity(hay.len());
    let mut pos = 0;
    while let Some(i) = lower_hay[pos..].find(&lower_needle) {
        out.push_str(&hay[pos..pos + i]);
        out.push_str(with);
        pos += i + needle.len();
    }
    out.push_str(&hay[pos..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_only_inside_a_scan_and_hides_the_profile() {
        note("outside");
        assert!(!active());
        begin();
        let dir = std::env::temp_dir();
        assert!(path("probe", &dir));
        key("reg", r"HKLM\SOFTWARE\X", false);
        read(3);
        dropped("Some DLC", "DLC");
        let mut g = ScannedGame::new(Source::Ubisoft, "5059", "Assassin's Creed", true);
        g.install_dir = Some(r"C:\Users\Bob\Games\AC".into());
        finish(Source::Ubisoft, &LauncherInfo { installed: true, exe: None }, &Ok(vec![g]));
        assert!(!active());
        let all = LAST.lock().unwrap().values().cloned().collect::<String>();
        assert!(all.contains("== Ubisoft: launcher found") && all.contains("entries read 3, dropped 1"), "{all}");
        assert!(all.contains("dropped: Some DLC (DLC)") && all.contains("[not found]") && all.contains("game: Assassin's Creed [5059]"), "{all}");
        let a = anonymize(&all, Some(r"C:\Users\Bob"));
        assert!(a.contains(r"%USERPROFILE%\Games\AC") && !a.contains("Bob"), "{a}");
        assert_eq!(anonymize(r"d:/users/BOB/x c:\USERS\bob\y", Some(r"C:\Users\Bob")), r"d:/Users/%USERNAME%/x %USERPROFILE%\y");
    }
}
