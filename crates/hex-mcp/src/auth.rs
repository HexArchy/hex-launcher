//! Who may talk to the app: a random per-install token, kept DPAPI-protected on disk, never sent over the pipe.
//!
//! Handshake (one text line each way, before any MCP traffic):
//! 1. server -> `HEX-MCP/1 <nonce_s>`
//! 2. client -> `<nonce_c> <proof_c>` with `proof_c = HMAC-SHA256(token, "client|nonce_s|nonce_c")`
//! 3. server -> `OK <proof_s>` with `proof_s = HMAC-SHA256(token, "server|nonce_s|nonce_c")`, or `ERR` and the pipe closes.
//!
//! The proofs are checked in constant time on both sides, so a process that squatted the pipe name learns nothing and the
//! companion refuses to forward a single byte to it.

use hmac::{Hmac, Mac};
use sha2::Sha256;
use std::path::{Path, PathBuf};

pub const HELLO: &str = "HEX-MCP/1";
const TOKEN_FILE: &str = "mcp-token.bin";
const MAX_LINE: usize = 256;

pub fn random_hex(bytes: usize) -> String {
    let mut b = vec![0u8; bytes];
    getrandom::fill(&mut b).expect("the OS random generator is unavailable");
    hex(&b)
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// A fresh token: 256 random bits, hex.
pub fn generate_token() -> String {
    random_hex(32)
}

/// Equality that takes the same time wherever the first difference is.
pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    let mut diff = a.len() ^ b.len();
    for i in 0..a.len().max(b.len()) {
        diff |= (*a.get(i).unwrap_or(&0) ^ *b.get(i).unwrap_or(&0)) as usize;
    }
    diff == 0
}

fn mac(token: &str, role: &str, ns: &str, nc: &str) -> String {
    let mut m = <Hmac<Sha256> as Mac>::new_from_slice(token.as_bytes()).expect("HMAC takes any key length");
    m.update(role.as_bytes());
    m.update(b"|");
    m.update(ns.as_bytes());
    m.update(b"|");
    m.update(nc.as_bytes());
    hex(&m.finalize().into_bytes())
}

pub fn client_proof(token: &str, ns: &str, nc: &str) -> String {
    mac(token, "client", ns, nc)
}
pub fn server_proof(token: &str, ns: &str, nc: &str) -> String {
    mac(token, "server", ns, nc)
}

fn is_nonce(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Server side of step 2: the client's line against the token. `Err` carries no detail on purpose.
pub fn check_client_line(line: &str, token: &str, ns: &str) -> Result<String, Refused> {
    let mut it = line.trim_end().split(' ');
    let (Some(nc), Some(proof), None) = (it.next(), it.next(), it.next()) else { return Err(Refused) };
    if !is_nonce(nc) {
        return Err(Refused);
    }
    if ct_eq(proof.as_bytes(), client_proof(token, ns, nc).as_bytes()) {
        Ok(server_proof(token, ns, nc))
    } else {
        Err(Refused)
    }
}

/// The client line was not accepted (no detail on purpose).
#[derive(Debug, PartialEq, Eq)]
pub struct Refused;

/// Client side of step 1: the nonce out of the server's greeting.
pub fn parse_hello(line: &str) -> Option<String> {
    let (h, n) = line.trim_end().split_once(' ')?;
    (h == HELLO && is_nonce(n)).then(|| n.to_string())
}

/// Reads one line of at most [`MAX_LINE`] bytes byte by byte, so nothing past the handshake is consumed.
pub async fn read_line<R: tokio::io::AsyncRead + Unpin>(r: &mut R) -> std::io::Result<String> {
    use tokio::io::AsyncReadExt;
    let mut out = Vec::new();
    loop {
        let b = r.read_u8().await?;
        if b == b'\n' {
            break;
        }
        if out.len() >= MAX_LINE {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "handshake line too long"));
        }
        out.push(b);
    }
    String::from_utf8(out).map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidData, "handshake is not text"))
}

/// Failed handshakes are slowed down: after `MAX_FAILS` in `WINDOW`, new connections are refused until the window passes.
pub struct Throttle {
    fails: std::collections::VecDeque<std::time::Instant>,
}
impl Throttle {
    pub const MAX_FAILS: usize = 5;
    pub const WINDOW: std::time::Duration = std::time::Duration::from_secs(60);
    pub fn new() -> Throttle {
        Throttle { fails: Default::default() }
    }
    fn trim(&mut self, now: std::time::Instant) {
        while self.fails.front().is_some_and(|t| now.duration_since(*t) > Self::WINDOW) {
            self.fails.pop_front();
        }
    }
    pub fn blocked(&mut self, now: std::time::Instant) -> bool {
        self.trim(now);
        self.fails.len() >= Self::MAX_FAILS
    }
    pub fn failed(&mut self, now: std::time::Instant) {
        self.trim(now);
        self.fails.push_back(now);
    }
}
impl Default for Throttle {
    fn default() -> Self {
        Self::new()
    }
}

// ---- the token on disk (DPAPI, current Windows user)

