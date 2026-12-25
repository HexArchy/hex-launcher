//! Versioned JSON files with atomic replace.

use crate::StoreError;
use hex_core::SCHEMA_VERSION;
use serde::{de::DeserializeOwned, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use std::{fs, io::Write, path::Path, path::PathBuf};

/// A file saved often is backed up at most this often (the first save in a run always is).
const BACKUP_EVERY: Duration = Duration::from_secs(30);

/// Makes the temp file name unique per writer, so two threads saving the same file never share one.
static SEQ: AtomicU64 = AtomicU64::new(0);

static LAST_BACKUP: Mutex<Option<HashMap<PathBuf, Instant>>> = Mutex::new(None);

/// Files that are there but could not be read (locked, no rights, written by a newer version). Whoever asked goes on with defaults;
/// saving those would wipe the file, so it is not written until it has been read.
static UNREAD: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);

fn unread(path: &Path, is: Option<bool>) -> bool {
    let mut g = UNREAD.lock().unwrap_or_else(PoisonError::into_inner);
    let set = g.get_or_insert_with(Default::default);
    match is {
        Some(true) => set.insert(path.to_path_buf()),
        Some(false) => set.remove(path),
        None => set.contains(path),
    }
}

/// Writes `{ "schemaVersion": N, ...fields of value }` atomically: temp file, fsync, rename over the target.
pub fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<(), StoreError> {
    let mut v = serde_json::to_value(value)?;
    if let Value::Object(m) = &mut v {
        m.insert("schemaVersion".into(), SCHEMA_VERSION.into());
    }
    write_bytes_atomic(path, &serde_json::to_vec_pretty(&v)?)
}

/// [`write_json_atomic`] for a big struct: written straight from the value, without building a JSON tree of it first.
/// `value` must be a struct or map that does not hold a `schemaVersion` of its own.
pub fn write_big_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<(), StoreError> {
    write_bytes_atomic(path, &big_json(value)?)
}

/// What [`write_big_json_atomic`] writes.
pub(crate) fn big_json<T: Serialize>(value: &T) -> Result<Vec<u8>, StoreError> {
    #[derive(Serialize)]
    struct Versioned<'a, T> {
        #[serde(rename = "schemaVersion")]
        schema_version: u32,
        #[serde(flatten)]
        value: &'a T,
    }
    Ok(serde_json::to_vec_pretty(&Versioned { schema_version: SCHEMA_VERSION, value })?)
}

/// Removes what a process that was killed in the middle of a save left in `dir`: files of [`write_bytes_atomic`] that nobody has touched for
/// an hour. Each is as large as the file it was meant for.
pub fn tidy_leftovers(dir: &Path) {
    let ours = |name: &str| {
        let mut p = name.rsplit('.');
        let number = |s: Option<&str>| s.is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()));
        p.next() == Some("tmp") && number(p.next()) && number(p.next()) && p.next() == Some("json") && p.next().is_some_and(|s| !s.is_empty())
    };
    for e in fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| e.file_name().to_str().is_some_and(ours)) {
        let old = e.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|t| t >= Duration::from_secs(3600)));
        if old {
            let _ = fs::remove_file(e.path());
        }
    }
}

pub(crate) fn write_bytes_atomic(path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    if unread(path, None) && path.exists() {
        return Err(StoreError::Other(format!("{} could not be read, so it is not overwritten: restart Hex Launcher", path.display())));
    }
    keep_backup(path);
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_extension(format!("json.{}.{n}.tmp", std::process::id()));
    if let Err(e) = write_synced(&tmp, bytes) {
        // a full disk: the half-written file would keep the last free bytes, and a retried save would leave one more each time
        let _ = fs::remove_file(&tmp);
        return Err(e.into());
    }
    // on Windows antivirus or the indexer may hold the target for a moment
    let mut tries = 0;
    loop {
        match fs::rename(&tmp, path) {
            Ok(()) => return Ok(()),
            Err(_) if tries < 4 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(25 * tries));
            }
            Err(e) => {
                let _ = fs::remove_file(&tmp);
                return Err(e.into());
            }
        }
    }
}

