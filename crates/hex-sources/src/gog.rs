//! GOG adapter (best effort): installed games from `HKLM\SOFTWARE\WOW6432Node\GOG.com\Games\<gameId>`.
//! Play time comes from GOG Galaxy's own database, `%ProgramData%\GOG.com\Galaxy\storage\galaxy-2.0.db`: its tables `GameTimes`
//! (`releaseKey` = `gog_<product id>`, `minutesInGame`) and `LastPlayedDates` only, as the community's export scripts read them.

use crate::reg::{self, Hive};
use crate::report;
use crate::sqlite::Db;
use crate::util::{exe_from_command, kept, split_args, unix_seconds, win_path};
use hex_core::{Game, LaunchCmd, LauncherInfo, LibrarySource, ScannedGame, Source, SourceError};
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

const GAMES_KEYS: [&str; 2] = [r"SOFTWARE\WOW6432Node\GOG.com\Games", r"SOFTWARE\GOG.com\Games"];

#[derive(Debug, Default, Clone)]
pub struct GogSource;

/// Galaxy's process on Windows.
pub const GALAXY: &str = "GalaxyClient.exe";

impl GogSource {
    pub fn new() -> Self {
        Self
    }

    fn read(id: &str) -> Option<Entry> {
        read_with(id, &|key, name| reg::string(Hive::Lm, key, name))
    }

    /// GOG Galaxy itself is on this PC, so its `goggalaxy://` links work.
    pub fn galaxy_installed() -> bool {
        Self::galaxy_exe().is_some()
    }

    /// Galaxy starts an installed game (Windows only: elsewhere its command line is not known).
    pub fn galaxy_start(id: &str, dir: &Path) -> Option<LaunchCmd> {
        let args = start_args(id, dir)?;
        Self::galaxy_exe().map(|exe| LaunchCmd::exe(exe.to_string_lossy(), args))
    }

    /// The game's page in Galaxy.
    pub fn page_cmd(id: &str) -> Option<LaunchCmd> {
        Self::is_id(id).then(|| LaunchCmd::uri(format!("goggalaxy://openGameView/{id}")))
    }

    /// The game's own uninstaller (Inno Setup, both Galaxy and the offline installers put it there), started the way Explorer does,
    /// so Windows asks for the rights it needs. It asks the user itself.
    pub fn uninstall_cmd(id: &str) -> Option<LaunchCmd> {
        let exe = uninstaller(&Self::read(id)?)?;
        Some(hex_platform::packages::shell_cmd(exe.to_string_lossy()))
    }

    /// A product id as GOG gives them out; nothing else reaches a command line or a link.
    fn is_id(id: &str) -> bool {
        (1..=20).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit())
    }

    fn galaxy_exe() -> Option<PathBuf> {
        let from_reg = [r"SOFTWARE\WOW6432Node\GOG.com\GalaxyClient\paths", r"SOFTWARE\GOG.com\GalaxyClient\paths"]
            .iter()
            .find_map(|k| reg::string(Hive::Lm, k, "client"))
            .map(|d| win_path(&d).join("GalaxyClient.exe"));
        let from_handler = reg::protocol_command("goggalaxy").and_then(|c| exe_from_command(&c));
        let default = crate::util::program_files_x86().map(|p| p.join("GOG Galaxy").join("GalaxyClient.exe"));
        from_reg.into_iter().chain(from_handler).chain(default).find(|p| p.is_file())
    }
}

/// Galaxy's install dialog for one product, as Playnite's GOG plugin and Galaxy's own desktop icons call it (the icons with `runGame`).
/// GOG documents neither.
fn install_args(id: &str) -> Vec<String> {
    vec![format!("/gameId={id}"), "/command=installGame".into()]
}

/// Like a desktop icon Galaxy makes. `/launchViaAutostart`: a Galaxy that has to start stays in the tray.
fn start_args(id: &str, dir: &Path) -> Option<Vec<String>> {
    let dir = dir.to_str()?.trim_end_matches(['\\', '/']);
    (GogSource::is_id(id) && !dir.is_empty() && !dir.contains(['"', '\n']))
        .then(|| vec!["/launchViaAutostart".into(), format!("/gameId={id}"), "/command=runGame".into(), format!("/path={dir}")])
}

