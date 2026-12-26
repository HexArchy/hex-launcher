# AGENTS.md

Guide for people and coding agents working in this repository. `CLAUDE.md` points here. When a command, path or rule below stops being true, fix it in the same change.

Hex Launcher is a console-style game launcher. Rust workspace + Tauri 2, the UI is plain HTML/CSS/ES modules with no bundler. Windows first; macOS and Linux build from the same code. UI text is written in Russian and English; ten more languages are translated from these.

## Map

| path | what |
|---|---|
| `crates/hex-core` | shared types and traits, serde camelCase wire format, no IO |
| `crates/hex-sources` | one adapter per launcher (Steam, Epic, EA, Riot, GOG, Battle.net, Ubisoft, Xbox, itch.io, Amazon Games, Rockstar, the smaller ones in `src/more/`, Hydra, Heroic, Lutris, CrossOver, Minecraft launchers) |
| `crates/hex-store` | persistence, scan merge, art pipeline, launch service |
| `crates/hex-accounts` | store sign-in, key vault, owned games, friends, trophies |
| `crates/hex-shop` | store tab: prices, free games, wishlist |
| `crates/hex-addons` | addon manifest, permissions, sandbox gate, signatures, updates, catalogue |
| `crates/hex-addon-cli` | `hex-addon`, the command line for add-on authors (same rules, same code) |
| `crates/hex-platform` | OS layer: capability traits and the Windows / Linux / macOS adapters |
| `crates/hex-frames` | pure: the moments of a game's frames in, how smoothly it ran out (numbers, words, reasons for "unknown") |
| `crates/hex-play` | the helper beside a running game (`hex-launcher --frames`): reads frames through `hex-platform`, hands back one summary, ends with the game |
| `crates/hex-overlays` | the overlays other programs draw into games: Steam's switch for all games, the way back, who can only be switched off by hand |
| `crates/hex-app` | Tauri shell: commands in `src/`, UI in `ui/` (`js/views`, `js/parts`, `js/i18n.js`, `mock*.js`) |
| `crates/hex-setup` | the Windows setup program (picture and sound around the NSIS installer) and the picture of an update; `studio` example draws it without a window |
| `crates/hex-mcp` | the app's MCP server for AI assistants |
| `crates/hex-phone` | Hex on the phone: the page (`web/`), the server for the home network, pairing, the fixed list of commands; read `docs/phone.md` first |
| `crates/hex-mcp-dev` | MCP server for developing this repo (`.mcp.json`) |
| `crates/hex-e2e`, `crates/hex-perf` | UI end-to-end tests and the performance harness (both drive the selftest build) |
| `site/` | the public site and browser demo: `tools/build-site.ps1 -Out <dir>` builds it, the result is committed to `gh-pages`; the helpers in `tools/site/*.mjs` need node 22+. Demo games share the `hexarchy.github.io` origin, so give a game's storage its own key when it clashes |
| `docs/` | `ARCHITECTURE.md` (contracts), `ui-rules.md`, `platform.md`, `mcp.md`, `addons.md`, `testing.md` |

The `hex-core` types and the IPC contract in `docs/ARCHITECTURE.md` are shared by the backend, the UI and the mocks. Change them only together with that document.

## Commands

