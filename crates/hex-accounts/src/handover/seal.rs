//! The files of a sign-in transfer and how they are sealed. Nothing here is our own cryptography: Argon2id turns the code into
//! keys, XChaCha20-Poly1305 seals the request, HPKE (RFC 9180, X25519, PSK mode) seals the answer.
//!
//! * The code (12 characters, 60 random bits) is only ever on the screen of the new device and in the hands of the user.
//! * `ask`: the one-time public key of the new device, sealed with the code. A wrong code or a changed file does not open.
//! * `give`: the sign-ins, for that public key AND the code. The private key never leaves the new device and is deleted after
//!   use, so a copy in the history of the cloud stays closed even for somebody who learns the code later.
//! * `bye` / `done`: "sign out there" and its answer, sealed with a key both devices took out of the HPKE context.
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use hpke::{Deserializable, Kem as _, OpModeR, OpModeS, PskBundle, Serializable};
use serde::{Deserialize, Serialize};

type Kem = hpke::kem::X25519HkdfSha256;
type Kdf = hpke::kdf::HkdfSha256;
type Cipher = hpke::aead::ChaCha20Poly1305;

/// Version of the files. The cost of Argon2 and every algorithm belong to it, nothing of that is read from a file.
pub const FORMAT: u32 = 1;
const KIND: &str = "hex-signin";
const LINK: &[u8] = b"hex-signin/1/link";
pub const MAX_LABEL: usize = 40;

/// Argon2id: 64 MiB, three passes. The unit tests use less, one of them checks the real cost.
#[cfg(not(test))]
const COST: (u32, u32) = (64 * 1024, 3);
#[cfg(test)]
const COST: (u32, u32) = (64, 1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SealError {
    /// The code does not fit, or somebody changed the request.
    WrongCode,
    /// Cut, changed, still copying, or not for this device.
    Damaged,
    /// Written by a newer Hex.
    Newer,
    /// The system has no random numbers or not enough memory.
    System,
}
type Result<T> = std::result::Result<T, SealError>;

fn random<const N: usize>() -> Result<[u8; N]> {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).map_err(|_| SealError::System)?;
    Ok(b)
}

pub fn random_id() -> Result<String> {
    Ok(random::<16>()?.iter().map(|b| format!("{b:02x}")).collect())
}

/// Crockford's alphabet: no I, L, O, U.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const CODE_LEN: usize = 12;

fn as_code(c: char) -> char {
    match c.to_ascii_uppercase() {
        'O' => '0',
        'I' | 'L' => '1',
        c => c,
    }
}

/// What the user carries from one screen to the other.
#[derive(Clone, PartialEq, Eq)]
pub struct Code(String);

impl Code {
    pub fn new() -> Result<Code> {
        Ok(Code(random::<CODE_LEN>()?.iter().map(|b| ALPHABET[usize::from(b & 31)] as char).collect()))
    }

    /// As people type it: any case, spaces or dashes anywhere, O for 0, I or L for 1.
    pub fn parse(s: &str) -> Option<Code> {
        let mut out = String::new();
        for c in s.chars().filter(|c| !c.is_whitespace() && !matches!(c, '-' | '–' | '—')).map(as_code) {
            if !c.is_ascii() || !ALPHABET.contains(&(c as u8)) || out.len() == CODE_LEN {
                return None;
            }
            out.push(c);
        }
        (out.len() == CODE_LEN).then_some(Code(out))
    }

    /// `ABCD-EFGH-JKMN`
    pub fn shown(&self) -> String {
        format!("{}-{}-{}", &self.0[..4], &self.0[4..8], &self.0[8..])
    }

    /// (key of the request, pre-shared key of the answer)
    fn keys(&self, salt: &[u8], cost: (u32, u32)) -> Result<([u8; 32], [u8; 32])> {
        let params = argon2::Params::new(cost.0, cost.1, 1, Some(64)).map_err(|_| SealError::System)?;
        let mut out = [0u8; 64];
        argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params)
            .hash_password_into(self.0.as_bytes(), salt, &mut out)
            .map_err(|_| SealError::System)?;
        let (mut a, mut b) = ([0u8; 32], [0u8; 32]);
        a.copy_from_slice(&out[..32]);
        b.copy_from_slice(&out[32..]);
        Ok((a, b))
    }
}

impl std::fmt::Debug for Code {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Code(<redacted>)")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Step {
    Ask,
    Give,
    Bye,
    Done,
}

/// One file in the folder. Everything outside `body` is readable for whoever has the folder, and protected against changes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct File {
    kind: String,
    format: u32,
    pub step: Step,
    /// 32 hex digits: the request, and later the link between the two devices.
    pub id: String,
    /// Unix seconds.
    pub at: i64,
    /// Name of the computer that asks (`ask` only).
    #[serde(default)]
    pub label: String,
    /// `ask`: salt of the code; `give`: the HPKE encapsulated key.
    #[serde(default)]
    salt: String,
    #[serde(default)]
    nonce: String,
    body: String,
}

