//! Hex as an entry in the user's own Steam library, with its pictures: what is there, add, take off again.
//!
//! Steam reads `shortcuts.vdf` when it starts and writes it when it ends, so the file is changed only while Steam is closed: the same
//! steps as the account switch ([`crate::steamswitch`]). The file is read once before, so that one Hex cannot edit never costs a
//! restart, and again when Steam is gone, because that is when Steam has written it. The bytes are [`crate::steamshortcuts`]'s.
//!
//! The pictures lie in `config/grid`, named after the number of the entry. A picture of the user's own is never replaced or deleted:
//! those of Hex carry [`MARK`] near their start.

use crate::steamshortcuts::{NewEntry, Shortcuts, MAX_BYTES};
use crate::steamswitch::{account_id, active_user, close, may_close, read_users, SteamEnv, SwitchError};
use serde::Serialize;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Written into every picture by `tools/steam-art.mjs`.
pub const MARK: &[u8] = b"Hex Launcher artwork";
/// How a picture may end that Steam would show for the same place.
const ENDINGS: [&str; 4] = ["png", "jpg", "jpeg", "webp"];

/// The program that gets the entry. `options` also tells an entry made by Hex from one the user made.
#[derive(Debug, Clone, Copy)]
pub struct Program<'a> {
    pub name: &'a str,
    pub exe: &'a Path,
    pub options: &'a str,
    pub art: &'a [Picture<'a>],
}

/// `<number><place>.<ending>`; place is `p` (cover), nothing (wide), `_hero`, `_logo` or `_icon`.
#[derive(Debug, Clone, Copy)]
pub struct Picture<'a> {
    pub place: &'a str,
    pub ending: &'a str,
    pub bytes: &'a [u8],
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct EntryView {
    /// There is an account whose library can be changed.
    pub available: bool,
    pub installed: bool,
    /// Steam runs: a change closes it and starts it again.
    pub running: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryError {
    /// Nobody has signed in to this Steam yet.
    NoAccount,
    /// The file is not what Hex knows. Nothing was changed.
    Unreadable,
    /// Closing, writing or starting failed: [`SwitchError::code`].
    Steam(&'static str),
}

impl EntryError {
    pub fn code(&self) -> &'static str {
        match self {
            EntryError::NoAccount => "no-account",
            EntryError::Unreadable => "unreadable",
            EntryError::Steam(c) => c,
        }
    }
}

impl From<SwitchError> for EntryError {
    fn from(e: SwitchError) -> Self {
        EntryError::Steam(e.code())
    }
}

const WRITE: EntryError = EntryError::Steam("write-failed");

/// `userdata/<account>/config` of the account that is signed in, else of the last one. Steam makes the folder of an account itself.
fn config_dir(env: &dyn SteamEnv) -> Option<PathBuf> {
    let root = env.root();
    // a Steam in a Flatpak or Snap cannot start a program outside of it
    let real = std::fs::canonicalize(&root).unwrap_or_else(|_| root.clone());
    if real.components().any(|c| c.as_os_str() == ".var" || c.as_os_str() == "snap") {
        return None;
    }
    let users = read_users(&root);
    let user = active_user(env, &users).or_else(|| users.iter().find(|u| u.most_recent))?;
    let dir = root.join("userdata").join(account_id(&user.steam_id)?.to_string());
    dir.is_dir().then(|| dir.join("config"))
}

fn read(dir: &Path) -> Result<Option<Vec<u8>>, EntryError> {
    let f = match std::fs::File::open(dir.join("shortcuts.vdf")) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(EntryError::Unreadable),
    };
    let mut b = Vec::new();
    f.take(MAX_BYTES as u64 + 1).read_to_end(&mut b).map_err(|_| EntryError::Unreadable)?;
    Ok(Some(b))
}

fn parsed(old: &Option<Vec<u8>>) -> Result<Shortcuts, EntryError> {
    // Steam leaves an empty file behind for somebody who has none
    match old.as_ref().filter(|b| !b.is_empty()) {
        Some(b) => Shortcuts::parse(b.clone()).ok_or(EntryError::Unreadable),
        None => Ok(Shortcuts::default()),
    }
}

impl Program<'_> {
    fn starts(&self, s: &Shortcuts, i: usize) -> bool {
        self.exe.to_str().is_some_and(|e| s.path(i, "Exe").is_some_and(|x| x.eq_ignore_ascii_case(e)))
    }
    /// Hex made this entry (perhaps when it lay in another folder).
    fn made(&self, s: &Shortcuts, i: usize) -> bool {
        // paths of both kinds of system: the file name behind the last separator
        let stem = |p: &str| p.rsplit(['/', '\\']).next().unwrap_or("").to_ascii_lowercase();
        s.text(i, "LaunchOptions").is_some_and(|o| o.trim() == self.options)
            && (self.starts(s, i) || s.text(i, "AppName") == Some(self.name) && s.path(i, "Exe").is_some_and(|x| stem(x).contains("hex")))
    }
    fn dressed(&self, dir: &Path, s: &Shortcuts, i: usize) -> bool {
        s.app_id(i).is_some_and(|id| self.art.iter().any(|p| ours(&picture(dir, id, p.place, p.ending))))
    }
}

