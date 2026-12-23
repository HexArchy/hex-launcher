//! Keys and seals. Nothing here is our own cryptography: HPKE (RFC 9180, X25519, HKDF-SHA256, ChaCha20-Poly1305, PSK mode) for the greeting,
//! HMAC-SHA256 to split the session secret, ChaCha20-Poly1305 for the messages.
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};
use hmac::{Hmac, Mac};
use hpke::{Deserializable, Kem as _, OpModeR, PskBundle, Serializable};
use sha2::Sha256;

type Kem = hpke::kem::X25519HkdfSha256;
type Kdf = hpke::kdf::HkdfSha256;
type Cipher = hpke::aead::ChaCha20Poly1305;

pub type Key = [u8; 32];
pub const PAIR_ID: &str = "pair";
const INFO: &[u8] = b"hex-phone/1";

pub fn random<const N: usize>() -> Option<[u8; N]> {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).ok()?;
    Some(b)
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn mac(key: &[u8], parts: &[&[u8]]) -> Key {
    // HMAC takes a key of any length
    #[allow(clippy::expect_used, reason = "cannot fail")]
    let mut m = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("any key length");
    for p in parts {
        m.update(p);
    }
    m.finalize().into_bytes().into()
}

/// The pre-shared key of the pairing greeting. The code is short, and may be: it only counts together with the X25519 exchange,
/// and a wrong one costs a try.
pub fn code_key(code: &str) -> Key {
    mac(b"hex-phone/1/code", &[code.as_bytes()])
}

/// The key pair of this run of the server. Never written anywhere.
pub struct HostKey {
    private: <Kem as hpke::Kem>::PrivateKey,
    public: Key,
}

/// What both sides know after a greeting.
pub struct Opened {
    pub text: Vec<u8>,
    /// Takes the place of the code from the next visit on.
    pub device: Key,
    pub session: Key,
}

impl HostKey {
    pub fn new() -> HostKey {
        let (private, public) = Kem::gen_keypair();
        HostKey { private, public: public.to_bytes().into() }
    }

    pub fn public(&self) -> &Key {
        &self.public
    }

    /// `id`: [`PAIR_ID`] or the id of a device. None: wrong code or key, or damaged.
    pub fn open(&self, id: &str, psk: &Key, enc: &[u8], sealed: &[u8]) -> Option<Opened> {
        let enc = <Kem as hpke::Kem>::EncappedKey::from_bytes(enc).ok()?;
        let mode = OpModeR::Psk(PskBundle::new(psk, id.as_bytes()).ok()?);
        let mut ctx = hpke::setup_receiver::<Cipher, Kdf, Kem>(&mode, &self.private, &enc, INFO).ok()?;
        let text = ctx.open(sealed, id.as_bytes()).ok()?;
        let (mut device, mut session) = ([0u8; 32], [0u8; 32]);
        ctx.export(b"device", &mut device).ok()?;
        ctx.export(b"session", &mut session).ok()?;
        Some(Opened { text, device, session })
    }
}

impl Default for HostKey {
    fn default() -> Self {
        Self::new()
    }
}

/// The two keys of a session. `salt` is made by the PC for each session: a repeated greeting ends in keys nobody has.
#[derive(Clone)]
pub struct SessionKeys {
    c2s: Key,
    s2c: Key,
}

impl SessionKeys {
    pub fn new(session: &Key, salt: &[u8; 16]) -> SessionKeys {
        SessionKeys { c2s: mac(session, &[b"c2s", salt]), s2c: mac(session, &[b"s2c", salt]) }
    }

    pub fn open(&self, sid: &[u8; 16], seq: u64, sealed: &[u8]) -> Option<Vec<u8>> {
        ChaCha20Poly1305::new((&self.c2s).into()).decrypt(&nonce(seq), Payload { msg: sealed, aad: sid }).ok()
    }

    pub fn seal(&self, sid: &[u8; 16], seq: u64, plain: &[u8]) -> Option<Vec<u8>> {
        ChaCha20Poly1305::new((&self.s2c).into()).encrypt(&nonce(seq), Payload { msg: plain, aad: sid }).ok()
    }
}

/// Unique per key: a number is accepted once, and its answer is sealed once with the other key.
fn nonce(seq: u64) -> Nonce {
    let mut n = [0u8; 12];
    n[4..].copy_from_slice(&seq.to_be_bytes());
    n.into()
}

/// The phone's half, for tests of the server (the real one is web/secure.js).
#[doc(hidden)]
pub mod client {
    use super::*;
    use hpke::OpModeS;

