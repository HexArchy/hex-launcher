//! The password of the shared folder: the key made from it, sealed files, and the lock file that says a folder is protected.
//! Which state a folder is in and how it changes is in `synclock`; what an attacker can still do is in docs/SYNC.md.
//!
//! Argon2id makes the key from the password, XChaCha20-Poly1305 seals every file, HMAC-SHA256 makes the file names. A sealed file:
//! `HEXLOCK1 | key id (8) | nonce (24) | sealed name (96 + 16) | nonce (24) | sealed content (+ 16)`. Both seals also cover the kind of
//! the file and its name in the folder, so a file put under another name or into another place does not open. Game saves have, after the
//! sealed name, 16 random bytes and the content in pieces of 1 MB, each sealed with its number and whether it is the last.

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use hex_store::sealed::{self, BadFile};
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::io::{self, Read, Write};

const MAGIC: &[u8; 8] = b"HEXLOCK1";
/// Letters of a sealed file's name, before `.hex`.
pub const NAME: usize = 32;
pub const EXT: &str = "hex";
const META: usize = 96;
const TAG: usize = 16;
const NONCE: usize = 24;
/// Bytes before the content: enough to read the name.
pub const HEAD: usize = MAGIC.len() + 8 + NONCE + META + TAG;

/// Argon2id: memory in KiB and passes. About a fifth of a second on a desktop PC, once per password entry.
const COST: (u32, u32) = if cfg!(test) { (64, 1) } else { (128 * 1024, 4) };
/// What a lock file may ask for. Less than the lower end would make guessing cheap, more would eat the memory of this computer.
const MEM: (u32, u32) = (if cfg!(test) { 64 } else { 19 * 1024 }, 256 * 1024);
const PASSES: (u32, u32) = (1, 10);
/// A lock file has under 1 KB, and one more link for each time the password was changed.
const MAX_LOCK: usize = 64 * 1024;
const MAX_LINKS: usize = 64;
pub const MIN_LETTERS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Library = 1,
    Picture = 2,
    Backup = 3,
    /// Game saves: sealed in pieces, they can be large.
    Saves = 4,
}

/// The most a sealed save has in memory at once.
const PIECE: usize = 1 << 20;
const RUN: usize = 16;

/// How large `plain` bytes are after [`Key::seal_stream`].
pub fn sealed_size(plain: u64) -> u64 {
    let pieces = plain.div_ceil(PIECE as u64).max(1);
    plain.saturating_add((HEAD + RUN) as u64 + pieces * (NONCE + TAG) as u64)
}

fn fill(from: &mut dyn Read, buf: &mut [u8]) -> io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match from.read(&mut buf[n..])? {
            0 => break,
            k => n += k,
        }
    }
    Ok(n)
}

fn random<const N: usize>() -> Option<[u8; N]> {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).ok()?;
    Some(b)
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn is_hex(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

pub fn good_id(s: &str) -> bool {
    is_hex(s, 16)
}

fn encrypt(key: &[u8; 32], aad: &[u8], msg: &[u8]) -> Option<Vec<u8>> {
    let nonce = random::<NONCE>()?;
    let mut out = nonce.to_vec();
    out.extend(XChaCha20Poly1305::new(key.into()).encrypt(XNonce::from_slice(&nonce), Payload { msg, aad }).ok()?);
    Some(out)
}

fn decrypt(key: &[u8; 32], aad: &[u8], bytes: &[u8]) -> Option<Vec<u8>> {
    let (nonce, msg) = bytes.split_at_checked(NONCE)?;
    XChaCha20Poly1305::new(key.into()).decrypt(XNonce::from_slice(nonce), Payload { msg, aad }).ok()
}

/// The key of one folder and one password. Each time a password is set it is another one, also for the same password.
#[derive(Clone, PartialEq)]
pub struct Key {
    pub id: String,
    seal: [u8; 32],
    name: [u8; 32],
}

impl std::fmt::Debug for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Key({}, <redacted>)", self.id)
    }
}

impl Key {
    /// For the secret store of the system.
    pub fn secret(&self) -> Vec<u8> {
        [self.seal, self.name].concat()
    }

