//! Rockstar Games Launcher adapter (Windows): installed games from their `Uninstall` registry entries, whose command is
//! `...\Launcher.exe -enableFullMode -uninstall=<title id>`. Launch by `Launcher.exe -launchTitleInFolder <folder>`, so the launcher
//! does its own sign-in and ownership check.
//!
//! A copy bought on Steam or Epic also starts the Rockstar launcher, which may list it: such a folder belongs to that store
//! and is left to its adapter, so the game is not shown twice.

use crate::reg::{self, Uninstall};
use crate::report;
use crate::util::{copy_of_other_store, win_path};
use hex_core::{Game, LaunchCmd, LauncherInfo, LibrarySource, ScannedGame, Source, SourceError};
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Clone)]
pub struct RockstarSource;

/// Title ids and the names the other stores use, so that copies merge and store art is found.
const TITLES: [(&str, &str); 15] = [
    ("gta5", "Grand Theft Auto V Legacy"),
    ("gta5_gen9", "Grand Theft Auto V Enhanced"),
    ("gta4", "Grand Theft Auto IV: The Complete Edition"),
    ("gtasa", "Grand Theft Auto: San Andreas"),
    ("gtavc", "Grand Theft Auto: Vice City"),
    ("gta3", "Grand Theft Auto III"),
    ("gta3unreal", "Grand Theft Auto III \u{2013} The Definitive Edition"),
    ("gtavcunreal", "Grand Theft Auto: Vice City \u{2013} The Definitive Edition"),
    ("gtasaunreal", "Grand Theft Auto: San Andreas \u{2013} The Definitive Edition"),
    ("rdr", "Red Dead Redemption"),
    ("rdr2", "Red Dead Redemption 2"),
    ("lanoire", "L.A. Noire"),
    ("lanoirevr", "L.A. Noire: The VR Case Files"),
    ("mp3", "Max Payne 3"),
    ("bully", "Bully: Scholarship Edition"),
];

fn exe() -> Option<PathBuf> {
    let from_un =
        reg::uninstall_entries().into_iter().find(|u| u.name == "Rockstar Games Launcher").and_then(|u| u.location).map(|l| win_path(&l).join("Launcher.exe"));
    let default = crate::util::program_files().map(|p| p.join("Rockstar Games").join("Launcher").join("Launcher.exe"));
    from_un.into_iter().chain(default).find(|p| p.is_file())
}

/// `"C:\...\Launcher.exe" -enableFullMode -uninstall=rdr2` -> `rdr2`.
pub fn title_id(cmd: &str) -> Option<String> {
    let low = cmd.to_ascii_lowercase();
    if !low.contains("launcher.exe") && !low.contains("uninstall.exe") {
        return None;
    }
    let at = low.rfind("-uninstall=")? + "-uninstall=".len();
    let id: String = low[at..].chars().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-')).collect();
    (!id.is_empty() && id != "launcher").then_some(id)
}

/// `exists` answers for files and folders alike.
pub fn games(uninstall: &[Uninstall], exists: impl Fn(&Path) -> bool) -> Vec<ScannedGame> {
    let mut out: Vec<ScannedGame> = Vec::new();
    for u in uninstall {
        let Some(id) = u.uninstall.as_deref().and_then(title_id) else { continue };
        let known = TITLES.iter().find(|(i, _)| *i == id).map(|(_, t)| *t);
        // an unknown id counts only for Rockstar's own entries: other programs may have the same switch
        if known.is_none() && !u.publisher.as_deref().is_some_and(|p| p.to_ascii_lowercase().contains("rockstar")) {
            continue;
        }
        report::read(1);
        let title = known.map_or_else(|| u.name.clone(), str::to_string);
        if out.iter().any(|g| g.native_id == id) {
            continue;
        }
        let Some(dir) = u.location.as_deref().filter(|l| !l.trim_matches([' ', '"']).is_empty()).map(win_path).filter(|d| exists(d)) else {
            report::dropped(&title, "folder missing");
            continue;
        };
        if let Some(store) = copy_of_other_store(&dir, &exists) {
            report::dropped(&title, &format!("the {store} copy: listed there"));
            continue;
        }
        let mut g = ScannedGame::new(Source::Rockstar, id, title, true);
        g.size_bytes = u.size_kb.filter(|k| *k > 0).map(|k| k * 1024);
        g.install_dir = Some(dir);
        out.push(g);
    }
    out.sort_by_key(|g| g.title.to_lowercase());
    out
}

fn safe_id(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}

/// What the game's own entry in the Windows list runs: the launcher opens and asks before it removes anything.
pub fn uninstall_cmd(id: &str) -> Option<LaunchCmd> {
    exe().and_then(|exe| uninstall_with(&exe, id))
}

