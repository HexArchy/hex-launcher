# AGENTS.md

Guide for any coding agent working in this repository (Claude Code, Codex, Cursor, ...). `CLAUDE.md` only points here. Keep this file short and current: when a command, path or rule below stops being true, fix it in the same change.

**Hex Launcher**: a game launcher for Windows 10/11, installed by friends on their own PCs. Rust workspace + Tauri 2, plain HTML/CSS/ES-module UI (no node, no npm), console-style, Russian and English. Windows first; macOS and Linux builds come from the same release workflow.

## Map

| path | what |
|---|---|
| `crates/hex-core` | pure types and traits, serde camelCase wire format, no IO |
| `crates/hex-sources` | one adapter per launcher (Steam, Epic, EA, Riot, GOG, Battle.net, Ubisoft) |
| `crates/hex-store` | persistence, scan merge, art, launch service |
| `crates/hex-accounts` | store sign-in, DPAPI key vault, owned games, friends, trophies |
| `crates/hex-shop` | store tab: prices, free games, wishlist |
| `crates/hex-app` | Tauri shell: thin commands in `src/`, UI in `ui/` (`js/views`, `js/parts`, `i18n.js`, `mock*.js`) |
| `crates/hex-mcp` | the app's MCP server for AI assistants (tools, token handshake, rate limit, audit) |
| `crates/hex-mcp-dev` | the development MCP server for this repo (`.mcp.json`) |
| `site/` | the public site (GitHub Pages, branch `gh-pages`): `src/` the page, `demo/` laid over a staged copy of `crates/hex-app/ui` (the demo backend; its Store tab is `demo/demo/shop.js` over `ui/mockshop.js`: Steam, GOG and Epic prices outside the CIS, plati.ru only for Russian/CIS visitors), `games/` our files per demo game; built by `tools/build-site.ps1` |
| `docs/` | `ARCHITECTURE.md` (contracts, read first), `roadmap-0.3.md` (UI rules), `store-spec.md`, `mcp.md` |

Signatures in `hex-core` and the IPC contract in `docs/ARCHITECTURE.md` are final: fill in, do not change; if a change is unavoidable, update the document in the same commit.

## Commands

```bash
export PATH="$HOME/.cargo/bin:$PATH" RUSTUP_TOOLCHAIN=stable RUSTUP_AUTO_INSTALL=0
export CARGO_TARGET_DIR=D:/some/build/dir      # keep build output off a nearly full system drive
cargo build --workspace
cargo test --workspace                          # also: cargo test -p hex-mcp -p hex-mcp-dev
cargo clippy --workspace --all-targets          # keep it free of new warnings
```

Public site: `powershell -File tools/build-site.ps1 -Out <dir>` builds it (fetches the demo games at pinned commits and checksums; never stages `mock-real.json` / `mock-local.js`), then the contents of `<dir>` are committed to the `gh-pages` branch. The helpers in `tools/site/*.mjs` (game art, social image, hero video over a headless Chrome) are the one place with node (22+); the launcher and its UI still use no node. The demo games run on the site's own origin (hexarchy.github.io, shared by every Pages site of the account) next to the demo: give a game's storage its own key when it clashes (see A Dark Room in the build script).

Release binary: `target/release/hex-launcher.exe`. Installer and release scripts live in `tools/` (the owner runs them; do not run `release.ps1`).

## Seeing the UI (selftest build + screenshots)

Never look at the user's screen and never start the installed launcher. Use a separate **selftest build** with its own Tauri identifier and a throw-away data folder; the window is placed off-screen and never activated.

* Preferred: the dev MCP server (`.mcp.json`, server `hex-dev`): `build_selftest`, `launch`, `navigate`, `press`, `screenshot`, `read_dom`, `run_checks`, `list_routes`, `stop`. Read the `hex://docs/*` resources first.
* The environment switches below (`HEX_ROUTE`, `HEX_DRY_RUN`, `HEX_NO_UPDATE`, `HEX_WINDOW`, `HEX_OFFSCREEN`, ...) only work in debug builds and in builds whose Tauri identifier starts with `local.hex.selftest`; a release build with the normal identifier ignores them.
* By hand: `TAURI_CONFIG='{"identifier":"local.hex.selftest"}' cargo build --release -p hex-app --target-dir <dir>/selftest`, then start it with `HEX_DATA=<temp dir> HEX_DRY_RUN=1 HEX_NO_ACCOUNTS=1 HEX_NO_ART=1 HEX_NO_UPDATE=1 HEX_NO_SHOP=1 HEX_WINDOW=1920x1080 HEX_OFFSCREEN=1 HEX_ROUTE=<route>` and `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=<free port>`; capture with DevTools `Page.captureScreenshot` (page only).
* Without Tauri the UI runs on `ui/mock.js`; routes are the hash syntax listed at the top of `ui/js/hashstate.js` (`#settings/mcp`, `#home/0&lang=en`, `&pad`, `&keys=ArrowDown.Enter`).
* Only stop processes you started yourself.

## UI rules (details: `docs/roadmap-0.3.md`)

* Calm, never overloaded: one primary row of controls per screen; secondary actions go in the existing "..." menus, options in menus, sheets and second screens.
* Same look as what exists: white/grey only, current fonts, radii and focus rings, sizes in `calc(N * var(--u))`, nothing meaningful under 28u. Art always fills its tile.
* Every screen works with mouse, keyboard and gamepad; no focus traps; Back always leaves; empty/loading/error states have one clear action.
* **ru + en parity**: every string in `ui/js/i18n.js` in both dictionaries (`i18nGaps()` must be empty). **mock parity**: every backend command in `generate_handler!` has an answer in `ui/mock*.js` with realistic data.
* Animate only `transform` and `opacity`; honour `reduceMotion`. No inline scripts (CSP `script-src 'self'`), no CDN.

## Security and privacy rules

* No secrets in the repo, logs, tests or screenshots. Never use real keys, tokens or logins; never sign in anywhere; never write the user's real app data (tests use their own `HEX_DATA`).
* Keys and tokens are stored only with Windows DPAPI (`hex-accounts` vault, MCP token) and never go to the UI or into a log.
* Never touch game processes: no `OpenProcess`, handles, injection or memory access (anti-cheat safety, see ARCHITECTURE).
* Network: public no-key endpoints only unless the user types an optional key in Settings; cache, rate limit, back off.
* Anything an AI assistant can reach (the app's MCP server) is read-mostly, bounded, rate limited, audited, never runs arbitrary code, and starting a game always needs the user's yes in the app. Read `docs/mcp.md` before touching `hex-mcp` or `src/mcp.rs`.
* New dependencies: only when needed, latest stable, no build scripts that download things.

## Git

* Work on a feature branch; commit only your own paths; clear message that says what and why. Do not push, merge, tag or release unless asked.
* Files are CRLF in the working tree; keep each file's existing line endings.

## Where things are written down

`docs/ARCHITECTURE.md` (contracts, persistence, launch safety), `docs/roadmap-0.3.md` (owner's rules and the plan), `docs/mcp.md` (MCP servers, security model, protocol version), `README.md` (user-facing).
