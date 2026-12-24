//! The Minecraft instances of Prism Launcher and MultiMC (Windows, Linux, macOS): packs a person plays as games of their own, each with
//! its own name, picture and play time. Only those that were started at least once are listed, so a collection of tried-out packs does
//! not flood the library. The launchers themselves stay in the Minecraft tile (`thirdparty`), which also knows where they are.
//!
//! An instance is a folder below `InstanceDir` (`prismlauncher.cfg`, `multimc.cfg`; `instances` by default) with an `instance.cfg`:
//! `name`, `iconKey`, `lastLaunchTime` (ms), `totalTimePlayed` (s). The launcher starts one by the name of its folder: `--launch <folder>`.
//!
//! Sources: the launchers' own code (facts only): PrismLauncher/PrismLauncher `Application.cpp`, `BaseInstance.cpp`, `INIFile.cpp`
//! and MultiMC/Launcher `Application.cpp`; Loneranger419/playnite-prism-library and uwx/PlayniteMultiMCLibrary (both MIT).

use super::{by_title, no_link, read_file};
use crate::report;
use crate::thirdparty::{self, Os};
use crate::util::{is_away, unseen};
use hex_core::{Game, LaunchCmd, LauncherInfo, LibrarySource, ScannedGame, Source, SourceError};
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Clone)]
pub struct PrismSource;

struct Kind {
    /// Id in the `thirdparty` table and first part of a game's id.
    id: &'static str,
    cfg: &'static str,
    /// Program inside the macOS bundle.
    mac_bin: &'static str,
}

const KINDS: [Kind; 2] =
    [Kind { id: "prism", cfg: "prismlauncher.cfg", mac_bin: "prismlauncher" }, Kind { id: "multimc", cfg: "multimc.cfg", mac_bin: "MultiMC" }];

/// More instances than this are not read.
const MAX: usize = 500;

/// A value of a Qt settings file (or of the simpler format older versions wrote): quotes, `\n`-style escapes and `\x431`.
fn unescape(v: &str) -> String {
    let v = v.trim();
    let v = v.strip_prefix('"').and_then(|v| v.strip_suffix('"')).unwrap_or(v);
    let mut units: Vec<u16> = Vec::new();
    let mut it = v.chars().peekable();
    let push = |units: &mut Vec<u16>, c: char| units.extend_from_slice(c.encode_utf16(&mut [0; 2]));
    while let Some(c) = it.next() {
        if c != '\\' {
            push(&mut units, c);
            continue;
        }
        match it.next() {
            Some('x') => {
                let mut n = 0u32;
                let mut any = false;
                for _ in 0..4 {
                    let Some(d) = it.peek().and_then(|c| c.to_digit(16)) else { break };
                    n = n * 16 + d;
                    any = true;
                    it.next();
                }
                if any {
                    units.push(n as u16);
                } else {
                    push(&mut units, 'x');
                }
            }
            Some('n' | 't' | 'r') => push(&mut units, ' '),
            Some(c) => push(&mut units, c),
            None => {}
        }
    }
    String::from_utf16_lossy(&units)
}

/// A value of the file's `[General]` part, or of a file without parts.
fn value(ini: &str, key: &str) -> Option<String> {
    let mut general = true;
    for l in ini.lines().map(str::trim) {
        if l.starts_with('[') {
            general = l.eq_ignore_ascii_case("[General]");
        } else if let Some((_, v)) = l.split_once('=').filter(|(k, _)| general && k.trim() == key) {
            return Some(unescape(v)).filter(|v| !v.trim().is_empty());
        }
    }
    None
}

/// A folder name as part of a game's id: anything but plain characters as `_` and two hex digits per byte.
fn encode(folder: &str) -> String {
    folder.bytes().fold(String::new(), |mut o, b| {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.') {
            o.push(b as char);
        } else {
            o.push_str(&format!("_{b:02x}"));
        }
        o
    })
}

