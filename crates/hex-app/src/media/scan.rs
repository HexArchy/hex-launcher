//! Finding the user's screenshots and clips: where capture programs put them, what a file name says about its game.
//! Only names, sizes and dates are read here, never the pictures themselves. Links are never followed.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Upper bounds of one scan, so an odd folder cannot eat the machine.
const MAX_FILES: usize = 50_000;
const MAX_DIRS: usize = 20_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Steam,
    /// Recordings of Steam in a folder the user chose for them.
    SteamClips,
    Gamebar,
    Nvidia,
    Amd,
    Gog,
    Ubisoft,
    Medal,
    /// Pictures an emulator took of its game.
    Emulator,
    /// Recordings of OBS. It records anything, so only what was made while a game ran counts.
    Obs,
    /// The system's own pictures of the screen: the same rule.
    System,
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
    matches!(ext(name).as_str(), "jpg" | "jpeg" | "png" | "webp" | "bmp" | "avif") || is_hdr(name)
}
/// JPEG XR, the HDR screenshots of Windows and NVIDIA, and HEIF, those of macOS 26: shown as an ordinary copy.
pub const HDR: [&str; 4] = ["jxr", "wdp", "heic", "heif"];
pub fn is_hdr(name: &str) -> bool {
    HDR.contains(&ext(name).as_str())
}
/// Containers the web view can play.
pub fn is_video(name: &str) -> bool {
    matches!(ext(name).as_str(), "mp4" | "m4v" | "webm" | "mov") || is_recording(name)
}
/// A clip of Steam's own recorder: a folder of pieces with this list in it.
pub fn is_recording(name: &str) -> bool {
    name == "session.mpd"
}
/// `init-stream0.m4s`, `chunk-stream1-00042.m4s`: a piece of such a clip.
pub fn is_piece(name: &str) -> bool {
    let Some(s) = name.strip_suffix(".m4s") else { return false };
    let digits = |s: &str| !s.is_empty() && s.len() <= 9 && s.bytes().all(|b| b.is_ascii_digit());
    match s.strip_prefix("chunk-stream") {
        Some(r) => r.split_once('-').is_some_and(|(a, b)| digits(a) && digits(b)),
        None => s.strip_prefix("init-stream").is_some_and(digits),
    }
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

pub fn stem(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(s, _)| s)
}

/// NVIDIA's own pattern, `<Game>\<Game> [Screenshot ]YYYY.MM.DD - HH.MM.SS.NN`. The Videos folder also holds the user's
/// films, so only files that follow it inside a folder of the same name are taken.
fn is_nvidia(dir: &str, name: &str) -> bool {
    split_stamp(stem(name)).is_some_and(|(t, rest)| {
        rest.strip_prefix(" - ").is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit())) && !t.is_empty() && t.eq_ignore_ascii_case(dir)
    })
}

/// What a trimmed clip has behind the name of its original (trim.rs).
pub const CUT: &str = " - clip";
/// The name without that.
pub fn uncut(stem: &str) -> &str {
    match stem.rsplit_once(CUT) {
        Some((s, n)) if n.is_empty() || n.strip_prefix(' ').is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) => s,
        _ => stem,
    }
}

/// OBS names its files by the time alone: `2024-05-01 21-04-11.mp4`, `Replay …`, `Screenshot …`.
fn is_obs(name: &str) -> bool {
    let s = uncut(stem(name));
    let s = s.strip_prefix("Replay ").or_else(|| s.strip_prefix("Screenshot ")).unwrap_or(s);
    s.len() == 19 && s.bytes().zip(*b"0000-00-00 00-00-00").all(|(c, p)| if p == b'0' { c.is_ascii_digit() } else { c == p })
}

/// `fg_<app id>_<YYYYMMDD>_<HHMMSS>` of a Steam recording: the game and the time (UTC).
fn recording(dir: &str) -> Option<(u32, Option<i64>)> {
    let mut p = dir.strip_prefix("fg_")?.split('_');
    let app = p.next()?.parse().ok()?;
    let at = (|| {
        let (d, t) = (p.next()?, p.next()?);
        if d.len() != 8 || t.len() != 6 || !d.bytes().chain(t.bytes()).all(|b| b.is_ascii_digit()) {
            return None;
        }
        let n = |s: &str, a: usize, b: usize| s[a..b].parse::<i64>().ok();
        let (y, m, day) = (n(d, 0, 4)?, n(d, 4, 6)?, n(d, 6, 8)?);
        // days since 1970 (the usual civil calendar formula, years start in March)
        let (y, m2) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
        let days = y * 365 + y / 4 - y / 100 + y / 400 + (153 * m2 + 2) / 5 + day - 1 - 719_468;
        (y > 1969 && (1..=12).contains(&m) && (1..=31).contains(&day)).then_some(days * 86_400 + n(t, 0, 2)? * 3600 + n(t, 2, 4)? * 60 + n(t, 4, 6)?)
    })();
    Some((app, at))
}

