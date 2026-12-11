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
    let tmp = path.with_extension("json.tmp");
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(&serde_json::to_vec_pretty(&v)?)?;
        f.sync_all()?;
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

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
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let mut name = path.file_name().unwrap_or_default().to_os_string();
            name.push(format!(".corrupt-{stamp}"));
            let aside = path.with_file_name(name);
            fs::rename(path, &aside)?;
            Ok((None, Some(format!("{} was unreadable ({e}); moved to {}", path.display(), aside.display()))))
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
        assert!(!p.with_extension("json.tmp").exists());
        fs::write(&p, r#"{"schemaVersion":999,"a":1}"#).unwrap();
        assert!(matches!(read_json::<T>(&p), Err(StoreError::NewerSchema { .. })));
        let _ = fs::remove_dir_all(&d);
    }
}
