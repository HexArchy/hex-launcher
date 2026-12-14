# Platform layer: Windows, Linux (incl. Steam Deck), macOS

Status: **phase 2 is done** (audit of 2026-12-13, see the table under section 3). Linux and macOS build, test and package in CI
(`ci.yml`: `test (<os>)` and `bundle (linux|macos-arm64)`). Step 9 is finished: display, HID / XInput pads, toasts, UAC and the Vibepollo lookup live in
`hex_platform::windows` and `Reason::ProvidedByApp` is gone; Lutris and Heroic Amazon / sideload games are `Source::Lutris` / `Source::Heroic`.
The Linux and macOS desktop behaviour has not been tried on real machines yet; CI proves only that it builds, passes the tests and bundles.

- Crate: `crates/hex-platform` (capability traits, the `Platform` facade, and the `windows` / `linux` / `macos` adapters)
- Packaging: `crates/hex-app/tauri.linux.conf.json` and `crates/hex-app/tauri.macos.conf.json` (Tauri merges them automatically on that OS)
- CI: `.github/workflows/ci.yml` (checks), `build-matrix.yml` (manual unsigned bundles), `release.yml` (tags)
- Secrets helper (the owner runs it on his Mac): `tools/macos-secrets.sh`

---

## 1. Inventory: every OS-specific piece today

Paths are relative to `crates/`. The line number points at the fn or the cfg block.
Two facts shape the rest:
- `windows-sys` and `winreg` are already declared only under `[target.'cfg(windows)']`.
- Most Windows code already has a `cfg(not(windows))` stub (see 1.3). The work is therefore mostly about *behaviour*, not compilation.

### 1.1 Map (file:line → capability)

**SecretStore**
| file:line | what | OS API |
|---|---|---|
| hex-accounts/src/dpapi.rs:6, :25 | `protect` / `unprotect` the vault blob, entropy `HexLauncher.accounts.v1` | CryptProtectData / CryptUnprotectData |
| hex-accounts/src/vault.rs:66, :109 | `accounts.dat` = `HEXACC1\0` + DPAPI blob; undecryptable file is renamed `.unreadable` (:55) | DPAPI |
| hex-accounts/src/accounts.rs:84 | per-store sign-in cookies live in a WebView2 profile `<data>\webview\accounts\<store>` | WebView2 profile |

