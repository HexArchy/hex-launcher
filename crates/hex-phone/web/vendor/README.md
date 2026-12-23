# noble.js

X25519, ChaCha20-Poly1305, SHA-256, HMAC and HKDF for the phone page. Pages on plain HTTP have no `crypto.subtle`.

* `@noble/curves` 2.5.2, `@noble/ciphers` 2.5.0, `@noble/hashes` 2.5.1 (MIT, Paul Miller), no other dependencies.
* Joined, not minified, so it can be read and compared:

```
npm install @noble/curves@2.5.2 @noble/ciphers@2.5.0 @noble/hashes@2.5.1 esbuild
npx esbuild entry.js --bundle --format=esm --target=es2020 --tree-shaking=true --legal-comments=inline --outfile=noble.js
```

`entry.js`:

```js
export { x25519 } from "@noble/curves/ed25519.js";
export { chacha20poly1305 } from "@noble/ciphers/chacha.js";
export { sha256 } from "@noble/hashes/sha2.js";
export { hmac } from "@noble/hashes/hmac.js";
export { extract, expand } from "@noble/hashes/hkdf.js";
```

Never edited by hand. `tests/js/phone.test.mjs` and `crates/hex-phone/src/crypto.rs` check the same recorded greeting (`crates/hex-phone/tests/vectors.json`) from both sides: the `hpke` crate opens what this file seals.
