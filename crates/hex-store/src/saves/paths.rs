//! From a readable save path (`%APPDATA%\Game\<user id>`, what PCGamingWiki gives) to folders that exist on this PC.
//! Wiki text is outside data: only paths under a known start are followed, and every result still has to pass the guard.

use super::guard::glob;
use super::Loc;
use hex_platform::{KnownFolders, Os};
use std::path::{Path, PathBuf};

const MAX_LOCS: usize = 16;

/// The known starts of save paths. Several folders per start: a game may use the redirected Documents or the plain one.
#[derive(Debug, Clone, Default)]
pub struct Folders {
    pub starts: Vec<(String, Vec<PathBuf>)>,
    pub user_name: String,
    /// The signed-in Steam account, as a 64-bit id and as the short id. Other accounts' folders are left alone when one matches.
    pub user_ids: Vec<String>,
}

const LOCAL_LOW: &str = r"%USERPROFILE%\AppData\LocalLow";

impl Folders {
    pub fn add(&mut self, start: &str, dirs: impl IntoIterator<Item = PathBuf>) {
        let mut v: Vec<PathBuf> = Vec::new();
        for d in dirs {
            if !v.contains(&d) {
                v.push(d);
            }
        }
        self.starts.push((start.to_lowercase(), v));
        // the most specific start wins (`%USERPROFILE%\Documents` before `%USERPROFILE%`)
        self.starts.sort_by_key(|(s, _)| std::cmp::Reverse(s.len()));
    }

    /// The user folders of a Windows profile laid out the default way (also `drive_c/users/<name>` of a Wine prefix).
    pub fn add_profile(&mut self, home: &Path, documents: Vec<PathBuf>, saved_games: Vec<PathBuf>, roaming: Vec<PathBuf>, local: Vec<PathBuf>) {
        let data = home.join("AppData");
        let with = |mut v: Vec<PathBuf>, d: PathBuf| {
            v.push(d);
            v
        };
        let docs = with(documents, home.join("Documents"));
        self.add(r"%USERPROFILE%\Documents", docs);
        self.add(r"%USERPROFILE%\Saved Games", with(saved_games, home.join("Saved Games")));
        let (roaming, local) = (with(roaming, data.join("Roaming")), with(local, data.join("Local")));
        self.add(r"%USERPROFILE%\AppData\Roaming", roaming.clone());
        self.add("%APPDATA%", roaming);
        self.add(r"%USERPROFILE%\AppData\Local", local.clone());
        self.add("%LOCALAPPDATA%", local);
        self.add(LOCAL_LOW, [data.join("LocalLow")]);
        self.add("%USERPROFILE%", [home.to_path_buf()]);
    }

    /// The starts of this system and of the Windows inside the game's Wine prefixes (`drive_c` folders). `sandbox`: the home folder a
    /// sandboxed Steam gives its games.
    pub fn of_system(os: Os, known: &KnownFolders, prefixes: &[PathBuf], sandbox: Option<&Path>) -> Folders {
        let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let home = known.home.clone().unwrap_or_default();
        let mut f = Folders { user_name: name(&home), ..Default::default() };
        let some = |d: &Option<PathBuf>| d.iter().cloned().collect::<Vec<_>>();
        if !prefixes.is_empty() {
            let users: Vec<PathBuf> = prefixes.iter().filter_map(|c| prefix_home(c)).collect();
            if let Some(first) = users.first() {
                f.user_name = name(first);
                let more = |d: &str| users[1..].iter().map(|u| u.join(d)).collect::<Vec<_>>();
                let documents = users.iter().map(|u| u.join("My Documents")).chain(more("Documents")).collect();
                f.add_profile(first, documents, more("Saved Games"), more("AppData/Roaming"), more("AppData/Local"));
                for (start, dir) in [(LOCAL_LOW, "AppData/LocalLow"), ("%USERPROFILE%", "")] {
                    f.widen(start, more(dir));
                }
            }
            f.add("%PROGRAMDATA%", prefixes.iter().map(|c| c.join("ProgramData")));
            f.add(r"%PUBLIC%\Documents", prefixes.iter().map(|c| c.join("users/Public/Documents")));
            f.add("%PUBLIC%", prefixes.iter().map(|c| c.join("users/Public")));
        } else if os == Os::Windows {
            f.add_profile(&home, some(&known.documents), some(&known.saved_games), some(&known.config), some(&known.local));
            f.add("%PROGRAMDATA%", some(&known.program_data));
            f.add(r"%PUBLIC%\Documents", known.public.iter().map(|p| p.join("Documents")));
            f.add("%PUBLIC%", some(&known.public));
        }
        let boxed = |dirs: &[&str]| sandbox.iter().flat_map(|s| dirs.iter().map(|d| s.join(d)).collect::<Vec<_>>()).collect::<Vec<_>>();
        match os {
            Os::Linux => {
                f.add("<linuxhome>", [home].into_iter().chain(boxed(&[""])));
                f.add("<xdgdatahome>", some(&known.local).into_iter().chain(boxed(&["data", ".local/share"])));
                f.add("<xdgconfighome>", some(&known.config).into_iter().chain(boxed(&["config", ".config"])));
            }
            Os::Macos => f.add("<osxhome>", [home]),
            Os::Windows => {}
        }
        f
    }

