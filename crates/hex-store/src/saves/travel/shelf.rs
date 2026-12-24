//! The shared folder as the travelling saves see it. Everything read from it or written to it goes through [`Shelf`], so that encryption
//! can be put underneath: an implementation may change names and bytes as it likes, the callers check contents by their SHA-256.
//!
//! `Hex Launcher/Saves/<game>-<device>/{state.json,<sha256>}`. A PC writes and deletes only in its own folders.

use super::state::{is_sum, MAX_HEAD};
use crate::sealed;
use hex_platform::clouds::{is_double, list_folders, own_homes, stub_target};
use hex_platform::{CloudFolders, FileState};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

const HOME: &str = "Hex Launcher";
const SAVES: &str = "Saves";
const STATE: &str = "state.json";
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

/// Files in the open.
pub struct PlainShelf<'a> {
    pub folder: PathBuf,
    pub clouds: &'a dyn CloudFolders,
}

fn is(p: &Path, name: &str) -> bool {
    p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(name))
}

fn is_device(s: &str) -> bool {
    s.len() == 16 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// A folder itself, no link to one.
fn real_dir(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && !m.is_symlink())
}

fn real_file(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok_and(|m| m.is_file())
}

fn sum_of(p: &Path) -> io::Result<String> {
    let (mut f, mut h, mut buf) = (fs::File::open(p)?, Sha256::new(), vec![0u8; 256 * 1024]);
    loop {
        match f.read(&mut buf)? {
            0 => return Ok(super::state::hex(&h.finalize())),
            n => h.update(&buf[..n]),
        }
    }
}

