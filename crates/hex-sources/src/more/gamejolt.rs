//! Game Jolt adapter, Windows. The app keeps two JSON files in `%LOCALAPPDATA%\game-jolt-client\User Data\Default`: `games.wttf` (names)
//! and `packages.wttf` (what is installed where, and which program belongs to which system). A package's files lie in `data` below its
//! folder; newer ones describe themselves in a `.manifest`. Game Jolt has no link that starts a game, so its program is started.
//!
//! Source: Mrxx99/Playnite.GameJoltLibrary (MIT) for the files, their fields and the choice of the program.

use super::{add, by_title, env_dir, exe_inside, inside, no_link, open, read_file, read_json, run_hinted};
use crate::reg::{self, Uninstall};
use crate::report;
use crate::util::{exe_from_command, is_away, kept, win_path};
use hex_core::{Game, LaunchCmd, LauncherInfo, LibrarySource, ScannedGame, Source, SourceError};
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Clone)]
pub struct GamejoltSource;

const EXE: &str = "GameJoltClient.exe";

fn client(list: &[Uninstall]) -> Option<PathBuf> {
    list.iter().filter(|u| u.name.to_ascii_lowercase().contains("game jolt")).find_map(|u| {
        let by_location = u.location.as_deref().map(|l| win_path(l).join(EXE));
        let by_icon = u.icon.as_deref().and_then(exe_from_command).filter(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(EXE)));
        by_location.into_iter().chain(by_icon).find(|p| p.is_file())
    })
}

/// An id as a number or a string of digits.
fn number(v: Option<&Value>) -> Option<String> {
    let s = match v? {
        Value::Number(n) => n.as_u64()?.to_string(),
        Value::String(s) => s.trim().to_string(),
        _ => return None,
    };
    (!s.is_empty() && s.len() <= 20 && s.bytes().all(|b| b.is_ascii_digit())).then_some(s)
}

/// The program of a package, relative to its folder: the 64-bit one first, then what the `.manifest` names.
fn program(p: &Value, dir: &Path) -> Option<PathBuf> {
    let options = p.get("launch_options").and_then(Value::as_array).into_iter().flatten();
    let mut windows: Vec<(bool, PathBuf)> = options
        .filter_map(|o| {
            let os = o.get("os")?.as_str()?.to_ascii_lowercase();
            let exe = exe_inside(o.get("executable_path")?.as_str()?)?;
            os.contains("windows").then(|| (!os.contains("64"), Path::new("data").join(exe)))
        })
        .collect();
    windows.sort_by_key(|w| w.0);
    if is_away(dir) {
        return windows.into_iter().next().map(|w| w.1);
    }
    let there = |r: &PathBuf| dir.join(r).is_file();
    windows.into_iter().map(|w| w.1).find(there).or_else(|| {
        let m: Value = serde_json::from_str(&read_file(&dir.join(".manifest"), ".manifest (Game Jolt)")?).ok()?;
        let text = |p: &str| m.pointer(p).and_then(Value::as_str);
        text("/os").filter(|o| o.to_ascii_lowercase().contains("windows"))?;
        Some(inside(text("/gameInfo/dir")?)?.join(exe_inside(text("/launchOptions/executable")?)?)).filter(there)
    })
}

pub fn games(games: &Value, packages: &Value) -> Vec<ScannedGame> {
    let mut out = Vec::new();
    let Some(list) = packages.get("objects").and_then(Value::as_object) else {
        report::problem("packages.wttf (Game Jolt)", "no list of packages");
        return out;
    };
    for p in list.values() {
        report::read(1);
        let Some(id) = number(p.get("game_id")) else { continue };
        let name = |v: Option<&Value>| v.and_then(|v| v.get("title")).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
        let title = name(games.get("objects").and_then(|o| o.get(&id))).or_else(|| name(Some(p))).unwrap_or_else(|| format!("Game Jolt {id}"));
        let dir = p.get("install_dir").and_then(Value::as_str).filter(|d| !d.trim().is_empty()).map(win_path);
        let Some((dir, exe)) = dir.map(|d| (program(p, &d), d)).filter(|(x, d)| x.is_some() || is_away(d)).map(|(x, d)| (d, x)) else {
            report::dropped(&title, "its program is missing");
            continue;
        };
        let mut g = ScannedGame::new(Source::Gamejolt, id, title, true);
        g.exe_hint = exe.map(|e| e.to_string_lossy().into_owned());
        g.install_dir = Some(dir);
        add(&mut out, g, &kept);
    }
    by_title(out)
}

