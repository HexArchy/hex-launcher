# Platform layer: Windows, Linux (incl. Steam Deck), macOS

Everything OS-specific goes through `crates/hex-platform`. Windows is the main target; Linux and macOS build, test and bundle in CI
(`ci.yml`: `test (<os>)`, `bundle (linux|macos-arm64)`), but their desktop behaviour has had little testing on real machines.

- Crate: `crates/hex-platform` (capability traits in `caps.rs`, the `Platform` facade, adapters `windows` / `linux` / `macos`, store locators in `stores/`)
- Packaging overlays: `crates/hex-app/tauri.linux.conf.json`, `crates/hex-app/tauri.macos.conf.json` (Tauri merges them on that OS)
- CI: `.github/workflows/ci.yml` (checks and unsigned bundles), `build-matrix.yml` (manual unsigned bundles), `release.yml` (tags)
- macOS signing secrets: `tools/macos-secrets.sh` (the owner runs it on his Mac)

## Design

```
hex-app (Tauri commands, UI)          hex-accounts / hex-store / hex-sources
        \                                   /
         +------ hex_platform::Platform ---+        one value, built once at start
                     |  capability traits (caps.rs)
        +------------+-------------+
   windows.rs     linux.rs     macos.rs          picked by cfg(target_os)
```

- **Capability traits**: `SecretStore` (named secrets), `Sealer` (whole-blob encryption for `accounts.dat`), `Paths`, `ProcessLauncher`
  (open URI or folder, reveal, spawn, process list, polite close, kill), `DisplayControl`, `GamepadIo` (find pads, write output reports; the report
  bytes stay in `hex-app/src/haptics/report.rs`), `Notifier`, `Autostart`, `Elevation`, `SystemInfo`, `StoreLocator`, `StreamingHost`
  (Vibepollo / Apollo / Sunshine `apps.json`), `AudioControl`, `PowerControl` and `SystemStatus` (`couch.rs`, the system menu),
  `ClientWindows` (`clientwin.rs`: see and raise the windows of store clients and their installers; `Partial` = "minimised" is not exact, only new windows count), `UserFolders` (`folders.rs`: Documents, Saved Games, where recordings go),
  `CloudFolders` (`clouds.rs`: folders a cloud program keeps, and files that are not on this disk yet), `Dialogs` and `Clipboard` (`desk.rs`). The tray is Tauri's own and is reported only as a support level.
- **Typed "not here".** Every trait has `support() -> Support { Full | Partial(note) | Unsupported(Reason) }`; calls return
  `PlatformError::Unsupported { capability, reason }` with `Reason` = `NotOnThisOs`, `NotImplemented` or `MissingDependency`.
  `Platform::capabilities()` serialises to camelCase JSON for the UI without IO.
- **Facade.** `Platform::native()` picks the adapter, `Platform::from_parts(Parts{..})` builds one from fakes for tests, and `with_display /
  with_gamepad / with_notifier / with_elevation / with_stores / with_streaming` swap single parts.
- **The rule: code that differs between systems lives here.** Other crates ask a capability, or call a pure function that takes `Os` and folders
  (`files.rs`: names, busy and cloud-only files, links; `prefixes.rs`: the Wine prefixes of a game). `crates/hex-platform/tests/os_branches.rs` counts
  what the other crates still do by themselves and fails when a file gets more; `os_branches.txt` beside it says why each one stays.
- **Dependencies.** hex-platform depends only on hex-core; hex-sources, hex-store and hex-accounts depend on it.
- **Pure logic is OS-neutral and tested on every OS**: path rules, autostart file formats, Heroic / Lutris readers, store locations, Sony pad ids and
  the hidraw sysfs scan, `/proc` parsing with Wine/Proton exe resolution, `ps` parsing, URI checks, sealing.
