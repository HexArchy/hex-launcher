# Changelog

All notable changes to Hex Launcher. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow [SemVer](https://semver.org/).
The release workflow takes the GitHub release notes from the section of the tagged version, so every release needs a `## [x.y.z]` heading here.

## [Unreleased]

### Fixed
- Background art that is a logo, not key art: Epic games imported through Playnite (Fortnite) came with the title lettering as their "background", which showed as huge black-and-white letters across the screen. Every background picture is now checked for being a logo or wordmark (transparent cut-out, or almost only pure black / white with no colour) in the importer, the background art lists, the library and the screen itself; such a picture is dropped and the next candidate, or the blurred cover / square backdrop, is used. Earlier verdicts are re-made when a picture changes and for pictures cached by older versions.
- Games without a store background of their own (Riot, EA, GOG, Epic ...) get a wide one from the Xbox / PlayStation store by the same exact-title rules as the square art, before falling back to the blurred square.
- New games (any store, installed or not) get a title lookup on Steam and the art passes right after they appear, not at the next start; EA, Epic, GOG and Riot games without a cover are looked up too.
- Squares already on disk are applied at start instead of after the whole Steam art pass (tiles no longer show a cropped portrait cover meanwhile); the Xbox / PlayStation pass handles recently played and recently added games first.
- "Last played: Unknown" is no longer shown for a game with playtime but no known date: the row is left out. Riot games take their last launch from the Riot Client and game logs on this PC.

## [0.4.0] - 2026-12-13

Hex Launcher now runs on Linux and macOS as well as Windows, and recognizes third-party launchers such as the Minecraft ones.

### Added
- **Linux and macOS builds**: AppImage, deb and rpm packages for Linux (x86_64) and a signed, notarized dmg for macOS (Apple Silicon and Intel), with in-app updates on every platform. The Windows installer is unchanged. The WebView is set up per system: native window buttons on macOS, system fonts, image and addon protocols on all three systems.
- **New logo and app icons** for the app, tray, installer and macOS bundle.
- **Third-party launchers**: Minecraft appears as one game, whatever you play it with. Detected (only what is installed, no network): the official Minecraft Launcher (classic, Microsoft Store / Xbox, Linux, macOS), TLauncher, Prism Launcher, MultiMC, PolyMC, ATLauncher, GDLauncher, CurseForge, Modrinth App, SKLauncher, Lunar Client, Badlion Client, Feather Client, LabyMod Launcher, Technic Launcher and FTB App, on Windows, Linux and macOS. With several launchers, the tile asks which one and remembers the choice. Settings > Launchers has a new "Third-party launchers" entry that opens the list of what was found. The table of launchers is data, so other game families can be added later.
- **Heroic and Lutris libraries (Linux, macOS for Heroic)**: Heroic's Amazon and sideloaded games and every Lutris game now show up as their own launchers in the library and start through Heroic / Lutris. Lutris entries that run through Steam stay with Steam.

### Changed
- Windows display modes, game-pad haptics (HID and XInput), toasts, the UAC helper and the Vibepollo / Sunshine lookup moved into the platform layer (`hex_platform::windows`). Behaviour on Windows is unchanged.

### Fixed
- Home no longer looks washed out while the window is hidden or a game is running: the "quiet" state froze fade-in animations on their first frame, leaving tiles, top bar and art dim; they now land on their final state.
- Square tiles: a second source of genuine square art after Xbox (see docs/square-art.md); "Name (launcher)" tiles are looked up by the plain name.
- Home tiles without store art (Epic, GOG, third-party, Battle.net) now get the whole cover fitted inside the square over a blurred copy instead of a cropped cover; the square pass also runs (local only) when art download is switched off; README screenshots reshot with the square tiles.

## [0.3.0] - 2026-12-12

The big one: the launcher grows from a library screen into a small console-style home, and becomes extensible.

### Added
- **Friends** from Steam: who is online, what they play, jump to their profile.
- **Trophies**: console-style achievements with rarity tiers and icons; private profiles work after sign-in.
- **Account switcher**: several store accounts, switch from the profile menu.
- **Vibepollo big screen**: opens streaming sessions in big-screen mode.
- **Hydra and custom games**: add games from Hydra sources and any executable, shortcut or folder you pick or drop in.
- **Monthly stats**: play time per day, month picker, top games.
- **Haptics**: controller vibration in the interface on supported pads.
- **Motion**: calmer, smoother transitions (transform and opacity only), respecting "reduce motion".
- **Trailer player** on game pages.
- **Home rows**: Continue, Favourites, Recently added, Owned but not installed, plus rows from addons.
- **Addons framework**: sandboxed addons (rows, menu items, themes, settings, game lists) and **integration overrides**: an addon can replace a store integration, so forking is not needed. Documented in `docs/addons.md`; examples in `examples/addons`.
- **MCP for users**: an optional MCP server (off by default) lets your AI assistant look at the library and stats; starting a game always needs your yes in the launcher. **MCP for developers**: `hex-mcp-dev` lets coding agents build, drive and screenshot an off-screen selftest build.
- **End-to-end UI test framework** (`hex-e2e`): drives the real app over the DevTools protocol, with screenshots, layout, focus, i18n and console checks.
- **Repository and CI**: one CI workflow (fmt, clippy, tests on Windows/Linux/macOS, cargo-deny, cargo-audit, ESLint, UI tests), tag-driven releases with signed update artifacts, checksums and build provenance.

### Changed
- **OS adapter architecture** (`hex-platform`): Windows-specific code moves behind capability traits, the groundwork for Linux and macOS builds.
- **Security hardening** after an internal audit: absolute System32 paths, exact WebView2 bootstrapper check, restricted image protocol, launch scheme allowlist, custom games only from picked or dropped paths, image decoder limits, tighter CSP and navigation guard, test switches only in debug and selftest builds, safer elevated helper. Details in `docs/audits/`.

### Notes
- The Windows installer is not Authenticode-signed; SmartScreen shows "Unknown publisher" (see the README FAQ). Updates are verified with the project's updater key.
- 0.3.0 is built and published locally with `tools/release.ps1`; releases from 0.3.1 on are built by CI.

## [0.2.1]

Earlier versions (library of seven launchers, store tab, wishlist, accounts, auto-update) are described in the release pages on GitHub.
