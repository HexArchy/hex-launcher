//! The shared folder as the travelling saves see it. Everything read from it or written to it goes through [`Shelf`].
//!
//! `Hex Launcher/Saves/<folder of a game and a PC>/`: one file that says what the state is, and one file per content. What folders and
//! files are called and how their bytes look is a [`Cover`]: [`Open`] here, the sealed one of a folder with a password in the app.
//! A PC writes and deletes only in its own folders.

use super::state::{self, is_sum, MAX_HEAD};
use crate::sealed;
use hex_platform::clouds::{is_double, list_folders, own_homes, stub_target};
use hex_platform::{CloudFolders, FileState};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

const HOME: &str = "Hex Launcher";
pub const SAVES: &str = "Saves";
/// PCs per game, files per PC that call themselves a state, and names looked at in one folder.
const MAX_PCS: usize = 16;
const MAX_STATES: usize = 8;
const MAX_NAMES: usize = 20_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Absent {
    /// The cloud program has not brought it yet.
    Away,
    Unreadable,
}

/// A file of a PC that says what its state is. Conflict copies come as further ones.
#[derive(Debug, Clone)]
pub struct RawHead {
    pub device: String,
    /// The PC's own file, not a copy the cloud made of it.
    pub proper: bool,
    /// Tells this version of the file from another.
    pub mark: String,
    pub bytes: Result<Vec<u8>, Absent>,
}

pub trait Shelf {
    /// `game`: see `state::game_key`.
    fn heads(&self, game: &str) -> io::Result<Vec<RawHead>>;
    /// All these contents (checksum, size) are here in full. Asks for those that are not.
    fn ready(&self, game: &str, device: &str, wants: &[(String, u64)]) -> bool;
    /// Copies a content into the new file `to`, never more than `size` bytes. The caller checks it.
    fn fetch(&self, game: &str, device: &str, sum: &str, size: u64, to: &Path) -> io::Result<()>;
    /// Writes the content of `from`, unless it is there. `false`: `from` is not what `sum` says.
    fn put(&self, game: &str, device: &str, sum: &str, from: &Path) -> io::Result<bool>;
    fn put_head(&self, game: &str, device: &str, bytes: &[u8]) -> io::Result<()>;
    /// Deletes contents of this PC that no state of it needs.
    fn tidy(&self, game: &str, device: &str, keep: &HashSet<String>);
}

/// How the folder's names and bytes look. A name is that of one file of one game (and PC).
pub trait Cover {
    fn folder(&self, game: &str, device: &str) -> String;
    /// Could a folder with this name belong to the game? The PC, when the name tells it.
    fn may_be(&self, game: &str, folder: &str) -> Option<Option<String>>;
    fn state(&self, game: &str) -> String;
    /// The name of the state, or what a cloud makes of it for a conflict copy.
    fn is_state(&self, game: &str, name: &str) -> bool;
    fn content(&self, game: &str, device: &str, sum: &str) -> String;
    /// A name without anything behind its first dot that a content of ours can have.
    fn is_content(&self, stem: &str) -> bool;
    /// How large `plain` bytes are in the folder.
    fn size(&self, plain: u64) -> u64;
    /// In pieces: a save can be large.
    fn write(&self, game: &str, name: &str, from: &mut dyn Read, to: &mut dyn Write) -> io::Result<()>;
    /// Fails for a file that was changed, cut off or put under another name, and for more than `max` bytes.
    fn read(&self, name: &str, from: &mut dyn Read, to: &mut dyn Write, max: u64) -> io::Result<()>;
    /// The game of a state file, told by its name in the folder and its beginning (`HEAD_BYTES`).
    fn game_of(&self, folder: &str, name: &str, beginning: &[u8]) -> Option<String>;
}

pub const HEAD_BYTES: usize = 512;

/// Files in the open: `<game>-<device>/{state.json,<sha256>}`.
#[derive(Debug, Clone, Copy)]
pub struct Open;

fn is_hex(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| b.is_ascii_hexdigit())
}

