# Store sign-ins on the user's second computer

Code: `crates/hex-accounts/src/handover/` (protocol, keys, proof), `crates/hex-app/src/signins.rs` (folder, windows, clock),
`ui/js/parts/signinrows.js` and `ui/js/parts/wizbring.js`. No real account was used while building it: what a store does with a
second session is marked *confirmed* (written in the source named) or *assumed*.

## What each store allows

| Store | What Hex keeps | Refresh key | Two devices with the same key | A second session of its own | On the new device |
|---|---|---|---|---|---|
| Steam | web token of about a day; the credential is the cookie profile of the window | single use on renewal: "the old refresh token will become invalid" (confirmed, [1]) | one of them is signed out sooner or later | none documented from web cookies | **signed in by hand** (QR with the phone) |
| Epic | access and refresh key of the launcher client | new one with every use (confirmed, [2]) | not tried, not needed | yes: `oauth/exchange` gives a one-time code of 5 minutes for a new session (confirmed, [2][3]); that both stay alive is assumed from how Legendary starts games | **by itself** |
| GOG | access and refresh key of the Galaxy client | the answer carries a new one (confirmed, [4]); whether the old one ends is not documented | unknown | the site in our window is still signed in and gives a new code (assumed) | **by itself**, else by hand |
| Xbox (friends) | Microsoft refresh key | old keys stay valid, 90 days, bound to user and client, not to a device (confirmed for the Microsoft identity platform [5], assumed for `login.live.com`) | works | a new code from our window, without the choice of an account (assumed) | **by itself**, else by hand |
| EA (beta) | a short key read from the site; cookies | none | - | none | **by hand** |
| itch.io | butler keeps it, not Hex | - | - | not looked for | **by hand** |
| Battle.net, Riot, Ubisoft, Amazon, Rockstar | nothing: Hex has no sign-in there | - | - | - | nothing to move |

Terms: Steam's Subscriber Agreement (1.C) forbids to "reveal, share or otherwise allow others to use" the account and says nothing
about several computers of the same person. The agreements of Epic and GOG could not be opened from here (HTTP 403) and were **not
read**. The transfer is therefore made for the user's own devices only, and the page says so before the code is typed.

Sources: [1] DoctorMcKay/node-steam-session, README, `renewRefreshToken`. [2] derrod/legendary, `api/egs.py`; MixV2/EpicResearch,
`exchange_code.md`. [3] LeleDerGrasshalmi/FortniteEndpointsDocumentation, `Authentication/ExchangeCode`, `GrantTypes`, `Kill`.
[4] gogapidocs, `auth`; heroic-gogdl, `auth.py`. [5] MicrosoftDocs/entra-docs, `refresh-tokens.md`.

## The design, and why this one

* **(b) Sign-ins that are always synced, end-to-end encrypted**: rejected. Two devices would spend the same single-use keys and
  sign each other out, the secrets of every store would lie in the cloud for good, and a lost device would keep getting new ones.
* **(c) Only the list of accounts**: safe, but the user signs in everywhere once more. Kept for the stores where nothing better is possible.
* **(a) One transfer, confirmed with a code**: chosen, with one change: never a *copy* of a key. The old device asks the store for a
  **second session** and sends that one. Each computer renews its own key and neither can sign the other out.

So the answer is (a) + (c). The new device shows a code. The user types it on the device that is signed in; typing is the
confirmation. That device makes the second sessions, **proves** them (same account, renew own, renew new, renew own again: `apart.rs`) and puts one
sealed file into the folder. If a store ends one session because of the other, the device that had the sign-in keeps a working one and
only the name of the store is sent. The new device takes the file in, deletes both files, and shows what is left to sign in to in one list.

## Protection

* Code: 12 characters, 60 random bits, only on the screen and in the vault. Argon2id (64 MiB, 3 passes) turns it into two keys, so
  guessing offline from a copy of the request costs 2^60 runs of that.
* `ask-*.json`: one-time X25519 public key, XChaCha20-Poly1305 with the first key. `give-*.json`: HPKE (RFC 9180, PSK mode,
  X25519-HKDF-SHA256, ChaCha20-Poly1305) for that public key and the second key. The private key is deleted after use: old copies in the
  history of the cloud stay closed even for somebody who learns the code later.
* Everything outside the sealed part (kind, version, step, id, time, name of the asking computer) is covered by the seal. The folder shows
  that a transfer took place, when, and that name. Not which stores or accounts.
* Single use: the old device answers an id once, the new one opens only the answer to its open request, and the sign-ins and the end of
  the request are written in one step. Valid for three days, by the clock of each device (a day of difference is allowed).
* The algorithms and their cost belong to `format: 1`. A newer format is refused with "update Hex".
* Crates: `hpke`, `argon2`, `chacha20poly1305`. No published paid audit of `hpke` is known; it is the widely used Rust implementation.
* Codes and keys are in `accounts.dat` (DPAPI, Keychain, Secret Service). Without protected storage nothing starts.

## Limits

* The user can be talked into typing a stranger's code. A stranger also needs write access to the folder; the dialog warns. The name in a
  request is the stranger's text: marks that hide or turn text are cut out, and a code that stands in the name itself is refused.
* Whoever can write to the folder can stop a transfer: delete files, fill the folder (200 files are read), or plant requests that are only
  noise. The same person can delete the "sign out there" note each time Hex writes it; the page then keeps saying that the computer has not answered.
* A second session that was made but never arrived (the write failed, another store did not answer, the request ran out) stays open at the
  store until it expires. Nobody has its key.
* Keys are not wiped from the memory of the running Hex, like all other sign-ins there.
* **Removing a computer** leaves a sealed note. Hex there signs out when it is opened with the transfer turned on. It cannot reach a computer that
  is lost, stays off, or whose folder is not synced. There only the store helps: Epic and Microsoft have "sign out everywhere", for the
  others change the password.
* A device that only received sign-ins has no web session for GOG and Xbox: from there to a third computer those two go by hand.
* The store programs (Steam, Epic Games Launcher, ...) keep their own sign-in. Hex neither reads nor moves it.
* The optional Steam Web API key is not moved.

## To try by hand with real accounts

Two computers, for each of Epic, GOG and Xbox: transfer, then use both for two days (Epic keys last 8 hours) and check that neither asks to
sign in again; remove the second one and check that it signs out and the first one does not.
