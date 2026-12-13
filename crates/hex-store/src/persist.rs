//! Versioned JSON files with atomic replace.

use crate::StoreError;
use hex_core::SCHEMA_VERSION;
use serde::{de::DeserializeOwned, Serialize};
use serde_json::Value;
use std::{fs, io::Write, path::Path};

/// Write `{ "schemaVersion": N, ...fields of value }` atomically (temp file, flush, rename over).
pub fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<(), StoreError> {
    let mut v = serde_json::to_value(value)?;
    if let Value::Object(m) = &mut v {
        m.insert("schemaVersion".into(), SCHEMA_VERSION.into());
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    keep_backup(path);
    // one temp file per writer (two threads saving the same file never share it)
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = path.with_extension(format!("json.{}.{n}.tmp", std::process::id()));
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(&serde_json::to_vec_pretty(&v)?)?;
        f.sync_all()?;
    }
    // antivirus, the indexer or a backup tool often hold the target for a moment on Windows: a few short retries
    let mut tries = 0;
    loop {
        match fs::rename(&tmp, path) {
            Ok(()) => return Ok(()),
            Err(_) if tries < 4 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(25 * tries));
            }
            Err(e) => {
                let _ = fs::remove_file(&tmp);
                return Err(e.into());
            }
        }
    }
}

/// Path of the previous-good copy: `library.json` -> `library.json.bak`.
pub fn backup_path(path: &Path) -> std::path::PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".bak");
    path.with_file_name(name)
}

/// Before a file is replaced, keep the version being replaced as `<name>.bak` - but only when that version is itself readable JSON,
/// so a truncated file can never overwrite the last good backup. Best effort: a failed backup never blocks the save.
fn keep_backup(path: &Path) {
    // A file that is saved often (settings, library while art arrives) is read, parsed and copied at most once per
    // `BACKUP_EVERY`: the copy is a safety net against a damaged file, not a history, and doing it on every save kept the
    // store lock busy. The first save of a file in a run always makes one (as does a missing `.bak`).
    static LAST: std::sync::Mutex<Option<std::collections::HashMap<std::path::PathBuf, std::time::Instant>>> = std::sync::Mutex::new(None);
    let bak = backup_path(path);
    let due = |last: Option<&std::time::Instant>| last.is_none_or(|t| t.elapsed() >= BACKUP_EVERY) || !bak.exists();
    {
        let g = LAST.lock().unwrap_or_else(|e| e.into_inner());
        if !due(g.as_ref().and_then(|m| m.get(path))) {
            return;
        }
    }
    let Ok(bytes) = fs::read(path) else { return };
    if serde_json::from_slice::<serde::de::IgnoredAny>(&bytes).is_ok() && fs::write(&bak, &bytes).is_ok() {
        LAST.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Default::default).insert(path.to_path_buf(), std::time::Instant::now());
    }
}

const BACKUP_EVERY: std::time::Duration = std::time::Duration::from_secs(30);

/// Read a versioned file. Missing file -> `Ok(None)`. Newer schema -> error (never overwrite it).
pub fn read_json<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, StoreError> {
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let v: Value = serde_json::from_slice(&bytes)?;
    let found = v.get("schemaVersion").and_then(Value::as_u64).unwrap_or(1) as u32;
    if found > SCHEMA_VERSION {
        return Err(StoreError::NewerSchema { found, supported: SCHEMA_VERSION });
    }
    Ok(Some(serde_json::from_value(v)?))
}

/// Like `read_json`, but a file that is not valid JSON / not the expected shape is moved aside to
/// `<name>.corrupt-<unix>` and treated as missing, so a damaged file never bricks the launcher.
/// A newer schema is still an error (the file is kept untouched). Returns the data and an optional warning.
pub fn read_json_lenient<T: DeserializeOwned>(path: &Path) -> Result<(Option<T>, Option<String>), StoreError> {
    match read_json::<T>(path) {
        Ok(v) => Ok((v, None)),
        Err(StoreError::Json(e)) => {
            let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            let mut name = path.file_name().unwrap_or_default().to_os_string();
            name.push(format!(".corrupt-{stamp}"));
            let aside = path.with_file_name(name);
            // keep the damaged file for manual recovery; if it cannot be moved, copy it and drop the original so it is not read again
            if fs::rename(path, &aside).is_err() {
                fs::copy(path, &aside)?;
                fs::remove_file(path)?;
            }
            // the previous good version, if there is one
            let bak = backup_path(path);
            if let Ok(Some(v)) = read_json::<T>(&bak) {
                fs::copy(&bak, path)?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Serialize, Deserialize, PartialEq, Debug)]
    struct T {
        a: u32,
    }

    fn tmp(name: &str) -> std::path::PathBuf {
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
    fn backup_is_not_rewritten_on_every_save() {
        let d = tmp("bakrate");
        let p = d.join("x.json");
        for a in 1..=4 {
            write_json_atomic(&p, &T { a }).unwrap();
        }
        // the first replacement made the copy (a=1); the saves right after it left it alone
        assert_eq!(read_json::<T>(&backup_path(&p)).unwrap(), Some(T { a: 1 }));
        assert_eq!(read_json::<T>(&p).unwrap(), Some(T { a: 4 }));
        // a missing copy is made again at the next save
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
        // no backup at all: reset with a warning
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
