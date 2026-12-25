//! Ubisoft Connect adapter (best effort): installed games from `HKLM\SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs\<id>`
//! (`InstallDir`), titles from the matching `Uplay Install <id>` Uninstall entry. Launch, install and uninstall by `uplay://`.
//!
//! Ubisoft Connect also registers the copies bought on Steam and Epic, which it starts for those stores: such a folder is left to
//! that store, so the game has one tile and starts through the right client.

use crate::reg::{self, Hive, Uninstall};
use crate::report;
use crate::util::{copy_of_other_store, exe_from_command, kept, win_path};
use hex_core::{Game, LaunchCmd, LauncherInfo, LibrarySource, ScannedGame, Source, SourceError};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

const INSTALLS: [&str; 2] = [r"SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs", r"SOFTWARE\Ubisoft\Launcher\Installs"];

#[derive(Debug, Default, Clone)]
pub struct UbisoftSource;

impl UbisoftSource {
    pub fn new() -> Self {
        Self
    }

    fn exe() -> Option<PathBuf> {
        let from_handler = reg::protocol_command("uplay").and_then(|c| exe_from_command(&c));
        let from_key = registered_dir().map(|d| d.join("UbisoftConnect.exe"));
        let default = default_dir().map(|d| d.join("UbisoftConnect.exe"));
        let from_un = reg::uninstall_entries().into_iter().find(|u| u.key == "Uplay").and_then(|u| u.location).map(|l| win_path(&l).join("UbisoftConnect.exe"));
        from_handler.into_iter().chain(from_key).chain(from_un).chain(default).find(|p| p.is_file())
    }
}

/// Build a game from an `Installs\<id>` entry; the title comes from the Uninstall list when present.
pub fn make_game(id: &str, install_dir: &str, uninstall: &[Uninstall], dir_exists: impl Fn(&PathBuf) -> bool) -> Option<ScannedGame> {
    let dir = win_path(install_dir);
    if !dir_exists(&dir) {
        return None;
    }
    let key = format!("Uplay Install {id}");
    let un = uninstall.iter().find(|u| u.key == key);
    let title = un.map(|u| u.name.clone()).or_else(|| dir.file_name().map(|n| n.to_string_lossy().into_owned()))?;
    let mut g = ScannedGame::new(Source::Ubisoft, id, title, true);
    g.install_dir = Some(dir);
    g.size_bytes = un.and_then(|u| u.size_kb).map(|k| k * 1024);
    Some(g)
}

/// Games from the `Installs` entries `(id, InstallDir)`, then from the `Uplay Install <id>` uninstall entries the first list
/// lacks (their `InstallLocation`); each id once, folders that do not exist and the copies of other stores are dropped.
/// `exists` answers for files and folders alike.
pub fn collect(installs: Vec<(String, String)>, uninstall: &[Uninstall], dir_exists: impl Fn(&PathBuf) -> bool) -> Vec<ScannedGame> {
    let mut out: Vec<ScannedGame> = Vec::new();
    let from_uninstall = uninstall.iter().filter_map(|u| {
        let id = u.key.strip_prefix("Uplay Install ")?.trim();
        Some((id.to_string(), u.location.clone().filter(|l| !l.trim().is_empty())?))
    });
    let n = installs.len();
    for (i, (id, dir)) in installs.into_iter().chain(from_uninstall).enumerate() {
        if !safe_id(&id) || out.iter().any(|g| g.native_id == id) {
            continue;
        }
        report::read(1);
        if let Some(store) = copy_of_other_store(&win_path(&dir), |p| dir_exists(&p.to_path_buf())) {
            report::dropped(&format!("Ubisoft id {id}"), &format!("the {store} copy: listed there"));
            continue;
        }
        match make_game(&id, &dir, uninstall, &dir_exists) {
            Some(g) => {
                if i >= n {
                    report::game_note(format!("from the uninstall list only: {}", g.title));
                }
                out.push(g);
            }
            None => report::dropped(&format!("Ubisoft id {id}"), &format!("folder missing: {dir}")),
        }
    }
    out.sort_by_key(|g| g.title.to_lowercase());
    out
}

fn registered_dir() -> Option<PathBuf> {
    reg::string(Hive::Lm, r"SOFTWARE\WOW6432Node\Ubisoft\Launcher", "InstallDir").map(|s| win_path(&s))
}
fn default_dir() -> Option<PathBuf> {
    crate::util::program_files_x86().map(|p| p.join("Ubisoft").join("Ubisoft Game Launcher"))
}
/// The folder of Ubisoft Connect.
fn launcher_dir() -> Option<PathBuf> {
    registered_dir().or_else(default_dir)
}

/// At most this many files of one save folder are looked at.
const SAVES_MAX: usize = 500;
/// 1 January 2009: older dates are no dates of a save.
const FIRST_SAVE: i64 = 1_230_768_000;

