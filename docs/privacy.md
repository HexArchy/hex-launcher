# What Hex Launcher sends, stores and changes

No telemetry, no ads, and no server of the developer that Hex contacts by itself. This page lists every host the code contacts, when, and
with what. When you add a request to the code, add it here.

## Without a sign-in

A game's *title* below means its name in your library.

**Hidden games** are never looked up in the background, whatever the feature: pictures, genres, trophies, play time, time to beat, places of saves.
When you open the page of a hidden game, it is looked up like any other. The accounts you are signed in to know which games you own anyway.
**Games you added yourself** may have a personal name. It is sent for pictures once, right after you add the game, and only while "Covers from the internet"
is "By number and title"; and when you open the game's page.
**Games of emulators** are looked up by their cleaned title like any other game; pictures in the background only when the emulator has no cover of its own. File names and folders are not sent.

| when | hosts | what is sent |
|---|---|---|
| Update check, 10 s after the start and every 6 hours | `github.com`, and where it redirects | nothing about you |
| Covers and backgrounds in the background, while "Covers from the internet" is on (default) | `store.steampowered.com`, `api.steampowered.com`, `*.steamstatic.com` | Steam app number; to `api.steampowered.com` up to 100 of them in one request |
| The Steam app of a game from another store, while "Covers from the internet" is "By number and title" (default) | `store.steampowered.com` | title |
| The same for what friends on other platforms play, with friends switched on | `store.steampowered.com` | title |
| Square and wide pictures of all games, Steam games too, same choice | `displaycatalog.mp.microsoft.com`, `store-images.s-microsoft.com`, `store.playstation.com`, `image.api.playstation.com`, `*.dl.playstation.net` | title, for installed Xbox games the name of their package too (to Microsoft) |
| Covers of itch.io games, while "Covers from the internet" is on | `img.itch.zone` | address of the picture |
| Genres and facts of the library, in the background | `store.steampowered.com`, `api.steampowered.com` | app numbers, store country |
| Age ratings on a child's page "Games for ...", for a parent and only while that page is open; pages Hex does not have yet, one after another, not for hidden games; kept with the other game pages | `store.steampowered.com` | app number |
| Game page; choosing pictures by hand | `store.steampowered.com`, `api.steampowered.com`, `*.steamstatic.com` | app number, or the title (or what you type) when there is none |
| Game page of a game that is not on Steam | `www.wikidata.org`, `*.wikipedia.org`, `commons.wikimedia.org`, `upload.wikimedia.org`, `thumb.wikimedia.org`, `store.epicgames.com`, `catalog.gog.com` | title, or the app number |
| Game page and update notes of VALORANT and League of Legends | `playvalorant.com`, `www.leagueoflegends.com`, `cmsassets.rgpub.io` | nothing about you |
| Trailers, when you play one | `video.*.steamstatic.com`, `cmsassets.rgpub.io`, `www.youtube-nocookie.com` | the video |
| "Mods" of a Steam game with Workshop items, when you open that page; the answer is kept for two weeks | `api.steampowered.com` | numbers of the Workshop items |
| Second screen of a game page, Saves, crossplay | `www.pcgamingwiki.com` | app number or title |
| Saves of an installed GOG game (which folders GOG's cloud carries), when you open them, and at the backup after playing if you switched that on; kept for 30 days | `remote-config.gog.com` | the game's public client number, the same for everybody who has the game; no account, no cookies |
| Trophies: the game page, after a session, and the Trophies screen while it is open (one game after another, never hidden games in the background) | `api.steampowered.com`, `steamcommunity.com`, `*.steamstatic.com` (pictures) | app number. Only while "Trophies" on the page of Steam is on (off by default), and always once you are signed in: the number of your Steam account too, or the profile you typed there; with your own Steam Web API key also that key |
| "What changed" on the second screen of a game page, only when you open it; kept for 6 hours | `api.steampowered.com`, `store.steampowered.com` (the same notes in the language of the interface), `*.steamstatic.com` (pictures inside the notes) | app number |
| "Guides and maps" of a game, only when you open it; kept for 14 days (Steam) and 30 days (Wikidata) | `www.wikidata.org`, `steamcommunity.com`, `store.steampowered.com` | app number, or the number of the game in Wikidata (for a game of another store, the title first, as on its game page); no account, no cookies |
| macOS: "On Mac" label. macOS and Linux: "Will it run here" for a game without a version for the system (what your PC is made of is compared on it and never sent) | `www.protondb.com` | app number |
| Wishlist opened: whether a wished game would run here. Pages Hex does not have yet, one in 15 seconds, at most 60 in a go; your PC is compared on it and never sent | `store.steampowered.com` (macOS and Linux also `www.protondb.com`) | app number |
| Store tab: 20 s after the start, every 6 hours, when a giveaway of Epic starts or ends (Epic alone), and when you use it; not while a game runs | `store.steampowered.com`, `api.steampowered.com`, `store-site-backend-static.ak.epicgames.com`, `store.epicgames.com`, `catalog.gog.com`, `www.cbr.ru` (exchange rates), `*.steamstatic.com`, `cdn1.epicgames.com`, `cdn2.unrealengine.com`, `images.gog-statics.com` (pictures) | store country, app numbers of the wishlist and, once a week, of up to 30 games you played most (to choose discounts; hidden games excluded), search text, title |
| Store tab: an item that came without a picture, at most 60 while Hex runs, only while "Covers from the internet" is "By number and title" | `store.steampowered.com`, `api.steampowered.com`, then the hosts of "Square and wide pictures" above | title of that item |
| Store page, while plati.ru is on (by default only in the CIS) | `plati.market`, `plati.io` | title |
| Wishlist import, when you ask for it | `api.steampowered.com`, `steamcommunity.com` | the Steam profile |
| Time to beat (off by default): game page, and the library in the background | `howlongtobeat.com` | title; in the background never hidden games or games you added yourself |
| AI pictures, when you download the component (about 45 MB) | `github.com`, and where it redirects | nothing about you |
| The setup of a launcher, only when you press Install in Hex's question | the company's own address, listed in [launchers.md](launchers.md) | nothing about you |
| Windows: WebView2 is missing or does not start | `go.microsoft.com`, `msedge.sf.dl.delivery.mp.microsoft.com` | nothing about you |
| New versions of add-ons: at most once a day, only for signed add-ons that are on and name an address, and when you press "Check now". Off in Settings > Add-ons > Updates | the one address the add-on names for its updates (its page there shows the host) | nothing about you: a plain request, the same from everybody. No list of your add-ons, no version, no id. The host sees that a Hex asked for this add-on, and your IP address |
| "Report a bug", when you press Send | `hexlauncher.hexarch.me` (the developer) | your text and the diagnostics report, see below |

Facts about games are fetched on your PC and are not part of the package: Wikidata (CC0 1.0), Wikipedia (CC BY-SA 4.0), PCGamingWiki (CC BY-NC-SA 3.0).
Hex is not affiliated with Valve or any other store.

## With a sign-in

Each access key goes only to the store it belongs to. You sign in on the store's own page; Hex does not see the password. If a store lets you
sign in with Google, Apple, Microsoft and so on, that provider's page opens too.

| store | hosts | used for |
|---|---|---|
| RetroAchievements, only with your own key (Settings, Launchers and accounts) | `retroachievements.org`, pictures from `media.retroachievements.org` | your name there and the key, the console and the number of the game; the checksum of a game file is compared on this PC and not sent |
| Steam | `steamcommunity.com`, `store.steampowered.com`, `login.steampowered.com`, `api.steampowered.com`, `*.steamstatic.com` | owned games, play time, trophies; friends if switched on; which games a friend has when you invite that friend |
| Epic Games | `www.epicgames.com`, `account-public-service-prod03`, `catalog-public-service-prod06`, `friends-public-service-prod` (`.ol.epicgames.com`), `library-service.live.use1a.on.epicgames.com` | owned games, play time, friends if switched on |
| GOG | `login.gog.com`, `auth.gog.com`, `embed.gog.com`, `users.gog.com`, `api.gog.com`, `galaxy-library.gog.com`, `gameplay.gog.com` | owned games, play time |
| EA (beta) | `www.ea.com`, `myaccount.ea.com`, `signin.ea.com`, `service-aggregation-layer.juno.ea.com` | owned games, play time, friends if switched on |
| Xbox | `login.live.com`, `user.auth.xboxlive.com`, `xsts.auth.xboxlive.com`, `peoplehub.xboxlive.com`, `images-eds-ssl.xboxlive.com` | friends only |
| itch.io (optional) | `itch.io` in your browser; `broth.itch.zone` for butler (about 11 MB, only after you start the sign-in); then butler's own requests to itch.io | owned games, installs, updates |

Accounts refresh shortly after the start and when you ask. Friends are off by default; when on, they refresh every 10 minutes, when the panel opens and when Hex comes back to the screen. The switch says that an invitation asks Steam for the games of the friend you invite; Hex asks only then, keeps the answer in memory for half an hour and sends no message by itself. Whoever had friends on before is asked with the first invitation. The title of a game a friend plays on another platform goes to `store.steampowered.com` for its picture, without the friend's name, only while "Covers from the internet" is "By number and title". The card that says you can join a friend is off until you switch it on in Settings, System, "Privacy"; it asks nobody anything more, the lists of friends say it already.

Add-ons can reach only the hosts their manifest names, and only after you allow it ([addons.md](addons.md)). An add-on's update address is read by Hex, not by the add-on.
Hex knows a catalogue of add-ons, but no build has one: nothing is asked for it. With one, Hex would read that one file once a day while an add-on is on (when it cannot be had, again after an hour, then with longer and longer pauses): it also says which add-ons must be stopped. The same plain request from everybody; which add-ons you have is compared on your computer. The switch of the line above turns it off.
The AI assistant server (MCP, Windows, off by default) opens no network port ([mcp.md](mcp.md)); what the assistant does with the answers is up to the assistant.
Hex on the phone (off by default) opens a page for your home network and nothing beyond it: no cloud, no account, no other server. A paired phone gets titles, covers,
play time, your notes, "Play next" and what is running, encrypted; never hidden games, sign-ins or settings. What this does not protect against: [phone.md](phone.md).
A screenshot or clip reaches a phone only when you send that one file with "To the phone"; the phone cannot look for others.
A phone you chose for it also gets a child's question (the name of the child's profile, the minutes played today, the wished game), only while the question waits and only in the home network.

