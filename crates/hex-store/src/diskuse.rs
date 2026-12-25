//! How much disk space installed games take: which size to trust, which folders to measure, and what is counted once.
//!
//! The launcher's own manifest comes first. A folder is measured only when nobody states its size, on a background thread,
//! with a [`Gate`] that can hold or stop it. Nothing here changes or deletes a file of a game.

use crate::persist::{read_json_lenient, write_json_atomic};
use hex_platform::drives::{key_within, path_key};
use hex_platform::Os;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Asked often while a folder is measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gate {
    Go,
    /// A game runs: stay off the disk, ask again later.
    Wait,
    Stop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Measured {
    pub bytes: u64,
    /// Some subfolder could not be read: the real size is larger.
    #[serde(default)]
    pub partial: bool,
}

/// Bytes of the files under `root`. Links and junctions are never followed, hard links are counted once (Unix).
/// `None`: stopped, or the folder itself cannot be read.
pub fn measure(root: &Path, gate: &mut dyn FnMut() -> Gate) -> Option<Measured> {
    const FILES_PER_ASK: usize = 512;
    let hold = |gate: &mut dyn FnMut() -> Gate| loop {
        match gate() {
            Gate::Go => return true,
            Gate::Stop => return false,
            Gate::Wait => std::thread::sleep(Duration::from_millis(500)),
        }
    };
    let mut out = Measured { bytes: 0, partial: false };
    let mut links = HashSet::new();
    let mut stack = vec![root.to_path_buf()];
    let mut first = true;
    while let Some(dir) = stack.pop() {
        if !hold(gate) {
            return None;
        }
        let rd = match std::fs::read_dir(&dir) {
            Ok(rd) => rd,
            Err(_) if first => return None,
            Err(_) => {
                out.partial = true;
                continue;
            }
        };
        first = false;
        for (n, e) in rd.enumerate() {
            if n % FILES_PER_ASK == FILES_PER_ASK - 1 && !hold(gate) {
                return None;
            }
            let Ok(e) = e else {
                out.partial = true;
                continue;
            };
            // the entry's own type: a link or a junction is neither a file nor a folder here
            match e.file_type() {
                Ok(t) if t.is_dir() => stack.push(e.path()),
                Ok(t) if t.is_file() => match e.metadata() {
                    Ok(m) if first_link(&m, &mut links) => out.bytes += m.len(),
                    Ok(_) => {}
                    Err(_) => out.partial = true,
                },
                Ok(_) => {}
                Err(_) => out.partial = true,
            }
        }
    }
    // the drive went away on the way: what was counted until then is not the size
    if out.partial && std::fs::read_dir(root).is_err() {
        return None;
    }
    Some(out)
}

fn first_link(m: &std::fs::Metadata, seen: &mut HashSet<(u64, u64)>) -> bool {
    hex_platform::files::link_id(m).is_none_or(|id| seen.insert(id))
}

// ---- cache ---------------------------------------------------------------------------------------------------------------------------

/// A measured size is shown for as long as the folder is known, and measured again after this many seconds.
pub const FRESH_SECS: i64 = 3 * 86_400;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    #[serde(flatten)]
    pub size: Measured,
    pub at: i64,
}