/// Product id -> (seconds played, last played).
pub type Times = BTreeMap<String, (u64, Option<i64>)>;

/// Galaxy writes its database all the time and it can be large: while it changes, it is read again at most this often.
const REREAD: Duration = Duration::from_secs(10 * 60);

fn galaxy_db() -> Option<PathBuf> {
    if cfg!(windows) {
        let root = std::env::var_os("ProgramData").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
        Some(root.join(r"GOG.com\Galaxy\storage\galaxy-2.0.db"))
    } else if cfg!(target_os = "macos") {
        Some(PathBuf::from("/Users/Shared/GOG.com/Galaxy/Storage/galaxy-2.0.db"))
    } else {
        None
    }
}

/// Play time Galaxy counted, empty without Galaxy. Reads the file only when it changed; a failed read keeps the last answer.
pub fn galaxy_times() -> Arc<Times> {
    // with what could not be read: every report names it, not only the one of the scan that read the file
    type Seen = (Vec<Option<(SystemTime, u64)>>, Instant, Arc<Times>, Option<Unread>);
    let told = |t: &Arc<Times>, bad: &Option<Unread>| {
        if let Some((what, why)) = bad {
            report::problem(what, why);
        }
        t.clone()
    };
    static SEEN: Mutex<Option<Seen>> = Mutex::new(None);
    let Some(p) = galaxy_db().filter(|p| p.is_file()) else { return Default::default() };
    let stamp = |p: &Path| std::fs::metadata(p).ok().and_then(|m| Some((m.modified().ok()?, m.len())));
    let now = vec![stamp(&p), stamp(&p.with_extension("db-wal"))];
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((was, at, t, bad)) = seen.as_ref() {
        if *was == now || at.elapsed() < REREAD {
            return told(t, bad);
        }
    }
    let old = seen.take().map(|s| s.2).unwrap_or_default();
    let (t, bad) = match Db::open(&p).and_then(|db| read_times(&db)) {
        Ok((t, bad)) => (Arc::new(t), bad),
        Err(e) => (old, Some(("galaxy-2.0.db (play time)", e.to_string()))),
    };
    let answer = told(&t, &bad);
    *seen = Some((now, Instant::now(), t, bad));
    answer
}