The gallery reads the folders where Steam, Xbox Game Bar, NVIDIA, AMD, GOG Galaxy, Ubisoft Connect, Medal, OBS, emulators and the system put screenshots and clips. Names, sizes and dates go into a list on this
computer, small copies into its cache ("Temporary files" on the page Disk space empties it), favourites and "already looked at" into `media-marks.json` of the profile. From OBS and the system's own screenshot folder only files made
while a game ran that Hex counted are listed; the others are not even written down. Where Steam keeps moved recordings is read from its `localconfig.vdf`, and for this nothing else of that file. Nothing of this is sent anywhere. "Trim" saves a new clip beside the old one. A file is deleted only when you say so, and only into the recycle bin.
A game key typed into the search is copied to the clipboard when you choose its store, and the store's own page or window opens. Hex sends the key nowhere, keeps it in no history and no log, and shows it neither to a paired phone nor to add-ons. The clipboard keeps it until you copy something else.
Links you open (store pages, chats, guides) open in your browser or in the store's program. "Search the web" and the search for a trophy open `duckduckgo.com` there, with the title of the game
and the name of the trophy. "Open on the phone" shows the link on the paired phone, whose own browser opens it when you tap it.

## Which games run

Hex looks at the list of running programs to see whether a game it started still runs. With "Count time for games started without Hex" (Settings, System, Privacy, on by default) it also looks from time to time, while it is open or in the tray, whether a game of
your library was started elsewhere, and counts its time. It compares names and folders of programs with the folders of your installed games. About any other program nothing is shown, stored or logged. No program is opened, read or changed.
The result is a line in your play history. It stays on this PC; it leaves it only the ways the history always could and only if you turned them on: sync through your own folder, your paired phone. Hidden games are counted for you and named nowhere. Switched off, Hex counts only what it starts.
It is on by default because the history and the year would otherwise be silently wrong, and because nothing is read that Hex does not read anyway.

