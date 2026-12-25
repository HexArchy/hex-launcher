//! Per-addon key-value storage with quotas. One JSON file per addon under `<addons>/.data/`; an addon sees only its own.

use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const MAX_KEYS: usize = 128;
pub const MAX_KEY_LEN: usize = 64;
pub const MAX_VALUE_BYTES: usize = 32 * 1024;
pub const MAX_TOTAL_BYTES: usize = 256 * 1024;
/// The copy beside the file is made again at most this often.
const COPY_EVERY: Duration = Duration::from_secs(60);

/// `x.json` -> `x.json.bak`.
pub(crate) fn copy_of(file: &Path) -> PathBuf {
    file.with_extension("json.bak")
}

/// [`std::fs::read`] that asks again while a virus scanner or a backup program holds the file: that is not damage.
pub(crate) fn read_patient(file: &Path) -> std::io::Result<Vec<u8>> {
    let mut tries = 0;
    loop {
        match std::fs::read(file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound && tries < 5 => tries += 1,
            r => return r,
        }
        std::thread::sleep(Duration::from_millis(20 << tries));
    }
}

/// Written beside its place, flushed, and moved there: a power cut or a full disk leaves the old file or the new one, never half of one.
pub(crate) fn write_whole(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let tmp = file.with_extension("tmp");
    let written = std::fs::File::create(&tmp).and_then(|mut f| f.write_all(bytes).and_then(|()| f.sync_all()));
    let mut tries = 0;
    let done = written.and_then(|()| loop {
        match std::fs::rename(&tmp, file) {
            Err(_) if tries < 4 => tries += 1,
            r => return r,
        }
        std::thread::sleep(Duration::from_millis(20 << tries));
    });
    done.inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageError {
    BadKey,
    TooLarge,
    Quota,
    Io(String),
}

impl std::fmt::Display for StorageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StorageError::BadKey => f.write_str("keys are 1 to 64 characters of a-z A-Z 0-9 . _ : -"),
            StorageError::TooLarge => write!(f, "a value may be at most {} KB", MAX_VALUE_BYTES / 1024),
            StorageError::Quota => write!(f, "storage is full ({} keys or {} KB)", MAX_KEYS, MAX_TOTAL_BYTES / 1024),
            StorageError::Io(e) => write!(f, "storage error: {e}"),
        }
    }
}

#[derive(Debug)]
pub struct Storage {
    path: Option<PathBuf>,
    map: Map<String, Value>,
    bytes: usize,
    /// The file is there but could not be read (locked by another program): what is in it must not be written over.
    unread: bool,
    /// When the file was last copied beside itself.
    copied: Option<Instant>,
}

fn valid_key(k: &str) -> bool {
    !k.is_empty() && k.len() <= MAX_KEY_LEN && k.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b':' | b'-'))
}

fn size_of(k: &str, v: &Value) -> usize {
    k.len() + v.to_string().len()
}

impl Storage {
    /// In memory only (tests).
    pub fn memory() -> Storage {
        Storage { path: None, map: Map::new(), bytes: 0, unread: false, copied: None }
    }

    /// Reads the file. In the place of a damaged one comes the copy of an earlier state, else an empty store; the damaged one is kept as
    /// `<name>.corrupt`. A missing file is an empty store: nothing but an uninstall deletes it.
    pub fn open(path: &Path) -> Storage {
        let parse = |b: &[u8]| serde_json::from_slice::<Map<String, Value>>(b).ok();
        let (map, unread) = match read_patient(path) {
            Ok(b) => match parse(&b) {
                Some(m) => (m, false),
                None => {
                    let _ = std::fs::copy(path, path.with_extension("json.corrupt"));
                    (std::fs::read(copy_of(path)).ok().and_then(|b| parse(&b)).unwrap_or_default(), false)
                }
            },
            Err(e) => (Map::new(), e.kind() != std::io::ErrorKind::NotFound),
        };
        let map: Map<String, Value> = map.into_iter().filter(|(k, _)| valid_key(k)).take(MAX_KEYS).collect();
        let bytes = map.iter().map(|(k, v)| size_of(k, v)).sum();
        Storage { path: Some(path.to_path_buf()), map, bytes, unread, copied: None }
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.map.get(key)
    }

    pub fn keys(&self) -> Vec<String> {
        self.map.keys().cloned().collect()
    }

    pub fn used(&self) -> usize {
        self.bytes
    }

    pub fn set(&mut self, key: &str, value: Value) -> Result<(), StorageError> {
        if !valid_key(key) {
            return Err(StorageError::BadKey);
        }
        let value_len = value.to_string().len();
        if value_len > MAX_VALUE_BYTES {
            return Err(StorageError::TooLarge);
        }
        let new = key.len() + value_len;
        let old = self.map.get(key).map(|v| size_of(key, v));
        if old.is_none() && self.map.len() >= MAX_KEYS {
            return Err(StorageError::Quota);
        }
        if self.bytes - old.unwrap_or(0) + new > MAX_TOTAL_BYTES {
            return Err(StorageError::Quota);
        }
        let before = (self.map.insert(key.to_string(), value), self.bytes);
        self.bytes = self.bytes - old.unwrap_or(0) + new;
        // what the addon is told was not kept is not there either
        self.save().inspect_err(|_| {
            match before.0 {
                Some(v) => self.map.insert(key.to_string(), v),
                None => self.map.remove(key),
            };
            self.bytes = before.1;
        })
    }

