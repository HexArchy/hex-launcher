//! Finding the user's screenshots and clips: where capture programs put them, what a file name says about its game.
//! Only names, sizes and dates are read here, never the pictures themselves. Links are never followed.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Upper bounds of one scan, so an odd folder cannot eat the machine.
const MAX_FILES: usize = 50_000;
const MAX_DIRS: usize = 20_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Steam,
    Gamebar,
    Nvidia,
    Amd,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Root {
    pub kind: Kind,
    pub path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dir {
    pub path: PathBuf,
    /// Index into `Index::roots`.
    pub root: usize,
    /// Steam's folder names carry the app id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appid: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub dir: usize,
    pub name: String,
    pub at: i64,
    pub size: u64,
}

/// Everything found, newest first. This is also the allow-list: a file outside it is never served or touched.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Index {
    pub roots: Vec<Root>,
    pub dirs: Vec<Dir>,
    pub entries: Vec<Entry>,
    #[serde(default)]
    pub truncated: bool,
}

impl Index {
    pub fn path_of(&self, e: &Entry) -> PathBuf {
        self.dirs[e.dir].path.join(&e.name)
    }
    /// Every reference inside a cache file read from disk points at something.
    pub fn is_sound(&self) -> bool {
        self.dirs.iter().all(|d| d.root < self.roots.len())
            && self.entries.iter().all(|e| e.dir < self.dirs.len() && Path::new(&e.name).file_name().is_some_and(|n| n == e.name.as_str()))
    }
}

fn ext(name: &str) -> String {
    Path::new(name).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase()
}
pub fn is_image(name: &str) -> bool {
    matches!(ext(name).as_str(), "jpg" | "jpeg" | "png" | "webp" | "bmp")
}
/// Containers the web view can play.
pub fn is_video(name: &str) -> bool {
    matches!(ext(name).as_str(), "mp4" | "m4v" | "webm" | "mov")
}

// ---- file names

/// `(title, rest)` around the capture time in a file name: "Hades Screenshot 2024.05.01 - 21.04.11.02" gives ("Hades", " - 21.04.11.02").
/// None when the name holds no date, so an ordinary file name is never taken for a game.
pub fn split_stamp(stem: &str) -> Option<(&str, &str)> {
    let b = stem.as_bytes();
    let run = |mut i: usize| {
        let s = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        i - s
    };
    let num = |i: usize, n: usize| stem[i..i + n].parse::<u32>().unwrap_or(0);
    let year = |v: u32| (2000..2100).contains(&v);
    let mut i = 0;
    while i < b.len() {
        let n = run(i);
        if n == 0 {
            i += 1;
            continue;
        }
        let end = (|| {
            // 20240501 or 20240501210411
            if (n == 8 || n == 14) && year(num(i, 4)) && (1..=12).contains(&num(i + 4, 2)) && (1..=31).contains(&num(i + 6, 2)) {
                return Some(i + n);
            }
            let p2 = i + n + 1;
            let sep = *b.get(i + n)?;
            if !matches!(sep, b'.' | b'-' | b'_') {
                return None;
            }
            let n2 = run(p2);
            if !(1..=2).contains(&n2) || b.get(p2 + n2) != Some(&sep) {
                return None;
            }
            let p3 = p2 + n2 + 1;
            let n3 = run(p3);
            let ymd = n == 4 && (1..=2).contains(&n3) && year(num(i, 4));
            let dmy = (1..=2).contains(&n) && n3 == 4 && year(num(p3, 4));
            (ymd || dmy).then_some(p3 + n3)
        })();
        if let Some(e) = end {
            let trim = |s: &str| s.trim_end_matches([' ', '-', '_', '.']).len();
            let mut title = &stem[..trim(&stem[..i])];
            for word in ["screenshot", "replay"] {
                if let Some(cut) = title.len().checked_sub(word.len()).filter(|c| title.is_char_boundary(*c)) {
                    if title[cut..].eq_ignore_ascii_case(word) && cut > 0 {
                        title = &title[..trim(&title[..cut])];
                    }
                }
            }
            return Some((title, &stem[e..]));
        }
        i += n;
    }
    None
}

fn stem(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(s, _)| s)
}

/// NVIDIA's own pattern, `<Game>\<Game> [Screenshot ]YYYY.MM.DD - HH.MM.SS.NN`. The Videos folder also holds the user's
/// films, so only files that follow it inside a folder of the same name are taken.
fn is_nvidia(dir: &str, name: &str) -> bool {
    split_stamp(stem(name)).is_some_and(|(t, rest)| {
        rest.strip_prefix(" - ").is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit())) && !t.is_empty() && t.eq_ignore_ascii_case(dir)
    })
}

// ---- which game a file belongs to

/// The library's games by title and Steam app id. A file is matched only by an exact (normalised) title or an app id.
#[derive(Default)]
pub struct Matcher {
    pub by_title: HashMap<String, String>,
    pub by_app: HashMap<u32, String>,
}

impl Matcher {
    fn title(&self, t: &str) -> Option<&String> {
        let n = hex_store::normalize_title(t);
        if n.is_empty() {
            return None;
        }
        self.by_title.get(&n)
    }

