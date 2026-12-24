//! The places of a game's saves as every PC finds them itself. A place is known to the others by the words PCGamingWiki has for it
//! (`%appdata%\game\saves\`), never by a folder, and is only used when those words can mean one thing here.

use crate::saves::guard::glob;
use crate::saves::paths::{child, entries, Folders};
use crate::saves::Loc;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

const MAX_SPOTS: usize = 12;

/// Why the saves of a game can not travel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoFit {
    /// The wiki names no place for this copy of the game.
    Unknown,
    /// A place is described so loosely that a part could be missing.
    Loose,
    /// In the game's own folder, or where programs start from.
    Program,
    /// In the store's own cloud folder.
    Store,
    /// The place exists twice here, or the game was never started here (no Wine prefix).
    Unclear,
    /// Part of it is in the registry.
    Registry,
}

/// Which build of the game writes there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Windows,
    Linux,
    Mac,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    Folder,
    Files,
    /// The wiki does not say whether it is a folder or a file.
    Either,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spot {
    pub key: String,
    /// The folder itself, or the one that holds the files.
    dir: PathBuf,
    /// The files, or the last name of an [`Form::Either`].
    name: String,
    form: Form,
}

impl Spot {
    /// The location, when `file` says what the other PC found under an open name. `None`: that does not go together.
    pub fn as_loc(&self, file: bool) -> Option<Loc> {
        let files = || Loc { dir: self.dir.clone(), files: Some(self.name.clone()) };
        match (self.form, file) {
            (Form::Folder, false) => Some(Loc::folder(&self.dir)),
            (Form::Files, true) => Some(files()),
            (Form::Either, _) => {
                let p = self.dir.join(&self.name);
                if p.exists() && p.is_dir() == file {
                    return None;
                }
                Some(if file { files() } else { Loc::folder(p) })
            }
            _ => None,
        }
    }

    /// What is there now.
    pub fn found(&self) -> Option<Loc> {
        let file = match self.form {
            Form::Folder => false,
            Form::Files => true,
            Form::Either => {
                let p = self.dir.join(&self.name);
                if !p.exists() {
                    return None;
                }
                !p.is_dir()
            }
        };
        self.as_loc(file).filter(|l| l.dir.is_dir())
    }
}

/// Folders that start programs or hold keys. A wiki page is outside data too, and another PC's file must not land here.
const NEVER: [&str; 16] = [
    "start menu",
    "startup",
    "autostart",
    "launchagents",
    "launchdaemons",
    "windowspowershell",
    "powershell",
    "bin",
    ".ssh",
    ".gnupg",
    ".aws",
    ".kube",
    ".docker",
    "systemd",
    "applications",
    "browser",
];

fn family(start: &str) -> Option<Family> {
    match start {
        "<linuxhome>" | "<xdgdatahome>" | "<xdgconfighome>" => Some(Family::Linux),
        "<osxhome>" => Some(Family::Mac),
        s if s.starts_with('%') => Some(Family::Windows),
        _ => None,
    }
}

fn start_of<'a>(low: &str, f: &'a Folders) -> Option<&'a (String, Vec<PathBuf>)> {
    f.starts.iter().find(|(s, _)| low.starts_with(s.as_str()) && matches!(low.as_bytes().get(s.len()), None | Some(b'\\')))
}

fn clean(template: &str) -> String {
    template.trim().replace('/', "\\")
}

/// Every place of the game, all or none. `templates`: the rows of the wiki that speak about this copy.
pub fn spots(templates: &[&str], f: &Folders) -> Result<(Family, Vec<Spot>), NoFit> {
    let mut by: Vec<(Family, Vec<&str>)> = Vec::new();
    for t in templates {
        if super::super::paths::is_registry(t) {
            return Err(NoFit::Registry);
        }
        let low = clean(t).to_lowercase();
        if low.starts_with("<game") {
            return Err(NoFit::Program);
        }
        if low.starts_with("<steam") || low.starts_with("<ubisoft") || low.starts_with("<uplay") {
            return Err(NoFit::Store);
        }
        let Some((start, _)) = start_of(&low, f) else { return Err(NoFit::Unclear) };
        let fam = family(start).ok_or(NoFit::Loose)?;
        match by.iter_mut().find(|(x, _)| *x == fam) {
            Some((_, v)) => v.push(t),
            None => by.push((fam, vec![t])),
        }
    }
    let mut all = Vec::new();
    for (fam, rows) in by {
        let mut v: Vec<Spot> = Vec::new();
        for t in rows {
            for s in one(t, f)? {
                if !v.iter().any(|o| o.key == s.key) {
                    v.push(s);
                }
            }
        }
        // a file named inside a folder that goes as a whole
        let whole: Vec<String> =
            v.iter().filter(|s| s.form == Form::Folder).map(|s| format!("{}\\", s.key.trim_end_matches("\\*").trim_end_matches("\\*.*"))).collect();
        v.retain(|s| !whole.iter().any(|w| s.key.starts_with(w.as_str()) && s.key.trim_end_matches("\\*").trim_end_matches("\\*.*").len() >= w.len()));
        all.push((fam, v));
    }
    // a system that can run two builds of the game: only what was played here says which one it is
    if all.len() > 1 {
        all.retain(|(_, v)| v.iter().any(|s| s.found().is_some()));
    }
    match all.len() {
        0 if templates.is_empty() => Err(NoFit::Unknown),
        1 if all[0].1.is_empty() || all[0].1.len() > MAX_SPOTS => Err(NoFit::Loose),
        1 => Ok(all.remove(0)),
        _ => Err(NoFit::Unclear),
    }
}