pub fn view(env: &dyn SteamEnv, p: &Program) -> EntryView {
    let Some(dir) = config_dir(env) else { return EntryView::default() };
    let s = read(&dir).and_then(|b| parsed(&b));
    let Ok(s) = s else { return EntryView::default() };
    let installed = (0..s.len()).any(|i| p.starts(&s, i) && (p.made(&s, i) || p.dressed(&dir, &s, i)));
    EntryView { available: true, installed, running: env.running() }
}

/// The new file and the number whose pictures are wanted. An entry the user made for Hex by hand stays as it is and gets the pictures.
fn plan_add(s: &Shortcuts, p: &Program, dir: &Path) -> Option<(Shortcuts, u32)> {
    let (exe, home) = (p.exe.to_str()?, p.exe.parent()?.to_str()?);
    let mine = |i: &usize| s.app_id(*i).is_some();
    if let Some(i) = (0..s.len()).filter(mine).find(|i| p.starts(s, *i)) {
        return Some((s.clone(), s.app_id(i)?));
    }
    if let Some(i) = (0..s.len()).filter(mine).find(|i| p.made(s, *i)) {
        return Some((s.moved(i, exe, home)?, s.app_id(i)?));
    }
    let id = s.free_id(p.name, exe);
    let icon = p.art.iter().find(|a| a.place == "_icon").map(|a| picture(dir, id, a.place, a.ending));
    let icon = icon.as_deref().and_then(Path::to_str).unwrap_or("");
    Some((s.with(id, &NewEntry { name: p.name, exe, dir: home, icon, options: p.options })?, id))
}

/// Put the entry and its pictures into the library.
pub fn add(env: &dyn SteamEnv, p: &Program, wait: Duration) -> Result<(), EntryError> {
    change(env, wait, |dir, s, write| {
        let (new, id) = plan_add(s, p, dir).ok_or(EntryError::Unreadable)?;
        if write {
            // pictures first: an entry is never there without them
            dress(dir, id, p.art).map_err(|_| WRITE)?;
        }
        Ok(new)
    })
}

/// Take off what Hex made: its entry, and its pictures also from an entry of the user's.
pub fn remove(env: &dyn SteamEnv, p: &Program, wait: Duration) -> Result<(), EntryError> {
    change(env, wait, |dir, s, write| {
        let mut new = s.clone();
        for i in (0..s.len()).rev().filter(|i| p.made(s, *i) || p.starts(s, *i)) {
            if let (true, Some(id)) = (write, s.app_id(i)) {
                undress(dir, id, p.art);
            }
            if p.made(s, i) {
                new = new.without(i).ok_or(EntryError::Unreadable)?;
            }
        }
        Ok(new)
    })
}

/// `edit` runs twice: as a trial while Steam still runs, and for good when it is closed.
fn change(env: &dyn SteamEnv, wait: Duration, edit: impl Fn(&Path, &Shortcuts, bool) -> Result<Shortcuts, EntryError>) -> Result<(), EntryError> {
    let dir = config_dir(env).ok_or(EntryError::NoAccount)?;
    may_close(env)?;
    edit(&dir, &parsed(&read(&dir)?)?, false)?;
    let was = close(env, wait)?;
    let done = (|| {
        std::fs::create_dir_all(&dir).map_err(|_| WRITE)?;
        let old = read(&dir)?;
        let s = parsed(&old)?;
        let new = edit(&dir, &s, true)?;
        if new.bytes() != s.bytes() {
            write(&dir.join("shortcuts.vdf"), old.as_deref(), new.bytes()).map_err(|_| WRITE)?;
        }
        Ok(())
    })();
    // whatever happened, Steam comes back the way it was
    let started = was.map_or(Ok(()), |silent| env.start(silent));
    done.and(started.map_err(|_| SwitchError::StartFailed.into()))
}

/// `shortcuts.vdf.hex-bak` is the file as it was before the last change.
fn write(path: &Path, old: Option<&[u8]>, new: &[u8]) -> io::Result<()> {
    if let Some(old) = old {
        replace(&path.with_extension("vdf.hex-bak"), old)?;
    }
    replace(path, new)
}

fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".hex-tmp");
    let tmp = PathBuf::from(tmp);
    let write = || {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, path)
    };
    write().inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

fn picture(dir: &Path, id: u32, place: &str, ending: &str) -> PathBuf {
    dir.join("grid").join(format!("{id}{place}.{ending}"))
}

fn ours(path: &Path) -> bool {
    let mut head = Vec::new();
    let read = std::fs::File::open(path).and_then(|f| f.take(256).read_to_end(&mut head));
    read.is_ok() && head.windows(MARK.len()).any(|w| w == MARK)
}

fn dress(dir: &Path, id: u32, art: &[Picture]) -> io::Result<()> {
    std::fs::create_dir_all(dir.join("grid"))?;
    for a in art {
        let own = ENDINGS.iter().map(|e| picture(dir, id, a.place, e)).any(|p| p.exists() && !ours(&p));
        if !own {
            replace(&picture(dir, id, a.place, a.ending), a.bytes)?;
        }
    }
    Ok(())
}

fn undress(dir: &Path, id: u32, art: &[Picture]) {
    for a in art {
        let p = picture(dir, id, a.place, a.ending);
        if ours(&p) {
            let _ = std::fs::remove_file(p);
        }
    }
}

#[cfg(test)]
#[path = "steamentry_tests.rs"]
mod tests;
