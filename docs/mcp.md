# MCP in Hex Launcher

Two separate MCP servers. Both are built on the official Rust SDK [`rmcp`](https://crates.io/crates/rmcp) 3.13 and target the newest Model Context Protocol revision, **2026-07-28** (checked at modelcontextprotocol.io/specification, 2026-12-12). The SDK also answers clients that speak 2025-11-25 and older in their own revision (legacy `initialize` lifecycle); the new `server/discover` lifecycle, per-request `_meta`, `ttlMs`/`cacheScope` hints and `resultType` are handled by the SDK. Both servers declare tools (the dev one also resources) and nothing else: no prompts, sampling, elicitation or tasks.

| | dev server `hex-mcp-dev` | user server in the app (`hex-mcp` + `hex-app/src/mcp.rs`) |
|---|---|---|
| for | coding agents working on this repo | the player's own AI assistant (Claude Desktop, Claude Code, ...) |
| started by | the agent, from `.mcp.json` (`cargo run -q -p hex-mcp-dev`) | the assistant, as `hex-launcher.exe --mcp` (stdio) |
| talks to | an off-screen selftest build it starts itself | the running Hex Launcher, over a local named pipe |
| systems | Windows (it drives the app through WebView2) | **Windows only**: the transport is a Windows named pipe; elsewhere the settings page is hidden |
| default | on for this repo (project scope, the agent asks you to approve it) | **off**; one switch in Settings |

## 1. Dev server `hex-mcp-dev`

Stdio server, meant for this repository (found from the working directory or `HEX_REPO`; both come from your own `.mcp.json`/environment and are trusted: `HEX_REPO` is any folder that looks like Hex, and `cargo build` there runs its `build.rs`; `HEX_MCP_TARGET_DIR` may be outside the repo and its `mcp-run/data` folder is wiped on each app start). Every process it starts (cargo and its children, the off-screen app) is tied to a Windows job object and dies with the server, even if the client kills it. Registered in the repo-root `.mcp.json` as `hex-dev`. Build output and run data go to `HEX_MCP_TARGET_DIR` (default `target/mcp-selftest`; point it at another drive when the system drive is nearly full).

Tools (every input schema is strict: unknown fields are refused, every string and number is bounded):

| tool | does |
|---|---|
| `build_selftest` | `cargo build --release -p hex-app` with Tauri identifier `local.hex.selftest.mcp` into the target dir. Returns after `wait_secs` (max 55) with the state and the log tail; call again to follow a long build |
| `launch` | starts the selftest exe **off-screen** (`HEX_OFFSCREEN`: far from every monitor, no taskbar button, never activated) with its own wiped data dir, `HEX_DRY_RUN`, no accounts/art/updates/shop and a loopback DevTools port. Options: `route`, `width`, `height`, `lang` |
| `navigate` | opens a route (text after `#`) and waits for the page to settle |
| `press` | up to 20 keys / gamepad buttons (`pad_a`, `pad_b`, `pad_lb`, ...) replayed as the keyboard events the input layer already handles |
| `screenshot` | PNG of the page itself (`Page.captureScreenshot`), returned as image content; never the screen |
| `read_dom`, `read_text` | read-only look at elements by CSS selector / visible text |
| `run_checks` | basic checks: `clipping`, `focus`, `i18n` (ru/en key parity from the source, broken texts on screen), `console` errors, `mock_parity` (every backend command has a mock). The screen flows are a tool of their own, `crates/hex-e2e` |
| `list_routes` | routes and flags parsed from `ui/js/hashstate.js` |
| `status`, `stop` | state of the build and the app; stop what this server started |

Resources: `hex://docs/agents`, `hex://docs/ui-rules`, `hex://docs/architecture` (a fixed list, no path argument).

Safety:

* No raw `eval`: the page scripts are fixed in `checks.rs`; the only values that reach them are JSON-encoded, length-bounded strings (selector, route) and an allow-listed key table.
* No tool takes a path, a command or a URL. Paths are built from the repo root; reads are limited to the repo and 2 MB.
* The app it starts uses its own data folder under the target dir and `HEX_DRY_RUN=1` (launches are validated, nothing starts), `HEX_NO_ACCOUNTS`, so it can never sign in or touch real user data.
* It kills only the child processes it started (tracked handles, never by name or port). A build is limited to 45 minutes, every call to 2 minutes, DevTools talks to `127.0.0.1` only.
* The CDP client (`crates/hex-mcp-dev/src/cdp.rs`) is a small standalone module with the same API as the one in `hex-e2e`, so the two can be merged later.

Typical run: `build_selftest` (repeat until `done`), `launch` with a route, `screenshot`, `press`, `run_checks`, `stop`.

## 2. User server (AI assistants)

### Using it

Settings > Add-ons > AI assistants (MCP): switch "Access for AI assistants" on; "Connect an assistant…" copies a snippet for Claude Desktop (`claude_desktop_config.json`), Claude Code (`claude mcp add ...`) or "Other apps" (any stdio client). The snippet holds only the path to the exe and `--mcp` (and `HEX_DATA`, when Hex runs with one); **no key is typed or pasted**. Hex has to be running with the switch on; otherwise the assistant gets a clear message and nothing starts. While Hex is locked or a child's profile is open, every tool call is refused.

Tools (read-mostly; all annotated with `readOnlyHint` / `destructiveHint: false` / `idempotentHint` / `openWorldHint`):

| tool | answer |
|---|---|
| `list_games` | filters: installed, favorite, launcher, status, collection, text; sort; paging (max 100). Hidden games are never listed |
| `game_info` | one game: playtime, last played, status, collections, session count, last sessions |
| `recently_played`, `not_played_for` | newest played / the backlog (never played first) |
| `stats` | today / week / month, totals, by-month minutes of a year, most played |
| `wishlist_deals` | the wishlist with price, discount, target price and whether it is reached (from Hex's cache) |
| `search_store` | public store search: title, price, discount, owned |
| `friends_online` | **listed only while the Friends panel is on**: names, status, current game; an error when no platform that knows a status answered within 20 minutes |
| `launch_game` | starts an installed game, **only after the user answers in the app** (see below). Not read-only, not destructive, not idempotent |

What no tool exposes: tokens, keys, accounts, file or folder paths, art paths, executable names, anything that runs code. Every id comes from `list_games`; there is no path, command or URL argument anywhere.

Starting a game: the app shows a menu `Allow "Claude Desktop" to start "..."?` with Cancel / Start / Allow "Claude Desktop" for 24 hours (Back counts as no). No answer in 60 s counts as no. The question is shown even if the window was in the tray (the window is shown without taking focus; when the launcher is not in front, its taskbar button flashes). Only installed games can be started. One question at a time; after a "no" the next question waits 30 s. Limits (reads, store searches, launches: 4 per 10 minutes) are global, not per assistant name. The 24 hours are stored per assistant name and cover every installed game; "Revoke access for all assistants" or "Ask before every launch again" ends them early. The name is what the assistant reports about itself; it is a convenience, not an identity: the token is the security boundary.

Rate limits (together for all assistants, sliding window): 60 local reads / minute, 12 network calls / minute, 4 launches / 10 minutes. Over the limit the call returns a tool error with the wait time and never reaches the app.

Audit: every call (also refused, limited and invalid ones) is one line in `mcp-audit.jsonl` in the data root (the last 300 are kept, the page shows the newest 60): time, assistant, tool, outcome, a short summary of the arguments (a game id or search text, never a token or path). Switching the access on or off and revoking it are lines too. Shown in Settings > Add-ons > AI assistants (MCP) > Activity log, with "Clear the log".

"Revoke access for all assistants": stops the pipe, writes a new token, forgets the 24-hour permissions, reopens the pipe. Every open session ends and every copy of the old token stops working. Assistants simply read the new token the next time they start `hex-launcher.exe --mcp`.

### Transport and why

Chosen: **a local named pipe** `\\.\pipe\hex-launcher-mcp-<hash of the data root>`, reached through `hex-launcher.exe --mcp`, a stdio bridge that MCP clients start like any other stdio server. Streamable HTTP on 127.0.0.1 was considered and rejected as the less safe option for a desktop app:

* A pipe has no port: no DNS rebinding, no Origin/Host games, nothing a web page, another user's session or a LAN peer can reach. HTTP on loopback needs Origin and Host checks, a port, and still faces every local process and every browser tab.
* The OS rejects remote pipe clients (`reject_remote_clients`), the pipe has an access list for the current Windows user only (`acl.rs`), so other local users cannot even connect, and the first instance flag makes a second owner of the name impossible while Hex runs.
* The stdio bridge is the transport every MCP client already supports; no OAuth or bearer headers to configure, so no secret is ever pasted into a config file.

The bridge is ~100 lines and does not parse MCP: it relays bytes after the handshake. The MCP server, with all checks, lives in the app.

### The token

* 256 random bits (OS generator), created when the switch is first turned on, stored in the data root as `mcp-token.bin` **protected with Windows DPAPI (current user)**, with its own entropy. Never in the UI, a snippet, a log, an argument or an environment variable.
* The handshake before any MCP traffic is a mutual HMAC-SHA256 challenge (`crates/hex-mcp/src/auth.rs`): the server sends a nonce, the client answers with its own nonce and `HMAC(token, "client|ns|nc")`, the server answers `HMAC(token, "server|ns|nc")`. The token itself never crosses the pipe, proofs are compared in constant time, and **the bridge refuses to forward a single byte to a pipe that cannot prove it knows the token** (a process that squatted the pipe name learns nothing and cannot feed the assistant fake answers).
* Failed handshakes are throttled (5 per minute, then new connections are dropped), a handshake has a 5 s limit and a 256-byte line limit, at most 4 assistants connect at once.
* Honest limit: DPAPI keeps the token from other Windows users and from the disk, not from malware running as the same user. That is why `launch_game` always asks in the app, and why there is no tool that could do anything worse than read library data.

### Protocol notes

* `ServerHandler` is implemented by hand over `rmcp` 3.13: strict `inputSchema` (JSON Schema 2020-12, `additionalProperties: false`, bounds), `structuredContent` for results, tool-level errors (`isError`) for refusals and limits, protocol errors only for unknown tools.
* `tools/list` answers `ttlMs: 0` and `cacheScope: private` on 2026-07-28 because the list depends on a setting the user can flip (Friends).
* Arguments are validated twice: by serde (`deny_unknown_fields`, enums) and by explicit range/length checks in `hex-mcp/src/args.rs`.

## Tests

* `cargo test -p hex-mcp`: schema strictness and annotations, bad arguments never reach the app, confirmation gating for `launch_game` (decline, timeout, once, always, unknown game), rate limit and audit, the friends gate, token handshake (wrong token, replayed proof, fake server), and a full MCP session over the real named pipe including revoke and switch-off.
* `cargo test -p hex-mcp-dev`: the dev server over real stdio in both lifecycles (2026-07-28 `server/discover` and legacy `initialize`), strict schemas, refused inputs, resources limited to three documents.

## Files

`crates/hex-mcp/src/{acl,auth,args,audit,backend,limits,server,pipe}.rs`, `crates/hex-app/src/mcp.rs` (switch, commands, data the tools read), `crates/hex-app/ui/js/mcp.js` (the question), `ui/js/views/settings.js` (page and log), `ui/mockmcp.js`, `crates/hex-mcp-dev/`, `.mcp.json`, `AGENTS.md`.
