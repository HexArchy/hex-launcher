## Hex Launcher security audit (read-only). Branch `next` at 36a2b9e, plus the worktrees hex-wt-addons, hex-wt-mcp and hex-wt-tests

Scope: I read the Tauri config and capabilities, every IPC command in main.rs, the sign-in and Xbox windows, the vault, the updater, launching, the UAC helper, the HTTP clients, the UI's HTML sinks, the addons worktree, the MCP worktree and the CI worktree. I did not build anything and changed nothing.

`cargo audit` and `cargo deny` are not installed. `cargo tree -d` shows only routine duplicates: windows-sys 0.59/0.61/0.101, zip 2.6.1 and 9.9, sha2 0.10/0.11, getrandom 0.2/0.3/0.4, syn 2/3. zip 2.6.1 is newer than the symlink-traversal fix in 2.3. No secrets turned up in the git history (179 commits: no `.key`, `.pem` or `.env` files, no private-key blobs).

### What is already done well (no action needed)
- **CSP:** `script-src 'self'`.
- **Remote origins have no IPC:** Tauri 2.13 rejects custom commands from remote origins (tauri-2.13.0 webview/mod.rs:2234). So the sign-in windows (accounts.rs:124) and the Xbox window (friends.rs:622) cannot call commands. New windows are denied by default.
- **Sign-in navigation:** an allowlist with an https-only bridge and a nonce check (hex-accounts/src/nav.rs:39-88). Pop-ups are denied (accounts.rs:147-159).
- **Token storage:** tokens sit in one DPAPI CurrentUser blob (vault.rs, dpapi.rs). `Debug` redacts them, and error URLs are redacted (util.rs:48).
- **HTTP clients:** all of them use https only, a host allowlist, redirects off or re-checked hop by hop, timeouts and size caps (accounts/http.rs:47-78, shop/net.rs:114-198, steamart.rs:64-110).
- **Downloads:** the upscaler component is pinned by sha256 and unzipped safely. The WebView2 cab is sha256-pinned.
- **UI:** it builds the DOM without `innerHTML` on data. Store HTML becomes plain text in details.rs:117. The `h()` helper only adds `on*` attributes as listeners.
- **Launching:**
  - URIs go through `rundll32 url.dll,FileProtocolHandler` without cmd.exe; `file:` is refused.
  - `.url` files are limited to game schemes (custom.rs:148).
  - The launch-options exe must be a plain relative path (launchopts.rs:147).
  - Steam arguments are percent-encoded.
  - Profile, backup and Steam ids are validated.
- **Updater:** minisign-signed `latest.json` over https.
- **Addons:** they run in an opaque-origin iframe and a Worker, with `connect-src 'none'`. The message source is checked (addons.js:119). Registry updates require an ed25519 signature (addons.rs:288). Fetches are DNS-pinned and refuse private IP addresses.

### HIGH
**H1. The update-signing key has no password and is used on a developer PC. One compromised PC means a signed malicious update for every user.**
- Where: tools/release.ps1:11-14. It reads `%USERPROFILE%\.tauri\hex-launcher.key` and sets `TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ''`. Releases are built and published locally with `gh`.
- Exploit: any malware or infostealer on that PC copies the key. It then publishes a release, or tampers with GitHub release assets using a stolen `gh` token. The updater (updater.rs:52) accepts it and installs it on every install.
- Fix:
  - Generate a new key pair with a strong password, kept in a password manager or hardware-backed store.
  - Rotate the pubkey in tauri.conf.json `plugins.updater.pubkey` in the next release, while the old key is still trusted.
  - Move release builds to a GitHub Actions workflow with a protected `release` environment (required reviewer), the key held only as an environment secret, `permissions: contents: write` on that job only, and provenance via `actions/attest-build-provenance`.
  - Turn on 2FA and tag protection for `v*`.

