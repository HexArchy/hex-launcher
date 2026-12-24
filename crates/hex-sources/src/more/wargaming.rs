//! Wargaming.net Game Center and Lesta Game Center adapter, Windows. The second one is built on the first and keeps its games the same way,
//! only the names of folders and programs differ, so one reader serves both.
//!
//! Which folders hold games: the small text files below `<client data>\apps`, each with the path of one game folder, and the uninstall
//! entries whose command is `<game folder>\wgc_api.exe` (`lgc_api.exe`). What a folder holds: `game_metadata\metadata.xml` (id, name,
//! program; two layouts) and `game_info.xml` (is it installed). A game is started by its own program, which brings the client up itself
//! when it needs it; the copy of the client's helper in the game folder removes the game.
//!
//! Sources: Mixaill/galaxy-integration-wargaming (MIT) for the files, the start and `wgc_api.exe --uninstall`; the uninstall entries
//! `LGC-<number>` and the folders of the Lesta client as listed on advanceduninstaller.com.

use super::{add, by_title, exe_inside, no_link, open, read_file, run, safe_id};
use crate::reg::{self, Uninstall};
use crate::report;
use crate::util::{exe_from_command, is_away, kept, program_data, program_files_x86, unseen, win_path};
use crate::xbox::{attr, tags, unescape};
use hex_core::{Game, LaunchCmd, LauncherInfo, LibrarySource, ScannedGame, Source, SourceError};
use std::path::{Path, PathBuf};

/// One of the two clients.
#[derive(Debug, Clone)]
pub struct GameCenter {
    source: Source,
    /// Folder of the client below `%ProgramData%` and `Program Files (x86)`.
    folder: &'static str,
    exe: &'static str,
    /// The helper each game folder has a copy of.
    api: &'static str,
    /// Name of the client in the uninstall list.
    name: &'static str,
}

pub const WG: GameCenter =
    GameCenter { source: Source::Wargaming, folder: "Wargaming.net", exe: "wgc.exe", api: "wgc_api.exe", name: "Wargaming.net Game Center" };
pub const LESTA: GameCenter = GameCenter { source: Source::Lesta, folder: "Lesta", exe: "lgc.exe", api: "lgc_api.exe", name: "Lesta Game Center" };

/// `metadata.xml` of a game.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Metadata {
    pub app_id: String,
    pub title: String,
    /// Windows programs, relative to the game's folder; the 64-bit one first.
    pub exes: Vec<PathBuf>,
}

/// Both layouts: the values at the top (version 5) or inside `predefined_section` (version 6, with a list of programs).
pub fn parse_metadata(xml: &str) -> Option<Metadata> {
    let mut m = Metadata::default();
    let mut list = false;
    for t in tags(xml) {
        let text = || unescape(t.text.trim());
        match t.name {
            "app_id" if m.app_id.is_empty() => m.app_id = text(),
            "shortcut_name" if m.title.is_empty() => m.title = text(),
            "executable_name" => m.exes.extend(exe_inside(&text())),
            "executables" => list = true,
            "/executables" => list = false,
            // `emul="wgc_mac"` is the program for the client's Wine on a Mac
            n if list && !n.starts_with('/') && attr(t.attrs, "emul").is_none() => {
                if let Some(e) = exe_inside(&text()) {
                    let at = if attr(t.attrs, "arch").is_some_and(|a| a.contains("64")) { 0 } else { m.exes.len() };
                    m.exes.insert(at, e);
                }
            }
            _ => {}
        }
    }
    // the client's own abbreviation
    if m.title == "STD2" {
        m.title = "Steel Division 2".into();
    }
    (safe_id(&m.app_id) && !m.title.is_empty()).then_some(m)
}

/// `game_info.xml`: the client says that the game is not (completely) there.
fn not_installed(xml: &str) -> bool {
    tags(xml).iter().any(|t| t.name == "installed" && !t.text.trim().eq_ignore_ascii_case("true"))
}

/// The folders named by the text files below `apps`, a few levels deep.
fn app_folders(apps: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(apps).into_iter().flatten().flatten() {
        if out.len() >= 200 {
            return;
        }
        let p = e.path();
        if p.is_dir() {
            if depth > 0 {
                app_folders(&p, depth - 1, out);
            }
        } else if let Some(t) = crate::util::read_head_lossy(&p, 4096) {
            let t = t.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}' || c == '\0');
            if !t.is_empty() && !t.chars().any(char::is_control) {
                out.push(win_path(t));
            }
        }
    }
}

impl GameCenter {
    fn data(&self) -> Option<PathBuf> {
        program_data().map(|p| p.join(self.folder).join("GameCenter"))
    }

    fn exe(&self) -> Option<PathBuf> {
        let data = self.data();
        let noted = data.as_ref().and_then(|d| crate::util::read_head_lossy(&d.join("data").join("wgc_path.dat"), 4096)).map(|t| win_path(&t));
        let un = reg::uninstall_entries().into_iter().find(|u| u.name.starts_with(self.name)).and_then(|u| u.location).map(|l| win_path(&l));
        let default = program_files_x86().map(|p| p.join(self.folder).join("GameCenter"));
        noted.into_iter().chain(un).chain(data).chain(default).map(|d| d.join(self.exe)).find(|p| p.is_file())
    }

