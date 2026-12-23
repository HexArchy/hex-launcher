//! `<data>\accounts.dat`: all store credentials in one sealed blob. Never plaintext on disk, never logged.
//!
//! The blob is sealed by the platform's [`Sealer`]: Windows DPAPI (entropy `HexLauncher.accounts.v1`, the format of every file
//! written so far), XChaCha20-Poly1305 with a master key from the Secret Service / Keychain on Linux and macOS.
use crate::error::{AccError, Result};
use crate::handover::Handover;
use hex_core::Source;
use hex_platform::Sealer;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const MAGIC: &[u8] = b"HEXACC1\0";

/// What a store gave us. Which fields are used depends on the store (see each module).
#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct Credential {
    pub access_token: Option<String>,
    pub refresh_token: Option<String>,
    /// Unix seconds.
    pub expires_at: Option<i64>,
    pub refresh_expires_at: Option<i64>,
    /// steamid64, Epic account id, GOG user id.
    pub user_id: Option<String>,
    pub display_name: Option<String>,
}

impl std::fmt::Debug for Credential {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Credential")
            .field("access_token", &self.access_token.as_ref().map(|_| "<redacted>"))
            .field("refresh_token", &self.refresh_token.as_ref().map(|_| "<redacted>"))
            .field("expires_at", &self.expires_at)
            .field("user_id", &self.user_id)
            .finish()
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct VaultData {
    stores: BTreeMap<String, Credential>,
    /// Open transfers and linked devices: their keys are as secret as the sign-ins.
    #[serde(skip_serializing_if = "Handover::is_empty")]
    handover: Handover,
}

pub struct Vault {
    path: PathBuf,
    data: VaultData,
    sealer: Arc<dyn Sealer>,
    /// The file could not be opened at start: it is not overwritten.
    unread: bool,
}

impl Vault {
    /// Opens (or starts empty). A file that cannot be decrypted (another Windows user, damaged, a keyring that is still locked) is
    /// moved aside to `accounts.dat.unreadable` and the vault starts empty: the cards just say "sign in". The next start tries
    /// that file again when nobody has signed in since.
    pub fn open(path: &Path) -> Vault {
        Self::open_with(path, hex_platform::Platform::shared().sealer_arc())
    }

