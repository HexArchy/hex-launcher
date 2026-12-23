//! Which folders may be treated as one game's saves. Restoring replaces everything in a location, so a folder that also
//! holds other things (a drive, the home folder, Documents, a whole game) is refused, whoever named it.

use super::{Result, SaveError};
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};

/// A folder with all its content, or only the files right in it that match a pattern (`slot*.sav`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Loc {
    pub dir: PathBuf,
    #[serde(default)]
    pub files: Option<String>,
}

impl Loc {
    pub fn folder(dir: impl Into<PathBuf>) -> Loc {
        Loc { dir: dir.into(), files: None }
    }

    /// The same place (names compared the way this OS does).
    pub fn same(&self, o: &Loc) -> bool {
        key(&self.dir) == key(&o.dir) && self.files == o.files
    }
}

/// Folder names that hold many programs' data, wherever they are close to a root or inside a Windows prefix of Wine.
const SHARED: &[&str] = &[
    "documents",
    "my documents",
    "my games",
    "saved games",
    "appdata",
    "roaming",
    "local",
    "locallow",
    "application data",
    "local settings",
    "desktop",
    "downloads",
    "program files",
    "program files (x86)",
    "programdata",
    "windows",
    "users",
    "public",
    "steamuser",
    "games",
    "steam",
    "steamlibrary",
    "steamapps",
    "common",
    "compatdata",
    "pfx",
    "drive_c",
    "userdata",
    "onedrive",
    "temp",
    "tmp",
    "home",
    "root",
    "etc",
    "usr",
    "var",
    "opt",
    "mnt",
    "media",
    "library",
    "applications",
    "volumes",
    "system",
    "bin",
    "dev",
    "proc",
    "sys",
    "run",
    "srv",
    "boot",
    "epic games",
    "gog games",
    "backup",
    "backups",
    "work",
    "projects",
    "pictures",
    "music",
    "videos",
];

#[derive(Debug, Clone, Default)]
pub struct Guard {
    /// Home, Documents, AppData, ...: never themselves nor a folder above them.
    pub shared: Vec<PathBuf>,
    /// Install folders: single files with a clear pattern are fine, the whole folder is not.
    pub programs: Vec<PathBuf>,
    /// Nothing inside these (the system folder, Hex's own data).
    pub forbidden: Vec<PathBuf>,
}

/// Components for comparing: lower case where the OS ignores case.
pub(super) fn key(p: &Path) -> Vec<String> {
    let s = |c: Component| c.as_os_str().to_string_lossy().into_owned();
    plain(p).components().map(|c| if cfg!(any(windows, target_os = "macos")) { s(c).to_lowercase() } else { s(c) }).collect()
}

pub(super) fn same_name(a: &str, b: &str) -> bool {
    if cfg!(any(windows, target_os = "macos")) {
        a.to_lowercase() == b.to_lowercase()
    } else {
        a == b
    }
}

/// `p` is `dir` or inside it.
pub(super) fn within(p: &Path, dir: &Path) -> bool {
    key(p).starts_with(&key(dir))
}

/// Without Windows' `\\?\` prefix, when the rest is an ordinary drive path.
fn plain(p: &Path) -> PathBuf {
    match p.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        Some(s) if s.as_bytes().get(1) == Some(&b':') => PathBuf::from(s),
        _ => p.to_path_buf(),
    }
}

pub(super) fn exists(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok()
}

/// One file or folder name that means the same on every system: no separators, streams, device names, trailing dots.
fn safe_name(s: &str) -> bool {
    let stem = s.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.as_bytes()[3].is_ascii_digit());
    let odd = |c: char| c == '/' || c == '\0' || (cfg!(windows) && (c.is_control() || r#"\:<>"|?*"#.contains(c)));
    !s.is_empty() && s != "." && s != ".." && !s.contains(odd) && !(cfg!(windows) && (device || s.ends_with(['.', ' '])))
}

/// A manifest path: relative, `/` separated, nothing that leaves the folder.
pub(super) fn safe_rel(rel: &str) -> bool {
    !rel.is_empty() && rel.len() < 4096 && rel.split('/').all(safe_name)
}

/// `*` and `?`, ignoring case.
pub(super) fn glob(pattern: &str, name: &str) -> bool {
    let (p, n): (Vec<char>, Vec<char>) = (pattern.to_lowercase().chars().collect(), name.to_lowercase().chars().collect());
    let (mut i, mut j, mut star) = (0, 0, None);
    while j < n.len() {
        if i < p.len() && p[i] == '*' {
            star = Some((i, j));
            i += 1;
        } else if i < p.len() && (p[i] == '?' || p[i] == n[j]) {
            i += 1;
            j += 1;
        } else if let Some((si, sj)) = star {
            i = si + 1;
            j = sj + 1;
            star = Some((si, j));
        } else {
            return false;
        }
    }
    p[i..].iter().all(|c| *c == '*')
}

/// Letters and digits before the first wildcard, and in the whole pattern.
fn literal(pattern: &str) -> (usize, usize) {
    let n = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).count();
    (n(pattern.split(['*', '?']).next().unwrap_or("")), n(pattern))
}