- **Secrets.** Windows: DPAPI with the vault's entropy (a test checks that hex-accounts' `Vault` and `windows::Dpapi::accounts()` read each other's
  files). Linux / macOS: a random 256-bit master key in the Secret Service / Keychain (`keyring` crate; on Linux over zbus, no libdbus); blobs are
  sealed with XChaCha20-Poly1305 (`HXS1 | nonce | ct`).
- **Paths** (`HEX_DATA` and a portable `<exe>/data` win everywhere):
  - Windows: `%USERPROFILE%\.hex-launcher`.
  - Linux: `$XDG_DATA_HOME/hex-launcher`, cache in `$XDG_CACHE_HOME/hex-launcher`, logs in `$XDG_STATE_HOME/hex-launcher/logs`.
  - macOS: `~/Library/Application Support/Hex Launcher`, `~/Library/Caches/Hex Launcher`, `~/Library/Logs/Hex Launcher`.

## Support matrix

✓ works, ◐ partial or with a note, — not available (hidden in the UI).

### Stores and libraries

| Store | Windows | Linux desktop | Steam Deck (SteamOS) | macOS |
|---|---|---|---|---|
| Steam | ✓ registry | ✓ native / Flatpak / Snap roots; Proton games are normal Steam games | ✓ `~/.local/share/Steam` | ✓ `~/Library/Application Support/Steam` |
| Epic | ✓ | via Heroic ✓ (legendary `installed.json`) | via Heroic ✓ | ✓ Epic Games Launcher manifests, and Heroic |
| GOG | ✓ | via Heroic ✓ (gogdl) | via Heroic ✓ | via Heroic ✓ (GOG Galaxy's own SQLite library is not read) |
| Amazon | ✓ | via Heroic ✓ (nile) | via Heroic ✓ | via Heroic ✓ |
| Lutris (Wine / native / emulators) | — | ✓ `lutris --list-games --json`, YAML fallback | ✓ (Desktop Mode) | — |
| Battle.net, EA app, Ubisoft Connect, Rockstar | ✓ | via Lutris (Wine) | — | — |
| Xbox app, PC Game Pass, Microsoft Store games | ✓ | — | — | — |
| itch.io app | ✓ `butler.db` | ✓ native / Flatpak | ✓ (Desktop Mode) | ✓ |
| Riot | ✓ | — (Vanguard does not run on Linux) | — | — |
| Hydra, Playnite import | ✓ | — | — | — |
| CrossOver / Whisky bottles | — | — | — | ✓ |
| Minecraft launchers | ✓ | ✓ | ✓ | ✓ |
| Xbox (friends sign-in) | ✓ web | ✓ web | ✓ web | ✓ web |

### Features

| Feature | Windows | Linux | Steam Deck | macOS |
|---|---|---|---|---|
| Store sign-ins (secrets) | DPAPI ✓ | Secret Service ✓ (GNOME Keyring, KWallet 6, KeePassXC) | ◐ KWallet in Desktop Mode; Game Mode may have no unlocked wallet, then sign-in asks again | Keychain ✓ |
| Launch / install / open launcher (URIs) | ✓ registered handler | ✓ `xdg-open` | ✓ | ✓ `open` |
| Run tracking, quit game | ✓ | ✓ `/proc` (+ Wine/Proton exe), SIGTERM/SIGKILL | ✓ | ✓ `ps`, signals |
| Drives and free space (`SystemInfo::drives`), idle-priority folder measuring | ✓ volume API, background thread mode | ✓ mountinfo + `statvfs`, `ioprio` idle | ✓ | ✓ `/Volumes` + `statvfs`, background QoS |
| Per-game HDR / resolution | ✓ | — (no common API) | — (gamescope handles it per game) | — (no public HDR switch) |
| Haptics, DualSense / DS4 | ✓ HID | ✓ `/dev/hidraw` (needs Steam's udev rules) | ◐ external pads only; built-in controls go through Steam Input | ✓ hidapi (IOKit) |
| Haptics, Xbox pads | ✓ XInput | Gamepad API fallback | — | — |
| Store windows brought forward, return to Hex | ✓ tested with fakes | ◐ X11 only (adapter of the Linux branch); not on Wayland | — Game Mode | ◐ the whole app comes forward (adapter of the macOS branch) |
| Notifications | ✓ PowerShell toast | ✓ `notify-send` | ◐ Desktop Mode only | ◐ `osascript` (shown as Script Editor) |
| Tray / start minimised | ✓ | ◐ needs libayatana-appindicator; GNOME needs the AppIndicator extension | — in Game Mode | ✓ menu bar |
| Library sync and backups through a cloud folder | ✓ OneDrive first; iCloud for Windows, Dropbox, Google Drive, Nextcloud, Syncthing | ✓ Nextcloud / ownCloud, Syncthing, Dropbox, OneDrive client, mounted drives; no cloud of the system's own | ◐ same, set up in Desktop Mode | ✓ iCloud Drive first; the others in `~/Library/CloudStorage` |
| Save copies: where games write | ✓ redirected folders from the system | ✓ XDG folders and every Wine / Proton prefix of the game (Steam, Heroic, Lutris), home of a Flatpak or Snap Steam | ✓ | ✓ `~/Library`, bottles |
| Message box before the window exists (start-up failure, update question) | ✓ | ✓ zenity / kdialog, else a notification (text only) | ◐ texts only: a gamepad cannot answer the box, so the update question waits for Desktop Mode | ✓ system alert |
| Folder and file dialogs | ✓ | ✓ portal, else a list in the page | ✓ list in the page (Game Mode) | ✓ |
| Start with the system | ✓ Run key | ✓ `~/.config/autostart/hex-launcher.desktop` | ◐ Desktop Mode | ✓ LaunchAgent `local.hex.launcher` |
| Moonlight host entry | ✓ Vibepollo / Apollo / Sunshine | ✓ Sunshine (native / AppImage / Flatpak) | ◐ Sunshine if installed | ✓ Sunshine |
| System menu: volume, output | ✓ Core Audio (output switch: the undocumented `IPolicyConfig`) | ✓ `pactl` | ◐ same, untested | ◐ `osascript`, no output switch |
| System menu: sleep, restart, shut down | ✓ (Modern Standby PCs: screen off) | ✓ logind, only what needs no password | ◐ same, untested | ◐ `pmset`, System Events (asks for Automation) |
| System menu: batteries, network | ✓ XInput levels, DualSense / DS4 percent | ✓ `/sys`, `/proc` | ◐ same, untested | ✓ `pmset`, GameController |
| Admin prompt | ✓ UAC (Vibepollo in Program Files, WebView2 IFEO fix) | not needed | — | not needed |
| WebView runtime repair | ✓ WebView2 ladder | — (WebKitGTK from the distro / AppImage) | — | — (WKWebView is part of macOS) |
| AI upscaler (Real-ESRGAN, Vulkan) | ✓ | ✓ | ✓ | ✓ (MoltenVK) |
| Updater | ✓ NSIS passive, behind the picture of `hex-setup` | ✓ AppImage (deb/rpm: package manager) | ✓ AppImage | ✓ `.app.tar.gz` |
| Trailers (HLS/mp4 in the WebView) | ✓ WebView2 | ◐ GStreamer plugins (bundled in the AppImage) | ◐ same | ✓ WKWebView |

**Steam Deck:** Game Mode runs Hex under gamescope; add it with "Add a Non-Steam Game" and open it in big-screen mode. Hex sees the Deck's controls as
Steam Input's virtual pad, so rumble goes through the Gamepad API. The AppImage works in Desktop Mode.

### macOS: what is confirmed and what is only read in code

Checked on a real Mac (macOS 27.2, Apple Silicon) without opening the app: clippy, all workspace tests, an unsigned release bundle. Nothing in the
third column has been seen on a screen yet.

| Feature | Confirmed by a build or a test there | Read in code or in the system's documentation, not seen running |
|---|---|---|
| Steam state | process, signed-in user from `connection_log.txt`, running game by its folder (parsers); a Mac `registry.vdf` has none of the three | quitting through `NSRunningApplication::terminate`, starting in the background with `open -g -j` |
| Downloads: move to another drive | links inside an `.app` and executable bits survive, links that leave the folder are refused | a real move between two volumes |
| Install without Steam's dialog | only games whose `oslist` names macOS | the download itself |
| Disk space | `/Volumes` parsing, volumes of one APFS container count once | names of real external drives on the screen |
| Save copies | folder rules; `~/Library`, `~/Movies`, iCloud Drive and bottles are never copied as a whole | permission question for Documents |
| Library sync | iCloud Drive is offered first, then what lies in `~/Library/CloudStorage`; each Mac goes by its name from System Settings (`clouds.rs`; iCloud's folder was seen in its place on that Mac) | a run through iCloud between two computers; a file iCloud took off the disk is downloaded by reading it |
| Questions of store clients | the window list was read on that Mac without any permission; which windows count, a window the client closes but keeps, and the password prompt are tested (`clientwin_macos.rs`, `prompts/watch.rs`) | bringing a client forward, also out of a full-screen Hex; the password prompt with a real one |
| "Open folder" | tested: only a plain folder is opened, an app, a package or a script is shown in the Finder and never started | the Finder window itself |
| Hex's own folders closed to other users | tested on that Mac in a test folder | |
| Gallery | Steam's folders only; files iCloud took off the disk are skipped | copying through the clipboard, video in WKWebView (mp4 and mov play; webm depends on the macOS version) |
| Folder of games | `.app` bundles, ticked only when the app calls itself a game | |
| Open and folder panels | compiles (`macos_desk.rs`: `NSOpenPanel` in Hex's own process) | the panel itself |
| System menu | `pmset`, `networksetup` parsing | volume, sleep, restart and shut down (Automation question on first use); switching the output is not offered |
| Text size, contrast | `FontSizeCategory` parser | the value of a changed setting; `prefers-contrast` in WKWebView |
| Keys, trackpad, full screen | step counter for wheel and trackpad (Node) | ⌘ shortcuts against the menu bar, green button |
| Permission texts, `ru.lproj` | `plutil -lint`, present in the bundle | how the questions look |

Keys on a Mac: ⌘F or ⌘K search, ⌘, settings, ⌘← ⌘→ Games and Store, ⌘⏎ menu of the selected game, ⌥⌘F filters, ⇧⌘M system menu, ⌃⌘F full screen,
⌘Z undo. The Windows keys work too. Strings for macOS are in `ui/js/i18nmac.js`, which also renames "PC" and the key names in every other string.

### Linux: what is confirmed and what is only read in code

Checked from Windows only: clippy for `x86_64-unknown-linux-gnu` compiles every crate and every test for Linux, and the OS-neutral rules run as
tests on Windows. That does not prove linking, the versions of system libraries, tests that need Linux, the bundles, or anything on a screen.
`tools/linux-check.sh` does those in throw-away containers (clippy, tests, bundles, a start under a virtual display with pictures).

| Feature | Rule tested (on Windows) or compiled for Linux | Read in code or documentation, not seen running |
|---|---|---|
| Steam: which one, state, close, start | choice between native, Flatpak and Snap; command line of each; parsers of `/proc` | `steam -shutdown`, `-silent`; a real game running |
| Downloads: other libraries, moving a game | links and the Proton prefix go along or the move is refused; nothing that closes Steam in Game Mode | a move onto an SD card; exFAT has no links, so a Proton game stays where it is |
| Drives | `mountinfo` parser: network, rclone, read-only and image mounts | names on the screen |
| Save copies | folder rules, prefix of Steam, Heroic (a game's own setting) and Lutris, home of a sandboxed Steam | a copy and a restore with a real game |
| Gallery | Steam's folders | GStreamer codecs; pictures through the clipboard |
| Text size, contrast, folder dialog | compiles (desktop portal over D-Bus) | all of it; whether WebKitGTK already applies GNOME's text size |
| No dialog on this system | list of folders in the page, tried with keys against the mock at 1280x800 | with the Deck's own controls |
| Tray | compiles (`StatusNotifierWatcher` is asked; hidden without one) | GNOME with and without the extension |
| System menu | `pactl` and `wpctl` parsers | sound, logind |
| Windows of store clients | compiles (X11: EWMH lists, XRes for the process) | everything. Wayland and Game Mode: not available, the page asks the user to switch |
| Flatpak Heroic and Lutris | location rules | opening them, `--list-games` in the sandbox |
| Packages | names of the packages | installing them |

Without a system dialog (`dialogs` unsupported) `src/dialogs.rs` asks the page (`pick-path`); it can list folders only while such a question is open.
Strings for Linux are in `ui/js/i18nlinux.js`.

### How the UI hides what is missing

At start the UI calls `platform_capabilities` and keeps the answer. Anything that is not usable is **not rendered**: no disabled rows, no
"not supported" walls.

| Capability or condition | What happens in the UI |
|---|---|
| `displayControl` unsupported | the "Экран" section of "Управление игрой" and `menu.display` disappear |
| `gamepad` unsupported | Settings > Геймпад keeps "Вибрация" only when the browser Gamepad API has `vibrationActuator`; the light-bar options hide |
| `notifier` unsupported | the "Уведомления системы" toggle hides (the notification centre stays) |
| `tray` unsupported, or no tray on this desktop | the tray toggle hides |
| `windowed` false (Steam Deck's Game Mode) | full screen, start with the system, start minimised and big screen toggles hide |
| `steamSwitch` false (Steam runs the session or started Hex) | no switching between Steam accounts |
| `padWatch` false | "big screen when a controller connects" hides |
| `streamingHost` not found or unsupported | the Moonlight section hides; the label is the product name (Vibepollo / Sunshine) |
| Windows-only items | Playnite import, WebView2 repair and the Kaspersky help are gated on `os == "windows"` |
| Texts | i18n keys that say "Windows" have per-OS variants (`set.w.autostart`, `set.lang.auto`, `acc.privacy`, `set.n.toast`) |

## Packaging and updates

| Overlay | Targets | Notes |
|---|---|---|
| `tauri.linux.conf.json` | AppImage (GStreamer bundled for trailers), deb and rpm (WebKitGTK 4.1, appindicator; codecs, portal, `pactl`, `notify-send` and fonts are recommended) | PNG icons, AppStream metainfo and desktop entry in `linux/`; drops the Playnite PowerShell resource |
| `tauri.macos.conf.json` | `app` + `dmg` | macOS 11+, hardened runtime, dmg layout and background (`installer/dmg.tiff`, 1x and 2x); the bundler builds `.icns` from `icon.png` |

- `release.yml` runs on a `v*` tag: Windows always, as two files (the setup program with the NSIS installer inside, and the NSIS installer alone for the updater and winget); macOS dmg signed and notarized when the `APPLE_*` secrets exist (otherwise an unsigned
  arm64 dmg that `latest.json` never lists); Linux AppImage / deb / rpm only when the repository variable `BUILD_LINUX` is `true`.
- One `latest.json` lists every platform that was built (`windows-x86_64`, `darwin-aarch64`, `darwin-x86_64`, `linux-x86_64`, and
  `linux-x86_64-deb` / `-rpm` when the bundler signed them). The same updater key (`TAURI_SIGNING_PRIVATE_KEY`) signs every platform.
- Secrets live in the `release` environment (required reviewer). `tools/macos-secrets.sh` sets the Apple ones: `APPLE_CERTIFICATE`,
  `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_TEAM_ID`, and for notarization either `APPLE_API_KEY` / `APPLE_API_ISSUER` /
  `APPLE_API_KEY_P8` or `APPLE_ID` + `APPLE_PASSWORD`. It exports only the chosen Developer ID identity, reads every value at a prompt, passes them
  to `gh` on stdin and wipes its temporary folder on exit.
