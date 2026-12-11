# Hex Launcher architecture and contracts

Hex Launcher is a game launcher for one Windows 11 PC (Rust, Tauri 2, static HTML/CSS/ES-module UI). All UI text is Russian.
`src/` and `dotnet/` in the repo root are leftovers of an abandoned Playnite fork: ignored by git, never build there.

## Workspace

| crate | owns | depends on |
|---|---|---|
| `hex-core` | pure types and traits, no IO, serde camelCase wire format | serde, thiserror |
| `hex-sources` | one isolated adapter per launcher (`steam`, `epic`, `ea`, `riot`, `gog`, `ubisoft`, `battlenet`), `all_sources()`, `scan_all()` | core |
| `hex-store` | persistence, merge of scans with user state, image whitelist, Playnite import, launch service | core, sources |
| `hex-app` | Tauri shell: thin commands, events, `heximg` protocol, `ui/` | all |

Ownership: a signature in `hex-core` or a `pub` item listed here is final. Fill in stubs, do not change signatures. If a change is
unavoidable, update this document and tell the other owners.

Build: `export PATH="$HOME/.cargo/bin:$PATH" RUSTUP_TOOLCHAIN=stable RUSTUP_AUTO_INSTALL=0; cargo build --workspace; cargo test --workspace`.
Binary: `target/debug/hex-launcher.exe`.

## Core types (hex-core)

* `Source` enum, wire = lowercase string: `steam epic ea riot gog ubisoft battlenet custom`. `Source::ALL` is the launcher-bar order
  (Steam, Epic, EA, Riot, GOG, Battle.net, Ubisoft, Custom). `make_id(native) -> "steam:578080"`.
* `Game` (wire, camelCase): `id, source, title, installed, installDir?, sizeBytes?, playtimeSecs, lastPlayed? (unix s), cover?, hero?, logo?, icon?`
  (absolute local file paths, never URLs), `favorite, hidden, exeHint?`. Optional fields are always present as `null`.
* `ScannedGame`: what an adapter reports (`source, nativeId, title, installed, installDir?, sizeBytes?, playtimeSecs, lastPlayed?, cover?, hero?, logo?, icon?, exeHint?`),
  no user state. `Game::merge(scanned, &UserState)` takes the max of playtime and last-played.
* `UserState { favorite, hidden, playtimeSecs, lastPlayed?, sessions: [{start, secs}] }`: survives rescans.
* `LaunchCmd` is data, never executed in sources: `{"kind":"uri","uri":"steam://rungameid/1"}` or
  `{"kind":"exe","exe":"x.exe","args":[],"cwd":null}`.
* `LauncherInfo { installed, exe? }`, `SourceError` (`NotInstalled | Unsupported | Io | Parse | Other`).
* `trait LibrarySource: Send + Sync { id(); detect() -> LauncherInfo; scan() -> Result<Vec<ScannedGame>, SourceError>;
  launch_cmd(&Game); install_cmd(&Game); open_launcher_cmd() }` (the last three return `Result<LaunchCmd, SourceError>`).
* `Settings` (see below), `LibraryPayload`, `LauncherSummary`, `GameStateEvent`, `GameRunState`, `summarize_launchers()`.
* `SCHEMA_VERSION = 1`.

### Rules for sources
Read-only. Copy database files before opening. Never read tokens, cookies or passwords. Never sign in, never execute or install anything.
Return `LaunchCmd` data only. One failing source must not break others: `scan_all` isolates `Err` and panics per source.
Custom games have no adapter (the store owns them later).

## IPC contract (Tauri commands and events)

JSON, camelCase. Tauri maps JS argument keys camelCase -> Rust snake_case, so JS passes `{ id }`, `{ source }`, `{ settings }`, `{ fullscreen }`.
Every command returns a Promise; errors reject with a plain string (English diagnostic text, the UI shows its own Russian message).