    pub fn remove(&mut self, key: &str) -> Result<bool, StorageError> {
        match self.map.remove(key) {
            Some(v) => {
                let size = size_of(key, &v);
                self.bytes = self.bytes.saturating_sub(size);
                if let Err(e) = self.save() {
                    self.map.insert(key.to_string(), v);
                    self.bytes += size;
                    return Err(e);
                }
                Ok(true)
            }
            None => Ok(false),
        }
    }

    fn save(&mut self) -> Result<(), StorageError> {
        let Some(p) = &self.path else { return Ok(()) };
        if self.unread {
            return Err(StorageError::Io("the file could not be read, so it is not written over".into()));
        }
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).map_err(|e| StorageError::Io(e.to_string()))?;
        }
        if self.copied.is_none_or(|t| t.elapsed() >= COPY_EVERY) {
            // a damaged file must not take the place of a good copy
            if std::fs::read(p).is_ok_and(|b| serde_json::from_slice::<Map<String, Value>>(&b).is_ok()) {
                let _ = std::fs::copy(p, copy_of(p));
            }
            self.copied = Some(Instant::now());
        }
        write_whole(p, Value::Object(self.map.clone()).to_string().as_bytes()).map_err(|e| StorageError::Io(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn set_get_remove() {
        let mut s = Storage::memory();
        s.set("a", json!({"x": [1, 2]})).unwrap();
        assert_eq!(s.get("a"), Some(&json!({"x": [1, 2]})));
        assert_eq!(s.keys(), vec!["a"]);
        assert!(s.remove("a").unwrap());
        assert!(!s.remove("a").unwrap());
        assert_eq!(s.used(), 0);
    }

    #[test]
    fn keys_are_checked() {
        let mut s = Storage::memory();
        for k in ["", "a b", "a/b", "..\\x", "é", &"k".repeat(65)] {
            assert_eq!(s.set(k, json!(1)), Err(StorageError::BadKey), "{k}");
        }
        assert!(s.set("a.b_c:d-e", json!(1)).is_ok());
    }

    #[test]
    fn quotas() {
        let mut s = Storage::memory();
        assert_eq!(s.set("big", json!("x".repeat(MAX_VALUE_BYTES + 1))), Err(StorageError::TooLarge));
        for i in 0..MAX_KEYS {
            s.set(&format!("k{i}"), json!(i)).unwrap();
        }
        assert_eq!(s.set("one-more", json!(1)), Err(StorageError::Quota));
        s.set("k0", json!("replace is fine")).unwrap();

        let mut t = Storage::memory();
        for i in 0..8 {
            t.set(&format!("b{i}"), json!("y".repeat(MAX_VALUE_BYTES - 100))).unwrap();
        }
        assert_eq!(t.set("b9", json!("y".repeat(MAX_VALUE_BYTES - 100))), Err(StorageError::Quota));
        // overwriting with a smaller value frees room
        t.set("b0", json!("z")).unwrap();
        assert!(t.set("b9", json!("y".repeat(MAX_VALUE_BYTES - 100))).is_ok());
    }

    #[test]
    fn persists_and_survives_garbage() {
        let dir = std::env::temp_dir().join(format!("hexaddon-st-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let p = dir.join("x.json");
        let mut s = Storage::open(&p);
        s.set("a", json!(1)).unwrap();
        let s2 = Storage::open(&p);
        assert_eq!(s2.get("a"), Some(&json!(1)));
        std::fs::write(&p, "{not json").unwrap();
        assert!(Storage::open(&p).keys().is_empty());
        assert_eq!(std::fs::read_to_string(dir.join("x.json.corrupt")).unwrap(), "{not json");
        // a damaged file with a copy of an earlier state
        std::fs::remove_file(&p).unwrap();
        for v in 1..4 {
            Storage::open(&p).set("a", json!(v)).unwrap();
        }
        std::fs::write(&p, "").unwrap();
        let mut s = Storage::open(&p);
        assert_eq!(s.get("a"), Some(&json!(2)));
        s.set("b", json!(1)).unwrap();
        std::fs::write(&p, "").unwrap();
        assert_eq!(Storage::open(&p).get("a"), Some(&json!(2)), "the damaged file did not replace the copy");
        // what could not be written is not there
        std::fs::remove_file(&p).unwrap();
        std::fs::create_dir(&p).unwrap();
        assert!(s.set("c", json!("x")).is_err() && s.set("a", json!(9)).is_err() && s.remove("a").is_err());
        assert_eq!((s.keys(), s.get("a"), s.used()), (vec!["a".to_string(), "b".into()], Some(&json!(2)), 4));
        assert!(!p.with_extension("tmp").exists());
        // a folder in its place: there, but not readable, like a locked file
        let q = dir.join("y.json");
        std::fs::create_dir(&q).unwrap();
        let mut s = Storage::open(&q);
        std::fs::remove_dir(&q).unwrap();
        std::fs::write(&q, r#"{"a":1}"#).unwrap();
        assert!(s.set("b", json!(2)).is_err());
        assert_eq!(Storage::open(&q).get("a"), Some(&json!(1)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