/// The files a disc list names (`.cue`, `.gdi`, `.m3u`), next to it or below it. A name that leads elsewhere is left out.
fn parts(list: &Path) -> Vec<PathBuf> {
    let ext = list.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let Some(dir) = list.parent() else { return Vec::new() };
    // images that come with a second file of the same name
    let twins: &[&str] = match ext.as_str() {
        "ccd" => &["img", "sub"],
        "mds" => &["mdf"],
        _ => &[],
    };
    if !twins.is_empty() {
        return twins.iter().map(|x| list.with_extension(x)).filter(|p| p.is_file()).collect();
    }
    if !matches!(ext.as_str(), "cue" | "gdi" | "m3u") || !std::fs::metadata(list).is_ok_and(|m| m.len() < 1 << 20) {
        return Vec::new();
    }
    let Ok(bytes) = std::fs::read(list) else { return Vec::new() };
    let text = String::from_utf8_lossy(&bytes);
    let name = |l: &str| -> Option<String> {
        let quoted = || l.split('"').nth(1).map(str::to_string);
        match ext.as_str() {
            "cue" => l.get(..5).filter(|w| w.eq_ignore_ascii_case("file ")).and_then(|_| quoted().or_else(|| l.split_whitespace().nth(1).map(str::to_string))),
            "gdi" => quoted().or_else(|| l.split_whitespace().nth(4).map(str::to_string)),
            _ => (!l.starts_with('#')).then(|| l.split('|').next().unwrap_or(l).to_string()),
        }
    };
    text.lines()
        .map(|l| l.trim_start_matches('\u{feff}').trim())
        .filter(|l| !l.is_empty())
        .filter_map(name)
        .map(|n| PathBuf::from(if std::path::MAIN_SEPARATOR == '/' { n.replace('\\', "/") } else { n }))
        .filter(|p| p.components().all(|c| matches!(c, std::path::Component::Normal(_) | std::path::Component::CurDir)))
        .take(200)
        .map(|p| dir.join(p))
        .collect()
}

/// Bytes of a game that is files (every disc, and what a disc list names) or a folder. `None`: stopped, or nothing of it is there.
pub fn measure_files(files: &[PathBuf], gate: &mut dyn FnMut() -> Gate) -> Option<Measured> {
    let mut out = Measured { bytes: 0, partial: false };
    let (mut seen, mut any) = (HashSet::new(), false);
    // (file, how many lists led to it): a list may name lists, but not without end
    let mut todo: Vec<(PathBuf, u8)> = files.iter().map(|f| (f.clone(), 0)).collect();
    while let Some((p, depth)) = todo.pop() {
        if !seen.insert(path_key(Os::current(), &p)) {
            continue;
        }
        match std::fs::metadata(&p) {
            Ok(m) if m.is_dir() && depth == 0 => {
                let m = measure(&p, gate)?;
                (out.bytes, out.partial, any) = (out.bytes + m.bytes, out.partial | m.partial, true);
            }
            Ok(m) if m.is_file() => {
                (out.bytes, any) = (out.bytes + m.len(), true);
                if depth < 2 {
                    todo.extend(parts(&p).into_iter().map(|x| (x, depth + 1)));
                }
            }
            _ => out.partial = true,
        }
    }
    any.then_some(out)
}

/// `disk-sizes.json` in the profile's data folder. Losing it costs one more measurement.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct SizeCache {
    #[serde(default)]
    folders: BTreeMap<String, Entry>,
    /// Game id -> measured bytes, for the library: its tiles have no folder keys, and looking them up touches the disk.
    #[serde(default)]
    pub games: BTreeMap<String, u64>,
    /// Game id -> size of an emulated game's files.
    #[serde(default)]
    pub emulated: BTreeMap<String, Entry>,
}

impl SizeCache {
    pub fn load(file: &Path) -> SizeCache {
        read_json_lenient(file).ok().and_then(|(v, _)| v).unwrap_or_default()
    }
    pub fn save(&self, file: &Path) -> Result<(), crate::StoreError> {
        write_json_atomic(file, self)
    }
    pub fn get(&self, key: &str) -> Option<Entry> {
        self.folders.get(key).copied()
    }
    pub fn put(&mut self, key: String, size: Measured, now: i64) {
        self.folders.insert(key, Entry { size, at: now });
    }
    /// Folders of games that are gone are forgotten.
    pub fn keep(&mut self, keys: &HashSet<String>) {
        self.folders.retain(|k, _| keys.contains(k));
    }
}

pub fn is_fresh(e: &Entry, now: i64) -> bool {
    (0..FRESH_SECS).contains(&(now - e.at))
}

// ---- which size, counted where -------------------------------------------------------------------------------------------------------