| command | args | returns |
|---|---|---|
| `get_library` | none | `LibraryPayload` |
| `refresh` | none | `LibraryPayload` (rescans all launchers off the UI thread, emits `library-changed`) |
| `play` | `{id}` | `null` (returns once the command is issued; progress via `game-state`) |
| `install` | `{id}` | `null` (opens the launcher install dialog) |
| `open_launcher` | `{source}` | `null` |
| `open_folder` | `{id}` | `null` (Explorer on `installDir`) |
| `set_favorite` | `{id, favorite}` | `null`, emits `library-changed` |
| `set_hidden` | `{id, hidden}` | `null`, emits `library-changed` |
| `get_settings` | none | `Settings` |
| `set_settings` | `{settings}` (full object) | `Settings` (clamped, persisted) |
| `window_minimize` / `window_close` | none | `null` |
| `window_toggle_maximize` | none | `bool` (is maximized afterwards) |
| `window_is_maximized` | none | `bool` |
| `window_set_fullscreen` | `{fullscreen}` | `null` |
| `get_components` | none | `ComponentInfo[]` (optional downloadable components; today only `realesrgan`) |
| `install_component` | `{id}` | `ComponentInfo` (state `downloading`; returns at once, progress via `component-progress`) |
| `remove_component` | `{id}` | `ComponentInfo` (stops the enhancer, deletes the folder) |

```ts
type Source = "steam"|"epic"|"ea"|"riot"|"gog"|"ubisoft"|"battlenet"|"custom";
interface HeroArt { path:string; width:number; height:number; kind:"hero"|"upscaled"|"lanczos"|"background"|"playnite"|"screenshot" }
interface ComponentInfo { id:string; version:string; state:"absent"|"downloading"|"ready"|"failed"; progress:number /*0..1*/; error:string|null; sizeBytes:number|null }
interface Game { id:string; source:Source; title:string; installed:boolean; installDir:string|null; sizeBytes:number|null;
  playtimeSecs:number; lastPlayed:number|null; cover:string|null; hero:string|null; heroes:HeroArt[]; logo:string|null; icon:string|null;
  favorite:boolean; hidden:boolean; exeHint:string|null }
interface LauncherSummary { source:Source; name:string; installed:boolean; gameCount:number; installedCount:number }
interface LibraryPayload { games:Game[]; launchers:LauncherSummary[] }
interface Settings { view:"home"|"library"; segment:"installed"|"all"|"favorites"; sort:"recent"|"name"|"time"|"size";
  launcher:Source|null; coverSize:number /*120..360*/; showHidden:boolean; startFullscreen:boolean; rescanOnStart:boolean; reduceMotion:boolean; aiUpscale:boolean /*opt-in, default false*/ }
```

`LibraryPayload.launchers`: one entry per source in `Source::ALL` order that has a detected launcher or games (`custom` only with games).
Counts exclude hidden games. The UI dims launchers with `gameCount == 0` and moves them to the end.

Events (Tauri `listen`):

| event | payload |
|---|---|
| `library-changed` | `LibraryPayload` |
| `game-state` | `{id:string, state:"launching"|"running"|"stopped"}` |
| `component-progress` | `ComponentInfo` (every change while installing, and after install/remove) |

`ui/api.js` is the only place that calls `window.__TAURI__`; everything else uses `api.*`, `onLibraryChanged`, `onGameState`, `imgUrl`.
When `window.__TAURI__` is absent it uses `ui/mock.js` (same commands and shapes, 30 fake games, simulated play).

## Images

Game image fields are absolute file paths. The UI converts them with `imgUrl(path)` to `http://heximg.localhost/<encodeURIComponent(path)>`
(custom protocol `heximg`). The handler serves a file only if `Store::is_image_allowed`: image extension, no `..`, and either referenced
by a known game or inside `<data root>\covers`. Everything else is 403. `data:` URLs pass through unchanged (mock).
A missing image (`null` or 404) must render a generated gradient tile with the title. `Game.heroes` lists every background candidate with its size (see "Art pipeline").
All files below `<data root>\covers` are served, including every `heroes` entry.

## Persistence (hex-store)

