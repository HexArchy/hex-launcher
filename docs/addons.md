# Hex Launcher add-ons

An add-on is a small package that adds one thing to Hex Launcher: a row on Home, an item in "Manage game" (Управление игрой), a list of
games for the library, a colour theme, or a few settings. Add-ons are built to be shared: an author signs them, puts them on any web
page, and Hex offers the next version to everybody who has them.

Quiet by design: the user sees them in **Settings > Add-ons** (Дополнения) as one row each, with its picture and whether it is on. The row opens the page of the
add-on, which has the switch and says what it does, who made it and what it may do. There is no promotion inside the launcher.

## Contents

0. [Your first add-on in five minutes](#your-first-add-on-in-five-minutes)
1. [The next steps](#the-next-steps) ([templates](#templates), [try every answer](#try-every-answer), [samples](#samples),
   [when something does not work](#when-something-does-not-work), [versions and compatibility](#versions-and-compatibility),
   [events](#events), [a store of your own](#a-store-of-your-own))
2. [Publish it](#publish-it), then the reference: [package and manifest](#package-and-manifest)
3. [Permissions](#permissions)
4. [Extension points](#extension-points)
5. [The `hex` API](#the-hex-api)
6. [Settings schema](#settings-schema)
7. [Themes](#themes)
8. [Replacing an integration](#replacing-an-integration)
9. [Rich capabilities and the UI kit](#rich-capabilities-and-the-ui-kit)
10. [Sandbox and limits](#sandbox-and-limits)
11. [Security model](#security-model)
12. [Installing and updating](#installing-and-updating)
13. [Signatures](#signatures) ([another key](#another-key), [when a key is lost or stolen](#when-a-key-is-lost-or-stolen))
14. [The update file](#the-update-file)
15. [The catalogue](#the-catalogue)
16. [The tool hex-addon](#the-tool-hex-addon)
17. [Testing](#testing)
18. [Planned](#planned)

## Your first add-on in five minutes

You need Hex Launcher and a text editor. No build step, no packages, no account.

1. **Settings > Add-ons > For developers:** switch the developer mode on. (Off again, it stops every add-on that runs from a folder.)
2. **"New add-on…":** a name, then the full path of a new or empty folder, for example `D:\addons\hello`. Hex writes a working example there and
   connects it.
3. **"Allow and turn on"** on the page that opens. Permissions work in developer mode exactly as they do for everybody.
4. **Look at it.** On Home go to the last tile (Library) and press Down, or click the arrow that opens the rows.
5. **Change it.** Open `main.js`, change a title, save. In under a second Hex says it restarted the add-on, and the row is new.

That is the whole cycle: save and look. Two more rows on the add-on's page for developers help when the result is not what you meant:

* **Log**: what the script writes with `hex.log.*` or `console.*`, every error with its line, every call Hex refused, and **every piece of your answers that Hex
  did not take, with the reason**: `home.section: entry 2 (my game): id is "my game": use letters, digits, . _ : and -, up to 64 of them`.
* **Check**: every mistake in the files, with the line and how to repair it.

If Hex refuses the files you saved (a mistake in the manifest, a file type that is not allowed), it says why and the last good version keeps running.
Files are not looked at while the window is hidden or a game is in front.

What is in the folder:

| file | |
|---|---|
| `hexaddon.json` | the manifest: who you are, what you add, what you ask for |
| `main.js` | your code; the one global is `hex` |
| `hexaddon.d.ts`, `jsconfig.json`, `hexaddon.schema.json` | completion and checks in editors such as VS Code. Never packed. |
| `hexaddon.test.json` | in some templates: what `hex-addon test` makes up. Never packed. |

## The next steps

`hex-addon` is a command line tool for the same things and a few more. It is built once, which takes a few minutes with [Rust](https://rustup.rs):

```
cargo install --locked --git https://github.com/HexArchy/hex-launcher hex-addon-cli
```

### Templates

```
hex-addon new my-store --template store
```

| template | |
|---|---|
| **row** | a row on Home; also what "New add-on…" in Hex writes |
| **web** | a row on Home with data from a web address: kept for an evening without a network, asked again every hour |
| **panel** | a block with buttons in "Manage game", which remembers what you pressed |
| **action** | an item in "Manage game" that opens a page, and a button in Settings that starts a game |
| **store** | a store on a web service: library, install, progress, cancel, uninstall, a setting for the access key |
| **task** | looks something up every hour and tells what is new |
| **event** | does something when a game ends: adds up the time and says it |
| **theme** | seven colours, no script |

Each of them passes `check`, `test` and `pack` as it is. Connect the folder with "Run from a folder…" on the page For developers.

### Try every answer

```
hex-addon test my-store
```

It needs [Node.js](https://nodejs.org) 22 or newer. Your script runs in the sandbox script of Hex, and the gate, the limits and the checks behind it are the code of
Hex itself. `test` asks once for everything the manifest promises, presses your buttons, delivers your events, and shows **what Hex makes of each answer**:

```
  answered  store.library (main): 2 games: Stone Garden, River Run
  answered  store.install (river): done, and no message
              river: downloading 25 %
  error     store.library: entry 3: it has no title; Hex does not know "name" here. Did you mean title?
```

A mistake is an `error` and the tool ends with 1; what may be meant is a `warning`.

**The user, the library and the web are made up.** `hexaddon.test.json` next to the manifest says what they are; every part of it may be left out:

```json
{
  "settings": { "token": "test" },
  "games": [{ "id": "steam:620", "title": "Portal 2", "installed": true, "lastPlayed": 1790000000 }],
  "web": {
    "/games": { "games": [{ "id": "a", "name": "A" }] },
    "POST /install": {},
    "/games/b": { "status": 404, "body": "" },
    "/down": null,
    "/downloads": { "inTurn": [{ "state": "downloading" }, { "state": "done" }] }
  }
}
```

A key of `web` is a part of the address, and the longest one that fits wins; `GET ` or `POST ` in front takes only that method. The value is the answer, as JSON or
as text. `{ "status", "body" }` is another status, `null` a site that does not answer, `{ "inTurn": [...] }` one answer after the other, the last one stays.
Without `web` every page answers `{}`, which is what "nothing found" looks like. The quickest way to a page of your own: open the address in the browser and
paste what it says, shortened to two or three entries.

* `--set token=abc` sets a setting for one run, `--web <file.json>` adds pages from another file, `--lang de` asks in another language.
* `--online` asks the real web, as Hex would. The actions of a store that change something (install, update, move, uninstall) are then left out: they would really
  happen.
* An add-on that asks the web is tried a second time without any network. If it fails then, that is a warning.

The code runs on your computer, outside the walls of Hex: test your own add-ons with it, not somebody else's.

### Samples

In [`examples/addons/`](../examples/addons). To try one, copy it out of the repository and use "Run from a folder…".

| sample | shows |
|---|---|
| `game-news` | **the one to read first**: a background task, notifications, an item in "Manage game", a command, a setting, two languages, a public web service, and what to do without a network |
| `forgotten-games` | a Home row from the library, a setting, an event |
| `short-games` | a Home row with two settings and its texts in three languages |
| `game-facts` | facts about a game from the web (Wikidata) in a panel: a slow or silent site, a cache, few requests |
| `theme-paper` | a colour theme, all seven colours |
| `theme-fjord`, `theme-dusk` | a theme, no code at all |
| `mock-store` | a store backend with simulated downloads: install, drive choice, pause, cancel, move, update, uninstall |
| `random-game` | a Home row written for API 1 |
| `ea-fix` | replacing a built-in integration |

### When something does not work

| you see | it means |
|---|---|
| The folder is listed under "Could not be read" | the reason is on the row. Most often: a folder dropped into the add-ons folder must be **named like its `id`**. "Run from a folder…" accepts any name. |
| `... is not in "permissions" of hexaddon.json` | add it to `permissions` in `hexaddon.json` |
| `... is not granted by the user` | the user has not allowed it. `hex.permissions.has(name)` tells without failing. |
| `needs "apiVersion": 2` | the manifest says 1 and asks for a permission that came with API 2 |
| The row shows old data | Hex keeps the answer. Ask for a new one with `hex.refresh()`, for example from a task, see [Fresh data](#fresh-data) |
| `keys are 1 to 64 characters` or `storage is full` | a key made of the `id` of a game. Keep all games in one value, see the end of [Events](#events) |
| `Cannot read properties of null` in an event of a game | `game` is `null` without `games.read`, and the user may refuse it |
| `main.js ends inside something` | a bracket, a brace or a quote is open to the end of the file, so no line can be named. The part changed last is the first place to look |
| The row is not on Home | an installed add-on's row is off until the user turns it on in Settings > Look > Home |
| A tile, a game, a picture or a part of a panel is missing | the Log says which one and why, once for each new mistake. Usually an `id` with spaces or used twice, no `title`, a picture from the web, or more than 30 tiles. A library game is also dropped when Hex does not open its `launch`; a tile stays and only loses it. |
| "Hex did not open this link" (Hex не открыл эту ссылку) | the `launch` is a store link that does more than show a page, see [Links and programs](#links-and-programs) |
| `api_version` | a call that came with API 2, and the manifest says 1. Write `"apiVersion": 2`. |
| `rate_limited` | too many calls; the message says how many are allowed, see [Sandbox and limits](#sandbox-and-limits). Load a list once, not per game. |
| `there is no handler '...'` | a name Hex does not ask for; the message lists those it does |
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

Games the user hid never appear in events, as in `hex.games.list()`; a game hidden just now is named once more, in `removed`. Panels,
metadata and launch hooks are not asked about a hidden game either, and a tile that names one is drawn as your own tile. Only an action
the user presses on such a game (`gameActions`) gets its id.

`game.stopped` is the way to react to the end of a game (the hook `launch.after` runs right after the **start**). The template `event` does it. Two things
to know: `game` is `null` when the user did not allow `games.read`, and what belongs to a game is kept in **one value for all games**, because an `id` is not
always a valid key of `hex.storage` and there are 128 keys at most:

```js
const played = await hex.storage.get('played', {});
played[game.id] = (played[game.id] ?? 0) + seconds;
await hex.storage.set('played', played);
```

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

Put the folder into the add-ons folder (Settings > Add-ons > "Open the add-ons folder"), or install its `.hexaddon` file with Settings > Add-ons >
"Install from a file…". The add-ons folder is `%USERPROFILE%\.hex-launcher\addons` on Windows, `~/Library/Application Support/Hex Launcher/addons` on
macOS and `~/.local/share/hex-launcher/addons` (or under `$XDG_DATA_HOME`) on Linux; a portable Hex keeps it in `data\addons` next to the
program. Hex looks into it when it starts and when Settings > Add-ons is opened. A new add-on starts **off** with nothing granted: open it,
review the permissions, "Allow and turn on".

## Publish it

You need the tool `hex-addon` ([above](#the-next-steps)) and a GitHub account; any web space with https does as well. All but `test` can also be done inside
Hex, on the page of the add-on under For developers: "Make a .hexaddon file" writes the same files into `<your folder>-release`.

1. **Your key, once in your life as an author.**

   ```
   hex-addon key new
   ```

   It prints where the key file is and its short form, five groups of four characters. **Copy the file to a second safe place now.** Whoever
   has it can sign as you; without it nobody, you included, can update your add-ons.

2. **The add-on.** One folder for the repository, in it one for the add-on. Yours, or a new one:

   ```
   mkdir hello
   cd hello
   hex-addon new addon --name "Hello" --id io.github.yourname.hello --author "Your Name"
   ```

   Take your GitHub name for `yourname`, in small letters. The `id` is for ever: a new `id` is a new add-on, and `dev.example...` from the template is a
   placeholder. After you changed it, use "Run from a folder…" again, and "Remove from Hex" for the old one.

3. **Say where updates are.** Add two lines to `addon/hexaddon.json`, and make the version `1.0.0`:

   ```json
   "version": "1.0.0",
   "updateUrl": "https://yourname.github.io/hello/update.json",
   "whatsNew": "The first version",
   ```

4. **Check, test, sign and pack**, all in one.

   ```
   hex-addon pack addon --out docs
   ```

   A mistake in the files or in an answer is shown, and then nothing is packed. In `docs` are now the package, its `.sha256` and `update.json`.

5. **Publish.** Make a public repository called `hello` on GitHub, and then:

   ```
   git init -b main
   git add .
   git commit -m "Hello 1.0.0"
   git remote add origin https://github.com/yourname/hello.git
   git push -u origin main
   ```

   On GitHub: Settings > Pages > "Deploy from a branch", branch `main`, folder `/docs`. After a minute
   `https://yourname.github.io/hello/update.json` opens in the browser. Give people the link to the `.hexaddon` file next to it: they install
   it with Settings > Add-ons > "Install from a file…".

**The next version:** change the code, raise `version`, write what is new into `whatsNew`, `hex-addon pack addon --out docs`, commit, push. Hex
offers it to everybody who has the add-on within a day.

Two things about GitHub: files under **Releases** cannot be the update address, because GitHub sends every download on to another host and Hex
does not follow there. And with a domain of your own for Pages, write that domain into `updateUrl`, not `github.io`.

### Let GitHub do it

With this file as `.github/workflows/publish.yml` a pushed tag is checked, signed and published. Put the text of your key file into the
repository secret `HEX_ADDON_KEY` (Settings > Secrets and variables > Actions), and set Settings > Pages > Source to "GitHub Actions".
A key that lies with GitHub is as safe as your GitHub account; the way by hand above never gives it away.

```yaml
name: publish
on:
  push:
    tags: ['v*']
permissions:
  contents: read
  pages: write
  id-token: write
jobs:
  publish:
    runs-on: ubuntu-latest
    environment: github-pages
    steps:
      - uses: actions/checkout@v4
      - uses: actions/setup-node@v4
        with:
          node-version: 22
      # whoever can change this tool gets your key: add --rev <commit> to build exactly the one you looked at
      - run: cargo install --locked --git https://github.com/HexArchy/hex-launcher hex-addon-cli
      # only this step sees the key, and nothing of the add-on has run before it. Beside this key pack does not test
      - run: hex-addon pack addon --out site
        env:
          HEX_ADDON_KEY: ${{ secrets.HEX_ADDON_KEY }}
      # runs the add-on's code: a mistake stops here, before anything is published
      - run: hex-addon test addon
      - run: hex-addon verify site/*.hexaddon
      - uses: actions/upload-pages-artifact@v3
        with:
          path: site
      - uses: actions/deploy-pages@v4
```

## Package and manifest

A package is a **folder** or a **`.hexaddon` file** (a zip with `hexaddon.json` at the top; a single top-level folder is accepted).

Allowed files: `.js`, `.json`, `.png`, `.jpg`, `.jpeg`, `.webp`, `.gif`, `.txt`, `.md`. Anything else (exe, dll, wasm, bat, ps1, lnk, svg,
html) refuses the whole package: **add-ons carry no native code**. A file with an allowed name and the content of a program or an archive is
refused too. When Hex reads or packs a **folder** it skips development files (`.ts`, `.map`, `jsconfig.json`, `tsconfig.json`,
`package.json`, `package-lock.json`, the schema, `node_modules`), finished packages (`.hexaddon`, `.sha256`) and everything that starts with
`.`. In a `.hexaddon` file the ones of an allowed type are left out as well, so a signature must not name them (`hex-addon` never does); one with a `.ts` or `.map` is refused.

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
| `icon` | optional, a png / jpg / webp inside the package, square, 256 pixels or more. Shown in the list and on the add-on's page; without one Hex shows the first letter of the name. |
| `entry` | the script. Required for everything Hex asks code about. Themes, wallpapers, settings and language files need none. |
| `permissions` | list of up to 16, see below. Every contribution except `settings` and `locales` needs its own permission. |
| `overrides` | optional, up to 4 built-in integrations this add-on can replace (`["ea"]`); needs `override:<id>` and `contributes.provider`, see [Replacing an integration](#replacing-an-integration). |
| `contributes` | what it adds, see below. |
| `updateUrl` | optional, the https address of the [update file](#the-update-file) (API 2). Works for signed packages only. |
| `whatsNew` | optional, string or per-language map, up to 400 characters: what this version brings (API 2). |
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

Which one do you need?

| you want to | take | |
|---|---|---|
| show a row of games or tiles on Home | `homeSections` | the script picks them, Hex draws them |
| show data from a web address | `homeSections` with `net:<host>` | the template `web`. An add-on has **no tab or page of its own**: a row on Home, or a panel in "Manage game" |
| do something when a game starts or ends | `events` | `game.started`, `game.stopped`, see [Events](#events) |
| tell something about one game | `gamePanels` | any facts, as short rows of text; shown in "Manage game" |
| fill in developer, publisher, release, genres, description | `metadata` | exactly these fields. Anything else (series, engine, scores) is a panel |
| do something with one game | `gameActions` | an item in "Manage game" |
| bring games that Hex does not find | `librarySources` | a list, each with its start link or program |
| install, pause, update and start games of your own | `stores` | see [A store of your own](#a-store-of-your-own) |
| change colours | `themes` | no script |

The `id` of a game is its source, a colon and the source's own id. For Steam that is the app id: `steam:730`. For all others take it as it is and
do not read anything out of it.

### Home sections

`contributes.homeSections: [{ "id": "random", "title": "..." }]`, permission `home.sections`, handler `home.section`.

The user turns the row on in Settings > Look > Home (off by default; on for an add-on connected from a folder in developer mode). It then opens
with Down on the Library tile or with "Rows" in the corner. Handler input `{ section, lang }`, answer `{ items: [tile, ...] }` (or a bare
array), up to 30 tiles.

Hex asks when it starts, after a change of the add-on, its settings or its permissions, when Settings > Add-ons is opened, and after
`hex.refresh()`. It keeps the answer in between: opening Home does not ask again.

<a id="fresh-data"></a>
**Fresh data.** A row with something from the web is as old as the last question. A task (`contributes.tasks`, permission `background`) that calls
`hex.refresh()` brings it up to date, a button (`contributes.commands`) does it when the user presses. The template `web` shows the task.

```js
{ id: 'a', title: 'Text', subtitle: 'optional', art: 'img/a.png', launch: { url: 'https://example.com' }, game: 'steam:730' }
```

* `id`: letters, digits, `.`, `_`, `:`, `-`, up to 64, unique in the list. `title` is cut at 80 characters, `subtitle` at 120.
* `art`: a png / jpg / webp inside the package, or a `data:image/png|jpeg|webp|gif;base64,...` url with up to 150 KB of base64. **A picture from the web cannot be shown**: such
  an address is dropped (the tile stays), and `hex.net.fetch` gives text, so an add-on cannot fetch the picture itself either.
* `launch`: what opens when the user presses the tile: `{ url }`, or with `launch.exe` `{ exe, args }`. See [Links and programs](#links-and-programs).
* `game`: the id of a real library game (needs `games.read`). Hex then shows that game with its own art and behaviour.
  The rule for `id` applies here too, so a game whose Hex id has other characters (a game in a CrossOver bottle has `/`) cannot be named.
* Without `launch` and `game`, activating the tile calls the handler `tile.activate` with `{ section, item, lang }`. It may answer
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

One row per action in "Manage game" > Add-ons, with the add-on's name under it. Input `{ action, game, lang }`; `game` is `{ id, title, source,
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
| `hex.i18n.t(key, vars?)` | | text from the add-on's own language files in the UI language, see [Localisation](#localisation); `hex.i18n.lang` is the language of Hex (`en`, `ru`, `de`, `fr`, `es`, `pt-BR`, `pl`, `tr`, `uk`, `zh-CN`, `ja`, `ko`). Both use `en` until Hex has asked a handler something: requests carry the language, events do not |
| `hex.settings.get()` | | current values of the declared settings (defaults filled in) |
| `hex.storage.get(key, fallback?)` | `storage` | value, else `fallback` (API 2), else `null` |
| `hex.storage.set(key, value)` | `storage` | any JSON; keys `[A-Za-z0-9._:-]`, up to 64 characters (the `id` of a game may hold others). `true` |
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

**Do not wait for the web inside a handler longer than 4 s.** A request may take 12 s, a handler has 5 s, and three timeouts within ten minutes
switch the add-on off. Answer with what you have, let the request go on, and keep its result for the next time. `examples/addons/game-facts` does it:

```js
const late = new Promise((_, no) => setTimeout(() => no(new Error('too slow')), 4000));
const facts = await Promise.race([lookUp(game), late]);   // lookUp stores what it found, also when nobody waits any more
```

Keep answers with `hex.storage`: one value may hold the facts of many games, and an id of a game is not always a valid key.

Besides `hex` the script has what JavaScript itself has, and `setTimeout`, `setInterval`, `URL`, `URLSearchParams`, `TextEncoder`, `structuredClone`,
`crypto` and `console`. There is no `fetch`, no page and no file.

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

| variable | what it paints |
|---|---|
| `--bg-base` | the window behind everything |
| `--bg-layer` | the background while there is no picture |
| `--bg-plain` | the background of a game without a picture |
| `--bg-settings` | Settings and the pages that look like it |
| `--tint` | the shade over a picture that keeps the text on it readable |
| `--accent` | switches, bars and the chosen item, when the user picked no other accent |
| `--accent-ink` | text and signs on the accent |

**Themes are dark.** Hex writes in white and a theme cannot change that, so a light background cannot be read; `check` warns. `hex-addon new
<folder> --theme` starts one.

A theme sets at least one of them; the channels are separated by one space. Anything else (other names, `url(...)`, `;`, `{}`, other
formats) makes the manifest invalid. The user picks an add-on theme in Settings > Look (Оформление) > Theme; picking a built-in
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
* **Nothing changes by installing it.** The user switches it on with one row of the add-on's page, "Replace the built-in EA" (marked
  "Careful"; "Allow and turn on" skips it). The row says what it means (the add-on will see your EA games and decide what starts) and asks
  first; the yes grants `override:ea`, turns the add-on on and chooses it. While other permissions are missing it grants nothing and says
  so. The backend refuses without that confirmation.
* **Switching back**: the same row off (`addons_clear_override`, and `override:ea` is taken back). Turning the add-on off, removing it, or revoking the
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
| `storeSources: [{id, title, kind: "deals" \| "prices"}]` | `store.data` `{ source, lang }` -> `{ items: [{ id, title, url?, art?, currency?, price?, regular? }] }`, up to 60 | `deals`: a row on Home with your title, price and discount under each tile; off until the user turns it on in Settings > Look > Home (on in developer mode). Pressing a tile opens `url`. `prices`: nothing yet, it is not asked. `url` is a page as in [Links and programs](#links-and-programs), `currency` three capital letters |
| `metadata: [{id, title}]` | `metadata.get` `{ provider, game, lang }` -> `{ description, developer, publisher, release, genres, art }` | developer, publisher, release, up to 8 genres and the first 200 characters of the description in "Manage game". `art` is not used yet. Needs `games.read` too |
| `wallpapers: [{id, name, image}]` | none | entries in Settings > Look > Wallpaper (the image is copied into the wallpapers folder) |
| `launchHooks: [{id, when: "before" \| "after", timeoutMs}]` | `launch.before` / `launch.after` `{ hook, game, lang }` -> `{ toast? }` | `timeoutMs` 100-3000 (default 1500); "before" hooks share 3 s in total, not counting the time an add-on that is not running yet needs to start (up to 6 s); failures are ignored (a slow one gets a strike). "after" runs right after the start, not when the game ends. Not for games that come from add-ons |
| `commands: [{id, title}]` | `command.run` `{ command, lang }` -> `{ toast?, launch?, play? }` | buttons on the add-on's page |
| `tasks: [{id, everyMinutes}]` | `task.run` `{ task, lang }` | `everyMinutes` 15-1440. The **host** decides what is due (never more often than 15 min, none in the first minute, at most 2 per check, one check a minute, none while the window is hidden or a game is in front). Every task is due at the first check after Hex starts. A run may take 8 s. One timer exists only while an enabled add-on has tasks |
| `locales: {ru: "locales/ru.json", en: ...}` | `hex.i18n.t` | see below |

### UI kit

A panel answer is `{ ui: node }`, or `null` when there is nothing to say about this game (then there is no block). A node is one of (anything else is dropped; at most 60 nodes, stacks up to 3 deep). Text is cut:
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

When the editor marks a list you built with `map`, say what it is: `/** @type {HexNode[]} */ const buttons = names.map((n) => ({ type: 'button', id: n, label: n }));`.

### Localisation

`contributes.locales` maps a language to a JSON file of flat `"key": "text"` pairs (up to 8 languages, 300 keys, 400 characters per text, 64
KB per file; the file and its size are checked at install, what is beyond the other limits is left out). Up to 8 variables per call, 80
characters each.

Hex speaks `en`, `ru`, `de`, `fr`, `es`, `pt-BR` (`pt` counts for it as well), `pl`, `tr`, `uk`, `zh-CN`, `ja` and `ko`. An add-on has two kinds of texts:

* **in the manifest** (`name`, `title`, `label`, `description`, `whatsNew`): a map instead of a text, `{ "en": "Hello", "de": "Hallo" }`;
* **in the script**: `await hex.i18n.t('hello', { name })`, which fills `{name}`.

```json
"contributes": { "locales": { "en": "locales/en.json", "de": "locales/de.json" } }
```

**A missing text is never an error.** For both kinds Hex takes the language of the user, else English, else any language that has the text; for a
key no file has it shows the key. So write English whole, and bring the other languages as far as you have them. An add-on with plain texts, or
without `locales`, is shown to everybody as it is.

`hex-addon check` (and "Check" in Hex) names what is missing: a language that lacks texts, a key of the script that no file has, `{name}` lost
in a translation, no English, a language Hex does not speak. These are warnings, the add-on installs. A key put together in the script
(`'state.' + x`) cannot be checked. Try a language with `hex-addon test <folder> --lang de`.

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
  So do texts (`hex.i18n.t`): 100/s (burst 400).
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
* **One id, one author.** The first install remembers the author's key. A package with the same `id` and another key never gets the grants, the
  storage or the settings of the add-on it replaces ([Signatures](#signatures)).
* **Updates go up only**, are checked before they are offered and again when they are taken, and ask for every new permission.
* **Known limits.** A signature does not prove who the author is, only that it is the same one as before; between unsigned packages of one
  `id` Hex cannot tell any difference. Whoever controls the web space of an add-on can hold updates back, but not change them. The [stop list](#the-stop-list) reaches only a Hex that has a catalogue and the net. An add-on can use memory until its sandbox crashes.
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
  The storage of each add-on is kept the same way, with its last good copy in `<file>.bak`; a `set` that cannot be saved fails and changes nothing.

## Installing and updating

Local install: a `.hexaddon` file chosen in Settings > Add-ons, or just drop a folder into the add-ons folder (developers: "Run from a folder…"). An install checks
everything **before** anything is written (paths, sizes, file types, signature, manifest, entry). A folder dropped in by hand gets the same checks each time Hex
looks into the add-ons folder; one that fails is listed under "Could not be read" with the reason, and does not run. A sibling file `<name>.hexaddon.sha256` (the hash, first 64 hex characters) is verified when present. Removing an add-on deletes its storage and settings.

Installing an add-on that is there already:

| the package is | then |
|---|---|
| by the same author, newer or the same version | an update: grants, settings and storage stay, grants as far as the new manifest still declares them; new permissions need a new grant |
| by the same author, older | Hex asks first, then as above |
| signed by another key, or not signed while the installed one is | **another add-on**. Hex says so in plain words. After a yes the old one goes with its storage, settings and grants, and the new one starts off with nothing |
| signed, and the installed one is not | the same author as far as anybody can tell: an update, and from now on this key counts |
| not signed, and the installed one is not either | an update, as it was before signatures |

**Updates by themselves.** For an add-on that is signed and names an `updateUrl` Hex looks at most once a day, while the add-on is on, or when
the user presses "Check now". The user can switch the daily look off. The request is a plain `GET` of the address: no cookies, no id, no
version, the same for everybody ([privacy.md](privacy.md)). What Hex finds it downloads, checks, and offers; **nothing is installed without the user.** Updates that ask
for nothing new are taken together with one press. One that asks for a new permission shows it in words and is allowed or refused by itself.
`launch.exe` and `override:<id>` are never granted along with an update.

**When the new version does not start** (the script fails, or no answer within the time for a start), the old one comes back with its files,
grants, settings and storage as they were, and Hex does not offer that version again.

An add-on in developer mode is never updated: its folder is the author's.

## Signatures

A signature says **"the same author as before"**. It does not say who the author is: the name in the manifest is what the author wrote. The
details of an add-on show the key's short form (the first 80 bits of the sha-256 of the public key), so that people can compare it with the one on the author's page.

The key is **Ed25519**. Hex signs and checks with `ring`, which was there already. (The updater's format, minisign, was the alternative: the
library in Hex only checks, and one signature over the zip file could not say *which* file was changed, nor carry a handover.) The key file is PKCS #8 in PEM; one made with `openssl genpkey -algorithm ed25519` works too.

A signed package holds `hexaddon.sig.json`:

```json
{
  "format": 1,
  "id": "io.github.yourname.hello",
  "version": "1.0.0",
  "key": "<public key, base64, 44 characters>",
  "files": { "hexaddon.json": "<sha-256>", "main.js": "<sha-256>" },
  "signature": "<base64, 88 characters>"
}
```

The signature is over this text (UTF-8, `\n` between the lines, none at the end; the files sorted by the bytes of their path):

```
hexaddon-package/1
<id>
<version>
<key>
<number of files>
<sha-256 in small letters> <path>
```

Every file of the package except `hexaddon.sig.json` is in the list, and nothing else. A file that was added, changed or is missing refuses the
whole package. File names in a signed package are ASCII. The hashes are of the files as Hex unpacked them, so what is checked is what is
installed. A package whose signature does not fit is refused, never treated as unsigned.

**Unsigned packages** stay possible. Hex then says that it cannot confirm who made it, and offers no updates. `.sha256` is only a check of the
download, not a signature.

### Another key

To move an add-on to another key (a new computer, a new maintainer), the old key signs it over:

```
hex-addon key handover addon --to "<new public key>" --key old.key
```

This writes `hexaddon.handover.json` next to the source. Keep it there: `pack` puts it into every package from now on, so that people who come
from an old version can follow. From then on only the new key counts for everybody who took a version signed with it. Up to 8 handovers.
What is signed is `hexaddon-handover/1\n<id>\n<old key>\n<new key>`: a handover is for one add-on.

### When a key is lost or stolen

* **Lost:** nobody can update the add-on. Publish it again with a new key; users are told it is another add-on and start fresh.
* **Stolen:** the thief can sign as you. They still need your web space (or a user who installs their file by hand), and every new permission still needs the
  user's yes. Hand over to a new key **at once** and publish: everybody who takes that version is out of the thief's reach. Then tell the owner of
  the catalogue both public keys: the [stop list](#the-stop-list) switches off everything the stolen key signed and lets only your new key follow.

## The update file

A static JSON file at the `updateUrl` of the manifest. `hex-addon pack` writes it.

```json
{
  "format": 1,
  "id": "io.github.yourname.hello",
  "versions": [
    {
      "version": "1.1.0",
      "apiVersion": 2,
      "url": "https://yourname.github.io/hello/io.github.yourname.hello-1.1.0.hexaddon",
      "sha256": "<64 hex characters>",
      "size": 12345
    }
  ]
}
```

* `updateUrl` is https on the usual port, a public name, ends with `.json`, up to 300 characters, without `?` and `#` (nothing in it can tell one
  user from another). It needs `"apiVersion": 2`.
* The packages lie **on the same host**. Up to three redirects are followed, on the same host only. Private and local addresses are refused.
* The file has up to 64 KB and 50 versions, a package up to 8 MB. `size` and `sha256` must be exact.
* Hex takes the highest version whose `apiVersion` it speaks (a pre-release only when there is nothing else), and only one **above** the
  installed version. So a list can hold an old version for old Hexes next to a new one.
* The list is trusted with nothing: version, text, permissions and author come from the signed package. Taking a version out of the list takes
  the offer back where it was not installed yet.
* A new `updateUrl` arrives with an update signed by you. Keep the old address alive for a while.

## The catalogue

A signed list of add-ons that a Hex can show under Settings > Add-ons > Catalog. **No build has one yet**, and then there is no such row.
Debug and selftest builds take one from `HEX_ADDONS_REGISTRY` (its address) together with `HEX_ADDONS_REGISTRY_KEY` (its public key).

```json
{
  "format": 1,
  "serial": 12,
  "addons": [
    {
      "id": "io.github.yourname.hello",
      "name": { "ru": "Привет", "en": "Hello" },
      "author": "Your Name",
      "description": "A row on Home",
      "key": "<public key of the author>",
      "versions": [ { "version": "1.1.0", "apiVersion": 2, "url": "https://...", "sha256": "...", "size": 12345 } ]
    }
  ]
}
```

* Next to it lies `<address>.sig`: the base64 signature of the catalogue's owner over `hexaddon-catalog/1\n<sha-256 of the file>`.
  `hex-addon catalog sign catalog.json` writes it, `catalog check` finds mistakes.
* Up to 2 MB and 5000 add-ons, no `id` twice. One broken entry refuses the file. Unknown fields are ignored.
* `serial` goes up with every change. A Hex that has seen 12 takes nothing below 12.
* `key` pins the author: a package signed by anybody else is refused. Packages may lie on any public host.
* Hex reads it at most once a day and when the user opens it. When it cannot be had, Hex asks again after an hour, then after two, four and so on up to a day. Opening an entry downloads and checks the package and shows its picture and permissions;
  only "Install" installs it, switched off and with nothing granted.
* **It has no power over what is installed.** For an installed add-on the author's key that Hex remembers counts, not the one in the list. An
  add-on without an `updateUrl` gets its updates from the catalogue, by the same rules as from an update file.

### The stop list

A part of the catalogue, under the same signature and the same `serial`. So it comes with the file Hex reads anyway: no other request, no other address.

```json
"stopped": [
  { "key": "<stolen public key>", "newKey": "<the author's next key>", "reason": "stolen-key" },
  { "id": "io.github.yourname.hello", "below": "1.2.0", "reason": "unsafe" }
]
```

* An entry names an `id`, a `key` (of an author) or both, and may narrow an `id` with `below`: only versions under this one. All that is given has to
  fit. `reason` is `stolen-key`, `harmful` or `unsafe`. The words the user reads are Hex's own: the list carries no text and no link.
* `newKey`: the one key the stolen one may have handed over to. A package with any other handover from the stolen key is refused, because the thief can sign one too.
  An add-on that is installed already and came to its present key that way is switched off as well.
* **It can only stop.** An add-on that is on is switched off, with one line that says which and why; it cannot be switched on, installed or updated to a
  stopped version. Files, data and permissions stay, and the user can remove it. A repaired version is offered as always, and the user switches it on.
  Lifting a stop switches nothing on either.
* **It never goes back.** An older `serial`, a wrong signature or a broken file changes nothing. Without a net the last good list counts.
* With a catalogue, Hex reads it once a day (sooner after a failed look, see above) when any add-on is on, also for add-ons that are unsigned or have an `updateUrl`. The switch "Look for new versions" stops that too.
* An add-on that runs from a folder in developer mode is not stopped: that is where its author repairs it.
* Up to 1000 entries. One broken entry refuses the whole file, and the last good one stays.

`hex-addon catalog stop catalog.json --id <id> --below 1.2.0 --reason unsafe` adds an entry and raises the `serial`; then `catalog sign`. To lift a stop, take
the entry out, raise `serial` and sign. Whoever takes over the key of the catalogue could switch add-ons off, but not install, start or delete anything.

## The tool hex-addon

The same rules as in Hex: it is the same code. `hex-addon --help` lists all of it. In the folder of an add-on, `check`, `test` and `pack` need no `<folder>`.

| command | |
|---|---|
| `new <folder> [--template] [--name] [--id] [--author]` | an add-on that works at once, see [Templates](#templates) |
| `check [<folder>]` | the mistakes Hex would find, as `file:line`, and how to repair them |
| `test [<folder>] [--set <key>=<value>] [--lang <language>] [--web <answers.json>] [--online]` | see [Try every answer](#try-every-answer) |
| `key new`, `key show` | your key; its public part and short form |
| `key handover <folder> --to <public key>` | see [Another key](#another-key) |
| `pack [<folder>] [--out <folder>] [--unsigned] [--no-test]` | tests it, then makes package, `.sha256` and update file, by default in `<folder>-release` |
| `sign <file.hexaddon>` | signs a finished package |
| `verify <file or folder>` | whose it is, and whether every file is as it was signed |
| `catalog check`, `catalog stop`, `catalog sign` | for whoever runs a catalogue |

The key is looked for in `--key <file>`, then in the variable `HEX_ADDON_KEY` (the text of the file), then in `.hex-addon/author.key` in your
home folder. `pack` and `check` refuse a folder that holds a private key. It ends with 0 when all is well, 1 when it found something, 2 when it could not work.

`check` also names a permission the script does not use, and a title of a game that never comes without `games.read`. It reads the script as text only: a mistake in the JavaScript itself is found by `test`, with its line. So `pack` runs `test` first when the add-on has
a script, and packs nothing when it fails; `--no-test` leaves it out. Without Node.js it says so and packs. With the key in `HEX_ADDON_KEY` it runs
nothing of the add-on, because that code could read the key: give `test` a step of its own, as in the workflow above.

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
* **A catalogue in released builds.** The code is there and tested ([The catalogue](#the-catalogue)); it waits for an address and a key.
* Persisting the scheduled-task clock across restarts (it restarts with the app), a notification-centre entry for `hex.notify`.

### Decided: not for add-ons

| | why not |
|---|---|
| Play next | its order comes from what was played and when, hidden games included. A row of your own with `games.activity` can suggest games already |
| Guides | which guide is open tells what somebody plays right now. A panel can offer a link to a page |
| "Will it run" | it would hand out the parts of the computer, and those recognise a person |
| Gallery | pictures show names, chats and hidden games |
| Screen and sound | a change would stay after the add-on is gone, and the names of screens and headphones recognise a person |

## Testing

* `cargo test -p hex-addons`: manifest validation, permission gating, the message API (storage, notify, fetch rules), quotas, rate limits,
  strikes, themes, settings schema, package safety (zip-slip, native code, sizes), signatures, updates and the catalogue, and that the bundled
  examples are valid. `src/attacks.rs` holds one test per attack: rollback, swapped keys, zip tricks, odd names, two packages with one id, a
  catalogue or an update host taken over, a stolen key, a stop list that is old, forged or gone. `cargo test -p hex-addon-cli` runs the tool, and with it every sample and every template: each has to answer all it promises without a warning (Node.js needed). `src/sync.rs` compares this guide, `hexaddon.d.ts` and the schema with the code: names, permissions, codes, limits.
* `npm test`: the real sandbox script against scripts that misbehave (`tests/js/addonruntime.test.mjs`, without a browser); the schema judges the same manifests as Hex (`tests/js/addonsdk.test.mjs`).
* UI (in `crates/hex-app`): `ui/mock.js` mirrors the `addons_*` commands (`ui/mockaddons.js`) with four sample
  add-ons; design flags `#noaddons` (empty list), `#addonslow` (an add-on that never answers), `#addondev` (developer mode with the practice
  store) and `#addonbroken` (a folder Hex cannot read), `&aupd` (updates wait), `&acat` / `&acat=lost` (a catalogue, one that does not open), `&aother` / `&aolder` (the
  questions before an install), `&akey` (an author's signature), `&astop` (a stopped add-on). Route `#settings/addons`.