/// When the game was last saved: the newest file in `savegames\<account>\<id>`, whichever account it is of. Only the dates are read.
/// The folders are named after accounts, so no report may name one.
fn last_saved(root: &Path, id: &str, now: i64) -> Option<i64> {
    let folders = |p: &Path| std::fs::read_dir(p).into_iter().flatten().flatten();
    let accounts = folders(&root.join("savegames")).filter(|e| e.file_type().is_ok_and(|t| t.is_dir()));
    let saves = accounts.map(|a| a.path().join(id)).filter(|p| std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir()));
    saves
        .flat_map(|s| folders(&s).take(SAVES_MAX))
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| i64::try_from(e.metadata().ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs()).ok())
        .filter(|t| (FIRST_SAVE..=now + 86_400).contains(t))
        .max()
}

/// `<launcher>\games` and the `game_installation_path` of `%LocalAppData%\Ubisoft Game Launcher\settings.yml`.
fn game_roots() -> Vec<PathBuf> {
    let mut v = Vec::new();
    v.extend(launcher_dir().map(|l| l.join("games")));
    if let Some(l) = std::env::var_os("LOCALAPPDATA") {
        let yml = PathBuf::from(l).join("Ubisoft Game Launcher").join("settings.yml");
        match crate::util::read_text(&yml) {
            Ok(t) => v.extend(settings_game_path(&t)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => report::unreadable("settings.yml (Ubisoft Connect)", &e),
        }
    }
    v
}

/// `game_installation_path: D:/Games/Ubisoft/` of Ubisoft Connect's `settings.yml` (quotes optional).
pub fn settings_game_path(yml: &str) -> Option<PathBuf> {
    yml.lines().find_map(|l| {
        let v = l.trim().strip_prefix("game_installation_path:")?.trim().trim_matches(['"', '\'']);
        (!v.is_empty()).then(|| win_path(v))
    })
}

/// Ubisoft's ids are numbers; nothing else goes into a `uplay://` link.
fn safe_id(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_digit())
}

fn link(id: &str, link: String) -> Result<LaunchCmd, SourceError> {
    if safe_id(id) {
        Ok(LaunchCmd::uri(link))
    } else {
        Err(SourceError::Unsupported(format!("bad Ubisoft id: {id}")))
    }
}

/// Ubisoft Connect asks before it removes the game.
pub fn uninstall_cmd(id: &str) -> Option<LaunchCmd> {
    link(id, format!("uplay://uninstall/{id}")).ok()
}