impl Guard {
    /// The real path of a location that may be used, or why not. A missing folder is fine (its nearest existing parent is resolved).
    pub fn check(&self, loc: &Loc) -> Result<Loc> {
        let bad = || SaveError::BadPath(loc.dir.clone());
        let raw = plain(&loc.dir);
        if crate::is_unc(&raw) {
            return Err(SaveError::Network(raw));
        }
        if !raw.is_absolute() {
            return Err(bad());
        }
        // `components()` drops inner `.` by itself, so look at the text too
        let text = raw.to_str().ok_or_else(bad)?;
        if text.split(['/', std::path::MAIN_SEPARATOR]).any(|s| s == "." || s == "..") {
            return Err(bad());
        }
        let names =
            |p: &Path| p.components().filter_map(|c| if let Component::Normal(n) = c { n.to_str().map(str::to_owned) } else { None }).collect::<Vec<_>>();
        if !names(&raw).iter().all(|n| safe_name(n)) {
            return Err(bad());
        }
        if let Some(g) = &loc.files {
            if !safe_name(&g.replace(['*', '?'], "x")) || literal(g).1 < 2 {
                return Err(bad());
            }
        }
        self.broad(&raw, loc.files.as_deref())?;
        let base = raw.ancestors().find(|a| exists(a)).ok_or_else(bad)?;
        let real = plain(&std::fs::canonicalize(base).map_err(|e| SaveError::io(base, &e))?);
        if crate::is_unc(&real) {
            return Err(SaveError::Network(real));
        }
        let dir = match raw.strip_prefix(base) {
            Ok(rest) if !rest.as_os_str().is_empty() => real.join(rest),
            _ => real,
        };
        if exists(&dir) && !dir.is_dir() {
            return Err(bad());
        }
        self.broad(&dir, loc.files.as_deref())?;
        Ok(Loc { dir, files: loc.files.clone() })
    }

    fn broad(&self, dir: &Path, files: Option<&str>) -> Result<()> {
        let err = || Err(SaveError::Broad(dir.to_path_buf()));
        let names: Vec<String> =
            dir.components().filter_map(|c| if let Component::Normal(n) = c { Some(n.to_string_lossy().to_lowercase()) } else { None }).collect();
        let Some(last) = names.last() else { return err() };
        let real = |p: &PathBuf| std::fs::canonicalize(p).map(|c| plain(&c)).ok();
        let hit = |list: &[PathBuf], f: &dyn Fn(&Path) -> bool| list.iter().any(|p| f(p) || real(p).is_some_and(|r| f(&r)));
        if hit(&self.forbidden, &|p| within(dir, p) || within(p, dir)) {
            return err();
        }
        let (lead, all) = files.map_or((0, 0), literal);
        // files with a clear name may sit in a shared folder; a bare extension there could match anything
        if hit(&self.shared, &|p| within(p, dir)) && lead < 3 {
            return err();
        }
        if hit(&self.programs, &|p| within(p, dir)) && all < 3 {
            return err();
        }
        let wine = names.iter().any(|n| n == "drive_c");
        if (names.len() < 2 || wine) && SHARED.contains(&last.as_str()) && lead < 3 {
            return err();
        }
        // another person's home, or one inside a Wine prefix
        let homes = names.len() >= 2 && matches!(names[names.len() - 2].as_str(), "users" | "home") && (names.len() == 2 || wine);
        if homes && lead < 3 {
            return err();
        }
        Ok(())
    }
}