    pub fn from_secret(id: &str, b: &[u8]) -> Option<Key> {
        let (seal, name) = b.split_at_checked(32)?;
        Some(Key { id: id.into(), seal: seal.try_into().ok()?, name: name.try_into().ok()? })
    }

    fn aad(&self, part: &str, kind: Kind, stem: &str) -> Vec<u8> {
        format!("hex-sync/1/{part}/{}/{}/{stem}", self.id, kind as u8).into_bytes()
    }

    pub fn stem(&self, kind: Kind, real: &str) -> String {
        let mut m = <Hmac<sha2::Sha256> as Mac>::new_from_slice(&self.name).expect("any length is a key");
        m.update(&[kind as u8]);
        m.update(real.as_bytes());
        hex(&m.finalize().into_bytes()[..NAME / 2])
    }

    /// The name in the folder of what is called `real`.
    pub fn file_name(&self, kind: Kind, real: &str) -> String {
        format!("{}.{EXT}", self.stem(kind, real))
    }

    /// Everything before the content.
    fn head(&self, kind: Kind, real: &str) -> Option<Vec<u8>> {
        let stem = self.stem(kind, real);
        let mut meta = real.as_bytes().to_vec();
        if meta.len() > META || meta.contains(&0) {
            return None;
        }
        meta.resize(META, 0);
        let mut out = MAGIC.to_vec();
        out.extend(u64::from_str_radix(&self.id, 16).ok()?.to_be_bytes());
        out.extend(encrypt(&self.seal, &self.aad("name", kind, &stem), &meta)?);
        Some(out)
    }

    pub fn seal(&self, kind: Kind, real: &str, content: &[u8]) -> Option<Vec<u8>> {
        let mut out = self.head(kind, real)?;
        out.extend(encrypt(&self.seal, &self.aad("file", kind, &self.stem(kind, real)), content)?);
        Some(out)
    }

    fn piece_aad(&self, kind: Kind, stem: &str, run: &[u8], nr: u64, last: bool) -> Vec<u8> {
        let mut a = self.aad("piece", kind, stem);
        a.extend(run);
        a.extend(nr.to_be_bytes());
        a.push(last as u8);
        a
    }

    /// Like [`Key::seal`] for what may not fit into memory.
    pub fn seal_stream(&self, kind: Kind, real: &str, from: &mut dyn Read, to: &mut dyn Write) -> io::Result<()> {
        let no = || io::Error::other("cannot seal");
        let (stem, run) = (self.stem(kind, real), random::<RUN>().ok_or_else(no)?);
        to.write_all(&self.head(kind, real).ok_or_else(no)?)?;
        to.write_all(&run)?;
        let (mut now, mut next) = (vec![0u8; PIECE], vec![0u8; PIECE]);
        let mut n = fill(from, &mut now)?;
        for nr in 0.. {
            let after = if n < PIECE { 0 } else { fill(from, &mut next)? };
            to.write_all(&encrypt(&self.seal, &self.piece_aad(kind, &stem, &run, nr, after == 0), &now[..n]).ok_or_else(no)?)?;
            if after == 0 {
                break;
            }
            std::mem::swap(&mut now, &mut next);
            n = after;
        }
        Ok(())
    }

    /// The real name. What was written to `to` counts only when this succeeds: the end shows whether something is missing.
    pub fn open_stream(&self, kind: Kind, file_name: &str, from: &mut dyn Read, to: &mut dyn Write, max: u64) -> io::Result<String> {
        let bad = || io::Error::from(io::ErrorKind::InvalidData);
        let mut head = [0u8; HEAD + RUN];
        from.read_exact(&mut head)?;
        let real = self.open_name(kind, file_name, &head[..HEAD]).ok_or_else(bad)?;
        let (stem, run) = (self.stem(kind, &real), &head[HEAD..]);
        let (mut now, mut next) = (vec![0u8; NONCE + PIECE + TAG], vec![0u8; NONCE + PIECE + TAG]);
        let (mut n, mut left) = (fill(from, &mut now)?, max);
        for nr in 0.. {
            let after = if n < now.len() { 0 } else { fill(from, &mut next)? };
            let plain = decrypt(&self.seal, &self.piece_aad(kind, &stem, run, nr, after == 0), &now[..n]).ok_or_else(bad)?;
            left = left.checked_sub(plain.len() as u64).ok_or_else(bad)?;
            to.write_all(&plain)?;
            if after == 0 {
                break;
            }
            std::mem::swap(&mut now, &mut next);
            n = after;
        }
        Ok(real)
    }

