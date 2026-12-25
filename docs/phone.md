# Hex on the phone

A page that Hex itself serves in the home network. The phone's camera opens it from a QR code; there is no app, no cloud and no account.
Code: `crates/hex-phone` (server, protocol, page), `crates/hex-app/src/phone.rs` (what the app answers, the Settings commands),
`crates/hex-platform/src/lan.rs` (addresses and the kind of network), `ui/js/phone.js` and `ui/js/parts/phonerows.js` (the TV side).

## What it does

* Steers Hex: a touch pad (swipe = one step, tap = confirm), Back, volume.
* Types into the text field that has the focus in Hex.
* Shows the library with covers (the installed games; the others at the end on request, and in a search), starts an installed game, shows the user's own note of a game and lets it be changed.
* Shows a screenshot or a clip that somebody sent to it at the PC ("To the phone" in the gallery), to be saved with the phone's own long press, or with the button under it.
* Shows "Play next" as one line above the games once there is a game in it. It opens the list: a row is dragged by its handle; a tap on the handle brings two arrows instead. A game is added or taken off in its sheet.
* While a game runs: only looking (which game, for how long), the note, volume, and sleep / shut down after a question.

It never sends keys to a game or to any other program: a step from the phone is an event for Hex's own page (`dispatch` in `input.js`), not a
key press of the system. It never opens, reads or ends a process.

## Who might attack, and what stands in the way

| # | Threat | Answer |
|---|---|---|
| 1 | Somebody else in the same Wi-Fi finds the port | The port answers with a page without any data. Everything else needs a paired device: a random 256-bit key per phone, proven with every message. |
| 2 | They guess the pairing code | A code exists only while Settings > Phone and other PCs > Phone shows it: 3 minutes, one phone, 5 wrong tries, then it is dead and the user has to ask for a new one. 8 characters, 40 random bits. |
| 3 | They listen to the Wi-Fi | Everything after loading the page is encrypted. The keys come from an X25519 exchange that also needs the code (HPKE in PSK mode, RFC 9180), so a recording does not help even when the short code is learned later. |
| 4 | Replay of recorded traffic | Every message carries a number and is accepted once. Session keys also depend on 16 random bytes of the PC, so an old greeting gives a session nobody has the keys of. |
| 5 | A website open in the phone's or the PC's browser sends requests to Hex | `Host` must be the exact address and port the connection came in on, `Origin` must be the same, the body type is one a foreign page may not send without asking, and there is no CORS answer. Without the key nothing would come of it anyway. No cookies exist, so there is nothing a browser would add by itself. |
| 6 | DNS rebinding (a foreign name that points at the PC) | The `Host` check: names are refused, only the literal address is served. |
| 7 | The page is shown inside another page | `frame-ancestors 'none'`, `X-Frame-Options`, `Cross-Origin-Resource-Policy`. |
| 8 | A stolen or lent phone | "Remove" in Settings > Phone and other PCs > Phone ends its session at once and forgets its key. A phone not seen for 90 days is forgotten by itself. What a phone can do is bounded by the list of commands below. |
| 9 | A public network (hotel, cafe) | Hex does not listen on a network Windows calls public. It listens only on private IPv4 addresses (RFC 1918) of Ethernet and Wi-Fi adapters, never on all addresses, and drops callers from outside the adapter's own subnet. Addresses are looked at again every few seconds. |
| 10 | Many or slow connections | 32 connections in total, 10 per caller, 8 KB of headers, 16 KB of body, 5 seconds for a whole request, 60 commands a second per phone. The rest of Hex never waits for this server. |
| 11 | A hostile *paired* phone or a stolen key | The list of commands is fixed and checked in Rust: no command for files, programs, settings, accounts; hidden games are never listed, shown, named or started. `sent` takes a number, not a name, and knows only what was sent to this phone at the PC in the last ten minutes: a phone cannot ask for a picture, list the gallery or learn that there is one. |
| 12 | A child answers its own question, or one answer is used twice | Only a phone with "Answers the child" may, which is off for every phone and needs a parent's PIN in a grown-up profile; the others are not even told the question. The answer names the question by 128 random bits, counts once, for five minutes, and only as what was asked for (time, or this one game). A recorded answer is refused like any replay (4). |
| 13 | A child uses the opened port as a way around its profile | In a child's profile the server knows two commands, `wait` and `answer`. No code can be shown, so no phone comes in; no phone can be removed or given rights; the parent's list is read and never written. The port is open only while a question waits. |

Off by default. Nothing listens until the switch is on.

## What cannot be promised

Plain HTTP is the only thing a phone opens without a warning when there is no public name and no certificate. The encryption above protects against
people who *listen*. It does not protect against somebody who can *change* traffic in the home network while the page loads (a taken-over
router, ARP spoofing): they could send the phone another page and read the code from it. They would then have what a paired phone has, the short
list of commands, not the PC. A Wi-Fi with a password and no strangers in it is the assumption, and Settings says so.

