//! Where Hex keeps its files on each OS. Pure: the environment comes in as [`PathEnv`], so every rule is tested on any OS.
//!
//! Order, everywhere: `HEX_DATA` (tests, sandboxes) > portable `<exe dir>/data` when it exists > the OS location.
//! - Windows: `%USERPROFILE%\.hex-launcher` (unchanged: the Windows adapter calls `hex_store::Paths::default_root`).
//! - Linux: `$XDG_DATA_HOME/hex-launcher` (`~/.local/share/hex-launcher`).
//! - macOS: `~/Library/Application Support/Hex Launcher`.
//!
//! Caches and logs lie inside that folder on every system.

use crate::platform::Os;
use std::path::PathBuf;

/// Folder name on Linux (XDG style, lower case).
pub const LINUX_DIR: &str = "hex-launcher";
/// Folder name on macOS (the product name, as Apple apps do).
pub const MAC_DIR: &str = "Hex Launcher";
/// Folder name on Windows, inside the user profile.
pub const WINDOWS_DIR: &str = ".hex-launcher";

/// The inputs of the rules. Empty strings count as unset.
#[derive(Debug, Clone, Default)]
pub struct PathEnv {
    pub hex_data: Option<PathBuf>,
    /// Folder of the running executable.
    pub exe_dir: Option<PathBuf>,
    pub home: Option<PathBuf>,
    pub xdg_data_home: Option<PathBuf>,
}

