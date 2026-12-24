//! The paired phones of a profile. The file is sealed by the OS secret store: whoever has it open could steer Hex.
use crate::crypto::{hex, random, Key};
use hex_platform::Sealer;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const MAX: usize = 8;
const FORGET_AFTER: i64 = 90 * 86_400;
/// `seen` is written at most this often.
const SEEN_STEP: i64 = 3600;
const MAX_NAME: usize = 24;

#[derive(Clone, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    key: Key,
    /// Unix seconds.
    pub added: i64,
    pub seen: i64,
    /// May answer a child's question. Off for every phone until a parent says so.
    #[serde(default)]
    pub answers: bool,
}

#[derive(Default, Serialize, Deserialize)]
struct File {
    devices: Vec<Device>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddError {
    Full,
    /// The secret store does not answer or the disk refuses: a phone that would be gone after a restart is not let in.
    NotSaved,
}

pub struct Devices {
    path: PathBuf,
    sealer: Arc<dyn Sealer>,
    list: Vec<Device>,
}

/// Names come from the phone: no control characters, nothing that turns the text around, short.
pub fn clean_name(s: &str) -> String {
    let hidden = |c: char| matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}');
    let s: String = s.chars().filter(|c| !c.is_control() && !hidden(*c)).take(MAX_NAME).collect();
    s.trim().to_string()
}

impl Devices {
    /// A file that cannot be opened (another user, a reset keyring) is an empty list: the phones are paired again.
    pub fn open(path: &Path, sealer: Arc<dyn Sealer>, now: i64) -> Devices {
        let list = std::fs::read(path)
            .ok()
            .and_then(|b| sealer.open(&b).ok())
            .and_then(|b| serde_json::from_slice::<File>(&b).ok())
            .map(|f| f.devices.into_iter().filter(|d| now - d.seen < FORGET_AFTER).take(MAX).collect())
            .unwrap_or_default();
        Devices { path: path.to_path_buf(), sealer, list }
    }

    fn save(&self, list: &[Device]) -> bool {
        let Ok(plain) = serde_json::to_vec(&File { devices: list.to_vec() }) else { return false };
        let Ok(sealed) = self.sealer.seal(&plain) else { return false };
        let tmp = self.path.with_extension("bin.tmp");
        std::fs::write(&tmp, sealed).and_then(|()| std::fs::rename(&tmp, &self.path)).is_ok()
    }

    pub fn list(&self) -> &[Device] {
        &self.list
    }

    pub fn has(&self, id: &str) -> bool {
        self.list.iter().any(|d| d.id == id)
    }

    pub fn key(&self, id: &str, now: i64) -> Option<Key> {
        self.list.iter().find(|d| d.id == id && now - d.seen < FORGET_AFTER).map(|d| d.key)
    }

    pub fn add(&mut self, name: &str, key: Key, now: i64) -> Result<Device, AddError> {
        if self.list.len() >= MAX {
            return Err(AddError::Full);
        }
        let id = hex(&random::<16>().ok_or(AddError::NotSaved)?);
        let d = Device { id, name: clean_name(name), key, added: now, seen: now, answers: false };
        let mut next = self.list.clone();
        next.push(d.clone());
        if !self.save(&next) {
            return Err(AddError::NotSaved);
        }
        self.list = next;
        Ok(d)
    }

    pub fn answers(&self, id: &str) -> bool {
        self.list.iter().any(|d| d.id == id && d.answers)
    }

    /// False: no such phone, or not written, and then nothing has changed.
    pub fn set_answers(&mut self, id: &str, on: bool) -> bool {
        let mut next = self.list.clone();
        let Some(d) = next.iter_mut().find(|d| d.id == id) else { return false };
        d.answers = on;
        let ok = self.save(&next);
        if ok {
            self.list = next;
        }
        ok
    }

    pub fn seen(&mut self, id: &str, now: i64) {
        let Some(d) = self.list.iter_mut().find(|d| d.id == id) else { return };
        if now - d.seen >= SEEN_STEP {
            d.seen = now;
            self.save(&self.list);
        }
    }

    /// Gone from memory in any case. False: the file could not be written, so the phone would be back after a restart.
    pub fn remove(&mut self, id: &str) -> bool {
        let n = self.list.len();
        self.list.retain(|d| d.id != id);
        // an empty or shorter list that cannot be sealed: no file is the safe state
        n == self.list.len() || self.save(&self.list) || std::fs::remove_file(&self.path).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_platform::secret::{KeySealer, MemoryStore};

    #[test]
    fn devices_survive_a_restart_sealed_and_are_forgotten_in_time() {
        let dir = std::env::temp_dir().join(format!("hex-phone-dev-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (path, sealer) = (dir.join("phone.bin"), Arc::new(KeySealer::new(MemoryStore::default())));
        let mut d = Devices::open(&path, sealer.clone(), 1000);
        let a = d.add("iPhone\u{202e}\n", [9; 32], 1000).unwrap();
        assert_eq!(a.name, "iPhone");
        let raw = std::fs::read(&path).unwrap();
        assert!(!raw.windows(6).any(|w| w == b"iPhone"), "sealed");
        let d2 = Devices::open(&path, sealer.clone(), 2000);
        assert_eq!(d2.key(&a.id, 2000), Some([9; 32]));
        assert_eq!(d2.key("nope", 2000), None);
        assert!(Devices::open(&path, sealer.clone(), 1000 + FORGET_AFTER).list().is_empty());
        assert_eq!(d2.key(&a.id, 1000 + FORGET_AFTER), None, "also while running");
        // no phone answers a child by itself; the yes survives a restart, and a file from before it has none
        assert!(!d.answers(&a.id) && !d.set_answers("nope", true));
        assert!(d.set_answers(&a.id, true) && Devices::open(&path, sealer.clone(), 2000).answers(&a.id));
        assert!(!serde_json::from_str::<Device>(&serde_json::to_string(&a).unwrap().replace(",\"answers\":false", "")).unwrap().answers);
        // another user's file
        assert!(Devices::open(&path, Arc::new(KeySealer::new(MemoryStore::default())), 2000).list().is_empty());
        for i in 1..MAX {
            d.add(&format!("p{i}"), [1; 32], 1000).unwrap();
        }
        assert_eq!(d.add("one more", [1; 32], 1000).err(), Some(AddError::Full));
        assert!(d.remove(&a.id));
        assert_eq!(Devices::open(&path, sealer, 2000).key(&a.id, 2000), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