**Paths**
| file:line | what | OS API |
|---|---|---|
| hex-store/src/store.rs:112 | data root: `HEX_DATA` > `<exe>\data` > `%USERPROFILE%\.hex-launcher` | env `USERPROFILE` |
| hex-sources/src/util.rs:80 | `win_path` turns `/` into `\` (used for Steam libraries, Epic, Riot) | backslash model |
| hex-sources/src/util.rs:92-114 | `program_data`, `program_files(_x86)`, `system_drive_root` with `C:\` fallbacks | env |
| hex-sources/src/hydra.rs:51 | Hydra db `%APPDATA%\hydralauncher[-native]\hydra-db` | env |
| hex-store/src/playnite.rs:241, :256 | Playnite under `%LOCALAPPDATA%`, `%ProgramFiles%`, `%APPDATA%` | env |
| hex-store/src/launch.rs:255, :270 | `is_shared_dir` and `norm_path`: lowercase, backslash, drive-letter logic | env, path model |
| hex-app/src/webview_rt.rs:16, :105 | fixed WebView2 runtime dir; Latin-only profile under `%ProgramData%` | env, icacls |
| hex-app/src/setup.rs:127 | Vulkan probe `%SystemRoot%\System32\vulkan-1.dll` | env |
| hex-app/src/sysmod.rs:160, :514 | diagnostics redact `USERPROFILE` / `USERNAME` | env |
| hex-app/src/extras.rs:276 | PCGamingWiki save paths as `%APPDATA%`-style templates | templates |
| hex-app/ui/js/views/settings.js:258 | `dataDir + '\\backups'` | backslash in UI |

**ProcessLauncher, process info, kill**
| file:line | what | OS API |
|---|---|---|
| hex-store/src/launch.rs:156, :222 | `execute`; `open_uri` = `rundll32 url.dll,FileProtocolHandler`. The stub (:230) returns an error | rundll32 |
| hex-store/src/launch.rs:212 | `hide_console` CREATE_NO_WINDOW | process flags |
| hex-store/src/procs.rs:141, :66, :75 | process snapshot + image path by pid without a handle (anti-cheat safe) | Toolhelp32, NtQuerySystemInformation(88), QueryDosDeviceW |
| hex-store/src/quit.rs:41, :54, :12 | WM_CLOSE to windows, TerminateProcess; launcher/anti-cheat never-kill list of `.exe` names | EnumWindows, PostMessageW, TerminateProcess |
| hex-app/src/details.rs:614 | `open_external` (rundll32) | rundll32 |
| hex-app/src/commands.rs:160; sysmod.rs:438, :442 | `open_folder`, `reveal`, `open_dir` via `explorer.exe` | explorer |
| hex-app/src/steamswitch.rs:33, :67, :87, :140 | `steam.exe -shutdown/-silent`, `is_steam(pid)`, command line through PowerShell CIM | OpenProcess, powershell |
| hex-app/src/vibepollo.rs:463, :653 | `instance_running` (FindWindowW), `foreign_fullscreen` (foreground window covers monitor) | user32 |
| hex-store/src/enhance.rs:55; components.rs:36 | Real-ESRGAN (Windows zip) with BELOW_NORMAL priority | process flags |
| hex-store/src/playnite.rs:308 | Playnite export via `powershell.exe -File tools\export-playnite.ps1` (LiteDB .NET) | powershell |
| hex-app/src/diag.rs:97, :109 | `whoami.exe`, PowerShell WMI antivirus query | cmd tools |
| hex-app/src/launchopts.rs:114, :148 | exe picker accepts `.exe` only | `.exe` |

**DisplayControl** (per-game HDR / resolution)
| file:line | what | OS API |
|---|---|---|
| hex-app/src/display.rs:50 | `trait Backend`, the existing portable seam | none |
| hex-app/src/display.rs:250-365 | `WinDisplay`: primary target, advanced colour get/set, EnumDisplaySettings, ChangeDisplaySettingsEx (CDS_TEST first) | DisplayConfig, GDI |
| hex-app/src/display.rs:376 | `NoDisplay` stub | none |
| hex-app/src/sysmod.rs:310, :354, :362; main.rs:255, :442 | apply on Launching, restore on Stopped / start / exit (`display-restore.json`) | none |

**GamepadIo / haptics**
| file:line | what | OS API |
|---|---|---|
| hex-app/src/haptics/mod.rs:42, :59 | `trait Pad`, `trait Bus` (portable seam); `make_bus` (:248) / `NoBus` (:253) | none |
| hex-app/src/haptics/win.rs:98, :148, :40 | Sony HID enumeration, open, output reports (+ HidD_SetOutputReport BT fallback) | SetupDi*, HidD_*, WriteFile |
| hex-app/src/haptics/win.rs:193 | Xbox rumble | XInputSetState |
| hex-app/src/vibepollo.rs:634, :692 | pad presence via XInputGetState → big-screen mode | XInput |
| hex-app/src/haptics/report.rs | report bytes (OS-neutral, stays in the app) | none |
| hex-app/ui/js/haptics.js:36 | Gamepad API `vibrationActuator` fallback | browser |

**Notifier, Tray/Autostart, Elevation, Dialogs, SystemInfo**
| file:line | what | OS API |
|---|---|---|
| hex-app/src/notify.rs:147 | toast through PowerShell WinRT (AppId of powershell.exe); stub :179 | powershell, WinRT |
| hex-app/src/sysmod.rs:259 | tray (Tauri tray-icon, already cross-platform) | tauri |
| hex-app/src/setup.rs:8, :148, :156, :171, :204 | autostart `HKCU\...\Run` "Hex Launcher" = `"<exe>" --autostart`, heal on start | winreg |
| hex-app/installer/hooks.nsh:3 | uninstaller removes the Run value | NSIS |
| hex-app/src/vibepollo.rs:499, :482 | `runas` re-launch for apps.json in Program Files | ShellExecuteExW runas |
| hex-app/src/webview_block.rs:11, :59 | IFEO Debugger check for msedgewebview2.exe; elevated `reg delete` | HKLM, runas |
| hex-app/src/setup.rs:25, :47, :63 | MessageBoxW (`ask_yes_no` imports `windows_sys` outside cfg) | user32 |
| hex-app/src/customgames.rs:142, :148 | file picker (`w.hwnd()` outside cfg), filter `*.exe;*.lnk;*.url` | GetOpenFileNameW |
| hex-app/src/webview_rt.rs:189 | progress dialog | TaskDialogIndirect |
| hex-app/src/setup.rs:11 | UI language `GetUserDefaultUILanguage` | kernel32 |
| hex-app/src/hardware.rs:105, :153 | RAM/CPU/GPU from registry, free disk | GlobalMemoryStatusEx, registry, GetDiskFreeSpaceExW |
| hex-app/src/sysmod.rs:454 | OS line from the registry | winreg |
| hex-app/src/customgames.rs:51 | exe version strings | version.dll |

**StoreLocator** (all in hex-sources unless noted)
| store | file:line | how it finds things |
|---|---|---|
| shared | reg.rs:22, :58, :107, :113 | HKLM/HKCU/HKCR reader, Uninstall entries, protocol handlers, `[HKEY_...]` references |
| Steam | steam.rs:68, :338, :87 | `HKCU\Software\Valve\Steam\SteamPath`, HKLM InstallPath, `%ProgramFiles(x86)%\Steam`; needs `steam.exe` |
| Steam account switch | hex-accounts/src/steamswitch.rs:142; hex-app/src/steamswitch.rs:38 | `HKCU\Software\Valve\Steam` AutoLoginUser / ActiveProcess |
| Epic | epic.rs:42, :141 | `%ProgramData%\Epic\EpicGamesLauncher\Data\Manifests`, the per-user launcher's `installations.jsonl` (`HKCU\Software\Epic Games\EpicGamesLauncher\AppDataPath`, default `%LocalAppData%\com.epicgames.eglv2`), `HKCR\com.epicgames.launcher` |
| EA | ea.rs:175, :189, :339 | `%ProgramData%\EA Desktop`, `HKCR\origin2`, Uninstall, HKLM Install Dir |
| GOG | gog.rs:9, :37 | `HKLM\SOFTWARE\WOW6432Node\GOG.com\Games\<id>`, GalaxyClient path |
| Ubisoft | ubisoft.rs:9 | `HKLM\...\Ubisoft\Launcher\Installs`, `HKCR\uplay` |
| Battle.net | battlenet.rs:18, :62 | `HKCR\battlenet`, Uninstall `--uid=` |
| Riot | riot.rs:22, :81 | `%ProgramData%\Riot Games`, `RiotClientInstalls.json`, Uninstall |
| Hydra | hydra.rs:51, :83 | `%APPDATA%\hydralauncher*`, Uninstall, `Hydra.exe` |
| Playnite (import) | hex-store/src/playnite.rs:256, :308; tools/export-playnite.ps1 | PowerShell + LiteDB |
| Xbox | hex-app/src/friends.rs:609 | friends sign-in only (WebView window), no local library |
| Epic deep link | hex-app/src/shop.rs:301 | `HKCR` check before using `com.epicgames.launcher://store` |

