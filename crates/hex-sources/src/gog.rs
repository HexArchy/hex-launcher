//! GOG adapter (best effort): installed games from `HKLM\SOFTWARE\WOW6432Node\GOG.com\Games\<gameId>`.
//! Play time comes from GOG Galaxy's own database, `%ProgramData%\GOG.com\Galaxy\storage\galaxy-2.0.db`: its tables `GameTimes`
//! (`releaseKey` = `gog_<product id>`, `minutesInGame`) and `LastPlayedDates` only, as the community's export scripts read them.

use crate::reg::{self, Hive};
use crate::sqlite::Db;
use crate::util::{exe_from_command, split_args, unix_seconds, win_path};
use hex_core::{Game, LaunchCmd, LauncherInfo, LibrarySource, ScannedGame, Source, SourceError};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

const GAMES_KEYS: [&str; 2] = [r"SOFTWARE\WOW6432Node\GOG.com\Games", r"SOFTWARE\GOG.com\Games"];

#[derive(Debug, Default, Clone)]
pub struct GogSource;

impl GogSource {
    pub fn new() -> Self {
        Self
    }

    fn read(id: &str) -> Option<Entry> {
        GAMES_KEYS.iter().find_map(|base| {
            let key = format!(r"{base}\{id}");
            let s = |n: &str| reg::string(Hive::Lm, &key, n);
            let name = s("gameName")?;
            Some(Entry {
                id: s("gameID").unwrap_or_else(|| id.to_string()),
                name,
                path: s("path").map(|p| win_path(&p)),
                exe: s("exe"),
                launch_command: s("launchCommand"),
                launch_param: s("launchParam"),
                working_dir: s("workingDir"),
                depends_on: s("dependsOn"),
            })
        })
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
    type Seen = (Vec<Option<(SystemTime, u64)>>, Instant, Arc<Times>);
    static SEEN: Mutex<Option<Seen>> = Mutex::new(None);
    let Some(p) = galaxy_db().filter(|p| p.is_file()) else { return Default::default() };
    let stamp = |p: &Path| std::fs::metadata(p).ok().and_then(|m| Some((m.modified().ok()?, m.len())));
    let now = vec![stamp(&p), stamp(&p.with_extension("db-wal"))];
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((was, at, t)) = seen.as_ref() {
        if *was == now || at.elapsed() < REREAD {
            return t.clone();
        }
    }
    let old = seen.take().map(|s| s.2).unwrap_or_default();
    let t = match Db::open(&p).and_then(|db| read_times(&db)) {
        Ok(t) => Arc::new(t),
        Err(e) => {
            crate::report::note(format!("GOG Galaxy's play time could not be read: {e}"));
            old
        }
    };
    *seen = Some((now, Instant::now(), t.clone()));
    t
}

/// Times of GOG's own games: Galaxy also keeps those of connected stores, which are other clients' counts. A PC with several GOG
/// accounts has a row for each; the larger one counts.
fn read_times(db: &Db) -> Result<Times, SourceError> {
    let id = |v: &crate::sqlite::Value| v.text().and_then(|k| k.strip_prefix("gog_").map(str::to_string));
    let mut out = Times::new();
    for r in db.table("GameTimes", &["releaseKey", "minutesInGame"])? {
        if let (Some(id), Some(m)) = (id(&r[0]), r[1].int().and_then(|m| u64::try_from(m).ok()).filter(|m| *m > 0)) {
            let e = out.entry(id).or_default();
            e.0 = e.0.max(m.saturating_mul(60));
        }
    }
    // a database without it still has the times
    for r in db.table("LastPlayedDates", &["gameReleaseKey", "lastPlayedDate"]).unwrap_or_default() {
        if let Some(e) = id(&r[0]).and_then(|id| out.get_mut(&id)) {
            e.1 = e.1.max(r[1].text().and_then(|t| unix_seconds(&t)));
        }
    }
    Ok(out)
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

pub fn launch_from_entry(e: &Entry) -> Option<LaunchCmd> {
    let exe = e.launch_command.clone().or_else(|| e.exe.clone())?;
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
        LauncherInfo { installed: exe.is_some() || heroic.is_some(), exe: exe.or(heroic.filter(|p| p.is_file())) }
    }
    fn scan(&self) -> Result<Vec<ScannedGame>, SourceError> {
        let mut out = Vec::new();
        for base in GAMES_KEYS {
            for id in reg::subkeys(Hive::Lm, base) {
                if out.iter().any(|g: &ScannedGame| g.native_id == id) {
                    continue;
                }
                if let Some(g) = Self::read(&id).and_then(|e| entry_to_game(&e, |p| p.is_dir())) {
                    out.push(g);
                }
            }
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
    fn install_cmd(&self, _game: &Game) -> Result<LaunchCmd, SourceError> {
        // GOG Galaxy has no documented install URI; open the client so the user can install there.
        self.open_launcher_cmd()
    }
    fn open_launcher_cmd(&self) -> Result<LaunchCmd, SourceError> {
        let exe = Self::galaxy_exe().or_else(|| crate::heroic::installed().filter(|p| p.is_file())).ok_or(SourceError::NotInstalled)?;
        Ok(LaunchCmd::exe(exe.to_string_lossy(), vec![]))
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
        }
    }

    /// HAND-WRITTEN database with the two tables' columns as the export scripts name them.
    #[test]
    fn galaxy_play_time() {
        let db = Db::open(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/gog-galaxy-2.0.db")).unwrap();
        let t = read_times(&db).unwrap();
        assert_eq!(t["1207658924"], (150 * 60, Some(1_614_968_493)), "two accounts on this PC: the larger, not the sum");
        assert_eq!(t["1423049311"], (60, None));
        assert_eq!(t.len(), 2, "nothing of connected stores, nothing never played");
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
