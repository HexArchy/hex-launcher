//! NVIDIA's GeForce NOW app: is it installed, and does the user have a shortcut to a game in it.
//!
//! NVIDIA documents no way for another program to start the app at one game. Its own window can write a shortcut to a game, on Windows as
//! `GeForce NOW <game>.gfnpc` on the desktop or as an ordinary `.lnk`; opening that file is the one way to a game that belongs to the user
//! and to NVIDIA. So Hex opens such a file when there is one, and otherwise the app and nothing more. The command line inside a shortcut
//! is never built or changed here, and the app's own folders (sign-in, library, settings) are never read: of the app only whether its
//! program file exists, of a `.gfnpc` only its name.

use crate::error::Result;
use crate::folders::KnownFolders;
use std::path::{Path, PathBuf};

pub const FLATPAK_ID: &str = "com.nvidia.geforcenow";

const MAX_FILES: usize = 2000;
const MAX_LNK: u64 = 64 * 1024;

/// The installed app.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CloudApp {
    pub exe: PathBuf,
    pub shortcuts: Vec<Shortcut>,
}

/// A file the user made in the app: opening it starts this game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shortcut {
    pub title: String,
    pub file: PathBuf,
}

pub trait CloudPlay: Send + Sync {
    /// `None`: not installed.
    fn find(&self) -> Option<CloudApp>;
    /// Opens the shortcut as a double click does, or the app itself.
    fn open(&self, app: &CloudApp, shortcut: Option<&Shortcut>) -> Result<()>;
    /// The app can write shortcuts that Hex finds here.
    fn makes_shortcuts(&self) -> bool {
        false
    }
}

/// Where the program is on Windows: it installs itself for one user.
pub fn windows_apps(f: &KnownFolders) -> Vec<PathBuf> {
    f.local.iter().chain(&f.programs).map(|d| d.join("NVIDIA Corporation").join("GeForceNOW").join("CEF").join("GeForceNOW.exe")).collect()
}

pub fn mac_apps(home: &Path) -> Vec<PathBuf> {
    [PathBuf::from("/Applications"), home.join("Applications")].iter().flat_map(|d| ["GeForceNOW.app", "NVIDIA GeForce NOW.app"].map(|n| d.join(n))).collect()
}

/// NVIDIA ships it for Linux as a Flatpak only.
pub fn linux_apps(home: &Path) -> Vec<PathBuf> {
    [home.join(".local/share/flatpak"), PathBuf::from("/var/lib/flatpak")].iter().map(|r| r.join("exports/bin").join(FLATPAK_ID)).collect()
}

/// Folders where a shortcut of the app can lie on Windows.
pub fn shortcut_folders(f: &KnownFolders) -> Vec<PathBuf> {
    let menu = |d: &PathBuf| d.join("Microsoft").join("Windows").join("Start Menu").join("Programs").join("NVIDIA Corporation").join("Games");
    f.desktop.iter().cloned().chain(f.public.iter().map(|p| p.join("Desktop"))).chain(f.config.iter().chain(&f.program_data).map(menu)).collect()
}

/// The game a shortcut is named after. `GeForce NOW Hades`, `Hades on GeForce NOW` -> `Hades`.
pub fn title_of(stem: &str) -> Option<String> {
    const APP: &str = "geforce now";
    // by bytes: the name of the app is ASCII, so a match ends at a character
    let starts = |s: &str, p: &str| s.get(..p.len()).is_some_and(|h| h.eq_ignore_ascii_case(p));
    let ends = |s: &str, p: &str| s.len() >= p.len() && s.get(s.len() - p.len()..).is_some_and(|t| t.eq_ignore_ascii_case(p));
    let mut s = stem.trim();
    if starts(s, "nvidia ") {
        s = &s["nvidia ".len()..];
    }
    if starts(s, APP) {
        s = &s[APP.len()..];
    } else if ends(s, " on geforce now") {
        s = &s[..s.len() - " on geforce now".len()];
    }
    let s = s.trim_matches(|c: char| c.is_whitespace() || matches!(c, '-' | '–' | ':'));
    (!s.is_empty()).then(|| s.to_string())
}

/// Whether an ordinary shortcut starts a game in the app, by its target. What it hands over is only looked at, never used.
pub fn is_game_link(bytes: &[u8]) -> bool {
    let Some(l) = crate::lnk::parse_lnk(bytes) else { return false };
    let target = l.target.or(l.relative).unwrap_or_default();
    let name = target.rsplit(['\\', '/']).next().unwrap_or_default();
    ["GeForceNOW.exe", "GeForceNOWStreamer.exe"].iter().any(|n| name.eq_ignore_ascii_case(n)) && l.arguments.is_some_and(|a| a.contains("cmsId="))
}

