# What travels between PCs

The wish: sit down at the second computer and everything is as on the first. What says something about **you** travels; what says something about **one computer** stays. Sync is off until a shared folder is chosen, and needs no server. How it works inside is in [ARCHITECTURE.md](ARCHITECTURE.md), "Sync between PCs".

The settings in this table are checked by a test (`every_setting_says_whether_it_travels`): a new one has to be put into a list in `hex-store/src/syncmore.rs` and in here.

| Data | Sync | Backup | Why |
|---|---|---|---|
| Favourites, hidden games, statuses, ratings, notes, "Play next", marked trophies | travels | yes | |
| Play time, sessions, last played; with them the play log and "Your year in games" | travels | yes | a session is known by its start and counts once; a corrected or removed one stays so on every PC, the last correction wins |
| Collections and smart collections | travels | yes | |
| Games added by hand | travels, without the path | yes | on the other PC "not installed" until its file is picked |
| Picture links, own names and pictures of games | travels | yes | pictures as files in `Hex Launcher/Pictures` |
| Which copies are one game, split or joined, and which copy starts | travels | yes | |
| Home: `homeRows`, `homePins` | travels | yes | a pinned game this PC does not know is not shown, and stays pinned |
| Look: `theme`, `accent`, `reduceMotion`, `idleScreen`, `idleShots`, `idleFavs`, `sort` | travels | yes | |
| Controller: `vibration`, `uiSounds`, `padConfirm`, `padDeadZone`, `padMouse`, `padMouseSpeed`, `padMouseHint`, `lightBar` | travels | yes | |
| `rescanOnStart`, `downloadArt`, `artByTitle` | travels | yes | a PC that joins with pictures from the net switched off keeps that, and the others follow |
| `notifyUpdates` | travels | yes | |
| Wishlist, target prices, "not interested", store settings | travels | yes | the region only once it was changed by hand; price history stays |
| List of installed games | asks (Settings, Phone and other PCs, Playing from another PC) | no | |
| Backups in the shared folder | asks | - | |
| Store sign-ins | asks, on their own encrypted way ([SIGNIN-TRANSFER.md](SIGNIN-TRANSFER.md)) | no | never in sync or a backup |
| Window and screen: `startFullscreen`, `startMinimized`, `bigScreen`, `fullScreenOn`, `sameScreen`, `screenEdges`, `bigScreenOnPad`, `tray`, `autostart`, `uiScale`, `textSize`, `contrast`, `readAloud`, `coverSize`, `aiUpscale`, `wallpaper` | stays | yes, but not `autostart`, `wallpaper` and `fullScreenOn` | a TV and a laptop need different ones |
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
| `gogGalaxy` (start GOG games through GOG Galaxy) | stays | yes | Galaxy may be on one PC only |
| `noticeOutside` (count games started outside Hex) | stays | yes | what Hex may look at is decided on each PC; the sessions it counts travel like all others |
| "What to play?": what you put off | stays | no | promised in [privacy.md](privacy.md) |
| Game saves | asks, see "Game saves" below | no | off until switched on for a game or for all |
| Notifications, optional keys, friends, caches, copies of game saves | stays | no | keys never leave the PC |

## When two PCs differ

* The last change of each single value wins. A change is stamped later than the one it replaces, so a wrong clock cannot make it lose against what its PC had already seen. Two changes made apart are compared by the clocks.
* A removal is remembered. An old file, a conflict copy or a PC that was off for months cannot bring the thing back.
* Of two lists that were both reordered each keeps its moves (`homePins`, `homeRows`, "Play next").
* A PC that joins adds what it has. Where both have something, what is in the folder stays; a choice is worth more than a value nobody chose.
* The same game from another store on another system (Steam on Windows, GOG on the Mac) is found by its title: status, rating, note, marked trophies, names and pictures are shared, and the hours of all of them add up on its tile.
* A damaged or missing file here deletes nothing elsewhere: it is filled again from the others. So does a restored library.
* The folder is input from outside: a value above 64 KB, more than 32 store ids of other PCs under one title, and what is over 256 MB of files in one run are left out.
* An older Hex carries what it does not know and gives it back untouched.

## The password of the folder

Off by default. With it the folder is useless to whoever reads it, and nothing can be slipped into it. Store sign-ins are not touched by it: they have their own encrypted way.

