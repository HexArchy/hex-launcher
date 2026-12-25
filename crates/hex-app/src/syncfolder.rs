//! The shared folder of `sync`: where Hex's files are in it, which of them can be read now, and reading them without ever hanging.
//!
//! `<folder>/Hex Launcher/Sync/<device id>.json` for sync, `Pictures/<sha256>.jpg|png` beside it for the pictures the user gave to games,
//! `Backups/` for copies of backups. With a password (`synclock`) the files are `<32 hex digits>.hex` in the same places. Cloud programs
//! make this harder than it looks: two computers that create "Hex Launcher" at the same time get a second "Hex Launcher 2", a file can
//! be listed but not downloaded, and a drive that sleeps answers never. All of them are read, asked for, and given up on in time.

use crate::synckey;
use hex_platform::clouds::{list_folders, own_folders, stub_target};
use hex_platform::{CloudFolders, FileState};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

pub const HOME: &str = "Hex Launcher";
/// See `hex_accounts::handover::DIR`.
const SIGN_IN: &str = "Sign-in";
pub const SYNC: &str = "Sync";
pub const BACKUPS: &str = "Backups";
pub const PICTURES: &str = "Pictures";
pub use hex_store::saves::travel::shelf::SAVES;
pub const MAX_FILES: usize = 200;

/// Runs `f` on a thread of its own and stops waiting after `secs`. `None`: no answer. While earlier calls still hang, the folder is
/// not asked again.
pub fn within<T: Send + 'static>(secs: u64, f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    static HANGING: AtomicUsize = AtomicUsize::new(0);
    const DONE: u8 = 1;
    const LEFT: u8 = 2;
    /// Says that the call came back, also after a panic in it.
    struct Back(Arc<AtomicU8>);
    impl Drop for Back {
        fn drop(&mut self) {
            if self.0.swap(DONE, Ordering::SeqCst) == LEFT {
                HANGING.fetch_sub(1, Ordering::SeqCst);
            }
        }
    }
    if HANGING.load(Ordering::SeqCst) >= 3 {
        return None;
    }
    let state = Arc::new(AtomicU8::new(0));
    let back = Back(state.clone());
    let (tx, rx) = std::sync::mpsc::channel();
    let thread = std::thread::Builder::new().name("hex-shared-folder".into()).spawn(move || {
        let _back = back;
        let _ = tx.send(f());
    });
    thread.ok()?;
    let r = rx.recv_timeout(Duration::from_secs(secs));
    if r.is_err() {
        HANGING.fetch_add(1, Ordering::SeqCst);
        if state.swap(LEFT, Ordering::SeqCst) == DONE {
            HANGING.fetch_sub(1, Ordering::SeqCst);
        }
    }
    r.ok()
}

fn is(p: &Path, name: &str) -> bool {
    p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(name))
}

/// The folder the user means: somebody who picks "Hex Launcher" or its "Sync" on the second computer wants the folder around it.
pub fn base_of(picked: &Path) -> PathBuf {
    let up = |p: &Path| p.parent().map(Path::to_path_buf);
    let home =
        if [SYNC, BACKUPS, SIGN_IN, PICTURES, SAVES].iter().any(|n| is(picked, n)) && picked.parent().is_some_and(|p| is(p, HOME)) { up(picked) } else { None };
    let home = home.as_deref().unwrap_or(picked);
    if is(home, HOME) { up(home) } else { None }.unwrap_or_else(|| picked.to_path_buf())
}

/// `<folder>/Hex Launcher/<what>` for writing, made when it is missing. `folder` itself is never made: a drive that is away stays away.
fn own_dir(folder: &Path, what: &str) -> std::io::Result<PathBuf> {
    let mut dir = folder.to_path_buf();
    for name in [HOME, what] {
        // the exact name first, else the same in other letters (made by hand, or on a system that ignores case)
        dir = match list_folders(&dir)?.into_iter().filter(|p| is(p, name)).max_by_key(|p| p.ends_with(name)) {
            Some(p) => p,
            None => {
                let p = dir.join(name);
                std::fs::create_dir(&p)?;
                p
            }
        };
    }
    Ok(dir)
}

pub fn sync_dir(folder: &Path) -> std::io::Result<PathBuf> {
    own_dir(folder, SYNC)
}

pub fn pictures_dir(folder: &Path) -> std::io::Result<PathBuf> {
    own_dir(folder, PICTURES)
}