    /// The game of every entry, in the order of `ix.entries`; None = "Other".
    pub fn resolve(&self, ix: &Index) -> Vec<Option<&String>> {
        let dirs: Vec<Option<&String>> = ix.dirs.iter().map(|d| self.of_dir(ix, d)).collect();
        let mut seen: HashMap<&str, Option<&String>> = HashMap::new();
        ix.entries
            .iter()
            .map(|e| {
                let d = &ix.dirs[e.dir];
                if ix.roots[d.root].kind == Kind::Steam {
                    return dirs[e.dir];
                }
                let s = stem(&e.name);
                let own = split_stamp(s).and_then(|(t, _)| *seen.entry(t).or_insert_with(|| self.title(t)));
                own.or(dirs[e.dir])
            })
            .collect()
    }

    fn of_dir(&self, ix: &Index, d: &Dir) -> Option<&String> {
        let root = &ix.roots[d.root];
        match root.kind {
            Kind::Steam => self.by_app.get(&d.appid?),
            Kind::Gamebar => None,
            _ => {
                // the nearest folder named like a game, below the capture folder
                let mut p = Some(d.path.as_path());
                while let Some(x) = p.filter(|x| *x != root.path) {
                    if let Some(g) = x.file_name().and_then(|n| n.to_str()).and_then(|n| self.title(n)) {
                        return Some(g);
                    }
                    p = x.parent();
                }
                None
            }
        }
    }
}

// ---- walking

struct Walk<'a> {
    ix: Index,
    seen: HashSet<PathBuf>,
    visited: usize,
    /// Called once per folder: waits while a game runs.
    pause: &'a dyn Fn(),
}

/// A file whose content is not on this disk (cloud storage): opening it would download it.
#[cfg(windows)]
fn is_remote(m: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const OFFLINE: u32 = 0x1000;
    const RECALL_ON_OPEN: u32 = 0x4_0000;
    const RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;
    m.file_attributes() & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0
}
#[cfg(target_os = "macos")]
fn is_remote(m: &std::fs::Metadata) -> bool {
    use std::os::macos::fs::MetadataExt;
    const SF_DATALESS: u32 = 0x4000_0000; // iCloud Drive took the content off the disk
    m.st_flags() & SF_DATALESS != 0
}
#[cfg(not(any(windows, target_os = "macos")))]
fn is_remote(_: &std::fs::Metadata) -> bool {
    false
}

fn unix(t: std::io::Result<std::time::SystemTime>) -> i64 {
    t.ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64)
}

impl Walk<'_> {
    /// Takes the media files of one folder and returns its subfolders. Links and junctions are skipped (`is_symlink` covers both).
    fn folder(&mut self, root: usize, path: &Path, appid: Option<u32>, take: &dyn Fn(&str) -> bool) -> Vec<PathBuf> {
        let mut subs = Vec::new();
        if self.visited >= MAX_DIRS || self.ix.entries.len() >= MAX_FILES {
            self.ix.truncated = true;
            return subs;
        }
        self.visited += 1;
        (self.pause)();
        let Ok(rd) = std::fs::read_dir(path) else { return subs };
        let mut dir = None;
        for e in rd.flatten() {
            let Ok(ty) = e.file_type() else { continue };
            let name = e.file_name();
            let Some(name) = name.to_str() else { continue };
            if ty.is_symlink() {
                continue;
            }
            if ty.is_dir() {
                if !name.starts_with(['.', '$']) && !["AppData", "node_modules", "thumbnails"].contains(&name) {
                    subs.push(e.path());
                }
                continue;
            }
            if !ty.is_file() || !(is_image(name) || is_video(name)) || !take(name) {
                continue;
            }
            let Ok(m) = e.metadata() else { continue };
            if m.len() == 0 || is_remote(&m) || !self.seen.insert(e.path()) {
                continue;
            }
            if self.ix.entries.len() >= MAX_FILES {
                self.ix.truncated = true;
                break;
            }
            let d = *dir.get_or_insert_with(|| {
                self.ix.dirs.push(Dir { path: path.to_path_buf(), root, appid });
                self.ix.dirs.len() - 1
            });
            self.ix.entries.push(Entry { dir: d, name: name.to_string(), at: unix(m.modified()), size: m.len() });
        }
        subs
    }

    fn tree(&mut self, root: usize, path: &Path, depth: usize) {
        for s in self.folder(root, path, None, &|_| true) {
            if depth > 0 {
                self.tree(root, &s, depth - 1);
            }
        }
    }

    fn steam(&mut self, root: usize, userdata: &Path) {
        for user in plain_dirs(userdata) {
            for app in plain_dirs(&user.join("760").join("remote")) {
                let Some(appid) = app.file_name().and_then(|n| n.to_str()).and_then(|n| n.parse::<u32>().ok()) else { continue };
                let shots = app.join("screenshots");
                if shots.symlink_metadata().is_ok_and(|m| m.is_dir()) {
                    self.folder(root, &shots, Some(appid), &|_| true);
                }
            }
        }
    }

    fn nvidia(&mut self, root: usize, base: &Path, others: &[PathBuf]) {
        for d in plain_dirs(base) {
            if others.contains(&d) {
                continue;
            }
            let Some(name) = d.file_name().and_then(|n| n.to_str()).map(str::to_string) else { continue };
            self.folder(root, &d, None, &|f| is_nvidia(&name, f));
        }
    }
}

