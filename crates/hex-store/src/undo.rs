//! Changing several files as one: the old files are copied aside first, and put back when a step fails or, after a crash or a
//! power cut, at the next start ([`recover`], before anything opens the data).

use crate::{persist, sealed, StoreError};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Component, Path, PathBuf};

const DIR: &str = "restore-undo";
/// Written last, removed first: while it is there, the copies are complete and the change is not finished.
const MARK: &str = "undo.json";

#[derive(Serialize, Deserialize)]
struct Plan {
    /// Path below the root, and whether the file was there.
    files: Vec<(String, bool)>,
}

#[must_use = "commit or roll back"]
pub struct Undo {
    root: PathBuf,
}

pub fn begin(root: &Path, files: &[&str]) -> Result<Undo, StoreError> {
    let dir = root.join(DIR);
    if dir.join(MARK).exists() {
        // an earlier change is still waiting to be put back: its copies are the good ones
        return Err(StoreError::Other("an interrupted restore has to be undone first: restart Hex Launcher".into()));
    }
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;
    let mut plan = Plan { files: Vec::new() };
    for (i, name) in files.iter().enumerate() {
        let from = root.join(name);
        let there = match fs::read(&from) {
            Ok(b) => {
                sealed::write_atomic(&dir.join(format!("{i}.bin")), &b)?;
                true
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
            Err(e) => return Err(e.into()),
        };
        plan.files.push(((*name).to_string(), there));
    }
    persist::write_json_atomic(&dir.join(MARK), &plan)?;
    Ok(Undo { root: root.to_path_buf() })
}

impl Undo {
    pub fn commit(self) -> Result<(), StoreError> {
        done(&self.root)
    }
    /// Puts the old files back. If even that fails, the copies stay and the next start tries again.
    pub fn roll_back(self) -> Result<(), StoreError> {
        recover(&self.root).map(drop)
    }
}

fn done(root: &Path) -> Result<(), StoreError> {
    let dir = root.join(DIR);
    match fs::remove_file(dir.join(MARK)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
        _ => {}
    }
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Finishes an interrupted change by putting the old files back; true when there was one.
pub fn recover(root: &Path) -> Result<bool, StoreError> {
    let dir = root.join(DIR);
    let Some(plan) = persist::read_json::<Plan>(&dir.join(MARK))? else { return Ok(false) };
    for (i, (name, there)) in plan.files.iter().enumerate() {
        if !Path::new(name).components().all(|c| matches!(c, Component::Normal(_))) {
            return Err(StoreError::Other("bad undo record".into()));
        }
        let to = root.join(name);
        if *there {
            let old = fs::read(dir.join(format!("{i}.bin")))?;
            if let Some(d) = to.parent() {
                fs::create_dir_all(d)?;
            }
            if fs::read(&to).ok().as_deref() != Some(&old) {
                sealed::write_atomic(&to, &old)?;
            }
        } else if to.exists() {
            fs::remove_file(&to)?;
        }
    }
    done(root)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hex-test-undo-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("shop")).unwrap();
        fs::write(d.join("a.json"), "old a").unwrap();
        fs::write(d.join("shop").join("w.json"), "old w").unwrap();
        d
    }
    const FILES: [&str; 3] = ["a.json", "shop/w.json", "new.json"];
    fn spoil(d: &Path, steps: usize) {
        for f in FILES.iter().take(steps) {
            fs::write(d.join(f), "half").unwrap();
        }
    }
    fn is_old(d: &Path) -> bool {
        fs::read(d.join("a.json")).unwrap() == b"old a" && fs::read(d.join("shop/w.json")).unwrap() == b"old w" && !d.join("new.json").exists()
    }

    #[test]
    fn a_failure_or_a_crash_at_any_step_leaves_the_old_files() {
        for steps in 0..=3 {
            let d = tmp(&format!("r{steps}"));
            let u = begin(&d, &FILES).unwrap();
            spoil(&d, steps);
            u.roll_back().unwrap();
            assert!(is_old(&d) && !d.join(DIR).exists());
            // the process died: nothing was called, the next start finds the record
            let u = begin(&d, &FILES).unwrap();
            spoil(&d, steps);
            drop(u);
            assert!(begin(&d, &FILES).is_err(), "the good copies are never overwritten");
            assert!(recover(&d).unwrap());
            assert!(is_old(&d) && !recover(&d).unwrap());
            let _ = fs::remove_dir_all(&d);
        }
    }

    #[test]
    fn a_finished_change_stays_and_a_crash_while_copying_changes_nothing() {
        let d = tmp("ok");
        let u = begin(&d, &FILES).unwrap();
        spoil(&d, 3);
        u.commit().unwrap();
        assert!(!recover(&d).unwrap() && d.join("new.json").exists());
        // no mark yet: the copies are not complete, and nothing was changed either
        fs::create_dir_all(d.join(DIR)).unwrap();
        fs::write(d.join(DIR).join("0.bin"), "part").unwrap();
        assert!(!recover(&d).unwrap());
        begin(&d, &FILES).unwrap().commit().unwrap();
        let _ = fs::remove_dir_all(&d);
    }
}
