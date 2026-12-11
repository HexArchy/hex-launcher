//! "Quit game": which processes belong to a running game, and how to close them.
//!
//! Selection is pure (and unit-tested): only processes whose image lies inside the game's install folder, never this
//! process, never a store launcher and never an anti-cheat component (they would be visible to the anti-cheat as tampering).
//! Closing is two-step: [`close_windows`] posts WM_CLOSE to the top-level windows of those pids (no process handle is
//! opened); only when the user confirms "close forcibly" does [`terminate`] open the selected pids (PROCESS_TERMINATE only).

use crate::launch::Matcher;
use crate::procs::ProcInfo;

/// File names (lowercase) that are never closed even when they sit in the game folder.
const NEVER_EXACT: &[&str] = &[
    "steam.exe", "steamwebhelper.exe", "steamservice.exe", "epicgameslauncher.exe", "epicwebhelper.exe", "eadesktop.exe",
    "eabackgroundservice.exe", "origin.exe", "battle.net.exe", "agent.exe", "riotclientservices.exe", "riotclientux.exe",
    "upc.exe", "ubisoftconnect.exe", "galaxyclient.exe", "galaxyclientservice.exe", "vgc.exe", "vgtray.exe", "beservice.exe",
    "beservice_x64.exe", "gameguard.des", "xigncode.exe",
];
/// Prefixes (lowercase) of anti-cheat component names.
const NEVER_PREFIX: &[&str] = &[
    "easyanticheat", "eac_", "eaanticheat", "battleye", "vanguard", "xigncode", "gameguard", "pnkbstr", "uncheater",
];

fn protected_name(name: &str) -> bool {
    let n = name.to_lowercase();
    NEVER_EXACT.contains(&n.as_str()) || NEVER_PREFIX.iter().any(|p| n.starts_with(p))
}

/// Pids of the game's own processes: image inside the install folder, not `me`, not protected.
pub fn select_pids(matcher: &Matcher, procs: &[ProcInfo], me: u32) -> Vec<u32> {
    let mut v: Vec<u32> = procs
        .iter()
        .filter(|p| p.pid != me && p.pid > 4 && matcher.matches_dir(p) && !protected_name(&p.name))
        .map(|p| p.pid)
        .collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// Ask the visible top-level windows of `pids` to close (WM_CLOSE). Returns how many windows were asked.
pub fn close_windows(pids: &[u32]) -> usize {
    #[cfg(windows)]
    {
        win::close_windows(pids)
    }
    #[cfg(not(windows))]
    {
        let _ = pids;
        0
    }
}

/// End the given processes. Returns how many were terminated.
pub fn terminate(pids: &[u32]) -> usize {
    #[cfg(windows)]
    {
        win::terminate(pids)
    }
    #[cfg(not(windows))]
    {
        let _ = pids;
        0
    }
}

#[cfg(windows)]
mod win {
    use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM};
    use windows_sys::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, WM_CLOSE};

    struct Ctx<'a> {
        pids: &'a [u32],
        sent: usize,
    }

    unsafe extern "system" fn each(hwnd: HWND, lp: LPARAM) -> i32 {
        let ctx = &mut *(lp as *mut Ctx);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if ctx.pids.contains(&pid) && IsWindowVisible(hwnd) != 0 && PostMessageW(hwnd, WM_CLOSE, 0, 0) != 0 {
            ctx.sent += 1;
        }
        1
    }

    pub fn close_windows(pids: &[u32]) -> usize {
        let mut ctx = Ctx { pids, sent: 0 };
        unsafe {
            EnumWindows(Some(each), &mut ctx as *mut Ctx as LPARAM);
        }
        ctx.sent
    }

    pub fn terminate(pids: &[u32]) -> usize {
        let mut n = 0;
        for &pid in pids {
            unsafe {
                let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
                if h.is_null() {
                    continue;
                }
                if TerminateProcess(h, 1) != 0 {
                    n += 1;
                }
                CloseHandle(h);
            }
        }
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    fn proc(pid: u32, image: &str) -> ProcInfo {
        ProcInfo { pid, name: image.rsplit('\\').next().unwrap().into(), image: Some(PathBuf::from(image)) }
    }
    const DIR: &str = "C:\\Games\\Foo";

    #[test]
    fn only_processes_inside_the_install_folder() {
        let m = Matcher::new(Some(Path::new(DIR)), None);
        let procs = [
            proc(10, "C:\\Games\\Foo\\foo.exe"),
            proc(11, "C:\\Games\\Foo\\bin\\helper.exe"),
            proc(12, "C:\\Games\\Foobar\\other.exe"),
            proc(13, "C:\\Program Files (x86)\\Steam\\steam.exe"),
            proc(14, "c:\\games\\foo\\BIN\\Tool.EXE"),
            ProcInfo { pid: 15, name: "noimage.exe".into(), image: None },
        ];
        assert_eq!(select_pids(&m, &procs, 999), vec![10, 11, 14]);
    }

    #[test]
    fn never_self_launchers_or_anticheat() {
        let m = Matcher::new(Some(Path::new(DIR)), Some("foo.exe"));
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