/// A picture in the shared folder.
#[derive(Debug, PartialEq)]
pub struct SharedPicture {
    /// `<sha256>.jpg` or `.png`, or the name of the sealed file.
    pub name: String,
    pub path: PathBuf,
    /// The cloud program has not downloaded it.
    pub away: bool,
}

pub fn is_picture_name(n: &str) -> bool {
    n.split_once('.').is_some_and(|(h, x)| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()) && matches!(x, "jpg" | "png"))
}

/// Every picture there, also in doubled folders. Conflict copies are no names of ours and stay out.
pub fn pictures(folder: &Path, locked: bool, clouds: &dyn CloudFolders) -> Vec<SharedPicture> {
    let ours = |n: &str| if locked { n.len() == synckey::NAME + 4 && synckey::is_sealed_name(n) } else { is_picture_name(n) };
    let all = entries_named(folder, PICTURES, &ours, clouds).unwrap_or_default();
    all.into_iter().map(|e| SharedPicture { name: e.name, path: e.path, away: e.away }).collect()
}

/// A file in the shared folder.
pub struct Entry {
    /// Its name; for one that is only in the cloud the one it will have.
    pub name: String,
    pub path: PathBuf,
    pub away: bool,
}

/// All files in all places of `what`.
pub fn entries(folder: &Path, what: &str, clouds: &dyn CloudFolders) -> std::io::Result<Vec<Entry>> {
    entries_named(folder, what, &|_| true, clouds)
}

fn entries_named(folder: &Path, what: &str, ours: &dyn Fn(&str) -> bool, clouds: &dyn CloudFolders) -> std::io::Result<Vec<Entry>> {
    let mut out = Vec::new();
    for dir in all_dirs(folder, what)? {
        for e in std::fs::read_dir(&dir)?.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let real = stub_target(&name).unwrap_or(&name).to_string();
            let path = dir.join(&real);
            // `._x.json` is what macOS leaves on disks that cannot keep its extra data
            if real.starts_with('.') || !ours(&real) || real != name && path.exists() {
                continue;
            }
            match clouds.state(&path) {
                FileState::Missing => {}
                s => out.push(Entry { name: real, path, away: s == FileState::CloudOnly }),
            }
        }
    }
    Ok(out)
}

/// Deletes a file, also one that only the cloud has.
pub fn remove(path: &Path) {
    if std::fs::remove_file(path).is_err() {
        if let Some(n) = path.file_name() {
            let _ = std::fs::remove_file(path.with_file_name(format!(".{}.icloud", n.to_string_lossy())));
        }
    }
}

pub fn backups_dir(folder: &Path) -> std::io::Result<PathBuf> {
    own_dir(folder, BACKUPS)
}

/// Every place in the folder that may hold `what`, also doubles made by the cloud. Makes nothing.
fn all_dirs(folder: &Path, what: &str) -> std::io::Result<Vec<PathBuf>> {
    own_folders(folder, HOME, what)
}

/// Files of the other computers.
#[derive(Debug, Default, PartialEq)]
pub struct Listing {
    /// Can be read now, the plainly named ones first: conflict copies must not push a computer out of the limit.
    pub here: Vec<PathBuf>,
    /// The cloud program knows them but has not downloaded them.
    pub away: Vec<PathBuf>,
}

/// The files of the computers, without the lock of the folder. `mine` (a file name) is left out while it is only in the cloud: it is
/// written anew anyway.
pub fn sync_files(folder: &Path, mine: &str, locked: bool, clouds: &dyn CloudFolders) -> std::io::Result<Listing> {
    let mut out = Listing::default();
    let json = |n: &str| Path::new(n).extension().is_some_and(|x| x.eq_ignore_ascii_case("json")) && synckey::lock_name(n).is_none();
    let ours = |n: &str| if locked { synckey::is_sealed_name(n) } else { json(n) };
    for e in entries_named(folder, SYNC, &ours, clouds)? {
        match e.away {
            false => out.here.push(e.path),
            true if e.name.eq_ignore_ascii_case(mine) => {}
            true => out.away.push(e.path),
        }
    }
    let len = if locked { synckey::NAME } else { 16 };
    let plain = |p: &PathBuf| p.file_stem().is_some_and(|s| s.len() == len && s.to_string_lossy().chars().all(|c| c.is_ascii_hexdigit()));
    out.here.sort_by_key(|p| (!plain(p), p.clone()));
    out.here.truncate(MAX_FILES);
    out.away.sort();
    Ok(out)
}

pub type Seen = Vec<(PathBuf, u64, Option<std::time::SystemTime>)>;