    /// Game folders of the uninstall list.
    fn listed(&self, uninstall: &[Uninstall]) -> Vec<PathBuf> {
        let ours = |p: &PathBuf| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(self.api));
        uninstall
            .iter()
            .filter_map(|u| exe_from_command(u.uninstall.as_deref()?))
            .map(|p| win_path(&p.to_string_lossy()))
            .filter(ours)
            .filter_map(|p| p.parent().map(Path::to_path_buf))
            .collect()
    }

    /// The games in these folders.
    fn games(&self, folders: &[PathBuf]) -> Vec<ScannedGame> {
        let other = if self.source == Source::Lesta { WG.api } else { LESTA.api };
        let mut out = Vec::new();
        for dir in folders {
            report::read(1);
            if is_away(dir) {
                out.push(unseen(self.source, dir));
                continue;
            }
            let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            // a folder taken over from the other client belongs to the one whose helper it has
            if !dir.join(self.api).is_file() && dir.join(other).is_file() {
                report::dropped(&name, "belongs to the other Game Center");
                continue;
            }
            if read_file(&dir.join("game_info.xml"), "game_info.xml").is_some_and(|x| not_installed(&x)) {
                report::dropped(&name, "not installed according to the client");
                continue;
            }
            let Some(m) = read_file(&dir.join("game_metadata").join("metadata.xml"), "metadata.xml").and_then(|x| parse_metadata(&x)) else {
                report::dropped(&name, "no readable metadata.xml");
                continue;
            };
            if !m.exes.iter().any(|e| dir.join(e).is_file()) {
                report::dropped(&m.title, "its program is missing");
                continue;
            }
            // no hint of a program: the one started often hands over to another (`win64\WorldOfTanks.exe`)
            let mut g = ScannedGame::new(self.source, m.app_id, m.title, true);
            g.install_dir = Some(dir.clone());
            add(&mut out, g, &kept);
        }
        by_title(out)
    }

    fn installed(&self) -> Vec<ScannedGame> {
        let mut folders = Vec::new();
        if let Some(d) = self.data() {
            app_folders(&d.join("apps"), 3, &mut folders);
        }
        folders.extend(self.listed(&reg::uninstall_entries()));
        report::key("list", &format!("game folders of {} ({})", self.name, folders.len()), !folders.is_empty());
        self.games(&folders)
    }
}

/// The program of the game in `dir`.
fn start(dir: &Path) -> Option<LaunchCmd> {
    let m = parse_metadata(&read_file(&dir.join("game_metadata").join("metadata.xml"), "metadata.xml")?)?;
    m.exes.iter().find(|e| dir.join(e).is_file()).map(|e| run(dir, e, vec![]))
}

fn uninstall_in(dir: &Path, api: &str) -> Option<LaunchCmd> {
    dir.join(api).is_file().then(|| run(dir, Path::new(api), vec!["--uninstall".into()]))
}

/// The client asks before it removes the game.
pub fn uninstall_cmd(source: Source, id: &str) -> Option<LaunchCmd> {
    let c = if source == Source::Lesta { LESTA } else { WG };
    let dir = c.installed().into_iter().find(|g| g.native_id == id)?.install_dir?;
    uninstall_in(&dir, c.api)
}

impl LibrarySource for GameCenter {
    fn id(&self) -> Source {
        self.source
    }
    fn detect(&self) -> LauncherInfo {
        let exe = self.exe();
        LauncherInfo { installed: exe.is_some(), exe }
    }
    fn scan(&self) -> Result<Vec<ScannedGame>, SourceError> {
        Ok(self.installed())
    }
    fn launch_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        game.install_dir.as_deref().and_then(start).ok_or_else(|| SourceError::Unsupported(format!("no program known for {}", game.id)))
    }
    fn install_cmd(&self, _: &Game) -> Result<LaunchCmd, SourceError> {
        Err(no_link(self.name))
    }
    fn open_launcher_cmd(&self) -> Result<LaunchCmd, SourceError> {
        open(self.exe())
    }
}

#[cfg(test)]
mod tests {
    use super::super::testdir::{junk, Dir};
    use super::*;

    const V5: &str = "<?xml version=\"1.0\"?><protocol version=\"5.0\"><app_id>WOWS.WW.PRODUCTION</app_id>\
        <shortcut_name>World of Warships &amp; more</shortcut_name><executable_name>WorldOfWarships.exe</executable_name></protocol>";
    const V6: &str = "<protocol version=\"6.2\"><predefined_section><app_id>MT.RU.PRODUCTION</app_id><name>x</name>\
        <shortcut_name>Мир танков</shortcut_name><executables><executable arch=\"x86\">win32/Tanki.exe</executable>\
        <executable arch=\"x64\">win64\\Tanki.exe</executable><executable emul=\"wgc_mac\">mac.exe</executable></executables></predefined_section></protocol>";