The address of the PC and the fact that a phone talks to Hex are visible to others in the network. The name of the PC is not on the page before pairing.

The key of the phone lies in the storage of its browser. Someone who can unlock the phone can use the page. Safari forgets the storage of a site
that was not opened for a week of use; then the phone is paired again. The same is true when the router gives the PC another address.

A browser keeps that key per address and port and knows nothing else about the PC. So whatever answers at `http://192.168.1.20:47815` when the
page is opened again gets the key: a computer with that address in another Wi-Fi, or a program of another Windows user on the same PC that took the
port first (Hex then moves to the next one). Back in the home network that key is good for the list of commands until the phone is removed.
Only a certificate, or an app instead of a page, would cure this. Rule for the user: do not open the page in other networks; if it happened, remove the phone and pair it again.

Somebody in the network can always be a nuisance: use up the five tries of a code while it is on the screen (Hex shows a new one), or hold the 32
connections with several addresses. The remote then does not answer; the rest of Hex does not notice.

## Pairing

1. Settings > Phone and other PCs > Phone shows a QR code: `http://<address>:<port>/#k=<code>`. The part after `#` is never sent by a browser. The page takes it out of the
   address line and the history entry at once; the code is dead after its use anyway. Without a camera the address and the code are typed.
2. The page asks for the PC's public key (`GET /key`; new with every start of the server) and sends one HPKE message in PSK mode
   (X25519, HKDF-SHA256, ChaCha20-Poly1305). The pre-shared key is derived from the code. Inside: a name for the list ("iPhone").
3. Both sides take two secrets out of the HPKE context (`export`): the device key, kept from now on, and the session secret.
4. Later visits do the same exchange with the device key in place of the code. So a stolen device key does not open old recordings.

Session keys: `HMAC-SHA256(session secret, "c2s" | "s2c" + 16 random bytes of the PC)`. Message: session id (16), number (8, also the nonce),
ChaCha20-Poly1305 text. The answer uses the other key and the number of its question. Requests are padded to steps of 256 bytes, so the
length of what is typed does not show.

A new session takes the place of the phone's old one only after its first valid message, so a replayed greeting does not throw anybody out.

Cryptography on the PC: the crates that already carry the sign-in transfer (`hpke`, `chacha20poly1305`) and the MCP handshake (`hmac`, `sha2`). On the phone:
`crypto.subtle` does not exist on plain HTTP pages, so the page brings the `noble` libraries (MIT, no dependencies; version and how the file is made: `crates/hex-phone/web/vendor/README.md`).

The devices (`phone.bin` in the folder of the profile) are sealed with the OS secret store (`Sealer`), like the store sign-ins. The switch and the port are in `phone.json` beside it.
No key, code, or typed text is ever logged.

## Commands

| Command | Allowed when |
|---|---|
| `wait` state of Hex (with the ids of "Play next"), held open up to 25 s until something changes; with the link the user sent from "Guides and maps", if any | always; the link only shows (a tap opens it), is `https://` or left out, goes after 3 hours, and is gone at once if its game becomes hidden |
| `games`, `game`, `cover` | always; hidden games and switched-off stores do not exist here |
| `nav` up, down, left, right, ok, back | Hex is in front, no game runs, the screen is on the list of open screens; elsewhere only `back` |
| `text` into the focused field | Hex is in front, no game runs, the field is still the same one |
| `play` an installed, visible game | no game runs |
| `next` the "Play next" list; `place` puts one game into it, before another or last, or takes it off | always, a running game included: it changes only this order. Hidden games and switched-off stores are not in the list and cannot be named, not even as the neighbour (the same answer as for an unknown id); with ten games in it a new one is refused |
| `note` writes the user's note of a game: plain text, 1000 characters | always, a running game included; not for hidden games (the same answer as for an unknown id), and only where the PC itself lets the profile write one (`set_game_note` in `family/gate.rs`), so never from a child's profile. The phone names the text it began with; if the PC has another one by now, nothing is written and the phone gets that one |
| `volume`, `mute` | always |
| `sent` one piece of something sent to this phone, `got` done with it | always; only numbers that `wait` told this phone |
| `power` sleep, shutdown | in two steps: the first answer is a question with a one-time number valid for 20 s, the second sends it back |
| `leave` | always: the phone forgets itself |
| `answer` a child's question: 15 or 30 minutes, this game, or no | only in a child's profile, by a phone that may, once per question |

## Pictures and clips from the PC

"To the phone" is in the menu of a picture while a phone has the page open. It is a push: the choice is made at the PC, the phone's part is to fetch what was put in
its box (`crates/hex-phone/src/sent.rs`). The next answer to `wait` names it (number, game, file name, type, size), the page fetches it in pieces of 1 MB through the
same encrypted session as everything else and keeps it in its memory until the sheet is closed. Nothing is written on the PC, no address of a picture exists that could be opened
without the session, and nothing leaves the home network.

