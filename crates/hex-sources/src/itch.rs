//! itch.io app adapter (Windows, macOS, Linux: the same layout everywhere). The app's own database `<config>/itch/db/butler.db`
//! (SQLite) lists what is installed: `caves` (one per installed upload), `games` (titles, covers) and `install_locations`.
//! Launch by `itch://caves/<cave>/launch`, install by `itch://install?game_id=<id>`: the app then does its own checks, updates
//! and play-time count. Table and link names: the app's and butler's sources (MIT), read for facts only.

use crate::reg;
use crate::report;
use crate::sqlite::{Db, Value};
use crate::util::{exe_from_command, is_away, kept, there, unix_config_dir, unix_home, unix_seconds, win_path};
use hex_core::{Game, LaunchCmd, LauncherInfo, LibrarySource, ScannedGame, Source, SourceError};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Clone)]
pub struct ItchSource {
    /// `<profile>/itch/library.json`: what Hex itself installed with butler and what the signed-in account owns.
    hex: Option<PathBuf>,
}

impl ItchSource {
    pub fn with_hex_library(p: PathBuf) -> ItchSource {
        ItchSource { hex: Some(p) }
    }
    fn hex(&self) -> HexLibrary {
        self.hex.as_deref().and_then(|p| usable("itch/library.json (Hex's own)", p)).unwrap_or_default()
    }
}