**H2. Self-elevation runs a user-writable exe. Any user-level malware gets admin when the user accepts the UAC prompt.**
- Where: vibepollo.rs:500-517 runs `ShellExecuteExW("runas", current_exe(), "--vibepollo add|remove")`. main.rs:37-39 enters `run_helper` before anything else. The NSIS install is `installMode: currentUser` (tauri.conf.json), so the exe sits in `%LOCALAPPDATA%\Hex Launcher`, which the user can write.
- Exploit: medium-integrity malware swaps hex-launcher.exe, or plants a DLL that is loaded from the app folder (DLL search order). It waits for the user to click "Add to Vibepollo". The UAC prompt says "Unknown publisher" either way, because the binary is unsigned, so the user cannot tell the difference. The result is code running elevated.
- Fix, in order of preference:
  - (a) Add the entry through Vibepollo/Sunshine's own authenticated local API (`https://localhost:47990/api/apps`) and drop elevation.
  - (b) Or ship a tiny signed helper into `%ProgramFiles%`, installed by an admin-mode installer, and elevate only that.
  - (c) At minimum, in helper mode call `SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32)` first, check that `current_exe()` is not in a user-writable folder (otherwise refuse), and Authenticode-sign the exe.

### MEDIUM
**M1. The `heximg` protocol answers every webview with `Access-Control-Allow-Origin: *`. Store pages in the sign-in windows can read local Steam screenshots and art.**
- Where: images.rs:42-58 (header at :54). The protocol is registered app-wide (main.rs:65), so it also exists in the sign-in and Xbox windows. Those windows load Steam, EA, Epic, GOG and Microsoft pages, plus their third-party scripts. `screenshot_allowed` (extras.rs:444) serves any image under `<Steam>\userdata\*\…\screenshots`.
- Exploit: a script on store.steampowered.com, or any tracker on an allowed sign-in page, runs `fetch('http://heximg.localhost/C%3A%5CProgram%20Files%20(x86)%5CSteam%5Cuserdata%5C<id>%5C760%5Cremote%5C<appid>%5Cscreenshots%5C<ts>.jpg')`. It reads the bytes because of `*`. It can also probe which games and art exist.
- Fix:
  - In `handle`, return 403 unless `ctx.webview_label() == "main"`.
  - Remove the `Access-Control-Allow-Origin` header; same-page `<img>` loads do not need it.
  - Add `X-Content-Type-Options: nosniff`.
  - Refuse UNC paths (`\\`) in `is_image_allowed` (hex-store/src/store.rs:905), so an imported cover path cannot trigger SMB/NTLM leaks.

**M2. The "no-sandbox" WebView2 fallback is remembered permanently.**
- Where: main.rs:143-145 adds `--no-sandbox` and turns off SmartScreen. main.rs:231 saves the working mode to `webview-mode.txt`, and main.rs:162-165 tries it first on every later start.
- Exploit: after one bad start (AV hiccup, WebView2 update), the main renderer runs without the Chromium sandbox forever. It decodes remote images and video from CDNs, so any renderer bug means full user compromise.
- Fix:
  - Never persist the `no_sandbox=1` way. Try sandboxed first on every start, and use no-sandbox only for that session.
  - Show a visible warning in settings while it is active.
  - Keep `msSmartScreenProtection` on.

**M3. The IPC surface gives the main webview "run any exe". An XSS in the UI would mean code execution.**
- Where:
  - All about 130 commands are callable from `main` (main.rs:302-436, capabilities/default.json; there is no app ACL manifest).
  - `add_custom_game(path)` accepts any existing path from the UI, including UNC paths (customgames.rs:120-123), and `play` then runs it.
  - `hex-store/src/launch.rs:190-201` accepts any URI scheme except `file:` (`ms-msdt:`, `search-ms:`, `ms-officecmd:` and so on), with no scheme allowlist as defence in depth.
- Exploit: needs a script-injection bug first. I found none: no `innerHTML` with data, and `script-src 'self'`. The impact would be total, though.
- Fix:
  - `add_custom_game` should only take paths that came back from `pick_game_file` or a drop event (a one-time token held in state), and refuse `\\` paths.
  - In `validate()` (launch.rs:190), allowlist schemes: steam, com.epicgames.launcher, goggalaxy, uplay, ubisoft, battlenet, origin2, eadesktop, xbox, ms-xbl, msxbox, https and the others in `custom::GAME_SCHEMES`.
  - Add an app manifest in build.rs (`tauri_build::Attributes::new().app_manifest(AppManifest::new().commands(&[...]))`) so commands are allowed per window.
  - Add `on_navigation` to the main window builder (main.rs:135) that allows only `http://tauri.localhost` and `heximg`/`hexaddon`. Today it has no navigation guard.