* **Limits**: a picture 8 MB (one over 6 MB, such as a 4K PNG, goes as a JPEG of the same size in pixels; an HDR one as the ordinary copy the gallery shows), a clip 200 MB as MP4 or MOV: the phone holds
  it in memory, and a page over plain HTTP may not write to the phone's storage by itself. WebM and the piecewise recordings of Steam are not sent; the menu or a message says so.
* **Life**: 10 things for each phone, 10 minutes, gone earlier when the phone says it has them, is removed, or the server stops. A clip that changes on the disk meanwhile is not sent on.
* **Who**: not a child's profile. Whatever changes who may see what (a PIN, another profile, a locked Hex) empties all boxes. A picture of a hidden game can be sent by the one who sees it at the PC; neither the title nor the file name goes with it.

Never tried on a real iPhone or Android phone yet: the long press on such a picture, and what "Save" does there with a clip.

A report to the developer ("Report a bug") can be written from the phone, but the yes to sending it is given on the PC.

Open screens: Home, the library, a game's page, the store, update notes, search, statistics, trophies, "What to play", filters. On every other screen (settings, accounts,
"Manage game", questions of stores, menus, updates), and on every screen added later until it is put on the list in
`crates/hex-phone/src/policy.rs`, the phone can only go back (which answers the assistant's "start this game?" with no; questions of stores and updates do not even take that). There, text may still be typed into a field somebody opened at the PC, because a long key is
exactly what one does not want to type with a gamepad; the phone does not see what is in such a field and cannot confirm it.

The page of Hex says which screen is open (`phone_report`), Rust decides. The page checks once more when the step arrives: steps sent in a burst are
all decided on the same report, and the first of them may have led to a hidden game or to a question.

Profiles: the phone sees what the active profile sees, which is also what the TV shows. Paired phones belong to the profile they were paired in: with
another profile active they are not let in and are not listed. In a child's profile there is only "A child's question", below.

## A child's question

A child's profile keeps the phone out: nothing listens there. One thing is excepted. When the time is over, or a game is not allowed, the child can press
"Ask a parent". If a grown-up profile **with a PIN** has the phone switched on and a phone in it that may answer, Hex opens the page of that profile (its port, its list
of phones) until the answer comes, five minutes at most. The page then shows the question and nothing else: no library, no remote, no volume. In every
other case the PIN is asked on the PC, which also stays possible while the phone is asked.

* The right belongs to a phone, not to the pairing: a phone paired as a remote may well be the child's own.
* Nothing is sent to the phone. Its page has to be open, or be opened, in the home network: Hex has no server that could wake it.
* After a "no" the phone is not asked again for ten minutes, also when Hex is closed and started again.
* An answer never vouches for the clock of the PC, as a parent with the PIN in front of it does: whoever set the clock back gets the 15 minutes and no more.
* With several grown-up profiles the first one that has such a phone is asked.

Not promised: a parent's unlocked phone in the child's hand answers, and so does its key, if somebody gets it in one of the ways named under "What cannot be promised". What comes of it is
15 or 30 minutes or one game, until a parent looks. And as everywhere in the family part, a child who runs its own programs as the same user of the system is not held by it.

## Back

The phone's Back (button or edge swipe) closes the open sheet, then the "Play next" list, then does what the browser does (`web/back.js`): one history entry for each open layer,
taken away when the layer is closed in another way. A note that was begun is kept, as after a tap beside the sheet.

## When the connection is gone

The page tries again by itself as long as it can be seen: at once, then after 2, 4, 8 and from then on every 15 seconds, each try 10 seconds at most. It says what may be wrong in one line, after about
half a minute that a new code may be needed (the PC got another address). When the phone wakes up or reports another network, the old question is dropped and a new greeting is sent, so a restart of Hex
in between is not noticed. A note that is being written stays on the screen, in the memory of the page only. A hidden page asks nothing.

The page speaks the language of Hex (all twelve; Russian and English are in the page, the words of the other ten are loaded when needed) and remembers it for the moments without a connection; before the first pairing it is the language of the phone.

## Windows Firewall

The first time a program listens, Windows asks whether to allow it. Settings says so before the switch is used. Hex never adds or changes a
firewall rule. If the question was answered with "no", the phone cannot reach the page; Settings names the place in Windows where that is changed.

## Systems

On a network Windows calls public, Settings > Phone and other PCs > Phone shows one sentence and a button to the page of Windows where that is changed (with a cable the page of the cable, else the network overview). Hex never changes it.
The kind of network (private / public) is known on Windows only. macOS and Linux answer "not known", then only the address rules hold and Settings says so.