/// A JSON file that is there and cannot be used is a problem; one that was never written is not.
fn usable<T: serde::de::DeserializeOwned>(what: &str, p: &Path) -> Option<T> {
    match crate::util::read_text(p) {
        Ok(t) => serde_json::from_str(&t).map_err(|_| report::problem(what, "unknown format")).ok(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => {
            report::unreadable(what, &e);
            None
        }
    }
}

/// Hex's own itch.io library, written by `hex-downloads::butler`. It has nothing to do with the itch app's database. No tokens.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HexLibrary {
    /// Signed in: butler can start games (it needs an account for that).
    pub signed_in: bool,
    pub butler: Option<PathBuf>,
    pub db: Option<PathBuf>,
    pub owned: Vec<HexOwned>,
    pub caves: Vec<HexCave>,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HexOwned {
    pub game_id: i64,
    pub title: String,
    pub cover: Option<String>,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HexCave {
    pub id: String,
    pub game_id: i64,
    pub title: String,
    pub cover: Option<String>,
    pub dir: PathBuf,
    pub size: Option<u64>,
    pub secs: u64,
    pub touched: Option<i64>,
    /// The program butler would start. `None` with `looked`: nothing Hex can start (a game for the browser).
    pub exe: Option<PathBuf>,
    pub looked: bool,
}

impl HexLibrary {
    pub fn read(p: &Path) -> HexLibrary {
        std::fs::read(p).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    pub fn cave(&self, game_id: &str) -> Option<&HexCave> {
        self.caves.iter().find(|c| c.game_id.to_string() == game_id && there(&c.dir))
    }
    pub fn covers(&self) -> BTreeMap<String, String> {
        let owned = self.owned.iter().map(|o| (o.game_id, &o.cover));
        owned.chain(self.caves.iter().map(|c| (c.game_id, &c.cover))).filter_map(|(id, u)| Some((id.to_string(), u.clone()?))).collect()
    }
    /// Through butler (`butler launch`: installs what the game needs first, counts the time), or directly without an account.
    pub fn launch(&self, c: &HexCave) -> Option<LaunchCmd> {
        let s = |p: &Path| p.to_string_lossy().into_owned();
        if c.looked && c.exe.is_none() {
            return None;
        }
        if let (true, Some(b), Some(db)) = (self.signed_in, &self.butler, &self.db) {
            let prereqs = db.with_file_name("prereqs");
            let args = ["--json", "--dbpath", &s(db), "launch", "--cave", &c.id, "--prereqs-dir", &s(&prereqs)].map(String::from).to_vec();
            return Some(LaunchCmd::exe(s(b), args));
        }
        self.direct(c)
    }
    pub fn direct(&self, c: &HexCave) -> Option<LaunchCmd> {
        let exe = c.exe.as_deref().filter(|e| e.starts_with(&c.dir))?;
        let cwd = exe.parent().map(|p| p.to_string_lossy().into_owned());
        Some(LaunchCmd::Exe { exe: exe.to_string_lossy().into_owned(), args: vec![], cwd })
    }
    /// Is this the command `launch` made with butler?
    pub fn is_butler(&self, cmd: &LaunchCmd) -> bool {
        matches!((cmd, &self.butler), (LaunchCmd::Exe { exe, .. }, Some(b)) if Path::new(exe) == b)
    }
}

/// Every game once: Hex's own copy goes before the itch app's copy of the same game, an owned game shows only when it is not installed.
fn merge(app: Vec<ScannedGame>, hex: &HexLibrary, dir_exists: impl Fn(&Path) -> bool) -> Vec<ScannedGame> {
    let caves = hex.caves.iter().map(|c| Cave {
        id: c.id.clone(),
        game_id: c.game_id,
        title: c.title.clone(),
        kind: String::new(),
        dir: c.dir.clone(),
        size: c.size,
        secs: c.secs,
        touched: c.touched,
    });
    let mut out = games(caves.collect(), dir_exists);
    for g in app {
        if out.iter().all(|x| x.native_id != g.native_id) {
            out.push(g);
        }
    }
    for o in &hex.owned {
        let id = o.game_id.to_string();
        if out.iter().all(|x| x.native_id != id) {
            out.push(ScannedGame::new(Source::Itch, id, o.title.clone(), false));
        }
    }
    out.sort_by_key(|g| g.title.to_lowercase());
    out
}

/// One installed upload of a game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cave {
    pub id: String,
    pub game_id: i64,
    pub title: String,
    /// `game`, `tool`, `assets`, `comic`, `soundtrack`, ... (empty when the app does not know the page).
    pub kind: String,
    pub dir: PathBuf,
    pub size: Option<u64>,
    pub secs: u64,
    pub touched: Option<i64>,
}

fn db_files() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if cfg!(windows) {
        roots.extend(std::env::var_os("APPDATA").map(PathBuf::from));
    } else {
        roots.extend(unix_config_dir());
        if cfg!(target_os = "linux") {
            roots.extend(unix_home().map(|h| h.join(".var/app/io.itch.itch/config")));
        }
    }
    roots.into_iter().map(|r| r.join("itch").join("db").join("butler.db")).collect()
}

/// `<base>\app-<current>\itch.exe`, the version named by itch's `state.json`.
fn exe_in(base: &Path) -> Option<PathBuf> {
    const FILE: &str = "state.json (the itch app)";
    let state: serde_json::Value = usable(FILE, &base.join("state.json"))?;
    let Some(v) = state["current"].as_str().filter(|v| !v.contains(['/', '\\'])) else {
        report::problem(FILE, "unknown format");
        return None;
    };
    // empty: set up and never finished, or taken away again
    if v.is_empty() {
        return None;
    }
    Some(base.join(format!("app-{v}")).join("itch.exe")).filter(|p| p.is_file())
}

fn client() -> Option<PathBuf> {
    if cfg!(windows) {
        let base = std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("itch"));
        return base.as_deref().and_then(exe_in).or_else(|| reg::protocol_command("itch").and_then(|c| exe_from_command(&c)).filter(|p| p.is_file()));
    }
    let home = unix_home()?;
    let all = if cfg!(target_os = "macos") {
        vec![home.join("Applications/itch.app"), PathBuf::from("/Applications/itch.app")]
    } else {
        vec![home.join(".itch/itch-setup"), home.join(".var/app/io.itch.itch"), PathBuf::from("/usr/bin/itch")]
    };
    all.into_iter().find(|p| p.exists())
}

