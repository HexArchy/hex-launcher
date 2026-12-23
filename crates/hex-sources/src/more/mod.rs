//! Launchers with a smaller share of PCs, each in a file of its own: VK Play, Wargaming and Lesta Game Center, HoYoPlay, Humble App,
//! IndieGala, Game Jolt, Legacy Games and the Minecraft instances of Prism Launcher and MultiMC. They appear only where found.
//!
//! Every file names where its facts come from. The records read here belong to other programs, so nothing in them is trusted: an id goes
//! into a link only when it is made of plain characters, and a program is started only from inside the folder of its own game.

pub mod gamejolt;
pub mod hoyoplay;
pub mod humble;
pub mod indiegala;
pub mod legacy;
pub mod prism;
pub mod vkplay;
pub mod wargaming;

use crate::report;
use crate::util::{copy_of_other_store, decode_text, exe_from_command};
use hex_core::{Game, LaunchCmd, LibrarySource, ScannedGame, SourceError};
use std::io::Read;
use std::path::{Path, PathBuf};

/// Every launcher of this module, in launcher-bar order.
pub fn sources() -> Vec<Box<dyn LibrarySource>> {
    vec![
        Box::new(vkplay::VkPlaySource),
        Box::new(wargaming::WG),
        Box::new(wargaming::LESTA),
        Box::new(hoyoplay::HoyoplaySource),
        Box::new(humble::HumbleSource),
        Box::new(indiegala::IndiegalaSource),
        Box::new(gamejolt::GamejoltSource),
        Box::new(legacy::LegacySource),
        Box::new(prism::PrismSource),
    ]
}

/// Larger than any real record of these launchers; a bigger file is not one.
const MAX_FILE: u64 = 32 * 1024 * 1024;

/// The text of a launcher's file. A file that is there but cannot be read is a problem in the report, a missing one is not.
fn read_file(path: &Path, what: &str) -> Option<String> {
    let read = || -> std::io::Result<Vec<u8>> {
        let mut buf = Vec::new();
        std::fs::File::open(path)?.take(MAX_FILE + 1).read_to_end(&mut buf)?;
        Ok(buf)
    };
    match read() {
        Ok(b) if b.len() as u64 > MAX_FILE => {
            report::problem(what, "far too large");
            None
        }
        Ok(b) => Some(decode_text(&b)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => {
            report::unreadable(what, &e);
            None
        }
    }
}

fn read_json(path: &Path, what: &str) -> Option<serde_json::Value> {
    let text = read_file(path, what)?;
    match serde_json::from_str(&text) {
        Ok(v) => Some(v),
        Err(e) => {
            report::problem(what, format!("not JSON: {e}"));
            None
        }
    }
}

/// An id that may go into a link or an argument.
fn safe_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 128 && !id.starts_with(['-', '.']) && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// A program path as written in a record, relative to its game's folder: plain names only, so it cannot leave the folder.
/// Returned with the separator of this system.
fn inside(rel: &str) -> Option<PathBuf> {
    let parts: Vec<&str> = rel.trim().trim_matches('"').split(['/', '\\']).filter(|p| !p.is_empty() && *p != ".").collect();
    let rooted = rel.trim_start().starts_with(['/', '\\']);
    let bad = |p: &&str| p.trim_matches(['.', ' ']).is_empty() || p.contains(':') || p.chars().any(char::is_control);
    (!rooted && !parts.is_empty() && !parts.iter().any(bad)).then(|| parts.iter().collect())
}

/// [`inside`] for a Windows program.
fn exe_inside(rel: &str) -> Option<PathBuf> {
    inside(rel).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")))
}

/// `dir\rel`, started from the program's own folder.
fn run(dir: &Path, rel: &Path, args: Vec<String>) -> LaunchCmd {
    let exe = dir.join(rel);
    let cwd = exe.parent().map(|p| p.to_string_lossy().into_owned());
    LaunchCmd::Exe { exe: exe.to_string_lossy().into_owned(), args, cwd }
}

/// Starts a game by the program its scan found (`exe_hint` inside `install_dir`).
fn run_hinted(game: &Game) -> Result<LaunchCmd, SourceError> {
    let rel = game.exe_hint.as_deref().and_then(exe_inside);
    match (game.install_dir.as_deref(), rel) {
        (Some(dir), Some(rel)) => Ok(run(dir, &rel, vec![])),
        _ => Err(SourceError::Unsupported(format!("no program known for {}", game.id))),
    }
}

fn no_link(what: &str) -> SourceError {
    SourceError::Unsupported(format!("{what} has no link for that"))
}

/// The command that brings the client up.
fn open(exe: Option<PathBuf>) -> Result<LaunchCmd, SourceError> {
    Ok(LaunchCmd::exe(exe.ok_or(SourceError::NotInstalled)?.to_string_lossy(), vec![]))
}

/// The program registered for a launcher's links, when its file is there.
fn handler_exe(scheme: &str) -> Option<PathBuf> {
    crate::reg::protocol_command(scheme).and_then(|c| exe_from_command(&c)).filter(|p| p.is_file())
}

/// Adds a game once per id, unless Steam or Epic lists the same folder. `exists` answers for files and folders alike.
fn add(out: &mut Vec<ScannedGame>, g: ScannedGame, exists: &dyn Fn(&Path) -> bool) {
    if g.title.trim().is_empty() || out.iter().any(|o| o.native_id == g.native_id) {
        return;
    }
    if let Some(dir) = &g.install_dir {
        if !exists(dir) {
            return report::dropped(&g.title, "folder missing");
        }
        if let Some(store) = copy_of_other_store(dir, exists) {
            return report::dropped(&g.title, &format!("the {store} copy: listed there"));
        }
    }
    out.push(g);
}

fn by_title(mut v: Vec<ScannedGame>) -> Vec<ScannedGame> {
    v.sort_by_key(|g| g.title.to_lowercase());
    v
}

fn env_dir(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute())
}