fn write_synced(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut f = fs::File::create(path)?;
    #[cfg(test)]
    if tests::DISK_FULL.get() {
        f.write_all(&bytes[..bytes.len() / 2])?;
        return Err(std::io::ErrorKind::StorageFull.into());
    }
    f.write_all(bytes)?;
    f.sync_all()
}

/// Path of the previous-good copy: `library.json` -> `library.json.bak`.
pub fn backup_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".bak");
    path.with_file_name(name)
}

/// Keeps the file about to be replaced as `<name>.bak`, but only if it is readable JSON, so a truncated file never
/// overwrites the last good backup. Best effort: a failed backup never blocks the save. Rate limited per file (see
/// `BACKUP_EVERY`) because copying on every save kept the store lock busy; a missing `.bak` is always made.
fn keep_backup(path: &Path) {
    let bak = backup_path(path);
    let due = |last: Option<&Instant>| last.is_none_or(|t| t.elapsed() >= BACKUP_EVERY) || !bak.exists();
    {
        let g = LAST_BACKUP.lock().unwrap_or_else(PoisonError::into_inner);
        if !due(g.as_ref().and_then(|m| m.get(path))) {
            return;
        }
    }
    let Ok(bytes) = fs::read(path) else { return };
    if serde_json::from_slice::<serde::de::IgnoredAny>(&bytes).is_ok() && fs::write(&bak, &bytes).is_ok() {
        LAST_BACKUP.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(Default::default).insert(path.to_path_buf(), Instant::now());
    }
}

/// A file held for a moment by an antivirus or a backup program is asked for again: most callers start with defaults when it
/// cannot be read and would write those over the real file.
fn read_patient(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut tries = 0;
    loop {
        match fs::read(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound && tries < 5 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(40 * tries));
            }
            r => return r,
        }
    }
}

/// Reads a versioned file. Missing file -> `Ok(None)`. Newer schema -> error (never overwrite it).
pub fn read_json<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, StoreError> {
    let r = read_versioned(path);
    unread(path, Some(matches!(r, Err(StoreError::Io(_) | StoreError::NewerSchema { .. }))));
    r
}