impl Cover for Open {
    fn folder(&self, game: &str, device: &str) -> String {
        format!("{game}-{device}")
    }
    fn may_be(&self, game: &str, folder: &str) -> Option<Option<String>> {
        let low = folder.to_lowercase();
        let dev = low.strip_prefix(game)?.strip_prefix('-')?.get(..16).filter(|d| is_hex(d, 16))?;
        Some(Some(dev.to_string()))
    }
    fn state(&self, _: &str) -> String {
        "state.json".into()
    }
    fn is_state(&self, _: &str, name: &str) -> bool {
        let low = name.to_lowercase();
        low.starts_with("state") && low.ends_with(".json")
    }
    fn content(&self, _: &str, _: &str, sum: &str) -> String {
        sum.into()
    }
    fn is_content(&self, stem: &str) -> bool {
        is_sum(stem)
    }
    fn size(&self, plain: u64) -> u64 {
        plain
    }
    fn write(&self, _: &str, _: &str, from: &mut dyn Read, to: &mut dyn Write) -> io::Result<()> {
        copy(from, to, u64::MAX)
    }
    fn read(&self, _: &str, from: &mut dyn Read, to: &mut dyn Write, max: u64) -> io::Result<()> {
        copy(from, to, max)
    }
    fn game_of(&self, folder: &str, name: &str, _: &[u8]) -> Option<String> {
        let game = folder.to_lowercase().get(..24)?.to_string();
        (name.eq_ignore_ascii_case("state.json") && is_hex(&game, 24) && self.may_be(&game, folder).is_some()).then_some(game)
    }
}

fn copy(from: &mut dyn Read, to: &mut dyn Write, max: u64) -> io::Result<()> {
    let (mut buf, mut left) = (vec![0u8; 256 * 1024], max);
    loop {
        let n = from.read(&mut buf)?;
        if n == 0 {
            return Ok(());
        }
        left = left.checked_sub(n as u64).ok_or(io::ErrorKind::InvalidData)?;
        to.write_all(&buf[..n])?;
    }
}

/// Counts and hashes what goes through.
struct Hashed<T>(T, Sha256);
impl<T> Hashed<T> {
    fn sum(self) -> String {
        state::hex(&self.1.finalize())
    }
}
impl<T: Read> Read for Hashed<T> {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        let n = self.0.read(b)?;
        self.1.update(&b[..n]);
        Ok(n)
    }
}
impl<T: Write> Write for Hashed<T> {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        let n = self.0.write(b)?;
        self.1.update(&b[..n]);
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

pub struct FolderShelf<'a> {
    pub folder: PathBuf,
    pub cover: &'a dyn Cover,
    pub clouds: &'a dyn CloudFolders,
}

/// A state somebody has in the folder, for writing it again under another cover.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    pub game: String,
    pub device: String,
    /// Checksum of the state's own file.
    pub sum: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Carried {
    Written,
    /// It is there already, or there is nothing any more that could be carried.
    Nothing,
    /// Not on this disk yet.
    Later,
}

fn is(p: &Path, name: &str) -> bool {
    p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(name))
}

/// A folder itself, no link to one.
fn real_dir(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && !m.is_symlink())
}

fn real_file(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok_and(|m| m.is_file())
}

fn name_of(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// All of a folder or an error: what is left out in silence would be taken for "not there".
fn list(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let all = fs::read_dir(dir)?.take(MAX_NAMES + 1).map(|e| Ok(e?.path())).collect::<io::Result<Vec<_>>>()?;
    if all.len() > MAX_NAMES {
        return Err(io::Error::other("too many files"));
    }
    Ok(all)
}

/// Every folder in every `Saves` of a shared folder.
pub fn folders(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    for home in own_homes(folder, HOME)? {
        for saves in list_folders(&home).unwrap_or_default() {
            if (is(&saves, SAVES) || is_double(&name_of(&saves), SAVES)) && real_dir(&saves) {
                out.extend(list(&saves)?.into_iter().filter(|p| real_dir(p)));
            }
        }
    }
    out.sort();
    Ok(out)
}

/// Names in a folder; for a file that only the cloud has the one it will have.
fn names(dir: &Path) -> io::Result<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for p in list(dir)? {
        let name = name_of(&p);
        out.push(stub_target(&name).unwrap_or(&name).to_string());
    }
    out.sort();
    out.dedup();
    Ok(out)
}

/// Deletes a file, also one that only the cloud has.
fn remove(p: &Path) {
    if fs::remove_file(p).is_err() {
        let _ = fs::remove_file(p.with_file_name(format!(".{}.icloud", name_of(p))));
    }
}

fn mark(p: &Path) -> String {
    let m = fs::symlink_metadata(p).ok();
    let t = m.as_ref().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
    format!("{}-{}", m.map_or(0, |m| m.len()), t.map_or(0, |t| t.as_millis()))
}

/// Written within the last day, or nobody knows: the rest of it may be on its way.
fn is_fresh(p: &Path) -> bool {
    let at = fs::metadata(p).and_then(|m| m.modified()).ok();
    at.and_then(|t| t.elapsed().ok()).is_none_or(|e| e.as_secs() < 86_400)
}

