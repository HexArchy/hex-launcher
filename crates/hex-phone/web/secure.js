// The phone's half of the encryption: the same steps as crates/hex-phone/src/crypto.rs. The primitives are noble's, the order of them is RFC 9180
// (HPKE, PSK mode, X25519, HKDF-SHA256, ChaCha20-Poly1305, sender side).
import { x25519, chacha20poly1305, sha256, hmac, extract, expand } from './vendor/noble.js';

const utf8 = new TextEncoder();
const INFO = utf8.encode('hex-phone/1');
const KEM = [0x4b, 0x45, 0x4d, 0, 0x20]; // "KEM", X25519 with HKDF-SHA256
const SUITE = [0x48, 0x50, 0x4b, 0x45, 0, 0x20, 0, 1, 0, 3]; // "HPKE", then KEM, KDF and cipher
const NONE = new Uint8Array(0);

export const PAIR_ID = 'pair';

export function join(...parts) {
  const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
  let at = 0;
  for (const p of parts) {
    out.set(p, at);
    at += p.length;
  }
  return out;
}

export const fromHex = (s) => Uint8Array.from(s.match(/../g) || [], (x) => parseInt(x, 16));
export const toHex = (b) => Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('');
export const fromB64 = (s) => Uint8Array.from(atob(s), (c) => c.charCodeAt(0));
export const toB64 = (b) => btoa(String.fromCharCode(...b));

const labeled = (suite, label, data) => join(utf8.encode('HPKE-v1'), suite, utf8.encode(label), data);
const ext = (suite, salt, label, ikm) => extract(sha256, labeled(suite, label, ikm), salt);
const exp = (suite, prk, label, info, n) => expand(sha256, prk, join([0, n], labeled(suite, label, info)), n);

export const codeKey = (code) => hmac(sha256, utf8.encode('hex-phone/1/code'), utf8.encode(code));

/** What people type instead of what is written: Crockford's rules. '' = not a code. */
export function cleanCode(s) {
  const c = s.toUpperCase().replace(/[\s-]/g, '').replace(/O/g, '0').replace(/[İIL]/g, '1');
  return /^[0-9A-HJKMNP-TV-Z]{8}$/.test(c) ? c : '';
}

/** `secret`: only for tests, the one-time private key. */
export function greet(hostKey, id, psk, text, secret = crypto.getRandomValues(new Uint8Array(32))) {
  const enc = x25519.getPublicKey(secret);
  // throws for a key of small order
  const dh = x25519.getSharedSecret(secret, hostKey);
  const shared = exp(KEM, ext(KEM, NONE, 'eae_prk', dh), 'shared_secret', join(enc, hostKey), 32);
  const idBytes = utf8.encode(id);
  const context = join([1], ext(SUITE, NONE, 'psk_id_hash', idBytes), ext(SUITE, NONE, 'info_hash', INFO));
  const start = ext(SUITE, shared, 'secret', psk);
  const key = exp(SUITE, start, 'key', context, 32);
  const nonce = exp(SUITE, start, 'base_nonce', context, 12);
  const out = exp(SUITE, start, 'exp', context, 32);
  return {
    enc,
    sealed: chacha20poly1305(key, nonce, idBytes).encrypt(utf8.encode(text)),
    device: exp(SUITE, out, 'sec', utf8.encode('device'), 32),
    session: exp(SUITE, out, 'sec', utf8.encode('session'), 32),
  };
}

const nonceOf = (n) => {
  const b = new Uint8Array(12);
  new DataView(b.buffer).setBigUint64(4, BigInt(n));
  return b;
};

/** The two directions of one session. */
export function channel(session, salt, sid) {
  const c2s = hmac(sha256, session, join(utf8.encode('c2s'), salt));
  const s2c = hmac(sha256, session, join(utf8.encode('s2c'), salt));
  let n = 0;
  return {
    /** The body of a request; `open` reads the answer to exactly this one. */
    seal(text) {
      const nonce = nonceOf(++n);
      // steps of 256 bytes: the length of what is typed does not show
      const plain = utf8.encode(text);
      const padded = new Uint8Array(Math.ceil(plain.length / 256) * 256).fill(32);
      padded.set(plain);
      return { body: join(sid, nonce.subarray(4), chacha20poly1305(c2s, nonce, sid).encrypt(padded)), open: (b) => chacha20poly1305(s2c, nonce, sid).decrypt(b) };
    },
  };
}
