//! Detection report: what every adapter looked at during its last probe and scan (paths and registry keys checked, whether they
//! exist, how many entries were read, which ones were dropped and why). Made for diagnosing a friend's PC remotely: the app writes
//! it to its startup log after every library scan and the user can copy it from Settings.
//!
//! Adapters record into the report of the scan running on their thread ([`crate::scan_one`] opens and closes it); outside a scan
//! every call is a no-op. There are two texts. [`render`] is for the user to copy by hand: it holds game titles, their store ids and
//! folders (a fault is mostly about one game in one folder), but no account names, tokens or e-mail addresses, and the user's
//! profile folder is written as `%USERPROFILE%`. [`render_log`] goes to the log: the same without games.
//!
//! A store file Hex depends on that is missing, unreadable or in an unknown format is a [`problem`]: those stand at the top of the
//! text, so that "Hex lost my games" is answered by its first lines. They name a kind of file, never a game or an account.

use hex_core::{LauncherInfo, ScannedGame, Source, SourceError};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;

/// Most lines kept per source (a huge library or a folder full of junk cannot blow the log up).
const MAX_LINES: usize = 120;
const MAX_PROBLEMS: usize = 20;

#[derive(Debug, Default)]
struct Current {
    /// `(line, the same for the log; None = only about one game)`
    lines: Vec<(String, Option<String>)>,
    problems: Vec<String>,
    read: usize,
    dropped: usize,
    cut: usize,
}

thread_local! {
    static CUR: RefCell<Option<Current>> = const { RefCell::new(None) };
}

struct Report {
    full: String,
    log: String,
    problems: Vec<String>,
}

static LAST: Mutex<BTreeMap<usize, Report>> = Mutex::new(BTreeMap::new());

fn push(line: String) {
    let log = Some(line.clone());
    push_as(line, log);
}