/// One row; several when it has an account number in it and more than one form of it is known.
fn one(template: &str, f: &Folders) -> Result<Vec<Spot>, NoFit> {
    let t = clean(template);
    let low = t.to_lowercase();
    let (start, bases) = start_of(&low, f).ok_or(NoFit::Unclear)?;
    let rest = t.get(start.len()..).ok_or(NoFit::Loose)?;
    let segs: Vec<&str> = rest.split('\\').filter(|s| !s.is_empty()).collect();
    let Some((last, before)) = segs.split_last() else { return Err(NoFit::Loose) };
    let wild = |s: &str| s.contains(['*', '?']);
    let account = |s: &&str| s.eq_ignore_ascii_case("<user id>");
    let odd = |s: &&str| **s == *"." || **s == *".." || s.contains(':') || s.contains(['<', '>']) && !account(s);
    if segs.iter().any(odd) || before.iter().any(|s| wild(s)) || segs.iter().filter(|s| account(s)).count() > 1 {
        return Err(NoFit::Loose);
    }
    if segs.iter().any(|s| NEVER.contains(&s.to_lowercase().as_str())) {
        return Err(NoFit::Program);
    }
    let is_dir = rest.ends_with('\\');
    let (form, dirs) = match () {
        () if is_dir && wild(last) => return Err(NoFit::Loose),
        () if is_dir => (Form::Folder, &segs[..]),
        () if matches!(*last, "*" | "*.*") => (Form::Folder, before),
        () if wild(last) => (Form::Files, before),
        () if account(last) => (Form::Folder, &segs[..]),
        () => (Form::Either, before),
    };
    if dirs.is_empty() || matches!(form, Form::Folder) && dirs.iter().all(account) {
        return Err(NoFit::Loose); // right in Documents or AppData
    }
    let mut out = Vec::new();
    let ids: Vec<Option<&String>> = if segs.iter().any(|s| account(&s)) { f.user_ids.iter().map(Some).collect() } else { vec![None] };
    if ids.is_empty() {
        return Err(NoFit::Unclear); // nobody is signed in to Steam here
    }
    for id in ids {
        let real: Vec<&str> = dirs.iter().map(|s| if account(s) { id.map_or("", String::as_str) } else { s }).collect();
        let name = if form == Form::Folder { String::new() } else { last.to_string() };
        let key = low.trim_end_matches('\\').to_string();
        // the number of an account is nobody's business in a shared folder
        let key = if let Some(id) = id { key.replace("<user id>", &format!("#{}", short(id))) } else { key };
        out.push(Spot { key, dir: place(bases, &real, &name, form)?, name, form });
    }
    Ok(out)
}

fn short(id: &str) -> String {
    Sha256::digest(format!("hex-account|{id}")).iter().take(6).map(|b| format!("{b:02x}")).collect()
}

/// Where that is on this PC. A start can stand for several folders (Documents and the redirected Documents): the one that is in use.
fn place(bases: &[PathBuf], segs: &[&str], name: &str, form: Form) -> Result<PathBuf, NoFit> {
    let mut real: Vec<PathBuf> = Vec::new();
    for b in bases {
        if let Ok(r) = std::fs::canonicalize(b) {
            if r.is_dir() && !real.contains(&r) {
                real.push(r);
            }
        }
    }
    let walk = |base: &Path| segs.iter().fold(base.to_path_buf(), |d, s| child(&d, s).unwrap_or_else(|| d.join(s)));
    let used = |d: &PathBuf| match form {
        Form::Folder => d.is_dir(),
        Form::Files => entries(d).iter().any(|(n, dir)| !dir && glob(name, n)),
        Form::Either => child(d, name).is_some(),
    };
    let all: Vec<PathBuf> = real.iter().map(|b| walk(b)).collect();
    let mut in_use = all.iter().filter(|d| used(d));
    match (in_use.next(), in_use.next()) {
        (Some(_), Some(_)) => Err(NoFit::Unclear),
        (Some(d), None) => Ok(d.clone()),
        (None, _) => all.first().cloned().ok_or(NoFit::Unclear),
    }
}