    /// The real name of a file; `head` is its beginning or all of it. A conflict copy keeps the first letters of its name, so it opens.
    pub fn open_name(&self, kind: Kind, file_name: &str, head: &[u8]) -> Option<String> {
        if key_id(head)? != self.id {
            return None;
        }
        let stem = file_name.get(..NAME)?.to_ascii_lowercase();
        let meta = decrypt(&self.seal, &self.aad("name", kind, &stem), head.get(MAGIC.len() + 8..HEAD)?)?;
        let real = String::from_utf8(meta).ok()?.trim_end_matches('\0').to_string();
        (self.stem(kind, &real) == stem).then_some(real)
    }

    /// Real name and content.
    pub fn open(&self, kind: Kind, file_name: &str, bytes: &[u8]) -> Option<(String, Vec<u8>)> {
        let real = self.open_name(kind, file_name, bytes)?;
        let content = decrypt(&self.seal, &self.aad("file", kind, &self.stem(kind, &real)), bytes.get(HEAD..)?)?;
        Some((real, content))
    }
}

/// Which key a sealed file says it needs.
pub fn key_id(head: &[u8]) -> Option<String> {
    head.strip_prefix(MAGIC.as_slice())?.get(..8).map(hex)
}

/// `true` for `<32 hex digits>...hex`, also with what a cloud adds to the name of a conflict copy.
pub fn is_sealed_name(n: &str) -> bool {
    n.get(..NAME).is_some_and(|s| is_hex(&s.to_ascii_lowercase(), NAME)) && n.rsplit_once('.').is_some_and(|(_, x)| x.eq_ignore_ascii_case(EXT))
}

/// Made with the old key when the password is changed: a computer that has it can tell the change from a file somebody put there.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Link {
    from: String,
    to: String,
    seal: String,
}

/// `Sync/lock-<id>.json`: the folder is protected, and how the key is made from the password. An older Hex takes it for the file of a
/// newer one. `Sync/open-<id>.json` says that the password was taken off, by somebody who had the key.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LockFile {
    pub id: String,
    pub open: bool,
    salt: String,
    mem: u32,
    passes: u32,
    #[serde(default)]
    links: Vec<Link>,
    /// Opens only with the right key, and covers all of the above but the links. Holds the key before this one.
    seal: String,
}

impl LockFile {
    /// A new key for `password`. `before`: the key it takes the place of, and that one's lock file.
    pub fn make(password: &str, before: Option<(&Key, &LockFile)>) -> Option<(LockFile, Key)> {
        let mut f = LockFile {
            id: hex(&random::<8>()?),
            open: false,
            salt: B64.encode(random::<16>()?),
            mem: COST.0,
            passes: COST.1,
            links: before.map(|(_, f)| f.links.clone()).unwrap_or_default(),
            seal: String::new(),
        };
        let key = f.derive(password)?;
        let mut inner = json!({});
        if let Some((old, _)) = before {
            inner = json!({ "id": old.id, "key": B64.encode(old.secret()) });
            f.links.push(Link { from: old.id.clone(), to: f.id.clone(), seal: B64.encode(encrypt(&old.seal, &link_aad(&old.id, &f.id), b"")?) });
            let over = f.links.len().saturating_sub(MAX_LINKS);
            f.links.drain(..over);
        }
        f.seal = B64.encode(encrypt(&key.seal, &f.aad(), inner.to_string().as_bytes())?);
        Some((f, key))
    }

    /// The word that the password was taken off.
    pub fn opened(&self, key: &Key) -> Option<LockFile> {
        let mut f = LockFile { open: true, ..self.clone() };
        f.seal = B64.encode(encrypt(&key.seal, &f.aad(), b"{}")?);
        Some(f)
    }

    fn aad(&self) -> Vec<u8> {
        format!("hex-sync/1/lock/{}/{}/{}/{}/{}", self.id, self.open, self.salt, self.mem, self.passes).into_bytes()
    }

