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

```ts
type Source = "steam"|"epic"|"ea"|"riot"|"gog"|"ubisoft"|"battlenet"|"custom";
interface Game { id:string; source:Source; title:string; installed:boolean; installDir:string|null; sizeBytes:number|null;
  playtimeSecs:number; lastPlayed:number|null; cover:string|null; hero:string|null; logo:string|null; icon:string|null;
  favorite:boolean; hidden:boolean; exeHint:string|null }
interface LauncherSummary { source:Source; name:string; installed:boolean; gameCount:number; installedCount:number }
interface LibraryPayload { games:Game[]; launchers:LauncherSummary[] }
interface Settings { view:"home"|"library"; segment:"installed"|"all"|"favorites"; sort:"recent"|"name"|"time"|"size";
  launcher:Source|null; coverSize:number /*120..360*/; showHidden:boolean; startFullscreen:boolean; rescanOnStart:boolean; reduceMotion:boolean }
```

`LibraryPayload.launchers`: one entry per source in `Source::ALL` order that has a detected launcher or games (`custom` only with games).
Counts exclude hidden games. The UI dims launchers with `gameCount == 0` and moves them to the end.

Events (Tauri `listen`):

| event | payload |
|---|---|
| `library-changed` | `LibraryPayload` |
| `game-state` | `{id:string, state:"launching"|"running"|"stopped"}` |

`ui/api.js` is the only place that calls `window.__TAURI__`; everything else uses `api.*`, `onLibraryChanged`, `onGameState`, `imgUrl`.
When `window.__TAURI__` is absent it uses `ui/mock.js` (same commands and shapes, 30 fake games, simulated play).

## Images

Game image fields are absolute file paths. The UI converts them with `imgUrl(path)` to `http://heximg.localhost/<encodeURIComponent(path)>`
(custom protocol `heximg`). The handler serves a file only if `Store::is_image_allowed`: image extension, no `..`, and either referenced
by a known game or inside `<data root>\covers`. Everything else is 403. `data:` URLs pass through unchanged (mock).
A missing image (`null` or 404) must render a generated gradient tile with the title.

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

True black OLED. Accent gradient `#FF3D8F -> #B44DFF -> #3FA9FF`, pink `#FF5CAB`, font `Segoe UI Variable Display/Text`.
Target 2560x1440 CSS px (4K at 150%), 240 Hz; must also work at 1460x950 and 1100x700.
Motion 180-320 ms, `cubic-bezier(.2,.8,.2,1)`, animate only `transform` and `opacity`, no layout animation, no large blur filters,
virtualise or `content-visibility` the grid, honour `prefers-reduced-motion` and `Settings.reduceMotion`. No emoji as icons: inline SVG.

Screens: Home (full-bleed hero of focused game, launcher bar, segments, tile row, bottom-left info and Play/Install button) and Library
(grid 2:3, sections "Установлено (n)" / "Не установлено (n)", sort, cover-size slider, context menu). Details in the task brief.

## Status of stubs

* `hex-sources/*`: stubs return empty scans and `Unsupported` commands (detect() = not installed).
* `hex-store`: implemented (see "Additive store API").
* `hex-app/ui/main.js`: placeholder list; replace together with `index.html` and `style.css`. Keep `api.js` and `mock.js` shapes.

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
