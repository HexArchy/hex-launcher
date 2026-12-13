<div align="center">

**English | [Русский](README.ru.md)**

<img src="docs/media/readme/hero.png" alt="Hex Launcher: all your games on one calm screen" width="100%">

<br>

**Steam · Epic Games · EA · Riot · GOG · Battle.net · Ubisoft: one library, one big screen, one Play button.**

[![Download for Windows](https://img.shields.io/badge/Download-for%20Windows-c45bff?style=for-the-badge&logo=windows&logoColor=white&labelColor=111418)](https://github.com/HexArchy/hex-launcher/releases/latest) [![Release](https://img.shields.io/github/v/release/HexArchy/hex-launcher?style=for-the-badge&color=5b8cff&labelColor=111418&cacheSeconds=600)](https://github.com/HexArchy/hex-launcher/releases) [![CI](https://img.shields.io/github/actions/workflow/status/HexArchy/hex-launcher/ci.yml?branch=master&style=for-the-badge&labelColor=111418)](https://github.com/HexArchy/hex-launcher/actions/workflows/ci.yml) [![License](https://img.shields.io/badge/license-PolyForm%20Strict-ff6b9d?style=for-the-badge&labelColor=111418)](LICENSE) ![Platform](https://img.shields.io/badge/Windows-10%20%7C%2011-5bd6ff?style=for-the-badge&logo=windows&logoColor=white&labelColor=111418) ![Rust + Tauri 2](https://img.shields.io/badge/Rust%20%2B%20Tauri%202-7b5bff?style=for-the-badge&logo=rust&logoColor=white&labelColor=111418)
</div>

<br>

A big background for the selected game, one row of covers, your play time and a single Play button. Mouse, keyboard or gamepad.
Hex Launcher finds the games of every launcher on your PC, and once you sign in to the stores it shows what you own but have not installed.
No ads, no telemetry, nothing that gets in the way of pressing Play.

<table>
  <tr>
    <td align="center" width="25%"><b>One library</b><br><sub>7 stores, duplicates merged into one tile</sub></td>
    <td align="center" width="25%"><b>Console feel</b><br><sub>gamepad first, full screen on <kbd>F11</kbd></sub></td>
    <td align="center" width="25%"><b>Private</b><br><sub>no ads, no telemetry, read-only towards other launchers</sub></td>
    <td align="center" width="25%"><b>Extensible</b><br><sub>addons can change almost everything, no fork needed</sub></td>
  </tr>
</table>

## Screenshots

<table>
  <tr>
    <td width="50%"><img src="docs/media/home.png" alt="Home"><br><b>Home.</b> The selected game fills the screen; one row of covers, Play, play time.</td>
    <td width="50%"><img src="docs/media/game.png" alt="Game page"><br><b>Game page.</b> Logo, background, Play, play time, trophies.</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/media/library.png" alt="Library"><br><b>Library.</b> Installed, everything you own, favourites. One filter summary line.</td>
    <td width="50%"><img src="docs/media/store.png" alt="Store"><br><b>Store.</b> Deals, free games and a wishlist with target prices.</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/media/trophies.png" alt="Trophies"><br><b>Trophies.</b> Console-style achievements with rarity tiers.</td>
    <td width="50%"><img src="docs/media/friends.png" alt="Friends"><br><b>Friends.</b> Who is online and what they play.</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/media/stats.png" alt="Monthly stats"><br><b>Stats.</b> Play time per day and month, top games.</td>
    <td width="50%"><img src="docs/media/gamepad.png" alt="Gamepad hints"><br><b>Gamepad.</b> Button hints in the bottom bar; every screen works without a mouse.</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/media/addons.png" alt="Addons"><br><b>Addons.</b> Switch rows, themes and integrations on and off.</td>
    <td width="50%"><img src="docs/media/mcp.png" alt="MCP"><br><b>AI assistant (MCP).</b> One switch, off by default, with an audit list.</td>
  </tr>
</table>

## Features

| | |
|---|---|
| **One screen for all games** | Steam, Epic Games, EA app, Riot, GOG Galaxy, Battle.net, Ubisoft Connect, plus your own games and Hydra sources. The same game from different stores becomes one tile. |
| **Owned but not installed** | Sign in on each store's own website; the launcher never sees your password. |
| **Trophies, friends, stats** | Trophies with rarity, Steam friends and what they play, play time per month. |
| **Store tab** | Prices, deals, free games and a wishlist with target prices. |
| **Console feel** | Gamepad first (with haptics on supported pads), keyboard and mouse too, full screen on `F11`, big-screen mode for Vibepollo streaming. |
| **Account switcher** | Several store accounts, one click to switch. |
| **Addons** | Rows, screens, themes and even store integrations can be added or replaced by addons. No fork needed. |
| **AI assistant (MCP)** | Optional, off by default. Your assistant can look at your library; starting a game always needs your yes. |
| **Playnite import** | Games, play time and favourites move over in one step. |
| **Auto-update** | Signed updates from GitHub releases. |
| **Private by design** | Read-only towards other launchers, no telemetry, account keys encrypted with Windows DPAPI. |

## Install

1. Download **`HexLauncher-Setup-x.y.z.exe`** from the [latest release](https://github.com/HexArchy/hex-launcher/releases/latest) and run it.
2. No administrator rights needed: it installs for your account only.
3. A short wizard opens on the first run. Every step can be skipped and found again in Settings.

Requirements: Windows 10 or 11 (64-bit). Microsoft Edge WebView2 is installed automatically if missing.

> **Windows says "Windows protected your PC" / "Unknown publisher"?**
> The installer is not signed with a paid code-signing certificate, so SmartScreen warns about every new app from a small author.
> Click **More info**, then **Run anyway**. You can check the file against `SHA256SUMS.txt` from the release
> (`Get-FileHash .\HexLauncher-Setup-x.y.z.exe -Algorithm SHA256`), or verify its origin with
> `gh attestation verify HexLauncher-Setup-x.y.z.exe --repo HexArchy/hex-launcher`. Updates inside the app are checked against the project's key.

## Privacy

No ads. No telemetry. The launcher only reads other launchers' library files, never touches game processes, and keeps account keys encrypted with Windows DPAPI.
It talks to the network only for artwork, the stores you signed in to, and update checks (details in the FAQ below).

## FAQ

<details><summary><b>Is it safe? It is not signed.</b></summary>

The code is public to read, releases are built by GitHub Actions from tagged source with a build provenance attestation and published checksums,
and the in-app updater accepts only files signed with the project key. SmartScreen's warning only means "few people have downloaded this yet".

</details>

<details><summary><b>Does it change my other launchers?</b></summary>

No. It reads their library files and starts games through their normal links. Game processes are never touched (no injection, no memory access), so anti-cheat is not affected.

</details>

<details><summary><b>The window does not open.</b></summary>

The launcher tries a chain of repairs: reinstalls WebView2, downloads a standalone copy if needed (about 420 MB, once) and offers to remove blocks left by "optimizer" tools.
If it still fails, open an issue and attach `%USERPROFILE%\.hex-launcher\logs\startup.log`.

</details>

<details><summary><b>Where is my data?</b></summary>

Library, play time, settings and images: `%USERPROFILE%\.hex-launcher`. Program: `%LOCALAPPDATA%\Hex Launcher`. Another folder: set `HEX_DATA`, or put a `data` folder next to `hex-launcher.exe` (portable mode).
The uninstaller asks whether to delete data; by default it stays.

</details>

<details><summary><b>What does it send over the network?</b></summary>

Steam artwork (only the game number), the stores you signed in to (to list owned games), update checks against this repository's releases, and, only if you choose,
Real-ESRGAN (about 45 MB) and WebView2 downloads. No telemetry, no ads. Offline it works with what is already on your PC.

</details>

## Addons

An addon is a small package that adds a row to Home, an item to the game menu, a theme, a list of games or a setting, and can replace a store integration.
They run in a sandbox with explicit permissions, and you may write and share them under any license, even commercially ([addon exception](ADDONS-EXCEPTION.md)).
Since addons can change almost everything, you do not need to fork the launcher. Start with [`docs/addons.md`](docs/addons.md) and the examples in [`examples/addons`](examples/addons).

## Use with an AI assistant (MCP)

Settings > MCP has one switch (off by default). When on, an assistant such as Claude Desktop or Claude Code can start `hex-launcher.exe --mcp` and ask about your library and stats.
It is read-mostly, rate limited and audited; it never runs arbitrary code, and starting a game always needs your confirmation inside the launcher. Details: [`docs/mcp.md`](docs/mcp.md).
Developers get a separate server (`hex-mcp-dev`, see `.mcp.json`) that lets coding agents build, drive and screenshot the app.

## Controls

| | Keyboard | Gamepad |
|---|---|---|
| Play | `Enter` | A |
| Back | `Esc` | B |
| Game menu | | X |
| Search | | Y |
| Launcher tabs | | LB / RB |
| Settings | | Options |
| Full screen | `F11` | |

## Platforms

| | status |
|---|---|
| Windows 10 / 11 | supported, this is what releases are for |
| Linux (AppImage, deb, rpm) | **coming in the next release**: packages are built by CI; the app is still being finished there ([`docs/platform.md`](docs/platform.md)) |
| macOS (dmg) | **coming in the next release**, same plan |
| Third-party launchers (Minecraft: Prism, TLauncher, CurseForge, Modrinth and more), Heroic, Lutris | **coming in the next release**; see `Unreleased` in the [changelog](https://github.com/HexArchy/hex-launcher/blob/next/CHANGELOG.md) |

## Build from source

Needs Rust (stable, MSVC on Windows) and PowerShell. See [`AGENTS.md`](AGENTS.md) for commands and rules, [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) for the design.

```powershell
cargo install tauri-cli --version "^2" --locked --root target\tools
powershell -NoProfile -ExecutionPolicy Bypass -File tools\build-installer.ps1
```

The installer appears in `dist\`. Releases are built by the `release` GitHub workflow when a `v*` tag is pushed (0.3.0 is built locally with `tools\release.ps1`).
Contributing: [`CONTRIBUTING.md`](CONTRIBUTING.md). Security: [`SECURITY.md`](SECURITY.md). Changes: [`CHANGELOG.md`](CHANGELOG.md).

## Contributing

Issues and ideas are welcome. Read [`CONTRIBUTING.md`](CONTRIBUTING.md) first (the UI stays calm, every screen works with mouse, keyboard and gamepad, every string exists in Russian and English). Security reports: [`SECURITY.md`](SECURITY.md).

## License

Source-available under [PolyForm Strict 1.0.0](LICENSE): free to use for personal and non-commercial purposes; copying, changing and redistributing the code or your own builds is not allowed.
**Addons are the exception**: build and distribute them under any license, commercially too ([ADDONS-EXCEPTION.md](ADDONS-EXCEPTION.md)).
Third-party licenses and Real-ESRGAN: [`THIRD-PARTY-NOTICES.txt`](THIRD-PARTY-NOTICES.txt). Store logos are from [Simple Icons](https://simpleicons.org) (CC0).
Game and store names, covers and backgrounds in screenshots belong to their owners; the program ships none of them, they come from your PC or the stores.
