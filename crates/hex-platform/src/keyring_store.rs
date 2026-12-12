//! [`SecretStore`] over the `keyring` crate: Secret Service (GNOME Keyring, KWallet 6, KeePassXC) on Linux, the login
//! Keychain on macOS. Service name `hex-launcher`, one entry per key. Values are stored base64 so every back end
//! (some only keep text) round-trips bytes.

use crate::caps::{SecretStore, Support};
use crate::error::{PlatformError, Result};
use crate::secret::{decode, encode};

pub const SERVICE: &str = "hex-launcher";

pub struct KeyringStore {
    pub service: String,
    pub support: Support,
}

impl KeyringStore {
    pub fn new(support: Support) -> Self {
        KeyringStore { service: SERVICE.to_string(), support }
    }

    fn entry(&self, key: &str) -> Result<keyring::Entry> {
        keyring::Entry::new(&self.service, key).map_err(|e| PlatformError::Secret(kind(&e)))
    }
}

/// Error text without any secret material (keyring errors never carry values, but keep it to the kind).
fn kind(e: &keyring::Error) -> String {
    match e {
        keyring::Error::PlatformFailure(_) => "keyring platform failure".into(),
        keyring::Error::NoStorageAccess(_) => "keyring is locked or no Secret Service is running".into(),
        keyring::Error::NoEntry => "no entry".into(),
        keyring::Error::BadEncoding(_) => "bad encoding".into(),
        keyring::Error::TooLong(..) => "value too long".into(),
        keyring::Error::Invalid(..) => "invalid attribute".into(),
        keyring::Error::Ambiguous(_) => "several matching entries".into(),
        _ => "keyring error".into(),
    }
}

impl SecretStore for KeyringStore {
    fn support(&self) -> Support {
        self.support
    }
    fn get(&self, key: &str) -> Result<Option<Vec<u8>>> {
        match self.entry(key)?.get_password() {
            Ok(s) => decode(&s).map(Some),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(PlatformError::Secret(kind(&e))),
        }
    }
    fn set(&self, key: &str, value: &[u8]) -> Result<()> {
        self.entry(key)?.set_password(&encode(value)).map_err(|e| PlatformError::Secret(kind(&e)))
    }
    fn delete(&self, key: &str) -> Result<()> {
        match self.entry(key)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(PlatformError::Secret(kind(&e))),
        }
    }
}
