# Changelog

All notable changes to Hex Launcher. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow [SemVer](https://semver.org/).
The release workflow takes the GitHub release notes from the section of the tagged version, so every release needs a `## [x.y.z]` heading here.

## [Unreleased]

### In short
- Install, update and move games without leaving Hex
- More launchers and emulators in one library, one gallery for screenshots and clips
- Go on playing on another PC, and use your phone as a remote
- Child profiles: a PIN, chosen games and a time limit
- Calmer screens, quicker answers, new settings, a search in everyday words
- Twelve languages, reading aloud, larger text and touch

### Коротко
- Игры ставятся, обновляются и переносятся прямо из Hex
- Больше лаунчеров и эмуляторы в одной библиотеке, общая галерея снимков и видео
- Игру можно продолжить на другом ПК, а телефон станет пультом
- Детские профили: PIN, выбранные игры и время в день
- Экраны спокойнее, ответы быстрее, новые настройки, поиск обычными словами
- Двенадцать языков, чтение вслух, крупный текст и касания

Hex Launcher now installs, updates and moves games instead of only starting them, and goes with you to a second PC, a phone and a TV. Much of it was tested only with stand-ins, not on real devices. This version has never run on a real Linux computer or a handheld. On a Mac its window was opened and looked at, but not with a controller, sound or full screen. Installing and moving were tried for real with one small Steam game only.

Not tried for real: installs and uninstalls through other stores, running the setup of a launcher (the files were downloaded and their signatures checked), redeeming a key, GOG games through Galaxy, returning to a running game or from a store's window, two PCs together (sync, saves, streaming), GeForce NOW, the phone page, the emulators and most of the new launchers, mods, the screen and sound of a game, screen readers, the sleep timer and sleep after downloads. The new pages for friends and trophies were not tried with real accounts, nor the line about stutters with real games. That Hex answers faster was measured with stand-ins: made-up libraries and its pages in a test browser. Ten of the twelve languages have not been read by a native speaker.

### Added

#### Installing and disk space
- **Downloads.** One screen with the installs and updates of your stores, each with its picture, what is happening and the time left. Stopping a game that is partly downloaded asks first. Steam games are installed, updated, paused and resumed from Hex, and you choose a drive, not a folder; Steam closes for a few seconds for that, and stays closed while a download is paused. Epic games are installed through Epic's own window, GOG games through Galaxy's install window on Windows, Riot games are updated by starting the Riot Client in the background, and other stores open their own window.
- **The launcher a game needs.** If it is missing, Hex offers to install it: it downloads the maker's own setup, checks the signature and opens it. That covers eleven launchers on Windows, and Steam and Epic on a Mac. For the others, and on Linux, Hex opens the official page ([list](docs/launchers.md)).
- **The PC stays awake while something downloads,** except on battery, and can sleep or shut down when everything is downloaded: choose it in Downloads or in the system menu. A countdown comes first, and any button stops it. If the PC stayed on after all, Hex says why. A message says when a game is ready to play.
- **Move a game to another drive.** Steam games, and Epic games of the classic launcher; if the move fails, the game stays where it was.
- **Disk space.** What each game takes on each drive, mods included. You can uninstall a game or move it to another drive from there, and a drive that is too small for an install leads straight to it.
- **Will it run here?** One sentence before you buy or install, from the game's requirements and your computer. A wished game that is unlikely to run is marked.

#### Your library
- **More launchers.** Xbox app, PC Game Pass and Microsoft Store games, Amazon Games, Rockstar, VK Play, Wargaming, Lesta, HoYoPlay, Humble App, IndieGala, Game Jolt and Legacy Games on Windows; itch.io, Prism Launcher and MultiMC instances and Roblox on all three systems.
- **itch.io without its app.** After an optional sign-in Hex installs, updates and starts your games with butler, itch.io's own tool (about 11 MB, downloaded at that moment). butler keeps its access key unencrypted in the Hex data folder until you sign out.
- **Emulators.** The games that RetroArch, Dolphin, PCSX2, DuckStation, PPSSPP, RPCS3, Cemu, Ryujinx and ES-DE already list become tiles. Portable emulators are found with "Add a folder of games…", which also finds games without a launcher.
- **Mods.** Manage game → Mods lists what is installed (Steam Workshop, Mod Organizer 2, Vortex, r2modman and others) and starts the game with or without it. Hex warns when a mod loader and an anti-cheat lie in the same folder.
- **Copies of a game.** Choose which store's copy starts, split a tile or join two.
- **Your own name and pictures for any game,** a rating from 1 to 5 and a private note.
- **Smart collections and new filters:** time to beat, last played, size, unfinished, rating, and "Good for": controller, one screen together, together online, without network, my language. A smart collection keeps itself up to date.
- **Big libraries.** Sort by "Recently added", and in the order by name page from letter to letter with LT and RT.
- **Several games at once.** `Space`, `Ctrl`-click or "Select several" in the library; `Ctrl Z` takes a change back.
- **Arrange Home.** Pin games to the front, and see how Home will look while you sort its rows.

#### Playing
- **Back to game.** While a game runs, its Play button and the system menu lead back to its window.
- **How smoothly a game ran.** After playing, one line on the game's page says whether it stuttered, with the numbers on the second screen. Hex asks Windows for them and does not touch the game; beside a protection against cheating it measures nothing. Windows only, off by default: "Watch how smoothly games run" in the settings under System, Privacy.
- **What stands in the way.** One line on the game page says when a game has to be updated first and how long that takes, when the last install failed, when there is not enough room or when the game needs the internet.
- **What to play?** A few of your games by the time you have and by what you want: go on, start something new or play with friends. "Play next" beside it keeps up to ten games in your order, and the next one is offered when you complete a game. `F2` or View on Home.
- **Guides and maps** in the "..." menu of a game page: guides, wiki, maps and help with trophies, in your browser or on your phone.
- **What changed.** The developer's update notes on the second screen of a game page, for games that are on Steam, with a mark where you last played.
- **Where you left off.** After three weeks away from a game, its second screen starts with your last session, your note, your last screenshots and trophies.
- **Screen and sound for each game.** Manage game sets display, resolution, HDR, sound output and power plan while the game runs and puts everything back. What is offered depends on the system.
- **Trophies.** Pin up to five of a game. RetroAchievements shows trophies of emulated games with your own key, and those of RPCS3 are read from this PC.
- **Screenshots and clips.** One gallery by month or by game with favourites, from Steam, Xbox Game Bar, NVIDIA, AMD, OBS, emulators and others (fewer sources on macOS and Linux). Clips can be trimmed into a new file, a screenshot becomes the background of its game in one step, and HDR screenshots are shown on Windows and macOS.
- **History** lists each time you played, and a wrong session can be shortened or removed. A day in Statistics opens it at that day. Games started outside Hex count too while Hex is open or in the tray; that can be switched off.
- **Your year in games,** page by page in Statistics, compared with the year before, with a picture to keep. Every month has one too.
- **Play time counted by the store** for Epic, GOG, EA, Heroic and Lutris games, marked as such.
- **System menu** over any screen: volume and sound output, network, controller charge, sleep, restart and shut down. A sleep timer puts the PC to sleep in 30, 60 or 120 minutes, and asks first if a game is running. `F10`, a click of the right stick, or the clock.
- **Questions of a store come to you.** When a store waits for an answer behind Hex, its window comes forward once, and Hex returns when it is closed. A store window that pushes itself in front after a game is put behind Hex once.
- **Without a network** Hex shows a sign beside the clock, and "What to play?" picks games that should work.
- **GOG games through Galaxy,** so that Galaxy syncs their saves: "Start GOG games through Galaxy" in Manage game of a GOG game, on Windows. Off by default.

#### On another PC, a phone or a TV
- **Sync between your computers** through a folder you choose, such as OneDrive, iCloud Drive or a Syncthing folder. It carries your library, Home, wishlist and most settings. Off by default. The files are not encrypted unless you set a password.
- **Continue on another PC.** Game saves can go through the same folder with "Carry game saves to other PCs", for Steam, Epic and GOG games whose store does not carry them itself. If you played on both PCs, Hex asks which saves to keep, and the others stay in the backups. Off by default.
- **Play from another PC** through Moonlight on this one and Sunshine, Apollo or Vibepollo on the other; Hex can wake that PC. **GeForce NOW** is offered when its app is installed: Hex opens the app, or on Windows the shortcut you made there.
- **Hex on your phone.** Scan a QR code, and a page in your home network becomes a remote and a keyboard, shows your games, starts them on the PC and takes a screenshot you send. No app and no account. Off by default.
- **Move sign-ins to another of your computers** once, encrypted, with a code you type yourself. Off by default.
- **Backups of game saves.** Manage game → Saves makes a backup and puts one back; the current saves are copied first. One switch makes backups after playing for all games, and any game can differ from it.
- **Backup of your library** in one file. Before a restore Hex shows what would change and which programs it would start as games.

#### Family and friends
- **A PIN** for a profile and for hidden games. The PIN screens say how to go on when it is forgotten.
- **Child profiles** show only the games you choose, with minutes a day, an evening hour and other rules for free days. While you choose, Hex shows the age ratings Steam has and can mark every game up to an age. The child sees the time left, reads why a game does not start and can ask for more; you answer with the PIN or on your phone. Hex never closes a game and sees nothing while it is closed, so this is a reminder rather than a lock.
- **Write to friends, invite them, join them.** Hex prepares the text and opens the store's own chat; it sends nothing itself. It can also say whether your copy and a friend's play together. Invitations are off until you switch them on.

#### Store
- **Price history for every Steam game you look at.** A discount from an inflated price is marked, and deals say why they are shown.
- **Wishlist by release date,** with one message on the day a game comes out and one when it is given away.
- **Redeem a game key.** Paste it into the search and choose the store: Hex copies the key and opens the right place there. You confirm in the store.
- **Bought games appear by themselves.** When you come back from a game's page on Steam, Epic or GOG, Hex reads that account again, if you are signed in.

#### Controller, touch and accessibility
- **Controller page.** Try buttons, sticks and vibration, choose the confirm button and how far a stick has to move, see how to connect a controller over Bluetooth, and switch on quiet menu sounds.
- **Controller instead of a mouse** in store windows that Hex opens. On by default; macOS asks for permission first.
- **On a television.** Big-screen mode can start when a controller connects, full screen can go to a chosen display, and a margin helps when the TV cuts off the edges of the picture.
- **Twelve languages.** German, French, Spanish, Brazilian Portuguese, Polish, Turkish, Ukrainian, simplified Chinese, Japanese and Korean join English and Russian.
- **Easier to see and hear.** Larger text and higher contrast follow the system at first, so text may look larger after the update. Every screen has names for screen readers, and Hex can read the screen aloud. Texts stay readable over very bright pictures.
- **Touch.** Hold a game for its menu, swipe from the edge to go back. On a handheld the first start picks a text size that can be read.
- **Screen saver.** After some minutes Hex can show pictures of your games or your favourite screenshots; any button brings it back. Off by default.

#### Windows, macOS and Linux
- **Windows:** a new setup program with one screen, in all twelve languages; the plain installer stays for scripts and winget. "Shortcut on the desktop" in Manage game → Launch options starts one game through Hex, on macOS and Linux too.
- **macOS:** Mac shortcuts, a menu bar and trackpad scrolling.
- **Linux:** the desktop's own file dialogs, and games added from `.desktop` files and AppImages. Hex says when a game's anti-cheat is known to block Linux, and Manage game → Launch options changes the Proton version after copying the saves.
- **Hex in your Steam library,** with its own cover, for Big Picture and Steam Deck. You add it in the settings.
- **A short opening on the very first start.** Any button skips it.

#### Add-ons
- **Signed add-ons and updates.** Hex recognises an update of the same author, installs it when you say so and goes back to the old version if the new one does not start. A signed list can stop harmful add-ons; it belongs to a catalogue of add-ons, which this version does not have yet.
- **Whole stores as add-ons.** The second version of the add-on API brings stores, events and, if you switch it on, deals on Home. Authors get a page with a log and a check, and the command line tool `hex-addon` ([guide](docs/addons.md)).

### Changed
- **Play answers at once,** also right after a game, when Hex used to wait for the last one to end. A start that takes long can be given up with "Stop waiting", and if the game never appears, Hex offers another try and a check of its files.
- **Less waiting.** The picture of the next game is ready when you get to it, a store page opens with the price you just saw, and trophies, statistics and drives open with what they showed last time and then catch up. The start is calmer, and holding an arrow in a big library stays smooth.
- **Less work while you play.** Hex stops drawing behind a running game, and scans and pictures wait until it ends. In the tray it wakes about twice a minute.
- **New settings.** Menu and Settings stand side by side: eight tiles that lead to other screens, and eight entries such as "Launchers and accounts", "Screen and text", "Phone and other PCs" and "System". Each store has one page for its games, friends and trophies. Old names still find their place in the search.
- **Calmer Home.** A game without a logo shows its name once, an empty Home says only what to do next, and the system menu asks before it closes Hex.
- **Calmer library.** The order is chosen with the filters, one line says which filters are on, and store logos show only on the marked game and on games you own twice. Wide windows show more tiles in a row.
- **Hidden games are only in the "Hidden" tab of the library.** The switch that put them back into every list is gone.
- **The library is always refreshed when Hex starts.** The switch for it is gone.
- **Store without a banner.** Every section starts right under the tabs. A store page has one short list of prices with the other sellers folded, and a game that is free right now says until when and is claimed with the main button.
- **Wishlist.** Removing a game can be undone, with its target price, and the tile "Add games" holds the imports and the search.
- **Game page.** The name stands once and the facts keep their place. Back from the description returns to Play.
- **Friends.** A friend's page shows the face, the game and a few things to do, the rest is behind "...". To merge two accounts of one person, you pick from a list with likely matches first.
- **Trophies** start with your games and the latest ones. Rarity is written in words, and a cup stands only for a real grade or a finished game.
- **LB and RB (`Ctrl ←` and `Ctrl →`) switch the sections of the screen you are on,** for example in the library, the store, Statistics or between Menu and Settings, and stop at the first and the last. On Home they still lead to the store, and Back leads home again.
- **Manage game is in one place and shorter.** Names, copies, saves and launch options are there, and rare things are behind "More…".
- **Back goes one step back,** also from a page of the settings to where you came from.
- **A shorter first start.** Setup asks for the essentials; store sign-in and friends wait in the menu under "Finish setup". On a computer without a launcher it offers to install one or to add a game. With a controller it offers full screen.
- **`F2` / View on Home opens "What to play?"** In the library it still opens the filters.
- **Search in everyday words.** It finds settings, screens and actions as well as games, understands whole sentences, typing mistakes and names written by ear, for example "uninstall" with the name of a game. It opens the place and never does the thing by itself. Initials, Roman and Arabic numerals and the wrong keyboard layout work too, and a ring shows what `Enter` opens.
- **Safer questions.** Every question that removes or closes something offers Cancel first, and uninstalling asks the same way everywhere: the game, its drive and what happens next. Something that opens by itself takes no answer for its first moment, so a button you were just pressing decides nothing.
- **Updates are offered and shown inside Hex,** with the progress of the download. "Check for updates" in the settings under System looks for a new one. Afterwards Hex returns to the screen you were on and shows once what is new.
- **You read a bug report before it goes.** Exactly the text you see is sent, or only your own words.
- **You choose how covers are looked up:** by number and title, only by number, or not at all. The settings say that titles go to Steam, Microsoft and PlayStation, and to HowLongToBeat if you switch on the time to beat.
- **Add-ons say what they do.** Permission texts name exactly what an add-on may do and learn, and pressing an add-on opens its page instead of switching it off. For authors: calls of the second API need `"apiVersion": 2`, and store start links are replaced by `game` and `play`.
- **Failures are shown.** When something does not answer, the screen says so and offers to try again instead of loading forever or looking empty.
- **When Steam or the Riot Client is not running,** Play wakes it in the tray and says so on the launch screen.
- **The time of day** is written as your system writes it, with 12 or 24 hours.

### Fixed
- **Hex could stay black** when the web engine that draws it stopped. It now comes back by itself, asks for the PIN again, and asks you before a restart if a game or a download is running.
- **Games on a drive that was unplugged looked uninstalled.** They stay in the library, marked "Drive offline", and work again when the drive is back.
- **Trophy pictures were missing without a Steam key** since Steam changed its pages in December.
- **A game without trophies said that loading had failed.**
- **Steam games that are not installed were missing** when Steam keeps its app list in the new split form.
- **Battle.net games only opened their page in the client.** They start now, and games without an uninstall entry in Windows are found.
- **Games that need administrator rights did not start.** Windows now asks for permission.
- **Cyberpunk 2077 and other games with a separate pre-launcher** were taken for running or for closed while you were still in that launcher.
- **Uninstall was offered only for Steam and GOG games.** Hex now starts the removal itself for Epic, Riot, Battle.net, EA, Ubisoft, Rockstar and GOG games without Galaxy, and opens the right page of Windows for Xbox games. The launcher or the game's own uninstaller asks once more.
- **A play session was lost when Hex or the PC stopped in the middle,** and the time the PC slept was counted as played.
- **Hidden games** were looked up in the background, appeared in the statistics and came back when the same game turned up in another launcher.
- **A bug report could contain game titles and folders** in its log part, although it promised not to. Titles, folders, names and keys are now taken out.
- **Settings could be lost when their file could not be read at start.** Launch options, display choices, profiles and the data of add-ons were replaced with empty ones by the next change.
- **When an update failed,** Hex could stay half closed. The version you had is now put back and opens again, and an update no longer closes Hex for another user of the computer.
- **The installer fetches WebView2 over a secure connection,** runs it only when it is signed by Microsoft, and no longer installs it again when the fault is elsewhere.
- **Removing Hex or its old copy** never touches folders behind a link.
- **Add-ons and programs.** An add-on could start or install games in Epic, Ubisoft Connect, GOG Galaxy and Battle.net without the permission to start programs, and one that had the permission never could. Now it needs your yes to the exact command.
- **Add-on data.** An add-on disappeared with its settings when Hex was closed in the middle of its update, damaged settings were called restored when they were lost, and folders copied in by hand were not checked like packages.
- **Rows on Home** from add-ons and recommendations could not be opened.
- **Adding a shortcut with launch arguments did nothing.**
- **Every library scan read the whole folders of Riot games,** which could slow down a running game.
- **Start with Windows** ignored that it was switched off in Task Manager.
- **Running the setup again switched AI pictures back on** and, in big-screen mode, made Hex start in full screen every time.
- **An Xbox sign-in that failed unexpectedly blocked the next one** until a restart.
- **macOS and Linux:** the library, history and logs could be read by other users of the computer, and Hex could hang when a helper such as Lutris left a program running.
- **Linux:** all stores asked to sign in again when the keyring was still locked at start, and games from Hydra now start through Hydra. **macOS:** Battle.net games are listed and start through its client.

## [0.4.9] - 2026-12-15

Games with their own launcher (Fallout, Skyrim, The Witcher 3, Cyberpunk 2077, Baldur's Gate 3...) now start cleanly from Hex, games from Epic, EA, Ubisoft and Hydra are found on more PCs, store prices follow your region, and Hex Launcher is now open source under the GPL.

### Added
- **Copy the game detection report.** Settings → Launchers → "Copy the game detection report" (and a small link in the setup wizard when a launcher shows no games) copies a short text that says, per launcher, which folders and registry keys were checked, how many entries were read and which were skipped and why. Send it to the developer when games are missing. It holds paths and game titles only: no account names or tokens, and your user folder is written as `%USERPROFILE%`. The same report goes into the startup log after every library scan.
- **Price sources in Settings → Store.** Steam, GOG, Epic Games Store and plati.ru can each be switched on or off. By default they follow your region: outside the CIS prices come from Steam, GOG and Epic, and plati.ru (a CIS key marketplace) is off; in the CIS Steam, GOG and plati.ru are on, plus Epic where it sells. A source that is off is not asked for prices: GOG, Epic and plati.ru send no price requests, and switched off by hand no catalogue row either (Epic's weekly free games stay), and the Steam toggle only drops the Steam price block of the game page (the catalogue, wishlist and deals are built on Steam and keep its prices). The block of a source that is off disappears from the game page.
- **Epic prices on the game page.** The game is looked up in the Epic store for your country by its exact title; when found, its price is a real offer next to GOG and can be the best price.
- **Sign in with other accounts in GOG and EA.** GOG's Google, Steam, Discord and Xbox buttons and EA's Google, Facebook, Apple, Steam, Xbox and PlayStation buttons now open the provider's own page in a small pop-up of the sign-in window, and the sign-in finishes in Hex as usual. Only the providers each store offers are allowed, by their exact host names, and only in that store's window. Epic's provider buttons open the same way (VK was added for Epic). If Google refuses the embedded window, the window says so and names the other ways in.
- **Game facts for games bought outside Steam.** An Epic, EA, Ubisoft or GOG game the library has no Steam copy of is looked up in the Steam store by its title (™, ®, punctuation and edition names such as "Celebration Edition" do not count), then on Wikipedia without the edition name, then in the game's own store (Epic, GOG). "STAR WARS™ Battlefront™ II: Celebration Edition" now shows its description, screenshots and reviews. Answers are cached; a failed lookup stays quiet.
- **"Skip the game's launcher" in Manage game → Launch.** For games whose own launcher can be skipped with an argument (Cyberpunk 2077 and The Witcher 3 with `--launcher-skip`, Baldur's Gate 3 with `--skip-launcher`) the game can start at once. Off by default: for a Steam game Steam asks to confirm every launch with arguments.

### Changed
- On a first start the store region is your system's country (United States when it cannot be told), not always Russia. Saved settings stay as they are.
- **Hex Launcher is now open source under the GNU GPL v3.** Addons may still use any license, commercial too. The name and logo stay trademarks: forks are welcome under their own name ([TRADEMARKS.md](TRADEMARKS.md)).

### Fixed
- **Games with their own launcher were hidden under the launch screen.** Fallout, Skyrim, Oblivion, Morrowind, The Witcher 3, Cyberpunk 2077, Baldur's Gate 3, Paradox games and other games that open their own window with a Play button first: that window now comes above the launch screen, which waits behind it and says "Press Play in the game's launcher". Steam's question about launch arguments shows the same way. Anti-cheat boxes (BattlEye, EasyAntiCheat) still stay hidden.
- **A game started from its own launcher could open minimised.** During the launch the game's window is restored and brought to the front (twice at most).
- **Installed Epic, EA, Ubisoft and Hydra games were not found on some PCs.** Detection now covers every known install layout:
  - Epic: the launcher's data folder where the registry puts it (not only `ProgramData`), `LauncherInstalled.dat` for games whose manifest points at an old folder or is missing, games whose manifest lists no "games" category, and launchable add-ons.
  - EA app: the per-user download folder (`user_*.ini`), `Origin Games`, the `Electronic Arts` / `EA Games` registry keys, Origin's manifests, and uninstall entries of EA's installer without an install folder or installer data. Copies inside a Steam library are left to Steam.
  - Ubisoft Connect: `Uplay Install` uninstall entries when the launcher's own list lacks the game, and the per-user registry.
  - Hydra: downloaded games whose program has not been picked in Hydra yet (the finished download's folder counts; Play opens Hydra when the program is not clear).
  - Manifests written as UTF-16 are read.
- **The setup wizard counted a game found in two launchers only once.** Each launcher's row now shows all the games found in it.

## [0.4.8] - 2026-12-14

Games with an anti-cheat launcher (Marathon and other BattlEye or EasyAntiCheat games) now start as smoothly as the rest.

### Fixed
- **Marathon came back to the launcher right after Play.** The small "BattlEye Launcher" box was taken for the game's window; when it closed, the launcher thought the game had quit. Anti-cheat, bootstrap and crash-reporter windows no longer count as the game, and a Steam game ends only when Steam says so.
- **The launch screen could wait over a started game.** When the game's window opened under the launch screen without taking the foreground, the screen waited for its 75-second timeout. The game's window is now found wherever it is and brought to the front.

## [0.4.7] - 2026-12-14

Games start like on a console: press Play and the game's own art takes the stage, the game appears without a single store window in between, and when you quit you land back on the same tile.

### Added
- **Console-style launch screen.** On Play the launcher recedes, the game's backdrop comes forward with a slow drift and a light sweep, the logo rises to the centre with a glow, and the screen fades to black exactly when the game's window takes over. Steam's "Starting game" window, the Epic launcher, the Riot Client and anti-cheat splash screens stay hidden behind it. Works with gamepad, mouse and keyboard; with reduced motion it is a calm crossfade.
- **Seamless return.** When the game closes, the launcher comes back in front by itself: black, then the backdrop and logo, then the interface flows back in with focus on the game you just played and a short "Welcome back" with the session time.
- **The game window wins over store clients.** If the Riot Client, the Epic launcher or Steam pops up over a game that has already opened, the game's window is brought back in front (only during the launch, like Alt+Tab; nothing is moved or hidden, and the game's process is never touched).
- The same launch and return on macOS and Linux (game running and closed is read from Steam's own state and the list of running programs).

### Fixed
- **"In game" stayed on the Play button** for a few seconds after a game was closed.
- **Epic games installed by the new per-user Epic launcher** (for example Fortnite) were not found.
- **The Windows "working in background" cursor flickered** while a game was starting; the cursor is hidden on the launch screen until the mouse moves.
- A dry run of a Riot game no longer starts it for real through the Riot Client.
- The weekly Epic giveaway is shown for Russia and Belarus too, and their Epic store prices come from the Kazakhstan list instead of the US one.

## [0.4.6] - 2026-12-14

Riot games always go through the Riot Client, the store shows prices in your currency and country, and a bug can be reported from inside the launcher.

### Added
- **Report a bug** in Settings > Data and in the help menu when a game does not start or something fails: describe what happened and the diagnostics report (version, system, settings and the end of the log, no keys, passwords or game list) goes to the developer. Saving diagnostics now also offers to send them. Nothing is sent without that press.
- **Store country and currency.** The store region list now has every Steam region, Uzbekistan included, with search; prices can be shown in any currency (converted at the Central Bank of Russia rate, marked with ≈). By default the region is your system's country and the currency is that region's Steam currency.
- **"More from the developer"** on a store game page, after the similar games.
- **Volume slider in trailers** (mouse, wheel, keyboard and gamepad); the level is remembered.
- **A Back button for the mouse** on the game page and the store page.

### Changed
- **Riot games bought or installed through Epic open through the Riot Client**, and when both copies exist the Riot one is used. The game page takes its details from Riot.
- **Riot games start through the Riot Client's own local API** when the client is running, so Play really starts the game instead of only showing its page.
- **Playtime counted only by Hex Launcher is labelled "Via Hex Launcher"** and hidden when nothing was counted, instead of saying "Not played" for a game with hundreds of hours.
- **Settings pages read more clearly:** section headings in small capitals, row names stand out from their explanations, store settings are grouped into Prices and Catalogue.
- **The installer installs for all users (Program Files)** and asks for administrator rights; an older per-user copy is removed and its shortcuts re-pointed.

### Fixed
- **VALORANT showed 72 MB:** the size of Riot games is now measured on disk instead of taken from Epic's small launcher entry.
- **Riot games are found even without the Riot metadata files** (from the client's own install list and Windows uninstall entries), also in folders with non-Latin names.
- **Store tiles lost their art after the game's page was opened:** pictures that failed once are still tried last instead of being dropped.
- **Epic sign-in with Google, Apple, Facebook, Xbox, PlayStation, Nintendo, Steam and LEGO** works with every country version of their sign-in sites.

## [0.4.5] - 2026-12-14

Games outside Steam get real pages, Epic accepts Google and Apple sign-in, Riot games start reliably, and the launcher explains itself: the Play button says what it is waiting for, errors offer a way out, search forgives typos.

### Added
- **Signing in to Epic with Google, Apple, Xbox, PlayStation and the other accounts Epic offers.** Their sign-in pages now open inside the Epic sign-in window instead of being refused with "signing in through another site is not possible here".
- **VALORANT and League of Legends get a full game page.** These games are not on Steam, so the page used to say "no data in Steam"; the description, pictures and trailers now come from the official Riot site (cached for 3 days).
- **Other games that are not on Steam get a game page too** (Minecraft, Battle.net, EA, Ubisoft, Xbox games and games no longer on Steam): Wikidata finds the game by its title and gives developer, publisher, release date, genres and a picture; the intro of its Wikipedia article is the description. The page names the source. Looked up once per title and cached for two weeks.
- **The Play button tells what is going on.** "Launching..." turns into "Waiting for Riot..." (the launcher that is starting the game, with a small spinner) and after a minute into "Not starting?", which opens help: open the launcher, save diagnostics, stop waiting. A start that fails opens the same help instead of a toast.
- **Errors come with a way out.** A failed library refresh, sign-in, account sync, install or launcher start opens a small menu with the one useful action first (Try again, Get the launcher), then Save diagnostics and Close.
- **Search forgives typos and Cyrillic.** "майнкрафт", "minecarft" and "форнайт" find Minecraft and Fortnite; close matches come after exact ones. The last few searches that led to a game are offered as pills while the box is empty.
- **The first run ends with what was found:** launchers with their game counts, signed-in accounts and whether a gamepad is connected.
- **Motion:** a tile's cover flies into the game page when a game is opened from the library or search; tiles of a newly opened screen come in one after another; menus grow out of the button they belong to; the background art drifts a few pixels with the mouse or the focused tile. All of it is off with reduced motion.

### Changed
- **Esc on the home screen opens its small "minimize / close / stay" menu under the right end of the top bar**, where a window's own controls live, instead of a plate in the middle of the background.

### Fixed
- **Riot games start even when the Riot Client was not ready.** The client drops the launch request while it is starting, updating or signing in and just shows its own page with the Play button; the request is now sent again a few times until the game is up.
- **Every launch is written to the diagnostic log** (program, whether it was found, the store's own arguments, the result), so "the game did not open" on a friend's PC can be explained from "Save diagnostics". User-typed launch options are not written.
- **Installing into a protected folder no longer fails with "cannot open file for writing".** The installer works without administrator rights (it installs for the current user), so a folder such as `C:\Program Files` picked on the folder page could not be written. The chosen folder is now tested before anything is copied; when it is not writable the installer says so and installs into the usual per-user folder (`%LOCALAPPDATA%\Hex Launcher`) instead.

## [0.4.4] - 2026-12-13

A stability release: Steam no longer looks offline after a busy minute, the controller survives errors, and many small races are gone.

### Fixed
- **Steam no longer looks "offline" for a minute after a busy background pass.** When the app's own courtesy budget for Steam ran out, the network layer took that for a dead host and refused every Steam call for 60 s, search and game pages included. The budget now has its own error and pauses nothing.
- **Gamepad no longer goes dead after an error**: a command that failed stopped the controller polling until the window was hidden and shown again. One failing screen also no longer stops the others from updating.
- **Home recommendations no longer loop** asking the catalogue over and over when it is offline or has nothing: an empty answer waits a minute.
- **Redirects are followed again.** With redirects switched off in the HTTP client, a 3xx answer came back as an ordinary success and its empty body was read as the page or the picture: store data then looked missing and a Steam picture was recorded as "no art" for days. The store, the art downloads and addon downloads now handle a redirect as one.
- **No false "start hangs" box on a slow start.** The start-up watchdog no longer shows its blocking message after 25 s without a window (a slow disk, antivirus, a first start with a big library); that moment is only logged, and the message appears only if there is still no window after 90 s.
- **Store page**: art of a page opened earlier no longer shows on the next one opened from Home; a wishlist or "not interested" answer that lands after you moved to another page no longer changes that page; a backdrop that fails to load falls back to the blurred tile art instead of a plain screen.
- **Trophies**: a slow older answer no longer overwrites a newer one, a failed refresh keeps the overview on screen, and a game's trophy list never shows another game's trophies after a quick switch.
- **Friends**: the panel's "nothing changed" check works now (it compared the refresh time too); the Web API key is tried only when Steam answered with something unreadable (not after a dropped line or a 429); a platform skipped because a library sync was running is tried again soon instead of in 10 minutes; "Open game" goes Back to the Library when opened there.
- **Wishlist price history is no longer wiped** by one Steam answer in another currency.
- **Saving files on Windows is sturdier**: a save that met a file held for a moment by antivirus or the indexer is retried, and two saves of the same file never share a temp file. Busy flags (first preparation, trophy scan) are cleared even if the work fails, and a cache entry dated in the future is no longer taken as fresh for months.
- **Time to beat and PC Gaming Wiki blocks no longer vanish for 10 minutes** for every game when the app's own request budget for that site runs out; only a real failure pauses the site. A cached entry written by an older version that no longer reads is fetched again instead of hiding the block for up to 30 days.
- **Store names and descriptions refresh** after 30 days instead of staying as first cached (the old text is kept if the refresh fails).
- **The MCP activity log is no longer rewritten on every call** once full: it grows to twice its size and is then cut back in one go, through a temporary file, so a crash cannot leave it empty.
- **Game details** ask again for your own screenshots and for friends who are playing after two minutes, refresh the trophies when the same game's details are reopened, and keep at most the last 160 games in memory.
- **A setting that could not be saved goes back** to its old value on screen (with the "could not save" note) instead of looking saved until a restart.
- A game's title logo that failed to load once is tried again later instead of never in that session.
- The friends panel no longer moves the ring back to the first friend after you moved it, and finding friends' games in the library uses an index instead of comparing every title with every friend.
- The store home asks once more after a change made while it was loading (a wishlist add right after the window regained focus) instead of showing the older answer.
- A game page whose game left the library while open (its source switched off) goes back instead of keeping a Play button that does nothing.
- Addon background tasks wait while a game is running. Holding an arrow at the edge of a long list no longer re-measures every element each time.
- The Store tab no longer redraws all its tiles on every library update while it is not on screen; the rotating backdrop never runs two timers after switching back to the window.

## [0.4.3] - 2026-12-13

A game page with more to it, a full trophy list per game, Down on Home for the game's info, and steadier friends.

### Added
- **Time to beat on the game page**: a "To beat" cell in the details row (HowLongToBeat, story to completionist, e.g. "12–40 h"; hover for each figure). Shown only when known.
- **Friends in this game**: under the trophy line, the friends who are playing this game right now, with their avatars; a click opens the friends panel. Taken from the friends list the app already has, nothing extra is asked.
- **A full trophy list for every game.** The trophy line on the game page, the summary card and any trophy card open it; in Settings > Trophies a game or a recent unlock opens it too. Categories (all / earned / not earned), the four rarity tiers as filters with their counts, and a sort (newest, rarest, most common, by name). Mouse, keyboard and controller (LB / RB switch the category).

### Changed
- **Down on Home shows the game's info** (description, media, reviews, trophies...), like on a console; Up comes straight back. On the "all games" tile Down opens the Library.
- The list of rows under the hero (Continue, Recently added, ...) and its Settings page are gone from the interface. A newly found game is now focused on Home instead.
- **A single click on a Library tile opens the game** (it used to only move the focus; double click started it).
- Rotating backgrounds change a bit faster: first after 12 s, then every 15 s, with a 2 s dissolve.

### Fixed
- **Friends: steadier Steam list.** A short Steam Web API hiccup (dropped connection, 5xx) is tried again twice before giving up, a 4xx is no longer reported as "no connection", and with a Web API key set the key is used as a second route when the sign-in route fails. The reason of a failure goes to the log (no tokens).
- **Friends panel no longer jumps or blinks**: hovering a row does not scroll the list, a refresh with nothing new does not rebuild it, a library scan does not reload every row, and avatars / game art already shown appear at once.
- **Store search answers sooner**: after the Steam search itself, prices / release dates and the art lookup now run side by side instead of one after another.
- **A store page opened from a tile or from search shows that game's art at once** (backdrop and tile) instead of the previous backdrop and an empty tile while the page loads; Steam pages opened from elsewhere use Steam's standard art.
- **Store: "recently viewed" tiles of Epic games have their picture** (from the free-games list already on disk); any owned game the store has no picture for falls back to the library's art.

## [0.4.2] - 2026-12-13

The first release for **macOS** (Apple Silicon and Intel) and **Linux** next to Windows. All three update themselves from now on.

### Added
- **macOS and Linux builds.** `HexLauncher-x.y.z-darwin-aarch64.dmg` and `-darwin-x86_64.dmg` (signed with an Apple Developer ID and notarized, opens without warnings, macOS 11+), and `AppImage`, `deb` and `rpm` for Linux. The in-app updater now covers macOS and the Linux AppImage too: updates are signed with the same project key as on Windows.
- **macOS: Windows games through CrossOver or Whisky.** Every bottle is found by itself (CrossOver and CrossOver Preview, Whisky). Steam for Windows inside a bottle lists its games with Steam art and store data; the Start Menu and Desktop shortcuts list the rest (uninstallers, documents and store clients left out). They appear in a new CrossOver row and start with one click through the bottle's own Wine. The row is shown only when it has games.
- **macOS: "On Mac" in the game's info card**: *native* (Steam lists a macOS build), *via CrossOver* (already in a bottle, or ProtonDB platinum / gold), *with issues* (silver / bronze) or *won't run* (borked). ProtonDB summaries are fetched once per game, slowly in the background, and cached for 7 days ("no reports" too).
- **macOS: Home shows the games that can run on this Mac**: native ones, installed ones and, once CrossOver is installed, the Windows games that run well in it. The Library still lists everything.
- **macOS: controllers and Game Mode.** Settings > Controller lists every controller the system sees (Xbox, DualSense, DualShock 4, Switch Pro, MFi) with its charge. The app declares Game Mode support: full screen it may get CPU / GPU priority and lower Bluetooth latency for controllers, and controllers stay with the app.
- **macOS: your own games** can be picked in the standard Open panel, and `.app` bundles are started through Launch Services. **Real-ESRGAN** art upscaling works on Mac (the downloaded build includes MoltenVK, so the Vulkan check no longer blocks it).
- **Rotating backgrounds.** Staying on a game slowly cycles its backdrop through its other good key art and Steam screenshots (the 4K original on dense screens): first change after 20 s, then every 24 s, as a calm 2.4 s dissolve with a slow push-in. Small pictures, strips and wordmarks are skipped; never with reduced motion, while a game runs or with the window hidden, and a library refresh no longer restarts it.

### Changed
- **The Store opens about twice as fast.** Its home appears as soon as Free games, Deals and their art are ready, instead of after the whole background pass (catalog rows and wishlist prices follow in the same pass), and opening the Store no longer starts a second pass while one runs. Steam calls from several threads now overlap instead of queueing behind one lock (spacing 400 → 200 ms in the foreground, 900 → 600 ms in the background; the 5-minute caps are unchanged). A game page fetches region prices, Steam facts, GOG and key-shop offers side by side (Counter-Strike 2, cold: 4.6 s → 2.2 s).
- **Art for every store**: Steam title matches understand edition names ("Grand Theft Auto V" → "… Enhanced", "Disco Elysium" → "… The Final Cut"), while sequels, soundtracks and bundles are still refused; titles that missed before are looked up once more.
- **The store cache stays bounded**: files not used for 60 days are removed (games that left the library, old store pages, reviews); store data of library games is kept.
- Texts that named Windows say "the system" on macOS and Linux ("Start with the system").
- README (English and Russian) rewritten for Windows, macOS and Linux.

### Fixed
- **macOS: the window showed "asset not found: index.html"** instead of the app: the build step that copies the UI used a GNU-only `install -D` and the error was swallowed. The UI is now copied portably, and the build fails if `index.html` is missing.

## [0.4.1] - 2026-12-13

### Fixed
- **Store search, game pages and prices could hang or show "No price in your region"**: background work (art warm-up, refresh, tile art lookups) used up the Steam call budget the user's own actions needed. Background calls now have a separate, smaller budget.
- **Controller rumble only on one side**: several patterns drove only the left (or only the right) motor, and the Soft level dropped small values to zero. Every pattern now drives both motors on every level.
- **Trophies screen was empty** ("No trophies yet", even after Refresh) for people whose Steam profile is private or whose sign-in was refused: trophies came only from the network. They are now also read from the Steam client's own files on this PC (`appcache/stats`: what you earned, names, icons, hidden flags, in your language), with no sign-in and no key, for the signed-in account or else the Steam user that signed in last. Rarity tiers still come from the public percentages when online. Games with stats but no recorded playtime are listed too, a cached "no trophies" answer no longer hides local data, a refused token no longer stops the scan, and the empty-state text says where trophies are read from.
- **Store tiles without a picture**: Deals (and Wishlist) used guessed Steam art addresses that 404 for newer games (for example "Dirt Town"), and the tile stayed an empty box for many seconds while the fallbacks were tried. Deals now use the addresses Steam itself returns, every Steam tile resolves its real art, a tile always shows a generated title placeholder until its picture loads, and a title with no working art is looked up in the store search. After Steam and GOG the lookup also tries the Xbox and PlayStation Stores by exact title.
- **Steam hardware (Steam Frame, Steam Machine, ...) in Catalog rows** no longer shows as "Free", and a game repeated in one row is shown once.

### Added
- **Drag to scroll** with the mouse on every horizontal row (Store, Home, game page), with inertia; a drag never opens the tile under the cursor.
- **Background warm-up**: after start, when idle, the Store (Deals, Free, Wishlist, Catalog rows), Home rows and the next game backdrops are fetched and decoded ahead, bounded in memory, paused while a game runs, off with "download art" off.
- **Gamepad plus mouse no longer fight over the input mode.** The mode (mouse, keyboard, pad) now switches only on deliberate input: a button, a key, a click, the wheel, mouse travel of 10+ px, or a stick pushed past 0.5 (right-stick drift and sensor jitter are ignored), with a short cooldown. Hover no longer steals the focus unless the mouse really moved, so tiles sliding under a still cursor stay quiet.
- **Button hints match the controller**: PlayStation (Cross, Circle, Square, Triangle, L1/R1, L2/R2), Xbox (A/B/X/Y, LB/RB, LT/RT) and Switch-style (L/R, ZL/ZR) glyphs follow the pad in use (Gamepad API id, vendor id, or the HID scan) and change live; the keyboard shows key caps. Glyphs are SVG, so the letters sit exactly in the middle of their circles and pills.
- **Hint bar** is centred and has its own strip: the Store, Catalog and Library lists scroll their last row fully above it.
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