/// What a state file says about itself, before anything else in it is believed.
fn device_in(bytes: &[u8]) -> Option<String> {
    sealed::unseal(bytes).ok()?.0.get("device")?.as_str().filter(|d| is_hex(d, 16)).map(str::to_string)
}

impl FolderShelf<'_> {
    fn own_dir(&self, game: &str, device: &str) -> io::Result<PathBuf> {
        let mut dir = self.folder.clone();
        for name in [HOME, SAVES, &self.cover.folder(game, device)] {
            dir = match list_folders(&dir)?.into_iter().filter(|p| is(p, name)).max_by_key(|p| p.ends_with(name)) {
                Some(p) if name == HOME || real_dir(&p) => p,
                Some(p) => return Err(io::Error::other(format!("{} is a link", p.display()))),
                None => {
                    let p = dir.join(name);
                    fs::create_dir(&p)?;
                    p
                }
            };
        }
        Ok(dir)
    }

    fn is_of(&self, dir: &Path, game: &str, device: &str) -> bool {
        let own = self.cover.folder(game, device);
        is(dir, &own) || is_double(&name_of(dir), &own)
    }

    fn dirs(&self, game: &str, device: &str) -> Vec<PathBuf> {
        folders(&self.folder).unwrap_or_default().into_iter().filter(|p| self.is_of(p, game, device)).collect()
    }

    fn read_head(&self, p: &Path) -> Result<Vec<u8>, Absent> {
        let f = fs::File::open(p).map_err(|_| Absent::Unreadable)?;
        let mut out = Vec::new();
        // one byte more is still handed on: the reader of the state says that it is too large
        let max = self.cover.size(MAX_HEAD) + 1;
        self.cover.read(&name_of(p), &mut f.take(max), &mut out, MAX_HEAD + 1).map_err(|_| Absent::Unreadable)?;
        Ok(out)
    }

    /// `(all here in full, some known to be only in the cloud)`; asks for the latter.
    fn look(&self, game: &str, device: &str, wants: &[(String, u64)]) -> (bool, bool) {
        let dirs = self.dirs(game, device);
        let (mut all, mut some) = (true, false);
        for (sum, size) in wants {
            let name = self.cover.content(game, device, sum);
            let mut away = None;
            let here = is_sum(sum)
                && dirs.iter().map(|d| d.join(&name)).any(|p| match self.clouds.state(&p) {
                    FileState::Here => real_file(&p) && fs::metadata(&p).is_ok_and(|m| m.len() == self.cover.size(*size)),
                    FileState::CloudOnly => {
                        away = Some(p);
                        false
                    }
                    FileState::Missing => false,
                });
            if let (false, Some(p)) = (here, away) {
                self.clouds.request(&p);
                some = true;
            }
            all &= here;
        }
        (all, some)
    }

    /// Every whole state in the folder. `None`: something is still in the cloud, and was asked for, or has not arrived in full. After a
    /// day that is no longer waited for.
    pub fn kept(&self) -> io::Result<Option<Vec<Kept>>> {
        let (mut out, mut away): (Vec<Kept>, bool) = (Vec::new(), false);
        for dir in folders(&self.folder)? {
            for name in names(&dir)? {
                let p = dir.join(&name);
                let mut begin = Vec::new();
                match self.clouds.state(&p) {
                    // whether it is ours can only be seen when it is here
                    FileState::CloudOnly if self.cover.is_content(name.split('.').next().unwrap_or_default()) || self.cover.is_state("", &name) => {
                        self.clouds.request(&p);
                        away = true;
                        continue;
                    }
                    FileState::Here if real_file(&p) => drop(fs::File::open(&p)?.take(HEAD_BYTES as u64).read_to_end(&mut begin)),
                    _ => continue,
                }
                let Some(game) = self.cover.game_of(&name_of(&dir), &name, &begin) else { continue };
                let Some((bytes, device)) = self.read_head(&p).ok().and_then(|b| device_in(&b).map(|d| (b, d))) else {
                    away |= is_fresh(&p);
                    continue;
                };
                if !self.is_of(&dir, &game, &device) {
                    continue;
                }
                let Ok(h) = state::read_key(&game, &device, &bytes) else { continue };
                let (whole, some) = self.look(&game, &device, &h.state.files.iter().map(|f| (f.sha256.clone(), f.size)).collect::<Vec<_>>());
                away |= some || !whole && is_fresh(&p);
                let k = Kept { sum: state::hex(&Sha256::digest(&bytes)), game, device };
                if whole && !out.contains(&k) {
                    out.push(k);
                }
            }
        }
        Ok((!away).then_some(out))
    }

    /// The content is there and can be read back.
    fn holds(&self, game: &str, device: &str, sum: &str) -> bool {
        let name = self.cover.content(game, device, sum);
        self.dirs(game, device).iter().any(|d| self.reads(&d.join(&name), sum))
    }

    fn reads(&self, p: &Path, sum: &str) -> bool {
        let mut there = Hashed(io::sink(), Sha256::new());
        let read = |f: fs::File| self.cover.read(&name_of(p), &mut { f }, &mut there, super::MAX_BYTES);
        self.clouds.state(p) == FileState::Here && real_file(p) && fs::File::open(p).and_then(read).is_ok() && there.sum() == sum
    }

    /// Writes a state of any PC into `to`, content by content through `tmp`, and reads it back. What is no longer what `k` says is left
    /// behind, and a newer state of that PC is not touched.
    pub fn carry(&self, k: &Kept, to: &FolderShelf, tmp: &Path) -> io::Result<Carried> {
        let there = to.dirs(&k.game, &k.device).into_iter().map(|d| d.join(to.cover.state(&k.game)));
        if there.filter(|p| self.clouds.state(p) == FileState::CloudOnly).map(|p| self.clouds.request(&p)).count() > 0 {
            return Ok(Carried::Later); // perhaps a newer one
        }
        let same = |h: &RawHead| h.device == k.device && h.bytes.as_ref().is_ok_and(|b| state::hex(&Sha256::digest(b)) == k.sum);
        let whole = || -> io::Result<bool> {
            let Some(b) = to.heads(&k.game)?.into_iter().find(|h| h.proper && same(h)).and_then(|h| h.bytes.ok()) else { return Ok(false) };
            Ok(state::read_key(&k.game, &k.device, &b).is_ok_and(|h| h.state.files.iter().all(|f| to.holds(&k.game, &k.device, &f.sha256))))
        };
        if to.heads(&k.game)?.iter().any(|h| h.device == k.device && h.proper && !same(h)) || whole()? {
            return Ok(Carried::Nothing);
        }
        let Some(bytes) = self.heads(&k.game)?.into_iter().find(same).and_then(|h| h.bytes.ok()) else { return Ok(Carried::Nothing) };
        let Ok(head) = state::read_key(&k.game, &k.device, &bytes) else { return Ok(Carried::Nothing) };
        for f in &head.state.files {
            let (here, away) = self.look(&k.game, &k.device, &[(f.sha256.clone(), f.size)]);
            if !here {
                return Ok(if away { Carried::Later } else { Carried::Nothing });
            }
            let _ = fs::remove_file(tmp);
            let r = self.fetch(&k.game, &k.device, &f.sha256, f.size, tmp).and_then(|()| to.put(&k.game, &k.device, &f.sha256, tmp));
            let _ = fs::remove_file(tmp);
            if !r? {
                return Ok(Carried::Nothing); // spoiled: nobody could take it either
            }
        }
        to.put_head(&k.game, &k.device, &bytes)?;
        Ok(if whole()? { Carried::Written } else { Carried::Later })
    }

    /// Deletes everything that has this cover, and the folders that are empty then. `false`: something is left.
    pub fn clear(&self) -> io::Result<bool> {
        let mut done = true;
        for dir in folders(&self.folder)? {
            for name in names(&dir)? {
                if self.cover.is_state("", &name) || self.cover.is_content(name.split('.').next().unwrap_or_default()) {
                    let p = dir.join(&name);
                    remove(&p);
                    done &= self.clouds.state(&p) == FileState::Missing;
                }
            }
            let _ = fs::remove_dir(&dir);
        }
        Ok(done)
    }
}