    pub struct Greeting {
        pub enc: Vec<u8>,
        pub sealed: Vec<u8>,
        pub device: Key,
        pub session: Key,
    }

    pub fn greet(public: &[u8], id: &str, psk: &Key, text: &[u8]) -> Option<Greeting> {
        let public = <Kem as hpke::Kem>::PublicKey::from_bytes(public).ok()?;
        let (enc, mut ctx) = hpke::setup_sender::<Cipher, Kdf, Kem>(&OpModeS::Psk(PskBundle::new(psk, id.as_bytes()).ok()?), &public, INFO).ok()?;
        let sealed = ctx.seal(text, id.as_bytes()).ok()?;
        let (mut device, mut session) = ([0u8; 32], [0u8; 32]);
        ctx.export(b"device", &mut device).ok()?;
        ctx.export(b"session", &mut session).ok()?;
        Some(Greeting { enc: enc.to_bytes().to_vec(), sealed, device, session })
    }

    /// The same seals with the two keys swapped.
    pub fn keys(session: &Key, salt: &[u8; 16]) -> SessionKeys {
        let k = SessionKeys::new(session, salt);
        SessionKeys { c2s: k.s2c, s2c: k.c2s }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_greeting_needs_the_right_code_key_and_id() {
        let host = HostKey::new();
        let g = client::greet(host.public(), PAIR_ID, &code_key("ABCD2345"), b"hi").unwrap();
        let o = host.open(PAIR_ID, &code_key("ABCD2345"), &g.enc, &g.sealed).unwrap();
        assert_eq!((o.text.as_slice(), o.device, o.session), (&b"hi"[..], g.device, g.session));
        assert_ne!(o.device, o.session);
        assert!(host.open(PAIR_ID, &code_key("ABCD2346"), &g.enc, &g.sealed).is_none(), "wrong code");
        assert!(host.open("other", &code_key("ABCD2345"), &g.enc, &g.sealed).is_none(), "another id");
        assert!(HostKey::new().open(PAIR_ID, &code_key("ABCD2345"), &g.enc, &g.sealed).is_none(), "another PC or another start");
        assert!(host.open(PAIR_ID, &code_key("ABCD2345"), &[0; 32], &g.sealed).is_none(), "a point of small order");
        assert!(host.open(PAIR_ID, &code_key("ABCD2345"), &g.enc[..31], &g.sealed).is_none());
    }

    /// What web/secure.js made from the same keys: the page and the server speak the same language.
    #[test]
    fn the_page_and_the_server_agree() {
        let v: serde_json::Value = serde_json::from_str(include_str!("../tests/vectors.json")).unwrap();
        let bytes = |k: &str| -> Vec<u8> {
            let s = v[k].as_str().unwrap();
            (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
        };
        let private = <Kem as hpke::Kem>::PrivateKey::from_bytes(&bytes("hostPrivate")).unwrap();
        let host = HostKey { public: Kem::sk_to_pk(&private).to_bytes().into(), private };
        let o = host.open(PAIR_ID, &code_key(v["code"].as_str().unwrap()), &bytes("enc"), &bytes("sealed")).unwrap();
        assert_eq!(o.text, v["text"].as_str().unwrap().as_bytes());
        assert_eq!((o.device.to_vec(), o.session.to_vec()), (bytes("device"), bytes("session")));
        let m = bytes("message");
        let (sid, seq) = (m[..16].try_into().unwrap(), u64::from_be_bytes(m[16..24].try_into().unwrap()));
        let plain = SessionKeys::new(&o.session, &bytes("salt").try_into().unwrap()).open(&sid, seq, &m[24..]).unwrap();
        assert_eq!((plain.len(), String::from_utf8(plain).unwrap().trim_end()), (256, v["command"].as_str().unwrap()));
    }

    #[test]
    fn messages_are_bound_to_session_number_and_direction() {
        let (s, salt, sid) = ([7u8; 32], [1u8; 16], [2u8; 16]);
        let (pc, phone) = (SessionKeys::new(&s, &salt), client::keys(&s, &salt));
        let m = phone.seal(&sid, 5, b"x").unwrap();
        assert_eq!(pc.open(&sid, 5, &m).unwrap(), b"x");
        assert!(pc.open(&sid, 6, &m).is_none());
        assert!(pc.open(&[3; 16], 5, &m).is_none());
        assert!(phone.open(&sid, 5, &m).is_none(), "a question is no answer");
        assert!(SessionKeys::new(&s, &[9; 16]).open(&sid, 5, &m).is_none(), "another session of the same greeting");
    }
}
