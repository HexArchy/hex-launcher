//! The only writer of other launchers' files.
//!
//! [`apply`]: every file must still be what the backend read (else nothing is touched) → the journal and a backup of each original go
//! to Hex's own folder → each file is written to a temp file and renamed → read back. Any failure puts every original back.
//! [`recover`] does the same roll back at the next start when Hex died in the middle.

use hex_core::{DownloadIssue, FileEdit};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Backups kept per store.
const KEEP: usize = 40;

/// What is under way. On disk before the first change, gone after the last one.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Journal {
    pub game_id: String,
    pub edits: Vec<FileEdit>,
    /// A move: the folders (from, to) and how far it got.
    pub folders: Vec<(PathBuf, PathBuf)>,
    pub stage: Stage,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum Stage {
    /// Only the temporary copies exist.
    Copying,
    /// The copies get their real names and the files are changed.
    Switching,
    /// Everything is switched; the old folders are being deleted.
    Cleaning,
}

fn now(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut name = path.file_name().ok_or_else(|| io::Error::other("no file name"))?.to_os_string();
    name.push(".hex-tmp");
    let tmp = path.with_file_name(name);
    let r = (|| {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        let mut tries = 0;
        loop {
            match fs::rename(&tmp, path) {
                Err(_) if tries < 4 => {
                    tries += 1;
                    std::thread::sleep(std::time::Duration::from_millis(25 * tries));
                }
                r => return r,
            }
        }
    })();
    if r.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    r
}

fn put(path: &Path, bytes: Option<&[u8]>) -> io::Result<()> {
    match bytes {
        Some(b) => write_atomic(path, b),
        None => match fs::remove_file(path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        },
    }
}

/// Every file is as the backend read it.
pub fn untouched(edits: &[FileEdit]) -> bool {
    edits.iter().all(|e| now(&e.path).is_ok_and(|n| n == e.before))
}

/// A file still is what Hex made of it (or cannot be looked at) although the work was given up.
pub fn half_done(edits: &[FileEdit]) -> bool {
    edits.iter().any(|e| e.before != e.after && now(&e.path).map_or(true, |n| n == e.after))
}

/// Puts the originals back where a file is one Hex wrote. A file that somebody else changed since is left alone.
pub fn roll_back(edits: &[FileEdit]) -> io::Result<()> {
    let mut err = None;
    for e in edits.iter().rev() {
        match now(&e.path) {
            Ok(n) if n == e.before => {}
            Ok(n) if n == e.after => {
                if let Err(x) = put(&e.path, e.before.as_deref()) {
                    err = Some(x);
                }
            }
            Ok(_) => {}
            Err(x) => err = Some(x),
        }
    }
    err.map_or(Ok(()), Err)
}

/// `<Hex data>/launcher-backups/<store>/<unix time>-<n>-<file name>`
fn backup(dir: &Path, edits: &[FileEdit], stamp: i64) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    for (i, e) in edits.iter().enumerate() {
        if let (Some(b), Some(n)) = (&e.before, e.path.file_name()) {
            // two changes within one second: the first copy is the file as the launcher left it
            match fs::File::create_new(dir.join(format!("{stamp}-{i}-{}", n.to_string_lossy()))) {
                Ok(mut f) => f.write_all(b)?,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
        }
    }
    let mut all: Vec<PathBuf> = fs::read_dir(dir)?.flatten().map(|e| e.path()).collect();
    all.sort();
    for old in all.iter().take(all.len().saturating_sub(KEEP)) {
        let _ = fs::remove_file(old);
    }
    Ok(())
}

/// All edits or none. The caller has made sure that the client is closed.
pub fn apply(edits: &[FileEdit], backups: &Path, stamp: i64) -> Result<(), DownloadIssue> {
    if !untouched(edits) {
        return Err(DownloadIssue::UnknownFormat);
    }
    backup(backups, edits, stamp).map_err(|_| DownloadIssue::WriteFailed)?;
    let r = edits.iter().try_for_each(|e| {
        put(&e.path, e.after.as_deref())?;
        if now(&e.path)? == e.after {
            Ok(())
        } else {
            Err(io::Error::other("read back differs"))
        }
    });
    r.map_err(|_| {
        let _ = roll_back(edits);
        DownloadIssue::WriteFailed
    })
}