pub fn shortcuts_in(folders: &[PathBuf]) -> Vec<Shortcut> {
    let mut out: Vec<Shortcut> = Vec::new();
    for e in folders.iter().filter_map(|d| std::fs::read_dir(d).ok()).flat_map(|d| d.flatten().take(MAX_FILES)) {
        let file = e.path();
        let ext = file.extension().and_then(|x| x.to_str()).unwrap_or_default().to_ascii_lowercase();
        let ours = match ext.as_str() {
            "gfnpc" => file.is_file(),
            "lnk" => small(&file).is_some_and(|b| is_game_link(&b)),
            _ => false,
        };
        let title = if ours { file.file_stem().and_then(|s| s.to_str()).and_then(title_of) } else { None };
        if let Some(title) = title.filter(|t| !out.iter().any(|s| s.title == *t)) {
            out.push(Shortcut { title, file });
        }
    }
    out
}

fn small(p: &Path) -> Option<Vec<u8>> {
    use std::io::Read;
    let f = std::fs::File::open(p).ok()?;
    if f.metadata().ok()?.len() > MAX_LNK {
        return None;
    }
    let mut b = Vec::new();
    f.take(MAX_LNK).read_to_end(&mut b).ok()?;
    Some(b)
}

/// For tests of the app; opens nothing.
#[derive(Default)]
pub struct FakeCloud(pub Option<CloudApp>);

impl CloudPlay for FakeCloud {
    fn find(&self) -> Option<CloudApp> {
        self.0.clone()
    }
    fn open(&self, _: &CloudApp, _: Option<&Shortcut>) -> Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shortcut_is_named_after_its_game() {
        for (name, want) in [
            ("GeForce NOW Hades", Some("Hades")),
            ("NVIDIA GeForce NOW - Hades II", Some("Hades II")),
            ("Baldur's Gate 3 on GeForce NOW", Some("Baldur's Gate 3")),
            ("Ведьмак 3 on geforce now", Some("Ведьмак 3")),
            ("Hades", Some("Hades")),
            ("GeForce NOW", None),
            ("NVIDIA GeForce NOW", None),
            ("ж", Some("ж")),
            ("", None),
        ] {
            assert_eq!(title_of(name).as_deref(), want, "{name}");
        }
    }

    /// The smallest link file with a relative path and arguments.
    fn link(target: &str, args: &str) -> Vec<u8> {
        let mut b = vec![0u8; 0x4C];
        b[0] = 0x4C;
        b[0x14..0x18].copy_from_slice(&(0x8u32 | 0x20 | 0x80).to_le_bytes());
        for s in [target, args] {
            let u: Vec<u16> = s.encode_utf16().collect();
            b.extend((u.len() as u16).to_le_bytes());
            b.extend(u.iter().flat_map(|x| x.to_le_bytes()));
        }
        b
    }

    #[test]
    fn only_links_to_a_game_in_the_app_count() {
        let args = "--url-route=\"#?cmsId=100013311&launchSource=External\"";
        assert!(is_game_link(&link("..\\CEF\\GeForceNOWStreamer.exe", args)));
        assert!(is_game_link(&link("..\\CEF\\geforcenow.exe", args)));
        assert!(!is_game_link(&link("..\\CEF\\GeForceNOW.exe", "")), "the app itself");
        assert!(!is_game_link(&link("..\\evil\\NotGeForceNOW.exe", args)));
        assert!(!is_game_link(b"not a link"));
        assert!(!is_game_link(&[]));
    }

    #[test]
    fn shortcuts_are_found_by_name_and_target() {
        let dir = std::env::temp_dir().join(format!("hex-test-gfn-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("GeForce NOW Folder.gfnpc")).unwrap();
        std::fs::write(dir.join("GeForce NOW Hades.gfnpc"), "anything").unwrap();
        std::fs::write(dir.join("Control on GeForce NOW.lnk"), link("GeForceNOWStreamer.exe", "--url-route=#?cmsId=1")).unwrap();
        std::fs::write(dir.join("Steam.lnk"), link("steam.exe", "")).unwrap();
        std::fs::write(dir.join("GeForce NOW notes.txt"), "").unwrap();
        let mut got: Vec<String> = shortcuts_in(&[dir.clone(), dir.join("missing"), dir.clone()]).into_iter().map(|s| s.title).collect();
        got.sort();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(got, ["Control", "Hades"]);
    }

    #[test]
    fn places_on_three_systems() {
        let f = KnownFolders { local: Some("L".into()), programs: vec!["P".into()], desktop: Some("D".into()), config: Some("C".into()), ..Default::default() };
        let w = windows_apps(&f);
        assert_eq!(w.len(), 2);
        assert!(w[0].starts_with("L") && w[0].ends_with("GeForceNOW/CEF/GeForceNOW.exe"));
        let s = shortcut_folders(&f);
        assert!(s[0] == Path::new("D") && s[1].ends_with("NVIDIA Corporation/Games") && s.len() == 2);
        assert!(mac_apps(Path::new("/Users/x")).contains(&PathBuf::from("/Applications/GeForceNOW.app")));
        assert!(linux_apps(Path::new("/home/x")).contains(&PathBuf::from("/var/lib/flatpak/exports/bin/com.nvidia.geforcenow")));
    }
}