/// The instances below the launcher's data folder: the game and the name of its folder.
fn instances(kind: &Kind, root: &Path) -> Vec<(ScannedGame, String)> {
    let cfg = read_file(&root.join(kind.cfg), kind.cfg).unwrap_or_default();
    // relative to the data folder unless it is absolute, which `join` knows
    let base = root.join(value(&cfg, "InstanceDir").unwrap_or_else(|| "instances".into()));
    if is_away(&base) {
        return vec![(unseen(Source::Prism, &base), String::new())];
    }
    let mut out = Vec::new();
    for e in std::fs::read_dir(&base).into_iter().flatten().flatten().take(MAX) {
        let dir = e.path();
        let Ok(folder) = e.file_name().into_string() else { continue };
        // `.tmp` and the like are the launcher's own; a leading dash would be read as an option
        if folder.starts_with(['.', '-', '_']) || folder.chars().any(char::is_control) {
            continue;
        }
        let Some(ini) = read_file(&dir.join("instance.cfg"), "instance.cfg") else { continue };
        report::read(1);
        let number = |k: &str| value(&ini, k).and_then(|v| v.trim().parse::<i64>().ok()).filter(|n| *n > 0);
        let title = value(&ini, "name").map_or_else(|| folder.clone(), |n| n.trim().to_string());
        let Some(last) = number("lastLaunchTime") else {
            report::dropped(&title, "never started");
            continue;
        };
        let mut g = ScannedGame::new(Source::Prism, format!("{}-{}", kind.id, encode(&folder)), title, true);
        g.last_played = Some(last / 1000);
        g.playtime_secs = number("totalTimePlayed").unwrap_or(0) as u64;
        g.icon = value(&ini, "iconKey").and_then(|k| super::inside(&k)).filter(|k| k.components().count() == 1).and_then(|k| {
            let named = |ext: &str| root.join("icons").join(format!("{}.{ext}", k.display()));
            ["png", "webp", "jpg", "jpeg"].iter().map(|x| named(x)).find(|p| p.is_file())
        });
        g.install_dir = Some(dir);
        out.push((g, folder));
    }
    out
}

/// Where the launcher keeps its data, given how it starts.
fn data_root(kind: &Kind, os: Os, cmd: &LaunchCmd, env: &dyn Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    let LaunchCmd::Exe { exe, args, .. } = cmd else { return None };
    let has = |d: &PathBuf| d.join(kind.cfg).is_file() || d.join("instances").is_dir();
    let beside = Path::new(exe).parent().filter(|p| p.is_absolute()).map(Path::to_path_buf);
    let home = env("HOME");
    let tries: Vec<Option<PathBuf>> = match (kind.id, os) {
        ("prism", Os::Windows) => {
            let portable = beside
                .map(|b| if b.join("UserData").is_dir() { b.join("UserData") } else { b })
                .filter(|b| b.ends_with("UserData") || b.join("portable.txt").is_file());
            vec![portable, env("APPDATA").map(|d| d.join("PrismLauncher"))]
        }
        ("prism", Os::Linux) => {
            let own =
                env("XDG_DATA_HOME").filter(|p| p.is_absolute()).or_else(|| home.as_ref().map(|h| h.join(".local/share"))).map(|d| d.join("PrismLauncher"));
            let flatpak = home.map(|h| h.join(".var/app/org.prismlauncher.PrismLauncher/data/PrismLauncher"));
            if args.iter().any(|a| a == "org.prismlauncher.PrismLauncher") {
                vec![flatpak]
            } else {
                vec![own]
            }
        }
        ("prism", Os::MacOs) => vec![home.map(|h| h.join("Library/Application Support/PrismLauncher"))],
        (_, Os::MacOs) => vec![args.last().map(|app| Path::new(app).join("Data"))],
        (_, Os::Linux) => vec![home.map(|h| h.join(".local/share/multimc")), beside],
        _ => vec![beside],
    };
    tries.into_iter().flatten().find(has)
}