    /// Nothing is computed for a file that asks for too much or too little.
    fn derive(&self, password: &str) -> Option<Key> {
        let within = |v: u32, (a, b): (u32, u32)| (a..=b).contains(&v);
        if !within(self.mem, MEM) || !within(self.passes, PASSES) {
            return None;
        }
        let salt: [u8; 16] = B64.decode(&self.salt).ok()?.try_into().ok()?;
        let mut out = [0u8; 64];
        let params = argon2::Params::new(self.mem, self.passes, 1, Some(64)).ok()?;
        argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params).hash_password_into(password.as_bytes(), &salt, &mut out).ok()?;
        Key::from_secret(&self.id, &out)
    }

    fn inside(&self, key: &Key) -> Option<Value> {
        let b = decrypt(&key.seal, &self.aad(), &B64.decode(&self.seal).ok()?)?;
        (key.id == self.id).then_some(())?;
        serde_json::from_slice(&b).ok()
    }

    pub fn is_from(&self, key: &Key) -> bool {
        self.inside(key).is_some()
    }

    /// The key, if `password` is the right one.
    pub fn unlock(&self, password: &str) -> Option<Key> {
        self.derive(password).filter(|k| self.is_from(k))
    }

    /// The key that was in use before this one.
    pub fn before(&self, key: &Key) -> Option<Key> {
        let v = self.inside(key)?;
        Key::from_secret(v["id"].as_str().filter(|i| good_id(i))?, &B64.decode(v["key"].as_str()?).ok()?)
    }

    /// Whoever made this file had `key`, or somebody after whoever had it.
    pub fn follows(&self, key: &Key) -> bool {
        let made = |l: &&Link| l.from == key.id && B64.decode(&l.seal).ok().and_then(|b| decrypt(&key.seal, &link_aad(&l.from, &l.to), &b)).is_some();
        let Some(first) = self.links.iter().find(made) else { return false };
        // from there on the links only have to lead here: what they lead to opens with its own password alone
        let mut at = &first.to;
        for _ in 0..MAX_LINKS {
            if *at == self.id {
                return true;
            }
            match self.links.iter().find(|l| l.from == *at) {
                Some(l) => at = &l.to,
                None => return false,
            }
        }
        false
    }

    pub fn file_name(&self) -> String {
        format!("{}-{}.json", if self.open { "open" } else { "lock" }, self.id)
    }

    pub fn bytes(&self) -> Option<Vec<u8>> {
        let mut o = Map::new();
        // an older Hex shows "a newer Hex" for a lock, and passes over the word that a lock is gone
        let kind = if self.open { "hex-sync-open" } else { "hex-sync" };
        for (k, v) in
            [("kind", json!(kind)), ("version", json!(env!("CARGO_PKG_VERSION"))), ("format", json!(2)), ("minFormat", json!(2)), ("lock", json!(self))]
        {
            o.insert(k.into(), v);
        }
        sealed::seal(o).ok()
    }

    pub fn parse(bytes: &[u8]) -> Result<LockFile, BadFile> {
        if bytes.len() > MAX_LOCK {
            return Err(BadFile::TooBig);
        }
        let (mut o, whole) = sealed::unseal(bytes)?;
        let f: LockFile = serde_json::from_value(o.remove("lock").unwrap_or_default()).map_err(|_| BadFile::Damaged)?;
        if !whole || !good_id(&f.id) || f.links.len() > MAX_LINKS || f.salt.len() > 64 {
            return Err(BadFile::Damaged);
        }
        Ok(f)
    }
}

fn link_aad(from: &str, to: &str) -> Vec<u8> {
    format!("hex-sync/1/link/{from}/{to}").into_bytes()
}