impl File {
    fn new(step: Step, id: &str, at: i64, label: &str) -> File {
        File { kind: KIND.into(), format: FORMAT, step, id: id.into(), at, label: label.into(), salt: String::new(), nonce: String::new(), body: String::new() }
    }

    /// `Ok(None)`: not a file of ours.
    pub fn parse(bytes: &[u8]) -> Result<Option<File>> {
        let v: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| SealError::Damaged)?;
        if v.get("kind").and_then(|k| k.as_str()) != Some(KIND) {
            return Ok(None);
        }
        if v.get("format").and_then(|f| f.as_u64()).unwrap_or(0) > u64::from(FORMAT) {
            return Err(SealError::Newer);
        }
        let f: File = serde_json::from_value(v).map_err(|_| SealError::Damaged)?;
        let ok = f.format == FORMAT && f.id.len() == 32 && f.id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) && f.label == clean_label(&f.label);
        if ok {
            Ok(Some(f))
        } else {
            Err(SealError::Damaged)
        }
    }

    pub fn bytes(&self) -> Vec<u8> {
        serde_json::to_vec_pretty(self).unwrap_or_default()
    }

    /// What the seal covers besides the content. The label is last: it is the only free text.
    fn head(&self) -> Vec<u8> {
        format!("{KIND}/{}/{:?}\n{}\n{}\n{}", self.format, self.step, self.id, self.at, self.label).into_bytes()
    }

    fn seal_with(mut self, key: &[u8; 32], plain: &[u8]) -> Result<File> {
        let nonce = random::<24>()?;
        let head = self.head();
        let sealed =
            XChaCha20Poly1305::new(key.into()).encrypt(XNonce::from_slice(&nonce), Payload { msg: plain, aad: &head }).map_err(|_| SealError::System)?;
        (self.nonce, self.body) = (B64.encode(nonce), B64.encode(sealed));
        Ok(self)
    }

    fn open_with(&self, key: &[u8; 32]) -> Result<Vec<u8>> {
        let nonce: [u8; 24] = raw(&self.nonce)?;
        let body = B64.decode(&self.body).map_err(|_| SealError::Damaged)?;
        XChaCha20Poly1305::new(key.into()).decrypt(XNonce::from_slice(&nonce), Payload { msg: &body, aad: &self.head() }).map_err(|_| SealError::Damaged)
    }
}

/// Also without the marks that turn text around or hide in it: the name comes from a file anybody with the folder can write.
pub fn clean_label(s: &str) -> String {
    let hidden = |c: char| matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}');
    s.chars().filter(|c| !c.is_control() && !hidden(*c)).take(MAX_LABEL).collect::<String>().trim().to_string()
}

fn raw<const N: usize>(s: &str) -> Result<[u8; N]> {
    B64.decode(s).ok().and_then(|v| v.try_into().ok()).ok_or(SealError::Damaged)
}

/// The secrets of the device that asked, until the answer is here. Kept in the vault only.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Waiting {
    pub id: String,
    pub at: i64,
    code: String,
    private: String,
    psk: String,
    /// The request itself, to put it back when it gets lost in the cloud.
    ask: String,
}

impl std::fmt::Debug for Waiting {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Waiting").field("id", &self.id).field("at", &self.at).finish_non_exhaustive()
    }
}

impl Waiting {
    pub fn code(&self) -> String {
        Code::parse(&self.code).map(|c| c.shown()).unwrap_or_default()
    }
    pub fn ask_file(&self) -> &[u8] {
        self.ask.as_bytes()
    }
}

/// New device: a code and the request that goes with it.
pub fn ask(label: &str, now: i64) -> Result<Waiting> {
    ask_as(|_| label.to_string(), now)
}

pub(super) fn ask_as(label: impl FnOnce(&str) -> String, now: i64) -> Result<Waiting> {
    let (code, id, salt) = (Code::new()?, random_id()?, random::<16>()?);
    let (key, psk) = code.keys(&salt, COST)?;
    let (private, public) = Kem::gen_keypair();
    let mut f = File::new(Step::Ask, &id, now, &clean_label(&label(&code.shown())));
    f.salt = B64.encode(salt);
    let f = f.seal_with(&key, &public.to_bytes())?;
    let ask = String::from_utf8(f.bytes()).map_err(|_| SealError::System)?;
    Ok(Waiting { id, at: now, code: code.0, private: B64.encode(private.to_bytes()), psk: B64.encode(psk), ask })
}

/// The request after the right code was typed: proof that this public key is the one of the screen the user looks at.
pub struct Opened {
    id: String,
    public: [u8; 32],
    psk: [u8; 32],
}