/// What could not be read, and why.
type Unread = (&'static str, String);

/// Times of GOG's own games: Galaxy also keeps those of connected stores, which are other clients' counts. A PC with several GOG
/// accounts has a row for each; the larger one counts.
fn read_times(db: &Db) -> Result<(Times, Option<Unread>), SourceError> {
    let id = |v: &crate::sqlite::Value| v.text().and_then(|k| k.strip_prefix("gog_").map(str::to_string));
    let mut out = Times::new();
    for r in db.table("GameTimes", &["releaseKey", "minutesInGame"])? {
        if let (Some(id), Some(m)) = (id(&r[0]), r[1].int().and_then(|m| u64::try_from(m).ok()).filter(|m| *m > 0)) {
            let e = out.entry(id).or_default();
            e.0 = e.0.max(m.saturating_mul(60));
        }
    }
    // a database without it still has the times
    let (dates, bad) = match db.table("LastPlayedDates", &["gameReleaseKey", "lastPlayedDate"]) {
        Ok(rows) => (rows, None),
        Err(e) => (Vec::new(), Some(("galaxy-2.0.db (last played)", e.to_string()))),
    };
    for r in dates {
        if let Some(e) = id(&r[0]).and_then(|id| out.get_mut(&id)) {
            e.1 = e.1.max(r[1].text().and_then(|t| unix_seconds(&t)));
        }
    }
    Ok((out, bad))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub path: Option<PathBuf>,
    pub exe: Option<String>,
    pub launch_command: Option<String>,
    pub launch_param: Option<String>,
    pub working_dir: Option<String>,
    pub depends_on: Option<String>,
    pub uninstall: Option<String>,
}

/// One game's registry values. `get`: (key, value name) -> text.
fn read_with(id: &str, get: &dyn Fn(&str, &str) -> Option<String>) -> Option<Entry> {
    GAMES_KEYS.iter().find_map(|base| {
        let key = format!(r"{base}\{id}");
        let s = |n: &str| get(&key, n).filter(|v| !v.trim().is_empty());
        let path = s("path").map(|p| win_path(&p));
        // a half-written entry still has the folder
        let name = s("gameName").or_else(|| path.as_ref()?.file_name().map(|n| n.to_string_lossy().into_owned()))?;
        Some(Entry {
            id: s("gameID").unwrap_or_else(|| id.to_string()),
            name,
            path,
            exe: s("exe"),
            launch_command: s("launchCommand"),
            launch_param: s("launchParam"),
            working_dir: s("workingDir"),
            depends_on: s("dependsOn"),
            uninstall: s("uninstallCommand"),
        })
    })
}

/// Only an `unins*.exe` in the game's own folder: the registry value alone decides nothing.
fn uninstaller(e: &Entry) -> Option<PathBuf> {
    let dir = e.path.as_deref()?;
    let named = e.uninstall.as_deref().map(|u| exe_from_command(u).unwrap_or_else(|| win_path(u)));
    let ok = |p: &PathBuf| {
        let n = p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        n.starts_with("unins") && n.ends_with(".exe") && p.parent().is_some_and(|d| same_dir(d, dir)) && p.is_file()
    };
    named.into_iter().chain([dir.join("unins000.exe")]).find(ok)
}

fn same_dir(a: &Path, b: &Path) -> bool {
    let n = |p: &Path| p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase();
    n(a) == n(b)
}

/// What GOG wrote beside a game: `goggame-<id>.info`. Outside data, read as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Info {
    pub name: String,
    pub game_id: String,
    pub root_game_id: String,
    /// The number GOG knows the game's own program by. Public, the same for everybody.
    pub client_id: Option<String>,
    pub play_tasks: Vec<Task>,
}

/// One way to start the game.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Task {
    /// `FileTask`, `URLTask`; empty when the file does not say.
    pub kind: String,
    pub name: String,
    pub path: String,
    pub arguments: String,
    pub working_dir: String,
    pub primary: bool,
    pub hidden: bool,
}

const INFO_MAX: u64 = 1024 * 1024;

pub fn read_info(file: &Path) -> Option<Info> {
    let len = std::fs::metadata(file).ok().filter(std::fs::Metadata::is_file)?.len();
    if len == 0 || len > INFO_MAX {
        return None;
    }
    let text = std::fs::read_to_string(file).ok()?;
    let v: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok().filter(serde_json::Value::is_object)?;
    let s = |v: &serde_json::Value, k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or_default().trim().to_string();
    let b = |v: &serde_json::Value, k: &str| v.get(k).and_then(|x| x.as_bool()).unwrap_or_default();
    let tasks = v.get("playTasks").and_then(|t| t.as_array()).into_iter().flatten().take(50);
    Some(Info {
        name: s(&v, "name"),
        game_id: s(&v, "gameId"),
        root_game_id: s(&v, "rootGameId"),
        client_id: Some(s(&v, "clientId")).filter(|c| GogSource::is_id(c)),
        play_tasks: tasks
            .map(|t| Task {
                kind: s(t, "type"),
                name: s(t, "name"),
                path: s(t, "path"),
                arguments: s(t, "arguments"),
                working_dir: s(t, "workingDir"),
                primary: b(t, "isPrimary"),
                hidden: b(t, "isHidden"),
            })
            .collect(),
    })
}

