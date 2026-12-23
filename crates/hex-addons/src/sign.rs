//! Signed packages: an author's key pair, the file `hexaddon.sig.json` inside a package, and handing an add-on over to another key.
//!
//! Ed25519 through `ring`, which this crate already needs. The signature covers a text, not the JSON around it:
//!
//! ```text
//! hexaddon-package/1
//! <id>
//! <version>
//! <public key, base64>
//! <number of files>
//! <sha256, lower-case hex> <path>        one line per file, sorted by path
//! ```
//!
//! A path cannot hold a line break and is plain ASCII in a signed package, so two different packages never give the same text. The hashes
//! are those of the files as they were taken out of the archive: whatever tricks the zip plays, what is checked is what is installed.
//!
//! A signature says "the same author as before", never "this author is who they claim to be".

use crate::package::PackageError;
use base64::{engine::general_purpose::STANDARD, Engine};
use ring::rand::SystemRandom;
use ring::signature::{Ed25519KeyPair, KeyPair, UnparsedPublicKey, ED25519};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

pub const SIGNATURE_FILE: &str = "hexaddon.sig.json";
/// Next to the source: the handovers that `pack` puts into every package from then on. Never part of a package itself.
pub const HANDOVER_FILE: &str = "hexaddon.handover.json";
pub const FORMAT: u32 = 1;
const MAX_SIGNATURE_FILE: usize = 64 * 1024;
pub const MAX_HANDOVERS: usize = 8;

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn is_hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The 32 bytes of a public key. The strict alphabet leaves one way to write a key, so two keys can be compared as text.
pub fn decode_key(k: &str) -> Option<Vec<u8>> {
    STANDARD.decode(k).ok().filter(|b| b.len() == 32)
}

/// What people compare: 80 bits of the key's hash, `3F9A 11C0 7B2E 94D1 05AC`.
pub fn fingerprint(key: &str) -> String {
    let hash = decode_key(key).map(|raw| sha256_hex(&raw)).unwrap_or_default().to_uppercase();
    hash.as_bytes().chunks(4).take(5).map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>().join(" ")
}

pub(crate) fn verified(key: &str, message: &[u8], signature: &str) -> bool {
    match (decode_key(key), STANDARD.decode(signature)) {
        (Some(k), Ok(sig)) => UnparsedPublicKey::new(&ED25519, k).verify(message, &sig).is_ok(),
        _ => false,
    }
}

/// "From now on the key `to` signs the add-on `id`", signed by the key `from`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Handover {
    pub id: String,
    pub from: String,
    pub to: String,
    pub signature: String,
}

impl Handover {
    fn message(id: &str, from: &str, to: &str) -> Vec<u8> {
        format!("hexaddon-handover/1\n{id}\n{from}\n{to}").into_bytes()
    }

    pub fn valid(&self) -> bool {
        decode_key(&self.to).is_some() && verified(&self.from, &Self::message(&self.id, &self.from, &self.to), &self.signature)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SignatureFile {
    format: u32,
    id: String,
    version: String,
    key: String,
    files: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    handovers: Vec<Handover>,
    signature: String,
}

/// Who signed a package: only ever made by [`check`], after the signature and every file were found right.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signer {
    pub key: String,
    pub handovers: Vec<Handover>,
}

impl Signer {
    /// Is this the author `known`, or somebody `known` handed the add-on `id` to (directly or through others)?
    pub fn continues(&self, known: &str, id: &str) -> bool {
        let mut at = known.to_string();
        let mut left: Vec<&Handover> = self.handovers.iter().filter(|h| h.id == id).collect();
        loop {
            if at == self.key {
                return true;
            }
            let Some(i) = left.iter().position(|h| h.from == at && h.valid()) else { return false };
            at = left.swap_remove(i).to.clone();
        }
    }
}

fn message(id: &str, version: &str, key: &str, files: &BTreeMap<String, String>) -> Vec<u8> {
    let mut m = format!("hexaddon-package/1\n{id}\n{version}\n{key}\n{}", files.len());
    for (path, hash) in files {
        m.push_str(&format!("\n{hash} {path}"));
    }
    m.into_bytes()
}

fn bad<T>(why: impl Into<String>) -> Result<T, PackageError> {
    Err(PackageError::Signature(why.into()))
}

/// Checks the signature file of a package against its files. `None`: the package is not signed.
pub(crate) fn check(files: &[(String, Vec<u8>)], id: &str, version: &str) -> Result<Option<Signer>, PackageError> {
    let Some((_, raw)) = files.iter().find(|(p, _)| p == SIGNATURE_FILE) else {
        // the same file under a name that only looks the same would be a signature nobody checks
        return match files.iter().find(|(p, _)| p.eq_ignore_ascii_case(SIGNATURE_FILE)) {
            Some((p, _)) => bad(format!("{p} must be called {SIGNATURE_FILE}")),
            None => Ok(None),
        };
    };
    if raw.len() > MAX_SIGNATURE_FILE {
        return bad("the signature file is too large");
    }
    let s: SignatureFile = serde_json::from_slice(raw).map_err(|e| PackageError::Signature(format!("{SIGNATURE_FILE}: {e}")))?;
    if s.format != FORMAT {
        return bad(format!("signature format {} needs a newer Hex Launcher", s.format));
    }
    if s.id != id || s.version != version {
        return bad(format!("it was made for {} {}, not for {id} {version}", s.id, s.version));
    }
    if s.handovers.len() > MAX_HANDOVERS {
        return bad(format!("at most {MAX_HANDOVERS} handovers"));
    }
    for (path, bytes) in files.iter().filter(|(p, _)| p != SIGNATURE_FILE) {
        match s.files.get(path) {
            None => return bad(format!("{path} was added after the author signed")),
            Some(h) if *h != sha256_hex(bytes) => return bad(format!("{path} was changed after the author signed")),
            Some(_) => {}
        }
    }
    if s.files.len() != files.len() - 1 {
        let gone = s.files.keys().find(|p| !files.iter().any(|(q, _)| q == *p)).cloned().unwrap_or_default();
        return bad(format!("{gone} is missing, the author signed it"));
    }
    if let Some(p) = s.files.keys().find(|p| !p.is_ascii()) {
        return bad(format!("{p}: file names in a signed package are plain Latin letters"));
    }
    if !verified(&s.key, &message(id, version, &s.key, &s.files), &s.signature) {
        return bad("the signature does not fit");
    }
    Ok(Some(Signer { key: s.key, handovers: s.handovers }))
}

/// An author's key pair.
pub struct AuthorKey {
    pair: Ed25519KeyPair,
}

impl AuthorKey {
    /// A new key and the text of its file.
    pub fn generate() -> Result<(AuthorKey, String), String> {
        let doc = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).map_err(|_| "no random numbers from the system")?;
        let b64 = STANDARD.encode(doc.as_ref());
        let lines: Vec<&str> = b64.as_bytes().chunks(64).filter_map(|c| std::str::from_utf8(c).ok()).collect();
        let text = format!("-----BEGIN PRIVATE KEY-----\n{}\n-----END PRIVATE KEY-----\n", lines.join("\n"));
        Ok((AuthorKey::parse(&text)?, text))
    }

