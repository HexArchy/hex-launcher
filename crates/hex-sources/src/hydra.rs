//! Hydra Launcher (hydralauncher, open source, Electron) as a read-only library source.
//!
//! Where Hydra keeps its games: a LevelDB (`classic-level`) named `hydra-db` inside its user-data folder
//! (`%APPDATA%\hydralauncher\hydra-db`; the native rewrite keeps its own copy in `%APPDATA%\hydralauncher-native\hydra-db`).
//! Top-level sublevel `games` stores one JSON object per game under the key `!games!<shop>:<objectId>`
//! (fields used here: `title`, `shop`, `objectId`, `executablePath`, `playTimeInMilliseconds`, `lastTimePlayed`,
//! `isDeleted` and the `custom*Path` / `custom*Url` picture fields). Source of truth: github.com/hydralauncher/hydra
//! (`crates/hydra-db`, `web/types/level.types.ts`).
//!
//! Rules: the original folder is never opened by LevelDB (that would take its lock and may write a new table).
//! The folder is copied (without `LOCK`) into a scratch folder, the copy is read, and the scratch folder is removed.
//! A game is imported when its executable path exists, or (no executable chosen yet) when its download in the `downloads`
//! sublevel is finished and the folder `<downloadPath>\<folderName>` exists. Hydra's repack sources and store pages are never
//! touched. The scan is skipped when the folder's file list, sizes and times did not change.

use crate::reg;
use crate::report;
use crate::util::{in_reach, is_away, kept, win_path};
use hex_core::{Game, LaunchCmd, LauncherInfo, LibrarySource, ScannedGame, Source, SourceError};
use rusty_leveldb::{LdbIterator, Options, DB};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::SystemTime;

const GAMES_PREFIX: &[u8] = b"!games!";
const DOWNLOADS_PREFIX: &[u8] = b"!downloads!";
const DB_NAME: &str = "hydra-db";
const USER_DATA_DIRS: [&str; 2] = ["hydralauncher-native", "hydralauncher"];

/// What a folder looked like at the last read: number of files, total size, newest modification time.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Stamp {
    dir: PathBuf,
    files: usize,
    bytes: u64,
    newest: Option<SystemTime>,
}

#[derive(Debug, Default)]
pub struct HydraSource {
    /// Candidate `hydra-db` folders, most preferred first (see [`HydraSource::db_dir`]).
    dbs: Vec<PathBuf>,
    /// Candidate launcher executables (default install places), checked after the registry.
    exes: Vec<PathBuf>,
    use_registry: bool,
    /// The last read: folder stamp, games, and the `(entry, why)` of the rows that were not taken (replayed into the report).
    cache: Mutex<Option<(Stamp, Vec<ScannedGame>, Vec<(String, String)>)>>,
    /// How many times the database was really read (a cache hit does not count).
    reads: AtomicUsize,
}

/// Linux and macOS: the start goes through Hydra, which knows the Wine or Proton of the game. Windows: the program itself.
fn through_hydra() -> bool {
    hex_platform::Os::current() != hex_platform::Os::Windows
}

/// Hydra's own link for a desktop shortcut: starts one game of its library.
fn run_link(native_id: &str) -> Option<String> {
    let (shop, object) = native_id.split_once(':').filter(|(s, o)| !s.is_empty() && !o.is_empty())?;
    let enc = |s: &str| {
        s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>()
    };
    Some(format!("hydralauncher://run?shop={}&objectId={}", enc(shop), enc(object)))
}

impl HydraSource {
    pub fn new() -> Self {
        // Windows: %APPDATA%; Linux: ~/.config (XDG); macOS: ~/Library/Application Support (Hydra is an Electron app, same folder names)
        let appdata = if cfg!(windows) { std::env::var_os("APPDATA").map(PathBuf::from) } else { crate::util::unix_config_dir() };
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        let dbs = appdata.iter().flat_map(|a| USER_DATA_DIRS.iter().map(move |d| a.join(d).join(DB_NAME))).collect();
        let mut exes = Vec::new();
        if let Some(l) = &local {
            exes.push(l.join("Programs").join("Hydra").join("Hydra.exe"));
            exes.push(l.join("Programs").join("hydralauncher").join("Hydra.exe"));
        }
        exes.extend(crate::util::program_files().map(|p| p.join("Hydra").join("Hydra.exe")));
        HydraSource { dbs, exes, use_registry: true, ..Default::default() }
    }

