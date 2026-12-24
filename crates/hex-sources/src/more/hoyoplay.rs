//! HoYoPlay adapter, Windows. The launcher notes each installed game in the registry of the user:
//! `HKCU\Software\Cognosphere\HYP\<version>\<game>` (world) and `HKCU\Software\miHoYo\HYP\<version>\<game>` (China), value
//! `GameInstallPath`. It has no link that starts a game, so the game's own program is started, as other launchers do; a game Hex does not
//! know by name opens in HoYoPlay (`launcher.exe --game=<game>`). These games ask Windows for administrator rights by themselves.
//!
//! Sources: Scighost/Starward (MIT) for the keys, the game codes and the names of the programs; moraroy/NonSteamLaunchers-On-Steam-Deck
//! (MIT) for `--game=` and the launcher's folder.

use super::{add, by_title, no_link, open, run, safe_id};
use crate::reg::{self, Hive};
use crate::report;
use crate::util::{is_away, kept, win_path};
use hex_core::{Game, LaunchCmd, LauncherInfo, LibrarySource, ScannedGame, Source, SourceError};
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Clone)]
pub struct HoyoplaySource;

const KEYS: [&str; 2] = [r"Software\Cognosphere\HYP", r"Software\miHoYo\HYP"];

/// Game code, name, program.
const GAMES: [(&str, &str, &str); 5] = [
    ("hk4e", "Genshin Impact", "GenshinImpact.exe"),
    ("hkrpg", "Honkai: Star Rail", "StarRail.exe"),
    ("bh3", "Honkai Impact 3rd", "BH3.exe"),
    ("nap", "Zenless Zone Zero", "ZenlessZoneZero.exe"),
    ("hyg", "Petit Planet", "PetitPlanet.exe"),
];

/// `hk4e_cn` -> name and program. The Chinese edition is a game of its own with accounts of its own.
fn known(biz: &str) -> Option<(String, &'static str)> {
    let (code, region) = biz.split_once('_')?;
    let (_, title, exe) = GAMES.iter().find(|g| g.0 == code)?;
    let china = region.starts_with("cn") || region.starts_with("bili");
    let exe = if code == "hk4e" && china { "YuanShen.exe" } else { exe };
    Some((if china { format!("{title} (CN)") } else { title.to_string() }, exe))
}

fn exe() -> Option<PathBuf> {
    let from_un =
        reg::uninstall_entries().into_iter().filter(|u| u.key.starts_with("HYP_")).filter_map(|u| u.location).map(|l| win_path(&l).join("launcher.exe"));
    let default = crate::util::program_files().map(|p| p.join("HoYoPlay").join("launcher.exe"));
    from_un.chain(default).find(|p| p.is_file())
}

/// Games from `(game, GameInstallPath)`. `exists` answers for files and folders alike.
pub fn games(list: &[(String, String)], exists: impl Fn(&Path) -> bool) -> Vec<ScannedGame> {
    let mut out = Vec::new();
    for (biz, path) in list {
        report::read(1);
        if !safe_id(biz) || path.trim().is_empty() {
            report::dropped(biz, "no folder or a bad name");
            continue;
        }
        let dir = win_path(path);
        let (title, exe) = match known(biz) {
            // the launcher keeps the folder it would install to: only the program tells that the game is there
            Some((_, exe)) if !exists(&dir.join(exe)) => {
                report::dropped(biz, "its program is not in the folder");
                continue;
            }
            Some((t, exe)) => (t, Some(exe)),
            None => (dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), None),
        };
        let mut g = ScannedGame::new(Source::Hoyoplay, biz.as_str(), title, true);
        g.exe_hint = exe.map(Into::into);
        g.install_dir = Some(dir);
        add(&mut out, g, &exists);
    }
    by_title(out)
}

/// On a missing drive nothing tells an installed game from a folder that was only chosen. Without a title it stays only when the library
/// knew it.
fn unsure(mut games: Vec<ScannedGame>) -> Vec<ScannedGame> {
    for g in games.iter_mut().filter(|g| g.install_dir.as_deref().is_some_and(is_away)) {
        g.title.clear();
    }
    games
}