**M4. Addons (worktree): `launch.exe` allows any absolute .exe with free-form arguments.**
- Where: hex-wt-addons crates/hex-addons/src/content.rs:91-105 and :111-122; app side in crates/hex-app/src/addons.rs:181-210, where `start_exe` splits arguments on whitespace.
- Exploit: an addon granted `LaunchExe`, or granted everything through `addons_grant_all` (addons.rs:131), returns a tile with `{exe:"C:\\Windows\\System32\\cmd.exe", args:"/c powershell -enc …"}`, so code runs when the user clicks the tile. The `steam` scheme in URL_SCHEMES (content.rs:13) also lets an addon pass `steam://run/<id>//<args>` to games (`+exec` and similar), even without the LaunchExe permission.
- Fix:
  - Refuse System32, SysWOW64, the Windows folder, `%ProgramFiles%\WindowsApps`, and the known interpreters (cmd, powershell, pwsh, wscript, cscript, mshta, rundll32, regsvr32, msiexec, bash, wsl).
  - Require the exe to be inside a folder the user picked for that addon.
  - Show the exact command and ask for confirmation on first launch per (addon, exe).
  - Drop `steam://run`, `rungameid` arguments and the `//` form from addon URLs.
  - `addons_grant_all` should never include LaunchExe.

**M5. The binaries and installer are not Authenticode-signed.**
- Where: tools/build-installer.ps1:2 ("unsigned"); setup.rs:74-94 already works around antivirus blocks.
- Impact: users cannot verify the publisher, the UAC prompt in H2 cannot be trusted, and swapped binaries are invisible.
- Fix: sign the exe and installer (Azure Trusted Signing or an OV/EV certificate) with `bundle.windows.signCommand`, inside the CI release job from H1.

### LOW
- **L1. Weak WebView2 bootstrapper check:** webview_rt.rs:283-291 checks the Authenticode subject with a substring match, `contains("O=Microsoft Corporation")`, and runs the file from a user-writable folder after the check (a time-of-check/time-of-use gap). Fix: match the exact subject `CN=Microsoft Corporation, O=Microsoft Corporation, L=Redmond, S=Washington, C=US` or pin the issuer chain. Open the file with no-share-write while checking and running it, or use `WinVerifyTrust` on a handle.
- **L2. Programs started by bare name:** `rundll32.exe`, `powershell.exe`, `explorer.exe`, `expand.exe` and `icacls.exe` (launch.rs:225, notify.rs:165, commands.rs:160, webview_rt.rs:64/80, steamswitch.rs:88, details.rs:621). Rust's `Command` searches the app folder (user-writable) before System32. Fix: build absolute paths from `GetSystemDirectoryW`.
- **L3. Nonce not from a real random generator:** `new_nonce()` (accounts.rs:75-85) uses `RandomState`/SipHash, not an OS random API, and the same nonce is visible to every script on allowed pages through the init script. Fix: use `getrandom` (already in the tree), and treat the nonce as integrity protection only.
- **L4. `ui_log` can fill the disk:** `kind` has no length limit, and messages can carry newlines into the log, so a compromised UI can forge log lines or fill the disk (diag.rs:176-181, 36-41). Fix: cap `kind` at 16 ASCII characters, replace `\r\
`, and cap log size per run.
- **L5. Shortcut arguments are hidden:** a dropped `.lnk` keeps its hidden arguments (custom.rs:64-81). A "game.lnk" sent by a friend that points to cmd.exe with `/c …` gets a friendly title from the version info (customgames.rs:100-104). Fix: show the target and arguments before adding, and refuse interpreter targets.
- **L6. CSP gaps** (tauri.conf.json:31): no `object-src 'none'`, `base-uri 'none'`, `form-action 'none'` or `frame-src 'none'`. `style-src 'unsafe-inline'` is there. Fix: add these. Once the addons branch merges, keep the `frame-src` limited to `hexaddon`.
- **L7. Credentials in URL query strings:** GOG puts `client_secret`, `code` and `refresh_token` in the query (gog.rs:17), and Steam API calls put `key=` in the query (extras.rs:703, 774, 786). Today nothing logs them, but any future URL logging would leak them. Fix: keep `redact_url` mandatory in every error path, and add a test that no `format!("{url}")` reaches `diag::step`.
- **L8. Same-user malware can read the tokens:** DPAPI entropy is a constant (dpapi.rs:4), and the WebView2 profiles keep full store sessions (for Steam, `steamLoginSecure` is a full web session). This is inherent to DPAPI. Fix: document it, and add an "always sign out on exit" option.
- **L9. ureq 2.x is in maintenance:** used across 3 crates through native-tls. Plan a move to ureq 3. The `image` 0.25 decoder runs on CDN data: set explicit `Limits` (for example, max 64 MP).
- **L10. Environment variables change security behaviour:** `HEX_NO_UPDATE`, `HEX_DRY_RUN` and `HEX_ROUTE` turn the updater off (updater.rs:9), and `HEX_ADDONS_REGISTRY` replaces the registry (addons.rs:257). Fix: compile them in only under `cfg(debug_assertions)` or a `dev` feature.