**StreamingHost (Vibepollo)**
| file:line | what |
|---|---|
| hex-app/src/vibepollo.rs:58, :79, :107, :148 | finds Vibepollo / Apollo / Sunshine: Uninstall keys, then Program Files |
| hex-app/src/vibepollo.rs:197, :306, :331 | writes one entry into `<host>\config\apps.json` (`"<exe>" --big-screen`, undo `--close`) |
| hex-app/src/main.rs:37-57 | `--vibepollo` elevated helper, `--close`, `--big-screen` startup branches |

**WebView runtime, packaging, UI**
| file:line | what |
|---|---|
| hex-app/src/main.rs:86-231 | WebView2 "ways" ladder (profiles, no-sandbox, repair, fixed runtime); `additional_browser_args` |
| hex-app/src/webview_rt.rs | pinned Fixed Version runtime (.cab, `expand.exe`, `icacls`), bootstrapper repair |
| hex-app/tauri.conf.json:30 | CSP uses the Windows custom-scheme form `http://heximg.localhost`, `http://ipc.localhost` |
| hex-app/ui/api.js:213 | `imgUrl` builds `http://heximg.localhost/...` (Windows form) |
| hex-app/tauri.conf.json:43, :54 | `targets: ["nsis"]`, NSIS settings, `.ico`; updater `windows.installMode` |
| tools/build-installer.ps1, release.ps1, stage-ui.ps1, gen-notices.ps1 | PowerShell build and release; `latest.json` has only `windows-x86_64` |
| hex-store, hex-accounts, hex-shop Cargo.toml | `ureq` + `native-tls` (Schannel on Windows, OpenSSL on Linux, Security.framework on macOS) |
| ui/js/i18n.js:78, 80, 115, 130, 241, 261-264 | texts "Как в Windows", "Запускать вместе с Windows", "зашифровано Windows", "Уведомления Windows", Vibepollo |
| ui/js/system.js:64-131 | per-game HDR / display mode menus |
| ui/css/base.css:20 | Segoe UI font stack first |
| ui/js/parts/winctl.js | own min/max/close buttons (`decorations: false`) |

### 1.2 What breaks off Windows

**Compile blockers.** Confirmed on macOS: `cargo check --workspace` fails only in hex-app, with 6 errors from these 4 spots.
1. `hex-app/src/main.rs:284-285`: `win.hwnd()` and `windows_sys::...::ShowWindow` without a cfg.
2. `hex-app/src/setup.rs:64`: `ask_yes_no` imports `windows_sys` constants without a cfg.
3. `hex-app/src/customgames.rs:143`: `w.hwnd()` without a cfg.
4. `hex-app/src/vibepollo.rs:687`: the non-Windows `foreign_fullscreen` is private, but `haptics/mod.rs:353` calls it.

**Compiles, but behaves wrong:**
- Launching:
  - every `Uri` launch fails, because `launch.rs:230` returns an error;
  - the process list is empty (`procs.rs:34`), so run tracking, quitting and display restore never fire;
  - `explorer.exe` / `rundll32` are used for folders and links.