/// `lock-<id>...json` and `open-<id>...json`: (id, taken off).
pub fn lock_name(n: &str) -> Option<(String, bool)> {
    let n = n.to_ascii_lowercase();
    let open = n.starts_with("open-");
    let id = n.strip_prefix("lock-").or_else(|| n.strip_prefix("open-"))?.get(..16)?;
    (good_id(id) && n.ends_with(".json")).then(|| (id.to_string(), open))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PW: &str = "correct horse";

    fn key() -> Key {
        LockFile::make(PW, None).unwrap().1
    }

    #[test]
    fn a_file_opens_only_whole_under_its_name_and_as_its_kind() {
        let k = key();
        let real = "0011223344556677.json";
        let (name, b) = (k.file_name(Kind::Library, real), k.seal(Kind::Library, real, b"secret games").unwrap());
        assert_eq!(b.len(), b"secret games".len() + HEAD + NONCE + TAG);
        assert!(!b.windows(6).any(|w| w == b"secret" || w == b"001122") && !name.contains("0011223344556677") && is_sealed_name(&name));
        assert_eq!(k.open(Kind::Library, &name, &b).unwrap(), (real.into(), b"secret games".to_vec()));
        assert_eq!(k.open_name(Kind::Library, &name, &b[..HEAD]).unwrap(), real);
        // a cloud's conflict copy is the same file
        let copy = name.replace(".hex", "-LAPTOP (conflicted copy).hex");
        assert!(is_sealed_name(&copy) && k.open(Kind::Library, &copy, &b).is_some());
        let other = k.file_name(Kind::Library, "8811223344556677.json");
        assert!(k.open(Kind::Library, &other, &b).is_none() && k.open(Kind::Backup, &name, &b).is_none() && k.open(Kind::Picture, &name, &b).is_none());
        for i in 0..b.len() {
            let mut bad = b.clone();
            bad[i] ^= 1;
            assert!(k.open(Kind::Library, &name, &bad).is_none(), "byte {i}");
            assert!(k.open(Kind::Library, &name, &b[..i]).is_none(), "cut at {i}");
        }
        assert!(key().open(Kind::Library, &name, &b).is_none(), "the same password, set another time");
        assert_ne!(b, k.seal(Kind::Library, real, b"secret games").unwrap(), "never the same bytes twice");
        assert!(k.seal(Kind::Backup, &"x".repeat(META + 1), b"").is_none());
    }

    #[test]
    fn a_large_file_is_sealed_in_pieces_that_belong_together() {
        let k = key();
        let real = "x".repeat(META);
        let name = k.file_name(Kind::Saves, &real);
        let seal = |b: &[u8]| {
            let mut out = Vec::new();
            k.seal_stream(Kind::Saves, &real, &mut &b[..], &mut out).unwrap();
            assert_eq!(out.len() as u64, sealed_size(b.len() as u64), "{}", b.len());
            out
        };
        let open = |name: &str, b: &[u8], max: u64| {
            let mut out = Vec::new();
            k.open_stream(Kind::Saves, name, &mut &b[..], &mut out, max).ok().map(|r| (r, out))
        };
        let text = |n: usize| (0..n).map(|i| (i / 7) as u8).collect::<Vec<u8>>();
        for n in [0, 1, PIECE - 1, PIECE, PIECE + 1, 3 * PIECE, 3 * PIECE + 5] {
            let (plain, b) = (text(n), seal(&text(n)));
            assert!(open(&name, &b, n as u64) == Some((real.clone(), plain)), "{n}");
            assert!(n == 0 || open(&name, &b, n as u64 - 1).is_none(), "more than was announced");
        }
        let (b, piece, start) = (seal(&text(3 * PIECE)), NONCE + PIECE + TAG, HEAD + RUN);
        let gone = |b: &[u8]| assert!(open(&name, b, u64::MAX).is_none());
        for cut in [0, 10, start, start + 5, start + piece, start + 2 * piece, b.len() - 1] {
            gone(&b[..cut]);
        }
        for at in [0, 9, 40, HEAD + 1, start + 3, start + piece + 100, b.len() - 1] {
            let mut x = b.clone();
            x[at] ^= 1;
            gone(&x);
        }
        // pieces in another order, twice, or of another file with the same name
        let part = |b: &[u8], i: usize| b[start + i * piece..start + (i + 1) * piece].to_vec();
        gone(&[&b[..start], &part(&b, 1), &part(&b, 0), &part(&b, 2)].concat());
        gone(&[&b[..], &part(&b, 2)].concat());
        let c = seal(&text(3 * PIECE));
        gone(&[&b[..start], &part(&b, 0), &part(&c, 1), &part(&b, 2)].concat());
        assert!(open(&k.file_name(Kind::Saves, "other"), &b, u64::MAX).is_none() && key().open_name(Kind::Saves, &name, &b).is_none());
    }

    #[test]
    fn a_lock_file_opens_with_its_password_and_cannot_be_changed() {
        let (f, k) = LockFile::make(PW, None).unwrap();
        let back = LockFile::parse(&f.bytes().unwrap()).unwrap();
        assert!(back == f && back.unlock(PW) == Some(k.clone()) && back.unlock("correct horsE").is_none() && back.unlock("").is_none());
        assert!(!format!("{k:?}").contains(&B64.encode(k.secret())) && !String::from_utf8(f.bytes().unwrap()).unwrap().contains(PW));
        let odd = |change: &dyn Fn(&mut LockFile)| {
            let mut x = f.clone();
            change(&mut x);
            assert!(x.unlock(PW).is_none() && !x.is_from(&k));
        };
        odd(&|x| x.passes = 2);
        odd(&|x| x.mem = 65);
        odd(&|x| x.open = true);
        odd(&|x| x.id = "0123456789abcdef".into());
        odd(&|x| x.salt = B64.encode([7u8; 16]));
        // the word that the password is gone needs the key
        let gone = f.opened(&k).unwrap();
        assert!(gone.open && gone.is_from(&k) && !f.opened(&key()).unwrap().is_from(&k));
        assert_eq!((lock_name(&f.file_name()), lock_name(&gone.file_name())), (Some((f.id.clone(), false)), Some((f.id.clone(), true))));
        assert_eq!(lock_name("lock-0123456789abcdef (1).json"), Some(("0123456789abcdef".into(), false)));
        assert!(lock_name("0123456789abcdef.json").is_none() && lock_name("lock-0123.json").is_none());
    }

    /// Nothing is allocated for them: the numbers are looked at before Argon2 starts.
    #[test]
    fn a_lock_file_that_asks_for_too_much_is_refused_at_once() {
        let (f, _) = LockFile::make(PW, None).unwrap();
        let from = std::time::Instant::now();
        for (mem, passes) in [(u32::MAX, 1), (MEM.1 + 1, 1), (0, 1), (MEM.0 - 1, 1), (MEM.0, 0), (MEM.0, PASSES.1 + 1), (MEM.0, u32::MAX)] {
            assert!(LockFile { mem, passes, ..f.clone() }.unlock(PW).is_none());
        }
        assert!(from.elapsed().as_secs() < 2);
        assert_eq!(LockFile::parse(&vec![b' '; MAX_LOCK + 1]).unwrap_err(), BadFile::TooBig);
        for bad in ["", "{}", "[]", "{\"lock\":1}", "{\"kind\":\"hex-sync\",\"lock\":{\"id\":\"../../x\"}}"] {
            assert!(LockFile::parse(bad.as_bytes()).is_err());
        }
    }

    #[test]
    fn a_change_is_known_from_a_file_somebody_put_there() {
        let (f1, k1) = LockFile::make(PW, None).unwrap();
        let (f2, k2) = LockFile::make("second one", Some((&k1, &f1))).unwrap();
        let (f3, k3) = LockFile::make("third one!", Some((&k2, &f2))).unwrap();
        assert!(f2.follows(&k1) && f3.follows(&k1) && f3.follows(&k2) && !f3.follows(&k3) && !f1.follows(&k2));
        assert_eq!((f3.before(&k3), f1.before(&k1)), (Some(k2), None));
        let (fake, fk) = LockFile::make("somebody else", None).unwrap();
        assert!(!fake.follows(&k1));
        // links copied from the real file do not lead to the false one
        let copied = LockFile { links: f2.links.clone(), ..fake.clone() };
        assert!(!copied.follows(&k1));
        let (forged, _) = LockFile::make("x", Some((&Key { id: k1.id.clone(), ..fk }, &fake))).unwrap();
        assert!(!forged.follows(&k1));
        // changed very often: the oldest links go, the file stays small
        let (mut f, mut k) = (f1, k1);
        for _ in 0..MAX_LINKS + 5 {
            (f, k) = LockFile::make(PW, Some((&k, &f))).unwrap();
        }
        assert!(f.links.len() == MAX_LINKS && f.bytes().unwrap().len() < MAX_LOCK && LockFile::parse(&f.bytes().unwrap()).is_ok());
    }
}