// ---- walking

struct Walk<'a> {
    ix: Index,
    seen: HashSet<PathBuf>,
    visited: usize,
    /// Called once per folder: waits while a game runs.
    pause: &'a dyn Fn(),
}

fn unix(t: std::io::Result<std::time::SystemTime>) -> i64 {
    t.ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64)
}

impl Walk<'_> {
    /// Takes the media files of one folder and returns its subfolders. Links and junctions are skipped (`is_symlink` covers both).
    fn folder(&mut self, root: usize, path: &Path, appid: Option<u32>, take: &dyn Fn(&str, i64) -> bool) -> Vec<PathBuf> {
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
            if !ty.is_file() || is_recording(name) || !(is_image(name) || is_video(name)) {
                continue;
            }
            let Ok(m) = e.metadata() else { continue };
            let at = unix(m.modified());
            if m.len() == 0 || hex_platform::files::is_offline(&m) || !take(name, at) || !self.seen.insert(e.path()) {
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
            self.ix.entries.push(Entry { dir: d, name: name.to_string(), at, size: m.len() });
        }
        subs
    }

    fn tree(&mut self, root: usize, path: &Path, depth: usize) {
        for s in self.folder(root, path, None, &|_, _| true) {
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
                    self.folder(root, &shots, Some(appid), &|_, _| true);
                }
            }
            self.recordings(root, &user.join("gamerecordings"));
        }
    }

    fn recordings(&mut self, root: usize, base: &Path) {
        for clip in plain_dirs(&base.join("clips")) {
            for part in plain_dirs(&clip.join("video")) {
                self.recording(root, &part);
            }
        }
    }

    /// One clip the user saved in Steam. What Steam records in the background (`bg_…`) is no clip yet.
    fn recording(&mut self, root: usize, part: &Path) {
        let Some((appid, at)) = part.file_name().and_then(|n| n.to_str()).and_then(recording) else { return };
        if self.visited >= MAX_DIRS || self.ix.entries.len() >= MAX_FILES {
            self.ix.truncated = true;
            return;
        }
        self.visited += 1;
        (self.pause)();
        let list = part.join("session.mpd");
        let Some(m) = list.symlink_metadata().ok().filter(|m| m.is_file() && m.len() > 0) else { return };
        let size = std::fs::read_dir(part).map(|rd| rd.flatten().filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum()).unwrap_or(0);
        self.ix.dirs.push(Dir { path: part.to_path_buf(), root, appid: Some(appid) });
        self.ix.entries.push(Entry { dir: self.ix.dirs.len() - 1, name: "session.mpd".into(), at: at.unwrap_or_else(|| unix(m.modified())), size });
    }

    fn nvidia(&mut self, root: usize, base: &Path, others: &[PathBuf]) {
        for d in plain_dirs(base) {
            if others.contains(&d) {
                continue;
            }
            let Some(name) = d.file_name().and_then(|n| n.to_str()).map(str::to_string) else { continue };
            self.folder(root, &d, None, &|f, _| is_nvidia(&name, f));
        }
    }
}

fn plain_dirs(p: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(p) else { return Vec::new() };
    rd.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir() && !t.is_symlink())).map(|e| e.path()).collect()
}

/// `played(t)`: a game ran at that time. Where programs keep more than games (OBS, the system's own screenshots) nothing else is even
/// written down.
pub fn collect(roots: Vec<Root>, played: &dyn Fn(i64) -> bool, pause: &dyn Fn()) -> Index {
    let others: Vec<PathBuf> = roots.iter().filter(|r| r.kind != Kind::Nvidia).map(|r| r.path.clone()).collect();
    let mut w = Walk { ix: Index { roots: roots.clone(), ..Index::default() }, seen: HashSet::new(), visited: 0, pause };
    for (i, r) in roots.iter().enumerate() {
        match r.kind {
            Kind::Steam => w.steam(i, &r.path),
            Kind::SteamClips => w.recordings(i, &r.path),
            Kind::Nvidia => w.nvidia(i, &r.path, &others),
            Kind::Gamebar | Kind::Gog | Kind::Ubisoft => w.tree(i, &r.path, 1),
            Kind::Amd | Kind::Emulator => w.tree(i, &r.path, 2),
            Kind::Medal => w.tree(i, &r.path, 3),
            Kind::Obs => drop(w.folder(i, &r.path, None, &|n, at| is_obs(n) && played(at))),
            Kind::System => drop(w.folder(i, &r.path, None, &|_, at| played(at))),
        }
    }
    let mut ix = w.ix;
    without_twins(&mut ix);
    ix.entries.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| b.name.cmp(&a.name)).then(a.dir.cmp(&b.dir)));
    ix
}