- Paths:
  - the data root becomes the relative `.hex-launcher`, because `USERPROFILE` is unset (`store.rs:114`);
  - `win_path` puts `\` into Unix paths (Steam libraries, Epic, Riot);
  - `steam.exe` is required, so Steam is never detected;
  - `.exe` filters appear everywhere;
  - the matcher lowercases paths (wrong on case-sensitive file systems).
- Secrets: the vault cannot save, because the DPAPI stub fails. An existing `accounts.dat` gets renamed to `.unreadable`.
- System info:
  - the language is always `en`;
  - Vulkan is "missing";
  - diagnostics are not redacted;
  - the hardware check has no data.
- WebView:
  - custom-scheme URLs and the CSP use the Windows form;
  - macOS ignores `data_directory`, so per-store cookie profiles are shared;
  - the WebView2 repair code would try to run.
- Library tests that fail on macOS (13), all from Windows path assumptions:
  - hex-sources (7): epic, ea ×2, hydra ×2, riot, ubisoft;
  - hex-store (5): custom ×2, launch force-quit, playnite locate, store custom games;
  - hex-accounts (1): steamswitch owners.
  - hex-core and hex-shop pass.

### 1.3 Stubs that already exist (`cfg(not(windows))`)
| Module | Existing stubs |
|---|---|
| dpapi | protect / unprotect |
| reg | all functions |
| procs | snapshot |
| quit | close_windows / terminate |
| launch | hide_console / open_uri |
| display | `NoDisplay` |
| haptics | `NoBus` |
| notify | toast no-op |
| setup | message boxes, language, autostart |
| hardware | all |
| customgames | version strings, file dialog |
| details | open_external |
| steamswitch | six `SteamEnv` methods |
| vibepollo | registry, instance, elevation, pads, fullscreen |
| webview_block / webview_rt | elevation, progress dialog, system version |
| sysmod | `os_line` |

---

## 2. Target architecture

```
hex-app (Tauri commands, UI)          hex-accounts / hex-store / hex-sources
        \                                   /
         +------ hex_platform::Platform ---+        one value, built once at start
                     |  capability traits (caps.rs)
        +------------+-------------+
   windows.rs     linux.rs     macos.rs          picked by cfg(target_os)
        |
   (phase 1: wraps hex-store / hex-sources; phase 2: owns the moved Windows code)