    /// Same, with an explicit sealer (tests, other platforms' fakes).
    pub fn open_with(path: &Path, sealer: Arc<dyn Sealer>) -> Vault {
        let aside = path.with_extension("dat.unreadable");
        let mut unread = false;
        let data = match std::fs::read(path) {
            Ok(bytes) => match Self::decode(&*sealer, &bytes) {
                Ok(mut d) => {
                    // only a transfer was written since the keyring was locked, nobody signed in or out
                    if d.stores.is_empty() {
                        if let Some(old) = std::fs::read(&aside).ok().and_then(|b| Self::decode(&*sealer, &b).ok()) {
                            d.stores = old.stores;
                        }
                    }
                    d
                }
                Err(_) => {
                    let _ = std::fs::rename(path, &aside);
                    VaultData::default()
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => match std::fs::read(&aside).ok().and_then(|b| Self::decode(&*sealer, &b).ok()) {
                Some(d) => {
                    let _ = std::fs::rename(&aside, path);
                    d
                }
                None => VaultData::default(),
            },
            // there, but held by another program: signing in to one store must not wipe the others
            Err(_) => {
                unread = true;
                VaultData::default()
            }
        };
        Vault { path: path.to_path_buf(), data, sealer, unread }
    }

    fn decode(sealer: &dyn Sealer, bytes: &[u8]) -> Result<VaultData> {
        let blob = bytes.strip_prefix(MAGIC).ok_or_else(|| AccError::Crypto("bad header".into()))?;
        let plain = sealer.open(blob).map_err(|e| AccError::Crypto(e.to_string()))?;
        serde_json::from_slice(&plain).map_err(|_| AccError::Crypto("bad content".into()))
    }

    pub fn get(&self, s: Source) -> Option<Credential> {
        self.get_key(s.as_str())
    }

    pub fn put(&mut self, s: Source, c: Credential) -> Result<()> {
        self.put_key(s.as_str(), c)
    }

    pub fn remove(&mut self, s: Source) -> Result<()> {
        self.remove_key(s.as_str())
    }

    /// Credentials that belong to no library store (the optional Xbox sign-in for friends): same file, same encryption.
    pub fn get_key(&self, key: &str) -> Option<Credential> {
        self.data.stores.get(key).cloned()
    }

    pub fn put_key(&mut self, key: &str, c: Credential) -> Result<()> {
        self.data.stores.insert(key.to_string(), c);
        self.save()
    }

    pub fn remove_key(&mut self, key: &str) -> Result<()> {
        self.data.stores.remove(key);
        if self.data.stores.is_empty() {
            // signed out everywhere: no old keys may come back at the next start
            let _ = std::fs::remove_file(self.path.with_extension("dat.unreadable"));
        }
        self.save()
    }

    pub fn handover(&self) -> &Handover {
        &self.data.handover
    }

    /// Changes sign-ins and transfers in one write: after a crash either both are there or neither. A failed write changes nothing.
    pub fn transact<R>(&mut self, f: impl FnOnce(&mut BTreeMap<String, Credential>, &mut Handover) -> R) -> Result<R> {
        let before = self.data.clone();
        let r = f(&mut self.data.stores, &mut self.data.handover);
        self.save().inspect_err(|_| self.data = before)?;
        Ok(r)
    }

    fn save(&self) -> Result<()> {
        if self.data.stores.is_empty() && self.data.handover.is_empty() {
            return match std::fs::remove_file(&self.path) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(AccError::Io(e.kind().to_string())),
            };
        }
        if self.unread && self.path.exists() {
            return Err(AccError::Io("accounts.dat could not be read at start".into()));
        }
        let plain = serde_json::to_vec(&self.data).map_err(|e| AccError::Io(e.to_string()))?;
        let mut out = MAGIC.to_vec();
        out.extend(self.sealer.seal(&plain).map_err(|e| AccError::Crypto(e.to_string()))?);
        write_atomic(&self.path, &out)
    }
}

pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let io = |e: std::io::Error| AccError::Io(e.kind().to_string());
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(io)?;
    }
    let tmp = path.with_extension("tmp");
    // never through a link that somebody left under this name in a shared folder
    let _ = std::fs::remove_file(&tmp);
    let mut f = std::fs::File::create_new(&tmp).map_err(io)?;
    f.write_all(bytes).map_err(io)?;
    f.sync_all().map_err(io)?;
    drop(f);
    std::fs::rename(&tmp, path).map_err(io)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_platform::secret::{KeySealer, MemoryStore};