/// One installed game as its launcher describes it.
#[derive(Debug, Clone)]
pub struct Item {
    pub dir: Option<PathBuf>,
    /// The size the launcher states.
    pub stated: Option<u64>,
    /// The folder is only where the program file lies (a game added by hand), not a folder a launcher made for this game.
    pub guessed: bool,
    /// A disk of this computer that answers: its folders may be read.
    pub readable: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sized {
    pub bytes: Option<u64>,
    pub partial: bool,
    /// Measured by Hex, not stated by the launcher.
    pub measured: bool,
    /// Adds to its drive's sum. Of several games in one folder only one does.
    pub counted: bool,
    /// The entry (index) whose folder this game is in.
    pub shared: Option<usize>,
    /// The folder still to measure (or to measure again), with its cache key.
    pub todo: Option<(String, PathBuf)>,
}

/// Decides every game's size. `cached` answers for a folder key.
pub fn plan(os: Os, home: Option<&Path>, items: &[Item], cached: &dyn Fn(&str) -> Option<Entry>, now: i64) -> Vec<Sized> {
    let keys: Vec<Option<String>> = items.iter().map(|i| i.dir.as_deref().map(|d| path_key(os, d))).collect();
    let broad: Vec<bool> = items
        .iter()
        .zip(&keys)
        .map(|(i, k)| {
            let Some(k) = k else { return true };
            // a guessed folder with other games below it is a folder of games, not a game
            is_broad(os, home, k) || i.guessed && keys.iter().flatten().any(|o| o != k && key_within(o, k))
        })
        .collect();
    let mut out = vec![Sized::default(); items.len()];
    // one owner per folder: the largest stated size speaks for it, then a launcher's own entry, then the first
    let owner_of = |k: &str| {
        (0..items.len()).filter(|&i| keys[i].as_deref() == Some(k)).min_by_key(|&i| (std::cmp::Reverse(items[i].stated.unwrap_or(0)), items[i].guessed, i))
    };
    for i in 0..items.len() {
        let item = &items[i];
        let s = &mut out[i];
        s.bytes = item.stated;
        let Some(k) = keys[i].as_deref() else {
            s.counted = item.stated.is_some();
            continue;
        };
        let owner = owner_of(k).unwrap_or(i);
        // the nearest folder above that belongs to another game and is itself a game's folder
        let above = (0..items.len())
            .filter(|&j| !broad[j] && keys[j].as_deref().is_some_and(|o| o != k && key_within(k, o)))
            .max_by_key(|&j| (keys[j].as_ref().map_or(0, String::len), std::cmp::Reverse(j)))
            .and_then(|j| keys[j].as_deref().and_then(owner_of));
        if owner != i {
            s.shared = Some(owner);
        } else if let Some(j) = above.filter(|&j| item.stated.is_none() || items[j].stated.is_none()) {
            // a measured outer folder already holds this game; two stated sizes each describe their own files
            s.shared = Some(j);
        }
        s.counted = s.shared.is_none() && item.stated.is_some();
        if item.stated.is_some() || broad[i] || s.shared.is_some_and(|j| j != owner) {
            continue;
        }
        if let Some(e) = cached(k) {
            (s.bytes, s.partial, s.measured) = (Some(e.size.bytes), e.size.partial, true);
            s.counted = s.shared.is_none();
        }
        if owner == i && item.readable && !cached(k).is_some_and(|e| is_fresh(&e, now)) {
            s.todo = item.dir.clone().map(|d| (k.to_string(), d));
        }
    }
    // a game that shares a folder and states nothing shows the folder's size
    for i in 0..out.len() {
        if let (None, Some(j)) = (out[i].bytes, out[i].shared.filter(|&j| keys[j] == keys[i])) {
            (out[i].bytes, out[i].partial, out[i].measured) = (out[j].bytes, out[j].partial, out[j].measured);
        }
    }
    out
}

/// Folders that hold much more than one game: a drive's root, the home folder and its usual children, program and system folders.
pub fn is_broad(os: Os, home: Option<&Path>, key: &str) -> bool {
    let depth = key.split('/').filter(|c| !c.is_empty()).count();
    if key == "/" || depth < 2 && os == Os::Windows {
        return true;
    }
    if let Some(h) = home.map(|h| path_key(os, h)) {
        if key_within(&h, key) {
            return true;
        }
        let child = key.strip_prefix(&format!("{h}/")).unwrap_or_default().to_lowercase();
        if ["desktop", "downloads", "documents", "onedrive", "onedrive/desktop", "applications", "games", ".local/bin", "library"].contains(&child.as_str()) {
            return true;
        }
    }
    let parts: Vec<&str> = key.split('/').filter(|c| !c.is_empty()).collect();
    match os {
        Os::Windows => matches!(parts[1], "windows") || depth == 2 && matches!(parts[1], "program files" | "program files (x86)" | "programdata" | "users"),
        _ => key_within(key, "/bin") || key_within(key, "/usr") || depth == 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_that_goes_away_on_the_way_has_no_size() {
        let d = std::env::temp_dir().join(format!("hex-away-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("sub")).unwrap();
        std::fs::write(d.join("a"), [0; 10]).unwrap();
        std::fs::write(d.join("sub/b"), [0; 5000]).unwrap();
        let mut asked = 0;
        let size = measure(&d, &mut || {
            asked += 1;
            if asked == 2 {
                std::fs::remove_dir_all(&d).unwrap();
            }
            Gate::Go
        });
        assert_eq!(size, None, "ten bytes would stand for three days");
    }

    #[test]
    fn a_game_of_files_counts_every_part_once_and_stays_in_its_folder() {
        let d = std::env::temp_dir().join(format!("hex-parts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("set/dir")).unwrap();
        std::fs::write(d.join("secret.bin"), [0; 5000]).unwrap();
        let put = |n: &str, b: &[u8]| std::fs::write(d.join("set").join(n), b).unwrap();
        put("a.bin", &[0; 100]);
        put("b 2.bin", &[0; 30]);
        put("dir/c.bin", &[0; 7]);
        let cue1 = b"FILE \"a.bin\" BINARY\n  TRACK 01\nFILE \"../secret.bin\" BINARY\n";
        let cue2 = b"file \"b 2.bin\" BINARY\r\nFILE \"a.bin\" BINARY\r\n";
        put("1.cue", cue1);
        put("2.cue", cue2);
        let list = "\u{feff}#EXTM3U\n1.cue\n2.cue|Second\ngame.m3u\nmissing.cue\n";
        put("game.m3u", list.as_bytes());
        let gdi = b"2\n1 0 4 2352 \"b 2.bin\" 0\n2 45000 0 2352 a.bin 0\n";
        put("g.gdi", gdi);
        let size = |n: &[&str]| measure_files(&n.iter().map(|n| d.join("set").join(n)).collect::<Vec<_>>(), &mut || Gate::Go);
        let cues = (cue1.len() + cue2.len()) as u64;
        assert_eq!(size(&["game.m3u"]), Some(Measured { bytes: 130 + cues + list.len() as u64, partial: true }), "a missing disc is said");
        assert_eq!(size(&["1.cue", "2.cue"]), Some(Measured { bytes: 130 + cues, partial: false }));
        assert_eq!(size(&["g.gdi"]), Some(Measured { bytes: 130 + gdi.len() as u64, partial: false }));
        assert_eq!(size(&["dir"]), Some(Measured { bytes: 7, partial: false }));
        assert_eq!(size(&["nothing.iso"]), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hex-test-du-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn measuring_sums_files_waits_and_stops() {
        let d = tmp("sum");
        std::fs::create_dir_all(d.join("a/b")).unwrap();
        std::fs::write(d.join("x.pak"), vec![0; 1000]).unwrap();
        std::fs::write(d.join("a/b/y.pak"), vec![0; 234]).unwrap();
        let mut asks = 0;
        let r = measure(&d, &mut || {
            asks += 1;
            if asks == 2 {
                Gate::Wait
            } else {
                Gate::Go
            }
        });
        assert_eq!(r, Some(Measured { bytes: 1234, partial: false }));
        assert_eq!(asks, 4, "three folders and one wait");
        assert_eq!(measure(&d, &mut || Gate::Stop), None);
        assert_eq!(measure(&d.join("missing"), &mut || Gate::Go), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn links_and_junctions_are_not_followed() {
        let d = tmp("link");
        let (game, other) = (d.join("game"), d.join("other"));
        std::fs::create_dir_all(&game).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(game.join("x"), vec![0; 10]).unwrap();
        std::fs::write(other.join("big"), vec![0; 5000]).unwrap();
        #[cfg(windows)]
        let made = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(game.join("j")).arg(&other).output().is_ok_and(|o| o.status.success());
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(&other, game.join("j")).is_ok();
        assert!(made && game.join("j").join("big").is_file());
        assert_eq!(measure(&game, &mut || Gate::Go).unwrap().bytes, 10);
        let _ = std::fs::remove_dir(game.join("j")).or_else(|_| std::fs::remove_file(game.join("j")));
        assert!(other.join("big").is_file());
        let _ = std::fs::remove_dir_all(&d);
    }

    fn item(dir: &str, stated: Option<u64>, guessed: bool) -> Item {
        Item { dir: Some(dir.into()), stated, guessed, readable: true }
    }
    fn run(items: &[Item], cache: &SizeCache) -> Vec<Sized> {
        plan(Os::Windows, Some(Path::new(r"C:\Users\u")), items, &|k| cache.get(k), 1000)
    }

    #[test]
    fn stated_sizes_win_and_the_rest_is_measured() {
        let items = [item(r"D:\S\A", Some(70), false), item(r"D:\S\B", None, false), item(r"D:\S\C", None, false)];
        let mut c = SizeCache::default();
        c.put("d:/s/b".into(), Measured { bytes: 5, partial: false }, 990);
        let r = run(&items, &c);
        assert_eq!((r[0].bytes, r[0].measured, r[0].todo.is_some()), (Some(70), false, false));
        assert_eq!((r[1].bytes, r[1].measured, r[1].counted, r[1].todo.is_some()), (Some(5), true, true, false));
        assert_eq!((r[2].bytes, r[2].counted, r[2].todo.is_some()), (None, false, true));
        let old = plan(Os::Windows, None, &items, &|k| c.get(k), 1000 + FRESH_SECS);
        assert!(old[1].bytes == Some(5) && old[1].todo.is_some(), "an old size stays on the screen while it is measured again");
    }

    #[test]
    fn one_folder_is_counted_once() {
        let items = [item(r"D:\G\X", None, true), item("d:/g/x/", Some(40), false), item(r"D:\G\X", Some(30), false), item(r"D:\G\X\bin", None, true)];
        let r = run(&items, &SizeCache::default());
        assert_eq!(r.iter().filter(|s| s.counted).count(), 1);
        assert!(r[1].counted && r[1].shared.is_none());
        assert_eq!((r[0].bytes, r[0].shared, r[0].todo.is_some()), (Some(40), Some(1), false));
        assert_eq!((r[2].bytes, r[2].shared), (Some(30), Some(1)));
        assert_eq!((r[3].bytes, r[3].shared, r[3].todo.is_some()), (None, Some(1), false));
    }

    #[test]
    fn folders_with_more_than_one_game_are_not_measured() {
        let items = [
            item(r"D:\Games", None, true),
            item(r"D:\Games\Witcher", None, false),
            item(r"C:\Users\u\Desktop", None, true),
            item(r"C:\Program Files", None, true),
        ];
        let r = run(&items, &SizeCache::default());
        assert!(r[0].todo.is_none() && r[2].todo.is_none() && r[3].todo.is_none());
        assert!(r[1].todo.is_some() && r[1].shared.is_none(), "a game inside a folder of games stands on its own");
        let nested = [item(r"D:\G\Out", Some(9), false), item(r"D:\G\Out\In", Some(4), false)];
        assert!(run(&nested, &SizeCache::default()).iter().all(|s| s.counted), "two manifests describe their own files");
    }
}
