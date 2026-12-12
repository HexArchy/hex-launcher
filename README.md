<div align="center">

**English | [Русский](README.ru.md)**

<img src="crates/hex-app/icons/icon.png" width="96" alt="Hex Launcher">

# Hex Launcher

**All your games on one screen, like a console.**
Steam · Epic Games · EA · Riot · GOG · Battle.net · Ubisoft

[![Download for Windows](https://img.shields.io/badge/Download-for%20Windows-ffffff?style=for-the-badge&logo=windows&logoColor=111418&labelColor=e8e8e8&color=ffffff)](https://github.com/HexArchy/hex-launcher/releases/latest)
[![Release](https://img.shields.io/github/v/release/HexArchy/hex-launcher?style=for-the-badge&color=2a2f3a&labelColor=111418&cacheSeconds=600)](https://github.com/HexArchy/hex-launcher/releases)
[![CI](https://img.shields.io/github/actions/workflow/status/HexArchy/hex-launcher/ci.yml?branch=master&style=for-the-badge&labelColor=111418)](https://github.com/HexArchy/hex-launcher/actions/workflows/ci.yml)
![Windows 10/11](https://img.shields.io/badge/Windows-10%20%7C%2011-0a5bd9?style=for-the-badge&labelColor=111418)

<br>

<img src="docs/media/home.png" alt="Hex Launcher home screen" width="100%">

</div>

<br>

A big background for the selected game, one row of covers, your play time and a single Play button. Mouse, keyboard or gamepad.
Hex Launcher finds the games of every launcher on your PC, and once you sign in to the stores it shows what you own but have not installed.
It stays calm: no ads, no telemetry, nothing that gets in the way of pressing Play.

<table>
  <tr>
    <td width="50%"><img src="docs/media/game.png" alt="Game page"><br><b>Game page.</b> Logo, background, Play, play time, trophies.</td>
    <td width="50%"><img src="docs/media/library.png" alt="Library"><br><b>Library.</b> Installed, everything you own, favourites. One filter summary line.</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/media/trophies.png" alt="Trophies"><br><b>Trophies.</b> PS5-style achievements with rarity tiers.</td>
    <td width="50%"><img src="docs/media/stats.png" alt="Monthly stats"><br><b>Stats.</b> Play time per day and month, top games.</td>
  </tr>
</table>

## Video

<a href="https://github.com/HexArchy/hex-launcher/releases/download/v0.3.0/hex-launcher-promo.mp4"><img src="docs/media/clips/promo.png" alt="Watch the 70-second tour" width="100%"></a>

<p align="center"><a href="https://github.com/HexArchy/hex-launcher/releases/download/v0.3.0/hex-launcher-promo.mp4"><b>Watch the 70-second tour</b></a></p>

<table>
  <tr>
    <td width="20%"><a href="https://github.com/HexArchy/hex-launcher/releases/download/v0.3.0/hex-launcher-home.mp4"><img src="docs/media/clips/home.png" alt="Home"></a><br><sub>Home</sub></td>
    <td width="20%"><a href="https://github.com/HexArchy/hex-launcher/releases/download/v0.3.0/hex-launcher-library.mp4"><img src="docs/media/clips/library.png" alt="Library"></a><br><sub>Library</sub></td>
    <td width="20%"><a href="https://github.com/HexArchy/hex-launcher/releases/download/v0.3.0/hex-launcher-game.mp4"><img src="docs/media/clips/game.png" alt="Game page"></a><br><sub>Game page</sub></td>
    <td width="20%"><a href="https://github.com/HexArchy/hex-launcher/releases/download/v0.3.0/hex-launcher-trophies.mp4"><img src="docs/media/clips/trophies.png" alt="Trophies"></a><br><sub>Trophies</sub></td>
    <td width="20%"><a href="https://github.com/HexArchy/hex-launcher/releases/download/v0.3.0/hex-launcher-friends.mp4"><img src="docs/media/clips/friends.png" alt="Friends"></a><br><sub>Friends</sub></td>
  </tr>
  <tr>
    <td width="20%"><a href="https://github.com/HexArchy/hex-launcher/releases/download/v0.3.0/hex-launcher-store.mp4"><img src="docs/media/clips/store.png" alt="Store"></a><br><sub>Store</sub></td>
    <td width="20%"><a href="https://github.com/HexArchy/hex-launcher/releases/download/v0.3.0/hex-launcher-stats.mp4"><img src="docs/media/clips/stats.png" alt="Stats"></a><br><sub>Stats</sub></td>
    <td width="20%"><a href="https://github.com/HexArchy/hex-launcher/releases/download/v0.3.0/hex-launcher-mcp.mp4"><img src="docs/media/clips/mcp.png" alt="MCP"></a><br><sub>MCP</sub></td>
    <td width="20%"><a href="https://github.com/HexArchy/hex-launcher/releases/download/v0.3.0/hex-launcher-addons.mp4"><img src="docs/media/clips/addons.png" alt="Addons"></a><br><sub>Addons</sub></td>
    <td width="20%"><a href="https://github.com/HexArchy/hex-launcher/releases/download/v0.3.0/hex-launcher-wizard.mp4"><img src="docs/media/clips/wizard.png" alt="First run"></a><br><sub>First run</sub></td>
  </tr>
</table>

## Features

| | |
|---|---|
| **One screen for all games** | Steam, Epic Games, EA app, Riot, GOG Galaxy, Battle.net, Ubisoft Connect, plus your own games and Hydra sources. The same game from different stores becomes one tile. |
| **Owned but not installed** | Sign in on each store's own website; the launcher never sees your password. |
| **Trophies, friends, stats** | PS5-style trophies with rarity, Steam friends and what they play, play time per month. |
| **Store tab** | Prices, deals, free games and a wishlist with target prices. |
| **Console feel** | Gamepad first (haptics and DualSense support), keyboard and mouse too, full screen on `F11`, big-screen mode for Vibepollo streaming. |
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
| Linux (incl. Steam Deck) | in progress: the platform layer and packaging exist, the app does not build there yet ([`docs/platform.md`](docs/platform.md)) |
| macOS | in progress, same plan |

## Build from source

Needs Rust (stable, MSVC on Windows) and PowerShell. See [`AGENTS.md`](AGENTS.md) for commands and rules, [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) for the design.

```powershell
cargo install tauri-cli --version "^2" --locked --root target\tools
powershell -NoProfile -ExecutionPolicy Bypass -File tools\build-installer.ps1
```

The installer appears in `dist\`. Releases are built by the `release` GitHub workflow when a `v*` tag is pushed (0.3.0 is built locally with `tools\release.ps1`).
Contributing: [`CONTRIBUTING.md`](CONTRIBUTING.md). Security: [`SECURITY.md`](SECURITY.md). Changes: [`CHANGELOG.md`](CHANGELOG.md).

## License

Source-available under [PolyForm Strict 1.0.0](LICENSE): free to use for personal and non-commercial purposes; copying, changing and redistributing the code or your own builds is not allowed.
**Addons are the exception**: build and distribute them under any license, commercially too ([ADDONS-EXCEPTION.md](ADDONS-EXCEPTION.md)).
Third-party licenses and Real-ESRGAN: [`THIRD-PARTY-NOTICES.txt`](THIRD-PARTY-NOTICES.txt). Store logos are from [Simple Icons](https://simpleicons.org) (CC0).
Game and store names, covers and backgrounds in screenshots belong to their owners; the program ships none of them, they come from your PC or the stores.
