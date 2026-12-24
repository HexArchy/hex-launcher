//! Humble App adapter, Windows. The app keeps its games in `%APPDATA%\Humble App\config.json` under `game-collection-4` and takes
//! `humble://launch|download|uninstall/<machine name>`.
//!
//! Sources: JosefNemec/PlayniteExtensions, HumbleLibrary (MIT): the file, its fields, the older layout without `filePath`, the links and
//! the registry key of the app; moraroy/NonSteamLaunchers-On-Steam-Deck (MIT) reads the same file.

use super::{add, by_title, env_dir, exe_inside, handler_exe, open, read_json, safe_id};
use crate::reg::{self, Hive};
use crate::report;
use crate::util::{kept, win_path};
use hex_core::{Game, LaunchCmd, LauncherInfo, LibrarySource, ScannedGame, Source, SourceError};
use serde_json::Value;
use std::path::PathBuf;

#[derive(Debug, Default, Clone)]
pub struct HumbleSource;

const KEY: &str = r"SOFTWARE\2f793df2-2969-529d-b0c0-7960ed40d70e";

fn exe() -> Option<PathBuf> {
    let from_key = [Hive::Cu, Hive::Lm].into_iter().filter_map(|h| reg::string(h, KEY, "InstallLocation")).map(|d| win_path(&d).join("Humble App.exe"));
    from_key.into_iter().find(|p| p.is_file()).or_else(|| handler_exe("humble"))
}

/// The games of `config.json` whose program is there.
pub fn games(config: &Value) -> Vec<ScannedGame> {
    let mut out = Vec::new();
    let Some(list) = config.get("game-collection-4").and_then(Value::as_array) else {
        report::problem("config.json (Humble App)", "no list of games");
        return out;
    };
    for e in list {
        let text = |k: &str| e.get(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
        if !matches!(text("status"), Some("downloaded" | "installed")) {
            continue;
        }
        report::read(1);
        let (Some(id), Some(title)) = (text("machineName").filter(|i| safe_id(i)), text("gameName")) else {
            report::dropped(text("gameName").unwrap_or("Humble game"), "no usable id or name");
            continue;
        };
        // installs of older versions of the app have the folder and the id apart
        let dir = text("filePath").map(win_path).or_else(|| text("downloadFilePath").map(|d| win_path(d).join(id)));
        let exe = dir.zip(text("executablePath").and_then(exe_inside)).map(|(d, x)| d.join(x)).filter(|p| kept(p));
        let Some(dir) = exe.as_deref().and_then(|p| p.parent()) else {
            report::dropped(title, "its program is missing");
            continue;
        };
        let mut g = ScannedGame::new(Source::Humble, id, title, true);
        g.install_dir = Some(dir.to_path_buf());
        add(&mut out, g, &kept);
    }
    by_title(out)
}

fn link(what: &str, id: &str) -> Result<LaunchCmd, SourceError> {
    if !safe_id(id) {
        return Err(SourceError::Unsupported(format!("bad Humble id: {id}")));
    }
    Ok(LaunchCmd::uri(format!("humble://{what}/{id}")))
}

pub fn uninstall_cmd(id: &str) -> Option<LaunchCmd> {
    link("uninstall", id).ok()
}

impl LibrarySource for HumbleSource {
    fn id(&self) -> Source {
        Source::Humble
    }
    fn detect(&self) -> LauncherInfo {
        let exe = exe();
        LauncherInfo { installed: exe.is_some(), exe }
    }
    fn scan(&self) -> Result<Vec<ScannedGame>, SourceError> {
        // without the app its games cannot start
        let Some(file) = exe().and_then(|_| env_dir("APPDATA")).map(|d| d.join("Humble App").join("config.json")) else { return Ok(Vec::new()) };
        report::path("config.json", &file);
        Ok(read_json(&file, "config.json (Humble App)").map(|v| games(&v)).unwrap_or_default())
    }
    fn launch_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        link("launch", game.native_id())
    }
    fn install_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        link("download", game.native_id())
    }
    fn open_launcher_cmd(&self) -> Result<LaunchCmd, SourceError> {
        open(exe())
    }
}

#[cfg(test)]
mod tests {
    use super::super::testdir::{junk, Dir};
    use super::*;

    #[test]
    fn games_of_the_config() {
        let d = Dir::new("humble");
        d.put("Forager/bin/Forager.exe", "x");
        d.put("old/minit_trove/Minit.exe", "x");
        d.put("outside.exe", "x");
        let json = format!(
            r#"{{"settings":{{}},"user":{{"token":"never read"}},"game-collection-4":[
              {{"status":"installed","gameName":"Forager","machineName":"forager_trove","filePath":{0},"executablePath":"bin/Forager.exe","fileSize":"x"}},
              {{"status":"downloaded","gameName":"Minit","machineName":"minit_trove","filePath":"","downloadFilePath":{1},"executablePath":"Minit.exe"}},
              {{"status":"available","gameName":"Not here","machineName":"nothere"}},
              {{"status":"installed","gameName":"Out","machineName":"out","filePath":{0},"executablePath":"../outside.exe"}},
              {{"status":"installed","gameName":"Bad id","machineName":"a/../b","filePath":{0},"executablePath":"bin/Forager.exe"}},
              {{"status":"installed","gameName":7,"machineName":[],"filePath":{{}}}}, null, 5]}}"#,
            d.json("Forager"),
            d.json("old")
        );
        let g = games(&serde_json::from_str(&json).unwrap());
        assert_eq!(
            g.iter().map(|g| (g.id(), g.title.as_str())).collect::<Vec<_>>(),
            [("humble:forager_trove".into(), "Forager"), ("humble:minit_trove".to_string(), "Minit")]
        );
        assert_eq!(g[0].install_dir, Some(d.join("Forager").join("bin")));
        for (i, j) in junk().into_iter().enumerate() {
            if let Some(v) = read_json(&d.put(&format!("j{i}"), j), "x") {
                assert!(games(&v).is_empty());
            }
        }
    }

    #[test]
    fn a_game_on_a_missing_drive_is_kept() {
        let Some(root) = hex_platform::drives::unused_root() else { return };
        let v = serde_json::json!({"game-collection-4": [{"status": "installed", "gameName": "Forager", "machineName": "f", "filePath": root.join("Forager"), "executablePath": "F.exe"}]});
        assert_eq!(games(&v).iter().map(|g| g.install_dir.clone()).collect::<Vec<_>>(), [Some(root.join("Forager"))]);
    }

    #[test]
    fn links() {
        assert_eq!(link("launch", "forager_trove"), Ok(LaunchCmd::uri("humble://launch/forager_trove")));
        assert!(link("launch", "a&b").is_err() && uninstall_cmd("a/b").is_none());
    }
}
