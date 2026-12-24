//! IndieGala Client adapter, Windows. The client lists what it installed in `%APPDATA%\IGClient\storage\installed.json`: the name, the
//! folder it installs into and the program below it. It has no link that starts a game, so the program is started, as the client does.
//! The games have no copy protection. Its `playtime` is left alone: no source says what it counts.
//!
//! Sources: Lacro59/playnite-indiegala-plugin (MIT) for the file, its fields and the registry key of the client;
//! moraroy/NonSteamLaunchers-On-Steam-Deck (MIT) for the cases where the program's first folder differs from the game's.

use super::{add, by_title, env_dir, exe_inside, inside, no_link, open, read_json, run, safe_id};
use crate::reg::{self, Hive};
use crate::report;
use crate::util::{kept, split_args, win_path};
use hex_core::{Game, LaunchCmd, LauncherInfo, LibrarySource, ScannedGame, Source, SourceError};
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Clone)]
pub struct IndiegalaSource;

const KEY: &str = r"SOFTWARE\6f4f090a-db12-53b6-ac44-9ecdb7703b4a";

fn exe() -> Option<PathBuf> {
    let at = |h: Hive| {
        let name = reg::string(h, KEY, "ShortcutName").and_then(|n| exe_inside(&format!("{n}.exe"))).unwrap_or_else(|| "IGClient.exe".into());
        Some(win_path(&reg::string(h, KEY, "InstallLocation")?).join(name))
    };
    [Hive::Cu, Hive::Lm].into_iter().filter_map(at).find(|p| p.is_file())
}

/// Folder of the game and its program in it.
fn locate(root: &Path, slug: &str, exe: &str) -> Option<(PathBuf, PathBuf)> {
    let rel = exe_inside(exe)?;
    let slug = inside(slug).filter(|s| s.components().count() == 1);
    let mut parts = rel.components();
    let first = parts.next().map(|c| PathBuf::from(c.as_os_str()));
    let rest = Some(parts.as_path().to_path_buf()).filter(|p| !p.as_os_str().is_empty());
    let tries = [(slug.clone(), Some(rel.clone())), (slug, rest.clone()), (first.filter(|_| rest.is_some()), rest)];
    tries.into_iter().filter_map(|(d, r)| Some((root.join(d?), r?))).find(|(d, r)| kept(&d.join(r)))
}

/// The games of `installed.json` with the arguments of their programs.
pub fn games(list: &Value) -> Vec<(ScannedGame, Vec<String>)> {
    let mut out: Vec<(ScannedGame, Vec<String>)> = Vec::new();
    let Some(list) = list.as_array() else {
        report::problem("installed.json (IndieGala)", "not a list");
        return out;
    };
    for e in list {
        report::read(1);
        let text = |p: &str| e.pointer(p).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
        let slug = text("/target/item_data/slugged_name").unwrap_or_default();
        let id = text("/target/item_data/id_key_name").filter(|i| safe_id(i)).or(Some(slug).filter(|s| safe_id(s)));
        let (Some(id), Some(title)) = (id, text("/target/item_data/name")) else {
            report::dropped("IndieGala game", "no usable id or name");
            continue;
        };
        let root = text("/path").or_else(|| text("/path/0")).map(win_path);
        let Some((dir, rel)) = root.zip(text("/target/game_data/exe_path")).and_then(|(r, x)| locate(&r, slug, x)) else {
            report::dropped(title, "its program is missing");
            continue;
        };
        let args = match e.pointer("/target/game_data/args") {
            Some(Value::String(s)) => split_args(s),
            Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).map(str::to_string).collect(),
            _ => Vec::new(),
        };
        let mut g = ScannedGame::new(Source::Indiegala, id, title, true);
        g.install_dir = Some(dir);
        g.exe_hint = Some(rel.to_string_lossy().into_owned());
        let mut one = Vec::new();
        if !out.iter().any(|o| o.0.native_id == g.native_id) {
            add(&mut one, g, &kept);
        }
        out.extend(one.pop().map(|g| (g, args)));
    }
    out
}

fn installed() -> Vec<(ScannedGame, Vec<String>)> {
    let Some(file) = env_dir("APPDATA").map(|d| d.join("IGClient").join("storage").join("installed.json")) else { return Vec::new() };
    report::path("installed.json", &file);
    read_json(&file, "installed.json (IndieGala)").map(|v| games(&v)).unwrap_or_default()
}