    /// Fixed database folders and no registry (tests).
    pub fn with_dirs(dbs: Vec<PathBuf>) -> Self {
        HydraSource { dbs, ..Default::default() }
    }

    pub fn reads(&self) -> usize {
        self.reads.load(Ordering::SeqCst)
    }

    /// The `hydra-db` folder to read: among the existing candidates the one changed most recently
    /// (the native copy wins once Hydra has been used after the import, the Electron folder before).
    fn db_dir(&self) -> Option<PathBuf> {
        self.dbs.iter().filter(|d| d.join("CURRENT").is_file()).max_by_key(|d| stamp(d).and_then(|s| s.newest)).cloned()
    }

    fn exe(&self) -> Option<PathBuf> {
        if self.use_registry {
            for u in reg::uninstall_entries() {
                if !is_hydra_entry(&u.name, u.publisher.as_deref(), &u.key) {
                    continue;
                }
                let icon = u.icon.as_deref().and_then(crate::util::exe_from_command);
                let loc = u.location.as_deref().map(|l| win_path(l).join("Hydra.exe"));
                if let Some(p) = icon.into_iter().chain(loc).find(|p| p.is_file()) {
                    return Some(p);
                }
            }
        }
        self.exes.iter().find(|p| p.is_file()).cloned()
    }
}

/// An Uninstall entry that is the Hydra Launcher (not "Hydra" the config tool or a game).
fn is_hydra_entry(name: &str, publisher: Option<&str>, key: &str) -> bool {
    let n = name.trim().to_ascii_lowercase();
    if n == "hydra launcher" || n == "hydralauncher" {
        return true;
    }
    n == "hydra" && (key.to_ascii_lowercase().contains("hydra") || publisher.is_some_and(|p| p.to_ascii_lowercase().contains("hydra")))
}

fn stamp(dir: &Path) -> Option<Stamp> {
    let rd = std::fs::read_dir(dir).ok()?;
    let (mut files, mut bytes, mut newest) = (0usize, 0u64, None::<SystemTime>);
    for e in rd.flatten() {
        let Ok(m) = e.metadata() else { continue };
        if !m.is_file() || e.file_name() == "LOCK" {
            continue;
        }
        files += 1;
        bytes += m.len();
        newest = newest.max(m.modified().ok());
    }
    Some(Stamp { dir: dir.to_path_buf(), files, bytes, newest })
}

/// Copy the database files (never `LOCK`) so LevelDB can open them freely.
fn copy_db(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)?.flatten() {
        let name = e.file_name();
        if name == "LOCK" || !e.metadata().is_ok_and(|m| m.is_file()) {
            continue;
        }
        std::fs::copy(e.path(), to.join(&name))?;
    }
    Ok(())
}

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What is read from Hydra's database: the `games` and `downloads` sublevels (`(key without prefix, JSON)`) and the
/// `userPreferences` value.
#[derive(Debug, Default)]
struct Rows {
    games: Vec<(String, Vec<u8>)>,
    downloads: Vec<(String, Vec<u8>)>,
    prefs: Option<Vec<u8>>,
}

fn read_prefix(db: &mut DB, prefix: &[u8]) -> Result<Vec<(String, Vec<u8>)>, SourceError> {
    let mut it = db.new_iter().map_err(|e| SourceError::Parse(e.to_string()))?;
    let mut out = Vec::new();
    it.seek(prefix);
    while it.valid() {
        let Some((k, v)) = it.current() else { break };
        if !k.starts_with(prefix) {
            break;
        }
        out.push((String::from_utf8_lossy(&k[prefix.len()..]).into_owned(), v.to_vec()));
        if !it.advance() {
            break;
        }
    }
    Ok(out)
}

/// The rows, read from a private copy of the database.
fn read_games(db_dir: &Path) -> Result<Rows, SourceError> {
    let nanos = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
    let scratch = Scratch(std::env::temp_dir().join(format!("hex-hydra-{}-{nanos}", std::process::id())));
    copy_db(db_dir, &scratch.0).map_err(|e| SourceError::Io(format!("copy of Hydra's database: {e}")))?;
    let opts = Options { create_if_missing: false, ..Options::default() };
    let mut db = DB::open(&scratch.0, opts).map_err(|e| SourceError::Parse(format!("Hydra's database: {e}")))?;
    let games = read_prefix(&mut db, GAMES_PREFIX)?;
    let downloads = read_prefix(&mut db, DOWNLOADS_PREFIX)?;
    let prefs = db.get(b"userPreferences").map(|v| v.to_vec());
    Ok(Rows { games, downloads, prefs })
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        _ => false,
    }
}

