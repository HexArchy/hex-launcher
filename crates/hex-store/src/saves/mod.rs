//! Backup and restore of game saves. Saves cannot be replaced, so the rules are strict:
//! * a backup only reads the originals. It is written under a temporary name, read back and compared, then renamed;
//! * a restore checks the backup first, copies the current saves into a safety backup, prepares the files next to their
//!   target and only then moves them into place. A journal on disk lets a failed or interrupted restore be undone;
//! * every path passes [`Guard`]: no traversal, network folders, links or folders that hold more than one game's saves.
//!
//! Layout: `<root>/<game>/<unix ms>-<kind>/{manifest.json,data/<location>/<file>}`, journals in `<root>/journal`.
//! Plain files on purpose: a user can always copy a save out by hand.

mod guard;
pub mod paths;
#[cfg(test)]
mod tests;
pub mod travel;

pub use guard::{Guard, Loc};

use crate::persist;
use guard::{exists, safe_rel};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Above this the user is asked first.
pub const ASK_BYTES: u64 = 500 << 20;
/// Never more than this: such a folder is not saves.
pub const MAX_BYTES: u64 = 10 << 30;
pub const MAX_FILES: usize = 50_000;
const MAX_DEPTH: usize = 32;
/// Safety copies made before a restore are counted apart, so they never push out the user's own versions.
pub const KEEP_SAFETY: usize = 3;
/// The same for what was here before the saves of another PC came, and for what was not chosen between two PCs. The second is a branch
/// of its own that nothing else holds, so no other copy may push it out.
pub const KEEP_BEFORE: usize = 5;
pub const KEEP_CHOICE: usize = 10;
const WORK_PREFIX: &str = ".hex-restore-";
const SPARE_BYTES: u64 = 64 << 20;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SaveError {
    #[error("this folder holds more than one game's saves: {0}")]
    Broad(PathBuf),
    #[error("not a usable path: {0}")]
    BadPath(PathBuf),
    #[error("network folders are not supported: {0}")]
    Network(PathBuf),
    #[error("the path is or contains a link: {0}")]
    Link(PathBuf),
    #[error("no save files found")]
    Empty,
    #[error("a file is in use: {0}")]
    Locked(PathBuf),
    #[error("not enough disk space")]
    DiskFull,
    #[error("{bytes} bytes in {files} files: ask the user first")]
    Large { bytes: u64, files: usize },
    #[error("too many or too large files for saves")]
    TooBig,
    #[error("the files changed while they were copied: {0}")]
    Changed(PathBuf),
    #[error("the backup is damaged: {0}")]
    Damaged(String),
    #[error("the game is running")]
    Running,
    #[error("an interrupted restore could not be undone; the old files are kept in {0}")]
    Unfinished(PathBuf),
    /// Saves of another PC, or these for another one: the word says why.
    #[error("cannot travel: {0}")]
    Unfit(&'static str),
    #[error("{0}")]
    Io(String),
}

impl SaveError {
    /// Stable name for the UI.
    pub fn code(&self) -> &'static str {
        match self {
            SaveError::Broad(_) => "broad",
            SaveError::BadPath(_) => "path",
            SaveError::Network(_) => "network",
            SaveError::Link(_) => "link",
            SaveError::Empty => "empty",
            SaveError::Locked(_) => "locked",
            SaveError::DiskFull => "full",
            SaveError::Large { .. } => "large",
            SaveError::TooBig => "toobig",
            SaveError::Changed(_) => "changed",
            SaveError::Damaged(_) => "damaged",
            SaveError::Running => "running",
            SaveError::Unfinished(_) => "unfinished",
            SaveError::Unfit(why) => why,
            SaveError::Io(_) => "io",
        }
    }

    fn io(path: &Path, e: &io::Error) -> SaveError {
        if hex_platform::files::is_busy(e) {
            return SaveError::Locked(path.to_path_buf());
        }
        if matches!(e.kind(), io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded) {
            return SaveError::DiskFull;
        }
        SaveError::Io(format!("{}: {e}", path.display()))
    }
}

type Result<T> = std::result::Result<T, SaveError>;

trait At<T> {
    fn at(self, path: &Path) -> Result<T>;
}
impl<T> At<T> for io::Result<T> {
    fn at(self, path: &Path) -> Result<T> {
        self.map_err(|e| SaveError::io(path, &e))
    }
}

/// What a step touches; tests fail a chosen one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Read,
    Write,
    Move,
}