fn start(list: Vec<(ScannedGame, Vec<String>)>, id: &str) -> Option<LaunchCmd> {
    let (g, args) = list.into_iter().find(|(g, _)| g.native_id == id)?;
    Some(run(&g.install_dir?, Path::new(&g.exe_hint?), args))
}

impl LibrarySource for IndiegalaSource {
    fn id(&self) -> Source {
        Source::Indiegala
    }
    fn detect(&self) -> LauncherInfo {
        let exe = exe();
        LauncherInfo { installed: exe.is_some(), exe }
    }
    fn scan(&self) -> Result<Vec<ScannedGame>, SourceError> {
        Ok(by_title(installed().into_iter().map(|g| g.0).collect()))
    }
    fn launch_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        start(installed(), game.native_id()).ok_or_else(|| SourceError::Unsupported(format!("no program known for {}", game.id)))
    }
    fn install_cmd(&self, _: &Game) -> Result<LaunchCmd, SourceError> {
        Err(no_link("IndieGala"))
    }
    fn open_launcher_cmd(&self) -> Result<LaunchCmd, SourceError> {
        open(exe())
    }
}

#[cfg(test)]
mod tests {
    use super::super::testdir::{junk, Dir};
    use super::*;

    fn entry(id: &str, slug: &str, exe: &str, path: &str, args: &str) -> String {
        format!(
            r#"{{"target":{{"item_data":{{"name":"Game {id}","slugged_name":"{slug}","id_key_name":"{id}"}},"game_data":{{"exe_path":"{exe}","args":{args},"cwd":null}}}},"path":{path},"playtime":77,"needsUpdate":false}}"#
        )
    }

    #[test]
    fn a_game_on_a_missing_drive_is_kept() {
        let Some(root) = hex_platform::drives::unused_root() else { return };
        let v: Value = serde_json::from_str(&format!("[{}]", entry("k1", "one", "One.exe", &serde_json::to_string(&root).unwrap(), "null"))).unwrap();
        assert_eq!(games(&v).iter().map(|g| g.0.install_dir.clone()).collect::<Vec<_>>(), [Some(root.join("one"))]);
    }

    #[test]
    fn games_of_the_list() {
        let d = Dir::new("indiegala");
        for f in ["one/bin/One.exe", "two/Two.exe", "Three Dir/Three.exe", "evil.exe"] {
            d.put(f, "x");
        }
        let root = d.json("");
        let list = [
            entry("k1", "one", "bin/One.exe", &root, "\"-w \\\"a b\\\"\""),
            entry("k2", "two", "Two Folder/Two.exe", &format!("[{root}]"), "[\"-x\", 5]"),
            entry("k3", "three", "Three Dir/Three.exe", &root, "null"),
            entry("k4", "one", "../evil.exe", &root, "null"),
            entry("k5", "..", "evil.exe", &root, "null"),
            entry("k6", "gone", "Gone.exe", &root, "null"),
            entry("k1", "one", "bin/One.exe", &root, "null"),
            "null".into(),
            "[]".into(),
        ];
        let v: Value = serde_json::from_str(&format!("[{}]", list.join(","))).unwrap();
        let g = games(&v);
        let got: Vec<_> = g.iter().map(|(g, a)| (g.native_id.as_str(), g.install_dir.clone().unwrap(), a.join("|"))).collect();
        assert_eq!(got, [("k1", d.join("one"), "-w|a b".into()), ("k2", d.join("two"), "-x".into()), ("k3", d.join("Three Dir"), String::new())]);
        assert!(g.iter().all(|g| g.0.playtime_secs == 0));
        let Some(LaunchCmd::Exe { exe, args, cwd }) = start(g, "k1") else { panic!() };
        assert_eq!((PathBuf::from(exe), args.len(), cwd.map(PathBuf::from)), (d.join("one").join("bin").join("One.exe"), 2, Some(d.join("one").join("bin"))));
        for (i, j) in junk().into_iter().enumerate() {
            if let Some(v) = read_json(&d.put(&format!("j{i}"), j), "x") {
                assert!(games(&v).is_empty());
            }
        }
    }
}
