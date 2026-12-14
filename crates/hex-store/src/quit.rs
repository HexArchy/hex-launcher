//! "Quit game": which processes belong to a running game, and how to close them.
//!
//! Only processes whose image lies inside the game's install folder are selected, never this process, a store launcher or
//! an anti-cheat component (touching those looks like tampering). Closing is two-step: [`close_windows`] asks politely
//! (WM_CLOSE to the windows, no process handle), and only after the user confirms does [`terminate`] open the selected pids,
//! with PROCESS_TERMINATE access only.

use crate::launch::Matcher;
use crate::procs::ProcInfo;

/// Lowercase file names that are never closed, even inside the game folder.
const NEVER_EXACT: &[&str] = &[
    "steam.exe",
    "steamwebhelper.exe",
    "steamservice.exe",
    "epicgameslauncher.exe",
    "epicwebhelper.exe",
    "eadesktop.exe",
    "eabackgroundservice.exe",
    "origin.exe",
    "battle.net.exe",
    "agent.exe",
    "riotclientservices.exe",
    "riotclientux.exe",
    "upc.exe",
    "ubisoftconnect.exe",
    "galaxyclient.exe",
    "galaxyclientservice.exe",
    "vgc.exe",
    "vgtray.exe",
    "beservice.exe",
    "beservice_x64.exe",
    "gameguard.des",
    "xigncode.exe",
];
/// Lowercase prefixes of anti-cheat component names.
const NEVER_PREFIX: &[&str] = &["easyanticheat", "eac_", "eaanticheat", "battleye", "vanguard", "xigncode", "gameguard", "pnkbstr", "uncheater"];

fn protected_name(name: &str) -> bool {
    let n = name.to_lowercase();
    NEVER_EXACT.contains(&n.as_str()) || NEVER_PREFIX.iter().any(|p| n.starts_with(p))
}

/// Pids of the game's own processes: image inside the install folder, not `me`, not protected.
pub fn select_pids(matcher: &Matcher, procs: &[ProcInfo], me: u32) -> Vec<u32> {
    let mut v: Vec<u32> = procs.iter().filter(|p| p.pid != me && p.pid > 4 && matcher.matches_dir(p) && !protected_name(&p.name)).map(|p| p.pid).collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// Asks the processes to close (WM_CLOSE to their windows on Windows, SIGTERM on Unix). Returns how many were asked.
pub fn close_windows(pids: &[u32]) -> usize {
    hex_platform::Platform::shared().launcher().close_gracefully(pids).unwrap_or(0)
}

/// Ends the given processes. Returns how many were terminated.
pub fn terminate(pids: &[u32]) -> usize {
    hex_platform::Platform::shared().launcher().terminate(pids).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    /// A Windows-style fixture path as this OS writes it (`C:\Games\Foo` becomes `/Games/Foo` off Windows).
    fn p(s: &str) -> String {
        if cfg!(windows) {
            return s.to_string();
        }
        let s = s.replace('\\', "/");
        match s.as_bytes() {
            [d, b':', ..] if d.is_ascii_alphabetic() => s[2..].to_string(),
            _ => s,
        }
    }

    fn proc(pid: u32, image: &str) -> ProcInfo {
        let image = p(image);
        ProcInfo { pid, name: image.rsplit(['/', '\\']).next().unwrap().into(), image: Some(PathBuf::from(image)) }
    }
    const DIR: &str = "C:\\Games\\Foo";

    #[test]
    fn only_processes_inside_the_install_folder() {
        let m = Matcher::new(Some(Path::new(&p(DIR))), None);
        let procs = [
            proc(10, "C:\\Games\\Foo\\foo.exe"),
            proc(11, "C:\\Games\\Foo\\bin\\helper.exe"),
            proc(12, "C:\\Games\\Foobar\\other.exe"),
            proc(13, "C:\\Program Files (x86)\\Steam\\steam.exe"),
            proc(14, "c:\\games\\foo\\BIN\\Tool.EXE"),
            ProcInfo { pid: 15, name: "noimage.exe".into(), image: None },
        ];
        // Windows paths ignore case, Unix paths do not
        assert_eq!(select_pids(&m, &procs, 999), if cfg!(windows) { vec![10, 11, 14] } else { vec![10, 11] });
    }

    #[test]
    fn never_self_launchers_or_anticheat() {
        let m = Matcher::new(Some(Path::new(&p(DIR))), Some("foo.exe"));
        let procs = [
            proc(20, "C:\\Games\\Foo\\foo.exe"),
            proc(21, "C:\\Games\\Foo\\EasyAntiCheat_EOS.exe"),
            proc(22, "C:\\Games\\Foo\\BEService.exe"),
            proc(23, "C:\\Games\\Foo\\steam.exe"),
            proc(24, "C:\\Games\\Foo\\vgc.exe"),
            proc(25, "C:\\Games\\Foo\\Crash.exe"),
            proc(26, "C:\\Games\\Foo\\self.exe"),
            proc(4, "C:\\Games\\Foo\\system.exe"),
        ];
        assert_eq!(select_pids(&m, &procs, 26), vec![20, 25]);
    }

    #[test]
    fn no_install_folder_selects_nothing() {
        let m = Matcher::new(None, Some("foo.exe"));
        assert!(select_pids(&m, &[proc(30, "C:\\Games\\Foo\\foo.exe")], 1).is_empty());
    }
}