fn start(launcher: Option<PathBuf>, game: &Game) -> Result<LaunchCmd, SourceError> {
    let biz = game.native_id();
    if let (Some((_, exe)), Some(dir)) = (known(biz), &game.install_dir) {
        return Ok(run(dir, Path::new(exe), vec![]));
    }
    if !safe_id(biz) {
        return Err(SourceError::Unsupported(format!("bad HoYoPlay game: {biz}")));
    }
    Ok(LaunchCmd::exe(launcher.ok_or(SourceError::NotInstalled)?.to_string_lossy(), vec![format!("--game={biz}")]))
}

impl LibrarySource for HoyoplaySource {
    fn id(&self) -> Source {
        Source::Hoyoplay
    }
    fn detect(&self) -> LauncherInfo {
        let exe = exe();
        LauncherInfo { installed: exe.is_some(), exe }
    }
    fn scan(&self) -> Result<Vec<ScannedGame>, SourceError> {
        let mut list = Vec::new();
        for base in KEYS {
            for version in reg::subkeys(Hive::Cu, base) {
                for biz in reg::subkeys(Hive::Cu, &format!(r"{base}\{version}")) {
                    if let Some(dir) = reg::string(Hive::Cu, &format!(r"{base}\{version}\{biz}"), "GameInstallPath") {
                        list.push((biz, dir));
                    }
                }
            }
        }
        report::key("registry", "games of HoYoPlay", !list.is_empty());
        Ok(unsure(games(&list, kept)))
    }
    fn launch_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        start(exe(), game)
    }
    fn install_cmd(&self, _: &Game) -> Result<LaunchCmd, SourceError> {
        Err(no_link("HoYoPlay"))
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
        let list: Vec<(String, String)> = [
            ("hk4e_global", "D:/HoYo/Genshin Impact game"),
            ("hk4e_cn", "D:/HoYo/Yuan"),
            ("nap_global", "D:/HoYo/planned"),
            ("newgame_global", "D:/HoYo/New Game"),
            ("hkrpg_global", ""),
            ("bad/../id", "D:/HoYo/x"),
            ("hk4e_global", "D:/HoYo/again"),
        ]
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .to_vec();
        let g = games(&list, |p| !p.to_string_lossy().contains("planned") && !p.ends_with(".egstore"));
        let got: Vec<_> = g.iter().map(|g| (g.native_id.as_str(), g.title.as_str(), g.exe_hint.as_deref())).collect();
        assert_eq!(
            got,
            [
                ("hk4e_global", "Genshin Impact", Some("GenshinImpact.exe")),
                ("hk4e_cn", "Genshin Impact (CN)", Some("YuanShen.exe")),
                ("newgame_global", "New Game", None)
            ]
        );
    }

    #[test]
    fn a_missing_drive_does_not_tell_what_was_installed() {
        let Some(root) = hex_platform::drives::unused_root() else { return };
        let g = unsure(games(&[("nap_global".into(), root.join("HoYo").to_string_lossy().into_owned())], kept));
        assert_eq!(g.iter().map(|g| (g.native_id.as_str(), g.title.as_str())).collect::<Vec<_>>(), [("nap_global", "")]);
    }

    #[test]
    fn starts_the_game_or_opens_the_launcher_at_it() {
        let game = |id: &str| {
            let mut g = ScannedGame::new(Source::Hoyoplay, id, "x", true);
            g.install_dir = Some(win_path("D:/HoYo/G"));
            Game::merge(g, &hex_core::UserState::default())
        };
        let Ok(LaunchCmd::Exe { exe, args, cwd }) = start(None, &game("hkrpg_global")) else { panic!() };
        assert_eq!((PathBuf::from(exe), args.len(), cwd.map(PathBuf::from)), (win_path("D:/HoYo/G").join("StarRail.exe"), 0, Some(win_path("D:/HoYo/G"))));
        let Ok(LaunchCmd::Exe { args, .. }) = start(Some("launcher.exe".into()), &game("newgame_global")) else { panic!() };
        assert_eq!(args, ["--game=newgame_global"]);
        assert_eq!(start(None, &game("newgame_global")), Err(SourceError::NotInstalled));
        assert!(start(Some("launcher.exe".into()), &game("a b")).is_err());
    }
}
