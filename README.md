<div align="center">

**English | [Русский](README.ru.md)**

<a href="https://hexarchy.github.io/hex-launcher/"><img src="docs/media/hero.gif" alt="Hex Launcher: Home, a few covers, Play, the launch screen, the game, and back" width="100%"></a>

**[Try the live demo in your browser](https://hexarchy.github.io/hex-launcher/)** · [video (MP4)](docs/media/hero.mp4)

<br>

### All your games on one calm screen. Windows, macOS and Linux.

**Steam · Epic Games · EA · Riot · GOG · Battle.net · Ubisoft · Xbox · itch.io · Amazon Games · Rockstar · CrossOver · Heroic · Lutris**<br>
one library, one big screen, one Play button.

<br>

[![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-5bd6ff?style=for-the-badge&logo=windows&logoColor=white&labelColor=111418)](#-windows)
[![macOS](https://img.shields.io/badge/macOS-11%2B%20·%20Apple%20Silicon%20%26%20Intel-c45bff?style=for-the-badge&logo=apple&logoColor=white&labelColor=111418)](#-macos)
[![Linux](https://img.shields.io/badge/Linux-AppImage%20·%20deb%20·%20rpm-ff6b9d?style=for-the-badge&logo=linux&logoColor=white&labelColor=111418)](#-linux)

[![Release](https://img.shields.io/github/v/release/HexArchy/hex-launcher?style=flat-square&label=release&color=5b8cff&labelColor=111418&cacheSeconds=600)](https://github.com/HexArchy/hex-launcher/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/HexArchy/hex-launcher/total?style=flat-square&color=5b8cff&labelColor=111418&cacheSeconds=3600)](https://github.com/HexArchy/hex-launcher/releases)
[![License](https://img.shields.io/badge/license-GPL--3.0-ff6b9d?style=flat-square&labelColor=111418)](LICENSE)
[![Rust + Tauri 2](https://img.shields.io/badge/Rust%20%2B%20Tauri%202-7b5bff?style=flat-square&logo=rust&logoColor=white&labelColor=111418)](docs/ARCHITECTURE.md)

<br>

<a href="https://github.com/HexArchy/hex-launcher/releases/latest"><img src="https://img.shields.io/badge/⬇%20%20Download-latest%20release-c45bff?style=for-the-badge&labelColor=5b8cff" alt="Download the latest release" height="44"></a>

</div>

<br>

A big background for the selected game, one row of covers, your play time and a single Play button. Mouse, keyboard or gamepad.
Hex Launcher finds the games of every launcher on your computer, and once you sign in to the stores it also shows what you own but have not installed.

<table>
  <tr>
    <td align="center" width="25%">🎮<br><b>One library</b><br><sub>every store in one row, duplicates merged into one tile</sub></td>
    <td align="center" width="25%">🛋️<br><b>Console feel</b><br><sub>gamepad first, haptics, full screen on <kbd>F11</kbd></sub></td>
    <td align="center" width="25%">💻<br><b>Three systems</b><br><sub>Windows, macOS and Linux, signed auto-updates</sub></td>
    <td align="center" width="25%">🔒<br><b>Private</b><br><sub>no ads, no telemetry, other launchers change only when you ask</sub></td>
  </tr>
</table>

## 📸 Screenshots

<table>
  <tr>
    <td width="50%"><img src="docs/media/home.png" alt="Home"><br><b>Home.</b> The selected game fills the screen; one row of covers, Play, play time.</td>
    <td width="50%"><img src="docs/media/game.png" alt="Game page"><br><b>Game page.</b> Logo, background, Play, play time; trophies and guides further down.</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/media/library.png" alt="Library"><br><b>Library.</b> Installed, everything you own, favourites. Filters fit in one line.</td>
    <td width="50%"><img src="docs/media/store.png" alt="Store"><br><b>Store.</b> Deals, free games and a wishlist with target prices.</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/media/trophies.png" alt="Trophies"><br><b>Trophies.</b> Console-style achievements with rarity tiers.</td>
    <td width="50%"><img src="docs/media/friends.png" alt="Friends"><br><b>Friends.</b> Who is online and what they play.</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/media/gallery.png" alt="Screenshots and clips"><br><b>Screenshots and clips.</b> Captures of all your games in one gallery.</td>
    <td width="50%"><img src="docs/media/downloads.png" alt="Downloads"><br><b>Downloads.</b> Installs, updates and moves of all stores in one list.</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/media/stats.png" alt="Monthly stats"><br><b>Stats.</b> Play time per day and month, top games.</td>
    <td width="50%"><img src="docs/media/gamepad.png" alt="Gamepad hints"><br><b>Gamepad.</b> Button hints match your pad; every screen works without a mouse.</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/media/addons.png" alt="Add-ons"><br><b>Add-ons.</b> Switch rows, themes and integrations on and off.</td>
    <td width="50%"><img src="docs/media/mcp.png" alt="MCP"><br><b>AI assistant (MCP).</b> One switch, off by default, with an audit list.</td>
  </tr>
</table>

## 🧩 Features

| | |
|---|---|
| **One screen for all games** | Every launcher on your computer in one library (see the table below), plus your own games. The same game from different stores becomes one tile. |
| **Owned but not installed** | Sign in on each store's own website; the launcher never sees your password. |
| **Installs and updates in one place** | Steam games are installed, updated, paused and moved to another drive from Hex; itch.io games too, through itch.io's own tool; the other stores open their own window for it. If the launcher a game needs is missing, Hex offers its official setup or page ([list](docs/launchers.md)). |
| **Trophies, friends, stats** | Trophies with rarity (Steam; RetroAchievements with your own key), friends from Steam, Epic, EA and Xbox and what they play (off until you switch them on), play time per day and month, a history of sessions, your year in games. On Windows, if you switch it on, whether a game ran smoothly. |
| **What to play?** | A few suggestions from your own games, by the time you have, and a short list of what comes next. |
| **Will it run here?** | One sentence for a game you do not have yet, from its requirements and this computer. On Linux it also names an anti-cheat that is known to block Proton. |
| **Emulators and mods** | Games of RetroArch, Dolphin, PCSX2, RPCS3 and other emulators as tiles; the mods of a game in one place, to play with or without them. |
| **Other screens** | Games of another PC of yours through Moonlight, GeForce NOW, and your phone as a remote in the home network (off until you switch it on). |
| **Family** | Several profiles, a PIN, and a child profile with chosen games and minutes a day. |
| **Screenshots, saves, disk space** | A gallery of your captures that also trims clips, backups of game saves, and what takes the space on each drive. |
| **Backup and sync** | Your library in one file, or shared between your computers through a folder you choose, with a password if you like. Game saves can go along. |
| **Store tab** | Prices from Steam, GOG, Epic and (where it is on) the key shop plati.ru, prices of other regions for reference, deals, free games and a wishlist with target prices. |
| **Good art without setup** | Covers and backgrounds for games from every store, a slow dissolve between a game's best backgrounds, optional Real-ESRGAN upscaling of low-res covers. |
| **Console feel** | Gamepad first, with haptics and DualSense light bar on supported pads; PlayStation, Xbox and Switch button hints; keyboard and mouse too; full screen on `F11`. |
| **For everybody** | Twelve languages, larger text, higher contrast, work with a screen reader, one-handed controls, touch. |
| **Windows games on a Mac** | CrossOver / Whisky bottles become a library row with one-click start; every game shows whether it runs on your Mac. |
| **Steam account switcher** | Several Steam accounts on one computer: Steam restarts with the one you pick. |
| **Add-ons** | Rows, screens, themes and even store integrations can be added or replaced by add-ons. No fork needed. |
| **AI assistant (MCP)** | Windows only. Optional, off by default. Your assistant can look at your library; starting a game needs your yes. |
| **Playnite import** | Games, play time and favourites move over in one step (Windows). |
| **Auto-update** | Signed updates from GitHub releases on all three systems. |
| **Private by design** | No telemetry. Other launchers' files are only changed for what you ask (see [Privacy](#-privacy)). Account keys are encrypted with Windows DPAPI, the macOS Keychain or the Linux Secret Service, except the one of itch.io. |

### What it finds on each system

| | 🪟 Windows | 🍎 macOS | 🐧 Linux |
|---|:---:|:---:|:---:|
| Steam | ✅ | ✅ | ✅ native, Flatpak, Snap |
| Epic Games | ✅ | ✅ | ✅ through Heroic |
| GOG Galaxy | ✅ | ✅ through Heroic | ✅ through Heroic |
| Battle.net | ✅ | 🧪 not tried yet | |
| EA app · Riot · Ubisoft Connect · Amazon Games · Rockstar Games Launcher | ✅ | | |
| VK Play · Wargaming · Lesta · HoYoPlay · Humble App · IndieGala · Game Jolt · Legacy Games | 🧪 not tried yet | | |
| Xbox app · PC Game Pass · Microsoft Store games | ✅ | | |
| itch.io | ✅ | ✅ | ✅ |
| Hydra | ✅ | | 🧪 not tried yet |
| Minecraft launchers (Prism, TLauncher, CurseForge, Modrinth …) | ✅ | ✅ | ✅ |
| Heroic | | ✅ | ✅ |
| Lutris | | | ✅ |
| CrossOver / Whisky bottles | | ✅ | |
| Your own games | ✅ | ✅ | ✅ |

What Hex can do besides finding and starting a game differs by store:

| | install, update | pause | move to another drive |
|---|---|---|---|
| Steam | from Hex | ✅ | ✅ |
| itch.io (after sign-in) | from Hex | ✅ | |
| Epic Games | in Epic's own window | | ✅ classic launcher |
| Riot | update: Hex starts the client in the background | | |
| the others | in the store's own window | | |

### How well it is tested

- **Windows** is what the launcher is developed and used on. Installing and moving through Hex was tried on a real PC with one small Steam game; the other stores, uninstalling through them, pausing and agreements were tested only with stand-ins. The setups of eleven launchers were downloaded and their signatures checked, but none was run. The line about how smoothly a game ran was not tried with real games.
- **macOS:** it passes its automatic tests and was opened on a real Mac with Apple Silicon, where its screens were looked at. A controller, sound, full screen and Intel Macs were not tried.
- **Linux:** it has never run on a real Linux computer or a Steam Deck.
- **On all of them** emulators, mods, the screen and sound of a game, playing from another PC, GeForce NOW, the phone page, and sync and game saves between two real computers were tested only with stand-ins.

If something looks off, please [open an issue](https://github.com/HexArchy/hex-launcher/issues).

## ⬇️ Install

Everything is on the [latest release](https://github.com/HexArchy/hex-launcher/releases/latest) page. Pick your system:

| | file | requirements |
|---|---|---|
| 🪟 **Windows** | `HexLauncher-Setup-x.y.z.exe` | Windows 10 / 11, 64-bit |
| 🪟 **Windows**, for scripts and administrators | `HexLauncher-x.y.z-windows-x64-plain.exe` | the plain installer without the picture: `/S` installs silently |
| 🍎 **macOS**, Apple Silicon (M1 and newer) | `HexLauncher-x.y.z-darwin-aarch64.dmg` | macOS 11 Big Sur or newer |
| 🍎 **macOS**, Intel | `HexLauncher-x.y.z-darwin-x86_64.dmg` | macOS 11 Big Sur or newer |
| 🐧 **Linux**, any distribution | `HexLauncher-x.y.z-x86_64.AppImage` | x86-64, WebKitGTK 4.1 |
| 🐧 **Linux**, Debian / Ubuntu / Mint | `HexLauncher-x.y.z-amd64.deb` | Ubuntu 22.04+ or similar |
| 🐧 **Linux**, Fedora / openSUSE | `HexLauncher-x.y.z-x86_64.rpm` | Fedora 38+ or similar |

A short wizard opens on the first run on every system. Every step can be skipped and found again in Settings.

### 🪟 Windows

1. Run **`HexLauncher-Setup-x.y.z.exe`**. It installs into Program Files for all users, so Windows asks for administrator rights (updates ask too).
2. Microsoft Edge WebView2 is installed automatically if missing.

> **"Windows protected your PC" / "Unknown publisher"?**
> The installer is not signed with a paid code-signing certificate, so SmartScreen warns about every new app from a small author.
> Click **More info**, then **Run anyway**. You can compare the file with `SHA256SUMS.txt` from the release:
> `Get-FileHash .\HexLauncher-Setup-x.y.z.exe -Algorithm SHA256`. Updates inside the app are checked against the project's key.

### 🍎 macOS

1. Open the `.dmg` for your Mac (Apple menu > About This Mac: "Apple M…" means Apple Silicon) and drag **Hex Launcher** to **Applications**.
2. Start it from Launchpad or Applications.

> **macOS says it cannot check the app?**
> Then this build is not notarized by Apple. Apple [describes the way](https://support.apple.com/en-us/102445) to open an app you trust all the same: try to open it once, then
> System Settings > **Privacy & Security**, scroll down to Security and click **Open Anyway**. The button is there for about an hour. Apple also warns that such an app
> can be harmful, so compare the file with `SHA256SUMS.txt` from the release first: `shasum -a 256 HexLauncher-*.dmg`.

**Windows games on a Mac.** Install [CrossOver](https://www.codeweavers.com/crossover), put a game (or Steam for Windows) into a bottle, and Hex Launcher shows it in the library with one-click start. Bottles of Whisky, which is no longer developed, show up too.
Each game also gets an **"On Mac"** label: *native*, *via CrossOver*, *with issues* or *won't run*, from Steam and ProtonDB data. With CrossOver installed, Home also lists the Windows games that run well in it.
Home on a Mac shows the games that can run there; the rest stay in the Library.

### 🐧 Linux

- **AppImage:** `chmod +x HexLauncher-*.AppImage`, then run it. Updates itself.
- **deb:** `sudo apt install ./HexLauncher-x.y.z-amd64.deb`
- **rpm:** `sudo dnf install ./HexLauncher-x.y.z-x86_64.rpm`

Meant for desktop distributions and Steam Deck desktop mode (not tried on real hardware yet); Proton games are matched to their Windows builds. The Linux build is new: if something looks off, please [open an issue](https://github.com/HexArchy/hex-launcher/issues).

## 🔒 Privacy

No ads. No telemetry. The full list of sites, stored data and changed files is in [docs/privacy.md](docs/privacy.md). In short:

- **Other launchers.** Hex reads their library files. It changes them only when you ask, for example to install or move a game: then it edits that game's record in Steam or Epic Games after a copy, and Steam closes for a few seconds. Pausing a Steam download keeps Steam closed until you resume. Hex never reads or changes a running game, and closes one only when you press "Quit game".
- **Sign-ins.** They happen on the store's own page. The access keys are encrypted with the system's secret store (DPAPI, Keychain, Secret Service).
- **itch.io is the exception.** Signing in there is optional. Its games are installed by butler, itch.io's own tool, which Hex downloads when you sign in; butler keeps its access key itself, **unencrypted**, in the Hex data folder until you sign out.
- **Network.** Artwork, game facts and prices, the stores you signed in to, update checks, and the sites of add-ons you allowed. A bug report goes to the developer only when you send it.
- **Your files.** Screenshots, clips and saves stay on this computer, unless you send a capture to your phone or let saves go along with the sync. Backups hold no sign-ins or keys.
- **Sync** is off by default and goes through a folder you choose. Without a password whoever can open that folder can read your games, play time, notes, wishlist and computer names; with one (Settings, Phone and other PCs, Sync between PCs) the files are encrypted ([what travels, and what the password does](docs/SYNC.md)). Sign-ins are not part of it; you can move them to your next computer once, encrypted, with a code you type yourself ([how it works](docs/SIGNIN-TRANSFER.md)).

## ❓ FAQ

<details><summary><b>Is it safe? The Windows installer is not signed.</b></summary>

The code is public to read, every release lists SHA-256 checksums of all files, and the in-app updater accepts only files signed with the project key (on all three systems).
A Mac may say that it cannot check the app: [what to do then](#-macos). SmartScreen's warning on Windows only means "few people have downloaded this yet".

</details>

<details><summary><b>Does it change my other launchers?</b></summary>

Only when you ask for something that needs it: installing, updating, pausing, resuming, moving or uninstalling a game, switching the Steam account, putting back a game's saves, or adding Hex to a game streaming host. The full list is in [docs/privacy.md](docs/privacy.md#files-of-other-programs). Otherwise it reads their library files and starts games through their normal links. A running game is never read or changed (no injection, no memory access).

</details>

<details><summary><b>Will a Windows game run on my Mac?</b></summary>

Look at the "On Mac" line in the game's info card. *Native* means Steam has a macOS build. *Via CrossOver* means it is already in a bottle or works well under Wine according to ProtonDB (platinum / gold).
*With issues* (silver / bronze) usually starts but may need tweaks; *won't run* is known to fail (often anti-cheat). Games with kernel anti-cheat (Valorant, many shooters) do not run under Wine at all.

</details>

<details><summary><b>The window does not open (Windows).</b></summary>

The launcher tries a chain of repairs: reinstalls WebView2, downloads a standalone copy if needed (about 420 MB, once) and offers to remove blocks left by "optimizer" tools.
If it still fails, open an issue and attach `%USERPROFILE%\.hex-launcher\logs\startup.log`.

</details>

<details><summary><b>Where is my data?</b></summary>

| | data | program |
|---|---|---|
| Windows | `%USERPROFILE%\.hex-launcher` | `C:\Program Files\Hex Launcher` |
| macOS | `~/Library/Application Support/Hex Launcher` | `/Applications/Hex Launcher.app` |
| Linux | `~/.local/share/hex-launcher` | where the package put it |

Caches and logs (`logs`) are in the same folder. Another folder: set `HEX_DATA`, or put a `data` folder next to the program (portable mode). The Windows uninstaller asks whether to delete data; by default it stays.

</details>

<details><summary><b>What does it send over the network?</b></summary>

- **Game number:** Steam artwork, store data and trophies, PCGamingWiki, ProtonDB on macOS and Linux.
- **Game title:** Steam, Epic Games, GOG, the Microsoft Store, the PlayStation Store and Wikipedia/Wikidata, to find artwork, descriptions and prices; PCGamingWiki for games without a Steam number; plati.market, if that price source is on; HowLongToBeat, only if you turn it on (then also for your library in the background, except hidden games and games you added yourself). With friends switched on, Steam also gets the titles of games they play elsewhere, for the pictures.
- **Hidden games:** nothing in the background; only when you open the page of one. The search for pictures by title can be switched off (Settings, System, Privacy, "Covers from the internet").
- **Your sign-in:** only to the store it belongs to, to list owned games, friends, trophies and play time. If you move sign-ins to your other computer, a sealed file passes through the folder you chose.
- **Bug report:** only when you press Send, and you see everything first. Your text and the diagnostics go to the developer: version, system, settings, number of games per launcher and the last 300 lines of the log, with game titles, folders, names and keys replaced.
- **Nothing about you:** exchange rates from cbr.ru, itch.io covers, Riot's game pages, update checks against this repository's releases, and downloads of butler, Real-ESRGAN (about 45 MB) and WebView2 when they are needed, and the setup of a launcher from its maker when you say yes.
- **Add-ons:** only the sites an add-on names, and only after you allow it. For a signed add-on Hex also asks its update address for a new version, at most once a day; you can switch that off.

Every host by name: [docs/privacy.md](docs/privacy.md). Offline Hex works with what is already on your computer.

</details>

## 🧱 Add-ons

An add-on is a small package that adds a row to Home, an item to the game menu, a theme, a list of games or a setting, and can replace a store integration.
They run in a sandbox with explicit permissions, and you may write and share them under any license, even commercially ([add-on exception](ADDONS-EXCEPTION.md)).
Since add-ons can change almost everything, you do not need to fork the launcher. Start with [`docs/addons.md`](docs/addons.md) and the examples in [`examples/addons`](examples/addons).

## 🤖 Use with an AI assistant (MCP)

Windows only for now. Settings > Add-ons > AI assistants (MCP) has one switch (off by default). When on, an assistant such as Claude Desktop or Claude Code can start the launcher with `--mcp` and ask about your library and stats.
It is read-mostly, rate limited and audited; it never runs arbitrary code, and starting a game needs your yes inside the launcher, for one start or for 24 hours. Details: [`docs/mcp.md`](docs/mcp.md).
Developers get a separate server (`hex-mcp-dev`, see `.mcp.json`) that lets coding agents build, drive and screenshot the app.

## 🎛️ Controls

| | Keyboard | Xbox | PlayStation |
|---|---|:---:|:---:|
| Play / select | `Enter` | A | ✕ |
| Back | `Esc` | B | ◯ |
| Game menu | `Menu` | X | ▢ |
| Search | `Ctrl F` | Y | △ |
| Sections of the screen (Home: Games ↔ Store) | `Ctrl ←` `Ctrl →` | LB / RB | L1 / R1 |
| Page left / right | | LT / RT | L2 / R2 |
| What to play? (Home) · Filters (library) | `F2` | View | Create |
| Menu and settings | `Ctrl ,` | Menu | Options |
| Sound and power: volume, sleep … | `F10` | right stick click | R3 |
| Mark a game · mark all · undo (library) | `Space` · `Ctrl A` · `Ctrl Z` | undo: left stick click | undo: L3 |
| Full screen | `F11` | | |

Typing anywhere starts a search. Button hints in the bottom bar follow the pad in use (PlayStation, Xbox or Switch style). On a Mac use `⌘` in place of `Ctrl`; full screen is `⌃⌘F`, `F2` is also `⌥⌘F` and `F10` is also `⇧⌘M`. `⌘,` opens the settings, `⌃,` the menu beside them.

## 🛠️ Build from source

Needs Rust (stable; MSVC on Windows, Xcode command line tools on macOS, WebKitGTK 4.1 dev packages on Linux) and `tauri-cli` 2.
Tests and lints: [`CONTRIBUTING.md`](CONTRIBUTING.md). The design: [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md), the macOS / Linux layer: [`docs/platform.md`](docs/platform.md).

```powershell
# Windows: installer in dist\
cargo install tauri-cli --version "2.13.1" --locked --root target\tools
powershell -NoProfile -ExecutionPolicy Bypass -File tools\build-installer.ps1
```

```bash
# macOS / Linux: bundles in target/release/bundle/
cargo install tauri-cli --version "2.13.1" --locked
tools/stage-ui.sh '{"build":{"frontendDist":"../../target/ui-dist"},"bundle":{"createUpdaterArtifacts":false}}'
cd crates/hex-app && cargo tauri build --config ../../target/ci-config.json   # --bundles app,dmg  or  appimage,deb,rpm
```

## 💬 Contributing

Bug reports, ideas and pull requests are welcome; [`CONTRIBUTING.md`](CONTRIBUTING.md) explains how to build, test and what a change should look like. Security problems go privately through [`SECURITY.md`](SECURITY.md). What changed in each version: [`CHANGELOG.md`](CHANGELOG.md).

## 📜 License

Free and open source under the [GNU GPL v3](LICENSE): use, study, change and share it; versions you distribute stay under the GPL with their source.
**Add-ons** may use any license, commercial too ([ADDONS-EXCEPTION.md](ADDONS-EXCEPTION.md)).
The name "Hex Launcher" and the logo are trademarks and not part of the GPL: forks are welcome under their own name ([TRADEMARKS.md](TRADEMARKS.md)).
Third-party licenses and Real-ESRGAN: [`THIRD-PARTY-NOTICES.txt`](THIRD-PARTY-NOTICES.txt). Store logos are from [Simple Icons](https://simpleicons.org) (CC0).
Facts about games are fetched on your computer and are not part of the program: Wikidata (CC0 1.0), Wikipedia (CC BY-SA 4.0), PCGamingWiki (CC BY-NC-SA 3.0).
Game and store names, covers and backgrounds in screenshots belong to their owners; the program ships none of them, they come from your computer or the stores.
CrossOver is a trademark of CodeWeavers; Hex Launcher is not affiliated with it, Whisky, Valve or any store.

<div align="center">
<br>
<sub>Made for friends who just want to press Play.</sub>
</div>