impl PlainShelf<'_> {
    /// Does the folder have a password? Its lock lies beside the library files. Nothing is written in the open then.
    pub fn is_locked(&self) -> io::Result<bool> {
        for dir in hex_platform::clouds::own_folders(&self.folder, HOME, "Sync")? {
            for e in fs::read_dir(dir)?.take(MAX_NAMES) {
                let name = e?.file_name().to_string_lossy().to_lowercase();
                if name.trim_start_matches('.').starts_with("lock-") {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// Every folder of this game: `(device, folder)`.
    fn dirs(&self, game: &str) -> io::Result<Vec<(String, PathBuf)>> {
        let mut out = Vec::new();
        for home in own_homes(&self.folder, HOME)? {
            for saves in list_folders(&home).unwrap_or_default() {
                let name = saves.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                if !(is(&saves, SAVES) || is_double(&name, SAVES)) || !real_dir(&saves) {
                    continue;
                }
                for e in fs::read_dir(&saves)?.take(MAX_NAMES).flatten() {
                    let name = e.file_name().to_string_lossy().to_lowercase();
                    let Some(dev) = name.strip_prefix(game).and_then(|r| r.strip_prefix('-')).and_then(|r| r.get(..16)).filter(|d| is_device(d)) else {
                        continue;
                    };
                    let own = format!("{game}-{dev}");
                    if (name == own || is_double(&name, &own)) && real_dir(&e.path()) {
                        out.push((dev.to_string(), e.path()));
                    }
                }
            }
        }
        if out.len() > MAX_PCS * 2 {
            // better no answer than one that leaves a PC out
            return Err(io::Error::other("too many PCs"));
        }
        out.sort();
        Ok(out)
    }

    fn own_dir(&self, game: &str, device: &str) -> io::Result<PathBuf> {
        let mut dir = self.folder.clone();
        for name in [HOME, SAVES, &format!("{game}-{device}")] {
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

    fn find(&self, game: &str, device: &str, sum: &str) -> Vec<PathBuf> {
        if !is_sum(sum) {
            return Vec::new();
        }
        self.dirs(game).unwrap_or_default().into_iter().filter(|(d, _)| d == device).map(|(_, p)| p.join(sum)).collect()
    }
}

fn mark(p: &Path) -> String {
    let m = fs::symlink_metadata(p).ok();
    let t = m.as_ref().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
    format!("{}-{}", m.map_or(0, |m| m.len()), t.map_or(0, |t| t.as_millis()))
}

fn read_head(p: &Path) -> Result<Vec<u8>, Absent> {
    let mut out = Vec::new();
    let f = fs::File::open(p).map_err(|_| Absent::Unreadable)?;
    f.take(MAX_HEAD + 1).read_to_end(&mut out).map_err(|_| Absent::Unreadable)?;
    Ok(out)
}

impl Shelf for PlainShelf<'_> {
    fn heads(&self, game: &str) -> io::Result<Vec<RawHead>> {
        let mut out: Vec<RawHead> = Vec::new();
        for (device, dir) in self.dirs(game)? {
            let mut names: Vec<String> = Vec::new();
            for e in fs::read_dir(&dir)?.take(MAX_NAMES).flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                let name = stub_target(&name).unwrap_or(&name).to_string();
                let low = name.to_lowercase();
                if low.starts_with("state") && low.ends_with(".json") && !names.contains(&name) {
                    names.push(name);
                }
            }
            names.sort_by_key(|n| (!n.eq_ignore_ascii_case(STATE), n.clone()));
            for n in names.into_iter().take(MAX_STATES) {
                let p = dir.join(&n);
                let bytes = match self.clouds.state(&p) {
                    FileState::Here if real_file(&p) => read_head(&p),
                    FileState::Here => Err(Absent::Unreadable),
                    FileState::Missing => continue,
                    FileState::CloudOnly => {
                        self.clouds.request(&p);
                        Err(Absent::Away)
                    }
                };
                out.push(RawHead { device: device.clone(), proper: n.eq_ignore_ascii_case(STATE), mark: mark(&p), bytes });
            }
        }
        Ok(out)
    }

    fn ready(&self, game: &str, device: &str, wants: &[(String, u64)]) -> bool {
        let dirs: Vec<PathBuf> = self.dirs(game).unwrap_or_default().into_iter().filter(|(d, _)| d == device).map(|(_, p)| p).collect();
        let here = |sum: &str, size: u64| {
            let mut away = None;
            for p in dirs.iter().filter(|_| is_sum(sum)).map(|d| d.join(sum)) {
                match self.clouds.state(&p) {
                    FileState::Here if real_file(&p) && fs::metadata(&p).is_ok_and(|m| m.len() == size) => return true,
                    FileState::CloudOnly => away = Some(p),
                    _ => {}
                }
            }
            if let Some(p) = away {
                self.clouds.request(&p);
            }
            false
        };
        // no early end: every missing one is asked for
        wants.iter().fold(true, |all, (sum, size)| here(sum, *size) && all)
    }

    fn fetch(&self, game: &str, device: &str, sum: &str, size: u64, to: &Path) -> io::Result<()> {
        let here = |p: &PathBuf| self.clouds.state(p) == FileState::Here && real_file(p) && fs::metadata(p).is_ok_and(|m| m.len() == size);
        let from = self.find(game, device, sum).into_iter().find(here).ok_or(io::ErrorKind::NotFound)?;
        let mut to = fs::File::create_new(to)?;
        io::copy(&mut fs::File::open(from)?.take(size + 1), &mut to)?;
        to.sync_all()
    }

    fn put(&self, game: &str, device: &str, sum: &str, from: &Path) -> io::Result<bool> {
        let dir = self.own_dir(game, device)?;
        let to = dir.join(sum);
        match self.clouds.state(&to) {
            FileState::CloudOnly => return Ok(true),
            // looked at in full: one that a cloud or a disk damaged would never arrive anywhere
            FileState::Here if real_file(&to) && sum_of(&to)? == sum => return Ok(true),
            _ => {}
        }
        let tmp = dir.join(format!("{sum}.{}.tmp", std::process::id()));
        let _ = fs::remove_file(&tmp);
        let done = (|| {
            let (mut r, mut w) = (fs::File::open(from)?, fs::File::create_new(&tmp)?);
            let (mut h, mut buf) = (Sha256::new(), vec![0u8; 256 * 1024]);
            loop {
                let n = r.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                h.update(&buf[..n]);
                w.write_all(&buf[..n])?;
            }
            w.sync_all()?;
            drop(w);
            if super::state::hex(&h.finalize()) != sum {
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
        sealed::write_atomic(&self.own_dir(game, device)?.join(STATE), bytes)
    }

    fn tidy(&self, game: &str, device: &str, keep: &HashSet<String>) {
        for (_, dir) in self.dirs(game).unwrap_or_default().into_iter().filter(|(d, _)| d == device) {
            for e in fs::read_dir(&dir).into_iter().flatten().take(MAX_NAMES).flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                let real = stub_target(&name).unwrap_or(&name);
                let sum = real.split('.').next().unwrap_or_default();
                let ours = is_sum(sum) && (real == sum || real.ends_with(".tmp"));
                if ours && !(real == sum && keep.contains(sum)) {
                    let _ = fs::remove_file(e.path());
                }
            }
        }
    }
}