With "Watch how smoothly games run" (Settings, Screen and text, off by default, Windows only) Hex also asks Windows at which moments a game of your library showed a picture, while that game runs and only for it. From that it keeps a few numbers of the last time you played it: average, slowest moments,
stutters. They stay in your profile on this PC, go into no backup and no sync, and are deleted when you switch it off. The game is not opened or changed. Beside a protection against cheating nothing is measured.
Windows shows this only to accounts of its group "Performance Log Users". Hex puts yours there only after you say yes to a question about it, and to the one of Windows. From the next sign-in on every program of that account can read such data about how the
computer works, not only Hex. Switching off offers to give the permission back; Windows asks once more, and it ends with your next sign-out. Do that before you uninstall Hex: removing Hex does not.

With "Open Hex over games" (Settings, Hex over games, on by default) a press shows Hex over the running game. The game is not opened, read or changed, and beside a protection against cheating the overlay stays closed. With friends switched on, opening it asks the platforms who is online, as coming back to Hex does; Steam is asked when you press "join" or "invite", and an invitation goes to the clipboard of this PC and, if you then press "write", into the line of that chat; you send it yourself.
The browser there (Google, guides, community) opens pages only when you press so, and those sites then see you as in any browser. It has its own profile in `webview/beside-web`: cookies and sign-ins you make there stay on this computer, apart from the stores you connected. Hex keeps no history of it: the last page is remembered until the game ends. Pages cannot reach Hex.
"Discord call" there (off until you say yes in Discord, which asks when you connect it in Settings and once when you open Discord beside a game) talks to the Discord program on this computer, through Hex's application at Discord or one of your own that you make there. While a game runs, Hex learns from Discord which voice channel you are in, who is in it, who speaks, and whether your microphone and sound are on; it switches these and leaves the call when you press so. It asks for no messages and no servers.
Nothing of it is stored. To connect, Hex exchanges Discord's answer for a key at `discord.com`, renews the key there, and takes it back there when you disconnect. The key is in the secret store of your system, the number of the application in `discord.json`; both stay on this computer, in no backup and no sync.