fn uninstall_with(exe: &Path, id: &str) -> Option<LaunchCmd> {
    safe_id(id).then(|| LaunchCmd::exe(exe.to_string_lossy(), vec!["-enableFullMode".into(), format!("-uninstall={id}")]))
}

impl LibrarySource for RockstarSource {
    fn id(&self) -> Source {
        Source::Rockstar
    }
    fn detect(&self) -> LauncherInfo {
        let exe = exe();
        LauncherInfo { installed: exe.is_some(), exe }
    }
    fn scan(&self) -> Result<Vec<ScannedGame>, SourceError> {
        // without the launcher its games cannot start
        if exe().is_none() {
            return Ok(Vec::new());
        }
        let mut out = games(&reg::uninstall_entries(), |p| p.exists());
        report::key("registry", "uninstall entries of Rockstar games", !out.is_empty());
        for g in out.iter_mut().filter(|g| g.size_bytes.is_none()) {
            g.size_bytes = g.install_dir.as_deref().map(crate::riot::dir_size).filter(|b| *b > 0);
        }
        Ok(out)
    }
    fn launch_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        let dir = game.install_dir.as_ref().ok_or_else(|| SourceError::Unsupported(format!("no folder for {}", game.id)))?;
        let exe = exe().ok_or(SourceError::NotInstalled)?;
        Ok(LaunchCmd::exe(exe.to_string_lossy(), vec!["-launchTitleInFolder".into(), dir.to_string_lossy().into_owned()]))
    }
    fn install_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        let exe = exe().ok_or(SourceError::NotInstalled)?;
        let id = game.native_id();
        if !safe_id(id) {
            return Err(SourceError::Unsupported(format!("bad Rockstar id: {id}")));
        }
        Ok(LaunchCmd::exe(exe.to_string_lossy(), vec!["-enableFullMode".into(), format!("-install={id}")]))
    }
    fn open_launcher_cmd(&self) -> Result<LaunchCmd, SourceError> {
        Ok(LaunchCmd::exe(exe().ok_or(SourceError::NotInstalled)?.to_string_lossy(), vec![]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(name: &str, id: &str, loc: &str, publisher: &str) -> Uninstall {
        Uninstall {
            name: name.into(),
            location: Some(loc.into()),
            publisher: Some(publisher.into()),
            uninstall: Some(format!(r#""C:\Program Files\Rockstar Games\Launcher\Launcher.exe" -enableFullMode -uninstall={id}"#)),
            ..Default::default()
        }
    }

    #[test]
    fn own_copies_only() {
        let rs = "Rockstar Games";
        let list = [
            u("Rockstar Games Launcher", "launcher", r"C:\Program Files\Rockstar Games\Launcher", rs),
            u("Red Dead Redemption 2", "rdr2", "\"D:\\Rockstar\\Red Dead Redemption 2\"", rs),
            u("Grand Theft Auto V", "gta5", r"E:\SteamLibrary\steamapps\common\Grand Theft Auto V", rs),
            u("Bully", "bully", r"F:\Epic\Bully", rs),
            u("Some New Game", "newgame", r"D:\Rockstar\New", rs),
            u("Another Program", "thing", r"D:\Other", "Somebody"),
            u("Max Payne 3", "mp3", r"Z:\gone", rs),
        ];
        let egstore = win_path(r"F:\Epic\Bully").join(".egstore");
        let g = games(&list, |p| if p.ends_with(".egstore") { p == egstore } else { !p.to_string_lossy().contains("gone") });
        let got: Vec<(String, &str)> = g.iter().map(|g| (g.id(), g.title.as_str())).collect();
        assert_eq!(got, [("rockstar:rdr2".to_string(), "Red Dead Redemption 2"), ("rockstar:newgame".to_string(), "Some New Game")]);
        assert_eq!(g[0].install_dir, Some(win_path(r"D:\Rockstar\Red Dead Redemption 2")));
    }

    #[test]
    fn ids() {
        assert_eq!(title_id(r"C:\R\uninstall.exe -uninstall=gta5_gen9 ").as_deref(), Some("gta5_gen9"));
        assert_eq!(title_id(r"C:\x\setup.exe -uninstall=foo"), None);
        assert_eq!(title_id(r"C:\R\Launcher.exe"), None);
        let Some(LaunchCmd::Exe { args, .. }) = uninstall_with(Path::new("Launcher.exe"), "rdr2") else { panic!() };
        assert_eq!(args, ["-enableFullMode", "-uninstall=rdr2"]);
        assert!(uninstall_with(Path::new("Launcher.exe"), "a b").is_none() && uninstall_with(Path::new("Launcher.exe"), "").is_none());
    }
}