```

- **Capability traits** (`crates/hex-platform/src/caps.rs`):
  - `SecretStore` (named secrets) and `Sealer` (whole-blob encryption for `accounts.dat`);
  - `Paths`, `ProcessLauncher` (open URI/folder, reveal, spawn, process list, polite close, kill);
  - `DisplayControl` (same shape as `display::Backend`);
  - `GamepadIo` (find pads, write output reports; report bytes stay in `haptics/report.rs`);
  - `Notifier`, `Autostart`, `Elevation`, `SystemInfo`;
  - `StoreLocator` (per store: locate the client; read the library where hex-sources has no adapter for that OS);
  - `StreamingHost` (Vibepollo / Apollo / Sunshine `apps.json` location).
  - Tray is Tauri's own and is reported only as a support level.
- **Typed "not here".**
  - Every trait has `support() -> Support { Full | Partial(note) | Unsupported(Reason) }`.
  - Calls return `PlatformError::Unsupported { capability, reason }`.
  - `Reason`: `NotOnThisOs`, `NotImplemented`, `MissingDependency` (`ProvidedByApp` existed in phase 1 and was removed with step 9).
  - `Platform::capabilities()` serialises to camelCase JSON for the UI, with no IO: `[{capability:"displayControl", support:{level:"unsupported", note:"notOnThisOs"}}, ...]`.
- **Facade.**
  - `Platform::native()` selects the adapter.
  - `Platform::from_parts(Parts{..})` builds one from fakes for tests.
  - `with_display / with_gamepad / with_notifier / with_elevation / with_streaming` let hex-app plug in the Windows pieces that still live in the binary.
- **Dependency direction.**
  - hex-platform depends only on hex-core, plus hex-sources and hex-store on Windows (phase-1 delegation).
  - Phase 2 inverts that: the Windows bodies move into `hex_platform::windows`, and the old modules become thin calls into it. Then hex-store / hex-accounts / hex-sources can depend on hex-platform without a cycle.
- **Pure logic is OS-neutral and tested on every OS:**
  - paths rules, autostart file formats;
  - Heroic / Lutris readers, Steam/Heroic/Lutris/Sunshine locations;
  - Sony pad ids and the hidraw sysfs scan, `/proc` parsing with Wine/Proton exe resolution, `ps` parsing;
  - URI checks, sealing.
- **Secrets per OS.**
  - **Windows:** DPAPI with the vault's entropy. A test writes `accounts.dat` with hex-accounts' own `Vault` and opens it with `windows::Dpapi::accounts()`, and the other way round. So phase 2 needs **no migration** on Windows.
  - **Linux / macOS:** a random 256-bit master key lives in the Secret Service / Keychain (`keyring` crate; on Linux it runs over zbus, with no libdbus). Blobs are sealed with XChaCha20-Poly1305 (`HXS1 | nonce | ct`).
- **Paths per OS** (`HEX_DATA` and portable `<exe>/data` win everywhere):
  - **Windows:** `%USERPROFILE%\.hex-launcher`, unchanged.
  - **Linux:** `$XDG_DATA_HOME/hex-launcher`, cache in `$XDG_CACHE_HOME/hex-launcher`, logs in `$XDG_STATE_HOME/hex-launcher/logs`.
  - **macOS:** `~/Library/Application Support/Hex Launcher`, `~/Library/Caches/Hex Launcher`, `~/Library/Logs/Hex Launcher`.

---

## 3. Phase 2 migration plan (ordered, each step small and mergeable)

Rules:
- One step per commit.
- The Windows behaviour stays byte-for-byte the same (same Run value, same DPAPI entropy, same data root, same rundll32 path).
- `cargo test --workspace` stays green on Windows after every step.

0. **Merge `next`** (addons, e2e, MCP) into `feat/platform`. Regenerate `Cargo.lock` (`cargo update -w`) instead of hand-merging it.
1. **Fix the 4 compile blockers** with cfg gates and make `foreign_fullscreen` `pub(crate)` on both sides (1.2). After this, hex-app builds on Linux/macOS and the CI `check --workspace` step turns green.
2. **hex-sources paths:**
   - `win_path` / `env_dir` / `program_files*` become Windows-only (identity elsewhere);
   - the Steam root on Linux/macOS comes from `hex_platform::stores::candidates`;
   - the `steam` / `Steam.app` client counts;
   - fix the 13 failing library tests.
3. **Data root.** `hex_store::Paths::default_root` becomes `Platform::paths().data_dir()`. Windows is unchanged; Linux/macOS move to XDG / Library.
4. **Launch + processes:**
   - move the `open_uri` body and `procs` / `quit` into `hex_platform::windows` (git mv; hex-store calls the platform);
   - `LaunchService` takes `Arc<Platform>`;
   - the matcher gets OS-aware normalisation: case-sensitive and `/` on Unix, no drive-letter logic.
5. **Folders and links in hex-app.** `open_folder`, `reveal`, `open_dir` and `open_external` go to `platform.launcher()`.
6. **Vault.** `dpapi::protect/unprotect` become `platform.sealer()`, then `dpapi.rs` is deleted. Windows files stay readable (proven by the test).
7. **Autostart.** `setup::*autostart*` goes to `platform.autostart()`; `needs_heal` stays in the app. The UI label is per OS ("Запускать при входе в систему" on Linux/macOS).
8. **Language, OS line, RAM, free disk** go to `platform.system()`. `hardware.rs` keeps the Windows GPU/VRAM registry read (Linux: `/sys/class/drm`, later).
9. **Move the app-resident Windows pieces into `hex_platform::windows`** (git mv, then delete `ProvidedByApp`):
   - `display::win` → `DisplayControl`;
   - `haptics::win` → `GamepadIo` (the `haptics::Bus` is built over `GamepadIo`);
   - `notify::windows_toast` → `Notifier` (or switch every OS to `tauri-plugin-notification`);
   - `vibepollo` find + `run_elevated` and `webview_block` → `StreamingHost` / `Elevation`.
10. **New command `get_platform_capabilities`**, mirrored in `ui/mock.js`. The UI hides features by capability (section 5).
11. **Linux and macOS libraries:**
    - Heroic Epic/GOG games enter as `Source::Epic` / `Source::Gog` through `ExternalGame::to_scanned()` (launch = `heroic://`);
    - Lutris and Heroic Amazon/sideload need a new `Source` (hex-core change) or the custom-games store;
    - macOS Epic reuses `epic::scan_data` on the mac Data folder once step 2 is in.
12. **Sunshine.** `vibepollo.rs` writes `apps.json` at `StreamingHostInfo.apps_json` (same format). The UI shows the product name ("Sunshine").
13. **WebView per OS:**
    - the WebView2 ladder and `webview_rt` / `webview_block` become `cfg(windows)`;
    - `imgUrl` and the CSP use `heximg://localhost/` on Linux/macOS;
    - per-store cookie isolation on macOS through Tauri's `data_store_identifier` (macOS 14+).