In a child's profile the counting of time is always on and the watching is not there. What the time limit can do: start no game when the time is up, count the time of games of the library wherever they were started, say that the time is up, and tell the parent. What it cannot do: close a game (Hex does that only when you press "Quit game"),
see programs that are not in the library, or count while Hex is closed. It is an agreement with a reminder, not a lock; for a lock use the family settings of the system.

## The diagnostics report

"Report a bug" (Settings, System) has "Describe and send" and "Save the report to a file, send nothing"; both use the same report: version, system, number of games per launcher, settings, state of the sign-ins (not
names or keys), and the last 300 lines of the log. Of the settings only switches, numbers and fixed choices are written; of a collection, a
pinned game or a wallpaper only that there is one. In the log, game titles and ids, folders and files, names of people, accounts and computers,
e-mail and network addresses, links and keys are replaced (`crates/hex-app/src/scrub.rs`).

"Report a bug" shows the whole text before it is sent, together with your own words, which go as you typed them; exactly that is sent, or your
words alone if you choose so. "Save the report to a file, send nothing" writes a file; it is not sent anywhere. The replacing knows your library and the usual forms of
such data; look through the text all the same.

"Copy the game detection report" (in the same menu) is another text, for the clipboard only: it holds the **titles, ids and folders** of your
installed games, because that is what a fault in finding them is about. Account names are not in it. The log on your disk
(`logs/startup.log`) holds folders and ids too; Hex never sends that file itself.

## What is stored, and where