fn push_as(line: String, log: Option<String>) {
    CUR.with(|c| {
        if let Some(c) = c.borrow_mut().as_mut() {
            if c.lines.len() < MAX_LINES {
                if !c.lines.iter().any(|(l, _)| *l == line) {
                    c.lines.push((line, log));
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
    let exists = crate::util::there(p);
    if active() {
        push(format!("  {what}: {} [{}]", p.display(), if exists { "exists" } else { "missing" }));
    }
    exists
}

/// A file of the store that Hex needs and cannot use: which one (its name or pattern, without a game or an account in it) and why.
pub fn problem(file: &str, why: impl AsRef<str>) {
    CUR.with(|c| {
        if let Some(c) = c.borrow_mut().as_mut() {
            let line = format!("{file}: {}", why.as_ref());
            if c.problems.len() < MAX_PROBLEMS && !c.problems.contains(&line) {
                c.problems.push(line);
            }
        }
    });
}

/// [`problem`] for a file that could not be read.
pub fn unreadable(file: &str, e: &std::io::Error) {
    problem(file, if e.kind() == std::io::ErrorKind::NotFound { "missing".into() } else { format!("cannot be read ({:?})", e.kind()) });
}

#[cfg(test)]
pub fn problems_of(f: impl FnOnce()) -> Vec<String> {
    begin();
    f();
    CUR.with(|c| c.borrow_mut().take()).unwrap_or_default().problems
}

#[cfg(test)]
pub fn lines_of(f: impl FnOnce()) -> Vec<String> {
    begin();
    f();
    CUR.with(|c| c.borrow_mut().take()).unwrap_or_default().lines.into_iter().map(|l| l.0).collect()
}

/// Of `all` files of one kind `bad` could not be used.
pub fn not_understood(file: &str, bad: usize, all: usize) {
    if bad > 0 {
        problem(file, format!("{bad} of {all} unreadable or in an unknown format"));
    }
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

/// Free text that names a game: not for the log.
pub fn game_note(s: impl AsRef<str>) {
    if active() {
        push_as(format!("  {}", s.as_ref()), None);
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
    push_as(format!("  dropped: {name} ({why})"), Some(format!("  dropped: ({why})")));
}

/// Close the report of this thread's scan and keep it as the source's latest.
pub fn finish(source: Source, info: &LauncherInfo, result: &Result<Vec<ScannedGame>, SourceError>) {
    if let Err(e @ (SourceError::Io(_) | SourceError::Parse(_) | SourceError::Other(_))) = result {
        problem("library", e.to_string());
    }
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
    for p in &cur.problems {
        out.push_str(&format!("  PROBLEM {p}\n"));
    }
    let mut log = out.clone();
    let mut logged = "";
    for (l, for_log) in &cur.lines {
        out.push_str(&format!("{l}\n"));
        // many dropped entries with one reason are one line there
        if let Some(l) = for_log.as_deref().filter(|l| *l != logged) {
            log.push_str(&format!("{l}\n"));
            logged = l;
        }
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
        m.insert(idx, Report { full: out, log, problems: cur.problems.iter().map(|p| format!("{}: {p}", source.display_name())).collect() });
    }
}

/// Has any source been reported yet (since the start of the program)?
pub fn is_empty() -> bool {
    LAST.lock().map(|m| m.is_empty()).unwrap_or(true)
}

/// The latest report of every source, in launcher order, with the profile folder hidden.
pub fn render() -> String {
    render_as(|r| &r.full)
}

/// [`render`] for the log: no titles, ids or folders of games.
pub fn render_log() -> String {
    render_as(|r| &r.log)
}

fn render_as(text: impl Fn(&Report) -> &str) -> String {
    let mut body = String::new();
    if let Ok(m) = LAST.lock() {
        let problems: Vec<&String> = m.values().flat_map(|r| &r.problems).collect();
        if !problems.is_empty() {
            body.push_str("store files Hex could not use:\n");
            problems.iter().for_each(|p| body.push_str(&format!("  {p}\n")));
        }
        m.values().for_each(|r| body.push_str(text(r)));
    }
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
        game_note("from the uninstall list only: Watch Dogs");
        problem("list.vdf", "unknown format");
        not_understood("*.item", 0, 5);
        unreadable("other.db", &std::io::Error::from(std::io::ErrorKind::NotFound));
        let mut g = ScannedGame::new(Source::Ubisoft, "5059", "Assassin's Creed", true);
        g.install_dir = Some(r"C:\Users\Bob\Games\AC".into());
        finish(Source::Ubisoft, &LauncherInfo { installed: true, exe: None }, &Ok(vec![g]));
        assert!(!active());
        let all = LAST.lock().unwrap().values().map(|r| r.full.clone()).collect::<String>();
        assert!(all.contains("== Ubisoft: launcher found") && all.contains("entries read 3, dropped 1"), "{all}");
        assert!(all.contains("dropped: Some DLC (DLC)") && all.contains("[not found]") && all.contains("game: Assassin's Creed [5059]"), "{all}");
        let log = LAST.lock().unwrap().values().find(|r| r.full.contains("5059")).unwrap().log.clone();
        assert!(log.contains("dropped: (DLC)") && log.contains("probe:") && log.contains("list.vdf"), "{log}");
        for gone in ["Assassin", "5059", "Some DLC", "Watch Dogs"] {
            assert!(!log.contains(gone), "{gone}: {log}");
        }
        assert!(all.contains("Watch Dogs"));
        let top = render();
        // other tests of this crate scan at the same time and may have lines of their own here
        let (head, _) = top.split_once("\n==").expect("the problems come before the launchers");
        assert!(head.starts_with("store files Hex could not use:\n"), "{top}");
        assert!(head.contains("\n  Ubisoft: list.vdf: unknown format\n  Ubisoft: other.db: missing"), "{top}");
        let a = anonymize(&all, Some(r"C:\Users\Bob"));
        assert!(a.contains(r"%USERPROFILE%\Games\AC") && !a.contains("Bob"), "{a}");
        assert_eq!(anonymize(r"d:/users/BOB/x c:\USERS\bob\y", Some(r"C:\Users\Bob")), r"d:/Users/%USERNAME%/x %USERPROFILE%\y");
    }
}
