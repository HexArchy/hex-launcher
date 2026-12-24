# What travels between PCs

The wish: sit down at the second computer and everything is as on the first. What says something about **you** travels; what says something about **one computer** stays. Sync is off until a shared folder is chosen, and needs no server. How it works inside is in [ARCHITECTURE.md](ARCHITECTURE.md), "Sync between PCs".

The settings in this table are checked by a test (`every_setting_says_whether_it_travels`): a new one has to be put into a list in `hex-store/src/syncmore.rs` and in here.

| Data | Sync | Backup | Why |
|---|---|---|---|
| Favourites, hidden games, statuses, ratings, notes, "Play next" | travels | yes | |
| Play time, sessions, last played; with them the play log and "Your year in games" | travels | yes | a session is known by its start and counts once |
| Collections and smart collections | travels | yes | |
| Games added by hand | travels, without the path | yes | on the other PC "not installed" until its file is picked |
| Picture links, own names and pictures of games | travels | yes | pictures as files in `Hex Launcher/Pictures` |
| Which copies are one game, split or joined, and which copy starts | travels | yes | |
| Home: `homeRows`, `homePins` | travels | yes | a pinned game this PC does not know is not shown, and stays pinned |
| Look: `theme`, `accent`, `reduceMotion`, `idleScreen`, `idleShots`, `idleFavs`, `sort` | travels | yes | |
| Controller: `vibration`, `padConfirm`, `padDeadZone`, `padMouse`, `padMouseHint`, `lightBar` | travels | yes | |
| `rescanOnStart`, `downloadArt`, `artByTitle` | travels | yes | a PC that joins with pictures from the net switched off keeps that, and the others follow |
| Wishlist, target prices, "not interested", store settings | travels | yes | the region only once it was changed by hand; price history stays |
| List of installed games | asks (Settings, Playing from another PC) | no | |
| Backups in the shared folder | asks | - | |
| Store sign-ins | asks, on their own encrypted way ([SIGNIN-TRANSFER.md](SIGNIN-TRANSFER.md)) | no | never in sync or a backup |
| Window and screen: `startFullscreen`, `startMinimized`, `bigScreen`, `bigScreenOnPad`, `tray`, `autostart`, `uiScale`, `textSize`, `contrast`, `readAloud`, `coverSize`, `aiUpscale`, `wallpaper` | stays | yes, but not `autostart` and `wallpaper` | a TV and a laptop need different ones |
| `language` | stays | yes | follows each system, and is the first question of the wizard |
| Where you are: `view`, `segment`, `launcher`, `showHidden`; `setupDone`, `setupOffer`, `disabledLaunchers` | stays | yes, but not the wizard | `showHidden`: hidden games must not appear on a PC others look at |
| Launch options, display mode per game | stays | yes | programs, arguments and modes of one system |
| Folders of games and emulators, install choices of other launchers' games | stays | game folders | paths |
| Games found by an emulator | stays, what you did with them travels | the same | the files are on one PC |
| Playnite import | stays | yes | import it on each PC, or use a backup |
| Mods and which of them are on | stays | no | files of the game on that PC |
| Add-ons and their settings | stays | no | an add-on gets its permissions on each PC anew |
| Profiles | stays | the active one | each profile picks its own folder |
| PINs, child profiles: chosen games, limits, time used | stays | no; a backup only says that there was a lock | a lock is set by hand on each PC |
| What a child plays, and everything else in a child's profile | stays | no | sync and restore are closed for a child, and do not run in its profile: its play time never reaches another one |
| Paired phones, streaming PCs, MCP | stays | no | a pairing is for one PC |
| "What to play?": what you put off | stays | no | promised in [privacy.md](privacy.md) |
| Notifications, optional keys, friends, caches, copies of game saves | stays | no | keys never leave the PC |

## When two PCs differ

* The last change of each single value wins. A change is stamped later than the one it replaces, so a wrong clock cannot make it lose against what its PC had already seen. Two changes made apart are compared by the clocks.
* A removal is remembered. An old file, a conflict copy or a PC that was off for months cannot bring the thing back.
* Of two lists that were both reordered each keeps its moves (`homePins`, `homeRows`, "Play next").
* A PC that joins adds what it has. Where both have something, what is in the folder stays; a choice is worth more than a value nobody chose.
* The same game from another store on another system (Steam on Windows, GOG on the Mac) is found by its title: status, rating, note, names and pictures are shared, and the hours of all of them add up on its tile.
* A damaged or missing file here deletes nothing elsewhere: it is filled again from the others. So does a restored library.
* The folder is input from outside: a value above 64 KB, more than 32 store ids of other PCs under one title, and what is over 256 MB of files in one run are left out.
* An older Hex carries what it does not know and gives it back untouched.

## How long it takes

Hex looks every 10 seconds, but runs at most every 30: a change is written after 10 seconds typically and 40 at most, and noticed on the other PC as fast once the cloud program has brought the file. On top comes the time of that program, mostly seconds. Nothing runs while a game does; the session goes out when it ends. While the window is hidden or minimised Hex leaves the folder alone, so no disk or network drive is kept awake: only what changed here goes out, and what the other PCs wrote is fetched as soon as the window is looked at again (or once an hour). Closing Hex sends what is left, for at most two seconds.