The toolchain is pinned in `rust-toolchain.toml`. On Windows, point `CARGO_TARGET_DIR` at a drive with room if `C:` is tight.

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npm install --no-save && npx eslint .     # JS lint; node is used only for this and the site helpers
node tools/phone-page.mjs                 # the phone page in a headless browser against the real server on 127.0.0.1 (not in CI)
node tools/site/check-demo.mjs            # a new command in ui/api.js needs an answer (or a place in HIDDEN) in site/demo/mock.js
node tools/walk.mjs --routes=<route>      # and tools/a11y.mjs, tools/legible.mjs, tools/align.mjs: a screen in headless Edge on its mocks (docs/ui-rules.md)
node tools/data.mjs                       # how old the lists of others are that Hex carries; --renew before a release (docs/will-it-run.md)
cargo run -p hex-e2e -- --build           # UI end-to-end tests (Windows; see docs/testing.md)
```

CI (`.github/workflows/ci.yml`) runs the checks above (the walk and a11y on a short list, when the UI changed) plus `cargo deny` and `cargo audit`. Releases are built by `.github/workflows/release.yml` from a `v*` tag; do not run `tools/release.ps1`.

## Seeing the UI

Never look at the user's screen and never start the installed launcher. Use a **selftest build**: its own Tauri identifier, a throw-away data folder, a window placed off-screen and never activated.

* Easiest: the dev MCP server `hex-dev` (`build_selftest`, `launch`, `navigate`, `press`, `screenshot`, `read_dom`, `run_checks`, `stop`).
* By hand: `TAURI_CONFIG='{"identifier":"local.hex.selftest"}' cargo build --release -p hex-app --target-dir <dir>/selftest`, then run it with `HEX_DATA=<temp dir> HEX_DRY_RUN=1 HEX_NO_ACCOUNTS=1 HEX_NO_ART=1 HEX_NO_UPDATE=1 HEX_NO_SHOP=1 HEX_WINDOW=1920x1080 HEX_OFFSCREEN=1 HEX_ROUTE=<route>` and `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=<port>`; capture with DevTools `Page.captureScreenshot`.
* The `HEX_*` design switches (`src/devenv.rs`) work only in debug builds and in builds whose identifier starts with `local.hex.selftest`.
* Without Tauri the UI runs on `ui/mock.js` in a browser; hash routes are listed at the top of `ui/js/hashstate.js` (`#settings/mcp`, `#home/0&lang=en`, `&pad`, `&keys=ArrowDown.Enter`).
* Stop only processes you started.

## UI rules (full list: `docs/ui-rules.md`)

* Calm screens: one primary row of controls; secondary actions go into the existing "..." menus, sheets and second screens.
* Match what exists: white and grey only, current fonts, radii and focus rings, sizes in `calc(N * var(--u))`, nothing meaningful under 28u.
* Mouse, keyboard and gamepad on every screen; no focus traps; Back always leaves.
* Every string in both dictionaries of `ui/js/i18n.js` (`i18nGaps()` must be empty); what the native side says itself in `src/texts.rs`. The other languages follow from these two (`docs/languages.md`, `node tools/i18n.mjs`). Every command in `generate_handler!` (`src/main.rs`) has an answer in `ui/mock*.js`.
* Animate only `transform` and `opacity`, honour `reduceMotion`. No inline scripts (CSP `script-src 'self'`), no CDN.

## Security and privacy

* No secrets in the repo, logs, tests or screenshots. Never use real keys, tokens or logins, never sign in anywhere, never touch the user's real app data (tests use their own `HEX_DATA`).
* Tokens live only in the OS secret store (DPAPI, Keychain or Secret Service, through `hex-platform`) and never reach the UI or a log.
* Never touch game processes: no `OpenProcess`, handles, injection or memory access (anti-cheat).
* Network: public no-key endpoints unless the user enters an optional key in Settings; cache, rate limit, back off.
* The app's MCP server is read-mostly, bounded, rate limited and audited, and starting a game always needs the user's yes in the app. Read `docs/mcp.md` before touching `hex-mcp` or `src/mcp.rs`.
* New dependencies only when needed; no build scripts that download things.

## Git

* Work on a branch, commit only your own paths, write messages that say what and why. Do not push, merge, tag or release unless asked.
* Code, comments and commit messages in English.
* Working-tree files are CRLF on Windows (`core.autocrlf`); keep each file's line endings. Do not edit `Cargo.lock` by hand.
* Every release needs a `## [x.y.z]` section in `CHANGELOG.md`: the release notes are taken from it. It starts with `### In short` and `### Коротко`, the same few points in both; `node tools/release-notes.mjs <x.y.z>` checks it.