`<data root>\` (`HEX_DATA`, else `<exe dir>\data` if it exists, else `%USERPROFILE%\.hex-launcher`; WebView2 profile in `webview\`): `library.json` (`scanned` = live scans, `imported` = Playnite import layer, `user`, `launchers`), `settings.json`, `covers/`.
Every file carries `schemaVersion`; writes are temp file + fsync + rename; a file with a newer schema is refused, never overwritten.
A failing source keeps its previous games. `Store` is wrapped in `Arc<Mutex<_>>` by the app.

Public store API (final): `Store::{open, paths, settings, set_settings, games, game, library, scan_errors, apply_scan, set_favorite, set_hidden,
record_session, user_state_mut, save, is_image_allowed}`, `Paths`, `LaunchService::{new, play, run_untracked, is_active}`, `LaunchSink`,
`LaunchError`, `playnite::import_playnite(&mut Store, &Path) -> Result<ImportReport, StoreError>`.

Additive store API (hex-store, implemented):

* One tile per title: `Store::games()` and `library()` fold copies of the same normalised title (`hex_sources::normalize_title`, apostrophes removed)
  from several launchers into one `Game`: the representative copy is the installed one, then launcher-bar order, then most played; playtime is the SUM
  over copies, last played the newest, favourite = any copy, hidden = all copies, missing cover/hero/logo/icon borrowed from other copies.
  `Store::game(id)` still returns one exact copy (what `play`/`install` must use); `tile(id)`, `copies(id)` (best first) and `alternatives(id)`
  (the other copies) expose the folding. `set_favorite`/`set_hidden` apply to every copy of the tile. Launcher counts count tiles.
  The wire `Game` has no field for alternatives; the UI cannot list them until hex-core grows one (`copies` is ready).
* Import layer: `Store::set_imported`, `is_live`, `imported_ids`. Live scan data wins field by field; art is filled from the import. Imported entries are never
  "installed" (install state belongs to the adapters) and survive `apply_scan`. Playnite playtime / last played are merged into `UserState` with `max`.
* `Store::open_warnings()`: an unreadable `library.json`/`settings.json` is moved to `<name>.corrupt-<unix>` and the store starts empty; a NEWER schema is still refused.
* `SharedStore = Arc<Mutex<Store>>`; `launch::StoreSink::new(store, on_state, on_changed)` is a ready `LaunchSink` that records sessions and calls back (store lock released first).
* `LaunchService::with_options(sink, LaunchOptions{dry_run, poll, start_timeout, exit_grace, min_session_secs, ..}, Arc<dyn ProcessSource>)`; `dry_run` executes nothing.
* `playnite::import_export_file(&mut Store, &Path, &ImportOptions)`: imports the JSON written by `tools\export-playnite.ps1`; `import_playnite(store, path)` accepts
  such a file or a Playnite data dir (runs the script first). `cargo run -p hex-store --example import_playnite -- <export.json> [data-root]`.

## Art pipeline and optional components (hex-store)

Nothing here depends on this PC: the Steam folder comes from the detected launcher, a missing launcher just means fewer sources, the data root is
`HEX_DATA` / `<exe>\data` / `%USERPROFILE%\.hex-launcher`. Only `store.steampowered.com` (`appdetails` JSON) and `*.steamstatic.com` image hosts are ever contacted
(`steamart::url_allowed`), only a Steam app id appears in a URL, no sign-in, no key. IGDB, Epic key art and Playnite's metadata backend are NOT used (not
approved as download sources); `Fetcher` is the extension point.

Per game, `covers/<game>/` (Steam copies, and Apex under any launcher, share `steam_<appid>`):
`art-hero.*` Steam `library_hero` (2x preferred), `art-bg.*` store `background_raw` (1438x810), `art-shot-1/2.*` the first screenshots (both only fetched while no
key art is at least 2560 px wide or 1080 px tall, once, misses remembered 30 days under `<appid>:details`), `hero.*` the Playnite import,
`art-hero-ai.jpg` / `art-hero-lz.jpg` derived files (below). Originals are never modified or removed.

`hex_store::heroes::inventory` lists what exists with its real pixel size; the list ends up in `Game.heroes` (`[{path,width,height,kind}]`, kinds `hero`,
`upscaled`, `lanczos`, `background`, `playnite`, `screenshot`) and `Game.hero` is always the first entry. Order: key art that is at least 2560 wide or 1080 tall first (widest
first), other key art next, gameplay screenshots last; an AI result removes the Lanczos one from the list. The UI should pick, for its window, the entry that
needs the least enlargement (never more than about 1.8x in device pixels when something better exists) and fall back to `hero`.

Enhancer (`hex_store::enhance`, one background thread, started by the app after the Steam pass and whenever `aiUpscale` or the component changes):
for every game whose widest original key art is under 2560 px wide AND under 1240 px tall, installed games first, one job at a time:
* component ready and `Settings.aiUpscale`: `realesrgan-ncnn-vulkan -n realesrgan-x4plus -s 4` (below-normal priority, no window), result resized to at most
  5120 px wide, JPEG q90 -> `art-hero-ai.jpg` (Back 4 Blood 1920x620 -> 5120x1653, about 10 s on an RX 9070 XT);
* otherwise Lanczos3 x2 (at most 3840 px wide) with a mild unsharp mask -> `art-hero-lz.jpg`, replaced later by the AI result.
It waits while any game is launching or running (`LaunchService::any_active`) and kills a running engine for that (the job is retried). A failure is remembered 30 days
(`ai:<folder>`, `lz:<folder>` in `art_failed`). `ArtService::{kick, stop_and_wait}` control it; `cargo run --release -p hex-store --example enhance_art -- [data-root] [--enable]`
runs the whole pipeline in the foreground.

Components (`hex_store::components`, `<data>\tools\<id>`): `Components::{info, engine, start_install, remove}`. State is `absent | downloading | ready | failed`
with progress 0..1 (`component-progress` event). Opt-in: nothing is downloaded until `install_component`. The pinned archive
`https://github.com/xinntao/Real-ESRGAN/releases/download/v0.2.5.0/realesrgan-ncnn-vulkan-20220424-windows.zip` is verified against its SHA-256
(`abc02804...802d`) BEFORE unpacking; unpacking rejects `..`, absolute paths, links, more than 2000 entries or 1 GiB, and goes to a scratch folder that replaces
`tools\realesrgan` only when complete. `Ready` = executable and the `realesrgan-x4plus` model files present (an already unpacked copy is reused). The component folder can be
deleted with `remove_component`.


