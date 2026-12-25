//! Files that start a game, and folders as the kernel names them. One answer per OS, asked without `cfg` in the callers.

use crate::platform::Os;
use std::path::{Path, PathBuf};

/// Endings of the files a game can be added from here. Linux has programs without any ending too: [`runnable`].
pub fn game_kinds() -> &'static [&'static str] {
    match Os::current() {
        Os::Windows => &["exe", "lnk", "url"],
        Os::Macos => &["exe", "lnk", "url", "app"],
        Os::Linux => &["desktop", "url"],
    }
}

/// Linux: a file that may be executed. A Windows `.exe` is not one, whatever its bits say: it runs through Steam, Heroic or Lutris.
/// Elsewhere the ending says it ([`game_kinds`]).
#[cfg(target_os = "linux")]
pub fn runnable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let windows = p.extension().is_some_and(|e| ["exe", "lnk", "bat", "msi", "dll"].iter().any(|x| e.eq_ignore_ascii_case(x)));
    !windows && std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}
#[cfg(not(target_os = "linux"))]
pub fn runnable(_: &Path) -> bool {
    false
}

/// Can this very file be started as a program here? Windows: an `.exe`. macOS: an application (`.app` with something inside) or a file that
/// may be executed. Linux: a file that may be executed ([`runnable`]).
#[cfg(windows)]
pub fn startable(p: &Path) -> bool {
    p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"))
}
#[cfg(target_os = "linux")]
pub fn startable(p: &Path) -> bool {
    runnable(p)
}
#[cfg(target_os = "macos")]
pub fn startable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    if p.is_dir() {
        return p.extension().is_some_and(|e| e == "app") && p.join("Contents/Info.plist").is_file();
    }
    std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// The folder under the name the process list uses. On Linux the kernel names a program by its real path, and `/home` is a link on
/// Fedora Atomic, a library may be one anywhere.
pub fn process_path(p: &Path) -> PathBuf {
    if Os::current() == Os::Linux {
        std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
    } else {
        p.to_path_buf()
    }
}

/// The parts of a `.desktop` entry that start something.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Desktop {
    pub name: Option<String>,
    pub program: String,
    pub args: Vec<String>,
    pub folder: Option<String>,
}

/// Reads the `[Desktop Entry]` group (Desktop Entry Specification): `Exec` with its quotes, escapes and `%f` style codes.
pub fn parse_desktop(text: &str) -> Option<Desktop> {
    let group: Vec<&str> = text.lines().map(str::trim).skip_while(|l| *l != "[Desktop Entry]").skip(1).take_while(|l| !l.starts_with('[')).collect();
    let get = |k: &str| group.iter().find_map(|l| l.split_once('=').filter(|(n, _)| n.trim() == k).map(|(_, v)| v.trim())).filter(|v| !v.is_empty());
    if get("Type").is_some_and(|t| t != "Application") {
        return None;
    }
    let exec = get("Exec")?.replace("\\\\", "\\");
    let (mut words, mut cur, mut quoted, mut any) = (Vec::new(), String::new(), false, false);
    let mut it = exec.chars();
    while let Some(c) = it.next() {
        match c {
            '"' => (quoted, any) = (!quoted, true),
            '\\' if quoted => cur.extend(it.next()),
            ' ' | '\t' if !quoted => {
                if any || !cur.is_empty() {
                    words.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            // `%%` is a percent sign, every other code stands for something the desktop fills in
            '%' => cur.extend(it.next().filter(|c| *c == '%')),
            c => cur.push(c),
        }
    }
    if any || !cur.is_empty() {
        words.push(cur);
    }
    let mut words = words.into_iter();
    let program = words.next().filter(|p| !p.is_empty())?;
    Some(Desktop { name: get("Name").map(Into::into), program, args: words.collect(), folder: get("Path").map(Into::into) })
}

/// The program of a `.desktop` entry: a path, or a name looked up on the PATH.
pub fn find_program(name: &str) -> Option<PathBuf> {
    if name.starts_with('/') {
        return Some(PathBuf::from(name)).filter(|p| p.is_file());
    }
    std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(name)).find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_entries() {
        let text = "# x\n[Desktop Entry]\nType=Application\nName=My Game\nExec=\"/opt/My Game/run\" --fast 100%% %U\nPath=/opt/My Game\n[Desktop Action a]\nExec=/bin/rm\n";
        let d = parse_desktop(text).unwrap();
        assert_eq!((d.name.as_deref(), d.program.as_str(), d.folder.as_deref()), (Some("My Game"), "/opt/My Game/run", Some("/opt/My Game")));
        assert_eq!(d.args, ["--fast", "100%"]);
        assert!(parse_desktop("[Desktop Entry]\nType=Link\nURL=https://x\n").is_none());
        assert!(parse_desktop("Exec=/bin/x\n").is_none());
    }

    /// Runs on every system: this test program itself may be started, a text file and a folder may not.
    #[test]
    fn startable_programs() {
        assert!(startable(&std::env::current_exe().unwrap()));
        let dir = std::env::temp_dir().join(format!("hex-start-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("notes.txt"), "x").unwrap();
        assert!(!startable(&dir.join("notes.txt")) && !startable(&dir) && !startable(&dir.join("gone.exe")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn an_application_needs_its_info() {
        let app = std::env::temp_dir().join(format!("hex-app-{}/Game.app", std::process::id()));
        std::fs::create_dir_all(app.join("Contents")).unwrap();
        assert!(!startable(&app));
        std::fs::write(app.join("Contents/Info.plist"), "x").unwrap();
        assert!(startable(&app));
        let _ = std::fs::remove_dir_all(app.parent().unwrap());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn only_executable_files_run() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("hex-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let put = |n: &str, mode: u32| {
            let p = dir.join(n);
            std::fs::write(&p, "x").unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(mode)).unwrap();
            p
        };
        assert!(runnable(&put("game.x86_64", 0o755)) && !runnable(&put("notes", 0o644)));
        assert!(!runnable(&put("Setup.EXE", 0o755)) && !runnable(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