    #[test]
    fn both_layouts() {
        let a = parse_metadata(V5).unwrap();
        assert_eq!((a.app_id.as_str(), a.title.as_str(), a.exes), ("WOWS.WW.PRODUCTION", "World of Warships & more", vec!["WorldOfWarships.exe".into()]));
        let b = parse_metadata(V6).unwrap();
        assert_eq!(b.title, "Мир танков");
        assert_eq!(b.exes, [["win64", "Tanki.exe"].iter().collect::<PathBuf>(), ["win32", "Tanki.exe"].iter().collect()]);
        assert_eq!(parse_metadata(&V5.replace("WOWS.WW", "../x")), None);
        // a program outside of the folder is as good as none
        assert!(parse_metadata(&V5.replace("WorldOfWarships.exe", r"..\..\evil.exe")).unwrap().exes.is_empty());
        for j in junk() {
            assert_eq!(parse_metadata(&crate::util::decode_text(&j)), None);
        }
    }

    #[test]
    fn a_folder_on_a_missing_drive_stands_for_its_game() {
        let Some(root) = hex_platform::drives::unused_root() else { return };
        let g = WG.games(&[root.join("WoWS"), root.join("Tanki")]);
        assert_eq!(g.iter().map(|g| g.install_dir.clone()).collect::<Vec<_>>(), [Some(root.join("WoWS")), Some(root.join("Tanki"))]);
        assert!(g.iter().all(|g| g.native_id.is_empty() && g.installed));
    }

    #[test]
    fn games_of_both_clients() {
        let d = Dir::new("wgc");
        let info = |on: bool| format!("<protocol><game><id>x</id><installed>{on}</installed></game></protocol>");
        for (dir, meta, exe, api) in [("WoWS", V5, "WorldOfWarships.exe", "wgc_api.exe"), ("Tanki", V6, "win64/Tanki.exe", "lgc_api.exe")] {
            d.put(&format!("{dir}/game_metadata/metadata.xml"), meta);
            d.put(&format!("{dir}/game_info.xml"), info(true));
            d.put(&format!("{dir}/{exe}"), "x");
            d.put(&format!("{dir}/{api}"), "x");
        }
        d.put("Half/game_metadata/metadata.xml", V5.replace("WOWS", "HALF"));
        d.put("Half/game_info.xml", info(false));
        d.put("Half/WorldOfWarships.exe", "x");
        d.put("NoExe/game_metadata/metadata.xml", V5.replace("WOWS", "NOEXE"));
        for (i, j) in junk().into_iter().enumerate() {
            d.put(&format!("junk{i}/game_metadata/metadata.xml"), &j);
            d.put(&format!("apps/junk{i}"), j);
        }
        for dir in ["WoWS", "Tanki", "Half", "NoExe", "nowhere"] {
            d.put(&format!("apps/{dir}/1"), format!("{}\r\n", d.join(dir).display()));
        }
        let mut folders = Vec::new();
        app_folders(&d.join("apps"), 3, &mut folders);
        folders.extend((0..junk().len()).map(|i| d.join(format!("junk{i}"))));
        let ids = |c: &GameCenter| c.games(&folders).iter().map(ScannedGame::id).collect::<Vec<_>>();
        assert_eq!(ids(&WG), ["wargaming:WOWS.WW.PRODUCTION"]);
        assert_eq!(ids(&LESTA), ["lesta:MT.RU.PRODUCTION"]);

        let Some(LaunchCmd::Exe { exe, cwd, .. }) = start(&d.join("Tanki")) else { panic!() };
        assert_eq!((PathBuf::from(&exe), cwd.map(PathBuf::from)), (d.join("Tanki").join("win64").join("Tanki.exe"), Some(d.join("Tanki").join("win64"))));
        assert!(start(&d.join("NoExe")).is_none() && start(&d.join("nowhere")).is_none());
        let Some(LaunchCmd::Exe { exe, args, .. }) = uninstall_in(&d.join("WoWS"), WG.api) else { panic!() };
        assert!(exe.ends_with("wgc_api.exe") && args == ["--uninstall"]);
        assert!(uninstall_in(&d.join("Half"), WG.api).is_none());
    }

    #[test]
    fn folders_of_the_uninstall_list() {
        let u = |cmd: &str| Uninstall { uninstall: Some(cmd.into()), ..Default::default() };
        let game = if cfg!(windows) { r"D:\Games\Tanks Blitz\lgc_api.exe" } else { "/d/Games/Tanks Blitz/lgc_api.exe" };
        let list = [u(&format!("\"{game}\" --uninstall")), u("\"/d/Games/unins000.exe\""), Uninstall::default()];
        assert!(WG.listed(&list).is_empty());
        let got = LESTA.listed(&list);
        assert_eq!(got.len(), 1);
        assert!(got[0].ends_with("Tanks Blitz"));
    }
}