## Launch service and anti-cheat safety

`play` executes the `LaunchCmd` (Uri through the shell, Exe via spawn), emits `launching`, then watches for a process whose image path lies under
`installDir` using a read-only process list only: one `CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS)` for pid + name, and the image path per pid from `NtQuerySystemInformation(SystemProcessIdInformation)`, which needs no process handle (module snapshots are NOT used: they open the process internally). A match also needs `exeHint` when the adapter provides one. A hit emits `running`; no match for `exit_grace` (8 s, bridges bootstrap exe -> game exe) ends the session (sessions under 5 s are dropped). A `Uri` launch of a game with no `installDir` cannot be tracked: `launching`, then `stopped` after 15 s. Only protocol URIs are accepted (`scheme://...`, never `file:`); they are opened with `rundll32 url.dll,FileProtocolHandler`.
NEVER `OpenProcess`, handles, injection, hooks or memory access on game processes (Vanguard, EAAC and others). Emits `running`, then `stopped`,
and reports a `Session{start, secs}` to the sink, which records it and emits `library-changed`.
`play` on an already active game returns `LaunchError::AlreadyRunning`.

## Window

Borderless (`decorations:false`), own titlebar with `data-tauri-drag-region` and buttons calling `window_*` commands. Default 1460x950, min 1100x700,
background `#000000`. Single instance: a second start focuses the existing window. No tray.
CSP: `script-src 'self'`, so no inline scripts and no CDN. No node/npm: ui is plain files in `crates/hex-app/ui`.

## Design rules (UI)

The look follows the PlayStation 5 home screen: the focused game's hero art full-bleed and bright, only soft dark gradients at the left, top and bottom;
all accents are white, all surfaces are white or black at low opacity; no coloured glows, gradients as accents, pill bars, chip rows or emoji (inline SVG glyphs only).
Font "Segoe UI Variable Display", weights 300 and 600. Every size is `calc(N * var(--u))` with `--u = min(100vw/2560, 100vh/1440)`, so 2560x1440 and 1460x950 are the same picture.
Motion: animate only `transform` and `opacity` (row slide 320 ms `cubic-bezier(.2,.8,.2,1)`, hero crossfade 450 ms), no backdrop-filter, honour `prefers-reduced-motion` and `Settings.reduceMotion`.
Input: mouse (click focuses, double click plays, wheel over the row moves focus, wheel below it opens the game page), keyboard, gamepad (A play, B back, X menu, Y search, LB/RB tabs, Options settings).

