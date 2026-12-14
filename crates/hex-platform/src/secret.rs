//! Sealing for Linux and macOS, plus an in-memory store for tests.
//!
//! [`KeySealer`] keeps one random 256-bit master key in the OS [`SecretStore`] (Secret Service / Keychain) and seals
//! blobs with XChaCha20-Poly1305: `b"HXS1" | nonce(24) | ciphertext+tag`. The blob on disk is useless without the
//! user's unlocked keyring, which is what DPAPI gives on Windows. The master key is created on the first `seal`.

use crate::caps::{Sealer, SecretStore, Support};
use crate::error::{PlatformError, Result};
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use std::collections::BTreeMap;
use std::sync::Mutex;

const MAGIC: &[u8; 4] = b"HXS1";
const NONCE: usize = 24;
/// Name of the master key inside the store.
pub const MASTER_KEY: &str = "master-key.v1";

fn secret_err(what: &str) -> PlatformError {
    PlatformError::Secret(what.to_string())
}

fn random<const N: usize>() -> Result<[u8; N]> {
    let mut b = [0u8; N];
    getrandom::getrandom(&mut b).map_err(|_| secret_err("no system randomness"))?;
    Ok(b)
}

pub struct KeySealer<S: SecretStore> {
    store: S,
    /// Different purposes (accounts, friends) use different master keys.
    key_name: String,
    cache: Mutex<Option<[u8; 32]>>,
}

impl<S: SecretStore> KeySealer<S> {
    pub fn new(store: S) -> Self {
        Self::with_key_name(store, MASTER_KEY)
    }

    pub fn with_key_name(store: S, key_name: &str) -> Self {
        KeySealer { store, key_name: key_name.to_string(), cache: Mutex::new(None) }
    }

    fn key(&self, create: bool) -> Result<[u8; 32]> {
        let mut cache = self.cache.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(k) = *cache {
            return Ok(k);
        }
        let k = match self.store.get(&self.key_name)? {
            Some(v) => <[u8; 32]>::try_from(v.as_slice()).map_err(|_| secret_err("master key has a wrong length"))?,
            None if create => {
                let k = random::<32>()?;
                self.store.set(&self.key_name, &k)?;
                k
            }
            None => return Err(secret_err("no master key (sealed on another machine or the keyring was reset)")),
        };
        *cache = Some(k);
        Ok(k)
    }
}

impl<S: SecretStore> Sealer for KeySealer<S> {
    fn support(&self) -> Support {
        self.store.support()
    }

    fn seal(&self, plain: &[u8]) -> Result<Vec<u8>> {
        let key = self.key(true)?;
        let nonce = random::<NONCE>()?;
        let ct = XChaCha20Poly1305::new((&key).into()).encrypt(XNonce::from_slice(&nonce), plain).map_err(|_| secret_err("encryption failed"))?;
        let mut out = Vec::with_capacity(4 + NONCE + ct.len());
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&nonce);
        out.extend(ct);
        Ok(out)
    }

    fn open(&self, sealed: &[u8]) -> Result<Vec<u8>> {
        let body = sealed.strip_prefix(MAGIC.as_slice()).ok_or_else(|| secret_err("bad header"))?;
        if body.len() < NONCE + 16 {
            return Err(secret_err("truncated"));
        }
        let key = self.key(false)?;
        let (nonce, ct) = body.split_at(NONCE);
        XChaCha20Poly1305::new((&key).into())
            .decrypt(XNonce::from_slice(nonce), ct)
            .map_err(|_| secret_err("cannot decrypt (other user, other machine or damaged)"))
    }
}

/// Process-local secret store: for tests and for `HEX_DATA` sandboxes. Not persistent.
#[derive(Default)]
pub struct MemoryStore {
    map: Mutex<BTreeMap<String, Vec<u8>>>,
}

impl SecretStore for MemoryStore {
    fn get(&self, key: &str) -> Result<Option<Vec<u8>>> {
        Ok(self.map.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(key).cloned())
    }
    fn set(&self, key: &str, value: &[u8]) -> Result<()> {
        self.map.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(key.to_string(), value.to_vec());
        Ok(())
    }
    fn delete(&self, key: &str) -> Result<()> {
        self.map.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(key);
        Ok(())
    }
}

impl<T: SecretStore + ?Sized> SecretStore for std::sync::Arc<T> {
    fn support(&self) -> Support {
        (**self).support()
    }
    fn get(&self, key: &str) -> Result<Option<Vec<u8>>> {
        (**self).get(key)
    }
    fn set(&self, key: &str, value: &[u8]) -> Result<()> {
        (**self).set(key, value)
    }
    fn delete(&self, key: &str) -> Result<()> {
        (**self).delete(key)
    }
}

/// Keyring entries hold text on some back ends; secrets are stored base64 there.
#[allow(dead_code)]
pub(crate) fn encode(v: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(v)
}

#[allow(dead_code)]
pub(crate) fn decode(s: &str) -> Result<Vec<u8>> {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.decode(s.trim()).map_err(|_| secret_err("stored secret is not base64"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn roundtrip_is_not_plaintext_and_key_is_created_once() {
        let store = Arc::new(MemoryStore::default());
        let s = KeySealer::new(store.clone());
        let plain = b"{\"stores\":{\"steam\":\"token\"}}";
        let a = s.seal(plain).unwrap();
        let b = s.seal(plain).unwrap();
        assert_ne!(a, b, "fresh nonce every time");
        assert!(!a.windows(5).any(|w| w == b"token"));
        assert_eq!(s.open(&a).unwrap(), plain);
        let key = store.get(MASTER_KEY).unwrap().unwrap();
        assert_eq!(key.len(), 32);
        // a second sealer over the same store (next app start) opens old blobs
        assert_eq!(KeySealer::new(store.clone()).open(&b).unwrap(), plain);
    }

    #[test]
    fn tampering_wrong_key_and_missing_key_fail_cleanly() {
        let s = KeySealer::new(MemoryStore::default());
        let mut blob = s.seal(b"secret").unwrap();
        let last = blob.len() - 1;
        blob[last] ^= 1;
        assert!(matches!(s.open(&blob), Err(PlatformError::Secret(_))));
        let other = KeySealer::new(MemoryStore::default());
        let good = s.seal(b"secret").unwrap();
        assert!(other.open(&good).is_err(), "no master key in the other store");
        other.seal(b"x").unwrap();
        assert!(other.open(&good).is_err(), "different master key");
        assert!(s.open(b"HXS1short").is_err());
        assert!(s.open(b"nope").is_err());
    }

    #[test]
    fn base64_helpers_roundtrip() {
        let v = vec![0u8, 1, 2, 250, 255];
        assert_eq!(decode(&encode(&v)).unwrap(), v);
        assert!(decode("%%%").is_err());
    }
}
