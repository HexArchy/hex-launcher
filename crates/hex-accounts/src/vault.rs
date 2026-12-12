//! `<data>\accounts.dat`: all store credentials in one DPAPI-encrypted blob. Never plaintext on disk, never logged.
use crate::dpapi;
use crate::error::{AccError, Result};
use hex_core::Source;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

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

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct VaultData {
    stores: BTreeMap<String, Credential>,
}

pub struct Vault {
    path: PathBuf,
    data: VaultData,
}

impl Vault {
    /// Opens (or starts empty). A file that cannot be decrypted (another Windows user, damaged) is moved aside
    /// to `accounts.dat.unreadable` and the vault starts empty: the cards just say "sign in".
    pub fn open(path: &Path) -> Vault {
        let data = match std::fs::read(path) {
            Ok(bytes) => match Self::decode(&bytes) {
                Ok(d) => d,
                Err(_) => {
                    let _ = std::fs::rename(path, path.with_extension("dat.unreadable"));
                    VaultData::default()
                }
            },
            Err(_) => VaultData::default(),
        };
        Vault { path: path.to_path_buf(), data }
    }

    fn decode(bytes: &[u8]) -> Result<VaultData> {
        let blob = bytes.strip_prefix(MAGIC).ok_or_else(|| AccError::Crypto("bad header".into()))?;
        let plain = dpapi::unprotect(blob)?;
        serde_json::from_slice(&plain).map_err(|_| AccError::Crypto("bad content".into()))
    }

    pub fn get(&self, s: Source) -> Option<Credential> {
        self.data.stores.get(s.as_str()).cloned()
    }

    pub fn put(&mut self, s: Source, c: Credential) -> Result<()> {
        self.data.stores.insert(s.as_str().to_string(), c);
        self.save()
    }

    pub fn remove(&mut self, s: Source) -> Result<()> {
        self.data.stores.remove(s.as_str());
        self.save()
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
        self.save()
    }

    fn save(&self) -> Result<()> {
        if self.data.stores.is_empty() {
            return match std::fs::remove_file(&self.path) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(AccError::Io(e.kind().to_string())),
            };
        }
        let plain = serde_json::to_vec(&self.data).map_err(|e| AccError::Io(e.to_string()))?;
        let mut out = MAGIC.to_vec();
        out.extend(dpapi::protect(&plain)?);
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
    let mut f = std::fs::File::create(&tmp).map_err(io)?;
    f.write_all(bytes).map_err(io)?;
    f.sync_all().map_err(io)?;
    drop(f);
    std::fs::rename(&tmp, path).map_err(io)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hex-acc-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn accounts_dat_is_not_plaintext_and_roundtrips() {
        let d = tmp("vault");
        let p = d.join("accounts.dat");
        let mut v = Vault::open(&p);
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
        let v2 = Vault::open(&p);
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
        let mut v = Vault::open(&p);
        assert!(v.get(Source::Steam).is_none());
        assert!(!p.exists() && d.join("accounts.dat.unreadable").exists());
        v.put(Source::Steam, Credential { access_token: Some("t".into()), ..Default::default() }).unwrap();
        assert!(p.exists());
        v.remove(Source::Steam).unwrap();
        assert!(!p.exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}