* Argon2id (128 MB, 4 passes) makes the key from the password and a random salt, XChaCha20-Poly1305 seals every file, HMAC-SHA256 makes the file names. The password is kept nowhere. The key is in the secret store of the system (DPAPI, Keychain, Secret Service); without one Hex keeps it in memory and asks after each start.
* `Sync/lock-<id>.json` holds the salt and the numbers for Argon2id. Every time a password is set there is a new key with a new id, also for the same password. Each PC remembers the id it uses in its `sync.json`.
* Files are `<32 hex digits>.hex` in `Sync`, `Pictures`, `Backups` and `Saves`, 192 bytes longer than the open ones. The seal covers the content, the kind of file, the key id and the name in the folder.
* Game saves can be large. They are sealed in pieces of 1 MB, each bound to its file, its number and whether it is the last, so a file never has to fit into memory and cannot be cut or put together from others. They lie in folders of 32 hex digits, one for a game and a PC.
* **Setting or changing it** needs one complete run first, so that this PC has everything of the others. Then: the decision is saved here, the lock is written, everything is written sealed, and only then the open files (or those of the old key) go. A break anywhere goes on at the next run.
* **A PC that was away** finds the lock, reads and writes nothing, and asks once. What it had is on its own disk and is merged after that.
* **Removing it** leaves `Sync/open-<id>.json`, sealed with the key, so the others can tell a removal from a theft of the lock. They still ask before they go on without a password.
* **A lost password** cannot be brought back. A PC that still has the key can simply set a new one. Without any, a PC starts the folder anew: Hex's files in it are deleted, the backups there too, and every PC adds its own library again.
* **An older Hex** shows "Another PC has a newer Hex". It does not know about passwords and goes on writing its own file open; the others do not read that file and say so. Update it. Hex 0.4 and before has no sync.

What somebody can do who has the folder but not the password:

| Attack | What happens | Test (`synclock_tests.rs`, `synckey.rs`) |
|---|---|---|
| Read files and names | Sees how many files there are in the four folders, how large they are, when they change, and that it is Hex. Sees how many games on how many PCs have saves there (one folder each), not which. Who knows the size of a picture or a save may recognise it. Can try passwords offline: the length of the password is what protects then | `whoever_reads_the_folder_learns_nothing...` |
| Add an open file, or one sealed with another password | Not read. An open one is mentioned on the page | `an_open_file_put_into_a_protected_folder...` |
| Change, cut, swap or rename files | They do not open. What is missing is written again by the PC it belongs to | `files_that_are_changed_swapped_or_cut...` |
| Put back old files | A PC that knows newer values keeps them, and its next run writes them again. A PC that is new sees the old state until another one has run. A list of installed games or a backup may be an old one | `an_old_file_put_back...` |
| Delete the lock, or everything | Written again. A PC that was asked and has no key yet does not take the folder for an open one: it asks. A PC that is new, or had another folder meanwhile, waits while there are sealed files without a lock (the cloud may still be bringing it), and asks after a day | `a_deleted_or_replaced_lock...`, `sealed_files_without_a_lock...` |
| Put another lock there, or a word that the password is gone | Sync stops and asks; nothing is written. The way out is to start the folder anew; a PC that still knows its key takes the backups along and waits for those that are in the cloud | the same, `starting_anew_does_not_lose_backups...` |
| Know an old password, and put a lock made with it there | Sync stops and asks. Who then types the **old** password joins that somebody. Only the new one is right after a change | |
| Use an old password after a change | The old key opens nothing new and nothing sealed with it is read. What was in the folder before the change was readable, and a copy of it stays so | `a_new_password_locks_out...` |
| Ask for much memory or fill the folder with locks | A lock may ask for 256 MB and 10 passes at most, else it is not tried. At most 12 lock files are read per run and a password is tried on 8 of them | `a_lock_file_that_asks_for_too_much...`, `a_folder_full_of_false_locks...` |
| Slip a backup or a game save in while the password is being set | Only those with the checksum noted at the decision are taken over | `a_backup_put_there_during_the_switch...`, `a_save_changed_during_the_switch...` |
| Add open game saves, change, cut or swap them, put them into the folder of another PC or game | Not read. Play starts with what is here, or says in one line that the other PC's saves have not arrived | `saves_that_do_not_belong_there...`, `a_large_file_is_sealed_in_pieces...` |
| Put back an old game save | Its id is in the past of what the others have: nothing happens. The PC it belongs to writes the newest one again | `what_is_gone_from_the_folder...` |

Not covered: a PC that joins **for the first time** cannot know that the folder should have a password when the lock and every sealed file in `Sync` are gone. If it does not ask for one, do not go on. The cloud may keep old versions of open files in its bin for some time. Whoever deletes files can hold sync up, with or without a password.

## How long it takes

Hex looks every 10 seconds, but runs at most every 30: a change is written after 10 seconds typically and 40 at most, and noticed on the other PC as fast once the cloud program has brought the file. On top comes the time of that program, mostly seconds. Nothing runs while a game does; the session goes out when it ends. While the window is hidden or minimised Hex leaves the folder alone, so no disk or network drive is kept awake: only what changed here goes out, and what the other PCs wrote is fetched as soon as the window is looked at again (or once an hour). Closing Hex sends what is left, for at most two seconds.

