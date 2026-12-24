# What travels between PCs

The wish: sit down at the second computer and everything is as on the first. What says something about **you** travels; what says something about **one computer** stays. Sync is off until a shared folder is chosen, and needs no server. How it works inside is in [ARCHITECTURE.md](ARCHITECTURE.md), "Sync between PCs".

The settings in this table are checked by a test (`every_setting_says_whether_it_travels`): a new one has to be put into a list in `hex-store/src/syncmore.rs` and in here.

| Data | Sync | Backup | Why |
|---|---|---|---|
| Favourites, hidden games, statuses, ratings, notes, "Play next" | travels | yes | |
| Play time, sessions, last played; with them the play log and "Your year in games" | travels | yes | a session is known by its start and counts once; a corrected or removed one stays so on every PC, the last correction wins |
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
| `noticeOutside` (count games started outside Hex) | stays | yes | what Hex may look at is decided on each PC; the sessions it counts travel like all others |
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

## The password of the folder

Off by default. With it the folder is useless to whoever reads it, and nothing can be slipped into it. Store sign-ins are not touched by it: they have their own encrypted way.

* Argon2id (128 MB, 4 passes) makes the key from the password and a random salt, XChaCha20-Poly1305 seals every file, HMAC-SHA256 makes the file names. The password is kept nowhere. The key is in the secret store of the system (DPAPI, Keychain, Secret Service); without one Hex keeps it in memory and asks after each start.
* `Sync/lock-<id>.json` holds the salt and the numbers for Argon2id. Every time a password is set there is a new key with a new id, also for the same password. Each PC remembers the id it uses in its `sync.json`.
* Files are `<32 hex digits>.hex` in `Sync`, `Pictures` and `Backups`, 192 bytes longer than the open ones. The seal covers the content, the kind of file, the key id and the name in the folder.
* **Setting or changing it** needs one complete run first, so that this PC has everything of the others. Then: the decision is saved here, the lock is written, everything is written sealed, and only then the open files (or those of the old key) go. A break anywhere goes on at the next run.
* **A PC that was away** finds the lock, reads and writes nothing, and asks once. What it had is on its own disk and is merged after that.
* **Removing it** leaves `Sync/open-<id>.json`, sealed with the key, so the others can tell a removal from a theft of the lock. They still ask before they go on without a password.
* **A lost password** cannot be brought back. A PC that still has the key can simply set a new one. Without any, a PC starts the folder anew: Hex's files in it are deleted, the backups there too, and every PC adds its own library again.
* **An older Hex** shows "Another PC has a newer Hex". It does not know about passwords and goes on writing its own file open; the others do not read that file and say so. Update it. Hex 0.4 and before has no sync.

What somebody can do who has the folder but not the password:

| Attack | What happens | Test (`synclock_tests.rs`, `synckey.rs`) |
|---|---|---|
| Read files and names | Sees how many files there are in the three folders, how large they are, when they change, and that it is Hex. Who knows the size of a picture may recognise it. Can try passwords offline: the length of the password is what protects then | `whoever_reads_the_folder_learns_nothing...` |
| Add an open file, or one sealed with another password | Not read. An open one is mentioned on the page | `an_open_file_put_into_a_protected_folder...` |
| Change, cut, swap or rename files | They do not open. What is missing is written again by the PC it belongs to | `files_that_are_changed_swapped_or_cut...` |
| Put back old files | A PC that knows newer values keeps them, and its next run writes them again. A PC that is new sees the old state until another one has run. A list of installed games or a backup may be an old one | `an_old_file_put_back...` |
| Delete the lock, or everything | Written again. A PC that was asked and has no key yet does not take the folder for an open one: it asks. A PC that is new, or had another folder meanwhile, waits while there are sealed files without a lock (the cloud may still be bringing it), and asks after a day | `a_deleted_or_replaced_lock...`, `sealed_files_without_a_lock...` |
| Put another lock there, or a word that the password is gone | Sync stops and asks; nothing is written. The way out is to start the folder anew; a PC that still knows its key takes the backups along and waits for those that are in the cloud | the same, `starting_anew_does_not_lose_backups...` |
| Know an old password, and put a lock made with it there | Sync stops and asks. Who then types the **old** password joins that somebody. Only the new one is right after a change | |
| Use an old password after a change | The old key opens nothing new and nothing sealed with it is read. What was in the folder before the change was readable, and a copy of it stays so | `a_new_password_locks_out...` |
| Ask for much memory or fill the folder with locks | A lock may ask for 256 MB and 10 passes at most, else it is not tried. At most 12 lock files are read per run and a password is tried on 8 of them | `a_lock_file_that_asks_for_too_much...`, `a_folder_full_of_false_locks...` |
| Slip a backup in while the password is being set | Only backups with the checksum noted at the decision are taken over | `a_backup_put_there_during_the_switch...` |

Not covered: a PC that joins **for the first time** cannot know that the folder should have a password when the lock and every sealed file in `Sync` are gone. If it does not ask for one, do not go on. The cloud may keep old versions of open files in its bin for some time. Whoever deletes files can hold sync up, with or without a password.

## How long it takes

Hex looks every 10 seconds, but runs at most every 30: a change is written after 10 seconds typically and 40 at most, and noticed on the other PC as fast once the cloud program has brought the file. On top comes the time of that program, mostly seconds. Nothing runs while a game does; the session goes out when it ends. While the window is hidden or minimised Hex leaves the folder alone, so no disk or network drive is kept awake: only what changed here goes out, and what the other PCs wrote is fetched as soon as the window is looked at again (or once an hour). Closing Hex sends what is left, for at most two seconds.