    /// The text of a key file (PEM, PKCS #8: what `openssl genpkey -algorithm ed25519` writes works as well).
    pub fn parse(text: &str) -> Result<AuthorKey, String> {
        let err = || "this is not an author key (it begins with -----BEGIN PRIVATE KEY-----)".to_string();
        let (_, rest) = text.split_once("-----BEGIN PRIVATE KEY-----").ok_or_else(err)?;
        let (body, _) = rest.split_once("-----END PRIVATE KEY-----").ok_or_else(err)?;
        let raw = STANDARD.decode(body.split_whitespace().collect::<String>()).map_err(|_| err())?;
        let pair = Ed25519KeyPair::from_pkcs8_maybe_unchecked(&raw).map_err(|_| "the key is damaged, or it is not an Ed25519 key".to_string())?;
        Ok(AuthorKey { pair })
    }

    pub fn public(&self) -> String {
        STANDARD.encode(self.pair.public_key().as_ref())
    }

    pub(crate) fn sign(&self, message: &[u8]) -> String {
        STANDARD.encode(self.pair.sign(message).as_ref())
    }

    /// Hands the add-on `id` over to the key `to`. It cannot be taken back: whoever has seen it follows the new key.
    pub fn hand_over(&self, id: &str, to: &str) -> Result<Handover, String> {
        if !crate::manifest::valid_id(id) {
            return Err(format!("{id:?} is not the id of an add-on"));
        }
        if decode_key(to).is_none() {
            return Err("the new key must be a public key: 44 characters, as `hex-addon key show` prints it".into());
        }
        let from = self.public();
        if from == to {
            return Err("this is the same key".into());
        }
        Ok(Handover { id: id.into(), signature: self.sign(&Handover::message(id, &from, to)), from, to: to.into() })
    }

    /// The signature file for a set of files (without one).
    pub(crate) fn sign_files(&self, files: &[(String, Vec<u8>)], id: &str, version: &str, handovers: Vec<Handover>) -> Vec<u8> {
        let files: BTreeMap<String, String> = files.iter().filter(|(p, _)| p != SIGNATURE_FILE).map(|(p, b)| (p.clone(), sha256_hex(b))).collect();
        let key = self.public();
        let signature = self.sign(&message(id, version, &key, &files));
        let s = SignatureFile { format: FORMAT, id: id.into(), version: version.into(), key, files, handovers, signature };
        serde_json::to_vec_pretty(&s).unwrap_or_default()
    }
}

/// A sidecar `<file>.sha256` next to a local `.hexaddon` (first 64 hex characters of the file): checked when it exists.
pub fn verify_sidecar(bytes: &[u8], sidecar_text: &str) -> Result<(), String> {
    let want: String = sidecar_text.trim_start_matches('\u{feff}').trim().chars().take(64).collect();
    if is_hex64(&want) && want.eq_ignore_ascii_case(&sha256_hex(bytes)) {
        Ok(())
    } else {
        Err("the archive does not match its sha256".into())
    }
}