fn read_versioned<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, StoreError> {
    let bytes = match read_patient(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    // The usual case: the right version and shape, read straight into the type. Anything odd (newer schema, damage, a key
    // written twice) takes the way below, which decides what it is.
    #[derive(serde::Deserialize)]
    struct Head {
        #[serde(default, rename = "schemaVersion")]
        schema_version: Value,
    }
    if serde_json::from_slice::<Head>(&bytes).is_ok_and(|h| h.schema_version.as_u64().unwrap_or(1) as u32 <= SCHEMA_VERSION) {
        if let Ok(v) = serde_json::from_slice(&bytes) {
            return Ok(Some(v));
        }
    }
    let v: Value = serde_json::from_slice(&bytes)?;
    let found = v.get("schemaVersion").and_then(Value::as_u64).unwrap_or(1) as u32;
    if found > SCHEMA_VERSION {
        return Err(StoreError::NewerSchema { found, supported: SCHEMA_VERSION });
    }
    Ok(Some(serde_json::from_value(v)?))
}

/// Like `read_json`, but a file that is not valid JSON or the wrong shape is moved aside to `<name>.corrupt-<unix>`
/// and treated as missing, so a damaged file never bricks the launcher. A newer schema is still an error.
/// Returns the data and an optional warning.
pub fn read_json_lenient<T: DeserializeOwned>(path: &Path) -> Result<(Option<T>, Option<String>), StoreError> {
    match read_json::<T>(path) {
        Ok(v) => Ok((v, None)),
        Err(StoreError::Json(e)) => {
            let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
            let mut name = path.file_name().unwrap_or_default().to_os_string();
            name.push(format!(".corrupt-{stamp}"));
            let aside = path.with_file_name(name);
            // keep the damaged file for manual recovery; if it cannot be moved, copy it and drop the original
            if fs::rename(path, &aside).is_err() {
                fs::copy(path, &aside)?;
                fs::remove_file(path)?;
            }
            let bak = backup_path(path);
            if let Ok(Some(v)) = read_json::<T>(&bak) {
                // no room to write it back: go on with the data in memory, the next save writes it. A part of a copy must not stay.
                if fs::copy(&bak, path).is_err() {
                    let _ = fs::remove_file(path);
                }
                return Ok((
                    Some(v),
                    Some(format!(
                        "restored-from-backup: {} was unreadable ({e}); the previous version was restored, the damaged file is kept as {}",
                        path.display(),
                        aside.display()
                    )),
                ));
            }
            Ok((None, Some(format!("reset: {} was unreadable ({e}); moved to {}", path.display(), aside.display()))))
        }
        Err(e) => Err(e),
    }
}

/// [`read_json_lenient`] for files that nothing ever deletes on purpose: a missing file whose backup is there was lost (a restore
/// cut short by a crash or a full disk), so the backup is used instead of starting empty.
pub fn read_json_or_backup<T: DeserializeOwned>(path: &Path) -> Result<(Option<T>, Option<String>), StoreError> {
    let r = read_json_lenient::<T>(path)?;
    if r.0.is_some() || r.1.is_some() {
        return Ok(r);
    }
    match read_json::<T>(&backup_path(path)) {
        Ok(Some(v)) => Ok((Some(v), Some(format!("restored-from-backup: {} was unreadable (missing); the previous version is used", path.display())))),
        Err(e @ StoreError::NewerSchema { .. }) => Err(e),
        _ => Ok(r),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    thread_local! {
        /// Makes this thread's saves fail half way, like a full disk.
        pub(super) static DISK_FULL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    #[derive(Serialize, Deserialize, PartialEq, Debug)]
    struct T {
        a: u32,
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hex-test-{}-{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn roundtrip_and_replace() {
        let d = tmp("persist");
        let p = d.join("x.json");
        assert_eq!(read_json::<T>(&p).unwrap(), None);
        write_json_atomic(&p, &T { a: 1 }).unwrap();
        write_json_atomic(&p, &T { a: 2 }).unwrap();
        assert_eq!(read_json::<T>(&p).unwrap(), Some(T { a: 2 }));
        assert!(fs::read_dir(&d).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().ends_with(".tmp")), "no temp file is left behind");
        fs::write(&p, r#"{"schemaVersion":999,"a":1}"#).unwrap();
        assert!(matches!(read_json::<T>(&p), Err(StoreError::NewerSchema { .. })));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_file_that_could_not_be_read_is_not_overwritten_with_defaults() {
        let d = tmp("unread");
        let p = d.join("x.json");
        let newer = r#"{"schemaVersion":999,"a":7}"#;
        fs::create_dir_all(&d).unwrap();
        fs::write(&p, newer).unwrap();
        assert!(read_json_lenient::<T>(&p).is_err());
        assert!(write_json_atomic(&p, &T { a: 0 }).is_err());
        assert_eq!(fs::read_to_string(&p).unwrap(), newer);
        // readable again, or gone: saving works
        fs::write(&p, r#"{"a":7}"#).unwrap();
        assert!(write_json_atomic(&p, &T { a: 0 }).is_err(), "what is in memory still is not the file");
        assert_eq!(read_json::<T>(&p).unwrap(), Some(T { a: 7 }));
        write_json_atomic(&p, &T { a: 8 }).unwrap();
        fs::write(&p, newer).unwrap();
        assert!(read_json::<T>(&p).is_err());
        fs::remove_file(&p).unwrap();
        write_json_atomic(&p, &T { a: 9 }).unwrap();
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let hold = fs::File::options().read(true).share_mode(0).open(&p).unwrap();
            assert!(read_json_lenient::<T>(&p).is_err());
            drop(hold);
            assert!(write_json_atomic(&p, &T { a: 0 }).is_err());
            assert_eq!(read_json::<T>(&p).unwrap(), Some(T { a: 9 }));
        }
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_failed_save_leaves_no_temp_file() {
        let d = tmp("failed-save");
        let p = d.join("x.json");
        write_json_atomic(&p, &T { a: 1 }).unwrap();
        DISK_FULL.set(true);
        assert!(write_json_atomic(&p, &T { a: 2 }).is_err());
        assert!(write_json_atomic(&p, &T { a: 2 }).is_err());
        DISK_FULL.set(false);
        assert!(fs::read_dir(&d).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().ends_with(".tmp")));
        assert_eq!(read_json::<T>(&p).unwrap(), Some(T { a: 1 }), "the last good file stays");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn only_old_halves_of_our_own_files_are_tidied_away() {
        let d = tmp("tidy");
        fs::create_dir_all(&d).unwrap();
        let long_ago = std::time::SystemTime::now() - Duration::from_secs(7200);
        let put = |name: &str, old: bool| {
            let f = fs::File::create(d.join(name)).unwrap();
            if old {
                f.set_modified(long_ago).unwrap();
            }
        };
        let keep = ["library.json", "library.json.bak", "my.tmp", "a.json.x.1.tmp", ".json.1.2.tmp", "library.json.7.tmp"];
        keep.iter().for_each(|n| put(n, true));
        put("library.json.4711.3.tmp", true);
        put("library.json.4711.4.tmp", false); // somebody may be writing it
        tidy_leftovers(&d);
        let mut left: Vec<_> = fs::read_dir(&d).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()).collect();
        left.sort();
        let mut want: Vec<_> = keep.iter().map(ToString::to_string).chain(["library.json.4711.4.tmp".into()]).collect();
        want.sort();
        assert_eq!(left, want);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_missing_file_comes_back_from_its_backup() {
        let d = tmp("missing");
        let p = d.join("x.json");
        assert_eq!(read_json_or_backup::<T>(&p).unwrap(), (None, None), "a first start is just empty");
        write_json_atomic(&p, &T { a: 1 }).unwrap();
        write_json_atomic(&p, &T { a: 2 }).unwrap();
        fs::remove_file(&p).unwrap();
        let (v, w) = read_json_or_backup::<T>(&p).unwrap();
        assert_eq!(v, Some(T { a: 1 }));
        assert!(w.unwrap().starts_with("restored-from-backup"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn backup_is_not_rewritten_on_every_save() {
        let d = tmp("bakrate");
        let p = d.join("x.json");
        for a in 1..=4 {
            write_json_atomic(&p, &T { a }).unwrap();
        }
        // the first replacement made the copy (a=1); the saves right after left it alone
        assert_eq!(read_json::<T>(&backup_path(&p)).unwrap(), Some(T { a: 1 }));
        assert_eq!(read_json::<T>(&p).unwrap(), Some(T { a: 4 }));
        fs::remove_file(backup_path(&p)).unwrap();
        write_json_atomic(&p, &T { a: 5 }).unwrap();
        assert_eq!(read_json::<T>(&backup_path(&p)).unwrap(), Some(T { a: 4 }));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn damaged_file_is_restored_from_the_previous_good_copy() {
        let d = tmp("backup");
        let p = d.join("x.json");
        write_json_atomic(&p, &T { a: 1 }).unwrap();
        write_json_atomic(&p, &T { a: 2 }).unwrap(); // .bak now holds a=1
        assert_eq!(read_json::<T>(&backup_path(&p)).unwrap(), Some(T { a: 1 }));
        fs::write(&p, b"{\"a\": 3").unwrap(); // truncated
        write_json_atomic_raw_guard(&p);
        let (v, w) = read_json_lenient::<T>(&p).unwrap();
        assert_eq!(v, Some(T { a: 1 }));
        assert!(w.unwrap().starts_with("restored-from-backup"));
        assert_eq!(read_json::<T>(&p).unwrap(), Some(T { a: 1 }), "the file on disk is good again");
        assert!(fs::read_dir(&d).unwrap().any(|e| e.unwrap().file_name().to_string_lossy().contains(".corrupt-")));
        let q = d.join("y.json");
        fs::write(&q, b"nope").unwrap();
        let (v, w) = read_json_lenient::<T>(&q).unwrap();
        assert!(v.is_none() && w.unwrap().starts_with("reset"));
        let _ = fs::remove_dir_all(&d);
    }

    /// A save over a damaged file must not poison the backup.
    fn write_json_atomic_raw_guard(p: &Path) {
        let before = fs::read(backup_path(p)).unwrap();
        keep_backup(p);
        assert_eq!(fs::read(backup_path(p)).unwrap(), before);
    }
}