fn text<'a>(o: &'a serde_json::Map<String, Value>, k: &str) -> Option<&'a str> {
    o.get(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty())
}

/// The path in a `local:` URL: `local:/C:/pics/a.png` is a Windows path (the slash before the drive goes), `local:/home/u/a.png` is
/// already a Unix path.
fn local_path(p: &str) -> PathBuf {
    let t = p.trim_start_matches('/');
    if t.as_bytes().get(1) == Some(&b':') {
        PathBuf::from(t)
    } else {
        PathBuf::from(p)
    }
}

/// A local picture of the game: `customOriginalXPath` / `originalXPath`, or a `customXUrl` of the form `local:<path>`.
fn local_picture(o: &serde_json::Map<String, Value>, what: &str) -> Option<PathBuf> {
    let keys = [format!("customOriginal{what}Path"), format!("original{what}Path")];
    let urls = [format!("custom{what}Url"), format!("custom{what}ImageUrl")];
    let paths = keys.iter().filter_map(|k| text(o, k).map(PathBuf::from));
    let from_urls = urls.iter().filter_map(|k| text(o, k)).filter_map(|u| u.strip_prefix("local:")).map(local_path);
    paths.chain(from_urls).find(|p| p.is_file())
}

/// `2025-03-04T12:34:56.789Z` (what a JSON-stored JS `Date` looks like) or a number of milliseconds -> unix seconds.
pub fn parse_time(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => {
            let x = n.as_f64()?;
            (x > 0.0).then(|| if x > 1e11 { (x / 1000.0) as i64 } else { x as i64 })
        }
        Value::String(s) => {
            let s = s.trim();
            let (date, time) = s.split_once(['T', ' ']).unwrap_or((s, "00:00:00"));
            let mut d = date.split('-');
            let (y, m, day): (i64, i64, i64) = (d.next()?.parse().ok()?, d.next()?.parse().ok()?, d.next()?.parse().ok()?);
            let time = time.trim_end_matches('Z');
            let time = time.split(['+', '.']).next().unwrap_or("");
            let mut t = time.split(':');
            let (hh, mm, ss): (i64, i64, i64) = (t.next()?.parse().ok()?, t.next().unwrap_or("0").parse().ok()?, t.next().unwrap_or("0").parse().ok()?);
            if !(1970..=9999).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&day) {
                return None;
            }
            // days from civil (Hinnant)
            let y2 = if m <= 2 { y - 1 } else { y };
            let era = y2.div_euclid(400);
            let yoe = y2.rem_euclid(400);
            let doy = (153 * ((m + 9) % 12) + 2) / 5 + day - 1;
            let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
            let days = era * 146_097 + doe - 719_468;
            Some(days * 86_400 + hh * 3600 + mm * 60 + ss)
        }
        _ => None,
    }
}

/// The finished download of a game (`downloads` sublevel): its folder `<downloadPath>\<folderName>` (Hydra's default download
/// folder when the record has none). `None` while it is still downloading or extracting.
pub fn download_folder(json: &[u8], default_dir: Option<&Path>) -> Option<PathBuf> {
    let v: Value = serde_json::from_slice(json).ok()?;
    let o = v.as_object()?;
    let status = text(o, "status").unwrap_or_default().to_ascii_lowercase();
    let progress = o.get("progress").and_then(Value::as_f64).unwrap_or(0.0);
    let done = matches!(status.as_str(), "complete" | "seeding") || (progress >= 1.0 && !matches!(status.as_str(), "active" | "paused" | "error"));
    if !done || truthy(o.get("extracting")) {
        return None;
    }
    let folder = text(o, "folderName")?;
    let base = text(o, "downloadPath").map(PathBuf::from).or_else(|| default_dir.map(Path::to_path_buf))?;
    Some(base.join(folder))
}