/// Every installed upload in the database.
pub fn read_caves(db: &Db) -> Result<Vec<Cave>, SourceError> {
    let mut games: BTreeMap<i64, (String, String)> = BTreeMap::new();
    for r in db.table("games", &["id", "title", "classification"])? {
        if let (Some(id), Some(title)) = (r[0].int(), r[1].text()) {
            games.insert(id, (title, r[2].text().unwrap_or_default()));
        }
    }
    let places: BTreeMap<String, String> = db.table("install_locations", &["id", "path"])?.iter().filter_map(|r| Some((r[0].text()?, r[1].text()?))).collect();
    let cols = [
        "id",
        "game_id",
        "install_location_id",
        "install_folder_name",
        "custom_install_folder",
        "installed_size",
        "seconds_run",
        "local_seconds_run",
        "last_touched_at",
        "local_last_run_at",
    ];
    let mut out = Vec::new();
    for r in db.table("caves", &cols)? {
        report::read(1);
        let (Some(id), Some(game_id)) = (r[0].text(), r[1].int()) else { continue };
        let Some((title, kind)) = games.get(&game_id).cloned() else {
            report::dropped(&format!("itch game {game_id}"), "no title in the database");
            continue;
        };
        let dir = match r[4].text() {
            Some(custom) => win_path(&custom),
            None => match (r[2].text().and_then(|l| places.get(&l)), r[3].text()) {
                (Some(place), Some(folder)) => win_path(place).join(folder),
                _ => {
                    report::dropped(&title, "no install folder");
                    continue;
                }
            },
        };
        let n = |v: &Value| v.int().and_then(|n| u64::try_from(n).ok()).unwrap_or(0);
        let when = |v: &Value| v.text().and_then(|t| unix_seconds(&t));
        let secs = n(&r[6]).max(n(&r[7]));
        // `last_touched_at` is also set by an install, so without any play time it is no "last played"
        let touched = when(&r[9]).max(when(&r[8]).filter(|_| secs > 0));
        out.push(Cave { id, game_id, title, kind, dir, size: Some(n(&r[5])).filter(|s| *s > 0), secs, touched });
    }
    Ok(out)
}

/// One entry per game: its caves in existing folders, the one played last first.
fn playable(mut caves: Vec<Cave>, dir_exists: impl Fn(&Path) -> bool) -> Vec<Cave> {
    caves.retain(|c| {
        if !matches!(c.kind.as_str(), "" | "game") {
            report::dropped(&c.title, &format!("not a game: {}", c.kind));
            return false;
        }
        if !dir_exists(&c.dir) {
            report::dropped(&c.title, &format!("folder missing: {}", c.dir.display()));
            return false;
        }
        true
    });
    let away: BTreeMap<PathBuf, bool> = caves.iter().map(|c| (c.dir.clone(), is_away(&c.dir))).collect();
    caves.sort_by(|a, b| a.game_id.cmp(&b.game_id).then(away[&a.dir].cmp(&away[&b.dir])).then(b.touched.cmp(&a.touched)).then(a.id.cmp(&b.id)));
    caves
}

/// Installed games: several uploads of one page (game and demo) are one game, their play time added up.
pub fn games(caves: Vec<Cave>, dir_exists: impl Fn(&Path) -> bool) -> Vec<ScannedGame> {
    let mut out: Vec<ScannedGame> = Vec::new();
    for c in playable(caves, dir_exists) {
        let id = c.game_id.to_string();
        if let Some(g) = out.last_mut().filter(|g| g.native_id == id) {
            g.playtime_secs = g.playtime_secs.saturating_add(c.secs);
            continue;
        }
        let mut g = ScannedGame::new(Source::Itch, id, c.title, true);
        g.install_dir = Some(c.dir);
        g.size_bytes = c.size;
        g.playtime_secs = c.secs;
        g.last_played = c.touched;
        out.push(g);
    }
    out.sort_by_key(|g| g.title.to_lowercase());
    out
}

