# Installing the launcher of a store

When a game needs a launcher that is not on this computer, Hex offers to install it: on Play or Install of that game, in Settings > Launchers and
accounts on the page of a store and behind "Add a launcher", and in the setup wizard. A computer without any launcher
or game gets the same offer as a list ("Install a launcher", `ui/js/parts/nolauncher.js`), beside "Add a game": in the setup, on the empty Home and in the
empty Library. It names what the table below has for this system and what is not here yet. When the launcher is there, the library is read again and the setup looks again
by itself. Nowhere else, and never unasked.

1. Hex downloads the company's own setup. The address and every redirect must be https on the hosts below; at most 700 MB, at most eight answers.
   The Play button of that game shows how far it is and leads to the row in Downloads. Without a network Hex says so instead of asking.
2. It checks who signed the file. Windows: Authenticode must be `Valid`, and common name **and** organisation of the certificate must both be the name
   below, whole, not a part of it. The same Windows call checks the repair of WebView2. macOS: the image first gets
   the quarantine mark a browser would set, so macOS checks the program again when the person opens it; without the mark it is not opened. Beside the one
   program nothing that runs may lie at the top of the image. Then `codesign` with the Developer ID team below and `spctl` (notarised, not withdrawn).
   Anything else is deleted and never opened. From the check to the start the file is held open so that nobody can change it, and right before
   the start everything else in its folder is removed (a setup would load a library that lies beside it).
3. It opens the setup's own window, without a single switch. Licence, permission and folder are between the person and that window. On macOS the
   disk image opens in Finder and the person drags the program.
4. While that window is open Hex looks every 3 s whether the launcher is there (the same check as in the library scan), then offers to go on with the game.

The file lies in `<data>/launcher-setups` and goes at the end, on cancel, on every failure, and at the next start when Hex was closed in between. After a
cancel with the setup's window still open it stays held until that window is gone.

A failure stands on top of Downloads, and its first action is the one that helps: free up space, the official page when the address is gone, try again
otherwise. After a wrong signature there is no "try again", only Close and the official page.

The PC stays awake (and "Sleep when downloads are done" waits) while a setup is downloaded and checked, and for at most an hour while its window is open.
A setup that waits to be opened holds nothing.

Code: table `crates/hex-downloads/src/clients/table.rs`, the way through it `service.rs` beside it, system part `crates/hex-platform/src/setups.rs`,
commands `crates/hex-app/src/getlauncher.rs`, page `ui/js/getlauncher.js`. A child's profile and add-ons cannot do any of it.

## Windows

Checked on 24 December 2026: each file was downloaded from its address, its signature read, and the file deleted. None was run.

| Store | Address | Further hosts (redirects) | Signed by | Size |
|---|---|---|---|---|
| Steam | `cdn.akamai.steamstatic.com/client/installer/SteamSetup.exe` | | Valve Corp. | 2 MB |
| Epic | `launcher-public-service-prod06.ol.epicgames.com/launcher/api/installer/download/EpicGamesLauncherInstaller.msi` | `epicgames-download1.akamaized.net` | Epic Games Inc. | 252 MB |
| GOG | `webinstallers.gog-statics.com/download/GOG_Galaxy_2.0.exe` | | GOG sp. z o.o | 1 MB |
| EA | `origin-a.akamaihd.net/EA-Desktop-Client-Download/installer-releases/EAappInstaller.exe` | | Electronic Arts, Inc. | 2 MB |
| Ubisoft | `static3.cdn.ubi.com/orbit/launcher_installer/UbisoftConnectInstaller.exe` | | UBISOFT ENTERTAINMENT INC. | 251 MB |
| Battle.net | `downloader.battle.net/download/getInstaller?os=win&installer=Battle.net-Setup.exe` | | Blizzard Entertainment, Inc. | 5 MB |
| Rockstar | `gamedownloads.rockstargames.com/public/installer/Rockstar-Games-Launcher.exe` | | Rockstar Games, Inc. | 106 MB |
| Amazon | `download.amazongames.com/AmazonGamesSetup.exe` | | Amazon.com Services LLC | 2 MB |
| itch.io | `itch.io/app/download?platform=windows` | `broth.itch.zone` and itch.io's own storage at `r2.cloudflarestorage.com` | itch corp. | 17 MB |
| Wargaming | `redirect.wargaming.net/WGC/Wargaming_Game_Center_Install_EU.exe` | `redir.wargaming.net`, `wds.wargaming.net` | Wargaming Group Limited | 5 MB |
| Lesta | `redirect.lesta.ru/LGC/lesta_game_center_install_ru.exe` | `redir.lesta.ru`, `lds.lesta.ru` | LESTA LLC | 4 MB |

Only the official page is opened, and Hex says so:

| Store | Page | Why |
|---|---|---|
| Xbox | its page in the Microsoft Store | the store installs it |
| Riot | `playvalorant.com` | one setup per game and region |
| VK Play | `vkplay.ru/launcher/` | validly signed, but by FRESH CODE - FZCO, which nothing public ties to VK |
| HoYoPlay | `hoyoplay.hoyoverse.com` | no address that stays |
| Legacy Games | `legacygames.com/gameslauncher/` | the address changes with every version |
| IndieGala | `www.indiegala.com` | signed with a certificate of its own making |
| Game Jolt, Humble, Prism Launcher | `gamejolt.com/app`, `www.humblebundle.com`, `prismlauncher.org/download/` | not checked |

## macOS

| Store | Address | Developer ID team |
|---|---|---|
| Steam | `cdn.akamai.steamstatic.com/client/installer/steam.dmg` | MXGJJ98X76 (Valve Corporation) |
| Epic | `launcher-public-service-prod06.ol.epicgames.com/launcher/api/installer/download/EpicGamesLauncher.dmg` | 96DBZ92D3Y (Epic Games International) |

GOG, Battle.net, EA, Riot, itch.io, Game Jolt, Prism Launcher, Heroic (also for Amazon) and CrossOver open their page. Both images were downloaded, marked, attached unseen and checked on a Mac
(macOS 27.2) on 24 December 2026; neither was opened in Finder. The full `--strict` of `codesign` refuses Epic's program because of Finder's notes on its files, so
only its check of links is asked for.

## Linux

Programs come from the distribution or Flathub, so Hex opens the page there: Steam, Heroic (also for Epic, GOG and Amazon), Lutris (also for EA, Ubisoft, Battle.net and Rockstar), Prism Launcher. For itch and Game Jolt it opens their own page.

## When an address or a name changes

The download ends with "The setup is no longer at its address" or "The file is not from the maker", and the official page is one press away. Then check the new
file as above (`cargo test -p hex-downloads real_addresses -- --ignored --nocapture` does it for the whole table and runs nothing) and change the line in `table.rs` and here.
