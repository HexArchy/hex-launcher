# Changelog

All notable changes to Hex Launcher. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow [SemVer](https://semver.org/).
The release workflow takes the GitHub release notes from the section of the tagged version, so every release needs a `## [x.y.z]` heading here.

## [Unreleased]

### Changed
- **Discord call**: nothing to set up. Press "Discord" in the overlay: its window comes beside the game, and the first time Discord asks whether Hex may show the call. Discord does not let every account in yet; then you have its window, and nobody asks again and again.

### Fixed
- **Updates**: a new version found while Hex was in the tray or minimised is offered as soon as you open Hex, not up to ten minutes later.

## [0.6.0] - 2026-12-28

### In short
- One overlay over the game: friends, Discord call, trophies, volume. On from the start
- A browser beside the game: Google, guides, community. With the gamepad too
- Go to a friend, invite or write in a few presses
- Discord and Steam chat beside the game, and one press back into it
- Turn off Xbox Game Bar and Steam's overlay, and back
- Two screens (Windows): games and Steam open on the one where Hex is

### Коротко
- Один оверлей поверх игры: друзья, Discord, трофеи, громкость. Включён сразу
- Браузер рядом с игрой: Google, руководства, сообщество. И с геймпада тоже
- Зайти к другу, пригласить или написать в несколько нажатий
- Discord и чат Steam рядом с игрой, и обратно в игру одним нажатием
- Xbox Game Bar и оверлей Steam можно выключить и вернуть
- Два экрана (Windows): игры и Steam открываются там, где Hex

Hex over the running game. Hold View and Menu for half a second, or press Ctrl+Shift+H. To switch it off: Settings, Hex over games.

What to know first: Hex draws a window of its own; the overlays of Steam and Discord live inside of the game and stay there until you switch them off. It does not open over exclusive full screen, and never beside a protection against cheating, VAC included. The game still hears the gamepad, so pause it first. Discord shows the call only to an application of your own; the setting leads through making one.

Not tried: a real Discord account, a gamepad over large games on Windows, and Steam's overlay opened from Hex over a real game. Tell us what you see.

### Added
- **Two screens** (Windows): games, Steam and the other launchers open on the screen where Hex is, and the other one keeps what is on it. A window that comes up on the wrong screen is moved over at once. A game with a display of its own choice keeps it, and so does one in exclusive full screen. To switch it off: Settings, Screen and text, Full screen.
- **Hex over games**: a card each for friends, the call, trophies and today's play time; buttons for Hex, a screenshot, captures, volume and quitting. A child's profile sees no friends, call or chat.
- **Discord call**: who is in it and who speaks, your microphone, the sound of the others, and leaving. It connects only while a game runs.
- **A browser beside the game**: a search, guides and the community of the game, or any other site. Mouse, keyboard and gamepad, with a keyboard on the screen for it; Escape or Menu closes it and you are in the game again. The page you left opens again until the game ends. It has sign-ins of its own, and no page can reach Hex.
- **Beside the game**: the real window of Discord or Steam next to the game, and back to the game when you close it, or with the buttons that open the overlay. On a Mac the window opens where it was last.
- **Steam's overlay from Hex** (Windows): one button opens it over a Steam game, for a purchase or an invitation the game itself asks for. You can keep it and turn off the rest.
- **Screenshot** (Windows): a picture of the game without the overlay on it, in the captures of the game at once.
- **Your note** on the game, for reading over it.
- **Close Steam during games from other launchers**: off until you switch it on. Steam opens again after the game, and stays open while it downloads.
- **An invitation is typed for you** (Windows): "Invite", then "Write", and it stands in the friend's chat. You send it.
- **Turn off the overlays of other programs**: the Game Bar of Windows with one press, Steam's for all games with another, back to what was there before with the same switch. Hex says first what goes with Steam's: purchases, invitations and screenshots of Steam, perhaps a gamepad that works through Steam Input. Discord, NVIDIA, AMD and others keep their switch to themselves; Hex names those that run.
- **Light**: on Windows 3 MB of memory beside a game and 17 to 23 MB while it is open at 4K, on a Mac 8 and 40 MB. Closed, it draws nothing.
- **On a Mac** the overlay opens over full screen too, and asks for no permission.

### Fixed
- The window of Hex came back a little larger at each start, and smaller on a second screen with another scale.
- An arrow is no longer lost on a long title or a preview: Left goes to the way back at once.
- The store's grid shows the next games in full when a page is added, not half under the hints.
- "Your year in games" is no longer cut at the edge, and an empty home screen setup no longer offers Enter.

## [0.5.1] - 2026-12-26

### In short
- Mac: Epic games install, update, start and go away without another window
- Mac: launchers no longer take you out of Hex
- Mac: a library filter for games that run on it
- No more grey covers and cut-off logos

### Коротко
- Mac: игры Epic ставятся, обновляются, запускаются и удаляются без чужих окон
- Mac: лаунчеры больше не уводят из Hex
- Mac: в библиотеке есть фильтр игр, которые на нём работают
- Больше нет серых обложек и обрезанных логотипов

Mostly for the Mac: Hex does more by itself there, and the launchers stay out of sight. The pictures are fixed on all systems.

Tried on a Mac with Apple Silicon: one Epic game (install, going on after Hex was closed, start, return, removal) and Steam (installs from scratch, pause, start, return). Not tried: an update of an Epic game, Windows games and GOG through Heroic, Battle.net, Riot and itch.io on a Mac.

### Added
- **Epic games on a Mac without a launcher window.** Sign in to Epic once in Heroic, and the games you own there are in the library. Those with a version for the Mac are installed, paused, updated, started and removed by Hex itself with legendary, the open tool inside of Heroic; Heroic does not have to run. A Windows game still goes through Heroic's own dialog, where its Wine is chosen, and Hex shows the progress.
- **A filter "On Mac"** in the library: native, via CrossOver, with issues.

### Changed
- **Windows of the launchers stand over Hex.** Hex fills the screen on the desktop now, as on Windows, and no longer on a Space of its own, so a question of Steam or Heroic comes up over it instead of taking you away.
- **A Mac game in a window** gets the screen after 3 seconds instead of 12.

### Fixed
- **The page of a game that is not installed** stopped filling itself in when nothing was known about the game's requirements.
- **Downloads** opened from a game that is installed again stood on its old entry under "Recent" instead of the running download.
- **Grey covers and logos,** as on Battlefield 6. Steam's servers handed out empty grey pictures for a while; Hex no longer takes them and replaces the ones it has.
- **Logos cut off or unreadable.** A sharper logo was cut to the frame of the old one, and a black logo, as that of Cult of the Lamb, is now drawn light on the dark page.
- **The keyboard stays in Hex** while Steam is closed and started again in the background. Installing from scratch was tried with three small games.

## [0.5.0] - 2026-12-25

### In short
- Install, update and move games without leaving Hex
- More launchers and emulators in one library, screenshots and clips in one place
- Go on playing on another PC, and use your phone as a remote
- Child profiles: a PIN, chosen games and a time limit
- Calmer screens, quicker answers, new settings, a search in everyday words
- Twelve languages, reading aloud, larger text and touch

### Коротко
- Игры ставятся, обновляются и переносятся прямо из Hex
- Больше лаунчеров и эмуляторы в одной библиотеке, скриншоты и видео в одном месте
- Игру можно продолжить на другом ПК, а телефон станет пультом
- Детские профили: PIN, выбранные игры и время в день
- Экраны спокойнее, ответы быстрее, новые настройки, поиск обычными словами
- Двенадцать языков, чтение вслух, крупный текст и касания

Hex Launcher now installs, updates and moves games instead of only starting them, and goes with you to a second PC, a phone and a TV. Much of it was tested only with stand-ins. This version has never run on a real Linux computer or a handheld. On a Mac its window was opened and looked at, but not with a controller, sound or full screen. Installing and moving were tried for real with one small Steam game only.

Not tried for real: installs and uninstalls through other stores, running the setup of a launcher, redeeming a key, GOG games through Galaxy, returning to a running game or from a store's window, two PCs together (sync, saves, streaming), GeForce NOW, the phone page, emulators, most of the new launchers, mods, the screen and sound of a game, screen readers, the sleep timer and sleep after downloads, the new friends and trophies pages with real accounts, joining a friend, the line about stutters with real games, the notices of Windows, the messages about the controller, short presses and the vibration at each step with a real controller, a disk that is really full, the first start after 0.4.9, and a bug report sent all the way. The speed was measured with stand-ins too. Ten of the twelve languages have not been read by a native speaker.

**macOS, second build.** The macOS files of 0.5.0 were replaced on 25 December 2026, because installs, pausing and progress of Steam did not work in the first ones ([what changed](#050-macos-later-builds)); 0.5.1 has all of it and more.

### Added

#### Installing and disk space
- **Downloads.** Installs and updates of your stores on one screen, with the time left. Steam games are installed, updated, paused and resumed from Hex; Steam closes for a few seconds for that, and stays closed while a download is paused. Most other stores open their own window. "Update all" starts every waiting update, and Steam closes only once for it. When the connection drops, a Steam download waits instead of failing, and a real failure says what is wrong. Games you install or remove in Steam's own window, the Xbox app or the Microsoft Store appear in Hex, or leave it, by themselves.
- **The launcher a game needs.** If it is missing, Hex downloads the maker's setup, checks its signature and opens it: eleven launchers on Windows, Steam and Epic on a Mac. For the others, and on Linux, it opens the official page ([list](docs/launchers.md)).
- **The PC stays awake while something downloads,** except on battery, and can sleep or shut down afterwards. If a game is running by then, Hex asks first.
- **Disk space.** What each game takes on each drive, mods included. Uninstall from there, or move Steam games and games of the classic Epic launcher to another drive.
- **Will it run here?** One sentence before you buy or install, from the game's requirements and your computer, for VALORANT and League of Legends too. On Windows Hex also says when a game asks for Secure Boot or TPM 2.0 and it seems to be off. On a Steam Deck, a Steam Machine and SteamOS it goes by Valve's own rating.

#### Your library
- **More launchers.** Xbox app, PC Game Pass and Microsoft Store games, Amazon Games, Rockstar, VK Play, Wargaming, Lesta, HoYoPlay, Humble App, IndieGala, Game Jolt and Legacy Games on Windows; itch.io, Prism Launcher and MultiMC instances and Roblox on all three systems.
- **itch.io without its app.** After an optional sign-in Hex installs and updates your games with butler, itch.io's own tool (about 11 MB). butler keeps its access key unencrypted in the Hex data folder until you sign out.
- **More of your Steam library.** Installed playtests and games you played through the Steam family are there too, and games you played on another PC show when that was. On the page of Steam in the settings you can add your Steam favourites, hidden games and collections to Hex. Nothing changes in Steam, and it can be undone.
- **Emulators.** Games that RetroArch, Dolphin, PCSX2, DuckStation, PPSSPP, RPCS3, Cemu, Ryujinx and ES-DE already list become tiles. "Add a folder of games…" finds portable emulators and games without a launcher.
- **Mods.** Manage game shows what is installed (Steam Workshop, Mod Organizer 2, Vortex, r2modman and others), starts the game with or without it, and warns when a mod loader and an anti-cheat lie in the same folder.
- **Make it yours.** Your own name, pictures, rating and private note for any game, a choice of which store's copy starts (the game is found under each of its stores), games pinned to the front of Home, and a wallpaper or a screen saver from your own screenshots.
- **More filters and smart collections:** not installed, time to beat, size, rating, "Good for" a controller, one screen together or playing without network, and more. A smart collection keeps itself up to date.
- **Big libraries.** Sort by "Recently added", page from letter to letter with LT and RT, and change several games at once ("Select several"; `Ctrl Z` takes it back).

#### Playing
- **What to play?** A few of your games by the time you have and what you want. "Play next" beside it keeps up to ten games in your order.
- **Back to game.** While a game runs, its Play button and "Sound and power" lead back to its window. If you start another one meanwhile, Hex asks whether to close the first.
- **Sound and power** over any screen: volume, network, controller charge, a sleep timer, sleep, restart and shut down. `F10`, a click of the right stick, or the clock.
- **What stands in the way.** One line on the game page says when an update has to come first, the last install failed, room is missing or the game needs the internet. Without a network "What to play?" picks games that should work.
- **When a game does not work,** its page offers help, and the search finds that help too. Guides, wiki, maps and help with trophies open in your browser or on your phone. For an Xbox game it says when Windows seems to lack Gaming Services.
- **What changed, and where you left off.** The developer's update notes for games on Steam, VALORANT and League of Legends, in your language if they were written in it, with a mark where you last played. After three weeks away you see your last session, note, screenshots and trophies.
- **Screen and sound for each game.** Display, resolution, HDR, sound output and power plan change while the game runs and go back afterwards.
- **How smoothly a game ran.** After playing, one line says whether it stuttered. Hex asks Windows for that and does not touch the game; beside a protection against cheating, PunkBuster, GameGuard, XIGNCODE, nProtect and Ricochet included, it measures nothing. Windows only, off by default: "Watch how smoothly games run" under Screen and text. Windows may ask for permission when you switch it on; if you say no, everything stays as it was.
- **Screenshots and clips** in one place, from Steam, Xbox Game Bar, NVIDIA, AMD, OBS, emulators and others (fewer sources on macOS and Linux). Clips can be trimmed into a new file.
- **History and your year.** Every session is listed, and a wrong one can be shortened or removed. Games started outside Hex count too while Hex is open or in the tray, unless you switch that off. Each year and month has its own pages and a picture to keep.
- **More trophies and play time.** RetroAchievements with your own key, RPCS3 trophies from this PC, up to five pinned trophies a game, a hidden trophy shown when you ask for it, and the play time that Epic, GOG, EA, Heroic, Lutris and several emulators counted.
- **Questions of a store come to you.** When a store waits for an answer behind Hex, its window comes forward, and Hex returns when it is closed.
- **GOG games through Galaxy,** so that Galaxy syncs their saves. Windows only, off by default, in Manage game. GOG games with several ways to start show them by name in the launch options.

#### On another PC, a phone or a TV
- **Sync between your computers** through a folder you choose, such as OneDrive, iCloud Drive or Syncthing: library, Home, wishlist and most settings. Off by default, and not encrypted unless you set a password.
- **Continue on another PC.** Saves of Steam, Epic and GOG games can go through the same folder when the store does not carry them. If you played on both, Hex asks which to keep. Off by default.
- **Play from another PC** through Moonlight on this one and Sunshine, Apollo or Vibepollo on the other. **GeForce NOW** is offered when its app is installed.
- **Hex on your phone.** Scan a QR code, and a page in your home network is a remote and a keyboard, starts games on the PC and receives a screenshot you send. No app and no account. Off by default.
- **On a television.** Big-screen mode can start when a controller connects, full screen can go to a chosen display, and a margin helps when the TV cuts off the edges.
- **Backups.** Game saves by hand or after every game, as many copies as you choose in the settings, and your whole library in one file. Hex also looks in the save folder that GOG or Epic names itself. Store sign-ins can move to your next computer once, encrypted, with a code you type yourself.

#### Family and friends
- **A PIN** for profiles and hidden games, and **child profiles** that show only the games you choose, one by one, right from "Manage game" or up to an age, with minutes a day and an evening hour. The child can ask for more; you answer with the PIN or on your phone, and see how long and what was played in the last 7 days. After the evening hour games start again at 6:00. Hex never closes a game and sees nothing while it is closed, so this is a reminder rather than a lock.
- **Profiles can be renamed,** the main one too.
- **Write to friends, invite them, join them.** Hex prepares the text and opens the store's own chat; it sends nothing itself. If you invite from a game's page, that game comes first. If another game is running when you join, Hex offers to close it. Friends and invitations are switched on together; the card that says when you can join a friend has its own switch. Both are off at first.
- **Friends, easier to find.** A game's page shows who is playing it now and leads to that friend. You see when somebody was last online, can search a long list by name, and Epic friends appear under the name you gave them.

#### Store
- **Price history for every Steam game you look at.** A discount from an inflated price is marked, and the wishlist and the store page say until when a Steam discount lasts.
- **Redeem a game key.** Paste it into the search and choose the store: Hex copies the key and opens the right place. You confirm in the store.
- **Wishlist by release date,** with a message when a game comes out or is given away. Games you buy on Steam, Epic or GOG appear when you come back to Hex, if you are signed in.

#### Controller, touch and accessibility
- **Controller page.** Try buttons, sticks and vibration, choose the confirm button, and switch on quiet menu sounds. In store windows that Hex opens the controller works as a mouse; macOS asks for permission first. Hex tells you when the controller is almost empty or has disconnected.
- **Twelve languages.** German, French, Spanish, Brazilian Portuguese, Polish, Turkish, Ukrainian, simplified Chinese, Japanese and Korean join English and Russian.
- **Easier to see and hear.** Larger text and higher contrast follow the system at first, so text may look larger after the update. Screen readers are supported, and Hex can read the screen aloud. With one stick and one button you get everywhere and back: Left at the edge of a page marks the back arrow. By touch, hold a game for its menu and swipe from the edge to go back.

#### Windows, macOS and Linux
- **Windows:** a new setup program in all twelve languages. If this version is already there, it offers to open Hex first. The plain installer stays for scripts and winget.
- **macOS:** Mac shortcuts, a menu bar and trackpad scrolling. Hex finds CrossOver bottles in a folder of your own choice, and says when it still runs from the disk image or when macOS does not let it start by itself. **Linux:** the desktop's own file dialogs, games from `.desktop` files and AppImages, a choice of the Proton version, and a word when an anti-cheat is known to block Linux. Games from Heroic start without its window (Heroic 2.22 and later), and Heroic and Lutris tell when you last played.
- **Shortcuts.** A game can have a shortcut on the desktop, and Hex a place in your Steam library for Big Picture and Steam Deck.

#### Add-ons
- **Install from a file, get updates.** Choose a `.hexaddon` file, also with a controller. Updates of signed add-ons are installed when you say so, and the old version comes back if the new one does not start.
- **Easier to write an add-on.** `hex-addon` starts from eight templates, lists every mistake at once with its line, and tests an add-on under the same limits as in Hex.
- **Whole stores as add-ons,** a second version of the add-on API, and the command line tool `hex-addon` for authors ([guide](docs/addons.md)). Calls of the second API need `"apiVersion": 2`, and store start links are replaced by `game` and `play`.

### Changed
- **Play answers at once,** also right after a game. A start that takes long can be given up with "Stop waiting". Steam and the Riot Client are woken in the tray when needed.
- **Less waiting, less work.** The next game's picture is ready when you get to it, and prices, trophies and statistics open with what you last saw and then catch up. While a game runs, Hex stops drawing, and scans and pictures wait. Looking for running programs costs Hex far less of the processor on Windows 11, and pictures of installed and recently played games are fetched first. In a very large library, holding an arrow and typing in the search are smoother.
- **Calmer screens.** Home, library, store, game page, friends, trophies and downloads show less at once and put rare things behind "...". The store has no banner any more and one short list of prices. The bright background no longer flashes between two dark screens.
- **The library is near on Home.** Home shows up to eleven games, so the library behind them is in sight at once. Its menu adds a game or a folder of games. Pinned games always stay, and a game you just installed comes near the front, even if you bought it long ago.
- **New settings.** Start opens the Menu from any screen, with the settings beside it: eight tiles and eight entries. Each store has one page for its games, friends and trophies.
- **Back goes one step back,** in menus too, and from the Menu to the row you were on. The hints at the bottom say what each button does right there.
- **LB and RB (`Ctrl ←` and `Ctrl →`) switch the sections of the screen you are on.** On Home they still lead to the store. `F2` or View on Home opens "What to play?"; in the library it still opens the filters.
- **Search in everyday words.** It finds screens, settings and actions as well as games, and understands whole sentences, typing mistakes, the wrong keyboard layout and more names written in Cyrillic by ear. It opens the place and never does the thing by itself. `Y` or `Ctrl F` opens it from the menu, the settings and most other screens too, and Back returns there. Opened from the store, it shows the games of the store first. The store search also offers similar names when it finds nothing.
- **Safer questions.** Questions that remove or close something offer Cancel first. With a controller so does the question at the end of Home, which used to start on Minimise. What opens by itself takes no answer in its first moment.
- **Notices that lead somewhere.** Windows shows them under the name of Hex Launcher, no longer under PowerShell, and a click opens what they are about. The message about an installed game opens its page. If a store wants you to sign in again, the bell says so once.
- **A shorter first start.** Store sign-in and friends wait in the menu under "Finish setup". Without any launcher Hex offers to install one or to add a game. With a launcher but no games yet, it offers the sign-in first.
- **Sorting by name leaves out The, A and An:** The Witcher 3 stands under W.
- **Free games on time.** Hex asks Epic when a giveaway begins or ends, not only every six hours. Games imported from the Steam wishlist keep the date you added them there.
- **Hidden games are only in the "Hidden" tab,** and the library is always refreshed when Hex starts. The switches for both are gone.
- **Updates run inside Hex.** You see the progress, can hide it, and return to the screen you were on. After the update from 0.4.9 a card says once what is new and where Start leads now.
- **Privacy in plain words.** You choose whether covers are looked up by title, only by number or not at all, and you read a bug report before it goes.

### Fixed
- **"Report a bug" works again.** In 0.4.9 no report ever left the PC. If you tried to send one, please try again.
- **Hex could stay black** when the web engine that draws it stopped. It now comes back by itself.
- **The window no longer stalls for a moment** while friends or add-on data are being saved.
- **Games on a drive that was unplugged looked uninstalled.** They stay in the library, marked "Drive offline".
- **Games were missing or did not start:** Steam games that are not installed, Battle.net games, which only opened their page, and games that need administrator rights. The same goes for GOG games whose entry in Windows names no program.
- **Games vanished or had a wrong name.** Epic and Steam games stay in the library when the launcher's files cannot be read for a moment. Games of Epic's new launcher have their real names instead of letters and digits and stay while they are updated, and its add-ons are no longer listed as games.
- **Covers and backgrounds of new Steam games were missing.** Hex finds them again, and also shows new art when a game gets it on Steam. Pictures you chose yourself stay. A full disk no longer leaves half a picture or costs you the old one.
- **Game pages.** Reviews from Steam, facts from PCGamingWiki, some pictures from Wikipedia and the prices and descriptions from Epic were missing, because these services had changed or turned Hex away. Battle.net games that are also on Steam have a full page with description, screenshots and reviews, and games with similar names are mixed up less often.
- **Web links could open in Edge** on Windows although you had chosen another browser. They open in yours now.
- **Uninstall was offered only for Steam and GOG games.** It now works for Epic, Riot, Battle.net, EA, Ubisoft, Rockstar and Xbox games too, through the launcher, the game's own uninstaller or Windows.
- **Trophy pictures were missing without a Steam key,** and a game without trophies said that loading had failed.
- **Play time.** A session was lost when Hex or the PC stopped in the middle, sleep was counted as played, and games with a separate pre-launcher, such as Cyberpunk 2077, were counted wrongly.
- **Friends seemed to play for hours** after the connection was lost. An old status now disappears, and Hex asks again when you come back to it.
- **Hidden games** were looked up in the background, appeared in the statistics and came back when another launcher had them too. An AI assistant could also learn from the store search that you own one.
- **A poor or missing connection.** The sign-in page of a hotel network could sign you out of your stores, and games kept no cover for weeks after an evening without a network. When the internet returns, the store, friends, game pages and covers now fill in by themselves, on Windows also when only the line behind the router was down.
- **Signing out left something behind.** The Microsoft session could stay on the PC, so the next Xbox sign-in opened on the old account, and a copy of the friends list remained. Both go now, and Hex says so if the session cannot be removed yet.
- **A bug report could contain game titles and folders,** although it promised not to. Titles, folders, names and keys are now taken out.
- **Settings and lists could be lost** when their file was damaged or could not be read at start. Now one damaged entry no longer costs the whole list, and the data of add-ons survives a power cut. What was damaged is said once in plain words and stays behind the bell.
- **When an update failed,** Hex could stay half closed. The version you had now opens again.
- **Controller.** A short press was lost when a page was just opening. Vibration comes at once, also after a pause, and a step on Home no longer feels like hitting the edge. On Windows the screen no longer goes dark while you browse with a controller, the pointer stays hidden in full screen, and big-screen mode also starts from the tray with DualSense, DualShock 4 and Switch Pro controllers.
- **The selection got lost.** It could vanish in search when nothing was found, slip off screen in the details of a game, or scroll away behind an open screenshot or trailer. It stays where you see it now, and the card about a friend you can join no longer covers it.
- **Mouse and keyboard.** A double click on Home could start the game beside the one you meant, and the library jumped back when you used an arrow after the mouse wheel. Shortcuts such as `Ctrl F` did not work in the Russian and some other layouts. With `Tab`, two things could look chosen at once.
- **Setup.** WebView2 is fetched over a secure connection and runs only when Microsoft signed it, removing Hex never touches folders behind a link, and running the setup again no longer switches AI pictures or full screen back on.
- **Add-ons** could start or install games in some stores without the permission to start programs. Now they need your yes to the exact command. An add-on also no longer disappears when Hex is closed during its update.
- **Small things.** "Quit game" reaches games installed right in the root of a drive, rows on Home from add-ons and recommendations open, a shortcut with launch arguments can be added, "Start with Windows" respects Task Manager, a failed Xbox sign-in no longer blocks the next one, and scans no longer read whole Riot folders.
- **macOS and Linux.** Other users of the computer could read the library, history and logs. On Linux stores asked to sign in again when the keyring was locked at start, and Hydra games now start through Hydra. On a Mac Battle.net games are listed and start, and signing out of a store also ends its web session, so the next sign-in asks for the account again.

### 0.5.0, macOS, later builds
Second build:
- **Steam installs, pauses and resumes from Hex.** The game page shows the progress, and a game that is half downloaded goes on instead of being offered for install again. Tried with a real game on a Mac with Apple Silicon.
- **Steam stays behind Hex.** Starting, installing or checking a game no longer throws you out of full screen into Steam's window. It comes forward only when it asks something. When Steam comes up by itself while it prepares a game, Hex takes the screen back, and after the game you are in Hex again, not on the desktop.
- **No more questions that are not there.** Hex took windows that Steam keeps but never shows for a question and brought Steam to the front.
- **The launch screen sees the game's window** and gives way to it, also when it opens under Hex or on another Space, and it knows a game's own launcher from the game.
- **A Steam that hangs while it quits** no longer blocks Hex: Steam on a Mac sometimes stays in the list of programs after it has closed.
- **League of Legends** appears and starts through the Riot Client. Written from the client's known files, not tried with a real one.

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