14. **Steam account switch on Linux/macOS.** Same `SteamEnv`, backed by `registry.vdf` (`~/.steam/registry.vdf`, `~/Library/Application Support/Steam/registry.vdf`) and the `steam` / `open -a Steam` commands.
15. **Extras:**
    - Real-ESRGAN has Ubuntu and macOS zips (pin hashes per OS);
    - Vulkan probe per OS (`libvulkan.so.1`, MoltenVK);
    - Playnite import stays Windows-only;
    - font stack adds `system-ui, -apple-system, Cantarell`;
    - macOS traffic-light buttons (`titleBarStyle: Overlay`) instead of `winctl.js`.
16. **Packaging live:**
    - the CI `bundle` job for Linux/macOS turns green;
    - the owner runs `tools/macos-secrets.sh`;
    - the first `release` run attaches signed bundles to an existing tag and merges `latest.json`.


### 3.1 Audit (2026-12-13)

| Step | State | Where |
|---|---|---|
| 0 merge `next` | done | `feat/platform3` starts from `next` |
| 1 compile blockers | done | hex-app builds on Linux / macOS (CI `test`, `bundle`) |
| 2 hex-sources paths | done | `hex-sources` + `hex_platform::stores`; library tests pass on 3 OSes |
| 3 data root | done | `hex_store::Paths::default_root` via `Platform::paths()` |
| 4 launch + processes | done | `hex_platform::windows` owns procs / quit / launch; OS-aware matcher |
| 5 folders and links | done | `crates/hex-app/src/platform.rs` |
| 6 vault | done | `platform.sealer()`; `dpapi.rs` deleted |
| 7 autostart | done | `platform.autostart()` |
| 8 language / OS line / RAM / disk | done | `platform.system()` |
| 9 app-resident Windows pieces | done | `hex_platform::windows::{display, gamepad, toast, elevation, streaming}`; hex-app keeps only the report bytes (`haptics/report.rs`, `haptics/bus.rs`), the apps.json writer (`vibepollo.rs`) and the consent dialog (`webview_block.rs`); `ProvidedByApp` deleted |
| 10 `platform_capabilities` | done | command + `ui/mock.js`, UI hides by capability |
| 11 Linux / macOS libraries | done | Heroic Epic / GOG merge into Epic / GOG (`hex-sources/src/heroic.rs`); Heroic Amazon / sideload are `Source::Heroic` and Lutris is `Source::Lutris` (`hex-sources/src/external.rs`; Lutris Steam-runner entries stay with the Steam source) |
| 12 Sunshine host | done | `vibepollo.rs` writes `apps.json` at the host's path |
| 13 WebView per OS | done | `heximg://localhost/` and `hexaddon://localhost/` chosen from the page protocol (`ui/api.js`, `ui/js/addons.js`; CSP already allowed both schemes); the WebView2 repair / download ladder is `cfg!(windows)` (`main.rs`); macOS 14+ per-store profile (`accounts.rs`, `profile_identifier`) |
| 14 Steam account switch | done | `steamswitch.rs` over `registry.vdf` |
| 15 extras | done except Playnite note | Real-ESRGAN per OS with pinned hashes (`hex-store/src/components.rs`); Vulkan probe per OS (`setup.rs`); font stack (`ui/css/base.css`); macOS overlay title bar (`main.rs`, `ui/js/parts/winctl.js`); Playnite import is Windows-only |
| 16 packaging live | partial | CI `bundle` job builds AppImage / deb / rpm and an unsigned dmg; `release.yml` ships signed + notarized dmg with the APPLE_* secrets, an unsigned dmg without them; Linux release needs the repository variable `BUILD_LINUX=true` |
---

## 4. Support matrix

Legend:
- ✓ works today (Windows) / implemented in hex-platform (Linux, macOS)
- ◐ partial or with a note
- P2 planned in phase 2
- — not available (hidden in the UI)

### 4.1 Stores and libraries
| Store | Windows | Linux desktop | Steam Deck (SteamOS) | macOS |
|---|---|---|---|---|
| Steam | ✓ registry | ✓ native / Flatpak / Snap roots; library via hex-sources P2. Proton games are normal Steam games | ✓ `~/.local/share/Steam` | ✓ `~/Library/Application Support/Steam`; library P2 |
| Epic | ✓ | via **Heroic** ✓ (legendary `installed.json`) | via Heroic ✓ | Epic Games Launcher ✓ located (manifests = Windows format, library P2), and Heroic ✓ |
| GOG | ✓ | via **Heroic** ✓ (gogdl) | via Heroic ✓ | GOG Galaxy ◐ located (its library is SQLite: P2), and Heroic ✓ |
| Amazon | — | via Heroic ✓ (nile) | via Heroic ✓ | via Heroic ✓ |
| Lutris (Wine / native / emulators) | — | ✓ `lutris --list-games --json`, YAML fallback | ✓ (Desktop Mode) | — |
| Battle.net | ✓ | via Lutris (Wine) | — | ◐ located (`/Applications/Battle.net.app`, `/Users/Shared/Battle.net`) |
| EA app | ✓ | via Lutris (Wine) | — | — (no Mac client) |
| Ubisoft Connect | ✓ | via Lutris (Wine) | — | — (no Mac client) |
| Riot | ✓ | — (Vanguard does not run on Linux) | — | — (not planned) |
| Hydra | ✓ | P2 (Hydra ships a Linux build) | P2 | — |
| Playnite import | ✓ | — | — | — |
| Xbox (friends sign-in) | ✓ web | ✓ web | ✓ web | ✓ web |