fn launch_uri(cave: &str) -> Option<String> {
    (!cave.is_empty() && cave.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')).then(|| format!("itch://caves/{cave}/launch"))
}

fn open_db() -> Option<Result<Db, SourceError>> {
    db_files().into_iter().find(|p| p.is_file()).map(|p| Db::open(&p))
}

/// Cover picture URLs of the installed games by native id, as the itch app itself shows them (the still one for an animated cover).
pub fn cover_urls() -> BTreeMap<String, String> {
    let Some(Ok(db)) = open_db() else { return BTreeMap::new() };
    covers_of(&db)
}

fn covers_of(db: &Db) -> BTreeMap<String, String> {
    let installed: Vec<i64> = db.table("caves", &["game_id"]).unwrap_or_default().iter().filter_map(|r| r[0].int()).collect();
    let rows = db.table("games", &["id", "still_cover_url", "cover_url"]).unwrap_or_default();
    rows.iter()
        .filter(|r| r[0].int().is_some_and(|i| installed.contains(&i)))
        .filter_map(|r| Some((r[0].text()?, r[1].text().or_else(|| r[2].text())?)))
        .collect()
}

impl LibrarySource for ItchSource {
    fn id(&self) -> Source {
        Source::Itch
    }
    fn detect(&self) -> LauncherInfo {
        let exe = client();
        let hex = self.hex();
        LauncherInfo { installed: exe.is_some() || hex.signed_in || !hex.caves.is_empty(), exe }
    }
    fn scan(&self) -> Result<Vec<ScannedGame>, SourceError> {
        let hex = self.hex();
        match self.scan_app() {
            Ok(v) => Ok(merge(v, &hex, kept)),
            Err(e) if !hex.caves.is_empty() => {
                report::problem("butler.db (the itch app)", e.to_string());
                Ok(merge(Vec::new(), &hex, kept))
            }
            Err(e) => Err(e),
        }
    }
    fn launch_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        let hex = self.hex();
        if let Some(c) = hex.cave(game.native_id()) {
            return hex.launch(c).ok_or_else(|| SourceError::Unsupported("this itch.io game has no program to start".into()));
        }
        let db = open_db().ok_or(SourceError::NotInstalled)??;
        playable(read_caves(&db)?, there)
            .iter()
            .find(|c| c.game_id.to_string() == game.native_id())
            .and_then(|c| launch_uri(&c.id))
            .map(LaunchCmd::uri)
            .ok_or_else(|| SourceError::Unsupported(format!("{} is not installed in the itch app", game.id)))
    }
    fn install_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        let id: u64 = game.native_id().parse().map_err(|_| SourceError::Unsupported(format!("bad itch id: {}", game.id)))?;
        Ok(LaunchCmd::uri(format!("itch://install?game_id={id}")))
    }
    fn open_launcher_cmd(&self) -> Result<LaunchCmd, SourceError> {
        let exe = client().ok_or(SourceError::NotInstalled)?;
        // an app bundle or a Flatpak folder is no program to start: the link opens the app there
        Ok(if cfg!(windows) { LaunchCmd::exe(exe.to_string_lossy(), vec![]) } else { LaunchCmd::uri("itch://library") })
    }
}