impl PathEnv {
    /// Reads the real environment. `home` is `USERPROFILE` on Windows and `HOME` elsewhere.
    pub fn from_process() -> PathEnv {
        let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
        PathEnv {
            hex_data: var("HEX_DATA"),
            exe_dir: crate::host::app_exe().ok().and_then(|p| p.parent().map(PathBuf::from)),
            home: if cfg!(windows) { var("USERPROFILE") } else { var("HOME") },
            xdg_data_home: var("XDG_DATA_HOME"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    pub home: Option<PathBuf>,
    pub data: PathBuf,
}

/// XDG says relative values must be ignored.
fn absolute(p: &Option<PathBuf>) -> Option<PathBuf> {
    p.as_ref().filter(|p| p.is_absolute() || p.has_root()).cloned()
}

/// The rules. `portable_exists` tells whether `<exe dir>/data` is a directory (injected for tests).
pub fn resolve(os: Os, env: &PathEnv, portable_exists: impl Fn(&std::path::Path) -> bool) -> AppPaths {
    let home = env.home.clone().filter(|h| !h.as_os_str().is_empty());
    let pinned =
        env.hex_data.clone().filter(|p| !p.as_os_str().is_empty()).or_else(|| env.exe_dir.as_ref().map(|d| d.join("data")).filter(|d| portable_exists(d)));
    if let Some(data) = pinned {
        return AppPaths { home, data };
    }
    // No home at all (service accounts, broken env): a relative folder, like hex-store does today.
    let h = home.clone().unwrap_or_default();
    let data = match os {
        Os::Windows => h.join(WINDOWS_DIR),
        Os::Linux => absolute(&env.xdg_data_home).unwrap_or_else(|| h.join(".local/share")).join(LINUX_DIR),
        Os::Macos => h.join("Library").join("Application Support").join(MAC_DIR),
    };
    AppPaths { home, data }
}

/// The data folder, when it is Hex's alone. One the user named (`HEX_DATA`, a portable `data`) keeps the permissions they gave it.
#[cfg_attr(not(unix), allow(dead_code))]
fn own_dir(p: &AppPaths) -> Option<&PathBuf> {
    Some(&p.data).filter(|d| d.file_name().is_some_and(|n| n == LINUX_DIR || n == MAC_DIR))
}

/// [`crate::caps::Paths`] over a fixed [`AppPaths`] (Linux, macOS, tests).
pub struct FixedPaths(pub AppPaths);

impl crate::caps::Paths for FixedPaths {
    fn home_dir(&self) -> Option<PathBuf> {
        self.0.home.clone()
    }
    fn data_dir(&self) -> PathBuf {
        self.0.data.clone()
    }
    #[cfg(unix)]
    fn keep_private(&self) {
        if let Some(d) = own_dir(&self.0) {
            let _ = std::fs::create_dir_all(d);
            let _ = self.close_to_others(d);
        }
    }
    fn close_to_others(&self, dir: &std::path::Path) -> crate::error::Result<()> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir)?.permissions().mode();
            if mode & 0o077 != 0 {
                std::fs::set_permissions(dir, std::fs::Permissions::from_mode(mode & 0o700))?;
            }
        }
        let _ = dir;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn env(home: &str) -> PathEnv {
        PathEnv { home: Some(PathBuf::from(home)), exe_dir: Some(PathBuf::from("/opt/hex")), ..Default::default() }
    }
    fn never(_: &Path) -> bool {
        false
    }

    #[test]
    fn only_folders_of_hex_are_made_private() {
        let at = |os, hex_data: Option<&str>| {
            let env = PathEnv { home: Some("/home/u".into()), hex_data: hex_data.map(PathBuf::from), ..Default::default() };
            own_dir(&resolve(os, &env, |_| false)).map(|p| p.to_string_lossy().replace('\\', "/"))
        };
        assert_eq!(at(Os::Linux, None).as_deref(), Some("/home/u/.local/share/hex-launcher"));
        assert!(at(Os::Macos, None).is_some());
        assert_eq!(at(Os::Linux, Some("/home/u")), None);
    }

    #[cfg(unix)]
    #[test]
    fn other_users_cannot_enter() {
        use crate::caps::Paths;
        use std::os::unix::fs::PermissionsExt;
        let base = std::env::temp_dir().join(format!("hex-private-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let env = PathEnv { home: Some(base.clone()), ..Default::default() };
        let p = resolve(Os::Linux, &env, |_| false);
        std::fs::create_dir_all(&p.data).unwrap();
        std::fs::set_permissions(&p.data, std::fs::Permissions::from_mode(0o755)).unwrap();
        FixedPaths(p.clone()).keep_private();
        assert_eq!(std::fs::metadata(&p.data).unwrap().permissions().mode() & 0o777, 0o700);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn linux_follows_xdg_and_ignores_relative_values() {
        let p = resolve(Os::Linux, &env("/home/u"), never);
        assert_eq!(p.data, Path::new("/home/u/.local/share/hex-launcher"));
        let mut e = env("/home/u");
        e.xdg_data_home = Some("/data/x".into());
        assert_eq!(resolve(Os::Linux, &e, never).data, Path::new("/data/x/hex-launcher"));
        e.xdg_data_home = Some("relative/data".into());
        assert_eq!(resolve(Os::Linux, &e, never).data, Path::new("/home/u/.local/share/hex-launcher"));
    }

    #[test]
    fn macos_uses_library_folders() {
        let p = resolve(Os::Macos, &env("/Users/u"), never);
        assert_eq!(p.data, Path::new("/Users/u/Library/Application Support/Hex Launcher"));
    }

    #[test]
    fn windows_keeps_todays_root() {
        let p = resolve(Os::Windows, &env(r"C:\Users\u"), never);
        assert_eq!(p.data, Path::new(r"C:\Users\u").join(".hex-launcher"));
    }

    #[test]
    fn hex_data_then_portable_win_everywhere() {
        let mut e = env("/home/u");
        e.hex_data = Some("/tmp/sandbox".into());
        for os in [Os::Windows, Os::Linux, Os::Macos] {
            let p = resolve(os, &e, |_| true);
            assert_eq!(p.data, Path::new("/tmp/sandbox"));
        }
        let p = resolve(Os::Linux, &env("/home/u"), |d| d == Path::new("/opt/hex/data"));
        assert_eq!(p.data, Path::new("/opt/hex/data"));
    }

    #[test]
    fn missing_home_gives_relative_folders_not_a_panic() {
        let p = resolve(Os::Linux, &PathEnv::default(), never);
        assert_eq!(p.data, Path::new(".local/share/hex-launcher"));
        assert!(p.home.is_none());
    }
}