pub fn save_journal(path: &Path, j: &Journal) -> Result<(), DownloadIssue> {
    let bytes = serde_json::to_vec(j).map_err(|_| DownloadIssue::WriteFailed)?;
    if let Some(d) = path.parent() {
        fs::create_dir_all(d).map_err(|_| DownloadIssue::WriteFailed)?;
    }
    write_atomic(path, &bytes).map_err(|_| DownloadIssue::WriteFailed)
}

/// The store took a switched move over: new files are there (it may have rewritten them since), deleted ones are gone.
fn switched(j: &Journal) -> bool {
    let done = |e: &FileEdit| match (&e.before, &e.after) {
        (None, Some(_)) => e.path.exists(),
        (_, None) => !e.path.exists(),
        _ => now(&e.path).is_ok_and(|n| n == e.after),
    };
    !j.edits.is_empty() && j.edits.iter().all(done) && j.folders.iter().all(|(_, to)| to.is_dir())
}

/// After a crash: finishes a move that was already switched, undoes everything else. Returns the game it was about and whether
/// the work counts as done. The journal stays when something could not be deleted, for the next start.
/// `known`: whether the journal speaks of this store's files and game folders. If not, nothing is touched.
pub fn recover(journal: &Path, known: &dyn Fn(&Journal) -> bool) -> Option<(String, bool)> {
    let j: Journal = serde_json::from_slice(&fs::read(journal).ok()?).ok()?;
    if !known(&j) {
        return Some((j.game_id, false));
    }
    let same = j.stage != Stage::Copying && switched(&j);
    // while cleaning the switch was complete and checked: the store may have rewritten its files since, and undoing one of them
    // would point it back to a folder that is half deleted
    let done = same || j.stage == Stage::Cleaning;
    let clean = if done {
        !same || j.folders.iter().all(|(from, to)| crate::relocate::retire(from, to).is_ok())
    } else {
        // a file somebody else changed since stays as it is, and then so do both folders: nothing is deleted on a guess
        let back = roll_back(&j.edits).is_ok();
        back && (!untouched(&j.edits) || j.folders.iter().all(|(from, to)| crate::relocate::discard_copy(from, to, j.stage != Stage::Copying).is_ok()))
    };
    if clean {
        let _ = fs::remove_file(journal);
    }
    Some((j.game_id, done))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdir::Dir;

    fn edit(p: &Path, before: Option<&str>, after: Option<&str>) -> FileEdit {
        FileEdit { path: p.to_path_buf(), before: before.map(|s| s.into()), after: after.map(|s| s.into()) }
    }
    fn read(p: &Path) -> Option<String> {
        fs::read_to_string(p).ok()
    }

    #[test]
    fn writes_creates_deletes_and_backs_up() {
        let d = Dir::new("safe");
        let (a, b, c) = (d.put("a", "old"), d.0.join("b"), d.put("c", "gone"));
        apply(&[edit(&a, Some("old"), Some("new")), edit(&b, None, Some("b")), edit(&c, Some("gone"), None)], &d.0.join("bak"), 5).unwrap();
        assert_eq!((read(&a).as_deref(), read(&b).as_deref(), read(&c)), (Some("new"), Some("b"), None));
        assert_eq!(read(&d.0.join("bak/5-0-a")).as_deref(), Some("old"));
        assert_eq!(read(&d.0.join("bak/5-2-c")).as_deref(), Some("gone"));
    }

    #[test]
    fn a_file_changed_meanwhile_stops_everything() {
        let d = Dir::new("safe");
        let (a, b) = (d.put("a", "old"), d.put("b", "changed by the client"));
        let r = apply(&[edit(&a, Some("old"), Some("new")), edit(&b, Some("b"), Some("x"))], &d.0.join("bak"), 1);
        assert_eq!(r, Err(DownloadIssue::UnknownFormat));
        assert_eq!(read(&a).as_deref(), Some("old"));
        assert!(!d.0.join("bak").exists());
    }

    #[test]
    fn failure_halfway_puts_the_first_files_back() {
        let d = Dir::new("safe");
        let (a, c) = (d.put("a", "old"), d.put("c", "keep"));
        // the folder of the third file does not exist: its write fails after the first two went through
        let bad = d.0.join("missing").join("z");
        let edits = [edit(&a, Some("old"), Some("new")), edit(&c, Some("keep"), None), edit(&bad, None, Some("z"))];
        assert_eq!(apply(&edits, &d.0.join("bak"), 1), Err(DownloadIssue::WriteFailed));
        assert_eq!((read(&a).as_deref(), read(&c).as_deref()), (Some("old"), Some("keep")));
        assert!(!fs::read_dir(&d.0).unwrap().flatten().any(|e| e.file_name().to_string_lossy().ends_with(".hex-tmp")));
    }

    #[test]
    fn a_crash_between_two_files_is_undone_at_the_next_start() {
        let d = Dir::new("safe");
        let (a, b) = (d.put("a", "new"), d.put("b", "old b"));
        let j = d.0.join("journal.json");
        let edits = vec![edit(&a, Some("old"), Some("new")), edit(&b, Some("old b"), Some("new b"))];
        save_journal(&j, &Journal { game_id: "steam:1".into(), edits, folders: vec![], stage: Stage::Switching }).unwrap();
        assert_eq!(recover(&j, &|_| true), Some(("steam:1".into(), false)));
        assert_eq!((read(&a).as_deref(), read(&b).as_deref()), (Some("old"), Some("old b")));
        assert!(!j.exists() && recover(&j, &|_| true).is_none());
    }

    /// A scanner holds one of the store's files at that moment: half a change must not stay for good.
    #[cfg(windows)]
    #[test]
    fn a_file_that_is_held_is_put_back_at_the_start_after() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = Dir::new("safe");
        let (a, b) = (d.put("a", "new"), d.put("b", "new b"));
        let j = d.0.join("journal.json");
        let edits = vec![edit(&a, Some("old"), Some("new")), edit(&b, Some("old b"), Some("new b"))];
        // the move's folders say that it was not complete
        let folders = vec![(d.0.join("from"), d.0.join("to"))];
        save_journal(&j, &Journal { game_id: "steam:1".into(), edits: edits.clone(), folders, stage: Stage::Switching }).unwrap();
        let hold = fs::File::options().read(true).share_mode(1).open(&a).unwrap();
        assert_eq!(recover(&j, &|_| true), Some(("steam:1".into(), false)));
        assert!(j.exists() && half_done(&edits));
        assert_eq!((read(&a).as_deref(), read(&b).as_deref()), (Some("new"), Some("old b")));
        drop(hold);
        recover(&j, &|_| true);
        assert!(!j.exists() && !half_done(&edits));
        assert_eq!((read(&a).as_deref(), read(&b).as_deref()), (Some("old"), Some("old b")));
    }

    #[test]
    fn two_changes_within_a_second_keep_the_file_as_the_launcher_left_it() {
        let d = Dir::new("safe");
        let a = d.put("a", "old");
        apply(&[edit(&a, Some("old"), Some("one"))], &d.0.join("bak"), 5).unwrap();
        apply(&[edit(&a, Some("one"), Some("two"))], &d.0.join("bak"), 5).unwrap();
        assert_eq!((read(&a).as_deref(), read(&d.0.join("bak/5-0-a")).as_deref()), (Some("two"), Some("old")));
    }

    #[test]
    fn a_finished_move_is_never_undone_when_the_store_rewrote_one_of_its_files() {
        let d = Dir::new("safe");
        d.put("old/G/rest", "x"); // half deleted
        d.put("new/G/game.exe", "exe");
        d.put("new/G/rest", "x");
        let (item, dat) = (d.put("a.item", "new, rewritten by Epic"), d.put("dat", "new"));
        let edits = vec![edit(&item, Some("old"), Some("new")), edit(&dat, Some("old"), Some("new"))];
        let j = d.0.join("journal.json");
        let folders = vec![(d.0.join("old/G"), d.0.join("new/G"))];
        save_journal(&j, &Journal { game_id: "epic:G".into(), edits, folders, stage: Stage::Cleaning }).unwrap();
        assert_eq!(recover(&j, &|_| true), Some(("epic:G".into(), true)));
        assert_eq!(read(&dat).as_deref(), Some("new"), "both files name the same folder");
        assert!(d.0.join("new/G/game.exe").exists() && !j.exists());
    }

    #[test]
    fn roll_back_leaves_files_somebody_else_wrote() {
        let d = Dir::new("safe");
        let a = d.put("a", "third party");
        roll_back(&[edit(&a, Some("old"), Some("new"))]).unwrap();
        assert_eq!(read(&a).as_deref(), Some("third party"));
    }
}
