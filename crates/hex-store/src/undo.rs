//! Changing several files as one: the old files are copied aside first, and put back when a step fails or, after a crash or a
//! power cut, at the next start ([`recover`], before anything opens the data).
//!
//! That a change is over is written down before its record is cleaned up: a record that cannot be deleted (a file held open by
//! another program) must not bring the old files back over newer work at some later start.

use crate::{sealed, StoreError};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Component, Path, PathBuf};

const DIR: &str = "restore-undo";
/// Written last: while it is there and not finished, the copies are complete and have to be put back.
const MARK: &str = "undo.json";
/// Holds the id of the record that is over.
const DONE: &str = "done";
/// The same outside the folder, for when nothing can be written or deleted in it.
const DONE_OUTSIDE: &str = "restore-finished";
/// Files that a recovery took out of use, in one folder each time.
const KEPT: &str = "restore-replaced";
const KEEP: usize = 3;

#[derive(Serialize, Deserialize)]
struct Plan {
    #[serde(default)]
    id: String,
    /// Path below the root, and whether the file was there.
    files: Vec<(String, bool)>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Recovered {
    Nothing,
    /// The old files are back; those they replaced are in this folder.
    Undone(PathBuf),
    /// The record or its copies are damaged: the files stay as the interruption left them, what is left of the copies is here.
    Lost(PathBuf),
}

#[must_use = "commit or roll back"]
pub struct Undo {
    root: PathBuf,
    id: String,
}

pub fn begin(root: &Path, files: &[&str]) -> Result<Undo, StoreError> {
    let dir = root.join(DIR);
    if !matches!(pending(root)?, Record::None) {
        // an earlier change is still waiting to be put back: its copies are the good ones
        return Err(StoreError::Other("an interrupted restore has to be undone first: restart Hex Launcher".into()));
    }
    clean(root);
    op(|| fs::create_dir_all(&dir))?;
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let mut plan = Plan { id: format!("{nanos}-{}", std::process::id()), files: Vec::new() };
    for (i, name) in files.iter().enumerate() {
        let there = match read(&root.join(name))? {
            Some(b) => {
                op(|| sealed::write_atomic(&copy(&dir, i), &b))?;
                true
            }
            None => false,
        };
        plan.files.push(((*name).to_string(), there));
    }
    let bytes = serde_json::to_vec(&plan)?;
    op(|| sealed::write_atomic(&dir.join(MARK), &bytes))?;
    Ok(Undo { root: root.to_path_buf(), id: plan.id })
}

impl Undo {
    /// The new files stay. An error means that this could not be written down: roll back then.
    pub fn commit(&self) -> Result<(), StoreError> {
        finish(&self.root, &self.id)
    }
    /// Puts the old files back. If even that fails, the copies stay and the next start tries again.
    pub fn roll_back(self) -> Result<(), StoreError> {
        put_back(&self.root, None).map(drop)
    }
}

/// Finishes an interrupted change by putting the old files back. On an error nothing may open the data: the files are of two
/// states, and what is written now would be replaced by the next try.
pub fn recover(root: &Path) -> Result<Recovered, StoreError> {
    put_back(root, Some(&root.join(KEPT)))
}

enum Record {
    None,
    Open(Plan),
    Damaged,
}

/// The record that still has to be put back.
fn pending(root: &Path) -> Result<Record, StoreError> {
    let dir = root.join(DIR);
    let Some(b) = read(&dir.join(MARK))? else { return Ok(Record::None) };
    let Ok(plan) = serde_json::from_slice::<Plan>(&b) else { return Ok(Record::Damaged) };
    for done in [dir.join(DONE), root.join(DONE_OUTSIDE)] {
        if read(&done)?.is_some_and(|b| b == plan.id.as_bytes()) {
            return Ok(Record::None);
        }
    }
    Ok(Record::Open(plan))
}

fn put_back(root: &Path, keep: Option<&Path>) -> Result<Recovered, StoreError> {
    let dir = root.join(DIR);
    let plan = match pending(root)? {
        Record::None => {
            clean(root);
            return Ok(Recovered::Nothing);
        }
        Record::Open(p) => p,
        Record::Damaged => return set_aside(root).map(Recovered::Lost),
    };
    let inside = |name: &str| Path::new(name).components().all(|c| matches!(c, Component::Normal(_)));
    let copies = plan.files.iter().enumerate().all(|(i, (name, there))| inside(name) && (!there || copy(&dir, i).is_file()));
    if !copies {
        return set_aside(root).map(Recovered::Lost);
    }
    let kept = keep.map(|k| k.join(format!("{}", crate::now_unix())));
    for (i, (name, there)) in plan.files.iter().enumerate() {
        let to = root.join(name);
        let old = if *there { Some(op(|| fs::read(copy(&dir, i)))?) } else { None };
        let now = read(&to)?;
        if now == old {
            continue;
        }
        if let (Some(k), Some(now)) = (&kept, &now) {
            op(|| fs::create_dir_all(k))?;
            // a repeated try must not put a later state over the one kept first
            let to = free_name(k, &name.replace('/', "_"));
            op(|| sealed::write_atomic(&to, now))?;
        }
        match old {
            Some(old) => {
                if let Some(d) = to.parent() {
                    op(|| fs::create_dir_all(d))?;
                }
                op(|| sealed::write_atomic(&to, &old))?;
            }
            None => op(|| fs::remove_file(&to))?,
        }
    }
    finish(root, &plan.id)?;
    if let Some(k) = keep {
        prune(k);
    }
    Ok(Recovered::Undone(kept.unwrap_or_default()))
}

/// Writes down that the record is over, then cleans up. One of the three ways has to work.
fn finish(root: &Path, id: &str) -> Result<(), StoreError> {
    let dir = root.join(DIR);
    op(|| sealed::write_atomic(&dir.join(DONE), id.as_bytes()))
        .or_else(|_| op(|| fs::remove_file(dir.join(MARK))))
        .or_else(|_| op(|| sealed::write_atomic(&root.join(DONE_OUTSIDE), id.as_bytes())))?;
    clean(root);
    Ok(())
}

/// Removes a record that is over. What says so goes only after the record itself.
fn clean(root: &Path) {
    let dir = root.join(DIR);
    let gone = |r: io::Result<()>| r.is_ok() || r.is_err_and(|e| e.kind() == ErrorKind::NotFound);
    if gone(op(|| fs::remove_file(dir.join(MARK)))) {
        let _ = op(|| fs::remove_file(root.join(DONE_OUTSIDE)));
        let _ = op(|| fs::remove_dir_all(&dir));
    }
}

/// Moves a record that cannot be used out of the way, copies and all.
fn set_aside(root: &Path) -> Result<PathBuf, StoreError> {
    let kept = root.join(KEPT);
    op(|| fs::create_dir_all(&kept))?;
    let to = free_name(&kept, &format!("{}", crate::now_unix()));
    op(|| fs::rename(root.join(DIR), &to))?;
    prune(&kept);
    Ok(to)
}

fn prune(kept: &Path) {
    let mut all: Vec<PathBuf> = fs::read_dir(kept).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    all.sort();
    for old in &all[..all.len().saturating_sub(KEEP)] {
        let _ = op(|| fs::remove_dir_all(old));
    }
}

fn free_name(dir: &Path, name: &str) -> PathBuf {
    std::iter::once(dir.join(name)).chain((2..).map(|n| dir.join(format!("{name}-{n}")))).find(|p| !p.exists()).unwrap_or_default()
}

fn copy(dir: &Path, i: usize) -> PathBuf {
    dir.join(format!("{i}.bin"))
}

fn read(p: &Path) -> io::Result<Option<Vec<u8>>> {
    match op(|| fs::read(p)) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Every access to the disk goes through here, so that the tests can fail or cut off each of them.
fn op<T>(f: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
    #[cfg(test)]
    tests::fault()?;
    f()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Fault {
        None,
        /// This access fails, the others work.
        One(usize),
        /// This access and all after it: the process died here.
        Crash(usize),
    }
    thread_local! {
        static FAULT: Cell<Fault> = const { Cell::new(Fault::None) };
        static COUNT: Cell<usize> = const { Cell::new(0) };
    }
    pub(super) fn fault() -> io::Result<()> {
        let n = COUNT.replace(COUNT.get() + 1);
        match FAULT.get() {
            Fault::One(x) if n == x => Err(io::Error::other("injected")),
            Fault::Crash(x) if n >= x => Err(io::Error::other("crashed")),
            _ => Ok(()),
        }
    }
    /// Runs `f` with the fault; true when the fault was reached.
    fn with<T>(f: Fault, run: impl FnOnce() -> T) -> (T, bool) {
        FAULT.set(f);
        COUNT.set(0);
        let r = run();
        FAULT.set(Fault::None);
        let at = match f {
            Fault::None => 0,
            Fault::One(n) | Fault::Crash(n) => n,
        };
        (r, COUNT.get() > at)
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hex-test-undo-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("shop")).unwrap();
        fs::write(d.join("a.json"), "old a").unwrap();
        fs::write(d.join("shop").join("w.json"), "old w").unwrap();
        d
    }
    const FILES: [&str; 3] = ["a.json", "shop/w.json", "new.json"];
    fn fill(d: &Path, text: &str, steps: usize) {
        for f in FILES.iter().take(steps) {
            fs::write(d.join(f), text).unwrap();
        }
    }
    fn is_old(d: &Path) -> bool {
        fs::read(d.join("a.json")).unwrap() == b"old a" && fs::read(d.join("shop/w.json")).unwrap() == b"old w" && !d.join("new.json").exists()
    }
    fn is_all(d: &Path, text: &str) -> bool {
        FILES.iter().all(|f| fs::read(d.join(f)).is_ok_and(|b| b == text.as_bytes()))
    }
    /// The app runs, writes, and is started again: what it wrote stays.
    fn later_work_stays(d: &Path, what: &str) {
        fill(d, "later", 3);
        for _ in 0..2 {
            assert_eq!(recover(d).unwrap(), Recovered::Nothing, "{what}");
            assert!(is_all(d, "later"), "{what}");
        }
        begin(d, &FILES).unwrap().commit().unwrap();
        assert!(!d.join(DIR).exists() && !d.join(DONE_OUTSIDE).exists(), "{what}");
    }

    #[test]
    fn a_failure_or_a_crash_at_any_step_leaves_the_old_files() {
        for steps in 0..=3 {
            let d = tmp(&format!("r{steps}"));
            let u = begin(&d, &FILES).unwrap();
            fill(&d, "half", steps);
            u.roll_back().unwrap();
            assert!(is_old(&d) && !d.join(DIR).exists());
            // the process died: nothing was called, the next start finds the record
            let u = begin(&d, &FILES).unwrap();
            fill(&d, "half", steps);
            drop(u);
            assert!(begin(&d, &FILES).is_err(), "the good copies are never overwritten");
            assert!(matches!(recover(&d).unwrap(), Recovered::Undone(_)));
            assert!(is_old(&d));
            later_work_stays(&d, "steps");
            let _ = fs::remove_dir_all(&d);
        }
    }

    #[test]
    fn a_finished_change_is_never_undone_whatever_fails_while_finishing() {
        for kind in [Fault::One as fn(usize) -> Fault, Fault::Crash] {
            for n in 0.. {
                let (d, f) = (tmp("finish"), kind(n));
                let u = begin(&d, &FILES).unwrap();
                fill(&d, "new", 3);
                let (r, reached) = with(f, || u.commit());
                if r.is_err() {
                    // not written down: the whole change is undone, never a part of it
                    assert!(matches!(recover(&d).unwrap(), Recovered::Undone(_)), "{f:?}");
                    assert!(is_old(&d), "{f:?}");
                } else {
                    assert!(is_all(&d, "new"));
                }
                later_work_stays(&d, &format!("{f:?}"));
                let _ = fs::remove_dir_all(&d);
                if !reached {
                    break;
                }
            }
        }
    }

    /// Another program holds the record open, or nothing may be written in the folder.
    #[test]
    fn a_record_that_cannot_be_deleted_does_not_bring_the_old_files_back() {
        for recovered in [false, true] {
            let d = tmp("stuck");
            let u = begin(&d, &FILES).unwrap();
            fill(&d, "new", 3);
            #[cfg(windows)]
            let held = {
                use std::os::windows::fs::OpenOptionsExt;
                // FILE_SHARE_READ | FILE_SHARE_WRITE, not DELETE
                fs::OpenOptions::new().read(true).share_mode(3).open(d.join(DIR).join(MARK)).unwrap()
            };
            #[cfg(unix)]
            let access = |mode| {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(d.join(DIR), fs::Permissions::from_mode(mode)).unwrap();
            };
            #[cfg(unix)]
            access(0o555);
            if recovered {
                recover(&d).unwrap();
                assert!(is_old(&d));
            } else {
                u.commit().unwrap();
            }
            fill(&d, "later", 3);
            assert_eq!(recover(&d).unwrap(), Recovered::Nothing);
            assert!(is_all(&d, "later"));
            #[cfg(windows)]
            drop(held);
            #[cfg(unix)]
            access(0o755);
            later_work_stays(&d, "stuck");
            let _ = fs::remove_dir_all(&d);
        }
    }

    #[test]
    fn a_recovery_that_fails_or_is_cut_off_anywhere_is_repeated_and_later_work_stays() {
        for kind in [Fault::One as fn(usize) -> Fault, Fault::Crash] {
            for n in 0.. {
                let (d, f) = (tmp("recover"), kind(n));
                drop(begin(&d, &FILES).unwrap());
                fill(&d, "half", 3);
                let (r, reached) = with(f, || recover(&d));
                if r.is_err() {
                    // not opened; the next start
                    recover(&d).unwrap();
                }
                assert!(is_old(&d), "{f:?}");
                later_work_stays(&d, &format!("{f:?}"));
                let _ = fs::remove_dir_all(&d);
                if !reached {
                    break;
                }
            }
        }
    }

    #[test]
    fn a_failure_while_copying_changes_nothing() {
        for kind in [Fault::One as fn(usize) -> Fault, Fault::Crash] {
            for n in 0.. {
                let (d, f) = (tmp("begin"), kind(n));
                // leftovers of a finished change whose record could not be deleted
                let u = begin(&d, &FILES).unwrap();
                fs::write(d.join(DIR).join(DONE), &u.id).unwrap();
                let (r, reached) = with(f, || begin(&d, &FILES).map(drop));
                // a complete record was written, or none
                assert_eq!(matches!(recover(&d).unwrap(), Recovered::Undone(_)), r.is_ok(), "{f:?}");
                assert!(is_old(&d), "{f:?}");
                later_work_stays(&d, &format!("{f:?}"));
                let _ = fs::remove_dir_all(&d);
                if !reached {
                    break;
                }
            }
        }
    }

    #[test]
    fn what_a_recovery_replaced_is_kept_for_some_time() {
        let d = tmp("kept");
        for n in 0..5 {
            drop(begin(&d, &FILES).unwrap());
            fill(&d, &format!("half {n}"), 3);
            let Recovered::Undone(k) = recover(&d).unwrap() else { panic!("not undone") };
            assert!(is_old(&d));
            let of = |f: &str| {
                fs::read_dir(&k)
                    .unwrap()
                    .flatten()
                    .any(|e| e.file_name().to_string_lossy().starts_with(f) && fs::read(e.path()).unwrap() == format!("half {n}").as_bytes())
            };
            assert!(of("a.json") && of("shop_w.json") && of("new.json"));
            // the names are seconds
            fs::rename(&k, d.join(KEPT).join(format!("{n}"))).unwrap();
        }
        assert!(fs::read_dir(d.join(KEPT)).unwrap().count() <= KEEP + 1);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_damaged_record_is_set_aside_and_does_not_block_the_start_for_good() {
        for damage in ["mark", "copy", "path"] {
            let d = tmp(damage);
            drop(begin(&d, &FILES).unwrap());
            fill(&d, "half", 1);
            match damage {
                "mark" => fs::write(d.join(DIR).join(MARK), "{").unwrap(),
                "copy" => fs::remove_file(copy(&d.join(DIR), 1)).unwrap(),
                _ => fs::write(d.join(DIR).join(MARK), r#"{"files":[["../x",false]]}"#).unwrap(),
            }
            let Recovered::Lost(k) = recover(&d).unwrap() else { panic!("{damage}") };
            assert!(k.join("0.bin").is_file());
            assert_eq!(fs::read(d.join("a.json")).unwrap(), b"half", "not a mix of both states: nothing was put back");
            later_work_stays(&d, damage);
            let _ = fs::remove_dir_all(&d);
        }
    }
}