/// Old device: opens a request with the typed code.
pub fn open_ask(f: &File, code: &Code) -> Result<Opened> {
    if f.step != Step::Ask {
        return Err(SealError::Damaged);
    }
    // the code comes from the other screen. One that stands in the name was put there by whoever wants it typed.
    if f.label.chars().map(as_code).filter(char::is_ascii_alphanumeric).collect::<String>().contains(&code.0) {
        return Err(SealError::WrongCode);
    }
    let (key, psk) = code.keys(&raw::<16>(&f.salt)?, COST)?;
    let public = f.open_with(&key).map_err(|_| SealError::WrongCode)?.try_into().map_err(|_| SealError::Damaged)?;
    Ok(Opened { id: f.id.clone(), public, psk })
}

/// A key both devices share from now on; it opens nothing but `bye` and `done`.
pub type LinkKey = [u8; 32];

/// Old device: seals `plain` for the device that asked.
pub fn give(to: &Opened, plain: &[u8], now: i64) -> Result<(File, LinkKey)> {
    let mut f = File::new(Step::Give, &to.id, now, "");
    let head = f.head();
    let public = <Kem as hpke::Kem>::PublicKey::from_bytes(&to.public).map_err(|_| SealError::Damaged)?;
    let psk = PskBundle::new(&to.psk, to.id.as_bytes()).map_err(|_| SealError::System)?;
    let (enc, mut ctx) = hpke::setup_sender::<Cipher, Kdf, Kem>(&OpModeS::Psk(psk), &public, &head).map_err(|_| SealError::Damaged)?;
    let sealed = ctx.seal(plain, &head).map_err(|_| SealError::System)?;
    let mut link = [0u8; 32];
    ctx.export(LINK, &mut link).map_err(|_| SealError::System)?;
    (f.salt, f.body) = (B64.encode(enc.to_bytes()), B64.encode(sealed));
    Ok((f, link))
}

/// New device: opens the answer to its own request.
pub fn open_give(w: &Waiting, f: &File) -> Result<(Vec<u8>, LinkKey)> {
    if f.step != Step::Give || f.id != w.id {
        return Err(SealError::Damaged);
    }
    let bad = |_| SealError::Damaged;
    let private = <Kem as hpke::Kem>::PrivateKey::from_bytes(&raw::<32>(&w.private)?).map_err(bad)?;
    let enc = <Kem as hpke::Kem>::EncappedKey::from_bytes(&raw::<32>(&f.salt)?).map_err(bad)?;
    let psk = raw::<32>(&w.psk)?;
    let mode = OpModeR::Psk(PskBundle::new(&psk, w.id.as_bytes()).map_err(bad)?);
    let head = f.head();
    let mut ctx = hpke::setup_receiver::<Cipher, Kdf, Kem>(&mode, &private, &enc, &head).map_err(bad)?;
    let plain = ctx.open(&B64.decode(&f.body).map_err(|_| SealError::Damaged)?, &head).map_err(bad)?;
    let mut link = [0u8; 32];
    ctx.export(LINK, &mut link).map_err(bad)?;
    Ok((plain, link))
}

/// `bye` or `done` of a link.
pub fn note(step: Step, id: &str, key: &LinkKey, now: i64) -> Result<File> {
    File::new(step, id, now, "").seal_with(key, b"{}")
}