/// The launcher's command that starts one instance.
fn start(kind: &Kind, cmd: LaunchCmd, folder: &str) -> Option<LaunchCmd> {
    let LaunchCmd::Exe { mut exe, mut args, cwd } = cmd else { return None };
    // `open -a` hands no arguments to an app that is already up; the program in the bundle passes them on itself
    if exe == "open" {
        exe = Path::new(args.last()?).join("Contents/MacOS").join(kind.mac_bin).to_string_lossy().into_owned();
        args.clear();
    }
    args.extend(["--launch".to_string(), folder.to_string()]);
    Some(LaunchCmd::Exe { exe, args, cwd })
}

fn env(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// The launchers on this PC that have a data folder.
fn found() -> Vec<(&'static Kind, LaunchCmd, PathBuf)> {
    let one = |k: &'static Kind| {
        let cmd = thirdparty::launcher_cmd("minecraft", k.id)?;
        let root = data_root(k, Os::current(), &cmd, &env)?;
        report::path(k.id, &root);
        Some((k, cmd, root))
    };
    KINDS.iter().filter_map(one).collect()
}

impl LibrarySource for PrismSource {
    fn id(&self) -> Source {
        Source::Prism
    }
    fn detect(&self) -> LauncherInfo {
        // no `exe`: the launchers have their place in the Minecraft tile
        LauncherInfo { installed: !found().is_empty(), exe: None }
    }
    fn scan(&self) -> Result<Vec<ScannedGame>, SourceError> {
        Ok(by_title(found().into_iter().flat_map(|(k, _, root)| instances(k, &root)).map(|i| i.0).collect()))
    }
    fn launch_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        for (k, cmd, root) in found() {
            if let Some((_, folder)) = instances(k, &root).into_iter().find(|(g, _)| g.native_id == game.native_id()) {
                return start(k, cmd, &folder).ok_or(SourceError::NotInstalled);
            }
        }
        Err(SourceError::NotInstalled)
    }
    fn install_cmd(&self, _: &Game) -> Result<LaunchCmd, SourceError> {
        Err(no_link("Prism Launcher"))
    }
    fn open_launcher_cmd(&self) -> Result<LaunchCmd, SourceError> {
        found().into_iter().next().map(|f| f.1).ok_or(SourceError::NotInstalled)
    }
}

#[cfg(test)]
mod tests {
    use super::super::testdir::{junk, Dir};
    use super::*;

    #[test]
    fn values() {
        let ini = "[General]\nConfigVersion=1.3\nname=\"\\x421\\x431орка, 1.20\"\niconKey = fabric\n[Other]\nlastLaunchTime=5\n";
        assert_eq!(value(ini, "name").as_deref(), Some("Сборка, 1.20"));
        assert_eq!((value(ini, "iconKey").as_deref(), value(ini, "lastLaunchTime")), (Some("fabric"), None));
        assert_eq!(value("name=Old \\# one\\\\two\nnotes=a\\nb", "name").as_deref(), Some("Old # one\\two"));
        assert_eq!(unescape("\\xD83D\\xDE00 \\x \\"), "\u{1F600} x ");
        assert_eq!(encode("1.20 Мод_a"), "1.20_20_d0_9c_d0_be_d0_b4_5fa");
    }

    #[test]
    fn instances_that_were_played() {
        let d = Dir::new("prism");
        d.put("prismlauncher.cfg", "[General]\nInstanceDir=packs\n");
        d.put("packs/Fabric 1.20/instance.cfg", "[General]\nname=My pack\niconKey=fab\nlastLaunchTime=1700000000123\ntotalTimePlayed=7200\n");
        d.put("packs/plain/instance.cfg", "lastLaunchTime=1700000000000\niconKey=../../secret\ntotalTimePlayed=-4\n");
        d.put("packs/new/instance.cfg", "[General]\nname=Never\nlastLaunchTime=0\n");
        d.put("packs/-x/instance.cfg", "lastLaunchTime=1700000000000\n");
        d.put("packs/.tmp/instance.cfg", "lastLaunchTime=1700000000000\n");
        d.put("packs/instgroups.json", "{}");
        d.put("icons/fab.png", "x");
        for (i, j) in junk().into_iter().enumerate() {
            d.put(&format!("packs/junk{i}/instance.cfg"), j);
        }
        let mut g = instances(&KINDS[0], &d);
        g.sort_by(|a, b| a.0.title.cmp(&b.0.title));
        assert_eq!(
            g.iter().map(|(g, f)| (g.id(), g.title.as_str(), f.as_str())).collect::<Vec<_>>(),
            [("prism:prism-Fabric_201.20".to_string(), "My pack", "Fabric 1.20"), ("prism:prism-plain".to_string(), "plain", "plain")]
        );
        assert_eq!((g[0].0.playtime_secs, g[0].0.last_played, g[0].0.icon.clone()), (7200, Some(1_700_000_000), Some(d.join("icons").join("fab.png"))));
        assert_eq!((g[1].0.playtime_secs, g[1].0.icon.clone()), (0, None));
    }