### MCP (hex-wt-mcp)
The `crates/hex-mcp/src/lib.rs` file is empty, and `crates/hex-mcp-dev/src/main.rs` is only 1 line, so there is no code to audit yet. The design rules to hold it to are below.

**User server (bundled):**
- Use stdio transport by default. Any HTTP transport must bind to 127.0.0.1 only, validate `Origin` and `Host` (DNS-rebinding guard), and require a per-install random bearer token kept in DPAPI and compared in constant time.
- Expose read-only tools by default (library, stats).
- Never expose play, launch, install, addons, sign-in, settings import or any path/URL arguments without a confirmation shown in the launcher's own UI.
- Rate limit, and keep an audit log the MCP client cannot turn off.
- Never return tokens or file paths outside the data root.
- Off by default, with a toggle in settings.

**Dev server (`.mcp.json`):**
- Pin the binary path, and do not use `npx`/`latest`.
- Bind the DevTools port only to loopback with a random port.
- Never ship it in the installer (keep it out of `bundle.resources`).

### CI and repository hardening (hex-wt-tests `.github/workflows/ui-tests.yml`; `next` has no `.github` yet)
1. Add top-level `permissions: contents: read` to ui-tests.yml. It has no permissions block now.
2. Pin actions by commit SHA: `actions/checkout@v4`, `dtolnay/rust-toolchain@stable`, `Swatinem/rust-cache@v2`, `actions/upload-artifact@v4`. Pin the toolchain version in rust-toolchain.toml; it says `channel = "stable"` today.
3. Never run release or signing on `pull_request`. Use a separate `release.yml` triggered by protected `v*` tags, with environment protection plus the key secret (H1). Do not use `pull_request_target`.
4. Add `.github/dependabot.yml` for `cargo` and `github-actions`, weekly, grouped.
5. Add `deny.toml`:
   - `[advisories] yanked="deny"`, `unmaintained="workspace"`.
   - `[licenses]` allow list (MIT, Apache-2.0, BSD-2/3, ISC, Unicode-3.0, Zlib, MPL-2.0).
   - `[bans] multiple-versions="warn"`, deny `openssl-sys`.
   - `[sources] unknown-registry="deny"`, `unknown-git="deny"`.
   - Add a CI job running `cargo deny check` and `cargo audit`.
6. Branch protection on `main` and `next`: PRs required, the ui-tests and deny checks required, no force-push, linear history, signed commits optional. Also protect `v*` tags and require 2FA for the org.
7. Secrets: put the update key only in the release environment. Enable secret scanning and push protection. `.gitignore` already has `*.key`; keep it.
8. Add `SECURITY.md` with a disclosure contact and the key-rotation procedure.
9. Add `cargo test` plus `cargo clippy -D warnings` to the required checks. For the release job, use `--locked` builds and attestation.

