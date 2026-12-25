//! Disk cache under `<data>/shop/`: one JSON file per key, atomic writes, corrupt file = miss.

use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub const TTL_PRICE: i64 = 6 * 3600;
pub const TTL_FREE: i64 = 3600;
pub const TTL_RATES: i64 = 12 * 3600;
pub const TTL_PLATI: i64 = 2 * 3600;
pub const TTL_META: i64 = 30 * 86400;

const SCHEMA: u32 = 1;

#[derive(Debug, Clone)]
pub struct Cached<T> {
    pub value: Option<T>,
    pub fetched_at: i64,
    pub stale: bool,
}

impl<T> Cached<T> {
    pub fn none() -> Self {
        Cached { value: None, fetched_at: 0, stale: true }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Envelope<T> {
    schema_version: u32,
    fetched_at: i64,
    value: T,
}

#[derive(Debug, Clone)]
pub struct Cache {
    pub root: PathBuf,
}

static TMP: AtomicU64 = AtomicU64::new(0);

/// FNV-1a 64 as 16 hex digits (file names for free-text keys).
pub fn hash_key(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

impl Cache {
    pub fn new(root: impl Into<PathBuf>) -> Cache {
        Cache { root: root.into() }
    }

    fn path(&self, key: &str) -> PathBuf {
        let clean: String = key.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '/') { c } else { '_' }).collect();
        let mut p = self.root.clone();
        for part in clean.split('/').filter(|s| !s.is_empty() && *s != "." && *s != "..") {
            p.push(part);
        }
        p.set_extension("json");
        p
    }

    pub fn get<T: DeserializeOwned>(&self, key: &str, ttl: i64, now: i64) -> Cached<T> {
        let Ok(bytes) = fs::read(self.path(key)) else { return Cached::none() };
        match serde_json::from_slice::<Envelope<T>>(&bytes) {
            Ok(e) if e.schema_version <= SCHEMA => {
                Cached { stale: hex_core::age_secs(now, e.fetched_at) > ttl, fetched_at: e.fetched_at, value: Some(e.value) }
            }
            _ => Cached::none(),
        }
    }

    pub fn put<T: Serialize>(&self, key: &str, value: &T, now: i64) {
        let _ = self.try_put(key, value, now);
    }

    /// Not forced onto the disk (3 ms a file, and a page writes many): what a power cut leaves unfinished reads as a miss.
    fn try_put<T: Serialize>(&self, key: &str, value: &T, now: i64) -> std::io::Result<()> {
        let path = self.path(key);
        if let Some(d) = path.parent() {
            fs::create_dir_all(d)?;
        }
        let bytes = serde_json::to_vec(&Envelope { schema_version: SCHEMA, fetched_at: now, value }).map_err(std::io::Error::other)?;
        let tmp = path.with_extension(format!("tmp{}-{}", std::process::id(), TMP.fetch_add(1, Ordering::Relaxed)));
        {
            let mut f = fs::File::create(&tmp)?;
            f.write_all(&bytes)?;
        }
        fs::rename(&tmp, &path).inspect_err(|_| {
            let _ = fs::remove_file(&tmp);
        })
    }

    /// Keep the newest `max` files of a cache directory (`search`), those of the folders in it (`rel/<country>/<language>`) together.
    pub fn prune(&self, dir: &str, max: usize) {
        let mut files: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
        let mut dirs = vec![self.root.join(dir)];
        while let Some(rd) = dirs.pop().map(fs::read_dir) {
            for e in rd.into_iter().flatten().flatten() {
                // of the entry itself: a link is not followed
                match e.metadata() {
                    Ok(m) if m.is_dir() => dirs.push(e.path()),
                    Ok(m) => files.extend(m.modified().ok().map(|t| (t, e.path()))),
                    Err(_) => {}
                }
            }
        }
        if files.len() <= max {
            return;
        }
        files.sort_by_key(|f| std::cmp::Reverse(f.0));
        for (_, p) in files.into_iter().skip(max) {
            let _ = fs::remove_file(p);
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
}

#[cfg(test)]
pub fn temp_cache(name: &str) -> Cache {
    use std::sync::atomic::AtomicU32;
    static N: AtomicU32 = AtomicU32::new(0);
    let d = std::env::temp_dir().join(format!("hex-shop-{name}-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let _ = fs::remove_dir_all(&d);
    Cache::new(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_ttl_stale() {
        let c = temp_cache("cache");
        assert!(c.get::<Vec<u32>>("a/b", 100, 1000).value.is_none());
        c.put("a/b", &vec![1u32, 2], 1000);
        let g = c.get::<Vec<u32>>("a/b", 100, 1050);
        assert_eq!(g.value, Some(vec![1, 2]));
        assert!(!g.stale && g.fetched_at == 1000);
        assert!(c.get::<Vec<u32>>("a/b", 100, 1101).stale);
        // written while the clock was ahead: the entry is from the future, so it is stale, not fresh for years
        c.put("a/c", &vec![3u32], 5_000_000);
        assert!(c.get::<Vec<u32>>("a/c", 100, 1000).stale);
        let _ = fs::remove_dir_all(&c.root);
    }

    #[test]
    fn corrupt_file_is_a_miss_and_keys_cannot_escape() {
        let c = temp_cache("cache2");
        c.put("x", &1u32, 1);
        fs::write(c.path("x"), b"{nope").unwrap();
        assert!(c.get::<u32>("x", 10, 2).value.is_none());
        let p = c.path("../../etc/passwd");
        assert!(p.starts_with(&c.root), "{p:?}");
        c.put("../../evil", &1u32, 1);
        assert!(c.path("../../evil").exists());
        let _ = fs::remove_dir_all(&c.root);
    }

    /// An entry written in the minute `i` of an hour ago.
    fn put_at(c: &Cache, key: &str, i: u32) {
        c.put(key, &i, 1);
        let at = std::time::SystemTime::now() - std::time::Duration::from_secs(3600 - u64::from(i) * 60);
        fs::File::options().write(true).open(c.path(key)).unwrap().set_modified(at).unwrap();
    }

    #[test]
    fn prune_keeps_newest() {
        let c = temp_cache("cache3");
        for i in 0..5 {
            put_at(&c, &format!("search/{i}"), i);
        }
        c.prune("search", 2);
        assert_eq!(fs::read_dir(c.root.join("search")).unwrap().count(), 2);
        let _ = fs::remove_dir_all(&c.root);
    }

    #[test]
    fn prune_counts_the_folders_below_together() {
        let c = temp_cache("cache4");
        for i in 0..6 {
            put_at(&c, &format!("rel/{}/english/{i}", if i % 2 == 0 { "ru" } else { "kz" }), i);
        }
        c.put("related/1", &1, 1);
        c.prune("rel", 3);
        let left: Vec<bool> = (0..6).map(|i| c.path(&format!("rel/{}/english/{i}", if i % 2 == 0 { "ru" } else { "kz" })).exists()).collect();
        assert_eq!(left, [false, false, false, true, true, true]);
        assert!(c.path("related/1").exists());
        c.prune("nothing-here", 0);
        let _ = fs::remove_dir_all(&c.root);
    }

    #[test]
    fn hash_is_stable() {
        assert_eq!(hash_key("ru|elden"), hash_key("ru|elden"));
        assert_ne!(hash_key("ru|elden"), hash_key("us|elden"));
        assert_eq!(hash_key("").len(), 16);
    }
}