    /// A sealer that works on every OS: the Linux / macOS scheme over an in-memory key store.
    fn sealer() -> Arc<dyn Sealer> {
        Arc::new(KeySealer::new(Arc::new(MemoryStore::default())))
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hex-acc-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Linux: Hex starts with the desktop, before the keyring is unlocked.
    #[test]
    fn sign_ins_come_back_when_the_keyring_was_locked_at_start() {
        let d = tmp("locked");
        let p = d.join("accounts.dat");
        let (real, locked) = (sealer(), sealer());
        let cred = |t: &str| Credential { access_token: Some(t.into()), ..Default::default() };
        Vault::open_with(&p, real.clone()).put(Source::Epic, cred("a")).unwrap();
        assert!(Vault::open_with(&p, locked.clone()).get(Source::Epic).is_none());
        assert!(Vault::open_with(&p, locked.clone()).get(Source::Epic).is_none());
        let mut v = Vault::open_with(&p, real.clone());
        assert_eq!(v.get(Source::Epic).and_then(|c| c.access_token).as_deref(), Some("a"));
        assert!(p.exists());
        // a transfer that was started between two starts hides nothing
        let mut w = Vault::open_with(&p, locked.clone());
        w.transact(|_, h| h.todo.push(Default::default())).unwrap();
        drop(w);
        std::fs::remove_file(&p).unwrap();
        let mut w = Vault { path: p.clone(), data: VaultData::default(), sealer: real.clone(), unread: false };
        w.transact(|_, h| h.todo.push(Default::default())).unwrap();
        v = Vault::open_with(&p, real.clone());
        assert!(v.get(Source::Epic).is_some() && v.handover().todo.len() == 1);
        v.transact(|_, h| *h = Handover::default()).unwrap();
        // signed out while it was locked: stays signed out
        drop(v);
        Vault::open_with(&p, locked).remove(Source::Epic).unwrap();
        v = Vault::open_with(&p, real);
        assert!(v.get(Source::Epic).is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(windows)]
    #[test]
    fn a_vault_that_could_not_be_opened_is_not_overwritten() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = tmp("held");
        let p = d.join("accounts.dat");
        let sealer = sealer();
        Vault::open_with(&p, sealer.clone()).put(Source::Epic, Credential::default()).unwrap();
        let hold = std::fs::File::options().read(true).share_mode(0).open(&p).unwrap();
        let mut v = Vault::open_with(&p, sealer.clone());
        drop(hold);
        assert!(v.put(Source::Steam, Credential::default()).is_err());
        assert!(Vault::open_with(&p, sealer).get(Source::Epic).is_some());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn accounts_dat_is_not_plaintext_and_roundtrips() {
        let d = tmp("vault");
        let p = d.join("accounts.dat");
        let sealer = sealer();
        let mut v = Vault::open_with(&p, sealer.clone());
        v.put(
            Source::Epic,
            Credential {
                access_token: Some("ACCESS-TOKEN-AAAA1111".into()),
                refresh_token: Some("REFRESH-TOKEN-BBBB2222".into()),
                user_id: Some("acct-9f8e7d".into()),
                display_name: Some("PlayerOne".into()),
                ..Default::default()
            },
        )
        .unwrap();
        let raw = std::fs::read(&p).unwrap();
        let text = String::from_utf8_lossy(&raw).into_owned();
        for needle in ["ACCESS-TOKEN-AAAA1111", "REFRESH-TOKEN-BBBB2222", "acct-9f8e7d", "PlayerOne", "epic", "accessToken"] {
            assert!(!text.contains(needle), "plaintext leak: {needle}");
        }
        assert!(raw.starts_with(MAGIC));
        // reopen: decrypts
        let v2 = Vault::open_with(&p, sealer);
        assert_eq!(v2.get(Source::Epic).unwrap().refresh_token.as_deref(), Some("REFRESH-TOKEN-BBBB2222"));
        assert!(v2.get(Source::Gog).is_none());
        // Debug never prints tokens
        assert!(!format!("{:?}", v2.get(Source::Epic).unwrap()).contains("TOKEN"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn unreadable_file_is_moved_aside_and_empty_vault_removes_file() {
        let d = tmp("vault2");
        let p = d.join("accounts.dat");
        std::fs::write(&p, b"HEXACC1\0garbage").unwrap();
        let mut v = Vault::open_with(&p, sealer());
        assert!(v.get(Source::Steam).is_none());
        assert!(!p.exists() && d.join("accounts.dat.unreadable").exists());
        v.put(Source::Steam, Credential { access_token: Some("t".into()), ..Default::default() }).unwrap();
        assert!(p.exists());
        v.remove(Source::Steam).unwrap();
        assert!(!p.exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}

/// Windows: an `accounts.dat` written before the platform layer opens unchanged, and the other way round (no migration).
#[cfg(all(test, windows))]
mod dpapi_compat {
    use super::*;
    use hex_platform::windows::Dpapi;

    #[test]
    fn dpapi_sealer_reads_files_of_the_old_vault_and_writes_what_it_reads() {
        let d = std::env::temp_dir().join(format!("hex-acc-compat-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let file = d.join("accounts.dat");
        // 1. a file as hex-accounts wrote it before (HEXACC1\0 + CryptProtectData with entropy HexLauncher.accounts.v1)
        let mut v = Vault::open_with(&file, Arc::new(Dpapi::accounts()));
        v.put(Source::Steam, Credential { access_token: Some("tok-123".into()), user_id: Some("7656".into()), ..Default::default() }).unwrap();
        let bytes = std::fs::read(&file).unwrap();
        let blob = bytes.strip_prefix(MAGIC).expect("vault header");
        let plain = String::from_utf8(Dpapi::accounts().open(blob).expect("same entropy")).unwrap();
        assert!(plain.contains("tok-123") && plain.contains("steam"), "{plain}");
        // 2. a blob sealed by the adapter is what the vault reads (the default sealer on Windows is exactly this one)
        let mut ours = MAGIC.to_vec();
        ours.extend(Dpapi::accounts().seal(br#"{"stores":{"epic":{"accessToken":"e-1"}}}"#).unwrap());
        std::fs::write(&file, ours).unwrap();
        let v = Vault::open(&file);
        assert_eq!(v.get(Source::Epic).unwrap().access_token.as_deref(), Some("e-1"));
        // 3. a different purpose is a different key
        assert!(Dpapi::secrets().open(blob).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