pub fn note_is_real(f: &File, key: &LinkKey) -> bool {
    matches!(f.step, Step::Bye | Step::Done) && f.open_with(key).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;

    fn file(w: &Waiting) -> File {
        File::parse(w.ask_file()).unwrap().unwrap()
    }

    #[test]
    fn a_code_is_read_the_way_people_type_it() {
        let c = Code::new().unwrap();
        assert_ne!(c, Code::new().unwrap());
        let s = c.shown();
        assert_eq!((s.len(), Code::parse(&s)), (14, Some(c.clone())));
        assert_eq!(Code::parse(&format!("  {} ", s.to_lowercase().replace('-', " "))), Some(c));
        assert_eq!(Code::parse("OIL0-1234-5678"), Code::parse("0110 1234 5678"));
        for bad in ["", "1234", "1234-5678-ABC", "1234-5678-ABCDE", "1234-5678-ABCU", "1234-5678-АВСЕ", "1234-5678-AB*D"] {
            assert_eq!(Code::parse(bad), None, "{bad}");
        }
        assert!(!format!("{:?}", Code::new().unwrap()).contains('-'));
    }

    #[test]
    fn the_right_code_brings_the_secret_over_and_both_sides_share_a_link() {
        let w = ask("Mac\u{7} mini", NOW).unwrap();
        let f = file(&w);
        assert_eq!((f.label.as_str(), f.at), ("Mac mini", NOW));
        let to = open_ask(&f, &Code::parse(&w.code()).unwrap()).unwrap();
        let (g, link) = give(&to, b"TOKEN-1", NOW + 5).unwrap();
        let g = File::parse(&g.bytes()).unwrap().unwrap();
        assert_eq!(open_give(&w, &g).unwrap(), (b"TOKEN-1".to_vec(), link));
        for bytes in [w.ask_file().to_vec(), g.bytes()] {
            let s = String::from_utf8(bytes).unwrap();
            assert!(!s.contains("TOKEN-1") && !s.contains(&w.code) && !s.contains(&w.code()) && !s.contains(&w.psk) && !s.contains(&w.private));
        }
        assert!(!format!("{w:?}").contains(&w.code));
        let bye = note(Step::Bye, &w.id, &link, NOW).unwrap();
        assert!(note_is_real(&bye, &link) && !note_is_real(&bye, &[7; 32]));
        let mut turned = bye;
        turned.step = Step::Done;
        assert!(!note_is_real(&turned, &link), "one note cannot be passed off as the other");
    }

    #[test]
    fn a_wrong_code_and_a_foreign_answer_open_nothing() {
        let (w, other) = (ask("A", NOW).unwrap(), ask("A", NOW).unwrap());
        assert_eq!(open_ask(&file(&w), &Code::parse(&other.code()).unwrap()).err(), Some(SealError::WrongCode));
        let to = open_ask(&file(&other), &Code::parse(&other.code()).unwrap()).unwrap();
        let (g, _) = give(&to, b"x", NOW).unwrap();
        assert_eq!(open_give(&w, &g).err(), Some(SealError::Damaged));
        // somebody with the folder knows the id, but neither the public key nor the code
        let mut forged = g;
        forged.id = w.id.clone();
        assert_eq!(open_give(&w, &forged).err(), Some(SealError::Damaged));
        // the right public key alone is not enough either
        let mine = open_ask(&file(&w), &Code::parse(&w.code()).unwrap()).unwrap();
        let (g, _) = give(&Opened { psk: [0; 32], ..mine }, b"x", NOW).unwrap();
        assert_eq!(open_give(&w, &g).err(), Some(SealError::Damaged));
    }

    #[test]
    fn every_changed_or_cut_file_is_refused() {
        let w = ask("PC", NOW).unwrap();
        let code = Code::parse(&w.code()).unwrap();
        let (g, _) = give(&open_ask(&file(&w), &code).unwrap(), b"secret", NOW).unwrap();
        let change = |f: &File, k: &str, v: serde_json::Value| {
            let mut j = serde_json::to_value(f).unwrap();
            j[k] = v;
            File::parse(&serde_json::to_vec(&j).unwrap())
        };
        let flip = |s: &str| {
            let mut b = B64.decode(s).unwrap();
            b[3] ^= 1;
            serde_json::Value::from(B64.encode(b))
        };
        for (k, v) in [
            ("at", (NOW + 1).into()),
            ("label", "Other".into()),
            ("salt", flip(&file(&w).salt)),
            ("nonce", flip(&file(&w).nonce)),
            ("body", flip(&file(&w).body)),
        ] {
            let f = change(&file(&w), k, v).unwrap().unwrap();
            assert!(open_ask(&f, &code).is_err(), "{k}");
        }
        for (k, v) in [("at", (NOW + 1).into()), ("salt", flip(&g.salt)), ("body", flip(&g.body))] {
            assert!(open_give(&w, &change(&g, k, v).unwrap().unwrap()).is_err(), "{k}");
        }
        let bytes = g.bytes();
        for n in 0..bytes.len() - 1 {
            assert!(File::parse(&bytes[..n]).is_err(), "cut at {n}");
        }
        assert_eq!(change(&g, "format", 2.into()).err(), Some(SealError::Newer));
        assert_eq!(change(&g, "format", 0.into()).err(), Some(SealError::Damaged));
        assert_eq!(clean_label("a\u{202e}b\u{200b}c"), "abc");
        assert!(change(&g, "id", "../x".into()).is_err() && change(&g, "label", "a\nb".into()).is_err());
        assert!(File::parse(b"{\"kind\":\"hex-sync\"}").unwrap().is_none());
    }

    /// The cost is part of the format: a change would make every open request unreadable.
    #[test]
    fn the_real_cost_of_the_code_is_fixed() {
        let c = Code::parse("ABCD-EFGH-JKMN").unwrap();
        let (a, b) = c.keys(&[1; 16], (64 * 1024, 3)).unwrap();
        assert_ne!(a, b);
        assert_eq!((a, b), c.keys(&[1; 16], (64 * 1024, 3)).unwrap());
        assert_ne!(a, c.keys(&[2; 16], (64 * 1024, 3)).unwrap().0);
        assert_ne!(a, c.keys(&[1; 16], (64 * 1024, 2)).unwrap().0);
    }
}