/// An HDR screenshot is written together with an ordinary one of the same name: that is one picture.
fn without_twins(ix: &mut Index) {
    if !ix.entries.iter().any(|e| is_hdr(&e.name)) {
        return;
    }
    let plain: HashSet<(usize, String)> =
        ix.entries.iter().filter(|e| is_image(&e.name) && !is_hdr(&e.name)).map(|e| (e.dir, stem(&e.name).to_string())).collect();
    ix.entries.retain(|e| !is_hdr(&e.name) || !plain.contains(&(e.dir, stem(&e.name).to_string())));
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
    fn names_of_steam_recordings_and_obs() {
        assert_eq!(recording("fg_1145360_20240501_210411"), Some((1_145_360, Some(1_714_597_451))));
        assert_eq!(recording("fg_730_20000229_000000").unwrap().1, Some(951_782_400));
        assert_eq!(recording("fg_730"), Some((730, None)));
        assert_eq!(recording("fg_730_20241399_000000"), Some((730, None)));
        assert!(recording("bg_730_20240501_210411").is_none() && recording("fg_x_1_2").is_none());
        for ok in ["init-stream0.m4s", "chunk-stream1-00042.m4s"] {
            assert!(is_piece(ok), "{ok}");
        }
        for no in ["chunk-stream1.m4s", "init-stream.m4s", "init-stream0.mp4", "../init-stream0.m4s", "secret.m4s", "chunk-stream0-1x.m4s"] {
            assert!(!is_piece(no), "{no}");
        }
        assert!(is_obs("2024-05-01 21-04-11.mp4") && is_obs("Replay 2024-05-01 21-04-11.mp4") && !is_obs("Holiday 2024.mp4") && !is_obs("Привет 2024.mp4"));
        assert!(is_obs("2024-05-01 21-04-11 - clip 2.mp4") && !is_obs("2024-05-01 21-04-11 - clipped.mp4"));
        assert_eq!([uncut("a - clip"), uncut("a - clip 12"), uncut("a - clip x"), uncut("a")], ["a", "a", "a - clip x", "a"]);
    }

    #[test]
    fn every_source_and_only_pictures_of_games() {
        let d = std::env::temp_dir().join(format!("hex-media-scan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let put = |p: &str| {
            let f = d.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, b"x").unwrap();
        };
        for p in [
            "s/7/760/remote/1145360/screenshots/20240501210411_1.jpg",
            "s/7/760/remote/1145360/screenshots/thumbnails/20240501210411_1.jpg",
            "s/7/gamerecordings/clips/clip_1145360_20240501_210500/video/fg_1145360_20240501_210411/session.mpd",
            "s/7/gamerecordings/clips/clip_1145360_20240501_210500/video/fg_1145360_20240501_210411/chunk-stream0-00001.m4s",
            "s/7/gamerecordings/video/bg_1145360_20240501_210411/session.mpd",
            "g/Hades 2024-05-01 10-11-12.jxr",
            "g/Hades 2024-05-01 10-11-12.png",
            "g/Hades 2024-05-02 10-11-12.jxr",
            "obs/2024-05-01 21-04-11.mp4",
            "obs/Family.mp4",
            "sys/Screenshot (3).png",
            "gog/The Witcher 3/a.png",
            "medal/Clips/Hades/x.mp4",
        ] {
            put(p);
        }
        let r = |kind, p: &str| Root { kind, path: d.join(p) };
        let roots =
            || vec![r(Kind::Steam, "s"), r(Kind::Gamebar, "g"), r(Kind::Obs, "obs"), r(Kind::System, "sys"), r(Kind::Gog, "gog"), r(Kind::Medal, "medal")];
        let names = |ix: &Index| {
            let mut v: Vec<String> = ix.entries.iter().map(|e| e.name.clone()).collect();
            v.sort();
            v
        };
        let ix = collect(roots(), &|_| true, &|| {});
        assert_eq!(
            names(&ix),
            [
                "2024-05-01 21-04-11.mp4",
                "20240501210411_1.jpg",
                "Hades 2024-05-01 10-11-12.png",
                "Hades 2024-05-02 10-11-12.jxr",
                "Screenshot (3).png",
                "a.png",
                "session.mpd",
                "x.mp4"
            ]
        );
        assert_eq!(ix.entries.iter().find(|e| is_recording(&e.name)).map(|e| (e.at, e.size)), Some((1_714_597_451, 2)));
        // no game ran: what OBS and the system made stays unknown
        assert_eq!(collect(roots(), &|_| false, &|| {}).entries.len(), 6);
        let _ = std::fs::remove_dir_all(&d);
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