### 4.2 Features
| Feature | Windows | Linux | Steam Deck | macOS |
|---|---|---|---|---|
| Store sign-ins (secrets) | DPAPI ✓ | Secret Service ✓ (GNOME Keyring, KWallet 6, KeePassXC) | ◐ KWallet in Desktop Mode; Game Mode may have no unlocked wallet → sign-in asks again | Keychain ✓ |
| Launch / install / open launcher (URIs) | ✓ rundll32 | ✓ `xdg-open` | ✓ | ✓ `open` |
| Run tracking, quit game | ✓ | ✓ `/proc` (+ Wine/Proton exe), SIGTERM/SIGKILL | ✓ | ✓ `ps`, signals |
| Per-game HDR / resolution | ✓ | — (no common API; X11/KDE/gamescope each different) | — (gamescope handles it per game) | — (no public HDR switch) |
| Haptics, DualSense / DS4 | ✓ HID | ✓ `/dev/hidraw` (needs Steam's udev rules) | ◐ external pads only; built-in controls go through Steam Input | ✓ hidapi (IOKit) |
| Haptics, Xbox pads | ✓ XInput | — (evdev force feedback: later) → Gamepad API fallback | — | — (GameController framework: later) |
| Notifications | ✓ PowerShell toast | ✓ `notify-send` | ◐ Desktop Mode only | ◐ `osascript` (shown as Script Editor until `tauri-plugin-notification`) |
| Tray / start minimised | ✓ | ◐ needs libayatana-appindicator; GNOME needs the AppIndicator extension | — in Game Mode | ✓ menu bar |
| Start with the system | ✓ Run key | ✓ `~/.config/autostart/hex-launcher.desktop` | ◐ Desktop Mode | ✓ LaunchAgent `local.hex.launcher` |
| Moonlight host entry | ✓ Vibepollo / Apollo / Sunshine | ✓ Sunshine (native / AppImage / Flatpak) | ◐ Sunshine if installed | ✓ Sunshine |
| Admin prompt | ✓ UAC (Vibepollo in Program Files, WebView2 IFEO fix) | ◐ pkexec (nothing needs it) | — | — (not needed) |
| WebView runtime repair | ✓ WebView2 ladder | — (WebKitGTK from the distro / AppImage) | — | — (WKWebView is part of macOS) |
| AI upscaler (Real-ESRGAN, Vulkan) | ✓ | P2 (Ubuntu build exists) | P2 | P2 (macOS build exists, MoltenVK) |
| Updater | ✓ NSIS passive | ✓ AppImage (deb/rpm: package manager) | ✓ AppImage | ✓ `.app.tar.gz` |
| Trailers (HLS/mp4 in the WebView) | ✓ WebView2 | ◐ GStreamer plugins (bundled in the AppImage via `bundleMediaFramework`) | ◐ same | ✓ WKWebView |

**Steam Deck notes:**
- Game Mode runs Hex under gamescope. Add it with "Add a Non-Steam Game" and open it in big-screen mode.
- Hex sees the Deck's controls as Steam Input's virtual pad, so it uses the Gamepad API for rumble.
- AppImage works in Desktop Mode. A Flathub package is the natural follow-up (not part of this phase).

### 4.3 How the UI hides what is missing
At start the UI asks `get_platform_capabilities` (phase 2, step 10) and keeps the answer.
Anything that is not usable is **not rendered**. No disabled rows, no "not supported" walls (keeps the calm UI rule).

| Capability or condition | What happens in the UI |
|---|---|
| `displayControl` unsupported | the "Экран" section of "Управление игрой" and `menu.display` disappear |
| `gamepad` unsupported | Settings > Геймпад keeps "Вибрация" only when the browser Gamepad API has `vibrationActuator`; the light-bar options hide |
| `notifier` unsupported | the "Уведомления системы" toggle hides (the notification centre stays) |
| `tray` partial | shown with its note in Settings; unsupported → the tray and start-minimised toggles hide |
| `streamingHost` not found or unsupported | the Moonlight section hides; the label is the product name (Vibepollo / Sunshine) |
| Windows-only items | Playnite import, WebView2 repair and the Kaspersky help are gated on `os == "windows"` |
| Texts | i18n keys that say "Windows" get per-OS variants (`set.w.autostart`, `set.lang.auto`, `acc.privacy`, `set.n.toast`) |

---

## 5. Packaging and updates

**Tauri config overlays.** Tauri merges `tauri.<platform>.conf.json` over `tauri.conf.json` automatically (RFC 7396 merge patch: `null` removes a key).

| Overlay | Targets | Icon | Other settings |
|---|---|---|---|
| `tauri.linux.conf.json` | AppImage (GStreamer bundled for trailers), deb (`section: games`, WebKitGTK 4.1 + appindicator deps), rpm | PNG icons | drops the Playnite PowerShell resource |
| `tauri.macos.conf.json` | `app` + `dmg` | the bundler builds `.icns` from `icon.png` (`cargo tauri icon` can make a proper one) | macOS 11+, hardened runtime, dmg layout |

Signing and notarization come from the `APPLE_*` environment variables in CI. No identity is written in the config.

**Updater `latest.json`.** One file for all platforms; the app picks its key.
- The Windows script (`tools/release.ps1`) keeps writing `windows-x86_64`.
- The CI `publish` job downloads that file from the release and adds the other platforms.

```json
{
  "version": "0.3.0",
  "notes": "...",
  "pub_date": "2026-12-12T12:00:00Z",
  "platforms": {
    "windows-x86_64":   { "signature": "<.sig of HexLauncher-Setup-0.3.0.exe>",            "url": ".../v0.3.0/HexLauncher-Setup-0.3.0.exe" },
    "darwin-aarch64":   { "signature": "<.sig of the .app.tar.gz>",                         "url": ".../v0.3.0/HexLauncher-0.3.0-darwin-aarch64.app.tar.gz" },
    "darwin-x86_64":    { "signature": "...",                                               "url": ".../v0.3.0/HexLauncher-0.3.0-darwin-x86_64.app.tar.gz" },
    "linux-x86_64":     { "signature": "<.sig of the AppImage>",                            "url": ".../v0.3.0/HexLauncher-0.3.0-x86_64.AppImage" },
    "linux-x86_64-deb": { "signature": "...",                                               "url": ".../v0.3.0/HexLauncher-0.3.0-amd64.deb" },
    "linux-x86_64-rpm": { "signature": "...",                                               "url": ".../v0.3.0/HexLauncher-0.3.0-x86_64.rpm" }
  }
}
```
The deb/rpm entries are only added when the bundler produced a `.sig` for them.
The same updater key signs every platform (`TAURI_SIGNING_PRIVATE_KEY`).

**CI** (`.github/workflows/build-matrix.yml`):
- `test` runs on windows-latest, ubuntu-22.04, ubuntu-24.04 and macos-latest:
  - hex-platform tests + clippy `-D warnings`;
  - library tests (non-blocking off Windows until step 2);
  - the whole workspace on Windows;
  - `check --workspace` off Windows (non-blocking until step 1).
- `bundle` (manual) builds unsigned bundles.
- `release` (manual, needs an existing tag):
  - builds signed and notarized macOS (arm64 + x64) and signed Linux bundles;
  - `publish` attaches them and merges `latest.json`.
- The jobs that use secrets run in the `release` environment. Add required reviewers to it in the repo settings.
- Nothing runs on tag push, so the Windows release flow is untouched.

**Secrets** (set by the owner with `tools/macos-secrets.sh` on his Mac):
- `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_TEAM_ID`;
- notarization: `APPLE_API_KEY`, `APPLE_API_ISSUER`, `APPLE_API_KEY_P8` (App Store Connect API key, used when set), or `APPLE_ID` + `APPLE_PASSWORD` (app-specific);
- `TAURI_SIGNING_PRIVATE_KEY`, plus `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` if the key has one.
- What the script does:
  - exports only the chosen Developer ID identity;
  - asks for every value at a prompt;
  - passes values to `gh` on stdin;
  - wipes its temporary folder on exit.

---

## 6. Verification (phase 1)

| Where | Command | Result |
|---|---|---|
| Windows 11 (x86_64-pc-windows-msvc) | `cargo test -p hex-platform` / `cargo clippy -p hex-platform --all-targets` | 37 passed / clean |
| Windows → Linux cross check | `cargo clippy --target x86_64-unknown-linux-gnu -p hex-platform --all-targets` | clean (keyring over zbus needs no C toolchain) |
| Windows → macOS cross check | `cargo check --target aarch64-apple-darwin -p hex-platform --all-targets --no-default-features` | clean (hidapi needs Xcode, so `hid` is off here) |
| MacBook (Apple Silicon, macOS 27.2) | `cargo test -p hex-platform` (default `hid` on) and `--no-default-features`; clippy | 38 passed / clean |
| MacBook | `cargo check --workspace` | all libraries build; hex-app fails with exactly the 6 errors of section 1.2 |
| MacBook | library tests | hex-core, hex-shop pass; 13 Windows-path failures (section 1.2) |

Real Linux runs (Secret Service, hidraw, `/proc`, `notify-send`) happen in CI on ubuntu-22.04 / 24.04.