impl LibrarySource for UbisoftSource {
    fn id(&self) -> Source {
        Source::Ubisoft
    }
    fn detect(&self) -> LauncherInfo {
        let exe = Self::exe();
        LauncherInfo { installed: exe.is_some(), exe }
    }
    fn scan(&self) -> Result<Vec<ScannedGame>, SourceError> {
        let un = reg::uninstall_entries();
        let mut installs: Vec<(String, String)> = Vec::new();
        for hive in [Hive::Lm, Hive::Cu] {
            for base in INSTALLS {
                let ids = reg::subkeys(hive, base);
                report::key("registry", &format!(r"{}\{base} ({} games)", if hive == Hive::Lm { "HKLM" } else { "HKCU" }, ids.len()), !ids.is_empty());
                for id in ids {
                    match reg::string(hive, &format!(r"{base}\{id}"), "InstallDir") {
                        Some(dir) => installs.push((id, dir)),
                        None => report::dropped(&format!("Ubisoft id {id}"), "no InstallDir value"),
                    }
                }
            }
        }
        let known = un.iter().filter(|u| u.key.starts_with("Uplay Install ")).count();
        if installs.is_empty() && known > 0 {
            report::problem("registry list of Ubisoft Connect's installs", format!("empty, but Windows lists {known} of its games"));
        }
        let mut out = collect(installs, &un, |p| kept(p));
        if let Some(root) = launcher_dir().filter(|d| crate::util::there(d)) {
            let now = crate::now();
            out.iter_mut().for_each(|g| g.last_played = last_saved(&root, &g.native_id, now));
        }
        // folders under the launcher's game folders that no entry above names: a reinstalled Windows or a game copied over
        // (Ubisoft Connect lists them only after "Locate installed game"); no id is known for them, so they are only reported
        for root in game_roots() {
            if !report::path("game folder", &root) {
                continue;
            }
            for e in std::fs::read_dir(&root).into_iter().flatten().flatten() {
                let p = e.path();
                let known = out.iter().any(|g| g.install_dir.as_ref().is_some_and(|d| d.to_string_lossy().eq_ignore_ascii_case(&p.to_string_lossy())));
                if p.is_dir() && !known && p.join("uplay_install.state").is_file() {
                    report::game_note(format!("folder of a Ubisoft game unknown to Ubisoft Connect (not added): {}", p.display()));
                }
            }
        }
        Ok(out)
    }
    fn launch_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        link(game.native_id(), format!("uplay://launch/{}/0", game.native_id()))
    }
    fn install_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        link(game.native_id(), format!("uplay://install/{}", game.native_id()))
    }
    fn open_launcher_cmd(&self) -> Result<LaunchCmd, SourceError> {
        let exe = Self::exe().ok_or(SourceError::NotInstalled)?;
        Ok(LaunchCmd::exe(exe.to_string_lossy(), vec![]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_from_uninstall_or_folder() {
        let un = vec![Uninstall { key: "Uplay Install 5059".into(), name: "Assassin's Creed Odyssey".into(), size_kb: Some(100), ..Default::default() }];
        let (aco, fc6) = if cfg!(windows) { (r"D:\Ubisoft\ACO\", r"D:\Ubisoft\Far Cry 6") } else { ("/games/Ubisoft/ACO/", "/games/Ubisoft/Far Cry 6") };
        let g = make_game("5059", aco, &un, |_| true).unwrap();
        assert_eq!(g.title, "Assassin's Creed Odyssey");
        assert_eq!(g.size_bytes, Some(102400));
        assert_eq!(g.id(), "ubisoft:5059");
        let g = make_game("1", fc6, &[], |_| true).unwrap();
        assert_eq!(g.title, "Far Cry 6");
        assert!(make_game("1", r"D:\x", &[], |_| false).is_none());
    }

    #[test]
    fn the_newest_save_of_any_account_says_when_it_was_played() {
        let root = std::env::temp_dir().join(format!("hex-ubi-saves-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let now = 1_900_000_000;
        let save = |rel: &str, at: i64| {
            let p = root.join("savegames").join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            let f = std::fs::File::create(p).unwrap();
            f.set_modified(UNIX_EPOCH + std::time::Duration::from_secs(at as u64)).unwrap();
        };
        assert_eq!(last_saved(&root, "5059", now), None, "no folder");
        save("invented-account-1/5059/1.save", 1_700_000_000);
        save("invented-account-2/5059/1.save", 1_800_000_000);
        save("invented-account-2/5059/2.save", 1_600_000_000);
        save("invented-account-2/5059/future.save", now + 90_000);
        save("invented-account-2/5059/deeper/3.save", 1_850_000_000);
        save("invented-account-1/635/1.save", 1_860_000_000);
        save("invented-account-1/7/old.save", 1_000_000_000);
        let mut got = Vec::new();
        let lines = report::lines_of(|| got = ["5059", "7", "1"].map(|id| last_saved(&root, id, now)).to_vec());
        assert_eq!(got, [Some(1_800_000_000), None, None]);
        assert!(!lines.iter().any(|l| l.contains("invented-account")), "{lines:?}");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_steam_or_epic_copy_is_left_to_its_store() {
        let installs =
            [("635", "E:/SteamLibrary/steamapps/common/Rainbow Six Siege/"), ("5266", "D:/Epic/FarCry6"), ("5059", "D:/Ubisoft/ACO"), ("7/../x", "D:/x")];
        let epic = win_path("D:/Epic/FarCry6").join(".egstore");
        let games = collect(installs.map(|(i, d)| (i.into(), d.into())).to_vec(), &[], |p| !p.ends_with(".egstore") || *p == epic);
        assert_eq!(games.iter().map(|g| g.id()).collect::<Vec<_>>(), ["ubisoft:5059"]);
        assert_eq!(uninstall_cmd("5059"), Some(LaunchCmd::uri("uplay://uninstall/5059")));
        assert_eq!(uninstall_cmd("5059/x"), None);
    }

    #[test]
    fn installs_then_uninstall_entries_and_settings() {
        let un = vec![
            Uninstall { key: "Uplay Install 635".into(), name: "Rainbow Six Siege".into(), location: Some("E:/Games/R6/".into()), ..Default::default() },
            Uninstall { key: "Uplay Install 5059".into(), name: "AC Odyssey".into(), location: Some("D:/x".into()), ..Default::default() },
            Uninstall { key: "Uplay Install 1".into(), name: "Gone".into(), location: Some("Z:/gone".into()), ..Default::default() },
            Uninstall { key: "Uplay".into(), name: "Ubisoft Connect".into(), location: Some("C:/U".into()), ..Default::default() },
        ];
        let exists = |p: &PathBuf| !p.to_string_lossy().contains("gone") && !p.ends_with(".egstore");
        let games = collect(vec![("5059".into(), "D:/Ubisoft/ACO".into())], &un, exists);
        let ids: Vec<&str> = games.iter().map(|g| g.native_id.as_str()).collect();
        assert_eq!(ids, ["5059", "635"], "{games:?}");
        assert_eq!(games[0].install_dir, Some(win_path("D:/Ubisoft/ACO")), "the Installs key wins over the uninstall entry");
        assert_eq!(games[1].title, "Rainbow Six Siege");
        assert_eq!(settings_game_path("misc:\n  game_installation_path: \"D:/Games/Ubisoft/\"\n"), Some(win_path("D:/Games/Ubisoft/")));
        assert_eq!(settings_game_path("misc: {}"), None);
    }
}