/// The file of game `id` in its folder; on macOS it lies inside the app.
pub fn info(dir: &Path, id: &str) -> Option<Info> {
    if !GogSource::is_id(id) {
        return None;
    }
    let file = format!("goggame-{id}.info");
    let within = |app: &Path| app.join("Contents").join("Resources").join(&file);
    let own = [dir.join(&file), within(dir)].into_iter().find(|p| p.is_file());
    let path = own.or_else(|| {
        let apps = std::fs::read_dir(dir).ok()?.flatten().take(400).map(|e| e.path());
        apps.filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("app"))).map(|p| within(&p)).find(|p| p.is_file())
    })?;
    read_info(&path).filter(|i| i.game_id == id)
}

/// A relative path from a file, kept inside `dir`.
pub fn inside(dir: &Path, rel: &str) -> Option<PathBuf> {
    let rel = rel.replace('\\', std::path::MAIN_SEPARATOR_STR);
    let r = Path::new(&rel);
    (!rel.is_empty() && r.components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir))).then(|| dir.join(r))
}

/// Registry entry -> game. DLC entries (they have `dependsOn`) and entries without an existing folder are dropped.
pub fn entry_to_game(e: &Entry, dir_exists: impl Fn(&PathBuf) -> bool) -> Option<ScannedGame> {
    if e.depends_on.as_deref().is_some_and(|d| !d.trim().is_empty()) {
        return None;
    }
    let dir = e.path.clone().filter(|p| dir_exists(p))?;
    let mut g = ScannedGame::new(Source::Gog, e.id.clone(), e.name.clone(), true);
    g.install_dir = Some(dir);
    g.exe_hint = e.exe.as_deref().and_then(|x| x.rsplit(['\\', '/']).next()).filter(|s| !s.is_empty()).map(str::to_string);
    Some(g)
}

/// The program GOG lists first, for a registry entry that names none.
fn primary_start(dir: &Path, id: &str) -> Option<LaunchCmd> {
    let i = info(dir, id)?;
    let t = i.play_tasks.iter().find(|t| t.primary && (t.kind.is_empty() || t.kind == "FileTask"))?;
    let exe = inside(dir, &t.path).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe")) && p.is_file())?;
    let cwd = inside(dir, &t.working_dir).filter(|d| d.is_dir()).unwrap_or_else(|| dir.to_path_buf());
    Some(LaunchCmd::Exe { exe: exe.to_string_lossy().into_owned(), args: split_args(&t.arguments), cwd: Some(cwd.to_string_lossy().into_owned()) })
}

pub fn launch_from_entry(e: &Entry) -> Option<LaunchCmd> {
    let Some(exe) = e.launch_command.clone().or_else(|| e.exe.clone()) else { return primary_start(e.path.as_deref()?, &e.id) };
    let args = e.launch_param.as_deref().map(split_args).unwrap_or_default();
    let cwd = e.working_dir.clone().or_else(|| e.path.as_ref().map(|p| p.to_string_lossy().into_owned()));
    Some(LaunchCmd::Exe { exe, args, cwd })
}