/// The one plausible game program at the top of a folder (installers, redistributables and crash reporters do not count);
/// `None` when there is none or more than one.
pub fn guess_exe(dir: &Path) -> Option<String> {
    const NOT: [&str; 12] = ["unins", "setup", "redist", "vc_", "dxsetup", "crash", "prereq", "dotnet", "install", "helper", "updater", "config"];
    let mut found: Vec<String> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| {
            let l = n.to_lowercase();
            l.ends_with(".exe") && !NOT.iter().any(|x| l.contains(x))
        })
        .collect();
    (found.len() == 1).then(|| found.remove(0))
}

/// One `games` entry -> a library game, or why not. A game with an existing executable is installed; without one (Hydra only
/// sets it once the user picks the program or its search finds it) the finished download's folder makes it installed.
fn classify_entry(key: &str, json: &[u8], download: Option<&Path>, exe_exists: &dyn Fn(&Path) -> bool) -> Result<ScannedGame, String> {
    let v: Value = serde_json::from_slice(json).map_err(|_| "not JSON".to_string())?;
    let o = v.as_object().ok_or("not an object")?;
    if truthy(o.get("isDeleted")) {
        return Err("removed from Hydra's library".into());
    }
    let title = text(o, "title").ok_or("no title")?;
    let native = match (text(o, "shop"), text(o, "objectId")) {
        (Some(shop), Some(obj)) => format!("{shop}:{obj}"),
        _ => key.to_string(),
    };
    let mut g = ScannedGame::new(Source::Hydra, native, title, true);
    let exe = text(o, "executablePath").map(PathBuf::from);
    let exe_ok = exe.as_ref().filter(|e| (through_hydra() || e.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe"))) && exe_exists(e));
    // a chosen program that is gone means the game was removed, whatever its download folder still holds
    if let (Some(e), None) = (&exe, exe_ok) {
        return Err(format!("executable missing: {}", e.display()));
    }
    match (exe_ok, download.filter(|d| kept(d))) {
        (Some(exe), _) => {
            g.install_dir = Some(exe.parent().filter(|p| !p.as_os_str().is_empty()).ok_or("executable without a folder")?.to_path_buf());
            g.exe_hint = exe.file_name().map(|n| n.to_string_lossy().into_owned());
        }
        (None, Some(dir)) => {
            // Hydra itself starts nothing before the user has picked the program there
            g.exe_hint = if through_hydra() || is_away(dir) { None } else { guess_exe(dir) };
            g.install_dir = Some(dir.to_path_buf());
        }
        (None, None) => {
            return Err(match &exe {
                Some(e) => format!("executable missing: {}", e.display()),
                None if download.is_some() => "no executable set, download folder missing".into(),
                None => "no executable set and no finished download".into(),
            })
        }
    }
    g.playtime_secs = o.get("playTimeInMilliseconds").and_then(Value::as_f64).filter(|x| *x > 0.0).map(|ms| (ms / 1000.0) as u64).unwrap_or(0);
    g.last_played = o.get("lastTimePlayed").and_then(parse_time);
    g.cover = local_picture(o, "Cover");
    g.hero = local_picture(o, "Hero");
    g.logo = local_picture(o, "Logo");
    g.icon = local_picture(o, "Icon");
    Ok(g)
}

/// Every game of the rows (sorted, one per id) and the `(title or key, why)` of the rows not taken.
fn games_from_rows(rows: &Rows) -> (Vec<ScannedGame>, Vec<(String, String)>) {
    // Hydra's download folder: `userPreferences.downloadsPath`, else the user's Downloads folder (Hydra's default)
    let prefs: Option<Value> = rows.prefs.as_ref().and_then(|p| serde_json::from_slice(p).ok());
    let default_dir = prefs
        .as_ref()
        .and_then(|p| p.get("downloadsPath")?.as_str().map(str::trim).filter(|s| !s.is_empty()).map(PathBuf::from))
        .or_else(|| std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(|h| PathBuf::from(h).join("Downloads")));
    let mut out = Vec::new();
    let mut dropped = Vec::new();
    for (k, v) in &rows.games {
        let dl = rows.downloads.iter().find(|(dk, _)| dk == k).and_then(|(_, d)| download_folder(d, default_dir.as_deref()));
        match classify_entry(k, v, dl.as_deref(), &|p: &Path| kept(p)) {
            Ok(g) => out.push(g),
            Err(why) => {
                let title = serde_json::from_slice::<Value>(v).ok().and_then(|x| x.get("title")?.as_str().map(str::to_string)).unwrap_or_else(|| k.clone());
                dropped.push((title, why));
            }
        }
    }
    out.sort_by_key(|g| g.title.to_lowercase());
    out.dedup_by(|a, b| a.native_id == b.native_id);
    (out, dropped)
}

/// Steam app id of a Hydra game bought/added through Hydra's Steam shop (`hydra:steam:<appid>`).
pub fn steam_appid(native_id: &str) -> Option<u32> {
    native_id.strip_prefix("steam:")?.parse::<u32>().ok().filter(|n| *n > 0)
}

impl LibrarySource for HydraSource {
    fn id(&self) -> Source {
        Source::Hydra
    }

    fn detect(&self) -> LauncherInfo {
        let exe = self.exe();
        LauncherInfo { installed: exe.is_some() || self.db_dir().is_some(), exe }
    }

    fn scan(&self) -> Result<Vec<ScannedGame>, SourceError> {
        for d in &self.dbs {
            report::path("database", &d.join("CURRENT"));
        }
        let dir = self.db_dir().ok_or(SourceError::NotInstalled)?;
        report::note(format!("reading: {}", dir.display()));
        let now = stamp(&dir).ok_or_else(|| SourceError::Io("Hydra's database folder is unreadable".into()))?;
        if let Ok(c) = self.cache.lock() {
            if let Some((s, games, dropped)) = c.as_ref() {
                if *s == now {
                    report::note("database unchanged since the last read");
                    report::read(games.len() + dropped.len());
                    for (t, why) in dropped {
                        report::dropped(t, why);
                    }
                    // the folders live outside the database: one deleted since is no longer a game
                    return Ok(games.iter().filter(|g| g.install_dir.as_ref().is_none_or(|d| kept(d))).cloned().collect());
                }
            }
        }
        self.reads.fetch_add(1, Ordering::SeqCst);
        let rows = read_games(&dir)?;
        report::read(rows.games.len());
        report::note(format!("downloads recorded: {}", rows.downloads.len()));
        let (out, dropped) = games_from_rows(&rows);
        for (t, why) in &dropped {
            report::dropped(t, why);
        }
        // a game that nobody could look at is read again when its drive is back
        if let Some(mut c) = self.cache.lock().ok().filter(|_| out.iter().all(in_reach)) {
            *c = Some((now, out.clone(), dropped));
        }
        Ok(out)
    }

    fn launch_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        let dir = game.install_dir.as_ref().ok_or_else(|| SourceError::Other("no folder".into()))?;
        // a finished download whose program Hydra does not know yet: Hydra itself asks the user which file to start
        let Some(name) = game.exe_hint.as_deref() else { return self.open_launcher_cmd() };
        if through_hydra() {
            let uri = run_link(game.native_id()).ok_or_else(|| SourceError::Unsupported(format!("bad Hydra id: {}", game.native_id())))?;
            return Ok(LaunchCmd::Uri { uri });
        }
        let exe = dir.join(name);
        Ok(LaunchCmd::Exe { exe: exe.to_string_lossy().into_owned(), args: vec![], cwd: Some(dir.to_string_lossy().into_owned()) })
    }

    fn install_cmd(&self, _game: &Game) -> Result<LaunchCmd, SourceError> {
        // Hydra's own download pages are never opened from here.
        Err(SourceError::Unsupported("Hydra games are not installed from Hex Launcher".into()))
    }

    fn open_launcher_cmd(&self) -> Result<LaunchCmd, SourceError> {
        if through_hydra() && self.db_dir().is_some() {
            // an AppImage may lie anywhere: its link is the one address. Any word but Hydra's own commands just shows the window
            return Ok(LaunchCmd::Uri { uri: "hydralauncher://open".into() });
        }
        let exe = self.exe().ok_or(SourceError::NotInstalled)?;
        Ok(LaunchCmd::exe(exe.to_string_lossy(), vec![]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_core::UserState;

    fn tmp(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("hex-hydra-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    /// A fixture database in Hydra's layout, written with the same crate (never a real Hydra folder).
    fn fixture(root: &Path, games: &[(&str, serde_json::Value)]) -> PathBuf {
        let dir = root.join("hydra-db");
        let mut db = DB::open(&dir, Options::default()).unwrap();
        for (k, v) in games {
            db.put(format!("!games!{k}").as_bytes(), v.to_string().as_bytes()).unwrap();
        }
        db.put(b"!downloads!steam:1", b"{\"x\":1}").unwrap();
        db.put(b"userPreferences", b"{}").unwrap();
        db.flush().unwrap();
        dir
    }

    fn exe_in(root: &Path, sub: &str) -> String {
        let d = root.join("games").join(sub);
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("game.exe");
        std::fs::write(&p, b"MZ").unwrap();
        p.to_string_lossy().into_owned()
    }

    fn files(dir: &Path) -> Vec<(String, u64, Option<SystemTime>)> {
        let mut v: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| {
                let m = e.metadata().unwrap();
                (e.file_name().to_string_lossy().into_owned(), m.len(), m.modified().ok())
            })
            .collect();
        v.sort();
        v
    }

    #[test]
    fn a_game_on_a_missing_drive_is_kept_and_read_again() {
        let Some(root) = hex_platform::drives::unused_root() else { return };
        let dir = tmp("far");
        let game = |exe: PathBuf| serde_json::json!({"title": "Hades", "shop": "steam", "objectId": "1", "executablePath": exe});
        let src = HydraSource::with_dirs(vec![fixture(&dir, &[("steam:1", game(root.join("Hades").join("Hades.exe")))])]);
        for reads in 1..=2 {
            let games = src.scan().unwrap();
            assert!(games.len() == 1 && games[0].install_dir == Some(root.join("Hades")), "{games:?}");
            assert_eq!(src.reads(), reads, "not from the cache: the drive may be back");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn reads_games_from_a_copy_and_leaves_the_original_alone() {
        let root = tmp("read");
        let hades = exe_in(&root, "hades");
        let gone = root.join("games").join("gone").join("g.exe").to_string_lossy().into_owned();
        let cover = root.join("cover.png");
        std::fs::write(&cover, b"png").unwrap();
        let dir = fixture(
            &root,
            &[
                (
                    "steam:1145360",
                    serde_json::json!({"title":"Hades","shop":"steam","objectId":"1145360","executablePath":hades,"playTimeInMilliseconds":7_200_000,"lastTimePlayed":"2025-03-04T12:00:00.000Z","isDeleted":false,"customCoverImageUrl":format!("local:{}", cover.display())}),
                ),
                ("steam:2", serde_json::json!({"title":"Removed","shop":"steam","objectId":"2","executablePath":exe_in(&root, "r"),"isDeleted":true})),
                ("steam:3", serde_json::json!({"title":"Downloading only","shop":"steam","objectId":"3","executablePath":null})),
                ("steam:4", serde_json::json!({"title":"Moved away","shop":"steam","objectId":"4","executablePath":gone})),
                (
                    "epic:abc",
                    serde_json::json!({"title":"Epic Thing","shop":"epic","objectId":"abc","executablePath":exe_in(&root, "e"),"playTimeInMilliseconds":1500}),
                ),
            ],
        );
        let before = files(&dir);
        let src = HydraSource::with_dirs(vec![dir.clone()]);
        assert!(src.detect().installed);
        let games = src.scan().unwrap();
        assert_eq!(files(&dir), before, "the original database was not touched");
        assert_eq!(games.len(), 2, "{games:?}");
        let epic = &games[0];
        assert_eq!((epic.title.as_str(), epic.id().as_str(), epic.playtime_secs), ("Epic Thing", "hydra:epic:abc", 1));
        let h = &games[1];
        assert_eq!(h.id(), "hydra:steam:1145360");
        assert_eq!((h.playtime_secs, h.last_played), (7200, Some(1_741_089_600)));
        assert_eq!(h.cover.as_deref(), Some(cover.as_path()));
        assert!(h.installed && h.exe_hint.as_deref() == Some("game.exe"));
        assert_eq!(h.install_dir.as_deref(), Some(root.join("games").join("hades").as_path()));
        // launching = the exe itself, in its own folder
        let g = Game::merge(h.clone(), &UserState::default());
        match src.launch_cmd(&g).unwrap() {
            LaunchCmd::Uri { uri } if through_hydra() => assert!(uri.starts_with("hydralauncher://run?shop=")),
            LaunchCmd::Exe { exe, cwd, args } if !through_hydra() => {
                assert!(exe.ends_with("game.exe") && args.is_empty());
                assert_eq!(cwd.as_deref(), Some(root.join("games").join("hades").to_string_lossy().as_ref()));
            }
            other => panic!("{other:?}"),
        }
        assert!(src.install_cmd(&g).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_link_carries_one_game_and_nothing_else() {
        assert_eq!(run_link("steam:1145360").as_deref(), Some("hydralauncher://run?shop=steam&objectId=1145360"));
        assert_eq!(run_link("custom:a b&shop=x").as_deref(), Some("hydralauncher://run?shop=custom&objectId=a%20b%26shop%3Dx"));
        assert!(run_link("steam:").is_none() && run_link("nothing").is_none());
    }

    #[test]
    fn works_while_hydra_has_the_database_open() {
        let root = tmp("locked");
        let exe = exe_in(&root, "a");
        let dir = root.join("hydra-db");
        // Hydra running: the database stays open (and locked) in this "other process"
        let mut live = DB::open(&dir, Options::default()).unwrap();
        live.put(b"!games!steam:7", serde_json::json!({"title":"Live","shop":"steam","objectId":"7","executablePath":exe}).to_string().as_bytes()).unwrap();
        live.flush().unwrap();
        let src = HydraSource::with_dirs(vec![dir]);
        let games = src.scan().unwrap();
        assert_eq!(games.iter().map(|g| g.title.as_str()).collect::<Vec<_>>(), vec!["Live"]);
        drop(live);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn unchanged_folder_is_not_read_again_and_a_change_is_seen() {
        let root = tmp("cache");
        let dir = fixture(&root, &[("steam:1", serde_json::json!({"title":"One","shop":"steam","objectId":"1","executablePath":exe_in(&root, "one")}))]);
        let src = HydraSource::with_dirs(vec![dir.clone()]);
        assert_eq!(src.scan().unwrap().len(), 1);
        assert_eq!(src.scan().unwrap().len(), 1);
        assert_eq!(src.reads(), 1, "second scan came from the cache");
        {
            let mut db = DB::open(&dir, Options::default()).unwrap();
            let two = serde_json::json!({"title":"Two","shop":"steam","objectId":"2","executablePath":exe_in(&root, "two")});
            db.put(b"!games!steam:2", two.to_string().as_bytes()).unwrap();
            db.flush().unwrap();
        }
        assert_eq!(src.scan().unwrap().len(), 2);
        assert_eq!(src.reads(), 2);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn no_database_means_not_installed_and_nothing_to_show() {
        let root = tmp("none");
        let src = HydraSource::with_dirs(vec![root.join("hydra-db")]);
        assert!(!src.detect().installed);
        assert_eq!(src.scan(), Err(SourceError::NotInstalled));
        assert!(src.open_launcher_cmd().is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_most_recently_changed_database_wins() {
        let (a, b) = (tmp("win-a"), tmp("win-b"));
        let da = fixture(&a, &[]);
        std::thread::sleep(std::time::Duration::from_millis(30));
        let db = fixture(&b, &[]);
        assert_eq!(HydraSource::with_dirs(vec![da, db.clone()]).db_dir(), Some(db));
        let _ = std::fs::remove_dir_all(&a);
        let _ = std::fs::remove_dir_all(&b);
    }

    #[test]
    fn entry_parsing_edge_cases() {
        let ok = |_: &Path| true;
        let entry = |key: &str, json: &[u8]| classify_entry(key, json, None, &ok).ok();
        assert!(entry("k", b"not json").is_none());
        let exe = if cfg!(windows) { r"C:\\a\\b.exe" } else { "/a/b.exe" };
        assert!(entry("k", format!(r#"{{"title":"","executablePath":"{exe}"}}"#).as_bytes()).is_none());
        let g = entry("steam:9", format!(r#"{{"title":"T","executablePath":"{exe}","lastTimePlayed":1700000000000}}"#).as_bytes()).unwrap();
        assert_eq!((g.native_id.as_str(), g.last_played), ("steam:9", Some(1_700_000_000)));
        assert_eq!(parse_time(&serde_json::json!("1970-01-02T00:00:01Z")), Some(86_401));
        assert_eq!(parse_time(&serde_json::json!("nonsense")), None);
        assert_eq!(parse_time(&serde_json::json!(null)), None);
        assert_eq!(steam_appid("steam:1145360"), Some(1145360));
        assert_eq!(steam_appid("epic:abc"), None);
    }

    #[test]
    fn a_finished_download_without_an_executable_is_installed() {
        let root = tmp("dl");
        let downloads = root.join("Загрузки");
        std::fs::create_dir_all(downloads.join("Hollow Knight")).unwrap();
        std::fs::write(downloads.join("Hollow Knight").join("hollow_knight.exe"), b"MZ").unwrap();
        std::fs::write(downloads.join("Hollow Knight").join("unins000.exe"), b"MZ").unwrap();
        std::fs::create_dir_all(downloads.join("Celeste")).unwrap();
        let dir = fixture(
            &root,
            &[
                ("steam:367520", serde_json::json!({"title":"Hollow Knight","shop":"steam","objectId":"367520","executablePath":null})),
                ("steam:504230", serde_json::json!({"title":"Celeste","shop":"steam","objectId":"504230"})),
                ("steam:9", serde_json::json!({"title":"Still downloading","shop":"steam","objectId":"9"})),
                ("steam:10", serde_json::json!({"title":"Nothing","shop":"steam","objectId":"10"})),
                (
                    "steam:11",
                    serde_json::json!({"title":"Uninstalled","shop":"steam","objectId":"11","executablePath":root.join("gone").join("g.exe").to_string_lossy()}),
                ),
            ],
        );
        {
            let mut db = DB::open(&dir, Options::default()).unwrap();
            let dl = |folder: &str, path: Option<&Path>, status: &str| {
                let mut v = serde_json::json!({"folderName": folder, "status": status, "progress": 1});
                if let Some(p) = path {
                    v["downloadPath"] = serde_json::json!(p.to_string_lossy());
                }
                v.to_string()
            };
            db.put(b"!downloads!steam:367520", dl("Hollow Knight", Some(&downloads), "complete").as_bytes()).unwrap();
            // no downloadPath on the record: Hydra's download folder from its preferences
            db.put(b"!downloads!steam:504230", dl("Celeste", None, "seeding").as_bytes()).unwrap();
            db.put(
                b"!downloads!steam:9",
                serde_json::json!({"folderName":"Celeste","downloadPath":downloads.to_string_lossy(),"status":"active","progress":0.4}).to_string().as_bytes(),
            )
            .unwrap();
            db.put(b"!downloads!steam:11", dl("Hollow Knight", Some(&downloads), "complete").as_bytes()).unwrap();
            db.put(b"userPreferences", serde_json::json!({"downloadsPath": downloads.to_string_lossy()}).to_string().as_bytes()).unwrap();
            db.flush().unwrap();
        }
        let src = HydraSource::with_dirs(vec![dir]);
        crate::report::begin();
        let games = src.scan().unwrap();
        let names: Vec<&str> = games.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(names, ["Celeste", "Hollow Knight"], "{games:?}");
        let hk = &games[1];
        let program = if through_hydra() { None } else { Some("hollow_knight.exe") };
        assert_eq!(hk.exe_hint.as_deref(), program, "the one game program, not the uninstaller; elsewhere Hydra picks it");
        assert_eq!(hk.install_dir.as_deref(), Some(downloads.join("Hollow Knight").as_path()));
        // no program known: starting it opens Hydra (not installed in this test: an error, never a guess)
        let celeste = Game::merge(games[0].clone(), &UserState::default());
        assert!(games[0].exe_hint.is_none());
        match src.launch_cmd(&celeste) {
            Ok(LaunchCmd::Uri { uri }) if through_hydra() => assert_eq!(uri, "hydralauncher://open"),
            r => assert!(r.is_err(), "{r:?}"),
        }
        crate::report::finish(Source::Hydra, &LauncherInfo::default(), &Ok(games));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn only_the_launcher_counts_as_hydra() {
        assert!(is_hydra_entry("Hydra", None, "site.hydralauncher.hydra"));
        assert!(is_hydra_entry("Hydra Launcher", None, "x"));
        assert!(!is_hydra_entry("Hydra", Some("Someone"), "{1234}"));
        assert!(!is_hydra_entry("Hydra Dancer", None, "hydra"));
    }
}