Screens (`ui/js/views`): Home (launcher text tabs, tile row, title line, logo + Play, info card), Game page (slides up), Library (PS5 Game Library grid),
Search and Settings overlays. `ui/js/parts` holds shared pieces (top bar, menu, toast, game block, info card).
Design-time only: without `window.__TAURI__` the UI uses `mock.js` and understands a URL hash for screenshots, e.g. `#home/steam/4`, `#page/all/1`, `#library/all/3`, `#search/ap`,
`#settings`, optional `&keys=ArrowRight.Enter` to replay keys and `/many` for 245 games. `mock-local.js` (gitignored) points the mock at real art from the Steam library cache.

## Status of stubs

* `hex-sources/*`: stubs return empty scans and `Unsupported` commands (detect() = not installed).
* `hex-store`: implemented (see "Additive store API" and "Art pipeline and optional components").
* `hex-app/ui`: PS5-style interface implemented (see "Design rules"). `api.js` and `mock.js` keep the contract shapes.

## hex-sources: what is implemented

* `hex_sources::normalize_title(&str) -> String`: stable merge key (lowercase, no trademark signs, punctuation collapsed, leading "the" and
  trailing "... edition" dropped). The store uses it to fold the same game from several launchers into one tile, preferring `installed`
  (today: Apex Legends = `ea:Origin.OFR.50.0002694` installed + `steam:1172470` not installed).
* Native ids: Steam appid; Epic `AppName`; EA offer id (`Origin.OFR.x.y`, else `content-<id>`); Riot `<product>.<patchline>` (`valorant.live`);
  GOG `gameID`; Ubisoft install id; Battle.net uid (`prometheus`).
* Launch data: Steam `steam://rungameid/ID`; Epic `com.epicgames.launcher://apps/<AppName>?action=launch&silent=true`;
  EA `origin2://game/launch/?offerIds=<offer>&autoDownload=1`; Riot `RiotClientServices.exe --launch-product=P --launch-patchline=L`;
  GOG exe from registry; Ubisoft `uplay://launch/ID/0`; Battle.net `battlenet://CODE`.
* Steam lists installed games plus owned ones Steam has local art/playtime for with `appinfo` type `Game`; tools, runtimes, Spacewar and
  public-test branches are dropped. `cargo run -p hex-sources --example scan [-- -v]` prints what each adapter sees on this PC.

## UI, wizard, i18n (current)

- UI is plain ES modules in `crates/hex-app/ui`. `api.js` is the only Tauri touchpoint (falls back to `mock.js` in a plain browser).
- All strings go through `js/i18n.js` (ru, en; `settings.language` = auto/ru/en, change reloads the page).
- Settings added: `setupDone`, `language`, `downloadArt`. The background art pass starts only when `downloadArt && setupDone`.
- First run (`!setupDone`) shows the setup wizard (`views/wizard.js`): language, found launchers, art download choice, optional Real-ESRGAN component, done. It can be re-run from Settings.
- Fullscreen (F11 / top bar button) is persisted as `startFullscreen`; window size/position is restored otherwise.
- Hero and logo choice, tint and crop analysis live in `parts/art.js` (cached in localStorage, key `hex.art.v2`).
- Design-time aids: env `HEX_ROUTE` (open `index.html#<route>`), `HEX_WINDOW=WxH` (fixed size, separate `webview-dev` profile, nothing remembered), `HEX_DRY_RUN`, `HEX_NO_ART`. Hash routes: `home/<tab>/<i>`, `page/...`, `library/...`, `search/<text>`, `settings`, `wizard`; flags `&static`, `&real`, `&keys=`, `lang=en`.
- `cargo run --release -p hex-store --example dump_library -- out.json` dumps the real library; copy to `ui/mock-real.json` (gitignored) for browser previews with `&real`.