#[cfg(windows)]
mod dpapi {
    #![allow(unsafe_code, reason = "Windows DPAPI calls")]
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};
    const ENTROPY: &[u8] = b"HexLauncher.mcp.v1";

    fn blob(b: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_ptr() as *mut u8 }
    }
    pub fn protect(plain: &[u8]) -> Option<Vec<u8>> {
        let (input, entropy) = (blob(plain), blob(ENTROPY));
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        // SAFETY: the pointers are valid for the call; the output is copied, then freed with LocalFree.
        unsafe {
            if CryptProtectData(&input, std::ptr::null(), &entropy, std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out) == 0
                || out.pbData.is_null()
            {
                return None;
            }
            let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
            LocalFree(out.pbData as *mut core::ffi::c_void);
            Some(v)
        }
    }
    pub fn unprotect(sealed: &[u8]) -> Option<Vec<u8>> {
        let (input, entropy) = (blob(sealed), blob(ENTROPY));
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        // SAFETY: as above.
        unsafe {
            if CryptUnprotectData(&input, std::ptr::null_mut(), &entropy, std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out) == 0
                || out.pbData.is_null()
            {
                return None;
            }
            let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
            LocalFree(out.pbData as *mut core::ffi::c_void);
            Some(v)
        }
    }
}
#[cfg(not(windows))]
mod dpapi {
    pub fn protect(_: &[u8]) -> Option<Vec<u8>> {
        None
    }
    pub fn unprotect(_: &[u8]) -> Option<Vec<u8>> {
        None
    }
}

/// The token file of one data root.
pub struct TokenStore {
    path: PathBuf,
}

impl TokenStore {
    pub fn new(root: &Path) -> TokenStore {
        TokenStore { path: root.join(TOKEN_FILE) }
    }

    /// The stored token, if the file is there and this Windows user can unseal it.
    pub fn read(&self) -> Option<String> {
        let sealed = std::fs::read(&self.path).ok()?;
        let t = String::from_utf8(dpapi::unprotect(&sealed)?).ok()?;
        (t.len() == 64 && t.bytes().all(|b| b.is_ascii_hexdigit())).then_some(t)
    }

    /// The stored token, or a new one written now.
    pub fn load_or_create(&self) -> std::io::Result<String> {
        match self.read() {
            Some(t) => Ok(t),
            None => self.rotate(),
        }
    }

    /// A new token replaces the old one (every old copy stops working).
    pub fn rotate(&self) -> std::io::Result<String> {
        let t = generate_token();
        let sealed = dpapi::protect(t.as_bytes()).ok_or_else(|| std::io::Error::other("cannot protect the token with Windows DPAPI"))?;
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = self.path.with_extension("tmp");
        std::fs::write(&tmp, sealed)?;
        std::fs::rename(&tmp, &self.path)?;
        Ok(t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constant_time_compare() {
        assert!(ct_eq(b"abc", b"abc"));
        assert!(!ct_eq(b"abc", b"abd"));
        assert!(!ct_eq(b"abc", b"abcd"));
        assert!(!ct_eq(b"", b"a"));
    }

    #[test]
    fn handshake_accepts_the_right_token_only() {
        let token = generate_token();
        let ns = random_hex(16);
        let nc = random_hex(16);
        let line = format!("{nc} {}", client_proof(&token, &ns, &nc));
        assert_eq!(check_client_line(&line, &token, &ns), Ok(server_proof(&token, &ns, &nc)));
        let other = generate_token();
        assert!(check_client_line(&line, &other, &ns).is_err(), "wrong token");
        assert!(check_client_line(&line, &token, &random_hex(16)).is_err(), "proof is bound to the server nonce (no replay)");
        for bad in
            ["", "x", "zz yy", &nc.clone(), &format!("{nc} {} extra", client_proof(&token, &ns, &nc)), &format!("short {}", client_proof(&token, &ns, &nc))]
        {
            assert!(check_client_line(bad, &token, &ns).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn hello_parsing() {
        let n = random_hex(16);
        assert_eq!(parse_hello(&format!("{HELLO} {n}")), Some(n.clone()));
        assert_eq!(parse_hello(&format!("HEX-MCP/2 {n}")), None);
        assert_eq!(parse_hello("HEX-MCP/1 nothex"), None);
    }

    #[test]
    fn failed_attempts_are_throttled() {
        let mut t = Throttle::new();
        let t0 = std::time::Instant::now();
        for _ in 0..Throttle::MAX_FAILS {
            assert!(!t.blocked(t0));
            t.failed(t0);
        }
        assert!(t.blocked(t0));
        assert!(!t.blocked(t0 + Throttle::WINDOW + std::time::Duration::from_secs(1)));
    }

    #[cfg(windows)]
    #[test]
    fn token_file_is_sealed_and_rotates() {
        let dir = std::env::temp_dir().join(format!("hex-mcp-test-{}", random_hex(4)));
        let s = TokenStore::new(&dir);
        assert!(s.read().is_none());
        let a = s.load_or_create().unwrap();
        assert_eq!(s.read().as_deref(), Some(a.as_str()));
        assert!(!std::fs::read(dir.join(TOKEN_FILE)).unwrap().windows(a.len()).any(|w| w == a.as_bytes()), "not plain text on disk");
        let b = s.rotate().unwrap();
        assert_ne!(a, b);
        assert_eq!(s.read().as_deref(), Some(b.as_str()));
        let _ = std::fs::remove_dir_all(dir);
    }
}
