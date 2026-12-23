//! Registry index + update checks + package verification (sha-256, ed25519 publisher signatures).
//!
//! This is the contract a marketplace plugs into later; nothing here talks to the network (the app fetches the index behind a hidden flag
//! and hands the text to [`parse_index`]).
//!
//! ```json
//! { "format": 1,
//!   "publishers": { "hexarchy": { "name": "HexArchy", "keys": ["<base64 ed25519 public key>"] } },
//!   "addons": [ { "id": "dev.example.thing", "name": "Thing", "publisher": "hexarchy",
//!                 "versions": [ { "version": "1.2.0", "apiVersion": 1, "url": "https://.../thing-1.2.0.hexaddon",
//!                                 "sha256": "<64 hex>", "size": 12345, "signature": "<base64 ed25519>" } ] } ] }
//! ```
//!
//! The signature covers the text `hexaddon/1\n<id>\n<version>\n<sha256 hex, lower case>`: it binds the archive hash to this addon id and
//! version, so a validly signed old archive cannot be offered as a newer version or as another addon.

use crate::semver::Version;
use base64::Engine;
use ring::signature::{UnparsedPublicKey, ED25519};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

pub const INDEX_FORMAT: u32 = 1;
pub const MAX_INDEX: usize = 2 * 1024 * 1024;
pub const MAX_ARCHIVE: u64 = 8 * 1024 * 1024;

