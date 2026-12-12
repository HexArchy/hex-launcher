# Hex Launcher add-ons

An add-on is a small package that adds one thing to Hex Launcher: a row on Home, an item in "Manage game" (Управление игрой), a list of
games for the library, a colour theme, or a few settings. Add-ons are built to be shared: the format, the permission model and the
registry index below are what a public marketplace will use later.

Quiet by design: the user sees them in **Settings > Add-ons** (Дополнения) as one row each, with a switch and a "…" menu (details,
permissions, remove). There is no store UI and no promotion inside the launcher.

## Contents

1. [Quick start](#quick-start)
2. [Package and manifest](#package-and-manifest)
3. [Permissions](#permissions)
4. [Extension points](#extension-points)
5. [The `hex` API](#the-hex-api)
6. [Settings schema](#settings-schema)
7. [Themes](#themes)
8. [Sandbox and limits](#sandbox-and-limits)
9. [Installing, updating, the registry](#installing-updating-the-registry)
10. [Testing](#testing)

## Quick start

```
my-addon/
  hexaddon.json
  main.js
```

`hexaddon.json`

```json
{
  "id": "dev.example.hello",
  "name": { "ru": "Привет", "en": "Hello" },
  "version": "1.0.0",
  "apiVersion": 1,
  "author": "You",
  "entry": "main.js",
  "permissions": ["home.sections"],
  "contributes": { "homeSections": [{ "id": "hi", "title": "Hello" }] }
}
```

`main.js`

```js
hex.on('home.section', async () => ({ items: [{ id: 'a', title: 'Hello from an add-on' }] }));
```

Put the folder into `%USERPROFILE%\.hex-launcher\addons\` (Settings > Add-ons > "Open the add-ons folder"), or use Settings > Add-ons >
"Install from a file or folder…". A new add-on starts **off** with nothing granted: open it, review the permissions, "Allow and turn on".

Two complete samples live in [`examples/addons/`](../examples/addons): `random-game` (a Home row with code and settings) and
`theme-dusk` (a theme, no code at all).

## Package and manifest

A package is a **folder** or a **`.hexaddon` file** (a zip with `hexaddon.json` at the top; a single top-level folder is accepted).

Allowed files: `.js`, `.json`, `.png`, `.jpg`, `.jpeg`, `.webp`, `.gif`, `.txt`, `.md`. Anything else (exe, dll, wasm, bat, ps1, lnk, svg, html)
refuses the whole package: **add-ons carry no native code**. Limits: 200 files, 2 MB per file, 8 MB in total, entry script up to 512 KB,
no `..` or absolute paths, no links. Files that start with `.` are ignored.

`hexaddon.json` (unknown fields are an error, so typos are caught):

| field | |
|---|---|
| `id` | reverse-dns, lower case, `a-z 0-9 -`, 2+ labels, up to 64: `dev.example.my-addon`. The folder name equals the id. |
| `name` | string or `{ "ru": "...", "en": "..." }` (up to 48 characters). The UI falls back to `en`, then to any language. |
| `version` | semantic version `1.2.3` or `1.2.3-beta.1`. |
| `apiVersion` | the `hex` API version the add-on is written for. This build speaks `1`; a higher number is refused ("needs a newer Hex Launcher"). |
| `author` | up to 64 characters. |
| `description` | optional, string or per-language map, up to 240 characters. |
| `icon` | optional, a png / jpg / webp inside the package. |
| `entry` | the script. Required when the add-on contributes home sections, game actions or library sources. Themes and settings need no code. |
| `permissions` | list, see below. Every contribution needs its own permission. |
| `contributes` | what it adds, see below. |

Strings shown to the user may always be a plain string or a per-language map.

## Permissions

Declared in the manifest, **shown to the user before the add-on is switched on, granted one by one and revocable at any time** (Settings >
Add-ons > the add-on > Permissions). The gate reads the grants on every call, so a revoked permission stops working at once. A call with
a permission that is declared but not granted fails with `denied`.

| permission | risk | gives |
|---|---|---|
| `storage` | low | `hex.storage.*` (private key-value store, quotas) |
| `notifications` | low | `hex.toast`, `hex.notify` |
| `games.read` | medium | `hex.games.list` (titles of the library), the game passed to game actions, `game` references in tiles |
| `home.sections` | low | rows on Home |
| `game.actions` | low | items in "Manage game" |
| `library.source` | low | games in the library |
| `theme` | low | colour themes |
| `launch.exe` | **high** | a library source / tile may name a program (`.exe`) to start. The only permission that reaches outside the sandbox. |
| `net:<host>` | medium | `hex.net.fetch` to this host over https, e.g. `net:api.example.com` or `net:*.example.com`. One entry per host. |

## Extension points

### Home sections

`contributes.homeSections: [{ "id": "random", "title": "..." }]`, permission `home.sections`, handler `home.section`.

The row appears in the section picker on Home next to "Continue", "Favourites"... Handler input `{ section, lang }`, answer
`{ items: [tile, ...] }` (or a bare array), up to 30 tiles:

```js
{ id: 'a', title: 'Text', subtitle: 'optional', art: 'img/a.png', launch: { url: 'https://example.com' }, game: 'steam:730' }
```

* `art`: an image inside the package, or a `data:image/png|jpeg|webp|gif;base64,...` url up to 150 KB. Other urls are dropped.
* `launch`: `{ url }` (schemes `https`, `http`, `steam`, `com.epicgames.launcher`, `goggalaxy`, `uplay`, `battlenet`) or, with `launch.exe`,
  `{ exe: 'C:\\Games\\x\\x.exe', args: '-windowed' }` (absolute drive path, no `..`, no `%`, no quotes).
* `game`: the id of a real library game (needs `games.read`). Hex then shows that game with its own art and behaviour.
* Without `launch` and `game`, activating the tile calls the handler `tile.activate` with `{ section, item }`. It may answer
  `{ toast: 'text' }`, `{ launch: { url } }` or `{ play: '<library game id>' }` (needs `games.read`).

### Game actions

`contributes.gameActions: [{ "id": "notes", "title": "..." }]`, permission `game.actions`, handler `game.action`.

One row per action in "Manage game", under the add-on's name. Input `{ action, game }`; `game` is `{ id, title, source, installed }` with
`games.read`, otherwise only `{ id }`. Answer: `{ toast }`, `{ launch }` or `{ play }` as above.

### Library sources

`contributes.librarySources: [{ "id": "list", "title": "..." }]`, permission `library.source`, handler `library.games`.

Input `{ source, lang }`, answer `{ items: [game, ...] }` up to 500. A game is a tile **with a required `launch`**. They appear in the
library like custom games (activating one starts its launch target); they have no game page, favourites or play statistics.

### Themes

See [Themes](#themes). Permission `theme`. No code needed.

### Settings page

See [Settings schema](#settings-schema). No permission needed.

### Notifications

`hex.toast(text)` and `hex.notify(title, body)` (permission `notifications`) show one quiet line at the bottom of the window, always prefixed with
the add-on's name. A burst of 3, then one per 10 seconds.

## The `hex` API

Add-on code runs in a Worker; the global `hex` is all it has. Every call returns a Promise and fails with an `Error` whose `code` is one of
`denied`, `disabled`, `unknown_method`, `bad_params`, `rate_limited`, `quota`, `net_denied`, `not_found`, `failed`.

| call | permission | |
|---|---|---|
| `hex.apiVersion` | | `1` |
| `hex.info()` | | `{ apiVersion, version }` |
| `hex.on(name, handler)` | | `home.section`, `game.action`, `library.games`, `tile.activate`. The handler may be async; it gets one object and returns plain JSON. |
| `hex.settings.get()` | | current values of the declared settings (defaults filled in) |
| `hex.storage.get(key)` | `storage` | value or `null` |
| `hex.storage.set(key, value)` | `storage` | any JSON; keys `[A-Za-z0-9._:-]`, up to 64 characters |
| `hex.storage.remove(key)` / `hex.storage.keys()` | `storage` | |
| `hex.toast(text)` | `notifications` | |
| `hex.notify(title, body?)` | `notifications` | |
| `hex.games.list()` | `games.read` | `[{ id, title, source, installed }]` (hidden games left out) |
| `hex.net.fetch(url, { method, headers, body })` | `net:<host>` | `{ status, ok, text, truncated, json() }` |

Storage quotas per add-on: 128 keys, 32 KB per value, 256 KB in total. It is deleted with the add-on.

`hex.net.fetch`: https only, port 443, no credentials in the url, the host must match a granted `net:` rule exactly (a leading `*.` matches
sub-domains), never an IP address or a local name, and the name must not resolve to a private address. GET or POST; body up to 16 KB (POST
only); headers limited to `Accept`, `Accept-Language`, `Content-Type`, `Authorization`, `X-Api-Key`, `If-None-Match`. **Redirects are not
followed** (the 3xx answer is returned), the answer is cut at 512 KB, the request may take 12 s.

Message protocol (for anyone building another host or a test harness): the host page talks to the sandbox frame with `postMessage`:

```
host  -> frame : { t: 'boot', code }                 start the worker with the add-on's script
frame -> host  : { t: 'frame' } { t: 'ready' } { t: 'fatal', error }
worker -> host : { t: 'call', id, method, params }   an add-on calling hex.*
host -> worker : { t: 'reply', id, ok, value | error: { code, message } }
host -> worker : { t: 'invoke', id, method, params } the host asking a handler
worker -> host : { t: 'result', id, ok, value | error }
```

The host takes the add-on's identity from the frame the message came from, never from the message.

## Settings schema

`contributes.settings` is a list of fields that Hex draws on the add-on's page (no add-on HTML is ever shown):

```json
{ "key": "count", "type": "number", "label": "How many", "description": "optional", "min": 3, "max": 12, "default": 5 }
{ "key": "installedOnly", "type": "toggle", "label": "Installed only", "default": true }
{ "key": "mode", "type": "choice", "label": "Mode", "options": [{ "value": "a", "label": "A" }, { "value": "b", "label": { "ru": "Б", "en": "B" } }], "default": "a" }
{ "key": "name", "type": "text", "label": "Name", "maxLength": 40 }
```

Keys: letters, digits, `_`, `-`, up to 32. At most 24 fields. Values are validated by the host on every change; the add-on reads them with
`hex.settings.get()`.

## Themes

`contributes.themes: [{ "id": "dusk", "name": "...", "vars": { ... } }]`, permission `theme`. **CSS variables only.** The allowed names:

| variable | value |
|---|---|
| `--bg-base`, `--bg-layer`, `--bg-plain`, `--bg-settings` | a colour `#rgb` or `#rrggbb` |
| `--accent`, `--accent-ink`, `--tint` | three channels `R G B`, 0-255 (for example `255 205 170`) |

Anything else (other names, `url(...)`, `;`, `{}`, other formats) makes the manifest invalid. The user picks an add-on theme in Settings >
Pictures > Theme; picking a built-in theme switches it off.

## Sandbox and limits

* **No native code.** Packages with executables or binary content are refused at install.
* **Isolation.** The script runs in a Worker inside `<iframe sandbox="allow-scripts">` served from the `hexaddon://` protocol with its own
  CSP (`default-src 'none'; connect-src 'none'; script-src 'self' blob:; worker-src blob:`). The frame has an opaque origin: no access to the
  launcher's page, storage, cookies, or Tauri IPC. Network globals are also removed inside the worker. The only way out is `postMessage`
  to the host, which checks the sender frame.
* **Capabilities per call.** All `hex.*` calls go through one gate (`AddonHost::call` in `crates/hex-addons`): add-on exists and is on,
  method known, permission declared **and** granted, rate limit, parameter shape, quota.
* **Display data is data.** Tiles, games and results are reduced to plain text, an image from the package and a checked launch target.
  The UI sets text with `textContent`; an add-on cannot inject markup, styles or scripts.
* **Rate limits** (token buckets, per add-on): 20 calls/s (burst 40), 5 writes/s, notifications a burst of 3 then 1 per 10 s, 1 fetch per 2 s (burst 5).
* **Timeouts and the UI.** The worker is a separate thread, so a busy loop cannot freeze the launcher. Every host request has a timeout
  (5 s; start-up 6 s). On a timeout or a crash the frame is removed (killing the worker). Three such strikes within ten minutes
  **switch the add-on off** and the add-on's row says why. An add-on that is off costs nothing: no frame, no worker, no timers.
* **No filesystem.** An add-on sees only its own storage; the host reads only images from its package (served by `hexaddon://`).

## Installing, updating, the registry

Local install: a folder or a `.hexaddon` file, from Settings > Add-ons, or just drop a folder into the add-ons folder. Everything is
checked **before** anything is written (paths, sizes, file types, manifest, entry). A sibling file `<name>.hexaddon.sha256` (the hash,
first 64 hex characters) is verified when present. Re-installing an add-on is an update: grants are kept as far as the new manifest
still declares them; new permissions need a new grant.

### Registry index (marketplace-ready, hidden)

Nothing in the UI talks to a registry yet. The contract is implemented and tested in `crates/hex-addons/src/registry.rs`, and the app
exposes two commands behind a hidden flag (`HEX_ADDONS_REGISTRY=https://.../index.json`): `addons_check_updates` and `addons_update`.

```json
{
  "format": 1,
  "publishers": { "hexarchy": { "name": "HexArchy", "keys": ["<base64 ed25519 public key, 32 bytes>"] } },
  "addons": [
    { "id": "dev.example.thing", "name": "Thing", "publisher": "hexarchy",
      "versions": [
        { "version": "1.2.0", "apiVersion": 1, "url": "https://downloads.example.com/thing-1.2.0.hexaddon",
          "sha256": "<64 hex>", "size": 12345, "signature": "<base64 ed25519, 64 bytes>" }
      ] }
  ]
}
```

* Downloads are https only. `latest_compatible` picks the highest version whose `apiVersion` this Hex speaks (pre-releases only if
  nothing else exists); `check_updates` compares with the installed versions.
* The archive's **sha-256** must match (and `size`, when given).
* The **signature** is ed25519 over the UTF-8 text `hexaddon/1\n<id>\n<version>\n<sha256 lower-case hex>`. It binds the archive to
  this id and this version, so a validly signed old archive cannot be offered as a newer one or under another id. It must verify with
  one of the publisher's listed keys, otherwise the package is refused. It counts as **verified** only when that key is also in Hex's
  trusted set (`BUILTIN_TRUSTED_KEYS`, later also the user's own); the registry flow requires verified.
* Install runs the same package checks as a local install.

## Testing

* `cargo test -p hex-addons`: manifest validation, permission gating, the message API (storage, notify, fetch rules), quotas, rate limits,
  strikes, themes, settings schema, package safety (zip-slip, native code, sizes), signatures and index parsing, and that the bundled
  examples are valid.
* UI: `ui/mock.js` mirrors every `addons_*` command (`ui/mockaddons.js`) with three sample add-ons; design flags `#noaddons` (empty list)
  and `#addonslow` (an add-on that never answers). Route `#settings/addons`.
