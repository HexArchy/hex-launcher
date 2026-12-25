# Platform layer: Windows, Linux (incl. Steam Deck), macOS

Everything OS-specific goes through `crates/hex-platform`. Windows is the main target; `ci.yml` has jobs that test and bundle on Linux and macOS
(`test (<os>)`, `bundle (linux|macos-arm64)`). Hex has never run on a real Linux computer or Steam Deck. On a Mac with Apple Silicon its tests pass and its window was opened
and its screens compared with those in Edge; the look of the disk image, a signed build, Intel, sound, a pad and full screen were not checked.

- Crate: `crates/hex-platform` (capability traits in `caps.rs`, the `Platform` facade, adapters `windows` / `linux` / `macos`, store locators in `stores/`)
- Packaging overlays: `crates/hex-app/tauri.linux.conf.json`, `crates/hex-app/tauri.macos.conf.json` (Tauri merges them on that OS)
- CI: `.github/workflows/ci.yml` (checks and unsigned bundles), `build-matrix.yml` (manual unsigned bundles), `release.yml` (tags)
- macOS signing secrets: `tools/macos-secrets.sh` (the owner runs it on their Mac)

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
  (open URI or folder, reveal, spawn, process list, polite close, kill), `DisplayControl` (`places`: which name stands where, for Windows and X11; elsewhere Hex shows the displays by number and size), `GamepadIo` (find pads, write output reports; `present`: which pads are there now, without opening one; the report
  bytes stay in `hex-app/src/haptics/report.rs`), `Notifier`, `Autostart`, `Elevation`, `SystemInfo`, `StoreLocator`, `StreamingHost`
  (Vibepollo / Apollo / Sunshine `apps.json`), `StreamClient` (`moonlight.rs`: where Moonlight is and which PCs it is paired with), `CloudPlay` (`geforcenow.rs`: is NVIDIA's app here, and the user's own shortcuts to games in it), `BluetoothPage` (`bluetooth.rs`: opens the system's page, pairs nothing), `AudioControl`, `PowerControl` and `SystemStatus` (`couch.rs`, the system menu),
  `ClientWindows` (`clientwin.rs`: see and raise the windows of store clients, their installers and, for "Back to game", of a running game; put the chat of a store beside a running game and back, Windows only: elsewhere `place_beside` leaves it where it is; `Partial` = "minimised" is not exact, only new windows count), `UserFolders` (`folders.rs`: Documents, Saved Games, where recordings go),
  `PadReader` (`padread.rs`: buttons and sticks while another program is in front) and `PointerControl` (`pointer.rs`: pointer, click, wheel, Escape, on-screen keyboard; it sends what it is told, `hex-app/src/padmouse` decides when),
  `CloudFolders` (`clouds.rs`: folders a cloud program keeps, and files that are not on this disk yet), `Dialogs` and `Clipboard` (`desk.rs`), `LanInfo` (`lan.rs`: own addresses on Ethernet and Wi-Fi, private or public; `Partial` = the system does not say which), `KeepAwake` (`awake.rs`: no sleep by itself while a hold lives; how long nobody touched the computer), `Shortcuts` (`shortcut.rs`: a file on the desktop that starts one game through Hex), `VendorSetups` (`setups.rs`: who signed the setup of a launcher, and its window; [launchers.md](launchers.md)), `FrameSource` (`frames.rs`: the moments a running game shows its frames, told by the system; its reader lives in the helper `hex-play`), `OverlaySurface` (`surface.rs`: a picture of Hex over a running game, drawn from a plain list into memory and shown in a window that takes no click; the keys that call it; the helper `hex-play` uses it), `SteamClient` (`steam/`: is Steam running, which game, shut down, start, automatic login, where it looks for versions of Proton).
  The tray is Tauri's own and is reported only as a support level.
- **Typed "not here".** Every trait except `SteamClient` has `support() -> Support { Full | Partial(note) | Unsupported(Reason) }`; calls return
  `PlatformError::Unsupported { capability, reason }` with `Reason` = `NotOnThisOs`, `NotImplemented` or `MissingDependency`.
  `Platform::capabilities()` serialises to camelCase JSON for the UI. The command `platform_capabilities` returns `{os, capabilities: [{capability, support: {level, note?}}], features}`; `features` are the yes / no answers
  of the app: `display haptics notifications tray streaming phone mcp playnite webviewRepair windowsGames accounts steamSwitch padWatch dialogs windowed bluetooth shortcuts frames ingame`.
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
  - Linux: `$XDG_DATA_HOME/hex-launcher`.
  - macOS: `~/Library/Application Support/Hex Launcher`.
  - Caches and logs lie in the same folder on every system.

## Support matrix

✓ implemented, ◐ partial or with a note, — not available. For Linux, Steam Deck and macOS a mark says what the code does, not that it was seen working: see the two "what is confirmed" sections.

What `support()` answers (Windows: `Full` for all of them):

| Capability | Linux | macOS |
|---|---|---|
| `secretStore` | Partial: needs a Secret Service | Full |
| `displayControl` | Partial: X11 with `xrandr` (no HDR), Plasma under Wayland with `kscreen-doctor`, GNOME under Wayland over D-Bus; else Unsupported (`NotImplemented`: Game Mode, other compositors; `MissingDependency`) | Unsupported (`NotOnThisOs`) |
| `gamepad` | Partial: Sony pads, needs udev access | Partial: Sony pads |
| `notifier` | Full with `notify-send`; else, and in Game Mode, `MissingDependency` | Partial: shown as Script Editor |
| `elevation` | Partial with `pkexec`, else `MissingDependency`; nothing in Hex needs root | Unsupported (`NotImplemented`) |
| `audio` | Full with `pactl`, Partial with only `wpctl` (volume), else `MissingDependency` | Full; the output through Core Audio |
| `power` | Full with logind | Partial: asks for Automation |
| `dialogs` | Full with a portal or its programs, else `MissingDependency` | Full |
| `clipboard` | Partial with `wl-copy` (Wayland) or `xclip` (X11): a picture as PNG, other files as their address; else, and in Game Mode, `MissingDependency` | Full |
| `trash` | Partial with `gio`, else `MissingDependency`; never tried on a real one | Full; never tried on a real one |
| `hdrPictures` (HDR screenshots) | Unsupported (`NotOnThisOs`) | Full: HEIF of macOS 26 through ImageIO; it has no reader for JPEG XR |
| `clientWindows` | Full on X11 (Partial when the window manager lists no windows), Unsupported elsewhere | Partial: the whole app |
| `padReader` | Full: `/dev/input/js*` | Full: GameController, also in the background while a session is open |
| `pointer` | Full on X11 (XTEST), Unsupported on Wayland and in Game Mode; the keyboard is `onboard` or `florence` when installed | Partial: needs the Accessibility permission; Keyboard Viewer |
| `tray` | Partial; Unsupported in Game Mode | Full |
| `streamingHost`, `userFolders`, `cloudFolders` | Full | Full |
| `vendorSetups` | Unsupported (`NotOnThisOs`): Hex opens the page of the distribution's or Flathub's program | Full: disk images, `codesign` and `spctl`; both images were checked on a Mac, neither was opened in Finder ([launchers.md](launchers.md#macos)) |
| `overlay` | Unsupported (`NotImplemented`): gamescope has a place for it (`GAMESCOPE_EXTERNAL_OVERLAY`), Wayland `layer-shell`; not built | Unsupported (`NotImplemented`): a panel above full screen; not built |
| `frames` | Unsupported (`NotImplemented`): MangoHud would have to be loaded into the game | Unsupported (`NotOnThisOs`): Metal tells nobody but the game's own picture |
| `bluetoothPage` | Full with the settings of GNOME, Plasma, COSMIC or Budgie, or with `blueman-manager` or `blueberry`, else `MissingDependency`; Unsupported in Game Mode | Full: System Settings |
| `streamClient` | Full: PATH, Flatpak, Snap; `Moonlight.conf` | Full: `/Applications`; the preferences file |

### Stores and libraries

| Store | Windows | Linux desktop | Steam Deck (SteamOS) | macOS |
|---|---|---|---|---|
| Steam | ✓ registry | ✓ native / Flatpak / Snap roots; Proton games are normal Steam games | ✓ `~/.local/share/Steam` | ✓ `~/Library/Application Support/Steam` |
| Epic | ✓ | via Heroic ✓ (legendary `installed.json`) | via Heroic ✓ | ✓ Epic Games Launcher manifests, and Heroic: Mac versions through its tool legendary without a window (`legendary.rs`), Windows games in its dialog, its queue and install log give the progress |
| GOG | ✓ | via Heroic ✓ (gogdl) | via Heroic ✓ | via Heroic ✓, installs and progress as for Epic (GOG Galaxy's own database is read only for play time) |
| Amazon | ✓ | via Heroic ✓ (nile) | via Heroic ✓ | via Heroic ✓ |
| Lutris (Wine / native / emulators) | — | ✓ `lutris --list-games --json`, YAML fallback | ✓ (Desktop Mode) | — |
| Emulators and ES-DE (their own lists and folders) | ✓ installed, portable by shortcut or from a folder | ✓ native / Flatpak / AppImage, never tried with a real one | ✓ EmuDeck folders, never tried on a Deck | ◐ `.app`, never tried on a Mac |
| Battle.net | ✓ | via Lutris (Wine) | via Lutris | ◐ games from the client's `product.db`, started through the client; never tried on a Mac |
| EA app, Ubisoft Connect, Rockstar | ✓ | via Lutris (Wine) | via Lutris | — |
| VK Play, Wargaming, Lesta, HoYoPlay, Humble App, IndieGala, Game Jolt, Legacy Games | ✓ from published formats; never tried with a real client | — | — | — |
| Prism Launcher, MultiMC instances | ✓ never tried with a real one | ✓ native / Flatpak; never tried on a real one | ◐ same | ◐ same |
| Roblox | ✓ its own link handler, Bloxstrap, Fishstrap | ◐ Sober (Flatpak); never tried | ◐ same | ◐ `Roblox.app`; never tried |
| Xbox app, PC Game Pass, Microsoft Store games | ✓ | — | — | — |
| itch.io app | ✓ `butler.db` | ✓ native / Flatpak | ✓ (Desktop Mode) | ✓ |
| itch.io without the app (sign-in, installs through butler) | ✓ | ✓ x86_64, aarch64 | ✓ | ✓ Intel, Apple Silicon |
| Riot | ✓ | — (Vanguard does not run on Linux) | — | ◐ League of Legends: the files of `/Users/Shared/Riot Games`, started through the client; never tried with a real one |
| Hydra | ✓ | ◐ the library below `~/.config` is read, games start through Hydra's own link (`hydralauncher://run`), which knows their Wine or Proton; never tried on a real one | ◐ same | — (Hydra publishes no macOS version; a self-built one is read like on Linux) |
| Playnite import | ✓ | — | — | — |
| CrossOver / Whisky bottles | — | — | — | ✓ |
| Minecraft launchers | ✓ | ✓ | ✓ | ✓ |
| Xbox (friends sign-in) | ✓ web | ✓ web | ✓ web | ✓ web |

### Features

| Feature | Windows | Linux | Steam Deck | macOS |
|---|---|---|---|---|
| Web session of a store after signing out | ✓ the store's own WebView2 folder is deleted | ✓ the store's own WebKitGTK folder is deleted | ✓ same | ✓ macOS 14+: a data store per shop, removed by its id; macOS 11 to 13 has one for all, there the cookies of the store's own sites go (`webprofile.rs`, compiled only) |
| Store sign-ins (secrets) | DPAPI ✓ | ◐ needs a Secret Service (GNOME Keyring, KWallet 6, KeePassXC) | ◐ KWallet in Desktop Mode; Game Mode may have no unlocked wallet, then sign-in asks again | Keychain ✓ |
| Launch / install / open launcher (URIs) | ✓ registered handler | ✓ `xdg-open`; a link no program takes is an error at once, not a start that never comes (web pages are not waited for) | ✓ | ✓ `open`, same; a link that asks a client for work goes with `-g`, so the client does not take the screen from Hex (`stays_behind`) |
| Run tracking, quit game | ✓ | ✓ `/proc` (+ Wine/Proton exe), SIGTERM/SIGKILL | ✓ | ✓ `ps`, signals |
| Drives and free space (`SystemInfo::drives`), idle-priority folder measuring | ✓ volume API, background thread mode | ✓ mountinfo + `statvfs`, `ioprio` idle | ✓ | ✓ `/Volumes` + `statvfs`, background QoS |
| "Will it run here": processor, memory, cards, own video memory (`SystemInfo::hardware`) | ✓ connected display devices (SetupAPI) and their driver keys | ◐ `/proc`, `/sys`, `pci.ids`, checked against the documentation and the full `pci.ids`, not on a real machine; an integrated AMD chip has no name of its own there | ◐ Valve's rating counts instead | ◐ `sysctl`, `system_profiler` |
| Screen of a game: display, resolution, refresh rate | ✓ DisplayConfig, `ChangeDisplaySettingsEx` | ◐ X11 `xrandr`; Wayland: Plasma `kscreen-doctor`, GNOME Mutter; all three untested on a real desktop. — other compositors | — Game Mode: Steam sets it per game and gamescope has no documented way in; ◐ Desktop Mode as Plasma | — `CGDisplaySetDisplayMode` exists; that a scaled (HiDPI) mode comes back exactly is unproven |
| Screen of a game: HDR | ✓ DisplayConfig | ◐ Plasma 6 (with wide colours, as its own settings do) and GNOME versions that report colour modes, untested; — X11 has none | — Game Mode | — no public switch |
| Sound output of a game | ✓ undocumented `IPolicyConfig`, as in the system menu: Windows has no documented way | ✓ `pactl` | ◐ same, untested | ✓ Core Audio (`kAudioHardwarePropertyDefaultOutputDevice`), compiled only |
| Power of a game | ✓ power plans (`powrprof`); the "power mode" slider has no documented API; many laptops have one plan only, then no row | ◐ `powerprofilesctl`, untested | ◐ same, if installed | — `pmset` needs an administrator |
| A stream from this PC is seen (screen and sound are left alone) | ✓ UDP port of Sunshine, Apollo, Vibepollo; remote desktop | ◐ `/proc/net/udp`, untested | ◐ same | ◐ `netstat`, untested |
| Variable refresh rate | never touched | never touched | never touched | never touched |
| Haptics, DualSense / DS4 | ✓ HID | ◐ `/dev/hidraw` (needs Steam's udev rules) | ◐ external pads only; built-in controls go through Steam Input | ✓ hidapi (IOKit) |
| Haptics, Xbox pads | ✓ XInput | Gamepad API fallback | — | — |
| Big screen when a controller connects | ✓ XInput; DualSense, DualShock 4 and Switch Pro by the list of HID devices | ✓ `/dev/input/js*` | — Game Mode | — |
| Store windows brought forward, return to Hex | ✓ | ◐ X11 only, not on Wayland | — Game Mode | ◐ the whole app comes forward; a window its program never showed or has closed is told apart by its Spaces (`CGSCopySpacesForWindows`, not documented, looked up at run time) |
| The pad as a mouse in a store's window | ✓ `SendInput`, touch keyboard; not in windows with administrator rights. XInput pads, DualSense, DualShock 4, Switch Pro | ◐ X11 only | — Game Mode (Steam Input does it) | ◐ after the Accessibility permission |
| Gallery: where captures are looked for (`UserFolders::captures`) | ✓ Steam, Game Bar, NVIDIA, AMD, GOG, Ubisoft, Medal, OBS, emulators, `Pictures\Screenshots` | ◐ Steam, emulators, `Pictures/Screenshots` | ◐ same | ◐ Steam, emulators, the folder set for screenshots unless it is one macOS asks about (Desktop, Documents, Downloads) |
| Gallery: delete into the bin | ✓ never for good: what the bin does not take stays | ◐ `gio trash` | ◐ same | ◐ |
| Gallery: HDR screenshots without an ordinary twin | ✓ JPEG XR, tone-mapped by Windows' own decoder | — said so in the picture's place | — | ✓ HEIF, brought down by ImageIO |
| Gallery: copy a picture to the clipboard | ✓ | ✓ with `wl-clipboard` or `xclip` installed; without them the menu does not offer it | ✓ same (Desktop Mode) | ✓ |
| MCP server for AI assistants | ✓ | — | — | — |
| Notifications | ✓ under Hex's own name, a click opens the note (without the installer's shortcut: PowerShell toast, no click) | ✓ `notify-send` | ◐ Desktop Mode only | ◐ `osascript` (shown as Script Editor) |
| Tray / start minimised | ✓ | ◐ needs libayatana-appindicator; GNOME needs the AppIndicator extension | — in Game Mode | ✓ menu bar |
| Library sync and backups through a cloud folder | ✓ OneDrive first; iCloud for Windows, Dropbox, Google Drive, Nextcloud, Syncthing | ✓ Nextcloud / ownCloud, Syncthing, Dropbox, OneDrive client, mounted drives; no cloud of the system's own | ◐ same, set up in Desktop Mode | ✓ iCloud Drive first; the others in `~/Library/CloudStorage` |
| Saves go on on another PC | ✓ | ✓ native builds among Linux PCs; the Windows build under Proton or Wine to and from Windows | ✓ | ✓ native builds among Macs; bottles to and from Windows |
| Save copies: where games write | ✓ redirected folders from the system | ✓ XDG folders and every Wine / Proton prefix of the game (Steam, Heroic, Lutris), home of a Flatpak or Snap Steam | ✓ | ✓ `~/Library`, bottles |
| Mods of a game: found / started with a choice | ✓ all managers and loaders / ✓ | ✓ Workshop, loaders in the game's folder, r2modman, Prism, MultiMC / ◐ REDmod, Prism, MultiMC (Doorstop and MO2 need settings of Wine that Hex cannot see) | ◐ same, untested | ◐ Workshop, SMAPI, r2modman, Prism, MultiMC / Prism, MultiMC; untested |
| Message box before the window exists (start-up failure, update question) | ✓ | ✓ zenity / kdialog, else a notification (text only) | ◐ texts only: a gamepad cannot answer the box, so the update question waits for Desktop Mode | ✓ system alert |
| Folder and file dialogs | ✓ | ✓ portal, else a list in the page | ✓ list in the page (Game Mode) | ✓ |
| Start with the system | ✓ Run key | ✓ `~/.config/autostart/hex-launcher.desktop` | ◐ Desktop Mode | ✓ LaunchAgent `local.hex.launcher` |
| Playing from another PC (Moonlight) | ✓ registry | ✓ `Moonlight.conf`, also Flatpak and Snap | ✓ Flatpak | ✓ preferences file |
| Moonlight host entry (`apps.json`) | ✓ Vibepollo / Apollo / Sunshine | ✓ Sunshine (native / AppImage / Flatpak) | ◐ Sunshine if installed | ✓ Sunshine |
| System menu: volume, output | ✓ Core Audio (output switch: the undocumented `IPolicyConfig`) | ✓ `pactl` | ◐ same, untested | ◐ volume `osascript`, output Core Audio (compiled only) |
| System menu: sleep, restart, shut down | ✓ (Modern Standby PCs: screen off) | ✓ logind, only what needs no password | ◐ same, untested | ◐ `pmset`, System Events (asks for Automation) |
| System menu: batteries, network | ✓ XInput levels, DualSense / DS4 percent | ✓ `/sys`, `/proc` | ◐ same, untested | ✓ `pmset`, GameController |
| News that the network went or is back | ✓ `NotifyRouteChange2` | ◐ netlink, compiled only | ◐ same, untested | ◐ `notify(3)`, compiled only |
| Admin prompt | ✓ UAC (Vibepollo in Program Files, WebView2 IFEO fix) | not needed | — | not needed |
| WebView runtime repair | ✓ WebView2 ladder | — (WebKitGTK from the distro / AppImage) | — | — (WKWebView is part of macOS) |
| AI upscaler (Real-ESRGAN, Vulkan) | ✓ | ✓ | ✓ | ✓ (MoltenVK) |
| Updater | ✓ NSIS passive, behind the picture of `hex-setup` | ✓ AppImage; ◐ deb and rpm: only their own kind of package, installed after the system's password question, never tried | ✓ AppImage | ✓ `.app.tar.gz`; not from the disk image or a translocated copy |
| Trailers (HLS/mp4 in the WebView) | ✓ WebView2 | ◐ GStreamer plugins (bundled in the AppImage) | ◐ same | ✓ WKWebView |

**Steam Deck:** Game Mode runs Hex under gamescope; add it with "Add a Non-Steam Game" and open it in big-screen mode. Hex sees the Deck's controls as
Steam Input's virtual pad, so rumble goes through the Gamepad API. The AppImage works in Desktop Mode.

### macOS: what is confirmed and what is only read in code

Checked on a real Mac (macOS 27.2, Apple Silicon): clippy, all workspace tests, a release bundle without an Apple identity, every route of the
interface in WKWebView (`docs/testing.md`, "The engine of macOS"), and the app itself off-screen with empty data: the opening of the first start, the
scan of Steam and CrossOver, Home, a clean exit. Nothing in the third column has been seen running yet.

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
| Gallery | Steam, emulators and the folder set for screenshots; files iCloud took off the disk are skipped | copying through the clipboard, video in WKWebView (mp4 and mov play; webm depends on the macOS version) |
| Folder of games | `.app` bundles, ticked only when the app calls itself a game | |
| Open and folder panels | compiles (`macos_desk.rs`: `NSOpenPanel` in Hex's own process) | the panel itself |
| "Will it run here" | parser of `system_profiler` (sample texts) | the call itself, an external card (compiled for macOS from Windows only) |
| System menu, sound of a game | `pmset`, `networksetup` parsing | volume, sleep, restart and shut down (Automation question on first use); listing and switching the sound output |
| Text size, contrast | `FontSizeCategory` parser | the value of a changed setting; `prefers-contrast` in WKWebView |
| Read the screen aloud | compiles (`defaults read com.apple.universalaccess` for VoiceOver) | whether that key may be read; the voices of WKWebView |
| Keys, trackpad, full screen | step counter for wheel and trackpad (Node) | ⌘ shortcuts against the menu bar, the menu bar itself (`menubar.rs`), green button |
| Stay awake for downloads | compiles (IOKit assertion `PreventUserIdleSystemSleep`, `CGEventSource` for the idle time) | all of it; `pmset -g assertions` shows the hold |
| Shortcut on the desktop | the bundle: `Info.plist`, script, `icns` | Gatekeeper with a bundle made on the same Mac, the desktop permission |
| Permission texts, `ru.lproj` | `plutil -lint`, present in the bundle | how the questions look |

Keys on a Mac: ⌘F or ⌘K search, ⌘, settings (⌃, the menu), ⌘← ⌘→ Games and Store, ⌘⏎ menu of the selected game, ⌥⌘F filters, ⇧⌘M system menu, ⌃⌘F full screen,
⌘Z undo. The Windows keys work too. A shortcut goes by the letter on the key, in a layout without Latin letters by its place (`js/keyname.js`).
The menu bar is Hex's own, in the language of the interface (`menubar.rs`); without its Edit menu ⌘C and ⌘V would do nothing in a text field, and its Quit is that of the page.

Hex started from the disk image, or run by macOS from a hidden copy because it was never moved (App Translocation), says once per start that it belongs into Applications; it makes no
autostart entry and takes no update there (`host.rs::in_passing`). Autostart is a LaunchAgent. When the person switched it off in System Settings > Login Items,
the switch in Hex is off too (`macos_login.rs` asks `SMAppService`, macOS 13 and later) and turning it on offers to open that page. The first window fills the screen where the usual size does not fit (`winstate.rs`): a MacBook Air has 1440x900 points. The bundle says `GCDisableInferringGameMetadata`, because Hex uses controllers without being a game; after a build `plutil -p "Hex Launcher.app/Contents/Info.plist"` must show it beside `GCSupportsGameMode`. Strings for macOS are in the block `mac` of `ui/js/i18n.js`, which also renames "PC" and the key names in every other string.

**Without a Mac**, `tools/mac-check.sh <out>` runs clippy for `aarch64-apple-darwin` over every crate and test from Windows or Linux, with zig in the place of Apple's compiler. It links and
runs nothing: tests, bundles, signing and everything on a screen still need a Mac.

### Linux: what is confirmed and what is only read in code

Checked from Windows only: clippy for `x86_64-unknown-linux-gnu` compiles every crate and every test for Linux, and the OS-neutral rules run as
tests on Windows. That does not prove linking, the versions of system libraries, tests that need Linux, the bundles, or anything on a screen.
`tools/linux-check.sh` is meant to do those in throw-away containers (clippy, tests, bundles, a start under a virtual display with pictures); it has not been run yet.

| Feature | Rule tested (on Windows) or compiled for Linux | Read in code or documentation, not seen running |
|---|---|---|
| Steam: which one, state, close, start | choice between native, Flatpak and Snap; command line of each; parsers of `/proc` | `steam -shutdown`, `-silent`; a real game running |
| Downloads: other libraries, moving a game | links and the Proton prefix go along or the move is refused; nothing that closes Steam in Game Mode | a move onto an SD card; exFAT has no links, so a Proton game stays where it is |
| "Will it run here" | parsers of `/proc/cpuinfo`, `/sys/class/drm` and `pci.ids` (sample trees) | names of real cards, two cards in a laptop |
| Drives | `mountinfo` parser: network, rclone, read-only and image mounts | names on the screen |
| Save copies | folder rules, prefix of Steam, Heroic (a game's own setting) and Lutris, home of a sandboxed Steam | a copy and a restore with a real game |
| Gallery | Steam, emulators, `Pictures/Screenshots` | GStreamer codecs |
| Text size, contrast, folder dialog | compiles (desktop portal over D-Bus) | all of it; whether WebKitGTK already applies GNOME's text size |
| Read the screen aloud | compiles (`org.a11y.Status` for Orca, `spd-say` as the voice where WebKitGTK has none) | all of it |
| No dialog on this system | list of folders in the page, tried with keys against the mock at 1280x800 | with the Deck's own controls |
| Tray | compiles (`StatusNotifierWatcher` is asked; hidden without one) | GNOME with and without the extension |
| System menu | `pactl` and `wpctl` parsers | sound, logind |
| Stay awake for downloads | compiles (logind `Inhibit("idle")` plus GNOME's session manager or `org.freedesktop.PowerManagement`; idle time from X11 or Mutter, unknown on other Wayland desktops) | all of it; `systemd-inhibit --list` shows the hold |
| Shortcut on the desktop | the `.desktop` file, its quoting, whose file may be replaced | GNOME (needs its desktop extension), KDE's question at the first start |
| Displays under Wayland | what is read (made-up desks after the serializer of libkscreen and Mutter's interface description), the arrangement after a change and the way back, the words for `kscreen-doctor` | every change: a mode, HDR, the main display on Plasma and GNOME, two displays with different scales, a display pulled out during a game |
| Windows of store clients | compiles (X11: EWMH lists, XRes for the process) | everything. Wayland and Game Mode: not available, the page asks the user to switch |
| Flatpak Heroic and Lutris | location rules | opening them, `--list-games` in the sandbox |
| Packages | names of the packages | installing them |

Without a system dialog (`dialogs` unsupported) `src/dialogs.rs` asks the page (`pick-path`), and so it does for an add-on chosen with a controller; it can list folders only while such a question is open.
Strings for Linux are in the block `linux` of `ui/js/i18n.js`.

### How the UI hides what is missing

At start the UI calls `platform_capabilities` and keeps the answer. Anything that is not usable is **not rendered**: no disabled rows, no
"not supported" walls.

| Capability or condition | What happens in the UI |
|---|---|
| `display_info` finds nothing to choose from (one display with one mode and no HDR, one output, one power plan), or the end of the game cannot be seen | the row "Screen and sound" of "Manage game" is not there; on the page each choice hides by itself |
| `gamepad` unsupported (`features.haptics`) | the vibration row in Settings > Controller hides. A pad Hex cannot drive itself (`haptic` answers `false`) still rumbles through the browser's `vibrationActuator` |
| `pointer`, `padReader` or `clientWindows` unsupported (`pad_mouse_view.usable`) | the row "Controller instead of a mouse" hides, and a store's question says that its window needs a mouse |
| `notifier` unsupported | the "System notifications" row hides (the notification centre stays) |
| `tray` unsupported, or no tray on this desktop | the tray toggle hides |
| `phone` false (no secret store) | the Phone row in Settings hides |
| `windowed` false (Steam Deck's Game Mode) | the full-screen button and F11, full screen at start, start with the system, start minimised and big screen toggles hide |
| `shortcuts` false (Game Mode) | the row "Shortcut on the desktop" of "Manage game" hides |
| `keepAwake` unsupported (Linux without logind) | nothing changes in the UI: the computer sleeps as its own settings say; the reason is in the log |
| `steamSwitch` false (Steam runs the session or started Hex) | no switching between Steam accounts |
| `frames` false | the switch "Watch how smoothly games run" and the line on a game's page are not there |
| `ingame` false | the page "Hex over games" and the row "Hex over this game" are not there |
| `bluetooth` false | "Connect a controller" in Settings hides |
| `padWatch` false | "big screen when a controller connects" hides |
| `streamingHost` not found or unsupported | the Moonlight section hides; the label is the product name (Vibepollo / Sunshine) |
| `mcp` false; `windowsGames` false | the page for AI assistants hides; "Manage game" offers another program only when it found some |
| Windows-only items | Playnite import shows when `detect_playnite.found`; WebView2 repair and its help only exist on Windows |
| Texts | i18n keys that say "Windows" have per-OS variants (`set.w.autostart`, `set.lang.auto`, `acc.privacy`, `set.n.toast`) |

## Handhelds

**Text size.** A first start with one screen that is built in and small picks the text size by itself: the smallest size at which the smallest text (28 units) is
at least 2 mm high (`sizeForPanel` in `js/scale.js`). It is saved as the ordinary setting; an existing install is never changed. The size of the panel is
`SystemInfo::panel_mm`: the EDID out of `/sys/class/drm` (Linux) or the registry key of the active screen (Windows); on macOS nothing. Screens that give an
aspect ratio instead of a size count as unknown.

| Screen | smallest text, standard | picked |
|---|---|---|
| Steam Deck 7" / OLED 7.4", 1280x800 | 1.65 / 1.74 mm | largest: 2.06 / 2.18 mm |
| ROG Ally 7", 1920x1080 | 1.69 mm | largest: 2.12 mm |
| Legion Go S 8", 1920x1200 | 1.88 mm | large: 2.11 mm |
| Legion Go 8.8", 2560x1600 | 2.07 mm | standard |

**Touch** is in `js/touch.js`, the rule in ui-rules.md, the check in `tools/touch.mjs`. gamescope may hand a finger over as the left mouse button, so in Game Mode
the mouse counts as a finger.

**Sleep.** A wait of hours stands still while the computer sleeps. `wake.rs` notices a sleep (the clock jumped by 30 s or more between two looks of the supervisor), waits
up to a minute for the network, then lets the background loops check whether they are due by the clock and tells the page (`system-woke`). Play time across a sleep is
the tracker's (`hex-store/src/launch.rs`). A store client reconnects by itself; Hex does not touch it.

**Memory cards.** The supervisor compares the mounted places (`SystemInfo::drives_key`). When they changed and stayed so for three looks, the libraries are
read again (`drives-changed`); while a game is in front or Hex is hidden, that waits. A Steam game on a card that was taken out stays in the library, marked "Drive offline".

**SteamOS: the AppImage is the right package.** The system is read-only, so deb and rpm do not apply and would be lost with the next system update. A Flatpak would
stand between Hex and what it needs: `/proc` of other programs, `hidraw`, Steam and Heroic as programs to start.
The AppImage also updates itself. Not possible to say from here: whether its bundled libraries get along with the graphics driver of SteamOS (step 2 below).

**Into Steam**, in Desktop Mode: Settings > Add-ons > "Hex in your Steam library" adds Hex with its cover, wide picture, background, logo and icon (docs/ARCHITECTURE.md, "Hex in
the Steam library"). In Game Mode the row is not there: Steam reads its list only when it starts, and there it runs the session. A Steam from Flatpak or Snap cannot start
programs outside of it, so the row is missing there too. By hand: Steam > Games > "Add a Non-Steam Game to My Library" > Browse.

**On-screen keyboard.** `steam://open/keyboard` is not on Valve's list of Steam links, so Hex does not use it. A text field touched in Game Mode opens Hex's own keyboard;
the Steam button with X opens Steam's over it.

**Windows, full screen experience.** An ordinary app cannot register as the home app (public documentation as of December 2026): the device maker sets it
(`Microsoft-Windows-Gaming-Configuration`, `GamingHomeApp`), and the user may choose among "supported" apps, a word Microsoft does not explain. Tools that do it anyway use
undocumented ways; Hex does not. It only asks `IsGamingFullScreenExperienceActive`: there is no tray in that mode, so closing Hex ends it instead of hiding it where
nobody can find it.

### For a person with a Steam Deck

Nothing of this was seen on a real device. Please write down what happens at each step, with a photo where something looks wrong.

1. Desktop Mode: copy the AppImage to `~/Applications`, make it executable, start it. Is the first screen there within ten seconds?
2. A white or black window: start it in Konsole and keep the text (`EGL_BAD_PARAMETER`?). Then try `WEBKIT_DISABLE_DMABUF_RENDERER=1 ./Hex*.AppImage`.
3. Is the text easy to read at arm's length? Settings should say "Largest" for the text size. Is anything cut off?
4. Add it to Steam (Settings > Add-ons, in Desktop Mode). Does Steam come back by itself, are your other added programs still there, and does Hex have all its pictures? Go to
   Game Mode, start it. Does it fill the screen, 1280x800, without a border? Do the sticks and buttons work?
5. Touch: tap a game; hold a finger on it (its menu opens); swipe the Library; swipe from the left edge (back); swipe up on Home. Touch the search field: does a keyboard come?
6. Start a Steam game from Hex, play a minute, quit it. Does Steam ask something first? Is Hex in front again, and do the buttons work at once?
7. During a game press the Steam button: Steam's menu must come, not something of Hex.
8. Start a game, put the Deck to sleep for ten minutes, wake it, play five minutes, quit. The play time must have grown by about the minutes played, not by the sleep.
9. Leave Hex on Home, sleep for ten minutes, wake. Do the buttons work at once? Does the Store load within a minute?
10. On Home take the memory card out: its games show "Drive offline" soon after. Put it in: they come back (perhaps after Steam has seen the card).
11. On battery leave Hex on Home for half an hour with the performance overlay at level 2: note the watts, and those of Steam's own home for comparison.
12. Dock it to a television: is the text too large there? Settings, "Screen and text" changes it.

## Packaging and updates

| Overlay | Targets | Notes |
|---|---|---|
| `tauri.linux.conf.json` | AppImage (GStreamer bundled for trailers), deb and rpm (WebKitGTK 4.1, appindicator; codecs, portal, `pactl`, `notify-send` and fonts are recommended) | PNG icons, AppStream metainfo and desktop entry in `linux/`; drops the Playnite PowerShell resource |
| `tauri.macos.conf.json` | `app` + `dmg` | macOS 11+, hardened runtime, dmg layout and background (`installer/dmg.tiff`, 1x and 2x); `icon.icns` holds every size up to 1024. The layout is set by the Finder through AppleScript; with `CI=true` Tauri leaves it out unless `TAURI_BUNDLER_DMG_IGNORE_CI=true` (`release.yml` sets it). A build without an Apple identity needs `"signingIdentity": "-"`, or macOS calls the downloaded app damaged |

- `release.yml` runs on a `v*` tag: Windows always, as two files (the setup program with the NSIS installer inside, and the NSIS installer alone for the updater and winget); macOS dmg signed and notarized when the `APPLE_*` secrets exist (otherwise unsigned
  arm64 and x86_64 dmgs that `latest.json` never lists); Linux AppImage / deb / rpm unless the repository variable `BUILD_LINUX` is `false`.
- One `latest.json` lists every platform that was built (`windows-x86_64`, `darwin-aarch64`, `darwin-x86_64`, `linux-x86_64`, and
  `linux-x86_64-deb` / `-rpm` when the bundler signed them). `linux-x86_64` is the AppImage: an installed deb or rpm looks for its own name in the
  list only (`updater.rs::fits`) and stays without an update when it is not there. The same updater key (`TAURI_SIGNING_PRIVATE_KEY`) signs every platform.
- Secrets live in the `release` environment (required reviewer). `tools/macos-secrets.sh` sets the Apple ones: `APPLE_CERTIFICATE`,
  `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_TEAM_ID`, and for notarization either `APPLE_API_KEY` / `APPLE_API_ISSUER` /
  `APPLE_API_KEY_P8` or `APPLE_ID` + `APPLE_PASSWORD`. It exports only the chosen Developer ID identity, reads every value at a prompt, passes them
  to `gh` on stdin and wipes its temporary folder on exit.