    #[test]
    fn instances_on_a_missing_drive() {
        let Some(root) = hex_platform::drives::unused_root() else { return };
        let d = Dir::new("prism-far");
        d.put("prismlauncher.cfg", format!("InstanceDir={}\n", root.join("packs").to_string_lossy().replace('\\', "/")));
        let g = instances(&KINDS[0], &d);
        assert!(g.len() == 1 && g[0].0.native_id.is_empty() && g[0].0.install_dir == Some(root.join("packs")), "{g:?}");
    }

    #[test]
    fn where_the_data_is_and_how_it_starts() {
        let d = Dir::new("prism-root");
        let none = |_: &str| None;
        let exe = |rel: &str| LaunchCmd::exe(d.join(rel).to_string_lossy(), vec![]);
        d.put("port/portable.txt", "");
        d.put("port/instances/a/instance.cfg", "");
        assert_eq!(data_root(&KINDS[0], Os::Windows, &exe("port/prismlauncher.exe"), &none), Some(d.join("port")));
        d.put("app/PrismLauncher/prismlauncher.cfg", "");
        let vars = |n: &str| (n == "APPDATA").then(|| d.join("app"));
        assert_eq!(data_root(&KINDS[0], Os::Windows, &exe("prog/prismlauncher.exe"), &vars), Some(d.join("app").join("PrismLauncher")));
        assert_eq!(data_root(&KINDS[0], Os::Windows, &exe("prog/prismlauncher.exe"), &none), None);
        d.put("mmc/multimc.cfg", "");
        assert_eq!(data_root(&KINDS[1], Os::Windows, &exe("mmc/MultiMC.exe"), &none), Some(d.join("mmc")));

        d.put("home/.local/share/PrismLauncher/prismlauncher.cfg", "");
        d.put("home/.var/app/org.prismlauncher.PrismLauncher/data/PrismLauncher/prismlauncher.cfg", "");
        let home = |n: &str| (n == "HOME").then(|| d.join("home"));
        let flatpak = LaunchCmd::exe("flatpak", vec!["run".into(), "org.prismlauncher.PrismLauncher".into()]);
        assert!(data_root(&KINDS[0], Os::Linux, &flatpak, &home).unwrap().to_string_lossy().contains(".var"));
        assert!(!data_root(&KINDS[0], Os::Linux, &LaunchCmd::exe("prismlauncher", vec![]), &home).unwrap().to_string_lossy().contains(".var"));
        assert_eq!(
            start(&KINDS[0], flatpak, "My pack"),
            Some(LaunchCmd::exe("flatpak", ["run", "org.prismlauncher.PrismLauncher", "--launch", "My pack"].map(String::from).to_vec()))
        );

        let app = LaunchCmd::exe("open", vec!["-a".into(), "/Applications/Prism Launcher.app".into()]);
        let Some(LaunchCmd::Exe { exe, args, .. }) = start(&KINDS[0], app, "x") else { panic!() };
        assert_eq!(Path::new(&exe), Path::new("/Applications/Prism Launcher.app/Contents/MacOS/prismlauncher"));
        assert_eq!(args, ["--launch", "x"]);
    }
}
