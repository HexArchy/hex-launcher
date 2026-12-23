//! VK Play Game Center (formerly MY.GAMES and Mail.ru Games) adapter, Windows. Its installed games stand in the Windows uninstall list,
//! each with a command that is a link of the client: `mailrugames://uninstall/0.1177?controlpanel=1` or the same with `vkplay://`.
//! The number is the game's id for every other link too, and the client does the sign-in, the updates and the start.
//!
//! Sources: the uninstall commands as listed on advanceduninstaller.com (Warface and others), the client's folder and uninstall key in
//! HobbitMage/playnite-library-vkplay (MIT), `vkplay://play/0.<id>` in moraroy/NonSteamLaunchers-On-Steam-Deck (MIT).

use super::{add, by_title, env_dir, handler_exe, no_link, open};
use crate::reg::{self, Uninstall};
use crate::report;
use crate::util::win_path;
use hex_core::{Game, LaunchCmd, LauncherInfo, LibrarySource, ScannedGame, Source, SourceError};
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Clone)]
pub struct VkPlaySource;

const SCHEMES: [&str; 2] = ["vkplay", "mailrugames"];

fn exe() -> Option<PathBuf> {
    let from_un = reg::uninstall_entries().into_iter().find(|u| u.key == "GameCenter").and_then(|u| u.location).map(|l| win_path(&l).join("GameCenter.exe"));
    let default = env_dir("LOCALAPPDATA").map(|d| d.join("GameCenter").join("GameCenter.exe"));
    from_un.into_iter().chain(default).find(|p| p.is_file()).or_else(|| SCHEMES.iter().find_map(|s| handler_exe(s)))
}

/// `0.1177`: digits, a dot, digits.
fn safe_id(id: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.len() <= 12 && s.bytes().all(|b| b.is_ascii_digit());
    id.split_once('.').is_some_and(|(a, b)| digits(a) && digits(b))
}

/// The game's id in an uninstall command.
pub fn game_id(cmd: &str) -> Option<String> {
    let low = cmd.to_ascii_lowercase();
    let at = SCHEMES.iter().find_map(|s| {
        let link = format!("{s}://uninstall/");
        low.find(&link).map(|i| i + link.len())
    })?;
    let id: String = low[at..].chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    safe_id(&id).then_some(id)
}

pub fn games(uninstall: &[Uninstall], exists: impl Fn(&Path) -> bool) -> Vec<ScannedGame> {
    let mut out = Vec::new();
    for u in uninstall {
        let Some(id) = u.uninstall.as_deref().and_then(game_id) else { continue };
        report::read(1);
        let mut g = ScannedGame::new(Source::VkPlay, id, u.name.trim(), true);
        g.install_dir = u.location.as_deref().filter(|l| !l.trim_matches([' ', '"']).is_empty()).map(win_path);
        g.size_bytes = u.size_kb.filter(|k| *k > 0).map(|k| k * 1024);
        add(&mut out, g, &exists);
    }
    by_title(out)
}

/// The scheme this PC has a program for: older clients know only the Mail.ru one.
fn scheme() -> &'static str {
    SCHEMES.into_iter().find(|s| handler_exe(s).is_some()).unwrap_or(SCHEMES[0])
}

fn link(scheme: &str, what: &str, id: &str) -> Result<LaunchCmd, SourceError> {
    if !safe_id(id) {
        return Err(SourceError::Unsupported(format!("bad VK Play id: {id}")));
    }
    Ok(LaunchCmd::uri(format!("{scheme}://{what}/{id}")))
}

/// The client asks before it removes the game.
pub fn uninstall_cmd(id: &str) -> Option<LaunchCmd> {
    link(scheme(), "uninstall", id).ok()
}

impl LibrarySource for VkPlaySource {
    fn id(&self) -> Source {
        Source::VkPlay
    }
    fn detect(&self) -> LauncherInfo {
        let exe = exe();
        LauncherInfo { installed: exe.is_some(), exe }
    }
    fn scan(&self) -> Result<Vec<ScannedGame>, SourceError> {
        // without the client its games cannot start
        if exe().is_none() {
            return Ok(Vec::new());
        }
        let out = games(&reg::uninstall_entries(), |p| p.exists());
        report::key("registry", "uninstall entries of VK Play games", !out.is_empty());
        Ok(out)
    }
    fn launch_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        link(scheme(), "play", game.native_id())
    }
    fn install_cmd(&self, _: &Game) -> Result<LaunchCmd, SourceError> {
        Err(no_link("VK Play"))
    }
    fn open_launcher_cmd(&self) -> Result<LaunchCmd, SourceError> {
        open(exe())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(name: &str, cmd: &str, loc: Option<&str>) -> Uninstall {
        Uninstall { key: name.into(), name: name.into(), uninstall: Some(cmd.into()), location: loc.map(Into::into), size_kb: Some(2), ..Default::default() }
    }

    #[test]
    fn games_of_the_uninstall_list() {
        let list = [
            u("VK Play Игровой центр", r#""C:\Users\u\AppData\Local\GameCenter\GameCenter.exe" -cp -uninstall"#, Some("C:/Users/u/AppData/Local/GameCenter")),
            u("Warface", "mailrugames://uninstall/0.1177?controlpanel=1", Some("D:/GamesMailRu/Warface")),
            u("Атомное сердце", r#""C:\Windows\system32\rundll32.exe" url.dll,FileProtocolHandler vkplay://uninstall/0.2013191?controlpanel=1"#, None),
            u("Warface again", "vkplay://uninstall/0.1177", None),
            u("Gone", "vkplay://uninstall/0.5", Some("D:/gone")),
            u("Steam copy", "vkplay://uninstall/0.6", Some("E:/SteamLibrary/steamapps/common/X")),
            u("Hostile", "vkplay://uninstall/0.1/../../x", None),
            u("No number", "vkplay://uninstall/abc", None),
            u("Other", r"D:\Other\unins000.exe", Some("D:/Other")),
        ];
        let g = games(&list, |p| !p.to_string_lossy().contains("gone") && !p.ends_with(".egstore"));
        let got: Vec<_> = g.iter().map(|g| (g.id(), g.title.as_str())).collect();
        // the id of the hostile entry ends where the digits end, so nothing of the rest reaches a link
        assert_eq!(got, [("vkplay:0.1".into(), "Hostile"), ("vkplay:0.1177".into(), "Warface"), ("vkplay:0.2013191".to_string(), "Атомное сердце")]);
        assert_eq!((g[1].install_dir.clone(), g[1].size_bytes), (Some(win_path("D:/GamesMailRu/Warface")), Some(2048)));
    }

    #[test]
    fn links() {
        assert_eq!(link("vkplay", "play", "0.1177"), Ok(LaunchCmd::uri("vkplay://play/0.1177")));
        for bad in ["", "1177", "0.", ".5", "0.1/x", "0.1.2", "0.1?x=1", "0.99999999999999"] {
            assert!(link("vkplay", "play", bad).is_err() && uninstall_cmd(bad).is_none(), "{bad}");
        }
    }
}