/// The outside world: free space, "may the game's files be replaced now", and injected faults in tests.
pub struct Env<'a> {
    pub free: &'a dyn Fn(&Path) -> Option<u64>,
    pub may_write: &'a dyn Fn() -> bool,
    /// Is this place on a drive that is not connected?
    pub away: &'a dyn Fn(&Path) -> bool,
    pub fault: &'a dyn Fn(Step, &Path) -> io::Result<()>,
}

/// No fault injection.
pub fn no_fault(_: Step, _: &Path) -> io::Result<()> {
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Manual,
    Auto,
    Safety,
    /// Here before the saves of another PC were taken.
    Before,
    /// Not chosen when two PCs had gone different ways.
    Choice,
    /// On its way from another PC into place.
    Incoming,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Manual => "manual",
            Kind::Auto => "auto",
            Kind::Safety => "safety",
            Kind::Before => "before",
            Kind::Choice => "choice",
            Kind::Incoming => "incoming",
        }
    }

    /// Made by Hex before it replaces something.
    fn is_rescue(self) -> bool {
        matches!(self, Kind::Safety | Kind::Before | Kind::Choice)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileRec {
    pub loc: usize,
    /// Relative to the location, `/` separated.
    pub path: String,
    pub size: u64,
    pub mtime_ms: i64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub id: String,
    pub game_id: String,
    pub title: String,
    /// Unix seconds.
    pub created_at: i64,
    pub kind: Kind,
    pub locations: Vec<Loc>,
    pub files: Vec<FileRec>,
    pub bytes: u64,
}

pub struct Request<'a> {
    pub game_id: &'a str,
    pub title: &'a str,
    pub kind: Kind,
    pub locs: &'a [Loc],
    /// Versions of this kind to keep.
    pub keep: usize,
    pub allow_large: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Done(Manifest),
    /// Nothing changed since this backup.
    Unchanged(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Found {
    path: String,
    size: u64,
    mtime_ms: i64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Size {
    pub bytes: u64,
    pub files: usize,
}

fn mtime_ms(m: &fs::Metadata) -> i64 {
    m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as i64)
}

/// Every regular file of a location. Links are never followed. An unreadable folder is an error, not a silently smaller backup.
fn list(loc: &Loc) -> Result<Vec<Found>> {
    let mut out = Vec::new();
    let mut bytes = 0u64;
    let mut todo: Vec<(PathBuf, String, usize)> = vec![(loc.dir.clone(), String::new(), 0)];
    while let Some((dir, rel, depth)) = todo.pop() {
        let rd = match fs::read_dir(&dir) {
            Ok(rd) => rd,
            Err(e) if depth == 0 && e.kind() == io::ErrorKind::NotFound => return Ok(out),
            Err(e) => return Err(SaveError::io(&dir, &e)),
        };
        for e in rd {
            let e = e.at(&dir)?;
            let path = e.path();
            let kind = e.file_type().at(&path)?;
            if kind.is_symlink() || !(kind.is_dir() || kind.is_file()) {
                continue;
            }
            let Some(name) = e.file_name().to_str().map(str::to_owned) else { return Err(SaveError::BadPath(path)) };
            if depth == 0 && name.starts_with(WORK_PREFIX) {
                continue;
            }
            let rel = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
            if kind.is_dir() {
                if loc.files.is_none() {
                    if depth + 1 >= MAX_DEPTH {
                        return Err(SaveError::TooBig);
                    }
                    todo.push((path, rel, depth + 1));
                }
                continue;
            }
            if loc.files.as_deref().is_some_and(|g| !guard::glob(g, &name)) {
                continue;
            }
            // from the file itself: the directory entry's size can be stale while a program writes
            let m = fs::symlink_metadata(&path).at(&path)?;
            bytes = bytes.saturating_add(m.len());
            out.push(Found { path: rel, size: m.len(), mtime_ms: mtime_ms(&m) });
            if out.len() > MAX_FILES || bytes > MAX_BYTES {
                return Err(SaveError::TooBig);
            }
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(out)
}

/// The files of every location. A file two patterns match (`save*.dat` and `save1.dat`) counts once: a restore moves it once.
fn list_all<'a>(locs: impl IntoIterator<Item = &'a Loc>) -> Result<Vec<Vec<Found>>> {
    let mut seen = HashSet::new();
    let once = |l: &Loc| Ok(list(l)?.into_iter().filter(|f| seen.insert(guard::key(&join(&l.dir, &f.path)))).collect());
    locs.into_iter().map(once).collect()
}

/// Size of a location that already passed the guard.
pub fn measure(loc: &Loc) -> Result<Size> {
    let f = list(loc)?;
    Ok(Size { bytes: f.iter().map(|x| x.size).sum(), files: f.len() })
}

fn join(dir: &Path, rel: &str) -> PathBuf {
    rel.split('/').fold(dir.to_path_buf(), |p, s| p.join(s))
}

fn hex(h: Sha256) -> String {
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn hash_file(path: &Path) -> io::Result<(String, u64)> {
    let mut f = fs::File::open(path)?;
    let (mut h, mut buf, mut n) = (Sha256::new(), vec![0u8; 256 * 1024], 0u64);
    loop {
        let k = f.read(&mut buf)?;
        if k == 0 {
            return Ok((hex(h), n));
        }
        h.update(&buf[..k]);
        n += k as u64;
    }
}

/// Copies to a new file, flushes it to the disk and reads it back. Returns the hash.
fn copy_verified(src: &Path, dst: &Path, env: &Env) -> Result<(String, u64)> {
    if let Some(p) = dst.parent() {
        fs::create_dir_all(p).at(p)?;
    }
    (env.fault)(Step::Read, src).at(src)?;
    let mut from = fs::File::open(src).at(src)?;
    let mut to = fs::File::options().write(true).create_new(true).open(dst).at(dst)?;
    let (mut h, mut buf, mut n) = (Sha256::new(), vec![0u8; 256 * 1024], 0u64);
    loop {
        let k = from.read(&mut buf).at(src)?;
        if k == 0 {
            break;
        }
        (env.fault)(Step::Write, dst).at(dst)?;
        to.write_all(&buf[..k]).at(dst)?;
        h.update(&buf[..k]);
        n += k as u64;
    }
    to.sync_all().at(dst)?;
    drop(to);
    let sum = hex(h);
    if hash_file(dst).at(dst)? != (sum.clone(), n) {
        return Err(SaveError::Io(format!("{}: the copy does not match", dst.display())));
    }
    Ok((sum, n))
}

/// Moves a file to a free name. Virus scanners hold fresh files for a moment, hence the retries.
fn move_file(from: &Path, to: &Path, env: &Env) -> Result<()> {
    if let Some(p) = to.parent() {
        fs::create_dir_all(p).at(p)?;
    }
    (env.fault)(Step::Move, from).at(from)?;
    if exists(to) {
        return Err(SaveError::Changed(to.to_path_buf()));
    }
    let mut n = 0;
    loop {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) if n < 4 && e.kind() != io::ErrorKind::NotFound => {
                let _ = e;
                n += 1;
                std::thread::sleep(Duration::from_millis(50 * n));
            }
            Err(e) => return Err(SaveError::io(from, &e)),
        }
    }
}

fn valid_id(id: &str) -> bool {
    id.split_once('-').is_some_and(|(n, k)| {
        !n.is_empty() && n.len() < 20 && n.bytes().all(|b| b.is_ascii_digit()) && matches!(k, "manual" | "auto" | "safety" | "before" | "choice" | "incoming")
    })
}

/// A readable folder name plus a hash, so two games never share one.
fn game_key(id: &str) -> String {
    let head: String = id.chars().take(40).map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let mut h = Sha256::new();
    h.update(id.as_bytes());
    format!("{head}-{}", &hex(h)[..12])
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Phase {
    /// The new files are being prepared: the saves are untouched.
    Stage,
    /// Files are being moved.
    Swap,
    /// Everything is in place, only the work folders are left.
    Done,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Work {
    loc: Loc,
    dir: PathBuf,
    new: Vec<FileRec>,
    old: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Journal {
    game_id: String,
    phase: Phase,
    safety: Option<String>,
    works: Vec<Work>,
}

/// The backup folder. Callers run one operation at a time (the app holds a lock).
pub struct SaveStore {
    root: PathBuf,
}

impl SaveStore {
    pub fn new(root: PathBuf) -> SaveStore {
        SaveStore { root }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn game_dir(&self, game_id: &str) -> PathBuf {
        self.root.join(game_key(game_id))
    }

    fn journal_path(&self, game_id: &str) -> PathBuf {
        self.root.join("journal").join(format!("{}.json", game_key(game_id)))
    }

    /// Newest first. Folders without a readable manifest are left out.
    pub fn backups(&self, game_id: &str) -> Vec<Manifest> {
        let Ok(rd) = fs::read_dir(self.game_dir(game_id)) else { return Vec::new() };
        let mut v: Vec<Manifest> =
            rd.flatten().filter_map(|e| e.file_name().to_str().filter(|n| valid_id(n)).and_then(|n| self.load(game_id, n).ok())).collect();
        v.sort_by_key(|m| std::cmp::Reverse(stamp(&m.id)));
        v
    }

    /// Reads a manifest and distrusts it: it may have been edited or cut short.
    fn load(&self, game_id: &str, id: &str) -> Result<Manifest> {
        let bad = |s: &str| SaveError::Damaged(format!("{id}: {s}"));
        if !valid_id(id) {
            return Err(bad("name"));
        }
        let path = self.game_dir(game_id).join(id).join("manifest.json");
        let m: Manifest = persist::read_json(&path).map_err(|e| bad(&e.to_string()))?.ok_or_else(|| bad("no manifest"))?;
        if m.id != id || m.game_id != game_id || m.files.is_empty() {
            return Err(bad("manifest"));
        }
        let mut seen = HashSet::new();
        for f in &m.files {
            if f.loc >= m.locations.len() || !safe_rel(&f.path) || !seen.insert((f.loc, &f.path)) {
                return Err(bad(&f.path));
            }
            if m.locations[f.loc].files.as_deref().is_some_and(|g| !guard::glob(g, &f.path)) {
                return Err(bad(&f.path));
            }
        }
        Ok(m)
    }

    fn data_path(&self, m: &Manifest, f: &FileRec) -> PathBuf {
        join(&self.game_dir(&m.game_id).join(&m.id).join("data").join(f.loc.to_string()), &f.path)
    }

    /// Leftovers of a crash. Only our own temporary names.
    fn sweep(&self, game_id: &str) {
        let Ok(rd) = fs::read_dir(self.game_dir(game_id)) else { return };
        for e in rd.flatten().filter(|e| e.file_name().to_string_lossy().starts_with(".tmp-")) {
            let _ = fs::remove_dir_all(e.path());
        }
    }

    pub fn delete(&self, game_id: &str, id: &str) -> Result<()> {
        if !valid_id(id) {
            return Err(SaveError::Damaged(id.into()));
        }
        let dir = self.game_dir(game_id);
        let gone = dir.join(format!(".tmp-del-{id}"));
        fs::rename(dir.join(id), &gone).at(&dir)?;
        let _ = fs::remove_dir_all(&gone);
        Ok(())
    }

    fn prune(&self, game_id: &str, kind: Kind, keep: usize, spare: Option<&str>) {
        let mut all = self.backups(game_id);
        for _ in keep.max(1)..all.iter().filter(|m| m.kind == kind).count() {
            // what was replaced may live on in this copy alone, so one whose files another backup has too goes before the oldest
            let twice = |m: &Manifest| {
                // the automatic ones go by themselves soon, so what lost against another PC does not lean on them
                let stays = |k: Kind| k == kind || k == Kind::Manual || kind == Kind::Safety && k != Kind::Incoming;
                let other = |o: &&Manifest| o.id != m.id && stays(o.kind) && o.locations == m.locations && equal(&o.files, &m.files);
                kind.is_rescue() && all.iter().filter(other).any(|o| self.verify(game_id, &o.id))
            };
            // never the newest: it was made a moment ago for what happens next
            let old: Vec<&Manifest> = all.iter().filter(|m| m.kind == kind).skip(1).collect();
            let Some(id) = old.iter().rfind(|m| twice(m)).or(old.last()).map(|m| m.id.clone()) else { return };
            if spare != Some(id.as_str()) {
                let _ = self.delete(game_id, &id);
            }
            all.retain(|m| m.id != id);
        }
    }

    /// Checked, existing locations without the ones inside another.
    fn usable(locs: &[Loc], guard: &Guard) -> Result<Vec<Loc>> {
        let mut out: Vec<Loc> = Vec::new();
        for l in locs {
            let l = guard.check(l)?;
            if exists(&l.dir) && !out.contains(&l) {
                out.push(l);
            }
        }
        let all = out.clone();
        out.retain(|l| !all.iter().any(|o| o != l && o.files.is_none() && guard::within(&l.dir, &o.dir)));
        Ok(out)
    }

    pub fn backup(&self, req: &Request, guard: &Guard, env: &Env) -> Result<Outcome> {
        self.recover(req.game_id, guard, env)?; // never copy a half-restored state
        self.backup_sparing(req, guard, env, None)
    }

    fn backup_sparing(&self, req: &Request, guard: &Guard, env: &Env, spare: Option<&str>) -> Result<Outcome> {
        self.sweep(req.game_id);
        let locs = Self::usable(req.locs, guard)?;
        let found = list_all(&locs)?;
        let files: usize = found.iter().map(Vec::len).sum();
        let bytes: u64 = found.iter().flatten().map(|f| f.size).sum();
        if files == 0 {
            return Err(SaveError::Empty);
        }
        if files > MAX_FILES || bytes > MAX_BYTES {
            return Err(SaveError::TooBig);
        }
        // the same saves are kept already: a restore that is tried again and again needs no further copy. Only the newest counts, an
        // older one would soon be pushed out with what was replaced last
        if req.kind.is_rescue() {
            let last = self.backups(req.game_id).into_iter().find(|m| m.kind == req.kind);
            if let Some(m) = last.filter(|m| self.same(m, &locs, &found) && self.verify(req.game_id, &m.id)) {
                return Ok(Outcome::Done(m));
            }
        } else {
            let last = self.backups(req.game_id).into_iter().find(|m| matches!(m.kind, Kind::Manual | Kind::Auto));
            if let Some(m) = last.filter(|m| self.same(m, &locs, &found)) {
                return Ok(Outcome::Unchanged(m.id));
            }
        }
        if bytes > ASK_BYTES && !req.allow_large {
            return Err(SaveError::Large { bytes, files });
        }
        self.add(req, bytes, env, spare, &|id, tmp| self.write_backup(req, id, &locs, &found, tmp, env)).map(Outcome::Done)
    }

    /// A new backup folder: written under a temporary name, then renamed; older ones of its kind go.
    fn add(&self, req: &Request, bytes: u64, env: &Env, spare: Option<&str>, write: &dyn Fn(&str, &Path) -> Result<Manifest>) -> Result<Manifest> {
        let dir = self.game_dir(req.game_id);
        fs::create_dir_all(&dir).at(&dir)?;
        if (env.free)(&dir).is_some_and(|f| f < bytes + bytes / 20 + SPARE_BYTES) {
            return Err(SaveError::DiskFull);
        }
        let mut ms = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        // never older than an existing one, also when the clock was set back
        if let Some(last) = self.backups(req.game_id).first().map(|m| stamp(&m.id)) {
            ms = ms.max(last + 1);
        }
        let id = format!("{ms}-{}", req.kind.name());
        let tmp = dir.join(format!(".tmp-{id}"));
        let done = write(&id, &tmp).and_then(|m| {
            let target = dir.join(&id);
            (env.fault)(Step::Move, &tmp).at(&tmp)?;
            let mut n = 0;
            while let Err(e) = fs::rename(&tmp, &target) {
                n += 1;
                if n > 5 {
                    return Err(SaveError::io(&target, &e));
                }
                std::thread::sleep(Duration::from_millis(100 * n));
            }
            Ok(m)
        });
        match done {
            Ok(m) => {
                self.prune(req.game_id, req.kind, req.keep, spare);
                Ok(m)
            }
            Err(e) => {
                let _ = fs::remove_dir_all(&tmp);
                Err(e)
            }
        }
    }

    fn write_backup(&self, req: &Request, id: &str, locs: &[Loc], found: &[Vec<Found>], tmp: &Path, env: &Env) -> Result<Manifest> {
        let mut files = Vec::new();
        for (i, (loc, list)) in locs.iter().zip(found).enumerate() {
            for f in list {
                let (src, dst) = (join(&loc.dir, &f.path), join(&tmp.join("data").join(i.to_string()), &f.path));
                let (sha256, n) = copy_verified(&src, &dst, env)?;
                if n != f.size {
                    return Err(SaveError::Changed(src));
                }
                files.push(FileRec { loc: i, path: f.path.clone(), size: f.size, mtime_ms: f.mtime_ms, sha256 });
            }
        }
        // a set of saves belongs together: any change meanwhile spoils it
        for ((loc, before), now) in locs.iter().zip(found).zip(list_all(locs)?) {
            if now != *before {
                return Err(SaveError::Changed(loc.dir.clone()));
            }
        }
        let bytes = files.iter().map(|f| f.size).sum();
        let m = Manifest {
            id: id.to_string(),
            game_id: req.game_id.to_string(),
            title: req.title.to_string(),
            created_at: crate::now_unix(),
            kind: req.kind,
            locations: locs.to_vec(),
            files,
            bytes,
        };
        let path = tmp.join("manifest.json");
        (env.fault)(Step::Write, &path).at(&path)?;
        persist::write_json_atomic(&path, &m).map_err(store_err)?;
        Ok(m)
    }

    /// Makes a backup out of files that come from somewhere else. `fetch` writes each into a new file; what it wrote is compared with the
    /// announced size and checksum, and looked at with `refuse`.
    fn import(
        &self,
        req: &Request,
        files: &[FileRec],
        env: &Env,
        fetch: &dyn Fn(&FileRec, &Path) -> Result<()>,
        refuse: &dyn Fn(&Path) -> io::Result<bool>,
    ) -> Result<Manifest> {
        self.sweep(req.game_id);
        let bytes = files.iter().map(|f| f.size).sum();
        self.add(req, bytes, env, None, &|id, tmp| {
            for f in files {
                if f.loc >= req.locs.len() || !safe_rel(&f.path) {
                    return Err(SaveError::Damaged(f.path.clone()));
                }
                let dst = join(&tmp.join("data").join(f.loc.to_string()), &f.path);
                if let Some(p) = dst.parent() {
                    fs::create_dir_all(p).at(p)?;
                }
                (env.fault)(Step::Write, &dst).at(&dst)?;
                fetch(f, &dst)?;
                if hash_file(&dst).at(&dst)? != (f.sha256.clone(), f.size) {
                    return Err(SaveError::Unfit("notYet"));
                }
                if refuse(&dst).at(&dst)? {
                    return Err(SaveError::Unfit("program"));
                }
            }
            let m = Manifest {
                id: id.to_string(),
                game_id: req.game_id.to_string(),
                title: req.title.to_string(),
                created_at: crate::now_unix(),
                kind: req.kind,
                locations: req.locs.to_vec(),
                files: files.to_vec(),
                bytes,
            };
            persist::write_json_atomic(&tmp.join("manifest.json"), &m).map_err(store_err)?;
            Ok(m)
        })
    }

    /// Same files with the same size, time and content as in the backup, and the backup's own files are still there. Size and time alone
    /// say too little: some games and tools put the old time back.
    fn same(&self, m: &Manifest, locs: &[Loc], found: &[Vec<Found>]) -> bool {
        m.locations == locs
            && m.files.len() == found.iter().map(Vec::len).sum::<usize>()
            && m.files.iter().zip(found.iter().enumerate().flat_map(|(i, l)| l.iter().map(move |f| (i, f)))).all(|(r, (i, f))| {
                r.loc == i
                    && r.path == f.path
                    && r.size == f.size
                    && r.mtime_ms == f.mtime_ms
                    && fs::metadata(self.data_path(m, r)).is_ok_and(|d| d.len() == r.size)
            })
            && m.files.iter().all(|r| hash_file(&join(&locs[r.loc].dir, &r.path)).is_ok_and(|h| h == (r.sha256.clone(), r.size)))
    }

    /// Puts a backup back. Returns the id of the safety copy of what was there (None: nothing was there).
    pub fn restore(&self, game_id: &str, id: &str, guard: &Guard, env: &Env) -> Result<Option<String>> {
        self.restore_as(game_id, id, guard, env, Kind::Safety, KEEP_SAFETY)
    }

    /// `kind` and `keep`: how what is here now is kept.
    fn restore_as(&self, game_id: &str, id: &str, guard: &Guard, env: &Env, kind: Kind, keep: usize) -> Result<Option<String>> {
        if !(env.may_write)() {
            return Err(SaveError::Running);
        }
        self.recover(game_id, guard, env)?;
        let m = self.load(game_id, id)?;
        for l in &m.locations {
            // the folder was a real one when it was backed up: now it leads elsewhere
            if !guard.check(l)?.same(l) {
                return Err(SaveError::Link(l.dir.clone()));
            }
        }
        for f in &m.files {
            let p = self.data_path(&m, f);
            let real = fs::symlink_metadata(&p).is_ok_and(|x| x.is_file());
            if !real || hash_file(&p).at(&p)? != (f.sha256.clone(), f.size) {
                return Err(SaveError::Damaged(f.path.clone()));
            }
        }
        let req = Request { game_id, title: &m.title, kind, locs: &m.locations, keep, allow_large: true };
        let safety = match self.backup_sparing(&req, guard, env, Some(id)) {
            Ok(Outcome::Done(s)) => Some(s),
            Ok(Outcome::Unchanged(_)) | Err(SaveError::Empty) => None,
            Err(e) => return Err(e),
        };
        for l in &m.locations {
            if (env.free)(existing_parent(&l.dir)).is_some_and(|f| f < m.bytes + SPARE_BYTES) {
                return Err(SaveError::DiskFull);
            }
        }
        let mut j = Journal { game_id: game_id.into(), phase: Phase::Stage, safety: safety.as_ref().map(|s| s.id.clone()), works: Vec::new() };
        let n = stamp(id);
        for (i, (l, old)) in m.locations.iter().zip(list_all(&m.locations)?).enumerate() {
            j.works.push(Work {
                loc: l.clone(),
                dir: l.dir.join(format!("{WORK_PREFIX}{n}-{i}")),
                new: m.files.iter().filter(|f| f.loc == i).cloned().collect(),
                old: old.into_iter().map(|f| f.path).collect(),
            });
        }
        self.save_journal(&j)?;
        match self.replace(&m, safety.as_ref(), &mut j, env) {
            Ok(()) => {
                self.finish(&j);
                Ok(j.safety)
            }
            Err(e) => {
                self.undo(game_id, guard, env, true)?;
                Err(e)
            }
        }
    }

    fn replace(&self, m: &Manifest, safety: Option<&Manifest>, j: &mut Journal, env: &Env) -> Result<()> {
        for w in &j.works {
            for f in &w.new {
                no_links_on_the_way(&w.loc.dir, &f.path)?;
                let dst = join(&w.dir.join("new"), &f.path);
                if copy_verified(&self.data_path(m, f), &dst, env)?.0 != f.sha256 {
                    return Err(SaveError::Damaged(f.path.clone()));
                }
                let t = UNIX_EPOCH + Duration::from_millis(f.mtime_ms.max(0) as u64);
                let _ = fs::File::options().write(true).open(&dst).and_then(|h| h.set_modified(t));
            }
        }
        // the last look before anything moves: what is there must be exactly what the safety copy holds
        for (w, now) in j.works.iter().zip(list_all(j.works.iter().map(|w| &w.loc))?) {
            let kept: Vec<Found> = safety
                .iter()
                .flat_map(|s| s.files.iter().filter(|f| s.locations[f.loc] == w.loc))
                .map(|f| Found { path: f.path.clone(), size: f.size, mtime_ms: f.mtime_ms })
                .collect();
            if now != kept {
                return Err(SaveError::Changed(w.loc.dir.clone()));
            }
        }
        if !(env.may_write)() {
            return Err(SaveError::Running);
        }
        j.phase = Phase::Swap;
        self.save_journal(j)?;
        for w in &j.works {
            for r in &w.old {
                move_file(&join(&w.loc.dir, r), &join(&w.dir.join("old"), r), env)?;
            }
        }
        for w in &j.works {
            for f in &w.new {
                move_file(&join(&w.dir.join("new"), &f.path), &join(&w.loc.dir, &f.path), env)?;
            }
        }
        j.phase = Phase::Done;
        self.save_journal(j)
    }

    fn save_journal(&self, j: &Journal) -> Result<()> {
        persist::write_json_atomic(&self.journal_path(&j.game_id), j).map_err(store_err)
    }

    /// Removes the work folders, then the journal (which stays while a folder could not be removed).
    fn finish(&self, j: &Journal) {
        let clean = j.works.iter().filter(|w| exists(&w.dir)).all(|w| fs::remove_dir_all(&w.dir).is_ok());
        if clean {
            let p = self.journal_path(&j.game_id);
            let _ = fs::remove_file(persist::backup_path(&p));
            let _ = fs::remove_file(p);
        }
    }

    /// Is there a restore that did not end?
    pub fn interrupted(&self, game_id: &str) -> bool {
        exists(&self.journal_path(game_id))
    }

    /// Games with an unfinished restore.
    pub fn interrupted_games(&self) -> Vec<String> {
        let Ok(rd) = fs::read_dir(self.root.join("journal")) else { return Vec::new() };
        rd.flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
            .filter_map(|e| persist::read_json::<Journal>(&e.path()).ok().flatten())
            .map(|j| j.game_id)
            .collect()
    }

    /// Undoes a restore that failed or was cut off. Safe to repeat: every step can be found half done.
    pub fn recover(&self, game_id: &str, guard: &Guard, env: &Env) -> Result<()> {
        self.undo(game_id, guard, env, false)
    }

    /// `now`: a restore that just failed is undone even if the game started meanwhile, mixed files would be worse.
    fn undo(&self, game_id: &str, guard: &Guard, env: &Env, now: bool) -> Result<()> {
        let path = self.journal_path(game_id);
        if !exists(&path) {
            return Ok(());
        }
        let stuck = || SaveError::Unfinished(path.clone());
        let mut j: Journal = persist::read_json(&path).ok().flatten().ok_or_else(stuck)?;
        for w in &j.works {
            let ours = w.dir.parent() == Some(w.loc.dir.as_path()) && w.dir.file_name().is_some_and(|n| n.to_string_lossy().starts_with(WORK_PREFIX));
            let names = w.new.iter().map(|f| &f.path).chain(&w.old).all(|r| safe_rel(r));
            if j.game_id != game_id || !ours || !names || !guard.check(&w.loc).is_ok_and(|l| l.same(&w.loc)) {
                return Err(stuck());
            }
        }
        if j.phase != Phase::Swap {
            self.finish(&j);
            return Ok(());
        }
        if !now && !(env.may_write)() {
            return Err(SaveError::Running);
        }
        // Where a disk is mounted in a folder that stays, its files look deleted while it is away: there is nothing to undo then, but there
        // will be when it is back
        if j.works.iter().any(|w| (env.away)(&w.loc.dir)) {
            return Err(stuck());
        }
        // After a crash the game may have been played on the mixed files. Those are newer than both sides, so they stay;
        // the files from before are in the safety copy.
        if j.works.iter().any(played_since) {
            let kept = j.safety.as_ref().is_some_and(|s| self.verify(game_id, s));
            if !kept && j.works.iter().any(|w| !w.old.is_empty()) {
                return Err(stuck());
            }
            self.finish(&j);
            return Ok(());
        }
        for w in &j.works {
            let back = || -> Result<()> {
                for f in w.new.iter().filter(|f| !w.old_is_back(&f.path)) {
                    let (staged, placed) = (join(&w.dir.join("new"), &f.path), join(&w.loc.dir, &f.path));
                    if !exists(&staged) && exists(&placed) {
                        move_file(&placed, &staged, env)?;
                    }
                }
                for r in &w.old {
                    let (aside, home) = (join(&w.dir.join("old"), r), join(&w.loc.dir, r));
                    if exists(&aside) {
                        move_file(&aside, &home, env)?;
                    }
                }
                Ok(())
            };
            back().map_err(|_| SaveError::Unfinished(w.dir.clone()))?;
        }
        // Only the work folders are left. When they cannot go now, the next try must not take the files that are back for those of the
        // backup, whose prepared copies may be gone by then
        j.phase = Phase::Stage;
        let _ = self.save_journal(&j);
        self.finish(&j);
        Ok(())
    }

    /// All files of a backup are there and unchanged.
    pub fn verify(&self, game_id: &str, id: &str) -> bool {
        self.load(game_id, id).is_ok_and(|m| m.files.iter().all(|f| hash_file(&self.data_path(&m, f)).is_ok_and(|h| h == (f.sha256.clone(), f.size))))
    }
}

/// Did something else write where a half-done restore had put, or was about to put, a file?
fn played_since(w: &Work) -> bool {
    let placed = |r: &str| w.new.iter().find(|f| guard::same_name(&f.path, r)).filter(|f| !exists(&join(&w.dir.join("new"), &f.path)));
    let changed = w.new.iter().any(|f| {
        let p = join(&w.loc.dir, &f.path);
        placed(&f.path).is_some() && exists(&p) && !w.old_is_back(&f.path) && hash_file(&p).map_or(true, |h| h != (f.sha256.clone(), f.size))
    });
    changed || w.old.iter().any(|r| exists(&join(&w.dir.join("old"), r)) && exists(&join(&w.loc.dir, r)) && placed(r).is_none())
}

impl Work {
    /// `r` had an old file and that file is no longer aside.
    fn old_is_back(&self, r: &str) -> bool {
        self.old.iter().any(|o| guard::same_name(o, r)) && !exists(&join(&self.dir.join("old"), r))
    }
}

/// The same names with the same contents. Times do not count.
fn equal(a: &[FileRec], b: &[FileRec]) -> bool {
    let rows = |l: &[FileRec]| l.iter().map(|f| (f.loc, f.path.clone(), f.sha256.clone())).collect::<HashSet<_>>();
    a.len() == b.len() && rows(a) == rows(b)
}

fn store_err(e: crate::StoreError) -> SaveError {
    match e {
        crate::StoreError::Io(e) => SaveError::io(Path::new("manifest"), &e),
        e => SaveError::Io(e.to_string()),
    }
}

fn stamp(id: &str) -> u64 {
    id.split('-').next().and_then(|n| n.parse().ok()).unwrap_or(0)
}

fn existing_parent(p: &Path) -> &Path {
    p.ancestors().find(|a| a.is_dir()).unwrap_or(p)
}

/// The folders between the location and the file must be real folders, and the file no link.
fn no_links_on_the_way(dir: &Path, rel: &str) -> Result<()> {
    let mut p = dir.to_path_buf();
    let n = rel.split('/').count();
    for (i, s) in rel.split('/').enumerate() {
        p.push(s);
        match fs::symlink_metadata(&p) {
            Ok(m) if m.is_symlink() => return Err(SaveError::Link(p)),
            Ok(m) if (i + 1 < n) != m.is_dir() => return Err(SaveError::BadPath(p)),
            _ => {}
        }
    }
    Ok(())
}