    fn widen(&mut self, start: &str, dirs: Vec<PathBuf>) {
        let start = start.to_lowercase();
        if let Some((_, v)) = self.starts.iter_mut().find(|(s, _)| *s == start) {
            v.extend(dirs);
        }
    }

    /// Every folder a start stands for: the guard's "shared" list.
    pub fn all(&self) -> impl Iterator<Item = &PathBuf> {
        self.starts.iter().filter(|(s, _)| !s.starts_with("<game")).flat_map(|(_, v)| v)
    }
}

/// The one user of a prefix: Proton's `steamuser`, else the first that is not `Public`.
fn prefix_home(c: &Path) -> Option<PathBuf> {
    let users = c.join("users");
    let own = users.join("steamuser");
    if own.is_dir() {
        return Some(own);
    }
    let mut v: Vec<PathBuf> = std::fs::read_dir(users)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && p.file_name().is_some_and(|n| !n.eq_ignore_ascii_case("public")))
        .collect();
    v.sort();
    v.into_iter().next()
}

/// Saves kept in the registry: Hex does not copy those.
pub fn is_registry(template: &str) -> bool {
    let t = template.trim().to_ascii_uppercase();
    t.starts_with("HKEY_") || t.starts_with("HKCU") || t.starts_with("HKLM")
}

/// Account folders are named by a number, a hash or a handle: long enough and with a digit ("Backup" is not one).
fn like_user_id(name: &str) -> bool {
    name.len() >= 4 && name.bytes().any(|b| b.is_ascii_digit()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub(super) fn entries(dir: &Path) -> Vec<(String, bool)> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut v: Vec<(String, bool)> = rd.flatten().take(5000).filter_map(|e| Some((e.file_name().to_str()?.to_string(), e.path().is_dir()))).collect();
    v.sort();
    v
}

/// A child by name; ignoring case as Windows would (matters inside a Wine prefix).
pub(super) fn child(dir: &Path, name: &str) -> Option<PathBuf> {
    let p = dir.join(name);
    if p.exists() {
        return Some(p);
    }
    entries(dir).into_iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(n, _)| dir.join(n))
}

/// The places a template means here, existing ones only.
pub fn resolve(template: &str, f: &Folders) -> Vec<Loc> {
    let t = template.trim().replace('/', "\\").replace("<user name>", &f.user_name);
    let low = t.to_lowercase();
    let Some((start, dirs)) = f.starts.iter().find(|(s, _)| low.starts_with(s.as_str()) && matches!(low.as_bytes().get(s.len()), None | Some(b'\\'))) else {
        return Vec::new();
    };
    // `starts` are ASCII, so the length fits the original text too
    let Some(rest) = t.get(start.len()..) else { return Vec::new() };
    let segs: Vec<&str> = rest.split('\\').filter(|s| !s.is_empty()).collect();
    let is_dir = rest.ends_with('\\');
    let wild = |s: &str| s.contains(['*', '?']) || s.contains("<user id>");
    // "every folder of AppData" is nobody's save path
    let personal = start.starts_with('%');
    if segs.is_empty()
        || segs.iter().any(|s| *s == "." || *s == ".." || s.contains(':'))
        || (personal && wild(segs[0]) && segs[0].replace("<user id>", "").chars().filter(|c| c.is_alphanumeric()).count() < 3)
    {
        return Vec::new();
    }
    if segs.iter().any(|s| s.replace("<user id>", "").contains(['<', '>'])) {
        return Vec::new();
    }
    let mut out: Vec<Loc> = Vec::new();
    for base in dirs {
        let mut here = vec![base.clone()];
        for (i, seg) in segs.iter().enumerate() {
            let last = i + 1 == segs.len();
            let mut next = Vec::new();
            for d in &here {
                if !wild(seg) {
                    match child(d, seg) {
                        Some(p) if p.is_dir() => next.push(p),
                        Some(p) if last && !is_dir => out.push(file_loc(&p, d)),
                        _ => {}
                    }
                    continue;
                }
                if last && !is_dir && matches!(*seg, "*" | "*.*") {
                    next.push(d.clone());
                    continue;
                }
                let pattern = seg.replace("<user id>", "*");
                let list = entries(d);
                let mut found: Vec<&String> =
                    list.iter().filter(|(n, dir)| *dir && glob(&pattern, n) && (*seg != "<user id>" || like_user_id(n))).map(|(n, _)| n).collect();
                if seg.contains("<user id>") && found.iter().any(|n| f.user_ids.contains(n)) {
                    found.retain(|n| f.user_ids.contains(n));
                }
                next.extend(found.iter().map(|n| d.join(n)));
                if last && !is_dir && *seg != "<user id>" && list.iter().any(|(n, dir)| !*dir && glob(&pattern, n)) {
                    out.push(Loc { dir: d.clone(), files: Some(pattern) });
                }
            }
            next.truncate(MAX_LOCS);
            here = next;
        }
        out.extend(here.into_iter().map(Loc::folder));
    }
    out.truncate(MAX_LOCS);
    out
}

fn file_loc(p: &Path, dir: &Path) -> Loc {
    Loc { dir: dir.to_path_buf(), files: p.file_name().map(|n| n.to_string_lossy().into_owned()) }
}