impl LibrarySource for GamejoltSource {
    fn id(&self) -> Source {
        Source::Gamejolt
    }
    fn detect(&self) -> LauncherInfo {
        let exe = client(&reg::uninstall_entries());
        LauncherInfo { installed: exe.is_some(), exe }
    }
    fn scan(&self) -> Result<Vec<ScannedGame>, SourceError> {
        let Some(dir) = env_dir("LOCALAPPDATA").map(|d| d.join("game-jolt-client").join("User Data").join("Default")) else { return Ok(Vec::new()) };
        report::path("Game Jolt data", &dir);
        let Some(packages) = read_json(&dir.join("packages.wttf"), "packages.wttf (Game Jolt)") else { return Ok(Vec::new()) };
        // without the names the packages still have their own
        let names = read_json(&dir.join("games.wttf"), "games.wttf (Game Jolt)").unwrap_or_default();
        Ok(games(&names, &packages))
    }
    fn launch_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        run_hinted(game)
    }
    fn install_cmd(&self, _: &Game) -> Result<LaunchCmd, SourceError> {
        Err(no_link("Game Jolt"))
    }
    fn open_launcher_cmd(&self) -> Result<LaunchCmd, SourceError> {
        open(client(&reg::uninstall_entries()))
    }
}

#[cfg(test)]
mod tests {
    use super::super::testdir::{junk, Dir};
    use super::*;
    use hex_core::UserState;

    #[test]
    fn a_game_on_a_missing_drive_is_kept() {
        let Some(root) = hex_platform::drives::unused_root() else { return };
        let v = serde_json::json!({"objects": {
            "1": {"game_id": 1, "title": "A", "install_dir": root.join("a"), "launch_options": [{"os": "windows", "executable_path": "A.exe"}]},
            "2": {"game_id": 2, "title": "B", "install_dir": root.join("b"), "launch_options": []}}});
        let got: Vec<_> = games(&Value::Null, &v).into_iter().map(|g| (g.title, g.exe_hint.is_some())).collect();
        assert_eq!(got, [("A".to_string(), true), ("B".to_string(), false)]);
    }

    #[test]
    fn games_of_the_packages() {
        let d = Dir::new("gamejolt");
        for f in ["a/data/A.exe", "a/data/A64.exe", "b/files/sub/B.exe", "c/data/C.sh", "e.exe"] {
            d.put(f, "x");
        }
        d.put("b/.manifest", r#"{"version":2,"gameInfo":{"dir":"files","uid":"1"},"launchOptions":{"executable":"sub/B.exe"},"os":"windows","arch":"64"}"#);
        d.put("f/.manifest", r#"{"gameInfo":{"dir":"../a"},"launchOptions":{"executable":"data/A.exe"},"os":"windows"}"#);
        let names: Value = serde_json::from_str(r#"{"version":1,"objects":{"11":{"id":11,"title":"Alpha"},"22":{"title":""},"33":null}}"#).unwrap();
        let packages: Value = serde_json::from_str(&format!(
            r#"{{"objects":{{
              "1":{{"game_id":11,"install_dir":{},"launch_options":[{{"os":"linux","executable_path":"A"}},{{"os":"windows","executable_path":"A.exe"}},{{"os":"windows_64","executable_path":"A64.exe"}}]}},
              "2":{{"game_id":"22","title":"Beta","install_dir":{},"launch_options":[]}},
              "3":{{"game_id":33,"title":"Linux only","install_dir":{},"launch_options":[{{"os":"linux","executable_path":"C.sh"}}]}},
              "4":{{"game_id":44,"title":"Evil","install_dir":{},"launch_options":[{{"os":"windows","executable_path":"../../e.exe"}}]}},
              "5":{{"game_id":-5}}, "6":null, "7":{{"game_id":"1/2"}},
              "8":{{"game_id":55,"title":"Evil too","install_dir":{},"launch_options":"x"}}}}}}"#,
            d.json("a"),
            d.json("b"),
            d.json("c"),
            d.json("a"),
            d.json("f")
        ))
        .unwrap();
        let g = games(&names, &packages);
        assert_eq!(g.iter().map(|g| (g.id(), g.title.as_str())).collect::<Vec<_>>(), [("gamejolt:11".into(), "Alpha"), ("gamejolt:22".to_string(), "Beta")]);
        let start = |i: usize| run_hinted(&Game::merge(g[i].clone(), &UserState::default())).unwrap();
        let LaunchCmd::Exe { exe, .. } = start(0) else { panic!() };
        assert_eq!(PathBuf::from(exe), d.join("a").join("data").join("A64.exe"));
        let LaunchCmd::Exe { exe, cwd, .. } = start(1) else { panic!() };
        assert_eq!(
            (PathBuf::from(exe), cwd.map(PathBuf::from)),
            (d.join("b").join("files").join("sub").join("B.exe"), Some(d.join("b").join("files").join("sub")))
        );
        for (i, j) in junk().into_iter().enumerate() {
            if let Some(v) = read_json(&d.put(&format!("j{i}"), j), "x") {
                assert!(games(&v, &v).is_empty() && games(&v, &packages).len() == 2);
            }
        }
    }
}