/// Names, sizes and times of what can be read: enough to see that something changed or arrived.
pub fn seen(folder: &Path, clouds: &dyn CloudFolders) -> Seen {
    let files = [SYNC, PICTURES].into_iter().flat_map(|what| entries(folder, what, clouds).unwrap_or_default());
    let ours = |n: &str| Path::new(n).extension().is_some_and(|x| ["json", "jpg", "png", synckey::EXT].iter().any(|k| x.eq_ignore_ascii_case(k)));
    files.filter(|e| !e.away && ours(&e.name)).map(|e| e.path).filter_map(|p| std::fs::metadata(&p).ok().map(|m| (p, m.len(), m.modified().ok()))).collect()
}

/// Has another computer put Hex's files here already? Two questions to the file system, no listing.
pub fn in_use(folder: &Path) -> bool {
    folder.join(HOME).join(SYNC).is_dir()
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_platform::clouds::FixedClouds;

    struct Tmp(PathBuf);
    impl Tmp {
        fn new(name: &str) -> Tmp {
            let d = std::env::temp_dir().join(format!("hex-test-shared-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Tmp(d)
        }
        fn put(&self, p: &str) {
            let f = p.split('/').fold(self.0.clone(), |d, n| d.join(n));
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, "{}").unwrap();
        }
        fn list(&self, mine: &str) -> (Vec<String>, Vec<String>) {
            let l = sync_files(&self.0, mine, false, &FixedClouds::default()).unwrap();
            let names = |v: Vec<PathBuf>| v.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
            (names(l.here), names(l.away))
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_picked_folder_may_be_ours() {
        for p in ["/c/Hex Launcher/Sync", "/c/hex launcher", "/c/Hex Launcher/backups", "/c/Hex Launcher/Pictures", "/c/Hex Launcher/Saves", "/c"] {
            assert_eq!(base_of(Path::new(p)), Path::new("/c"), "{p}");
        }
        assert_eq!(base_of(Path::new("/c/Sync")), Path::new("/c/Sync"), "somebody else's Sync");
    }

    #[test]
    fn conflict_copies_stubs_and_doubled_folders() {
        let t = Tmp::new("names");
        let (a, b, c) = ("aaaaaaaaaaaaaaaa", "bbbbbbbbbbbbbbbb", "cccccccccccccccc");
        // iCloud, OneDrive, Dropbox, Syncthing
        for n in [" 2", "-MACBOOK", " (Anna's conflicted copy 2026-12-01)", ".sync-conflict-20261201-101500-ABCDEF7"] {
            t.put(&format!("Hex Launcher/Sync/{a}{n}.json"));
        }
        t.put(&format!("Hex Launcher/Sync/{b}.JSON"));
        t.put(&format!("Hex Launcher/Sync/.{c}.json.icloud"));
        for junk in [format!("._{b}.json"), format!(".syncthing.{b}.json.tmp"), "notes.txt".into(), ".DS_Store".into()] {
            t.put(&format!("Hex Launcher/Sync/{junk}"));
        }
        t.put("Hex Launcher 2/Sync/dddddddddddddddd.json");
        t.put("Hex Launcher Notes/Sync/eeeeeeeeeeeeeeee.json");
        let (here, away) = t.list("");
        assert_eq!(here.len(), 6, "{here:?}");
        assert!(here[0].starts_with(b) && here[1].starts_with("dddd"), "plain names first: {here:?}");
        assert_eq!(away, [format!("{c}.json")]);
        assert!(t.list(&format!("{}.json", c.to_uppercase())).1.is_empty(), "the own file is written anew");
        assert_eq!(seen(&t.0, &FixedClouds::default()).len(), 6);
        assert!(in_use(&t.0));
    }

    #[test]
    fn an_existing_folder_in_other_letters_is_used_and_a_missing_drive_is_not_made() {
        let t = Tmp::new("case");
        std::fs::create_dir_all(t.0.join("hex launcher").join("SYNC")).unwrap();
        assert!(sync_dir(&t.0).unwrap().ends_with(Path::new("hex launcher").join("SYNC")));
        assert!(backups_dir(&t.0).unwrap().ends_with(Path::new("hex launcher").join("Backups")));
        let gone = t.0.join("gone");
        assert!(sync_dir(&gone).is_err() && !gone.exists());
    }

    #[test]
    fn a_folder_that_never_answers_is_given_up() {
        assert_eq!(within(5, || 7), Some(7));
        // it answers when nobody waits any more
        let (go, gate) = std::sync::mpsc::channel::<()>();
        assert_eq!(within(0, move || gate.recv().is_ok()), None);
        drop(go);
    }
}