Everything is in the data folder (see the [README](../README.md#-faq)).

* Access keys of the stores and the optional keys of the Steam Web API and of RetroAchievements: `accounts.dat`, encrypted with Windows DPAPI, or with a key in the macOS Keychain or the Linux Secret Service.
  The sign-in windows keep the cookies of the store's site in their own browser profile (`webview/accounts/<store>`) until you sign out.
* **Exception: itch.io.** Its tool butler keeps the access key itself, **unencrypted**, in `itch/butler.db`. Hex closes that folder to other users of the
  computer and overwrites the key when you sign out. A program running as you can read it.
* PINs of profiles and the rules of a child's profile: `pins.json` (only a salted hash, never the PIN), `family.json` (chosen games and limits) and `family-time.json` (minutes
  played by day). They stay on this computer and are in no backup, sync file or diagnostics. A PIN guards the screen of Hex, not the files.
  A backup made in a profile with a PIN asks for that PIN before Hex shows or restores it on this computer. The file itself is not encrypted: whoever can open the folder can read it with
  another program, or change it so that Hex no longer asks. To know it again, a backup carries a random number of its profile (kept in `profiles.json`). On another computer, and after the PINs were reset, no PIN is asked.
* Backups, sync files and diagnostics hold no sign-ins or keys. Sync files are not encrypted unless you set a password (Settings, Phone and other PCs, Sync between PCs, "Protect with a password"): without one whoever can open the shared folder can read your games (hidden ones too), play time,
  collections, ratings, notes, wishlist, the names and pictures you gave to games, your Hex settings and the names of your computers. With one the cloud provider still sees how many files there are, how large they are
  and when they change ([SYNC.md](SYNC.md#the-password-of-the-folder)). The password itself is kept nowhere; the key made from it is in the secret store of your system. The full list of what is shared: [SYNC.md](SYNC.md).
* "Continue on another PC" (off by default) puts copies of the saves of those games into your shared folder, with the name of this computer and how long you played since the last copy. Without a password on that folder they are not encrypted: whoever can open it
  can read them. The name of the game and folders are not written there, a Steam account number only as a checksum; but who knows a game or a number can find out whether it is there. With a password they are sealed like the library; how many there are, how large and when they change can still be seen. A child's profile sends nothing.
* `xbox-products.json` holds the Microsoft Store numbers of the Xbox games that were ever installed here, so that their page opens at once. On this computer only: in no backup, sync file or report.
* "What to play?" remembers which games you put off and which it showed (`what-to-play.json`, on this computer only, never in sync or backup). "Forget what I skipped" in its second question deletes it.
* "Screen and sound" of a game keeps the name and the system id of the display, sound output and power plan you chose (`display-prefs.json`, also in backups, not in sync), and while such a game runs what was set before (`display-restore.json`; under Wayland with the places and scales of all displays). The diagnostics report has the modes, not the names.
* "Tell my other PCs what is installed here" (off by default) adds the ids of your installed games to this computer's sync file. No folders, files or sizes, and
  no hidden games: a game you hide later leaves the list the next time the file is written. Games you added yourself are in it, by their id. (The library data in the same file still
  covers hidden games, as said above.) Hidden games are not offered for the list of a streaming program either; one that is on it already goes when you next save that list.
* Playing from another PC: Hex reads from Moonlight's settings which PCs it is paired with and what they offer, never its keys. When you start
  a game there it asks that PC whether it is on. If not, a wake-up packet goes out, only inside your home network. A network card address you type is kept in `stream.json`.
* GeForce NOW: Hex looks whether NVIDIA's app is installed and, on Windows, at the names of the shortcuts to games you made in it (desktop and Start menu). It never reads the app's sign-in or data, and asks NVIDIA nothing.
* The picture at the end of "Your year in games" is drawn on this computer. "Save" puts it into `Hex Launcher` in your Pictures folder; "Copy" keeps the last one in the cache
  folder (`year-picture`) for the clipboard. It is never sent, and the year itself is worked out from the play log here.
* Sign-in transfer (off by default) puts a sealed file into the shared folder for up to three days ([SIGNIN-TRANSFER.md](SIGNIN-TRANSFER.md)).

## Files of other programs

"Collections and favourites from Steam" (Settings, the page of Steam) reads which games are favourites, hidden or in a collection there. This is read on this computer when you open that page or search for the setting; nothing is sent, and Steam's file is never written.

Hex reads the library files of the other launchers (of Ubisoft Connect's saves only the dates, to say when a game was last played). It changes them only for something you asked for:

| you ask for | what changes |
|---|---|
| Install, update or resume a Steam game in Hex | Steam is closed by its own exit, the game's `appmanifest_<id>.acf` is written, Steam starts again in the background |
| Pause a Steam download in Hex | no file; Steam is closed and stays closed until you resume |
| Move a Steam game | the game's folder, its manifest and workshop record; on Linux also its Proton prefix |
| Move an Epic game (classic launcher) | the game's folder, its and its add-ons' `.item` files, `LauncherInstalled.dat`; you quit the Epic launcher yourself |
| Uninstall a game | Hex deletes files itself only for itch.io games it installed; otherwise it asks the launcher, opens the game's own uninstaller or the settings of Windows |
| Switch the Steam account | `loginusers.vdf` and Steam's automatic sign-in (registry; `registry.vdf` on Linux and macOS) |
| Shortcut on the desktop (Manage game) | one file on your desktop per game you choose; its picture in Hex's own folder |
| Turn off Steam's overlay or Xbox Game Bar (Settings, Hex over games) | one line of `localconfig.vdf` for each Steam account on this PC (Steam is closed for it and started again) and three values of Xbox Game Bar in the registry; what was there before is kept and put back when you switch it off again |
| Take a screenshot (over a game, Windows) | a picture of the screen the game is on, into the captures folder of Windows on your PC; it is sent nowhere |
| Show Hex in your Steam library (Settings, Add-ons) | `shortcuts.vdf` and the `grid` folder of the signed-in account; only Hex's own entry and pictures; Steam is closed for it and started again |
| Restore a game's saves | the save files; the current ones are backed up first |
| Press Play on a game whose saves go on from another PC (off by default) | the save files; the current ones are backed up first |
| Show Hex, or single games, on other screens (Settings, Phone and other PCs, Playing from another PC) | the `apps.json` of the streaming program; only Hex's own entries |

Before a launcher's record is changed, Hex keeps a copy, writes the new file in one step and reads it back; a failure or a crash is rolled back. A file Hex does not
recognise is left alone and the store's own window is offered. Purchases, sign-ins and licence agreements stay with you. Hex never reads or changes a running game. It closes one only when you
press "Quit game", and ends it by force only after asking you.
