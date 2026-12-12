//! Battle.net adapter (best effort): Blizzard games are found through their `Uninstall` registry entries
//! (publisher Blizzard Entertainment, `--uid=<product>` in the uninstall command). `product.db` is not parsed.
//! Launch/install by `battlenet://<PRODUCT>`.

use crate::reg::{self, Uninstall};
use crate::util::{exe_from_command, win_path};
use hex_core::{Game, LaunchCmd, LauncherInfo, LibrarySource, ScannedGame, Source, SourceError};
use std::path::PathBuf;

#[derive(Debug, Default, Clone)]
pub struct BattleNetSource;

impl BattleNetSource {
    pub fn new() -> Self {
        Self
    }

    fn exe() -> Option<PathBuf> {
        let from_handler = reg::protocol_command("battlenet").and_then(|c| exe_from_command(&c));
        let from_un = reg::uninstall_entries()
            .into_iter()
            .find(|u| u.key == "Battle.net")
            .and_then(|u| u.location)
            .map(|l| win_path(&l).join("Battle.net.exe"));
        let default = crate::util::program_files_x86().map(|p| p.join("Battle.net").join("Battle.net.exe"));
        from_handler.into_iter().chain(from_un).chain(default).find(|p| p.is_file())
    }
}

/// `--uid=wow --displayname=...` -> `wow`.
pub fn uid_from_uninstall(cmd: &str) -> Option<String> {
    let i = cmd.find("--uid=")? + 6;
    let rest = &cmd[i..];
    let end = rest.find(|c: char| c.is_whitespace() || c == '"').unwrap_or(rest.len());
    let uid = &rest[..end];
    (!uid.is_empty()).then(|| uid.to_string())
}

/// Product code accepted by `battlenet://` for a Blizzard uid.
pub fn protocol_code(uid: &str) -> String {
    match uid {
        "wow" | "wow_classic" | "wow_classic_era" => "WoW".into(),
        "prometheus" => "Pro".into(),
        "d3" => "D3".into(),
        "fen" => "Fen".into(),
        "osi" => "OSI".into(),
        "anbs" => "ANBS".into(),
        "hs_beta" | "hearthstone" => "WTCG".into(),
        "s1" => "S1".into(),
        "s2" => "S2".into(),
        "w3" => "W3".into(),
        "hero" => "Hero".into(),
        "viper" => "VIPR".into(),
        "odin" => "ODIN".into(),
        "lazarus" => "LAZR".into(),
        "fore" => "FORE".into(),
        "zeus" => "ZEUS".into(),
        other => other.to_uppercase(),
    }
}

pub fn games_from_uninstall(entries: &[Uninstall], dir_exists: impl Fn(&PathBuf) -> bool) -> Vec<ScannedGame> {
    let mut out: Vec<ScannedGame> = Vec::new();
    for u in entries {
        if !u.publisher.as_deref().is_some_and(|p| p.contains("Blizzard")) {
            continue;
        }
        let Some(uid) = u.uninstall.as_deref().and_then(uid_from_uninstall) else { continue };
        if uid == "battle.net" || out.iter().any(|g| g.native_id == uid) {
            continue;
        }
        let Some(dir) = u.location.as_deref().map(win_path).filter(|d| dir_exists(d)) else { continue };
        let mut g = ScannedGame::new(Source::BattleNet, uid, u.name.clone(), true);
        g.install_dir = Some(dir);
        g.size_bytes = u.size_kb.map(|k| k * 1024);
        out.push(g);
    }
    out.sort_by_key(|g| g.title.to_lowercase());
    out
}

impl LibrarySource for BattleNetSource {
    fn id(&self) -> Source {
        Source::BattleNet
    }
    fn detect(&self) -> LauncherInfo {
        let exe = Self::exe();
        LauncherInfo { installed: exe.is_some(), exe }
    }
    fn scan(&self) -> Result<Vec<ScannedGame>, SourceError> {
        Ok(games_from_uninstall(&reg::uninstall_entries(), |p| p.is_dir()))
    }
    fn launch_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        Ok(LaunchCmd::uri(format!("battlenet://{}", protocol_code(game.native_id()))))
    }
    fn install_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        self.launch_cmd(game)
    }
    fn open_launcher_cmd(&self) -> Result<LaunchCmd, SourceError> {
        let exe = Self::exe().ok_or(SourceError::NotInstalled)?;
        Ok(LaunchCmd::exe(exe.to_string_lossy(), vec![]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(key: &str, name: &str, cmd: &str, loc: &str) -> Uninstall {
        Uninstall {
            key: key.into(),
            name: name.into(),
            publisher: Some("Blizzard Entertainment".into()),
            uninstall: Some(cmd.into()),
            location: Some(loc.into()),
            ..Default::default()
        }
    }

    #[test]
    fn uid_and_codes() {
        let c = r#""C:\ProgramData\Battle.net\Agent\Blizzard Uninstaller.exe" --lang=enUS --uid=battle.net --displayname="Battle.net""#;
        assert_eq!(uid_from_uninstall(c).as_deref(), Some("battle.net"));
        assert_eq!(uid_from_uninstall("x --uid=wow"), Some("wow".into()));
        assert_eq!(uid_from_uninstall("nothing"), None);
        assert_eq!(protocol_code("prometheus"), "Pro");
        assert_eq!(protocol_code("newgame"), "NEWGAME");
    }

    #[test]
    fn games() {
        let v = vec![
            u("Battle.net", "Battle.net", "x --uid=battle.net", r"C:\bn"),
            u("Overwatch", "Overwatch 2", "x --uid=prometheus --lang=enUS", r"D:\Games\Overwatch"),
            u("Dup", "Overwatch 2 dup", "x --uid=prometheus", r"D:\Games\Overwatch"),
            u("Gone", "Gone", "x --uid=d3", r"D:\nope"),
            Uninstall { key: "k".into(), name: "Other".into(), publisher: Some("Valve".into()), ..Default::default() },
        ];
        let g = games_from_uninstall(&v, |p| p.to_string_lossy().contains("Overwatch"));
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].id(), "battlenet:prometheus");
    }
}
