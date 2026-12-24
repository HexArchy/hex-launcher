//! What the emulator reader may look at: well-known folders, installed programs, shortcuts. Everything is a plain value, so a test builds
//! any of the three systems inside a temporary folder.

use hex_platform::{lnk::parse_lnk, KnownFolders, Os, Platform};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

/// Words an emulator's folder or shortcut starts with; nothing else is opened.
pub const WORDS: &[&str] = &["retroarch", "dolphin", "pcsx2", "duckstation", "ppsspp", "rpcs3", "cemu", "ryujinx", "es-de", "emulationstation"];

pub struct Env {
    pub os: Os,
    pub folders: KnownFolders,
    /// Roots of the fixed drives (Windows).
    pub drives: Vec<PathBuf>,
    /// `$PATH` and the usual program folders (Linux).
    pub bins: Vec<PathBuf>,
    /// Where Flatpak keeps its apps (Linux).
    pub flatpaks: Vec<PathBuf>,
    /// Install folders of programs whose name starts with one of [`WORDS`] (Windows).
    pub installed: Vec<PathBuf>,
    /// Programs that shortcuts of the Start menu and the desktop lead to (Windows).
    pub linked: Vec<PathBuf>,
    /// The folder Dolphin was told to keep its settings in (Windows).
    pub dolphin_user: Option<PathBuf>,
    /// Programs in folders the user pointed at.
    pub added: Vec<PathBuf>,
    /// `$ESDE_APPDATA_DIR`.
    pub esde_data: Option<PathBuf>,
}

fn known_word(name: &str) -> bool {
    let n = name.to_lowercase();
    WORDS.iter().any(|w| n.contains(w))
}

fn shortcuts(dir: &Path, depth: u8, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten().take(2000) {
        let p = e.path();
        if crate::util::entry_is_dir(&e) {
            if depth > 0 {
                shortcuts(&p, depth - 1, out);
            }
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) && known_word(&e.file_name().to_string_lossy()) {
            out.push(p);
        }
    }
}

impl Env {
    pub fn real() -> Env {
        let os = Os::current();
        let folders = Platform::shared().folders().known();
        let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty());
        let mut env = Env {
            os,
            drives: hex_platform::packages::fixed_drives(),
            bins: Vec::new(),
            flatpaks: Vec::new(),
            installed: Vec::new(),
            linked: Vec::new(),
            dolphin_user: None,
            added: Vec::new(),
            esde_data: var("ESDE_APPDATA_DIR").map(PathBuf::from).filter(|p| p.is_absolute()),
            folders,
        };
        match os {
            Os::Windows => {
                use crate::reg::{self, Hive};
                env.installed = reg::uninstall_entries()
                    .into_iter()
                    .filter(|u| known_word(&u.name))
                    .filter_map(|u| {
                        u.location.map(|l| crate::util::win_path(&l)).or_else(|| crate::util::exe_from_command(&u.icon?)?.parent().map(Path::to_path_buf))
                    })
                    .collect();
                env.dolphin_user = reg::string(Hive::Cu, r"Software\Dolphin Emulator", "UserConfigPath").map(|p| crate::util::win_path(&p));
                let mut links = Vec::new();
                let menu = "Microsoft/Windows/Start Menu/Programs";
                for d in [env.folders.config.as_ref().map(|d| d.join(menu)), env.folders.program_data.as_ref().map(|d| d.join(menu))].into_iter().flatten() {
                    shortcuts(&d, 2, &mut links);
                }
                for d in [env.folders.desktop.clone(), env.folders.public.as_ref().map(|d| d.join("Desktop"))].into_iter().flatten() {
                    shortcuts(&d, 0, &mut links);
                }
                env.linked = links
                    .iter()
                    .filter(|p| std::fs::metadata(p).is_ok_and(|m| m.len() < 256 * 1024))
                    .filter_map(|p| parse_lnk(&std::fs::read(p).ok()?)?.target)
                    .map(PathBuf::from)
                    .collect();
            }
            Os::Linux => {
                env.bins = var("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
                env.bins.extend(["/usr/bin", "/usr/local/bin", "/usr/games", "/run/current-system/sw/bin"].map(PathBuf::from));
                env.flatpaks = vec!["/var/lib/flatpak/app".into()];
                env.flatpaks.extend(env.folders.home.as_ref().map(|h| h.join(".local/share/flatpak/app")));
            }
            Os::Macos => {}
        }
        env
    }

    pub fn home(&self, rest: &str) -> Option<PathBuf> {
        self.folders.home.as_ref().map(|h| h.join(rest))
    }
    pub fn config(&self, rest: &str) -> Option<PathBuf> {
        self.folders.config.as_ref().map(|h| h.join(rest))
    }
    pub fn local(&self, rest: &str) -> Option<PathBuf> {
        self.folders.local.as_ref().map(|h| h.join(rest))
    }
    pub fn documents(&self, rest: &str) -> Option<PathBuf> {
        self.folders.documents.as_ref().map(|h| h.join(rest))
    }

