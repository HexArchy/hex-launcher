//! Versioned JSON files with atomic replace.

use crate::StoreError;
use neon_core::SCHEMA_VERSION;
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Serialize, Deserialize, PartialEq, Debug)]
    struct T {
        a: u32,
    }

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("neon-test-{}-{}", name, std::process::id()));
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
