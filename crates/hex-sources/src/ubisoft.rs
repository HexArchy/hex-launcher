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
        let from_un = reg::uninstall_entries()
            .into_iter()
            .find(|u| u.key == "Uplay")
            .and_then(|u| u.location)
            .map(|l| win_path(&l).join("UbisoftConnect.exe"));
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
    let title = un
        .map(|u| u.name.clone())
        .or_else(|| dir.file_name().map(|n| n.to_string_lossy().into_owned()))?;
    let mut g = ScannedGame::new(Source::Ubisoft, id, title, true);
    g.install_dir = Some(dir);
    g.size_bytes = un.and_then(|u| u.size_kb).map(|k| k * 1024);
    Some(g)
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
        let mut out: Vec<ScannedGame> = Vec::new();
        for base in INSTALLS {
            for id in reg::subkeys(Hive::Lm, base) {
                if out.iter().any(|g| g.native_id == id) {
                    continue;
                }
                let Some(dir) = reg::string(Hive::Lm, &format!(r"{base}\{id}"), "InstallDir") else { continue };
                if let Some(g) = make_game(&id, &dir, &un, |p| p.is_dir()) {
                    out.push(g);
                }
            }
        }
        out.sort_by_key(|g| g.title.to_lowercase());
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
        let un = vec![Uninstall {
            key: "Uplay Install 5059".into(),
            name: "Assassin's Creed Odyssey".into(),
            size_kb: Some(100),
            ..Default::default()
        }];
        let (aco, fc6) = if cfg!(windows) { (r"D:\Ubisoft\ACO\", r"D:\Ubisoft\Far Cry 6") } else { ("/games/Ubisoft/ACO/", "/games/Ubisoft/Far Cry 6") };
        let g = make_game("5059", aco, &un, |_| true).unwrap();
        assert_eq!(g.title, "Assassin's Creed Odyssey");
        assert_eq!(g.size_bytes, Some(102400));
        assert_eq!(g.id(), "ubisoft:5059");
        let g = make_game("1", fc6, &[], |_| true).unwrap();
        assert_eq!(g.title, "Far Cry 6");
        assert!(make_game("1", r"D:\x", &[], |_| false).is_none());
    }
}
