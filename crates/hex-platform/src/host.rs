//! How this process was started, and what that means for the programs it starts.
//!
//! Linux only in effect: an AppImage puts its own libraries, GTK modules and data folders in front of the system's through environment
//! variables, which every child inherits. A game, `steam` or `zenity` then loads libraries of another distribution and crashes.
//! [`host_command`] gives a child the environment the desktop had. On Windows and macOS it is a plain `Command`.

use crate::platform::Os;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;

/// A command for a program of the system (not a part of Hex).
pub fn host_command(program: impl AsRef<OsStr>) -> Command {
    let mut c = Command::new(program);
    if cfg!(target_os = "linux") {
        if let Some(dir) = std::env::var_os("APPDIR").filter(|d| !d.is_empty()) {
            for (k, v) in host_env(&dir.to_string_lossy(), std::env::vars_os()) {
                match v {
                    Some(v) => c.env(k, v),
                    None => c.env_remove(k),
                };
            }
        }
    }
    c
}

/// Pure: what has to change in `vars` so that nothing points into the AppImage mounted at `appdir` (`None`: remove).
pub fn host_env(appdir: &str, vars: impl Iterator<Item = (OsString, OsString)>) -> Vec<(OsString, Option<OsString>)> {
    // set by the AppImage's start script without naming its folder
    const OWN: [&str; 6] = ["APPDIR", "APPIMAGE", "ARGV0", "OWD", "GDK_BACKEND", "GTK_THEME"];
    let appdir = appdir.trim_end_matches('/');
    let inside = |p: &str| p.strip_prefix(appdir).is_some_and(|r| r.is_empty() || r.starts_with('/'));
    vars.filter_map(|(k, v)| {
        if k.to_str().is_some_and(|k| OWN.contains(&k)) {
            return Some((k, None));
        }
        let s = v.to_str()?;
        if !s.contains(appdir) {
            return None;
        }
        let rest: Vec<&str> = s.split(':').filter(|p| !p.is_empty() && !inside(p)).collect();
        Some((k, (!rest.is_empty()).then(|| rest.join(":").into())))
    })
    .collect()
}

/// The file that starts Hex again: the `.AppImage` itself (its content is mounted at another place every time), else this executable.
pub fn app_exe() -> std::io::Result<PathBuf> {
    let image = std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| cfg!(target_os = "linux") && p.is_absolute() && p.is_file());
    image.map_or_else(std::env::current_exe, Ok)
}

/// This copy of Hex will not be found here next time: macOS started it from the opened disk image, or from the hidden copy it makes of
/// a download nobody has moved yet (App Translocation). It can neither replace itself nor be named in anything that starts it later.
pub fn in_passing() -> bool {
    std::env::current_exe().is_ok_and(|e| passing_place(Os::current(), &e, read_only(&e)))
}

#[cfg(unix)]
fn read_only(path: &Path) -> bool {
    crate::unix::read_only(path)
}
#[cfg(not(unix))]
fn read_only(_: &Path) -> bool {
    false
}

/// Pure: [`in_passing`] for a program at `exe`; `read_only`: nothing can be written on its volume.
pub fn passing_place(os: Os, exe: &Path, read_only: bool) -> bool {
    let exe = exe.to_string_lossy();
    os == Os::Macos && (exe.contains("/AppTranslocation/") || read_only && exe.starts_with("/Volumes/"))
}

/// What has to be decided before the window system starts: call it first in `main`, while there is one thread.
/// WebKitGTK shows a blank window with NVIDIA's own driver unless it shares pictures through memory. A value set by the user wins.
pub fn prepare() {
    const DMABUF: &str = "WEBKIT_DISABLE_DMABUF_RENDERER";
    if cfg!(target_os = "linux") && std::env::var_os(DMABUF).is_none() && std::path::Path::new("/proc/driver/nvidia/version").exists() {
        std::env::set_var(DMABUF, "1");
    }
}

/// SteamOS Game Mode or another gamescope session: one window at a time, no tray, no notifications, no desktop.
pub fn game_mode() -> bool {
    let is = |k: &str, v: &str| std::env::var(k).is_ok_and(|x| x.eq_ignore_ascii_case(v));
    cfg!(target_os = "linux")
        && (std::env::var_os("GAMESCOPE_WAYLAND_DISPLAY").is_some() || is("XDG_CURRENT_DESKTOP", "gamescope") || is("SteamGamepadUI", "1"))
}

/// Steam must stay up: it runs the whole session (Game Mode) or started Hex itself, which would go down with it.
pub fn steam_is_our_host() -> bool {
    game_mode() || (cfg!(target_os = "linux") && ["SteamGameId", "SteamAppId"].iter().any(|k| std::env::var(k).is_ok_and(|v| !v.is_empty() && v != "0")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_disk_image_and_a_download_that_was_never_moved_are_places_in_passing() {
        let at = |p: &str, ro: bool| passing_place(Os::Macos, Path::new(p), ro);
        assert!(at("/Volumes/Hex Launcher/Hex Launcher.app/Contents/MacOS/hex-launcher", true));
        assert!(at("/private/var/folders/x1/T/AppTranslocation/0F/d/Hex Launcher.app/Contents/MacOS/hex-launcher", true));
        assert!(!at("/Volumes/Games SSD/Hex Launcher.app/Contents/MacOS/hex-launcher", false), "an outer drive is a fine place");
        assert!(!at("/Applications/Hex Launcher.app/Contents/MacOS/hex-launcher", false));
        assert!(!passing_place(Os::Linux, Path::new("/Volumes/x/hex-launcher"), true));
    }

    #[test]
    fn children_do_not_see_the_appimage() {
        let v = |k: &str, v: &str| (OsString::from(k), OsString::from(v));
        let vars = [
            v("APPDIR", "/tmp/.mount_HexAB"),
            v("GDK_BACKEND", "x11"),
            v("LD_LIBRARY_PATH", "/tmp/.mount_HexAB/usr/lib:/tmp/.mount_HexAB/lib"),
            v("XDG_DATA_DIRS", "/tmp/.mount_HexAB/usr/share:/usr/local/share:/usr/share"),
            v("PATH", "/tmp/.mount_HexAB/usr/bin/:/usr/bin"),
            v("HOME", "/home/u"),
            v("NOTE", "/tmp/.mount_HexABC/x"),
        ];
        let got = host_env("/tmp/.mount_HexAB", vars.into_iter());
        let of = |k: &str| got.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_ref().map(|v| v.to_string_lossy().into_owned()));
        assert_eq!(of("APPDIR"), Some(None));
        assert_eq!(of("GDK_BACKEND"), Some(None));
        assert_eq!(of("LD_LIBRARY_PATH"), Some(None));
        assert_eq!(of("XDG_DATA_DIRS"), Some(Some("/usr/local/share:/usr/share".into())));
        assert_eq!(of("PATH"), Some(Some("/usr/bin".into())));
        assert_eq!(of("HOME"), None);
        assert_eq!(of("NOTE"), Some(Some("/tmp/.mount_HexABC/x".into())), "another folder with the same beginning stays");
    }
}