#[cfg(test)]
pub(crate) mod testdir {
    use std::path::{Path, PathBuf};

    /// A folder of one test, removed at the end.
    pub struct Dir(pub PathBuf);

    impl Dir {
        pub fn new(name: &str) -> Dir {
            let d = std::env::temp_dir().join(format!("hex-more-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Dir(d)
        }
        /// Writes a file with its folders and returns its path.
        pub fn put(&self, rel: &str, bytes: impl AsRef<[u8]>) -> PathBuf {
            let p = self.0.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, bytes).unwrap();
            p
        }
        /// The path as a JSON string would hold it.
        pub fn json(&self, rel: &str) -> String {
            serde_json::to_string(&self.0.join(rel)).unwrap()
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    impl std::ops::Deref for Dir {
        type Target = Path;
        fn deref(&self) -> &Path {
            &self.0
        }
    }

    /// Broken contents every reader has to survive.
    pub fn junk() -> Vec<Vec<u8>> {
        let mut v: Vec<Vec<u8>> = ["", "{", "[]", "{}", "null", "[null, 1, \"x\", {}]", "{\"objects\": 5}", "<a><b", "<!-- ", "\u{0}\u{0}\u{0}"]
            .map(|s| s.as_bytes().to_vec())
            .to_vec();
        v.push((0..4096u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8).collect());
        v.push(vec![0xFF, 0xFE, 0x00]);
        v.push(b"[".repeat(100_000));
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_stay_inside_their_folder() {
        assert_eq!(exe_inside(r"bin/x64\Game.exe"), Some(["bin", "x64", "Game.exe"].iter().collect()));
        assert_eq!(exe_inside("./Game.EXE"), Some("Game.EXE".into()));
        for bad in [
            "",
            "..\\a.exe",
            "a/../../b.exe",
            r"C:\Windows\a.exe",
            "C:a.exe",
            r"\\host\share\a.exe",
            "/a.exe",
            "a.bat",
            "a.exe:x",
            ". ./a.exe",
            "...\\a.exe",
            "a\n.exe",
        ] {
            assert_eq!(exe_inside(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn ids_for_links() {
        assert!(safe_id("0.1177") && safe_id("WOT.RU.PRODUCTION") && safe_id("some-game_2"));
        for bad in ["", "a b", "a/b", "a&b", "-x", "..", "a\"", "ю", &"a".repeat(200)] {
            assert!(!safe_id(bad), "{bad:?}");
        }
    }

    #[test]
    fn files_too_large_or_missing() {
        let d = testdir::Dir::new("files");
        assert!(read_file(&d.join("none"), "x").is_none());
        assert!(read_json(&d.put("a.json", "{"), "x").is_none());
        assert_eq!(read_json(&d.put("b.json", "\u{feff}[1]"), "x"), Some(serde_json::json!([1])));
        let big = std::fs::File::create(d.join("big")).unwrap();
        big.set_len(MAX_FILE + 5).unwrap();
        assert!(read_file(&d.join("big"), "x").is_none());
    }
}
