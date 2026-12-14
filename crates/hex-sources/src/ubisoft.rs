//! Ubisoft Connect adapter (best effort): installed games from `HKLM\SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs\<id>`
//! (`InstallDir`), titles from the matching `Uplay Install <id>` Uninstall entry. Launch/install by `uplay://`.

use crate::reg::{self, Hive, Uninstall};
use crate::util::{exe_from_command, win_path};
use hex_core::{Game, LaunchCmd, LauncherInfo, LibrarySource, ScannedGame, Source, SourceError};
use std::path::PathBuf;

const INSTALLS: [&str; 2] = [r"SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs", r"SOFTWARE\Ubisoft\Launcher\Installs"];

#[derive(Debug, Default, Clone)]
pub struct UbisoftSource;

impl UbisoftSource {
    pub fn new() -> Self {
        Self
    }

    fn exe() -> Option<PathBuf> {
        let from_handler = reg::protocol_command("uplay").and_then(|c| exe_from_command(&c));
        let default = crate::util::program_files_x86().map(|p| p.join("Ubisoft").join("Ubisoft Game Launcher").join("UbisoftConnect.exe"));
        let from_un = reg::uninstall_entries().into_iter().find(|u| u.key == "Uplay").and_then(|u| u.location).map(|l| win_path(&l).join("UbisoftConnect.exe"));
        from_handler.into_iter().chain(from_un).chain(default).find(|p| p.is_file())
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
/// lacks (their `InstallLocation`); each id once, folders that do not exist are dropped.
pub fn collect(installs: Vec<(String, String)>, uninstall: &[Uninstall], dir_exists: impl Fn(&PathBuf) -> bool) -> Vec<ScannedGame> {
    use crate::report;
    let mut out: Vec<ScannedGame> = Vec::new();
    let from_uninstall = uninstall.iter().filter_map(|u| {
        let id = u.key.strip_prefix("Uplay Install ")?.trim();
        Some((id.to_string(), u.location.clone().filter(|l| !l.trim().is_empty())?))
    });
    let n = installs.len();
    for (i, (id, dir)) in installs.into_iter().chain(from_uninstall).enumerate() {
        if id.is_empty() || out.iter().any(|g| g.native_id == id) {
            continue;
        }
        report::read(1);
        match make_game(&id, &dir, uninstall, &dir_exists) {
            Some(g) => {
                if i >= n {
                    report::note(format!("from the uninstall list only: {}", g.title));
                }
                out.push(g);
            }
            None => report::dropped(&format!("Ubisoft id {id}"), &format!("folder missing: {dir}")),
        }
    }
    out.sort_by_key(|g| g.title.to_lowercase());
    out
}

/// `<launcher>\games` and the `game_installation_path` of `%LocalAppData%\Ubisoft Game Launcher\settings.yml`.
fn game_roots() -> Vec<PathBuf> {
    let mut v = Vec::new();
    let launcher = reg::string(Hive::Lm, r"SOFTWARE\WOW6432Node\Ubisoft\Launcher", "InstallDir")
        .map(|s| win_path(&s))
        .or_else(|| crate::util::program_files_x86().map(|p| p.join("Ubisoft").join("Ubisoft Game Launcher")));
    v.extend(launcher.map(|l| l.join("games")));
    if let Some(l) = std::env::var_os("LOCALAPPDATA") {
        let yml = PathBuf::from(l).join("Ubisoft Game Launcher").join("settings.yml");
        if let Ok(t) = crate::util::read_text(&yml) {
            v.extend(settings_game_path(&t));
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

impl LibrarySource for UbisoftSource {
    fn id(&self) -> Source {
        Source::Ubisoft
    }
    fn detect(&self) -> LauncherInfo {
        let exe = Self::exe();
        LauncherInfo { installed: exe.is_some(), exe }
    }
    fn scan(&self) -> Result<Vec<ScannedGame>, SourceError> {
        use crate::report;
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
        let out = collect(installs, &un, |p| p.is_dir());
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
                    report::note(format!("folder of a Ubisoft game unknown to Ubisoft Connect (not added): {}", p.display()));
                }
            }
        }
        Ok(out)
    }
    fn launch_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        Ok(LaunchCmd::uri(format!("uplay://launch/{}/0", game.native_id())))
    }
    fn install_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        Ok(LaunchCmd::uri(format!("uplay://install/{}", game.native_id())))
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
    fn installs_then_uninstall_entries_and_settings() {
        let un = vec![
            Uninstall { key: "Uplay Install 635".into(), name: "Rainbow Six Siege".into(), location: Some("E:/Games/R6/".into()), ..Default::default() },
            Uninstall { key: "Uplay Install 5059".into(), name: "AC Odyssey".into(), location: Some("D:/x".into()), ..Default::default() },
            Uninstall { key: "Uplay Install 1".into(), name: "Gone".into(), location: Some("Z:/gone".into()), ..Default::default() },
            Uninstall { key: "Uplay".into(), name: "Ubisoft Connect".into(), location: Some("C:/U".into()), ..Default::default() },
        ];
        let exists = |p: &PathBuf| !p.to_string_lossy().contains("gone");
        let games = collect(vec![("5059".into(), "D:/Ubisoft/ACO".into())], &un, exists);
        let ids: Vec<&str> = games.iter().map(|g| g.native_id.as_str()).collect();
        assert_eq!(ids, ["5059", "635"], "{games:?}");
        assert_eq!(games[0].install_dir, Some(win_path("D:/Ubisoft/ACO")), "the Installs key wins over the uninstall entry");
        assert_eq!(games[1].title, "Rainbow Six Siege");
        assert_eq!(settings_game_path("misc:\n  game_installation_path: \"D:/Games/Ubisoft/\"\n"), Some(win_path("D:/Games/Ubisoft/")));
        assert_eq!(settings_game_path("misc: {}"), None);
    }
}