fn plain_dirs(p: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(p) else { return Vec::new() };
    rd.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir() && !t.is_symlink())).map(|e| e.path()).collect()
}

pub fn collect(roots: Vec<Root>, pause: &dyn Fn()) -> Index {
    let others: Vec<PathBuf> = roots.iter().filter(|r| r.kind != Kind::Nvidia).map(|r| r.path.clone()).collect();
    let mut w = Walk { ix: Index { roots: roots.clone(), ..Index::default() }, seen: HashSet::new(), visited: 0, pause };
    for (i, r) in roots.iter().enumerate() {
        match r.kind {
            Kind::Steam => w.steam(i, &r.path),
            Kind::Nvidia => w.nvidia(i, &r.path, &others),
            Kind::Gamebar => w.tree(i, &r.path, 1),
            Kind::Amd => w.tree(i, &r.path, 2),
        }
    }
    let mut ix = w.ix;
    ix.entries.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| b.name.cmp(&a.name)).then(a.dir.cmp(&b.dir)));
    ix
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_times_are_cut_from_names() {
        let t = |s: &str| split_stamp(s).map(|x| x.0.to_string());
        assert_eq!(t("Hades Screenshot 2024.05.01 - 21.04.11.02").as_deref(), Some("Hades"));
        assert_eq!(t("Cyberpunk 2077 2024.05.01 - 21.04.11.02.DVR").as_deref(), Some("Cyberpunk 2077"));
        assert_eq!(t("Counter-Strike 2 12_23_2025 10_11_12 PM").as_deref(), Some("Counter-Strike 2"));
        assert_eq!(t("Метро Исход 2025-12-23 22-11-12").as_deref(), Some("Метро Исход"));
        assert_eq!(t("Hades_2024.05.01-21.04").as_deref(), Some("Hades"));
        assert_eq!(t("20240501210411_1").as_deref(), Some(""));
        for s in ["Hades", "Cyberpunk 2077", "wallpaper 1920-1080", "Holiday 3-4", ""] {
            assert_eq!(t(s), None, "{s}");
        }
    }

    #[test]
    fn films_in_the_videos_folder_are_not_captures() {
        assert!(is_nvidia("Hades", "Hades 2024.05.01 - 21.04.11.02.DVR.mp4"));
        assert!(is_nvidia("Hades", "Hades Screenshot 2024.05.01 - 21.04.11.02.png"));
        for (d, f) in [
            ("Hades", "Hades.mp4"),
            ("Family", "Birthday 2024.05.01.mp4"),
            ("Family", "Birthday 2024.05.01 - 21.04.11.02.mp4"),
            ("Family", "2024.05.01 - 21.04.mp4"),
        ] {
            assert!(!is_nvidia(d, f), "{f}");
        }
    }

    #[test]
    fn games_are_matched_exactly_or_not_at_all() {
        let mut m = Matcher::default();
        m.by_title.insert(hex_store::normalize_title("Hades"), "steam:1".into());
        m.by_app.insert(1, "steam:1".into());
        let roots =
            vec![Root { kind: Kind::Steam, path: "/s".into() }, Root { kind: Kind::Gamebar, path: "/c".into() }, Root { kind: Kind::Amd, path: "/u".into() }];
        let dirs = vec![
            Dir { path: "/s/1".into(), root: 0, appid: Some(1) },
            Dir { path: "/s/2".into(), root: 0, appid: Some(2) },
            Dir { path: "/c".into(), root: 1, appid: None },
            Dir { path: "/u/HADES/best".into(), root: 2, appid: None },
            Dir { path: "/u".into(), root: 2, appid: None },
        ];
        let e = |dir: usize, name: &str| Entry { dir, name: name.into(), at: 0, size: 1 };
        let entries = vec![
            e(0, "a.jpg"),
            e(1, "a.jpg"),
            e(2, "Hades 2024-05-01 10-11-12.png"),
            e(2, "Hades II 2024-05-01 10-11-12.png"),
            e(2, "Hades.png"),
            e(3, "x.png"),
            e(4, "Hades.png"),
        ];
        let ix = Index { roots, dirs, entries, truncated: false };
        assert!(ix.is_sound());
        let got: Vec<bool> = m.resolve(&ix).iter().map(Option::is_some).collect();
        assert_eq!(got, [true, false, true, false, false, true, false]);
    }

    #[test]
    fn a_cache_that_points_outside_its_folder_is_refused() {
        let mut ix = Index {
            roots: vec![Root { kind: Kind::Amd, path: "/u".into() }],
            dirs: vec![Dir { path: "/u".into(), root: 0, appid: None }],
            ..Default::default()
        };
        ix.entries.push(Entry { dir: 0, name: "../x.png".into(), at: 0, size: 1 });
        assert!(!ix.is_sound());
    }
}