    /// A path another program wrote into its file: absolute, or relative to `base`. `None` for a network share (asking for one would hand
    /// this account's name to whatever server a file names) and for what is no path.
    pub fn path(&self, text: &str, base: Option<&Path>) -> Option<PathBuf> {
        let t = text.trim();
        if t.is_empty() || t.len() > 4096 || t.contains('\0') {
            return None;
        }
        let t = if self.os == Os::Windows { t.replace('/', "\\") } else { t.to_string() };
        if self.os == Os::Windows && t.starts_with(r"\\") {
            super::report::problem("folder", "on a network share, not read");
            return None;
        }
        let p = match t.strip_prefix('~') {
            Some(rest) if rest.is_empty() || rest.starts_with(['/', '\\']) => self.folders.home.as_ref()?.join(rest.trim_start_matches(['/', '\\'])),
            _ => PathBuf::from(&t),
        };
        let p = if p.is_absolute() { p } else { base?.join(p) };
        Some(tidy(&p))
    }
}

/// `a/b/../c/.` -> `a/c`, without asking the disk.
pub fn tidy(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    out
}

/// "Does this file exist" for thousands of files of a few folders: every folder is listed once.
pub struct Disk {
    fold: bool,
    dirs: RefCell<HashMap<PathBuf, HashSet<String>>>,
}

impl Disk {
    pub fn new(os: Os) -> Disk {
        Disk { fold: os != Os::Linux, dirs: RefCell::default() }
    }
    fn name(&self, s: &str) -> String {
        if self.fold {
            s.to_lowercase()
        } else {
            s.to_string()
        }
    }
    pub fn has(&self, p: &Path) -> bool {
        let (Some(dir), Some(name)) = (p.parent(), p.file_name()) else { return false };
        let name = self.name(&name.to_string_lossy());
        if let Some(set) = self.dirs.borrow().get(dir) {
            return set.contains(&name);
        }
        let set: HashSet<String> =
            std::fs::read_dir(dir).map(|rd| rd.flatten().map(|e| self.name(&e.file_name().to_string_lossy())).collect()).unwrap_or_default();
        let has = set.contains(&name);
        self.dirs.borrow_mut().insert(dir.to_path_buf(), set);
        has
    }
    /// The first of `dir/stem.ext` that exists.
    pub fn picture(&self, dir: &Path, stem: &str) -> Option<PathBuf> {
        if stem.is_empty() || stem.contains(['/', '\\']) {
            return None;
        }
        ["png", "jpg", "jpeg", "webp"].iter().map(|x| dir.join(format!("{stem}.{x}"))).find(|p| self.has(p))
    }
}

const MAX_DEPTH: usize = 8;
const MAX_SEEN: usize = 200_000;

/// The game files of a folder the user gave an emulator. `exts` are lowercase, without a dot. Parts of a disc image (`.bin` next to its
/// `.cue`) are left out; links that lead back up are followed once.
pub fn walk(root: &Path, deep: bool, exts: &[&str]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut seen = 0usize;
    let mut links: HashSet<PathBuf> = HashSet::new();
    let mut todo = vec![(root.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = todo.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        let mut here: Vec<PathBuf> = Vec::new();
        let mut sheet = false;
        for e in rd.flatten() {
            seen += 1;
            if seen > MAX_SEEN {
                super::report::problem("folder", format!("more than {MAX_SEEN} files, the rest is not read"));
                out.extend(here);
                out.sort();
                return out;
            }
            let name = e.file_name();
            let name = name.to_string_lossy();
            // `._Game.iso`: what macOS leaves on foreign drives
            if name.starts_with('.') {
                continue;
            }
            let p = e.path();
            let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
            if crate::util::entry_is_dir(&e) {
                if ext == "m3u" && exts.contains(&"m3u") {
                    // ES-DE: a folder `Game.m3u` is the game, the list of its discs lies inside under the same name
                    let inner = p.join(&*name);
                    if inner.is_file() {
                        here.push(inner);
                    }
                    continue;
                }
                let linked = e.file_type().is_ok_and(|t| t.is_symlink());
                if deep && depth < MAX_DEPTH && (!linked || std::fs::canonicalize(&p).is_ok_and(|c| links.insert(c))) {
                    todo.push((p, depth + 1));
                }
                continue;
            }
            sheet |= matches!(ext.as_str(), "cue" | "ccd" | "gdi" | "m3u" | "mds");
            if exts.contains(&ext.as_str()) {
                here.push(p);
            }
        }
        if sheet {
            here.retain(|p| !p.extension().is_some_and(|x| ["bin", "img", "mdf"].iter().any(|b| x.eq_ignore_ascii_case(b))));
        }
        out.extend(here);
    }
    out.sort();
    out
}

/// A text file of another program, or `None` (with a line for the diagnosis when it is there and unusable).
pub fn text(p: &Path, what: &str, max: u64) -> Option<String> {
    let m = std::fs::metadata(p).ok().filter(std::fs::Metadata::is_file)?;
    if m.len() > max {
        super::report::problem(what, "far too big, not read");
        return None;
    }
    crate::util::read_text(p).map_err(|e| super::report::unreadable(what, &e)).ok()
}
