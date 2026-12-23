//! Which Wine / Proton prefixes belong to a game: folders with a `drive_c` that stand for a Windows of its own. A game can have several
//! (played through Steam and through Heroic). Only read; the formats of Heroic and Lutris are taken as they are and wrong files give nothing.

use crate::platform::Os;
use std::path::{Path, PathBuf};

pub struct Query<'a> {
    /// The install folder.
    pub dir: &'a Path,
    /// Steam's app id, for a game of Steam.
    pub steam_app: Option<&'a str>,
    /// The game's id in its store: Heroic names its settings file after it.
    pub id: &'a str,
}

/// The `drive_c` folders of the game's prefixes, existing ones only, the surest first.
pub fn find(os: Os, home: &Path, config: Option<&Path>, q: &Query) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = q.dir.ancestors().find(|a| a.file_name().is_some_and(|n| n == "drive_c")).map(Path::to_path_buf).into_iter().collect();
    if os == Os::Windows {
        // a Steam library shared with Linux has prefixes too, but the game that runs here uses this Windows
        return out;
    }
    if let (Some(app), Some(apps)) = (q.steam_app, q.dir.ancestors().find(|a| a.file_name().is_some_and(|n| n == "steamapps"))) {
        out.push(apps.join("compatdata").join(app).join("pfx/drive_c"));
    }
    out.extend(["drive_c", "pfx/drive_c", "prefix/drive_c"].map(|d| q.dir.join(d)));
    let config = config.map_or_else(|| home.join(".config"), Path::to_path_buf);
    let app = home.join(".var/app");
    let heroic = match os {
        Os::Macos => vec![home.join("Library/Application Support/heroic")],
        _ => vec![config.join("heroic"), app.join("com.heroicgameslauncher.hgl/config/heroic")],
    };
    let id = q.id.rsplit([':', '/', '\\']).next().unwrap_or_default();
    if !id.is_empty() {
        for p in heroic.iter().filter_map(|h| heroic_prefix(&small(&h.join("GamesConfig").join(format!("{id}.json")))?)) {
            // Wine puts `drive_c` right into it, Proton below `pfx`
            out.extend([p.join("pfx/drive_c"), p.join("drive_c")]);
        }
    }
    if os == Os::Linux {
        let lutris = [home.join(".local/share/lutris/games"), config.join("lutris/games"), app.join("net.lutris.Lutris/data/lutris/games")];
        let files = lutris.iter().filter_map(|d| std::fs::read_dir(d).ok()).flatten().flatten().take(2000).map(|e| e.path());
        for f in files.filter(|p| p.extension().is_some_and(|x| x == "yml")) {
            if let Some(p) = small(&f).and_then(|t| lutris_prefix(&t, q.dir)) {
                out.push(p.join("drive_c"));
            }
        }
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|p| p.is_dir() && seen.insert(p.clone()));
    out
}

fn small(p: &Path) -> Option<String> {
    std::fs::metadata(p).ok().filter(|m| m.is_file() && m.len() < 1 << 20)?;
    std::fs::read_to_string(p).ok()
}

/// `{ "<app name>": { "winePrefix": "/home/u/Games/Heroic/Prefixes/default/Game", ... }, "version": "v0" }`.
fn heroic_prefix(text: &str) -> Option<PathBuf> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    let p = v.as_object()?.values().find_map(|g| g.get("winePrefix")?.as_str())?;
    p.starts_with('/').then(|| p.into())
}

/// The `prefix:` of a Lutris game file whose program lies in the game's folder. Only these two plain lines are read.
fn lutris_prefix(text: &str, dir: &Path) -> Option<PathBuf> {
    let get = |k: &str| {
        let v = text.lines().find_map(|l| l.trim().strip_prefix(k)?.strip_prefix(':'))?.trim().trim_matches(['"', '\'']);
        (!v.is_empty()).then_some(v)
    };
    let exe = Path::new(get("exe")?);
    let prefix = get("prefix")?;
    // a program without a folder is one below the prefix
    let ours = if exe.has_root() { exe.starts_with(dir) } else { dir.starts_with(prefix) || Path::new(prefix).starts_with(dir) };
    (ours && prefix.starts_with('/')).then(|| prefix.into())
}

/// Where a Steam in a sandbox lets its games believe the home folder is: a Linux game started by it writes there.
pub fn sandbox_home(steam: &Path) -> Option<PathBuf> {
    let find = |tail: &str| steam.ancestors().find(|a| a.ends_with(tail)).map(Path::to_path_buf);
    find(".var/app/com.valvesoftware.Steam").or_else(|| find("snap/steam/common"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_prefix_of_a_game_is_found() {
        let h = std::env::temp_dir().join(format!("hexplat-prefix-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&h);
        let dir = |p: &str| {
            let d = h.join(p);
            std::fs::create_dir_all(&d).unwrap();
            d
        };
        let game = dir("lib/steamapps/common/Hades");
        let proton = dir("lib/steamapps/compatdata/1145360/pfx/drive_c");
        let own = dir("lib/steamapps/common/Hades/drive_c");
        dir("lib/steamapps/compatdata/2/pfx/drive_c");
        let q = Query { dir: &game, steam_app: Some("1145360"), id: "steam:1145360" };
        assert_eq!(find(Os::Linux, &h, None, &q), [proton, own]);
        assert!(find(Os::Windows, &h, None, &q).is_empty());
        let inside = dir("wine/drive_c/Games/Hades");
        assert_eq!(find(Os::Windows, &h, None, &Query { dir: &inside, steam_app: None, id: "" }), [h.join("wine/drive_c")]);
        let _ = std::fs::remove_dir_all(&h);
    }

    #[test]
    fn heroic_and_lutris_files() {
        let j = r#"{"Fancy":{"winePrefix":"/home/u/Prefixes/Fancy","wineVersion":{"type":"proton"}},"version":"v0","explicit":true}"#;
        assert_eq!(heroic_prefix(j), Some("/home/u/Prefixes/Fancy".into()));
        assert_eq!((heroic_prefix("{}"), heroic_prefix("[")), (None, None));
        let y = "game:\n  exe: /home/u/Games/ship/drive_c/Ship/ship.exe\n  prefix: /home/u/Games/ship\nwine:\n  version: x\n";
        assert_eq!(lutris_prefix(y, Path::new("/home/u/Games/ship/drive_c/Ship")), Some("/home/u/Games/ship".into()));
        assert_eq!(lutris_prefix(y, Path::new("/home/u/Games/other")), None);
        assert_eq!(
            sandbox_home(Path::new("/home/u/.var/app/com.valvesoftware.Steam/.local/share/Steam")),
            Some("/home/u/.var/app/com.valvesoftware.Steam".into())
        );
        assert_eq!(sandbox_home(Path::new("/home/u/.local/share/Steam")), None);
    }
}