## Game saves

Off by default. On for every game it is safe for (Settings, Phone and other PCs, Sync between PCs, "Carry game saves to other PCs"); a game's page (Manage game, Saves) says "As for all games", "Yes" or "No". The wish: stop on one PC, press Play on the other, go on.
The engine is `hex-store/src/saves/travel` (no Tauri, tested with pairs of made-up PCs), the app side `hex-app/src/saves/travel.rs`, the cards `ui/js/savesgate.js`. Losing a save is the worst thing Hex can do, so everything below prefers a question to a guess.

### Words

* A **state** is all save files of one game together. It has a random id (`uid`), a checksum over the names and contents of its files, and its **past**: the ids of the states it came from (the newest 1000).
* The **line** of a PC is the state its files were last known to be in. It is kept in `save-travel.json` of the profile, on that PC.
* The **head** of a PC is the newest state it wrote into the shared folder.

State B follows state A when A's id is in B's past. That is the only thing that decides: **no clock is ever compared**. Times are shown, never used. An id is random and new for every change, so a PC whose data was put back
from an old copy cannot give the same name to two different states (a counter could).

### What is in the folder

`Hex Launcher/Saves/<game>-<device>/`: `state.json` and one file per content, named by its SHA-256. `<game>` is a checksum of the game's id: no title and no id is in the folder in plain text.

* A PC writes and deletes only in its own folders. Two PCs that tidy up at once cannot take a file from each other, and there is nothing to lock.
* Content first, `state.json` last. A reader that finds a state whose content is missing, short or different knows that it has not arrived yet.
* An unchanged file is there already and is not written again. The content of the last three states of a PC stays, so that a reader with an older `state.json` still finds it.
* `state (1).json`, `state-LAPTOP.json`, "conflicted copy" and doubled folders are read like any other head. Mostly they are an older state and mean nothing; if not, they are a second line, and the user is asked.
* All reading and writing goes through one interface, `Shelf`; how names and bytes look is a `Cover`: open here, sealed with the key of the folder in `hex-app/src/saves/sealed.rs`.