impl LibrarySource for GogSource {
    fn id(&self) -> Source {
        Source::Gog
    }
    fn detect(&self) -> LauncherInfo {
        let exe = Self::galaxy_exe();
        let heroic = crate::heroic::installed();
        let app = crate::util::client_app(hex_platform::StoreId::Gog);
        LauncherInfo { installed: exe.is_some() || app.is_some() || heroic.is_some(), exe: exe.or(heroic.filter(|p| p.is_file())) }
    }
    fn scan(&self) -> Result<Vec<ScannedGame>, SourceError> {
        let mut out = Vec::new();
        let mut half = 0;
        for base in GAMES_KEYS {
            for id in reg::subkeys(Hive::Lm, base) {
                if out.iter().any(|g: &ScannedGame| g.native_id == id) {
                    continue;
                }
                report::read(1);
                let entry = Self::read(&id);
                half += usize::from(entry.is_none());
                if let Some(g) = entry.and_then(|e| entry_to_game(&e, |p| kept(p))) {
                    out.push(g);
                }
            }
        }
        if half > 0 {
            report::problem("registry entries of GOG games", format!("{half} without a name"));
        }
        out.sort_by_key(|g| g.title.to_lowercase());
        // Linux / macOS: Heroic's GOG games (nothing on Windows)
        crate::heroic::merge_into(Source::Gog, &mut out);
        if !out.is_empty() {
            let times = galaxy_times();
            for g in &mut out {
                if let Some((secs, last)) = times.get(&g.native_id) {
                    g.playtime_secs = g.playtime_secs.max(*secs);
                    g.last_played = g.last_played.max(*last);
                }
            }
        }
        Ok(out)
    }
    fn launch_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        if let Some(c) = crate::heroic::launch_cmd(Source::Gog, game.native_id()) {
            return Ok(c);
        }
        Self::read(game.native_id()).and_then(|e| launch_from_entry(&e)).ok_or_else(|| SourceError::Unsupported(format!("no launch info for {}", game.id)))
    }
    /// Windows: Galaxy's install dialog. macOS: the game's page in Galaxy, whose command line is not known there. Where only Heroic is, its question.
    fn install_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        let id = game.native_id();
        if !Self::is_id(id) {
            return Err(SourceError::Unsupported(format!("bad GOG id: {id}")));
        }
        if let Some(exe) = Self::galaxy_exe() {
            return Ok(LaunchCmd::exe(exe.to_string_lossy(), install_args(id)));
        }
        match crate::util::client_app(hex_platform::StoreId::Gog) {
            Some(_) => Self::page_cmd(id).ok_or(SourceError::NotInstalled),
            None => crate::heroic::install_cmd(Source::Gog, id).ok_or_else(|| SourceError::Unsupported("no GOG Galaxy".into())),
        }
    }
    fn open_launcher_cmd(&self) -> Result<LaunchCmd, SourceError> {
        if let Some(app) = crate::util::client_app(hex_platform::StoreId::Gog) {
            return Ok(crate::util::open_app(&app));
        }
        let galaxy = Self::galaxy_exe().map(|exe| LaunchCmd::exe(exe.to_string_lossy(), vec![]));
        galaxy.or_else(crate::heroic::open_cmd).ok_or(SourceError::NotInstalled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry() -> Entry {
        Entry {
            id: "1207658924".into(),
            name: "The Witcher 3".into(),
            path: Some(PathBuf::from(r"D:\GOG\Witcher3")),
            exe: Some(r"D:\GOG\Witcher3\bin\x64\witcher3.exe".into()),
            launch_command: Some(r"D:\GOG\Witcher3\bin\x64\witcher3.exe".into()),
            launch_param: Some(r#"-a "b c""#.into()),
            working_dir: Some(r"D:\GOG\Witcher3\bin\x64".into()),
            depends_on: None,
            uninstall: None,
        }
    }

    #[test]
    fn only_a_product_id_reaches_galaxy() {
        assert!(GogSource::is_id("1207658924"));
        for bad in ["", "12a", "1 /command=shutdown", "-1", "123456789012345678901"] {
            assert!(!GogSource::is_id(bad) && GogSource::page_cmd(bad).is_none(), "{bad}");
        }
        assert_eq!(install_args("1207658924"), ["/gameId=1207658924", "/command=installGame"]);
        let dir = Path::new(r"D:\GOG Games\Witcher 3\");
        let want = ["/launchViaAutostart", "/gameId=1207658924", "/command=runGame", r"/path=D:\GOG Games\Witcher 3"];
        assert_eq!(start_args("1207658924", dir).unwrap(), want);
        assert!(start_args("12 /command=shutdown", dir).is_none() && start_args("12", Path::new("")).is_none());
        let game = Game::merge(ScannedGame::new(Source::Gog, "1/../x", "G", false), &hex_core::UserState::default());
        assert!(GogSource::new().install_cmd(&game).is_err());
    }

    /// HAND-WRITTEN values of an offline install, no Galaxy (`uninstallCommand` is not confirmed on a real PC; without it `unins000.exe` is used):
    /// the game is found, starts from its own program and leaves through its own uninstaller.
    #[test]
    fn a_game_of_an_offline_installer_goes_the_whole_way() {
        let tmp = std::env::temp_dir().join(format!("hex-gog-offline-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let dir = tmp.join("The Witcher 3 Wild Hunt GOTY");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("unins000.exe"), b"x").unwrap();
        std::fs::write(tmp.join("unins000.exe"), b"x").unwrap();
        let d = dir.to_string_lossy().into_owned();
        let sep = std::path::MAIN_SEPARATOR;
        let mut reg: BTreeMap<&str, String> = [
            ("gameID", "1495134320".to_string()),
            ("gameName", "The Witcher 3: Wild Hunt - Game of the Year Edition".into()),
            ("path", d.clone()),
            ("exe", format!("{d}{sep}REDprelauncher.exe")),
            ("launchCommand", format!("{d}{sep}REDprelauncher.exe")),
            ("launchParam", String::new()),
            ("workingDir", d.clone()),
            ("dependsOn", String::new()),
            ("uninstallCommand", format!("{d}{sep}unins000.exe")),
        ]
        .into();
        let read =
            |reg: &BTreeMap<&str, String>| read_with("1495134320", &|key, name| key.starts_with(GAMES_KEYS[0]).then(|| reg.get(name).cloned()).flatten());
        let e = read(&reg).unwrap();
        let g = entry_to_game(&e, |p| p.is_dir()).unwrap();
        assert!(g.installed && g.playtime_secs == 0, "no Galaxy: no time is claimed");
        assert!(matches!(launch_from_entry(&e).unwrap(), LaunchCmd::Exe { exe, args, .. } if exe.ends_with("REDprelauncher.exe") && args.is_empty()));
        assert_eq!(uninstaller(&e).as_deref(), Some(dir.join("unins000.exe").as_path()));
        // the value points elsewhere: the one in the game's folder, never another program
        reg.insert("uninstallCommand", tmp.join("unins000.exe").to_string_lossy().into_owned());
        assert_eq!(uninstaller(&read(&reg).unwrap()).as_deref(), Some(dir.join("unins000.exe").as_path()));
        // half written, and half removed
        reg.remove("gameName");
        assert_eq!(read(&reg).unwrap().name, "The Witcher 3 Wild Hunt GOTY");
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(uninstaller(&read(&reg).unwrap()).is_none());
        assert!(entry_to_game(&read(&reg).unwrap(), |p| p.is_dir()).is_none());
        let _ = std::fs::remove_dir_all(tmp);
    }

    /// HAND-WRITTEN database with the two tables' columns as the export scripts name them.
    #[test]
    fn galaxy_play_time() {
        let db = Db::open(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/gog-galaxy-2.0.db")).unwrap();
        let (t, bad) = read_times(&db).unwrap();
        assert_eq!(bad, None);
        assert_eq!(t["1207658924"], (150 * 60, Some(1_614_968_493)), "two accounts on this PC: the larger, not the sum");
        assert_eq!(t["1423049311"], (60, None));
        assert_eq!(t.len(), 2, "nothing of connected stores, nothing never played");
    }

    #[test]
    fn a_database_without_the_dates_still_has_the_times_and_says_so() {
        let mut b = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/gog-galaxy-2.0.db")).unwrap();
        let name = b"LastPlayedDates";
        while let Some(i) = b.windows(name.len()).position(|w| w == name) {
            b[i] = b'X';
        }
        let p = std::env::temp_dir().join(format!("hex-gog-nodates-{}.db", std::process::id()));
        std::fs::write(&p, b).unwrap();
        let (t, bad) = read_times(&Db::open(&p).unwrap()).unwrap();
        std::fs::remove_file(&p).unwrap();
        assert_eq!(t["1207658924"], (150 * 60, None));
        let (what, why) = bad.unwrap();
        assert!(what == "galaxy-2.0.db (last played)" && why.contains("no table LastPlayedDates"), "{why}");
    }

    #[test]
    fn the_file_beside_a_game_is_read_as_outside_data() {
        let dir = std::env::temp_dir().join(format!("hex-gog-info-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Game.app/Contents/Resources")).unwrap();
        let put = |name: &str, text: &str| std::fs::write(dir.join(name), text).unwrap();
        let text =
            r#"{"gameId":"11","rootGameId":"11","clientId":"5011","name":" Racer ","playTasks":[{"type":"FileTask","isPrimary":true,"path":"a.exe"},7]}"#;
        put("goggame-11.info", &format!("\u{feff}{text}"));
        let i = info(&dir, "11").unwrap();
        assert_eq!((i.name.as_str(), i.client_id.as_deref(), i.play_tasks.len()), ("Racer", Some("5011"), 2));
        assert!(i.play_tasks[0].primary && i.play_tasks[0].path == "a.exe" && i.play_tasks[1] == Task::default());
        // of another game, a number that is none, not json, too large, and an id that would leave the folder
        put("goggame-12.info", text);
        put("goggame-13.info", r#"{"gameId":"13","clientId":"50/../x"}"#);
        put("goggame-14.info", "[1]");
        put("goggame-15.info", &format!(r#"{{"gameId":"15","name":"{}"}}"#, "x".repeat(INFO_MAX as usize)));
        assert_eq!(info(&dir, "13").unwrap().client_id, None);
        for bad in ["12", "14", "15", "16", "../11", ""] {
            assert_eq!(info(&dir, bad), None, "{bad}");
        }
        std::fs::write(dir.join("Game.app/Contents/Resources/goggame-21.info"), r#"{"gameId":"21"}"#).unwrap();
        assert!(info(&dir, "21").is_some() && info(&dir.join("Game.app"), "21").is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn game_and_dlc() {
        let g = entry_to_game(&entry(), |_| true).unwrap();
        assert_eq!(g.id(), "gog:1207658924");
        assert_eq!(g.exe_hint.as_deref(), Some("witcher3.exe"));
        assert!(entry_to_game(&entry(), |_| false).is_none());
        let mut dlc = entry();
        dlc.depends_on = Some("1207658924".into());
        assert!(entry_to_game(&dlc, |_| true).is_none());
    }

    #[test]
    fn an_entry_without_a_program_starts_what_gog_lists_first() {
        let dir = std::env::temp_dir().join(format!("hex-gog-primary-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        std::fs::write(dir.join("bin").join("game.exe"), b"x").unwrap();
        let put = |path: &str, kind: &str| {
            let v = serde_json::json!({ "gameId": "1207658924", "playTasks": [{ "type": "FileTask", "path": "other.exe" },
                { "type": kind, "isPrimary": true, "path": path, "arguments": "-a \"b c\"", "workingDir": "bin" }] });
            std::fs::write(dir.join("goggame-1207658924.info"), v.to_string()).unwrap();
        };
        let e = Entry { path: Some(dir.clone()), exe: None, launch_command: None, ..entry() };
        assert_eq!(launch_from_entry(&e), None, "no file: the error of before");
        put(r"bin\game.exe", "FileTask");
        let Some(LaunchCmd::Exe { exe, args, cwd }) = launch_from_entry(&e) else { panic!() };
        assert!(exe.ends_with("game.exe") && args == ["-a", "b c"] && cwd.unwrap().ends_with("bin"));
        for (path, kind) in [(r"..\game.exe", "FileTask"), (r"bin\none.exe", "FileTask"), ("goggame-1207658924.info", "FileTask"), (r"bin\game.exe", "URLTask")]
        {
            put(path, kind);
            assert_eq!(launch_from_entry(&e), None, "{path} {kind}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn launch() {
        match launch_from_entry(&entry()).unwrap() {
            LaunchCmd::Exe { exe, args, cwd } => {
                assert!(exe.ends_with("witcher3.exe"));
                assert_eq!(args, vec!["-a", "b c"]);
                assert_eq!(cwd.as_deref(), Some(r"D:\GOG\Witcher3\bin\x64"));
            }
            _ => panic!(),
        }
    }
}
