# Hex Launcher add-ons

An add-on is a small package that adds one thing to Hex Launcher: a row on Home, an item in "Manage game" (Управление игрой), a list of
games for the library, a colour theme, or a few settings. Add-ons are built to be shared: the format, the permission model and the
registry index below are what a public marketplace will use later.

Quiet by design: the user sees them in **Settings > Add-ons** (Дополнения) as one row each, with a switch and a "…" menu (details,
permissions, remove). There is no store UI and no promotion inside the launcher.

## Contents

1. [Your first add-on in ten minutes](#your-first-add-on-in-ten-minutes)
   ([when something does not work](#when-something-does-not-work), [versions and compatibility](#versions-and-compatibility),
   [events](#events), [a store of your own](#a-store-of-your-own))
2. [Package and manifest](#package-and-manifest)
3. [Permissions](#permissions)
4. [Extension points](#extension-points)
5. [The `hex` API](#the-hex-api)
6. [Settings schema](#settings-schema)
7. [Themes](#themes)
8. [Replacing an integration](#replacing-an-integration)
9. [Rich capabilities and the UI kit](#rich-capabilities-and-the-ui-kit)
10. [Sandbox and limits](#sandbox-and-limits)
11. [Security model](#security-model)
12. [Installing, updating, the registry](#installing-updating-the-registry)
13. [Testing](#testing)
14. [Planned](#planned)

## Your first add-on in ten minutes

You need Hex Launcher and a text editor. No build step, no packages, no account.

1. **Switch developer mode on.** Settings > Add-ons > For developers > Developer mode. It is off by default, and switching it off again
   also stops every add-on that runs from a folder.
2. **Create the add-on.** "New add-on…" on the same page: type a name, then the full path of a new or empty folder, for example `D:\addons\hello`. Hex
   writes a working example there and connects it.
3. **Allow it.** The add-on's page opens. "Allow and turn on" grants what the manifest asks for, here one row on Home. Permissions work
   in developer mode exactly as they do for everybody.
4. **Look at it.** On Home go to the last tile (Library) and press Down, or click the arrow that opens the rows. For everybody else the row is
   off until they turn it on in Settings > Home.
5. **Change it.** Open `main.js`, change a title, save. Within a second or two Hex says it restarted the add-on, and the row is new. No version
   bump and no reinstall. If Hex refuses the new files (a mistake in the manifest, a file type that is not allowed), it says why and the last good
   version keeps running. A mistake inside the script is not seen at that point: the script does not start, and the Log says where.
   Files are not looked at while the window is hidden or a game is in front.
6. **See what it does.** For developers > the add-on > Log shows `hex.log.*`, `console.*`, errors with the line in your file, and how
   many rows, library games and store games Hex dropped from your answers.
7. **Share it.** "Check" lists mistakes and how to fix them. "Make a .hexaddon file" writes `<id>-<version>.hexaddon` and its `.sha256` next to
   your folder. Change `id` and `author` in the manifest first: `dev.example...` is a placeholder. With a new `id` it is another add-on for
   Hex: use "Run from a folder…" again, and "Remove from Hex" for the old one.

What is in the folder:

| file | |
|---|---|
| `hexaddon.json` | the manifest: who you are, what you add, what you ask for |
| `main.js` | your code; the one global is `hex` |
| `hexaddon.d.ts`, `jsconfig.json`, `hexaddon.schema.json` | completion and checks in editors such as VS Code. Never packed. |

The same files are in [`sdk/`](../sdk). Samples to copy from, in [`examples/addons/`](../examples/addons):

| sample | shows |
|---|---|
| `forgotten-games` | a Home row from the library, a setting, an event |
| `theme-fjord`, `theme-dusk` | a theme, no code at all |
| `mock-store` | a store backend with simulated downloads: install, drive choice, pause, cancel, move, update, uninstall |
| `random-game` | a Home row written for API 1 |
| `ea-fix` | replacing a built-in integration |

To try one, copy it out of the repository and use "Run from a folder…".

### When something does not work

| you see | it means |
|---|---|
| The folder is listed under "Could not be read" | the reason is on the row. Most often: a folder dropped into the add-ons folder must be **named like its `id`**. "Run from a folder…" accepts any name. |
| `... is not in "permissions" of hexaddon.json` | add it to `permissions` in `hexaddon.json` |
| `... is not granted by the user` | the user has not allowed it. `hex.permissions.has(name)` tells without failing. |
| `needs "apiVersion": 2` | the manifest says 1 and asks for a permission that came with API 2 |
| The row is not on Home | an installed add-on's row is off until the user turns it on in Settings > Home |
| A tile is missing | Log says how many entries were dropped and shows one. Usually an `id` with spaces or used twice, no `title`, or more than 30 tiles. A library game is also dropped when Hex does not open its `launch`; a tile stays and only loses it. |
| "Hex did not open this link" (Hex не открыл эту ссылку) | the `launch` is a store link that does more than show a page, see [Links and programs](#links-and-programs) |
| `api_version` | a call that came with API 2, and the manifest says 1. Write `"apiVersion": 2`. |
| `rate_limited` | too many calls, see [Sandbox and limits](#sandbox-and-limits). Load a list once, not per game. |
| `... is not listed in "contributes.events"` | declare the event in the manifest |
| The add-on switched itself off | three crashes or timeouts in ten minutes. An error your handler throws is not one: that answer is missing and the reason is in the Log. Not in developer mode for a connected folder: there you only get the message. |

### Versions and compatibility

`apiVersion` in the manifest is a promise from Hex: **an add-on gets the API it was written for, for as long as Hex supports that number.**
`hex.apiVersion` is that number; `(await hex.info()).hostApiVersion` is the newest this Hex speaks.

* This Hex speaks **1 and 2**. Add-ons for 1 run unchanged.
* **Within a version** Hex only adds: new methods, new optional fields, new events, new error codes. Ignore fields and codes you do not know.
  Names, meanings and types of what exists stay.
* **A breaking change needs a new number.** Add-ons written for the old one keep working after the new one appears. Removing
  an old version is announced in advance, in the changelog.
* **Security is the exception.** A hole is closed at once, for every version.
* Limits (sizes, rates) may be raised at any time. Lowering one counts as a breaking change.
* Not covered: the look of the screens, the message protocol between frame and host, and everything in [Planned](#planned).

API 2 adds: `hex.log`, `hex.events`, `hex.refresh`, `hex.permissions`, `hex.games.get`, a fallback for `hex.storage.get`, `await` at the top level of
the script, `error.method`, stores (`contributes.stores`), and the permissions `games.activity`, `events.*` and `store.provider`.
Hex enforces the number everywhere: an add-on that says 1 and uses one of these gets an error with the code `api_version` that says what to
write (the fallback of `hex.storage.get` is ignored). `console.*` reaches the Log with either number. Only a Hex newer than 0.4.9 speaks API 2;
an older one refuses the add-on with "needs a newer Hex Launcher".

Two things are stricter than in Hex 0.4.9, for add-ons of every version, because they were holes: store links that do more than show a page
are not opened ([Links and programs](#links-and-programs) says what to write instead), and a folder dropped in by hand must pass the checks of
a package.

### Events

A handler (`hex.on`) answers a question of Hex. An event (`hex.events.on`) tells you something happened, and nobody waits for you.

```json
"permissions": ["events.games", "games.read"],
"contributes": { "events": ["game.stopped"] }
```
```js
const off = hex.events.on('game.stopped', ({ game, seconds }) => hex.log.info(game.title, seconds));
off();   // stop listening
```

| event | permission | data |
|---|---|---|
| `library.changed` | `events.library` | `{ total, installed }`, with `games.read` also `added` and `removed` (ids, up to 100 each). Games came, went, or were installed or uninstalled |
| `game.started` | `events.games` | `{ game }` with `{ id, title, source, installed }`; without `games.read` `game` is `null` |
| `game.stopped` | `events.games` | `{ game, seconds }`, `game` as above |
| `download.changed` | `events.downloads` | `{ id, source, kind, state, issue, error, bytesDone, bytesTotal, speedBps, etaSecs }`, with `games.read` also `title`; without it `id` is `null`. On every change of state, and at most every 2 s while bytes arrive. Unknown values are `null`; `source` is `custom` for the store of an add-on |

Games the user hid never appear in events, as in `hex.games.list()`; a game hidden just now is named once more, in `removed`.

Events arrive while Hex runs; what happened while it was closed is not replayed. Hex starts your script when an event is due, so do not rely
on variables from an hour ago: use `hex.storage`.

### A store of your own

An add-on can be the backend of a store. Its games stand in the library next to the others, and the user installs, pauses and starts them
there. Permission `store.provider`.

```json
"contributes": { "stores": [{ "id": "main", "name": "My store", "capabilities": ["library", "launch", "install", "pause", "cancel", "progress"] }] }
```

Downloads of your store stand in the common Downloads screen and count in the top bar, with the actions you declared.

Declare only what works: Hex shows exactly those actions, and calls nothing else. `pause`, `cancel` and `progress` need `install` or `update`,
`driveChoice` needs `install` or `move`; otherwise the manifest is refused.

Every action handler gets `{ store, game, lang }`, `game` being your own id. It may answer nothing, or `{ toast }`, or `{ launch }`
(see [Links and programs](#links-and-programs)), or `{ play }`.

| capability | handlers | |
|---|---|---|
| `library` (required) | `store.library` `{ store, lang }` | `[{ id, title, subtitle?, installed?, updateAvailable?, version?, sizeBytes?, art? }]`, up to 1000. `updateAvailable` counts only for an installed game. `art` is one image or `{ cover, square, hero, logo, icon }` |
| `launch` | `store.launch` | `{ launch: { url } }`, or `{ launch: { exe, args } }` with `launch.exe` |
| `install`, `update`, `uninstall`, `cancel` | `store.<name>` | start and answer at once |
| `pause` | `store.pause`, `store.resume` | |
| `move` | `store.move` `{ ..., target }` | the user picked another drive, `target` as in the next line |
| `driveChoice` | `target` in `store.install` | `{ drive: "D:", freeBytes }`: a letter and its free space, never a path. On macOS and Linux there is one choice, `"~"` |
| `progress` | `store.downloads` `{ store, lang }` | asked about once a second while something is active (paused is not), and after every action |

`store.library` is asked when Hex asks for everything else (see [Home sections](#home-sections)), when a download becomes `done`, after `uninstall`,
and after every action of a store without `progress`.

`store.downloads` answers `[{ game, title?, kind?, state, bytesDone?, bytesTotal?, speedBps?, issue?, error? }]`, up to 50, one per game:

* `kind`: `install` (when left out), `update`, `move`.
* `state`: `queued`, `preparing`, `downloading`, `paused`, `verifying`, `installing`, `done`, `failed`. The names are those of Hex's own downloads.
* Keep a `done` or `failed` entry in the list for a few seconds at least: that is how Hex learns the result.
* `speedBps` counts only while `downloading`; Hex works out the time left.
* `issue` (only with `failed`) is a reason Hex has its own words for: `clientMissing`, `clientDidNotClose`, `unknownFormat`, `noSpace`, `folderTaken`,
  `writeFailed`, `moveFailed`, `interrupted`, `storeError`, `startFailed`.
* `error` (only with `failed`, up to 160 characters) is shown to the user as you wrote it, instead of `issue`. So is the message of an
  `Error` thrown in an action: `throw new Error('Sign in on example.com first')`.

**What a store add-on cannot do.** It has no access to files or processes, so it cannot write a game to the disk itself. It talks to
something that can: your web service through `net:<host>`, a web page the user opens, or with `launch.exe` your program in a folder the user
picked. A link with a scheme of your own (`mystore://`) is not opened, see [Links and programs](#links-and-programs). `mock-store` only pretends. Downloads that Hex performs for an add-on
are under [Planned](#planned).

### By hand

Without developer mode an add-on is a folder with two files. The folder is named like the `id`:

```
dev.example.hello/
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

Put the folder into the add-ons folder (Settings > Add-ons > "Open the add-ons folder"), or use Settings > Add-ons > "Install from a file or
folder…". The add-ons folder is `%USERPROFILE%\.hex-launcher\addons` on Windows, `~/Library/Application Support/Hex Launcher/addons` on
macOS and `~/.local/share/hex-launcher/addons` (or under `$XDG_DATA_HOME`) on Linux; a portable Hex keeps it in `data\addons` next to the
program. Hex looks into it when it starts and when Settings > Add-ons is opened. A new add-on starts **off** with nothing granted: open it,
review the permissions, "Allow and turn on".

## Package and manifest

A package is a **folder** or a **`.hexaddon` file** (a zip with `hexaddon.json` at the top; a single top-level folder is accepted).

Allowed files: `.js`, `.json`, `.png`, `.jpg`, `.jpeg`, `.webp`, `.gif`, `.txt`, `.md`. Anything else (exe, dll, wasm, bat, ps1, lnk, svg,
html) refuses the whole package: **add-ons carry no native code**. A file with an allowed name and the content of a program or an archive is
refused too. When Hex reads or packs a **folder** it skips development files (`.ts`, `.map`, `jsconfig.json`, `tsconfig.json`,
`package.json`, `package-lock.json`, the schema, `node_modules`), finished packages (`.hexaddon`, `.sha256`) and everything that starts with
`.`. A `.hexaddon` file that contains a `.ts` or `.map` is refused.

Limits: 200 files, 2 MB per file, 8 MB in total, folders up to 6 deep, manifest up to 64 KB, entry script up to 512 KB, no `..` or absolute
paths, no links.

`hexaddon.json` (unknown fields are an error, so typos are caught):

| field | |
|---|---|
| `id` | reverse-dns, lower case, `a-z 0-9 -`, 2+ labels of up to 32, 5 to 64 characters in all: `dev.example.my-addon`. The folder name equals the id. |
| `name` | string or `{ "ru": "...", "en": "..." }` (up to 48 characters). The UI falls back to `en`, then to any language. |
| `version` | semantic version `1.2.3` or `1.2.3-beta.1` (no `+build` part). |
| `apiVersion` | the `hex` API version the add-on is written for. This build speaks `1` and `2`; a higher number is refused ("needs a newer Hex Launcher"). |
| `author` | 1 to 64 characters. |
| `description` | optional, string or per-language map, up to 240 characters. |
| `icon` | optional, a png / jpg / webp inside the package. Checked, but Hex does not show it yet. |
| `entry` | the script. Required for everything Hex asks code about. Themes, wallpapers, settings and language files need none. |
| `permissions` | list of up to 16, see below. Every contribution except `settings` and `locales` needs its own permission. |
| `overrides` | optional, up to 4 built-in integrations this add-on can replace (`["ea"]`); needs `override:<id>` and `contributes.provider`, see [Replacing an integration](#replacing-an-integration). |
| `contributes` | what it adds, see below. |
| `$schema` | optional, for editors: `"./hexaddon.schema.json"`. |

Strings shown to the user may always be a plain string or a per-language map (up to 8 languages).

Every list in `contributes` holds up to 8 entries (`settings` 24), each with its own `id`: `a-z 0-9 _ -`, up to 32. A `title` has up to 48
characters, and so does the `name` of a wallpaper; the `name` of a theme or a store up to 32.

## Permissions

Declared in the manifest, **shown to the user before the add-on is switched on, granted one by one and revocable at any time** (Settings >
Add-ons > the add-on > Permissions). The gate reads the grants on every call, so a revoked permission stops working at once. A call
without a permission that is both declared and granted fails with `denied`.

| permission | risk | gives |
|---|---|---|
| `storage` | low | `hex.storage.*` (private key-value store, quotas) |
| `notifications` | low | `hex.toast`, `hex.notify` |
| `games.activity` | medium | play time, last launch and favourites in `hex.games.*`, needs `games.read` (API 2) |
| `events.library` | low | the event `library.changed` (API 2) |
| `events.games` | medium | `game.started`, `game.stopped` (API 2) |
| `events.downloads` | medium | `download.changed` (API 2) |
| `store.provider` | medium | a store of its own, see [A store of your own](#a-store-of-your-own) (API 2) |
| `games.read` | medium | `hex.games.list` and `hex.games.get` (titles of the library), the title of the game passed to actions, panels and hooks, `game` references in tiles, `play` in an answer |
| `home.sections` | low | rows on Home |
| `game.actions` | low | items in "Manage game" |
| `library.source` | low | games in the library |
| `theme` | low | colour themes |
| `launch.exe` | **high** | a `launch` may name a program to start, **only inside a folder the user picked for that add-on**, with a confirmation before the first start of each command. Never part of "Allow and turn on". |
| `net:<host>` | medium | `hex.net.fetch` to this host over https, e.g. `net:api.example.com` or `net:*.example.com`. One entry per host. |
| `override:<id>` | **high** | replace the built-in integration `<id>` (`steam`, `epic`, `ea`, `gog`, `ubisoft`, `battlenet`, `xbox`, `hydra`). One permission per integration. Never part of "Allow and turn on". See [Replacing an integration](#replacing-an-integration). |
| `game.panels` | low | declarative panels in "Manage game" |
| `store.data` | low | a row of offers on Home |
| `metadata` | medium | metadata providers (also needs `games.read`: the game is handed over) |
| `wallpapers` | low | wallpapers |
| `launch.hooks` | medium | code right before / right after a game starts (short timeouts) |
| `commands` | low | commands on the add-on's page |
| `background` | medium | scheduled background tasks (at most one run per 15 minutes) |

## Extension points

### Home sections

`contributes.homeSections: [{ "id": "random", "title": "..." }]`, permission `home.sections`, handler `home.section`.

The user turns the row on in Settings > Home (off by default; on for an add-on connected from a folder in developer mode). It then opens
with Down on the Library tile or with "Rows" in the corner. Handler input `{ section, lang }`, answer `{ items: [tile, ...] }` (or a bare
array), up to 30 tiles.

Hex asks when it starts, after a change of the add-on, its settings or its permissions, when Settings > Add-ons is opened, and after
`hex.refresh()`. It keeps the answer in between: opening Home does not ask again.

```js
{ id: 'a', title: 'Text', subtitle: 'optional', art: 'img/a.png', launch: { url: 'https://example.com' }, game: 'steam:730' }
```

* `id`: letters, digits, `.`, `_`, `:`, `-`, up to 64, unique in the list. `title` is cut at 80 characters, `subtitle` at 120.
* `art`: a png / jpg / webp inside the package, or a `data:image/png|jpeg|webp|gif;base64,...` url with up to 150 KB of base64. Other urls are dropped.
* `launch`: what opens when the user presses the tile: `{ url }`, or with `launch.exe` `{ exe, args }`. See [Links and programs](#links-and-programs).
* `game`: the id of a real library game (needs `games.read`). Hex then shows that game with its own art and behaviour.
  The rule for `id` applies here too, so a game whose Hex id has other characters (a game in a CrossOver bottle has `/`) cannot be named.
* Without `launch` and `game`, activating the tile calls the handler `tile.activate` with `{ section, item }`. It may answer
  `{ toast: 'text' }`, `{ launch: { url } }` or `{ play: '<library game id>' }` (needs `games.read`).

### Links and programs

Nothing opens by itself: Hex opens something only right after the user pressed a tile, a button or a game of the add-on. Three things are
kept apart, because they are different things to the user:

| | how | what it needs |
|---|---|---|
| **a page** | `launch: { url }` | the permission of the tile, action or command, nothing more |
| **a game the user has** | `game: 'steam:730'` on a tile, `{ play: 'steam:730' }` in an answer | `games.read`. Hex starts it like any other game, and only an installed one |
| **a program** | `launch: { exe, args }` | `launch.exe`, a folder the user picked, a yes to the exact command |

**Pages.** A web page: `https` or `http`, a public host name, no IP address, no local name, no login in it. A link has up to 512 characters and no spaces. Or a page in a store's own client, in one of these forms:

```
steam://store   steam://store/<id>   steam://nav/games   steam://nav/library   steam://nav/downloads   steam://nav/media
steam://nav/games/details/<id>   steam://nav/library/app/<id>   steam://nav/games/grid   steam://nav/games/list
com.epicgames.launcher://store   com.epicgames.launcher://store/<language>   .../p/<name>   .../product/<name>   .../product/<name>/home
goggalaxy://openGameView/<id>
```

This is the whole list. Hex takes a link apart and writes it again from the known parts, so capital letters, `%` codes or a tail do not help
a link through. Everything else of `steam`, `com.epicgames.launcher`, `goggalaxy`, `uplay` and `battlenet` is refused: start links, install,
uninstall, purchase, settings, command lines. The tile stays, and pressing it says that Hex did not open the link. Hex 0.4.9 opened some of
them; name the game with `game` or `play` instead.

**Start links.** One exception: an add-on that **replaces** an integration, with `override:<id>` allowed and switched on, may answer with the
start link of that store and no other: `steam://rungameid/<id>` (or `run`), `com.epicgames.launcher://apps/<app>?action=launch`,
`uplay://launch/<id>/0`, `battlenet://<code>`.

**No links of other programs.** An add-on cannot open `mystore://`, not even with a permission. Hex cannot know what such a link does (many
clients install or run things through theirs), and neither can the user who would be asked. To open your own client use `launch.exe`: the
user picks its folder and sees the command.

**Programs.** `{ exe: 'C:\\Games\\x\\x.exe', args: ['-windowed'] }`. `exe` is a full path without `..`:

| system | what can be started |
|---|---|
| Windows | an `.exe` file |
| macOS | an `.app` bundle (`/Users/me/Games/X.app`), or a file that may be executed |
| Linux | a file that may be executed (`/home/me/Games/x/start`). Hex sets no such bit itself |

`args` is an **array**: each entry is one argument, never split on spaces, never passed through a shell (up to 16, 200 characters each; a
plain string is refused).

* The user picks a **folder for the add-on** (add-on page > Program folders, up to 8; not a whole disk, a home folder or a system folder).
  Only files inside it count, checked again on the resolved path, so a link cannot leave it.
* Never programs of the system folders, and never interpreters and installers (`cmd`, `powershell`, `wscript`, `mshta`, `rundll32`,
  `msiexec`, `bash`, `sh`, `python`, `osascript` and the like; the list is in `crates/hex-addons/src/programs.rs`).
* Before the **first start of each command** Hex shows the add-on's name and the whole command and asks. The yes counts for exactly this
  program with exactly these arguments. Keep changing values out of `args`, or the user is asked every time.

### Game actions

`contributes.gameActions: [{ "id": "notes", "title": "..." }]`, permission `game.actions`, handler `game.action`.

One row per action in "Manage game" > Add-ons, with the add-on's name under it. Input `{ action, game }`; `game` is `{ id, title, source,
installed }` with `games.read`, otherwise only `{ id }`. Answer: `{ toast }`, `{ launch }`, `{ play }` as above, or nothing.

### Library sources

`contributes.librarySources: [{ "id": "list", "title": "..." }]`, permission `library.source`, handler `library.games`.

Input `{ source, lang }`, answer `{ items: [game, ...] }` up to 500. A game is a tile **with a required `launch`** (and without `game`).
They appear in the library like custom games (pressing one opens its launch target); they have no game page, favourites or play
statistics.

### Themes

See [Themes](#themes). Permission `theme`. No code needed.

### Settings page

See [Settings schema](#settings-schema). No permission needed.

### Notifications

`hex.toast(text)` and `hex.notify(title, body)` (permission `notifications`) show one quiet line at the bottom of the window, always beginning with
the word "Add-on" and its name. The text of a toast is cut at 120 characters, a title at 80, a body at 160. A burst of 3 of both together, then one per 10 seconds.

## The `hex` API

Add-on code runs in a Worker; the global `hex` is all it has. A call returns a Promise and fails with an `Error` whose `code` is one of
`denied`, `disabled`, `unknown_method`, `bad_params`, `rate_limited`, `quota`, `net_denied`, `not_found`, `api_version`, `failed`; `method` names the call
(API 2). `hex.on` and `hex.events.on` return no Promise and throw at once.

| call | permission | |
|---|---|---|
| `hex.apiVersion` | | the `apiVersion` of your manifest |
| `hex.info()` | | `{ apiVersion, hostApiVersion, version }`, `version` being the add-on's own |
| `hex.log.debug / info / warn / error(...)` | | a line in the developer log, up to 600 characters; nothing outside developer mode. No Promise (API 2) |
| `hex.events.on(name, fn)` | `events.*` | returns a function that stops listening, see [Events](#events) (API 2) |
| `hex.refresh()` | | asks Hex to request your rows, games and stores again; a burst of 3, then one per 10 s (API 2) |
| `hex.permissions.list()` / `has(name)` | | what the user has granted (API 2) |
| `hex.games.get(id)` | `games.read` | one game or `null` (API 2) |
| `hex.on(name, handler)` | | `home.section`, `game.action`, `library.games`, `tile.activate`, `provider.library`, `provider.launch`, `provider.art`, `provider.storeData`, `game.panel`, `store.data`, `metadata.get`, `launch.before`, `launch.after`, `command.run`, `task.run`, and `store.library`, `store.launch`, `store.install`, `store.update`, `store.uninstall`, `store.pause`, `store.resume`, `store.cancel`, `store.move`, `store.downloads`. One handler per name, another name throws. The handler may be async; it gets one object (with `lang`, except `tile.activate` and `game.action`) and returns plain JSON. |
| `hex.i18n.t(key, vars?)` | | text from the add-on's own language files in the UI language, see [Localisation](#localisation); `hex.i18n.lang` is the language (`ru` or `en`). Both use `en` until Hex has asked a handler something: requests carry the language, events do not |
| `hex.settings.get()` | | current values of the declared settings (defaults filled in) |
| `hex.storage.get(key, fallback?)` | `storage` | value, else `fallback` (API 2), else `null` |
| `hex.storage.set(key, value)` | `storage` | any JSON; keys `[A-Za-z0-9._:-]`, up to 64 characters. `true` |
| `hex.storage.remove(key)` / `hex.storage.keys()` | `storage` | `true` when the key was there / list of keys |
| `hex.toast(text)` | `notifications` | `true` |
| `hex.notify(title, body?)` | `notifications` | `true` |
| `hex.games.list()` | `games.read` | `[{ id, title, source, installed }]` (hidden games left out, up to 2000), with `games.activity` also `lastPlayed` (Unix seconds or `null`), `playtimeSeconds`, `favorite` |
| `hex.net.fetch(url, { method, headers, body }?)` | `net:<host>` | `{ status, ok, text, truncated, json() }` |

Storage quotas per add-on: 128 keys, 32 KB per value, 256 KB in total. It is deleted with the add-on.

`hex.net.fetch`: https only, port 443, no credentials in the url, the host must match a granted `net:` rule exactly (a leading `*.` matches
sub-domains, not the domain itself), never an IP address or a local name, and the name must not resolve to a private address. GET or POST;
body up to 16 KB (POST only); headers limited to `Accept`, `Accept-Language`, `Content-Type`, `Authorization`, `X-Api-Key`, `If-None-Match`
(values up to 512 characters). The url has up to 1024 characters. **Redirects are not followed** (the 3xx answer is returned), the answer is
cut at 512 KB, the request may take 12 s. A url the rules do not allow fails with `net_denied`, no granted `net:` permission at all with
`denied`, a wrong method, header or body with `bad_params`, a request that did not get through with `failed`. A status like 404 is an
answer, not an error: look at `ok`.

The parameters of one call may take up to 100,000 characters as JSON.

Message protocol (for anyone building another host or a test harness): the host page talks to the sandbox frame with `postMessage`:

```
host  -> frame : { t: 'boot', code, api, events, dev, file? } start the worker with the add-on's script (file: its name in error texts, else main.js)
host -> worker : { t: 'event', name, data }          something happened; no answer
frame -> host  : { t: 'frame' } { t: 'ready' } { t: 'fatal', error }
worker -> host : { t: 'call', id, method, params }   an add-on calling hex.*
host -> worker : { t: 'reply', id, ok, value | error: { code, message } }
host -> worker : { t: 'invoke', id, method, params } the host asking a handler
worker -> host : { t: 'result', id, ok, value | error, where? }  where: the error with its line, for the log
host -> worker : { t: 'ping' }                       is it still alive?
worker -> host : { t: 'pong' }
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

Keys: letters, digits, `_`, `-`, up to 32. At most 24 fields. A label has up to 60 characters, a description 160. A choice has 1 to 16
options with different values (up to 64 characters, labels 48). `maxLength` is 1 to 500, 200 when left out. Without `default` the value is
`false`, the first option, an empty text, or `min` (else 0).

Values are validated by the host on every change; the add-on reads them with `hex.settings.get()`. After a change Hex asks for the rows and games again.

## Themes

`contributes.themes: [{ "id": "dusk", "name": "...", "vars": { ... } }]`, permission `theme`. **CSS variables only.** The allowed names:

| variable | value |
|---|---|
| `--bg-base`, `--bg-layer`, `--bg-plain`, `--bg-settings` | a colour `#rgb` or `#rrggbb` |
| `--accent`, `--accent-ink`, `--tint` | three channels `R G B`, 0-255 (for example `255 205 170`) |

A theme sets at least one of them; the channels are separated by one space. Anything else (other names, `url(...)`, `;`, `{}`, other
formats) makes the manifest invalid. The user picks an add-on theme in Settings > Look and pictures (Оформление) > Theme; picking a built-in
theme switches it off.

## Replacing an integration

Every store integration of the launcher is a **provider**: Steam, Epic, EA, GOG, Ubisoft, Battle.net, Xbox, Hydra are registered with the
capabilities they have (`library`, `launch`, `install`, `uninstall`, `signIn`, `art`, `friends`, `achievements`, `storeData`; the table
lives in `crates/hex-addons/src/providers.rs`). An add-on can take over some of them when a built-in integration breaks (an "EA fix").

```json
{ "id": "dev.example.ea-fix", ..., "entry": "main.js",
  "overrides": ["ea"],
  "permissions": ["override:ea"],
  "contributes": { "provider": { "capabilities": ["library", "launch"] } } }
```

* The manifest is refused unless `overrides` lists known integrations, each has its `override:<id>` permission, `contributes.provider`
  exists, and every declared capability is one the integration has **and** one add-ons can take over (see Planned).
* **Nothing changes by installing it.** The user turns the add-on on, grants `override:ea` (high risk; "Allow and turn on" skips it) and
  then switches the integration on: add-on page > `Replace "EA" with this add-on`, or Settings > Add-ons > Integrations. Both ask first; the
  row on the add-on page also says what it means (the add-on will see your EA games and decide what starts). The backend refuses without
  that confirmation.
* **Switching back**: the same row set to "Built-in" (`addons_clear_override`). Turning the add-on off, removing it, or revoking the
  permission switches back at once; the host checks all of that on every call, not only when the user clicks.
* **Fallback.** Each failure (error, bad answer, timeout over 5 s) is answered with the built-in code for that one call: a failing library
  pass keeps the built-in games, a failing launch starts (or installs) the built-in game with the same title. Three failures within ten minutes switch
  the integration back for good; Settings shows why on the integration's row. A good answer resets the count. A timeout or a crash also counts
  against the add-on itself, see [Sandbox and limits](#sandbox-and-limits).
* **Handlers** (the host asks, the add-on answers; everything is sanitised by the host):
  * `provider.library` `{ provider, lang }` -> `{ items: [{ id, title, installed?, subtitle?, art?: { cover, square, hero, logo, icon }, launch? }] }`
    up to 1000 games, shown as that integration's games (they replace the built-in ones while the override is on). A game with a `launch` of its own
    starts with that, and `provider.launch` is not asked.
  * `provider.launch` `{ provider, game, lang }` -> `{ launch: { url } }`, or `{ launch: { exe, args } }` with `launch.exe`; `game` is the
    id from `provider.library`. The host opens it (see [Links and programs](#links-and-programs); the start link of
    this store is allowed here); the add-on never starts anything. Asked only for games that
    came from `provider.library`, so `launch` without `library` does nothing.
  * `provider.art` `{ provider, game: { id, title }, lang }` -> `{ cover, square, hero, logo }` (package images or small `data:` images).
    Asked only when `art` is declared and `library` is not: the built-in games stay, and those without a cover are asked about (at most 60
    games per pass; `game.id` is the id in Hex). With `library`, send the pictures in `provider.library`.
  * `provider.storeData` `{ provider, query, lang }` -> `{ items: [{ id, title, url?, art?, currency?, price?, regular? }] }`; the discount
    is computed by the host. Accepted in the manifest, not asked yet.
* **Sign-in and tokens.** An add-on provider has no sign-in of its own and never sees the built-in integration's tokens, cookies or
  sessions: those stay in the host's vault. It talks to the store only through its own `net:` permissions. A sign-in flow through the
  host's window is planned, see Planned.
* A sample lives in `examples/addons/ea-fix` (mock data only, for developers).

## Rich capabilities and the UI kit

All of these except `locales` need their own permission, and all except `wallpapers` and `locales` an `entry` script; every answer is
reduced to plain data by the host.

| manifest (`contributes.`) | handler | what the user gets |
|---|---|---|
| `gamePanels: [{id, title}]` | `game.panel` `{ panel, game, action?, lang }` -> UI-kit tree | a block in "Manage game", with the add-on's name |
| `storeSources: [{id, title, kind: "deals" \| "prices"}]` | `store.data` `{ source, lang }` -> `{ items: [{ id, title, url?, art?, currency?, price?, regular? }] }`, up to 60 | `deals`: a row on Home with your title, price and discount under each tile; off until the user turns it on in Settings > Home (on in developer mode). Pressing a tile opens `url`. `prices`: nothing yet, it is not asked. `url` is a page as in [Links and programs](#links-and-programs), `currency` three capital letters |
| `metadata: [{id, title}]` | `metadata.get` `{ provider, game, lang }` -> `{ description, developer, publisher, release, genres, art }` | developer, publisher, release, up to 8 genres and the first 200 characters of the description in "Manage game". `art` is not used yet. Needs `games.read` too |
| `wallpapers: [{id, name, image}]` | none | entries in Settings > Look and pictures > Custom wallpaper (the image is copied into the wallpapers folder) |
| `launchHooks: [{id, when: "before" \| "after", timeoutMs}]` | `launch.before` / `launch.after` `{ hook, game, lang }` -> `{ toast? }` | `timeoutMs` 100-3000 (default 1500); "before" hooks share 3 s in total, not counting the time an add-on that is not running yet needs to start (up to 6 s); failures are ignored (a slow one gets a strike). "after" runs right after the start, not when the game ends. Not for games that come from add-ons |
| `commands: [{id, title}]` | `command.run` `{ command, lang }` -> `{ toast?, launch?, play? }` | buttons on the add-on's page |
| `tasks: [{id, everyMinutes}]` | `task.run` `{ task, lang }` | `everyMinutes` 15-1440. The **host** decides what is due (never more often than 15 min, none in the first minute, at most 2 per check, one check a minute, none while the window is hidden or a game is in front). Every task is due at the first check after Hex starts. A run may take 8 s. One timer exists only while an enabled add-on has tasks |
| `locales: {ru: "locales/ru.json", en: ...}` | `hex.i18n.t` | see below |

### UI kit

A panel answer is `{ ui: node }` where a node is one of (anything else is dropped; at most 60 nodes, stacks up to 3 deep). Text is cut:
`text` at 200 characters, `heading` and the label of a `row` at 60, its value at 80, the labels of `progress` and `button` at 40, `badge` at
24. The `id` of a button: letters, digits, `.`, `_`, `-`, up to 32.

```
{ type: 'stack', children: [...] }  { type: 'heading', text }  { type: 'text', text, tone?: 'good'|'warn'|'bad' }
{ type: 'row', label, value }       { type: 'badge', text, tone? }   { type: 'progress', value: 0..1, label? }
{ type: 'image', src, alt? }        { type: 'button', id, label }    { type: 'divider' }
```

Hex draws the tree with its own rows (text only, no markup, no CSS). `image` and `divider` are accepted but not drawn yet; a text with any
`tone` is only less quiet than one without, and the `tone` of a badge changes nothing. A `button` calls the same handler again with `{
action: id }` and the new tree replaces the old one.

### Localisation

`contributes.locales` maps a language to a JSON file of flat `"key": "text"` pairs (up to 8 languages, 300 keys, 400 characters per text, 64
KB per file; the file and its size are checked at install, what is beyond the other limits is left out). Up to 8 variables per call, 80
characters each. `await hex.i18n.t('hello', { name })` fills `{name}` and returns the text for the UI language, else `en`, else any language
that has the key, else the key. Manifest strings (`name`, `title`, ...) are `{ ru, en }` maps as before.

## Sandbox and limits

* **No native code.** Packages with executables or binary content are refused at install.
* **Isolation.** The script runs in a Worker inside `<iframe sandbox="allow-scripts">` served from the `hexaddon://` protocol with its own
  CSP (in short `default-src 'none'; connect-src 'none'; script-src 'self' blob:; worker-src blob:`). The frame has an opaque origin: no access to the
  launcher's page, storage, cookies, or Tauri IPC. Network globals are also removed inside the worker. The only way out is `postMessage`
  to the host, which checks the sender frame. `hexaddon://` answers only the main window (any other webview gets 403) and reads
  package files on a worker thread, so a slow disk never holds up the window.
* **Capabilities per call.** All `hex.*` calls go through one gate (`AddonHost::call` in `crates/hex-addons`): add-on exists and is on,
  method known, rate limit, permission declared **and** granted, parameter shape, quota.
* **Display data is data.** Tiles, games and results are reduced to plain text, an image from the package and a checked launch target.
  The UI sets text with `textContent`; an add-on cannot inject markup, styles or scripts.
* **Rate limits** (token buckets, per add-on): 20 calls/s (burst 40), of them 5 writes/s (burst 20), notifications a burst of 3 then 1 per 10 s,
  `hex.refresh` the same, 1 fetch per 2 s (burst 5). Log lines count apart: 20/s (burst 60), what is above is lost.
* **Messages.** A sandbox that sends more than 1000 messages in one second, or one of more than 16 MB, is stopped like one that crashed. In
  developer mode at most 200 log lines a second leave it.
* **Timeouts and the UI.** The worker is a separate thread, so a busy loop cannot freeze the launcher. Every host request has a timeout (5
  s; a hook its own, a task 8 s; start-up 6 s, including `await` at the top level). A worker that does not answer a ping within 4 s counts
  as hanging. On a timeout or a crash the frame is removed (killing the worker). Three such strikes within ten minutes **switch the add-on
  off** and the add-on's row says why. An add-on that is off costs nothing: no frame, no worker, no timers.
* **No filesystem.** An add-on sees only its own storage. Of its package the host reads the script, the language files and images (served by
  `hexaddon://`).

## Security model

* **One gate.** Every `hex.*` call, every sanitiser and every launch passes the host in `crates/hex-addons`; the page (UI) is never trusted
  to enforce anything. Permissions are read on every call; revoking takes effect at once.
* **Declared, granted, narrow.** A manifest declares; the user grants one by one. "Allow and turn on" never grants `launch.exe` or
  `override:<id>`. Programs run only inside a user-picked folder, after a confirmation, with separate arguments and never from system
  folders or interpreters. Links are a list of allowed forms, not of forbidden ones, see [Links and programs](#links-and-programs).
* **An add-on speaks as an add-on.** Its messages begin with the word "Add-on" and its name, and signs nobody sees (zero width, writing
  direction) are taken out of every text and refused in names.
* **Known limits.** Packages are not signed yet, so nothing proves who made one: a package with the `id` of an installed add-on is an update
  of it and keeps its grants, whoever sends it. An add-on can use memory until its sandbox crashes.
* **Overrides are explicit and reversible**: a permission, a warning with a confirmation, a one-click way back, automatic fallback.
* **Tokens stay in the host.** Add-ons never receive credentials, cookies or sessions of built-in integrations. Results from an addon
  provider are reduced to games, a link, pictures and store items.
* **Display data is data.** Panels use a closed component set; texts are set as text.
* **Sandbox frame**: `frame-src 'none'` inside the add-on frame; the launcher's own page may frame only `hexaddon` and the YouTube player of
  trailers (both are tested).
* **State file.** `addons/state.json` is written atomically (temp file, then rename, previous good copy kept as `state.json.bak`). If it is
  damaged at start, the backup is taken and Hex says the previous copy is back. Without a usable backup Hex says that the choices are lost:
  every add-on is off and nothing is granted. The damaged file is kept in both cases, as `state.json.corrupt` (`.corrupt-2` and so on when there
  is one already). A file another program holds open is tried again, not taken for a damaged one. If saving fails, Hex says so.

## Installing, updating, the registry

Local install: a folder or a `.hexaddon` file, from Settings > Add-ons, or just drop a folder into the add-ons folder. An install checks
everything **before** anything is written (paths, sizes, file types, manifest, entry). A folder dropped in by hand gets the same checks each time Hex
looks into the add-ons folder; one that fails is listed under "Could not be read" with the reason, and does not run. A sibling file `<name>.hexaddon.sha256` (the hash, first 64 hex characters) is verified when present. Re-installing an add-on is an
update, to an older version too: grants, settings and storage are kept, grants as far as the new manifest still declares them; new
permissions need a new grant. Removing an add-on deletes its storage and settings.

Hex does not look for new versions of add-ons, and nothing in it offers one: an update is a file or folder the user installs. The rest of
this chapter is a design with tested code behind it, see [Planned](#planned).

### Registry index (planned, hidden)

Nothing in the UI talks to a registry. The contract is implemented and tested in `crates/hex-addons/src/registry.rs`, and the app
exposes two commands behind a hidden flag (`HEX_ADDONS_REGISTRY=https://.../index.json`, read only by debug and selftest builds):
`addons_check_updates` and `addons_update`.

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

* Downloads are https only and redirects are not followed; the index has up to 2 MB, an archive up to 8 MB. `latest_compatible` picks the
  highest version whose `apiVersion` this Hex speaks (pre-releases only if nothing else exists); `check_updates` compares with the installed
  versions.
* The archive's **sha-256** must match (and `size`, when given).
* The **signature** is ed25519 over the UTF-8 text `hexaddon/1\n<id>\n<version>\n<sha256 lower-case hex>`. It binds the archive to this id
  and this version, so a validly signed old archive cannot be offered as a newer one or under another id. It must verify with one of the
  publisher's listed keys, otherwise the package is refused. It counts as **verified** only when that key is also in Hex's trusted set
  (`BUILTIN_TRUSTED_KEYS`, later also the user's own); the registry flow requires verified. The set is empty today, so `addons_update`
  refuses every package.
* Install runs the same package checks as a local install. The `id` and `version` in the archive must be those of the index, and an
  installed add-on is replaced only by a newer version.

## Planned

Not available yet. A manifest that asks for one of the first three is refused, not ignored:

* **Downloads that Hex performs for a store add-on**: the add-on names files on a declared host with their size and sha-256, Hex downloads,
  checks and unpacks them into a folder of its own on the chosen drive. The add-on never sees a path.
* Overriding `install`, `uninstall`, `friends`, `achievements` and **`signIn`** of a built-in integration. The design: the add-on declares
  `signIn: { hosts: [...] }`; the host opens its own sign-in window restricted to those hosts, keeps the resulting tokens in its vault
  and gives the add-on only scoped results (signed in or not, a display name) through a handler; the add-on never reads a token.
* **A chat provider** (Discord, for example). Not in this API: it needs a sign-in the add-on never sees (the item above), a network connection that
  stays open, and an answer for messages, which the host gives to no add-on today. The design: permission `social.chat` (high risk, asked on
  its own with the text "this add-on reads and sends messages in your name"), `contributes.chat { platform, hosts }`, handlers
  `chat.open { friend }` and `chat.invite { friend, game, text }` called only after the user pressed the button, one friend per call. The
  add-on gets no list of friends of other platforms and no messages of other providers. An add-on that signs in with a Discord user token
  breaks Discord's terms and will not be listed.
* Applying `provider.storeData` and the art of `metadata.get` inside the built-in store screens and game art (today neither
  `provider.storeData` nor sources of the kind `prices` are asked, and art from metadata providers is not applied).
* **Updates from a registry**, signed as described in [Installing, updating, the registry](#installing-updating-the-registry). They wait for a
  signing key and a place for the index; until then Hex trusts no key and refuses every package of a registry.
* Persisting the scheduled-task clock across restarts (it restarts with the app), a notification-centre entry for `hex.notify`.

## Testing

* `cargo test -p hex-addons`: manifest validation, permission gating, the message API (storage, notify, fetch rules), quotas, rate limits,
  strikes, themes, settings schema, package safety (zip-slip, native code, sizes), signatures and index parsing, and that the bundled
  examples are valid. `src/sync.rs` compares this guide, `hexaddon.d.ts` and the schema with the code: names, permissions, codes, limits.
* `npm test`: every sample and the template run in the real sandbox script (`tests/js/addonruntime.test.mjs`, without a browser) and answer
  what their manifest promises; the schema judges the same manifests as Hex (`tests/js/addonsdk.test.mjs`).
* UI (in `crates/hex-app`): `ui/mock.js` mirrors the `addons_*` commands (`ui/mockaddons.js`, all but `addons_update`) with four sample
  add-ons; design flags `#noaddons` (empty list), `#addonslow` (an add-on that never answers), `#addondev` (developer mode with the practice
  store) and `#addonbroken` (a folder Hex cannot read). Route `#settings/addons`.
