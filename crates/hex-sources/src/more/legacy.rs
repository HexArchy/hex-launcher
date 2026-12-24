//! Legacy Games adapter, Windows. Its launcher notes each installed game in `HKCU\Software\Legacy Games\<game>`: `InstallerUUID`,
//! `ProductName`, `InstDir`, `GameExe`. The games have no copy protection and start by their own program; each has an `Uninstall.exe`.
//!
//! Source: Jeshibu/PlayniteExtensions, LegacyGamesLibrary (MIT).

use super::{add, by_title, exe_inside, no_link, open, run, run_hinted, safe_id};
use crate::reg::{self, Hive};
use crate::report;
use crate::util::{exe_from_command, win_path};
use hex_core::{Game, LaunchCmd, LauncherInfo, LibrarySource, ScannedGame, Source, SourceError};
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Clone)]
pub struct LegacySource;

const KEY: &str = r"Software\Legacy Games";

fn exe() -> Option<PathBuf> {
    let icons = reg::uninstall_entries().into_iter().filter(|u| u.name.starts_with("Legacy Games Launcher")).filter_map(|u| exe_from_command(&u.icon?));
    icons.filter_map(|p| Some(p.parent()?.join("Legacy Games Launcher.exe"))).find(|p| p.is_file())
}

/// The values of one registry key.
#[derive(Debug, Default, Clone)]
pub struct Entry {
    pub uuid: String,
    pub name: String,
    pub dir: String,
    pub exe: String,
}

/// `exists` answers for files and folders alike.
pub fn games(list: &[Entry], exists: impl Fn(&Path) -> bool) -> Vec<ScannedGame> {
    let mut out = Vec::new();
    for e in list {
        report::read(1);
        let id = e.uuid.trim_matches(['{', '}', ' ']).to_ascii_lowercase();
        let Some(rel) = exe_inside(&e.exe).filter(|r| safe_id(&id) && !e.dir.trim().is_empty() && exists(&win_path(&e.dir).join(r))) else {
            report::dropped(&e.name, "no id, or its program is missing");
            continue;
        };
        let mut g = ScannedGame::new(Source::Legacy, id, e.name.trim(), true);
        g.exe_hint = Some(rel.to_string_lossy().into_owned());
        g.install_dir = Some(win_path(&e.dir));
        add(&mut out, g, &exists);
    }
    by_title(out)
}

fn installed() -> Vec<ScannedGame> {
    let keys = reg::subkeys(Hive::Cu, KEY);
    report::key("registry", &format!("games of Legacy Games ({})", keys.len()), !keys.is_empty());
    let entry = |k: &String| {
        let v = |n: &str| reg::string(Hive::Cu, &format!(r"{KEY}\{k}"), n).unwrap_or_default();
        Entry { uuid: v("InstallerUUID"), name: v("ProductName"), dir: v("InstDir"), exe: v("GameExe") }
    };
    games(&keys.iter().map(entry).collect::<Vec<_>>(), |p| p.exists())
}

/// The game's own uninstaller.
pub fn uninstall_cmd(id: &str) -> Option<LaunchCmd> {
    let dir = installed().into_iter().find(|g| g.native_id == id)?.install_dir?;
    dir.join("Uninstall.exe").is_file().then(|| run(&dir, Path::new("Uninstall.exe"), vec![]))
}

impl LibrarySource for LegacySource {
    fn id(&self) -> Source {
        Source::Legacy
    }
    fn detect(&self) -> LauncherInfo {
        let exe = exe();
        LauncherInfo { installed: exe.is_some(), exe }
    }
    fn scan(&self) -> Result<Vec<ScannedGame>, SourceError> {
        Ok(installed())
    }
    fn launch_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        run_hinted(game)
    }
    fn install_cmd(&self, _: &Game) -> Result<LaunchCmd, SourceError> {
        Err(no_link("Legacy Games"))
    }
    fn open_launcher_cmd(&self) -> Result<LaunchCmd, SourceError> {
        open(exe())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn games_of_the_registry() {
        let e = |uuid: &str, name: &str, dir: &str, exe: &str| Entry { uuid: uuid.into(), name: name.into(), dir: dir.into(), exe: exe.into() };
        let id = "0E1B8B2C-1111-2222-3333-444455556666";
        let list = [
            e(&format!("{{{id}}}"), "Luxor", "C:/Program Files (x86)/Legacy Games/Luxor", "Luxor.exe"),
            e(id, "Luxor twice", "C:/L/Luxor", "Luxor.exe"),
            e("", "No id", "C:/L/x", "x.exe"),
            e("a-1", "Outside", "C:/L/x", r"..\..\Windows\notepad.exe"),
            e("a-2", "Gone", "C:/gone", "x.exe"),
            e("a-3", "", "C:/L/x", "x.exe"),
            e("a-4", "No folder", "", "x.exe"),
            Entry::default(),
        ];
        let g = games(&list, |p| !p.to_string_lossy().contains("gone") && !p.ends_with(".egstore"));
        assert_eq!(g.iter().map(|g| (g.id(), g.title.as_str())).collect::<Vec<_>>(), [(format!("legacy:{}", id.to_lowercase()), "Luxor")]);
        let Ok(LaunchCmd::Exe { exe, .. }) = run_hinted(&Game::merge(g[0].clone(), &hex_core::UserState::default())) else { panic!() };
        assert_eq!(PathBuf::from(exe), win_path("C:/Program Files (x86)/Legacy Games/Luxor").join("Luxor.exe"));
    }
}