impl ItchSource {
    /// The itch app's own database. Read only.
    fn scan_app(&self) -> Result<Vec<ScannedGame>, SourceError> {
        let mut found = false;
        for p in db_files() {
            found |= report::path("database", &p);
        }
        if !found {
            if client().is_some() {
                report::problem("butler.db (the itch app)", "missing");
            }
            return Ok(Vec::new());
        }
        if client().is_none() {
            report::note("the itch app is not installed any more: its games are left out");
            return Ok(Vec::new());
        }
        let Some(db) = open_db() else { return Ok(Vec::new()) };
        Ok(games(read_caves(&db?)?, kept))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_of_the_app_and_of_hex_that_cannot_be_used() {
        let d = std::env::temp_dir().join(format!("hex-itch-json-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let hex = ItchSource::with_hex_library(d.join("library.json"));
        let told = || report::problems_of(|| drop((hex.hex(), exe_in(&d))));
        assert!(told().is_empty(), "never used");
        std::fs::write(d.join("library.json"), r#"{"signedIn":true}"#).unwrap();
        std::fs::write(d.join("state.json"), r#"{"current":""}"#).unwrap();
        assert!(told().is_empty() && hex.hex().signed_in);
        std::fs::write(d.join("library.json"), "{").unwrap();
        std::fs::write(d.join("state.json"), r#"{"version":2}"#).unwrap();
        assert_eq!(told(), ["itch/library.json (Hex's own): unknown format", "state.json (the itch app): unknown format"]);
        std::fs::remove_dir_all(&d).unwrap();
    }

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join(name)
    }

    /// `itch-butler.db` + `-wal`: taken from an open database, so the last cave and a title change are only in the log.
    #[test]
    fn reads_the_database_of_a_running_app() {
        let db = Db::open(&fixture("itch-butler.db")).unwrap();
        let all = games(read_caves(&db).unwrap(), |p| !p.to_string_lossy().contains("gone"));
        let titles: Vec<&str> = all.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(titles, ["Late Install", "Moss Garden (renamed)"], "{all:?}");
        let g = &all[1];
        assert_eq!((g.id().as_str(), g.size_bytes, g.playtime_secs), ("itch:1001", Some(52_428_800), 3600 + 120));
        assert_eq!(g.last_played, Some(1_796_126_400));
        assert_eq!(g.install_dir, Some(win_path("D:/Games/itch").join("moss-garden")));
        assert_eq!(all[0].install_dir, Some(win_path("E:/Elsewhere/late")), "a custom folder wins");
        assert_eq!(all[0].last_played, None, "installed, never played");
        let c = covers_of(&db);
        assert_eq!(c["1001"], "https://img.itch.zone/still.png");
        assert_eq!(c["1004"], "https://img.itch.zone/late.png");
        assert!(!c.contains_key("1005"), "not installed");
    }

    #[test]
    fn each_game_once_and_the_copy_of_hex_first() {
        let cave =
            |id: i64| HexCave { id: format!("c-{id}"), game_id: id, title: format!("G{id}"), dir: PathBuf::from(format!("D:/g/{id}")), ..Default::default() };
        let own = |id: i64| HexOwned { game_id: id, title: format!("G{id}"), cover: Some("https://img.itch.zone/x.png".into()) };
        let hex = HexLibrary { signed_in: true, caves: vec![cave(1)], owned: vec![own(1), own(2), own(3)], ..Default::default() };
        let mut app = ScannedGame::new(Source::Itch, "1", "G1", true);
        app.install_dir = Some("E:/app/1".into());
        let v = merge(vec![app, ScannedGame::new(Source::Itch, "2", "G2", true)], &hex, |_| true);
        let short: Vec<_> = v.iter().map(|g| (g.native_id.as_str(), g.installed)).collect();
        assert_eq!(short, [("1", true), ("2", true), ("3", false)]);
        assert_eq!(v[0].install_dir, Some(PathBuf::from("D:/g/1")));
        assert_eq!(hex.covers().len(), 3);
    }

    #[test]
    fn a_game_on_a_missing_drive_is_kept_but_one_that_is_here_goes_first() {
        let Some(root) = hex_platform::drives::unused_root() else { return };
        let here = std::env::temp_dir();
        let cave = |id: i64, dir: PathBuf| HexCave { id: format!("c-{id}"), game_id: id, title: format!("G{id}"), dir, ..Default::default() };
        let gone = here.join("hex-no-such-folder");
        let hex = HexLibrary { caves: vec![cave(1, root.join("1")), cave(2, root.join("2")), cave(2, here.clone()), cave(3, gone)], ..Default::default() };
        let got: Vec<_> = merge(Vec::new(), &hex, kept).into_iter().map(|g| (g.native_id, g.install_dir)).collect();
        assert_eq!(got, [("1".to_string(), Some(root.join("1"))), ("2".to_string(), Some(here))]);
        assert!(hex.cave("1").is_none(), "nothing to start");
    }

    #[test]
    fn hex_copies_start_through_butler_or_directly() {
        let mut c = HexCave { id: "ab-1".into(), game_id: 1, dir: "D:/g/1".into(), exe: Some("D:/g/1/x.exe".into()), looked: true, ..Default::default() };
        let mut hex = HexLibrary { signed_in: true, butler: Some("D:/t/butler.exe".into()), db: Some("D:/p/itch/butler.db".into()), ..Default::default() };
        let cmd = hex.launch(&c).unwrap();
        assert!(hex.is_butler(&cmd));
        assert!(matches!(&cmd, LaunchCmd::Exe { args, .. } if args[3..6] == ["launch", "--cave", "ab-1"]), "{cmd:?}");
        hex.signed_in = false;
        assert!(matches!(hex.launch(&c).unwrap(), LaunchCmd::Exe { exe, .. } if exe == "D:/g/1/x.exe"));
        c.exe = Some("D:/other/x.exe".into());
        assert_eq!(hex.launch(&c), None, "only a program of the game's own folder");
        c.exe = None;
        hex.signed_in = true;
        assert_eq!(hex.launch(&c), None, "a browser game");
    }

    #[test]
    fn launch_links() {
        assert_eq!(launch_uri("0b7e-11").as_deref(), Some("itch://caves/0b7e-11/launch"));
        assert_eq!(launch_uri("a/../b"), None);
        assert_eq!(launch_uri(""), None);
    }
}