/// Publisher keys built into Hex (base64). Empty until a marketplace exists; users can trust more keys in their own settings.
pub const BUILTIN_TRUSTED_KEYS: [&str; 0] = [];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Index {
    pub format: u32,
    #[serde(default)]
    pub publishers: BTreeMap<String, Publisher>,
    pub addons: Vec<Entry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Publisher {
    pub name: String,
    /// Base64 ed25519 public keys (32 bytes).
    #[serde(default)]
    pub keys: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub publisher: String,
    pub versions: Vec<Release>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    pub version: String,
    pub api_version: u32,
    pub url: String,
    pub sha256: String,
    #[serde(default)]
    pub size: Option<u64>,
    /// Base64 ed25519 signature (64 bytes) of [`signed_message`].
    #[serde(default)]
    pub signature: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RegistryError {
    #[error("index: {0}")]
    Index(String),
    #[error("the archive does not match its sha256")]
    HashMismatch,
    #[error("the archive size does not match the index")]
    SizeMismatch,
    #[error("the publisher signature is not valid")]
    BadSignature,
    #[error("the package is not signed by a trusted publisher")]
    Untrusted,
}

fn is_hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn parse_index(json: &str) -> Result<Index, RegistryError> {
    let bad = |m: String| RegistryError::Index(m);
    if json.len() > MAX_INDEX {
        return Err(bad("too large".into()));
    }
    let idx: Index = serde_json::from_str(json.trim_start_matches('\u{feff}')).map_err(|e| bad(e.to_string()))?;
    if idx.format != INDEX_FORMAT {
        return Err(bad(format!("format {} is not supported", idx.format)));
    }
    if idx.addons.len() > 5000 {
        return Err(bad("too many addons".into()));
    }
    for (pid, p) in &idx.publishers {
        for k in &p.keys {
            if decode_key(k).is_none() {
                return Err(bad(format!("publisher {pid}: bad key")));
            }
        }
    }
    for a in &idx.addons {
        if !crate::manifest::valid_id(&a.id) {
            return Err(bad(format!("bad addon id {:?}", a.id)));
        }
        if !a.publisher.is_empty() && !idx.publishers.contains_key(&a.publisher) {
            return Err(bad(format!("{}: unknown publisher", a.id)));
        }
        for r in &a.versions {
            if Version::parse(&r.version).is_none() || !is_hex64(&r.sha256) || r.api_version == 0 {
                return Err(bad(format!("{} {}: bad release", a.id, r.version)));
            }
            let u = url::Url::parse(&r.url).map_err(|_| bad(format!("{} {}: bad url", a.id, r.version)))?;
            if u.scheme() != "https" || !u.username().is_empty() || !matches!(u.host(), Some(url::Host::Domain(_))) {
                return Err(bad(format!("{} {}: the download must be an https url", a.id, r.version)));
            }
            if r.size.is_some_and(|s| s == 0 || s > MAX_ARCHIVE) {
                return Err(bad(format!("{} {}: bad size", a.id, r.version)));
            }
            if let Some(s) = &r.signature {
                if base64::engine::general_purpose::STANDARD.decode(s).map(|b| b.len()) != Ok(64) {
                    return Err(bad(format!("{} {}: bad signature encoding", a.id, r.version)));
                }
            }
        }
    }
    Ok(idx)
}

fn decode_key(k: &str) -> Option<Vec<u8>> {
    base64::engine::general_purpose::STANDARD.decode(k).ok().filter(|b| b.len() == 32)
}

/// The newest release this Hex can run (its API version is supported); pre-releases only when there is nothing else.
pub fn latest_compatible(e: &Entry) -> Option<&Release> {
    let best = |pre: bool| {
        e.versions
            .iter()
            .filter(|r| r.api_version <= crate::API_VERSION)
            .filter(|r| Version::parse(&r.version).is_some_and(|v| v.pre.is_some() == pre))
            .max_by_key(|r| Version::parse(&r.version))
    };
    best(false).or_else(|| best(true))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Update {
    pub id: String,
    pub name: String,
    pub from: String,
    pub to: String,
    pub url: String,
    pub sha256: String,
}

/// Which installed addons (`(id, version)`) have a newer compatible release in the index.
pub fn check_updates(index: &Index, installed: &[(String, String)]) -> Vec<Update> {
    let mut out = Vec::new();
    for (id, have) in installed {
        let Some(e) = index.addons.iter().find(|a| &a.id == id) else { continue };
        let Some(r) = latest_compatible(e) else { continue };
        if crate::semver::newer(&r.version, have) {
            out.push(Update {
                id: id.clone(),
                name: e.name.clone(),
                from: have.clone(),
                to: r.version.clone(),
                url: r.url.clone(),
                sha256: r.sha256.to_ascii_lowercase(),
            });
        }
    }
    out
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// The exact text a publisher signs.
pub fn signed_message(id: &str, version: &str, sha256_hex_lower: &str) -> Vec<u8> {
    format!("hexaddon/1\n{id}\n{version}\n{sha256_hex_lower}").into_bytes()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Trust {
    /// sha-256 matched and the signature verified with a key Hex trusts.
    Verified { key: String },
    /// Signed, and the signature is valid for a key the index lists, but that key is not one Hex trusts.
    SignedUnknownKey,
    /// sha-256 matched; no signature.
    HashOnly,
}

/// Verifies a downloaded archive against its release entry.
///
/// * sha-256 (and size, when listed) must match;
/// * a signature, when present, must verify with one of the publisher's keys, or the archive is refused;
/// * `trusted` (base64 keys: the built-in ones plus the user's) decides whether that counts as [`Trust::Verified`];
/// * `require_signature` (a marketplace policy) refuses everything that is not `Verified`.
pub fn verify_archive(
    bytes: &[u8],
    id: &str,
    rel: &Release,
    publisher_keys: &[String],
    trusted: &[String],
    require_signature: bool,
) -> Result<Trust, RegistryError> {
    if rel.size.is_some_and(|s| s != bytes.len() as u64) {
        return Err(RegistryError::SizeMismatch);
    }
    let digest = sha256_hex(bytes);
    if !digest.eq_ignore_ascii_case(&rel.sha256) {
        return Err(RegistryError::HashMismatch);
    }
    let trust = match &rel.signature {
        None => Trust::HashOnly,
        Some(sig) => {
            let sig = base64::engine::general_purpose::STANDARD.decode(sig).map_err(|_| RegistryError::BadSignature)?;
            let msg = signed_message(id, &rel.version, &digest);
            let signer = publisher_keys.iter().find(|k| decode_key(k).is_some_and(|raw| UnparsedPublicKey::new(&ED25519, raw).verify(&msg, &sig).is_ok()));
            match signer {
                None => return Err(RegistryError::BadSignature),
                Some(k) if trusted.iter().any(|t| t == k) => Trust::Verified { key: k.clone() },
                Some(_) => Trust::SignedUnknownKey,
            }
        }
    };
    if require_signature && !matches!(trust, Trust::Verified { .. }) {
        return Err(RegistryError::Untrusted);
    }
    Ok(trust)
}

/// A sidecar `<file>.sha256` next to a local `.hexaddon` (first 64 hex characters of the file): checked when it exists.
pub fn verify_sidecar(bytes: &[u8], sidecar_text: &str) -> Result<(), RegistryError> {
    let want: String = sidecar_text.trim_start_matches('\u{feff}').trim().chars().take(64).collect();
    if is_hex64(&want) && want.eq_ignore_ascii_case(&sha256_hex(bytes)) {
        Ok(())
    } else {
        Err(RegistryError::HashMismatch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::rand::SystemRandom;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    struct Signer {
        pair: Ed25519KeyPair,
    }

    impl Signer {
        fn new() -> Signer {
            let pkcs8 = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
            Signer { pair: Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).unwrap() }
        }
        fn public(&self) -> String {
            base64::engine::general_purpose::STANDARD.encode(self.pair.public_key().as_ref())
        }
        fn sign(&self, id: &str, version: &str, bytes: &[u8]) -> String {
            let msg = signed_message(id, version, &sha256_hex(bytes));
            base64::engine::general_purpose::STANDARD.encode(self.pair.sign(&msg).as_ref())
        }
    }

    fn release(version: &str, bytes: &[u8], sig: Option<String>) -> Release {
        Release {
            version: version.into(),
            api_version: 1,
            url: "https://dl.example.com/a.hexaddon".into(),
            sha256: sha256_hex(bytes),
            size: Some(bytes.len() as u64),
            signature: sig,
        }
    }

    #[test]
    fn sha256_known_value() {
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn signed_and_trusted() {
        let (s, data) = (Signer::new(), b"archive bytes".to_vec());
        let rel = release("1.0.0", &data, Some(s.sign("dev.x.a", "1.0.0", &data)));
        let t = verify_archive(&data, "dev.x.a", &rel, &[s.public()], &[s.public()], true).unwrap();
        assert!(matches!(t, Trust::Verified { .. }));
    }

    #[test]
    fn signed_by_an_unknown_key_is_only_ok_without_the_policy() {
        let (s, data) = (Signer::new(), b"archive bytes".to_vec());
        let rel = release("1.0.0", &data, Some(s.sign("dev.x.a", "1.0.0", &data)));
        assert_eq!(verify_archive(&data, "dev.x.a", &rel, &[s.public()], &[], false).unwrap(), Trust::SignedUnknownKey);
        assert_eq!(verify_archive(&data, "dev.x.a", &rel, &[s.public()], &[], true), Err(RegistryError::Untrusted));
    }

    #[test]
    fn unsigned_and_policy() {
        let data = b"x".to_vec();
        let rel = release("1.0.0", &data, None);
        assert_eq!(verify_archive(&data, "dev.x.a", &rel, &[], &[], false).unwrap(), Trust::HashOnly);
        assert_eq!(verify_archive(&data, "dev.x.a", &rel, &[], &[], true), Err(RegistryError::Untrusted));
    }

    #[test]
    fn tampering_is_caught() {
        let (s, data) = (Signer::new(), b"archive bytes".to_vec());
        let rel = release("1.0.0", &data, Some(s.sign("dev.x.a", "1.0.0", &data)));
        let keys = [s.public()];
        // a longer / shorter archive, and a changed archive of the same length
        assert_eq!(verify_archive(b"archive bytes!", "dev.x.a", &rel, &keys, &keys, false), Err(RegistryError::SizeMismatch));
        let mut same_len = data.clone();
        same_len[0] ^= 1;
        assert_eq!(verify_archive(&same_len, "dev.x.a", &rel, &keys, &keys, false), Err(RegistryError::HashMismatch));
        // the signature is bound to the id and the version (no re-labelling of an old archive)
        assert_eq!(verify_archive(&data, "dev.x.other", &rel, &keys, &keys, false), Err(RegistryError::BadSignature));
        let mut newer = rel.clone();
        newer.version = "2.0.0".into();
        assert_eq!(verify_archive(&data, "dev.x.a", &newer, &keys, &keys, false), Err(RegistryError::BadSignature));
        // a signature made by another key
        let other = Signer::new();
        assert_eq!(verify_archive(&data, "dev.x.a", &rel, &[other.public()], &[other.public()], false), Err(RegistryError::BadSignature));
        // garbage signature
        let mut g = rel.clone();
        g.signature = Some("AAAA".into());
        assert_eq!(verify_archive(&data, "dev.x.a", &g, &keys, &keys, false), Err(RegistryError::BadSignature));
        // wrong declared hash
        let mut h = rel.clone();
        h.sha256 = "0".repeat(64);
        assert_eq!(verify_archive(&data, "dev.x.a", &h, &keys, &keys, false), Err(RegistryError::HashMismatch));
    }

    #[test]
    fn sidecar() {
        let data = b"hello";
        let h = sha256_hex(data);
        assert!(verify_sidecar(data, &format!("{h}  hello.hexaddon\n")).is_ok());
        assert!(verify_sidecar(data, &h.to_uppercase()).is_ok());
        assert!(verify_sidecar(data, &"0".repeat(64)).is_err());
        assert!(verify_sidecar(data, "nonsense").is_err());
    }

    fn index_json() -> String {
        let s = Signer::new();
        format!(
            r#"{{ "format": 1, "publishers": {{ "p": {{ "name": "P", "keys": ["{}"] }} }},
                "addons": [ {{ "id": "dev.x.a", "name": "A", "publisher": "p", "versions": [
                  {{ "version": "1.0.0", "apiVersion": 1, "url": "https://dl.example.com/a1.hexaddon", "sha256": "{h}" }},
                  {{ "version": "1.2.0", "apiVersion": 1, "url": "https://dl.example.com/a12.hexaddon", "sha256": "{h}" }},
                  {{ "version": "1.3.0-beta.1", "apiVersion": 1, "url": "https://dl.example.com/a13b.hexaddon", "sha256": "{h}" }},
                  {{ "version": "2.0.0", "apiVersion": 99, "url": "https://dl.example.com/a2.hexaddon", "sha256": "{h}" }} ] }} ] }}"#,
            s.public(),
            h = "a".repeat(64)
        )
    }

    #[test]
    fn index_and_updates() {
        let idx = parse_index(&index_json()).unwrap();
        let e = &idx.addons[0];
        assert_eq!(latest_compatible(e).unwrap().version, "1.2.0"); // not the beta, not a newer API
        let up = check_updates(&idx, &[("dev.x.a".into(), "1.0.0".into()), ("dev.x.zzz".into(), "1.0.0".into())]);
        assert_eq!(up.len(), 1);
        assert_eq!((up[0].from.as_str(), up[0].to.as_str()), ("1.0.0", "1.2.0"));
        assert!(check_updates(&idx, &[("dev.x.a".into(), "1.2.0".into())]).is_empty());
        assert!(check_updates(&idx, &[("dev.x.a".into(), "1.5.0".into())]).is_empty());
    }

    #[test]
    fn bad_indexes() {
        assert!(parse_index("{").is_err());
        assert!(parse_index(r#"{"format": 2, "addons": []}"#).is_err());
        let good = index_json();
        assert!(parse_index(&good.replace("https://dl.example.com/a1", "http://dl.example.com/a1")).is_err());
        assert!(parse_index(&good.replacen(&"a".repeat(64), "abc", 1)).is_err());
        assert!(parse_index(&good.replace("https://dl.example.com/a1", "https://10.0.0.1/a1")).is_err());
        assert!(parse_index(&good.replace("\"dev.x.a\"", "\"Bad\"")).is_err());
        assert!(parse_index(&good.replace("\"publisher\": \"p\"", "\"publisher\": \"nobody\"")).is_err());
    }
}