With a [password](#the-password-of-the-folder) nothing of this can be read: folders and files have names of 32 hex digits, and only sealed files count.

* The folder is asked for its password before every look, and once more before a `state.json` goes out. A PC that does not know it yet neither reads nor writes saves; Play starts and one line says where to enter it.
* **Setting, changing or removing it**: every whole state in the folder, also those of the other PCs, is written in the new form, a minute's worth per run, and only when all are through do the old files go. Every file is read back and compared first. The folder may hold the only copy of a PC that is gone, so nothing is decided while a state is on its way (the page says so). A state that is still not whole a day after it was written is left out; the PC it belongs to notices in its next round that the folder does not hold what it sent last, and sends it again.
* **Started anew without the old password**: saves of other PCs in the folder are gone with everything else, until those PCs have entered the new password and sent theirs again. Files on the PCs are never touched by any of this. A child's profile takes no saves and sends none; only when the password is changed there does it write the sealed files of the folder again, unseen.
* **Set a password when saves travel.** Without one, whoever can write to the folder can put other saves there for a game. Nothing lands outside the save places and programs are refused, but five replacements in a row push your own out of the copies "Before the saves of another PC". A few games also run code that is hidden inside their own save files, and no check of Hex can see that.

### One look

A look happens when Play is pressed, when a game has ended, and in the background for what could not be sent. Never while a game runs.

1. An interrupted restore is undone first.
2. The files are read and compared with the line. Different: a new state with a new id, whose past is the line. This is also what happens after a restore of an old backup and after playing without Hex.
   Files equal to a head that is no older state of ours: that head becomes the line (the second PC was filled by hand, or the power failed right after a take).
3. Heads that are the line, equal to it or in its past are dropped, and heads in the past of another head. What is left is new here.

| here | new heads | what happens |
|---|---|---|
| any | none | nothing; the own state is sent when no head has it |
| no files, never had any | one | **take** |
| files, the line is in the past of the head | one | **take** |
| files, the line is not in its past | one | **ask**: this PC or the other |
| no files, but there were some (game deleted, folder emptied) | one, or a head with the state that was here | **ask**. A deletion is never sent. Nobody has them any more: the line is forgotten, a new beginning follows nothing |
| files, the line is in the past of the head, but the head has less than half of the bytes or files that are here | one | **ask**: it looks like a game begun anew where the old saves were missing |
| the line here is in the past of one of them, but not of all | two or more | **ask** between the two PCs, the rest at the next look |
| files, the line is in the past of none | two or more | **ask**: this PC or the other, the rest at the next look |
| any | one that cannot be read, has not fully arrived, does not fit or is too large | **say so** in one line; the user may start anyway |

Taking happens only when Play is pressed. In the background Hex just asks the cloud program for the files, so that they are here in time.

**Take**: the content is copied out of the shared folder into Hex's own backup folder and checked; then it is an ordinary restore: a copy of what is here, staging beside the saves, a last look that nothing changed and no game runs, a journal, renames.
A failure or a crash is undone. The copy is in the list of backups ("Before the saves of another PC", the last five).

**Ask**: the chosen side gets a new id whose past is both sides, so the question is answered for every PC. The other side is kept as a backup of its own kind ("The one you did not choose", the last ten, not pushed out by anything else), here and on the PC it came from.
Two PCs that answer differently at the same moment make two new lines, and are asked again.

**What is kept**: before anything is replaced its files are compared by content with the newest copy of that kind, not by size and time. When a kind has too many copies, those go first whose files another backup that stays holds too, then the oldest, never the one just made.

**A PC's own name in the folder**: a PC writes over its own state only when it knows that state. One it does not know (its disk was put back from an old image, a cloned PC, its deleted game) may be the only copy: nothing is sent until Play has taken it or asked.

**Start anyway**: that head is not mentioned again until it has arrived. Playing on makes a second line, and then the question comes. A PC whose saves do not fit here at all is mentioned once, not after every evening.

**A start from elsewhere** (the phone while Hex sits in the tray, an assistant, after a switch of the Steam account): what is safe is taken; for a question Hex comes to the front and presses Play itself.

Profiles: each has its own switch and its own line, the files on the PC are the same for all. What somebody else played on this PC is a new state here like any other. A child's profile neither looks nor sends.

### When it goes wrong

| what | what happens |
|---|---|
| a month offline, the other PC played on | its head has our line in its past: take. After more than 1000 states: ask |
| both played | ask |
| the game deleted on one PC | nothing is sent; the other PC keeps its saves. Installed again: ask, because it may have been on purpose |
| a copy cut off, half a file, a `state.json` before its content | not there yet: one line, start anyway possible |
| conflict copies, doubled folders | read as heads, see above |
| an older backup restored on one PC | a new state that follows the present one: the other PC takes it and keeps its own as a copy |
| Hex's own data put back or a PC cloned | the old line is missing newer ids: take or ask, and nothing is sent before that |
| wrong clocks | only the time on the card is wrong; one in the future is not shown |
| power off while taking | undone at the next start, or finished if everything was in place |
| the folder gone or not answering | Hex waits four seconds, starts the game, says so in one line, and sends later |

### Which games

The same game of the same store, where PCGamingWiki names every place of its saves, and every PC finds those places itself. The shared folder never names a folder: it holds the wiki's words (`%appdata%\game\saves\`), and a state with a place this PC does not
expect does not fit.

In: Steam, Epic and GOG games without a cloud of their own; Windows to Windows; Windows to and from the Windows build under Proton, Wine or CrossOver (the same program with the same places inside its prefix); Linux to Linux and macOS to macOS for native builds;
Epic and GOG through Heroic. Places with a Steam account number in them, when the same account is signed in.

Out, each for a reason:

* the store syncs it (Steam Cloud, GOG Galaxy, Epic), or it is not known whether it does: two clouds for one folder undo each other;
* a native Linux or Mac build and the Windows build: nobody promises that the files are the same;
* saves partly in the registry, or in a place the wiki describes with an open pattern in a folder name: a part would be missing;
* saves in the game's own folder: programs are loaded from there;
* a folder picked by hand: the other PC cannot know that it is the same;
* saves that OneDrive or another cloud program carries already (a redirected Documents folder);
* games added by hand, emulators, Hydra, Lutris and other launchers: nothing says that both PCs have the same version;
* more than 256 MB or 2000 files, names Windows cannot write, programs or scripts among the files.

Not checked: the version of the game. A save of a newer version can be refused by an older one, as with every cloud; the copy from before is in the list.

### Input from outside

Everything in the folder is untrusted: `state.json` up to 4 MB with a checksum, 16 PCs per game, 8 files that call themselves a state per PC, names checked against the rules of Windows and of this system, no two names that differ only in case,
every file read up to its announced size and compared with its SHA-256, no links, no program by name or by content. What does not pass is not taken in part.

Who can write into the folder can claim that his state follows ours and so replace the saves of that game, as he could with the user's own files there. More he cannot: only files inside the known places of that game, never a program, and what was here is in the list of backups.
