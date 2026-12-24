//! Careful reading: limits for files and folders, links, and the one walk through a game's folder.

use hex_platform::drives::path_key;
use hex_platform::Os;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, UNIX_EPOCH};

pub const SMALL: u64 = 1 << 20;
/// A folder is read this far.
pub const ENTRIES: usize = 5000;

/// A name out of a foreign file, for the screen: no control characters or marks that turn the text round, not endless.
pub fn clean(s: &str) -> String {
    let odd = |c: char| c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}');
    s.chars().filter(|c| !odd(*c)).take(120).collect::<String>().trim().to_string()
}

fn share(p: &Path) -> bool {
    let s = p.to_string_lossy().replace('/', "\\");
    crate::is_unc(Path::new(&s)) || crate::is_unc(p) || s.to_ascii_uppercase().starts_with(r"\??\UNC\")
}

/// A folder that may be read. A link counts when it leads to a folder of this computer: a share would get the user's sign-in.
pub fn dir_ok(p: &Path) -> bool {
    if share(p) {
        return false;
    }
    match std::fs::symlink_metadata(p) {
        Ok(m) if m.is_dir() => true,
        Ok(m) if m.file_type().is_symlink() => std::fs::read_link(p).is_ok_and(|t| !share(&t)) && p.is_dir(),
        _ => false,
    }
}

/// `tail` (with `/`) below `root`, when every folder on the way may be read.
pub fn sub(root: &Path, tail: &str) -> Option<PathBuf> {
    let mut p = root.to_path_buf();
    for part in tail.split('/') {
        p.push(part);
        if !dir_ok(&p) {
            return None;
        }
    }
    Some(p)
}

/// The text of a plain file of at most `max` bytes.
pub fn read(p: &Path, max: u64) -> Option<String> {
    std::fs::symlink_metadata(p).ok().filter(|m| m.is_file() && m.len() <= max)?;
    let s = String::from_utf8_lossy(&std::fs::read(p).ok()?).into_owned();
    Some(s.strip_prefix('\u{feff}').map(str::to_string).unwrap_or(s))
}

/// The beginning of a plain file of any size (a log).
pub fn read_start(p: &Path) -> Option<String> {
    use std::io::Read;
    std::fs::symlink_metadata(p).ok().filter(|m| m.is_file())?;
    let mut buf = Vec::new();
    std::fs::File::open(p).ok()?.take(4096).read_to_end(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

/// When a file came here: the later one of its two times, because an archive keeps the date of the maker.
pub fn stamp(p: &Path) -> Option<i64> {
    let m = std::fs::symlink_metadata(p).ok()?;
    let secs = |t: std::io::Result<std::time::SystemTime>| t.ok()?.duration_since(UNIX_EPOCH).ok().and_then(|d| i64::try_from(d.as_secs()).ok());
    secs(m.modified()).max(secs(m.created()))
}

pub struct Item {
    pub name: String,
    pub path: PathBuf,
    pub dir: bool,
}

/// Files and folders of `d`; links are left out.
pub fn list(d: &Path) -> Vec<Item> {
    let Ok(rd) = std::fs::read_dir(d) else { return Vec::new() };
    rd.take(ENTRIES)
        .flatten()
        .filter_map(|e| {
            let t = e.file_type().ok()?;
            let name = e.file_name().into_string().ok()?;
            (t.is_dir() || t.is_file()).then(|| Item { name, path: e.path(), dir: t.is_dir() })
        })
        .collect()
}

pub fn dirs(d: &Path) -> Vec<Item> {
    let mut v: Vec<Item> = list(d).into_iter().filter(|e| e.dir).collect();
    v.sort_by_cached_key(|e| e.name.to_lowercase());
    v
}

pub fn same(os: Os, a: &Path, b: &Path) -> bool {
    path_key(os, a) == path_key(os, b)
}

/// What the walk through the game's folder met.
#[derive(Debug, Default)]
pub struct Survey {
    pub anticheat: Option<&'static str>,
    /// A limit was met: what is not here may still be there.
    pub cut: bool,
    /// Folders that hold these files.
    pub smapi: Option<PathBuf>,
    pub ue4ss: Option<PathBuf>,
    /// `vortex.deployment*.json`.
    pub vortex: Vec<PathBuf>,
    /// `~mods` and `LogicMods` of the Unreal Engine.
    pub paks: Vec<PathBuf>,
}

fn anticheat(name: &str, dir: bool) -> Option<&'static str> {
    let n = name.to_ascii_lowercase();
    let is = |starts: &[&str]| starts.iter().any(|s| n.starts_with(s));
    if is(&["easyanticheat"]) || n == "start_protected_game.exe" {
        Some("Easy Anti-Cheat")
    } else if n == "battleye" && dir || !dir && (n == "beservice.exe" || n == "beservice_x64.exe" || n.ends_with("_be.exe")) {
        Some("BattlEye")
    } else if is(&["eaanticheat"]) {
        Some("EA AntiCheat")
    } else {
        None
    }
}

/// Breadth first, so what matters is met before a limit is. Follows no link.
pub fn survey(root: &Path, stop: &dyn Fn() -> bool) -> Survey {
    const DEPTH: u8 = 5;
    const DIRS: usize = 1500;
    const FILES: usize = 60_000;
    const TIME: Duration = Duration::from_secs(4);
    let mut out = Survey::default();
    let mut queue = VecDeque::from([(root.to_path_buf(), 0u8)]);
    let (mut seen, mut read, end) = (0, 0, Instant::now() + TIME);
    while let Some((dir, depth)) = queue.pop_front() {
        read += 1;
        if read > DIRS || seen > FILES || Instant::now() > end || stop() {
            out.cut = true;
            break;
        }
        for e in list(&dir) {
            seen += 1;
            if out.anticheat.is_none() {
                out.anticheat = anticheat(&e.name, e.dir);
            }
            let n = e.name.to_ascii_lowercase();
            if e.dir {
                if (n == "~mods" || n == "logicmods") && dir.file_name().is_some_and(|p| p.eq_ignore_ascii_case("paks")) && out.paks.len() < 8 {
                    out.paks.push(e.path.clone());
                }
                if depth < DEPTH {
                    queue.push_back((e.path, depth + 1));
                }
            } else if n == "stardewmoddingapi.dll" {
                out.smapi.get_or_insert_with(|| dir.clone());
            } else if n == "ue4ss.dll" {
                out.ue4ss.get_or_insert_with(|| dir.clone());
            } else if n.starts_with("vortex.deployment.") && n.ends_with(".json") && out.vortex.len() < 20 {
                out.vortex.push(e.path);
            }
        }
    }
    out
}

/// JSON as people write it for mods: with comments and a comma too many. Strings are left alone.
pub fn plain_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' => {
                out.push(c);
                while let Some(c) = it.next() {
                    out.push(c);
                    match c {
                        '\\' => out.extend(it.next()),
                        '"' => break,
                        _ => {}
                    }
                }
            }
            '/' if it.peek() == Some(&'/') => {
                while it.peek().is_some_and(|c| *c != '\n') {
                    it.next();
                }
            }
            '/' if it.peek() == Some(&'*') => {
                it.next();
                let mut last = ' ';
                for c in it.by_ref() {
                    if last == '*' && c == '/' {
                        break;
                    }
                    last = c;
                }
            }
            '}' | ']' => {
                let end = out.trim_end().len();
                if out[..end].ends_with(',') {
                    out.truncate(end - 1);
                }
                out.push(c);
            }
            c => out.push(c),
        }
    }
    out
}

pub fn json(p: &Path, max: u64) -> Option<serde_json::Value> {
    let t = read(p, max)?;
    serde_json::from_str(&t).or_else(|_| serde_json::from_str(&plain_json(&t))).ok()
}

/// A field by its name in any case.
pub fn field<'a>(v: &'a serde_json::Value, key: &str) -> Option<&'a str> {
    let o = v.as_object()?;
    o.iter().find(|(k, _)| k.eq_ignore_ascii_case(key))?.1.as_str().map(str::trim).filter(|s| !s.is_empty())
}
