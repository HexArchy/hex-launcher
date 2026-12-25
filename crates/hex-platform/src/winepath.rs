//! Paths as Windows programs under Wine write them, and where they lie on the real disk. Pure but for looking at names in folders;
//! tested on every OS.

use std::path::{Path, PathBuf};

/// Wine / Proton keep the Windows program in argv[0] (`Z:\home\u\Games\x\game.exe`, `C:\Program Files\x\game.exe`) while
/// `/proc/<pid>/exe` is the wine preloader. `Z:` is the whole Unix file system in every Wine prefix.
pub fn wine_image(argv0: &str) -> Option<PathBuf> {
    let a = argv0.trim();
    if !a.to_ascii_lowercase().ends_with(".exe") {
        return None;
    }
    let unixy = match a.strip_prefix("Z:").or_else(|| a.strip_prefix("z:")) {
        Some(rest) => rest.replace('\\', "/"),
        // `/...` is already a Unix path; another drive (`C:\...`) keeps its Windows form
        None => a.to_string(),
    };
    Some(PathBuf::from(unixy))
}

/// `C:\Games\a.exe` -> `('c', "Games\a.exe")`.
fn drive_of(win: &str) -> Option<(char, &str)> {
    let mut c = win.chars();
    let letter = c.next().filter(char::is_ascii_alphabetic)?;
    let rest = c.as_str().strip_prefix(':')?;
    rest.starts_with(['\\', '/']).then(|| (letter.to_ascii_lowercase(), rest.trim_start_matches(['\\', '/'])))
}

/// A command as `ps` on a Mac prints it: the name of the program and, when it is told, where it lies. A Windows program shows its
/// Windows path there.
pub fn ps_command(cmd: &str) -> (String, Option<PathBuf>) {
    let last = |sep: &[char]| cmd.rsplit(sep).next().unwrap_or(cmd).to_string();
    if cmd.starts_with('/') {
        (last(&['/']), Some(PathBuf::from(cmd)))
    } else if let Some(image) = drive_of(cmd).and_then(|_| wine_image(cmd)) {
        (last(&['\\', '/']), Some(image))
    } else {
        (last(&['/']), None)
    }
}

/// The parts of a path below a drive; none when it climbs out of it.
fn parts(rest: &str) -> Option<Vec<&str>> {
    let v: Vec<&str> = rest.split(['\\', '/']).filter(|p| !p.is_empty() && *p != ".").collect();
    (!v.contains(&"..")).then_some(v)
}

/// Where a Windows path of this bottle (Wine prefix) lies. `drive`: what the link `dosdevices/<letter>:` leads to.
pub fn unix_path(bottle: &Path, win: &str, drive: &dyn Fn(char) -> Option<PathBuf>) -> Option<PathBuf> {
    let (letter, rest) = drive_of(win)?;
    let root = if letter == 'c' { bottle.join("drive_c") } else { bottle.join("dosdevices").join(drive(letter)?) };
    let mut out = PathBuf::new();
    for part in parts(rest)?.iter().fold(root, |p, n| p.join(n)).components() {
        // the links are written as `../drive_e`
        if part == std::path::Component::ParentDir {
            out.pop();
        } else {
            out.push(part);
        }
    }
    Some(out)
}

/// [`unix_path`] with the bottle's own links.
pub fn in_bottle(bottle: &Path, win: &str) -> Option<PathBuf> {
    unix_path(bottle, win, &|letter| std::fs::read_link(bottle.join("dosdevices").join(format!("{letter}:"))).ok())
}

/// The file or folder that `rest` (Windows spelling, below `root`) names, whatever the case of its letters. `None`: not there.
pub fn find_below(root: &Path, rest: &str) -> Option<PathBuf> {
    parts(rest)?.iter().try_fold(root.to_path_buf(), |dir, name| {
        let exact = dir.join(name);
        if exact.exists() {
            return Some(exact);
        }
        let low = name.to_lowercase();
        std::fs::read_dir(&dir).ok()?.flatten().find(|e| e.file_name().to_string_lossy().to_lowercase() == low).map(|e| e.path())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wine_and_proton_images() {
        assert_eq!(wine_image(r"Z:\home\u\Games\Hades\Hades.exe").unwrap(), Path::new("/home/u/Games/Hades/Hades.exe"));
        assert_eq!(
            wine_image("/home/u/.steam/steam/steamapps/common/Game/game.exe").unwrap(),
            Path::new("/home/u/.steam/steam/steamapps/common/Game/game.exe")
        );
        assert!(wine_image(r"C:\windows\system32\services.exe").is_some());
        assert!(wine_image("/usr/bin/bash").is_none());
    }

    #[test]
    fn programs_in_the_list_of_a_mac() {
        let c = r"C:\Program Files (x86)\Steam\steamapps\common\Hades\x64\Hades.exe";
        assert_eq!(ps_command(c), ("Hades.exe".into(), Some(c.into())));
        assert_eq!(ps_command(r"Z:\Users\u\g\a.exe"), ("a.exe".into(), Some("/Users/u/g/a.exe".into())));
        let app = "/Applications/Steam.app/Contents/MacOS/steam_osx";
        assert_eq!(ps_command(app), ("steam_osx".into(), Some(app.into())));
        assert_eq!(ps_command("Game.exe"), ("Game.exe".into(), None), "nothing says where it is");
        assert_eq!(ps_command("kernel_task"), ("kernel_task".into(), None));
    }

    #[test]
    fn drives_of_a_bottle() {
        let links = |c: char| match c {
            'd' => Some(PathBuf::from("/Volumes/Games")),
            'e' => Some(PathBuf::from("../drive_e")),
            _ => None,
        };
        let at = |win: &str| unix_path(Path::new("/b"), win, &links);
        assert_eq!(at(r"C:\Games\X"), Some("/b/drive_c/Games/X".into()));
        assert_eq!(at(r"D:\SteamLibrary"), Some("/Volumes/Games/SteamLibrary".into()));
        assert_eq!(at("d:/SteamLibrary/"), Some("/Volumes/Games/SteamLibrary".into()));
        assert_eq!(at(r"E:\x"), Some("/b/drive_e/x".into()));
        for bad in [r"F:\x", r"C:\..\..\etc", "C:x", "/Users/u", "", r"\\server\x"] {
            assert_eq!(at(bad), None, "{bad}");
        }
    }
}