impl Shelf for FolderShelf<'_> {
    fn heads(&self, game: &str) -> io::Result<Vec<RawHead>> {
        let (mut out, mut pcs): (Vec<RawHead>, usize) = (Vec::new(), 0);
        let state = self.cover.state(game);
        for dir in folders(&self.folder)? {
            let folder = name_of(&dir);
            let Some(told) = self.cover.may_be(game, &folder) else { continue };
            // a name that says nothing: the state in it does
            if told.is_none() && self.clouds.state(&dir.join(&state)) == FileState::Missing {
                continue;
            }
            if told.as_ref().is_some_and(|d| !self.is_of(&dir, game, d)) {
                continue;
            }
            pcs += 1;
            if pcs > MAX_PCS * 2 {
                // better no answer than one that leaves a PC out
                return Err(io::Error::other("too many PCs"));
            }
            let mut list: Vec<String> = names(&dir)?.into_iter().filter(|n| self.cover.is_state(game, n)).collect();
            list.sort_by_key(|n| (!n.eq_ignore_ascii_case(&state), n.clone()));
            for n in list.into_iter().take(MAX_STATES) {
                let p = dir.join(&n);
                let bytes = match self.clouds.state(&p) {
                    FileState::Here if real_file(&p) => self.read_head(&p),
                    FileState::Here => Err(Absent::Unreadable),
                    FileState::Missing => continue,
                    FileState::CloudOnly => {
                        self.clouds.request(&p);
                        Err(Absent::Away)
                    }
                };
                let device = match (&told, &bytes) {
                    (Some(d), _) => d.clone(),
                    (None, Ok(b)) => match device_in(b).filter(|d| self.is_of(&dir, game, d)) {
                        Some(d) => d,
                        None => continue, // moved here from another folder
                    },
                    (None, Err(_)) => folder.get(..16).unwrap_or_default().to_lowercase(),
                };
                out.push(RawHead { device, proper: n.eq_ignore_ascii_case(&state), mark: mark(&p), bytes });
            }
        }
        Ok(out)
    }

    fn ready(&self, game: &str, device: &str, wants: &[(String, u64)]) -> bool {
        self.look(game, device, wants).0
    }

    fn fetch(&self, game: &str, device: &str, sum: &str, size: u64, to: &Path) -> io::Result<()> {
        let name = self.cover.content(game, device, sum);
        let long = self.cover.size(size);
        let here = |p: &PathBuf| self.clouds.state(p) == FileState::Here && real_file(p) && fs::metadata(p).is_ok_and(|m| m.len() == long);
        let from = self.dirs(game, device).into_iter().filter(|_| is_sum(sum)).map(|d| d.join(&name)).find(here).ok_or(io::ErrorKind::NotFound)?;
        let mut to = fs::File::create_new(to)?;
        self.cover.read(&name, &mut fs::File::open(from)?.take(long + 1), &mut to, size)?;
        to.sync_all()
    }

    fn put(&self, game: &str, device: &str, sum: &str, from: &Path) -> io::Result<bool> {
        let dir = self.own_dir(game, device)?;
        let name = self.cover.content(game, device, sum);
        let to = dir.join(&name);
        match self.clouds.state(&to) {
            FileState::CloudOnly => return Ok(true),
            // looked at in full: one that a cloud or a disk damaged would never arrive anywhere
            FileState::Here if self.reads(&to, sum) => return Ok(true),
            _ => {}
        }
        let tmp = dir.join(format!("{name}.{}.tmp", std::process::id()));
        let _ = fs::remove_file(&tmp);
        let done = (|| {
            let (mut r, mut w) = (Hashed(fs::File::open(from)?, Sha256::new()), fs::File::create_new(&tmp)?);
            self.cover.write(game, &name_real(game, device, sum), &mut r, &mut w)?;
            w.sync_all()?;
            drop(w);
            if r.sum() != sum {
                return Ok(false);
            }
            let mut tries = 0;
            loop {
                match fs::rename(&tmp, &to) {
                    Err(_) if tries < 4 => {
                        tries += 1;
                        std::thread::sleep(std::time::Duration::from_millis(50 * tries));
                    }
                    r => return r.map(|()| true),
                }
            }
        })();
        if !matches!(done, Ok(true)) {
            let _ = fs::remove_file(&tmp);
        }
        done
    }

    fn put_head(&self, game: &str, device: &str, bytes: &[u8]) -> io::Result<()> {
        let mut out = Vec::new();
        self.cover.write(game, &name_state(game), &mut &bytes[..], &mut out)?;
        sealed::write_atomic(&self.own_dir(game, device)?.join(self.cover.state(game)), &out)
    }

    fn tidy(&self, game: &str, device: &str, keep: &HashSet<String>) {
        let keep: HashSet<String> = keep.iter().map(|s| self.cover.content(game, device, s)).collect();
        for dir in self.dirs(game, device) {
            for name in names(&dir).unwrap_or_default() {
                let ours = self.cover.is_content(name.split('.').next().unwrap_or_default()) && !self.cover.is_state(game, &name);
                let whole = name.split('.').count() <= self.cover.content(game, device, &"0".repeat(64)).split('.').count();
                if ours && (whole || name.ends_with(".tmp")) && !keep.contains(&name) {
                    remove(&dir.join(&name));
                }
            }
        }
    }
}

/// What a file is really called: what a cover with secret names seals and makes the name in the folder from.
pub fn name_state(game: &str) -> String {
    format!("state/{game}")
}

pub fn name_real(game: &str, device: &str, sum: &str) -> String {
    format!("{}{device}{sum}", game.get(..16).unwrap_or(game))
}
