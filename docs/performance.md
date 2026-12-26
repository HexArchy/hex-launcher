# Performance

What the program has to keep, how it is measured, the rules that came out of it, and the numbers of December 2026. How a number came about, and what it was before, is in the
git history of this file.

## Budgets

Checked by the scenarios of `hex-perf` (`docs/testing.md`) unless the last column says otherwise; a broken budget is a finding with a name. Frame budgets are relative to the refresh
interval of the monitor (4.2 ms at 238 Hz, 16.7 ms at 60 Hz). The app never caps itself to 60 Hz.

| what | budget | checked by |
|---|---|---|
| frame time p95 during any transition | at most 1 refresh interval (+10 % and 0.5 ms for vsync jitter) | every transition scenario |
| longest frame in a transition, long tasks | none over 50 ms | same |
| input to next frame (key, pad, wheel) | p95 below 50 ms | same |
| layout thrash (a script task that forces layout more than once) | none; forced layouts reported | `--trace` |
| animated properties | only `transform` and `opacity`; colour and filter changes are warnings, layout properties are errors | `lint` + animations seen at run time |
| `will-change` | only on elements that move continuously; never `all`, never left on after the move | `lint`, `snapshot` |
| idle CPU, whole process tree, 60 s, % of one core | hidden 0.5, visible 1, visible with a pad 2 | `idle-hidden`, `idle-visible-nopad`, `idle-visible` |
| one search key press or sort change with 5000 games, to the end of the next frame | below 50 ms, at most 80 tiles in the DOM | `big-search`, `big-sort` |
| growth in a 20 minute soak (JS heap, DOM nodes, listeners, RSS, GPU memory, live timers) | below 5 % from the second cycle on | `soak` |
| RSS / dedicated GPU memory, app + all WebView2 processes, Home with 250 games | below 700 / 400 MB | `idle-*`, start |
| pictures | decoded at most 1.4x wider than the slot they fill | `snapshot.oversize` |
| trailers | `<video>`, buffers and fetches are freed on close, a second open and close adds at most 60 MB; the external opener is never called | `trailer` |
| the modules of the start | fewer than 95, below 720 KB without texts | `tests/js/startfiles.test.mjs` |
| timers | each one is named in "At rest" | `tests/js/atrest.test.mjs` |

## How to measure

| tool | what |
|---|---|
| `hex-perf` | the real app (selftest build, off-screen): frames, input, memory, idle CPU. The only one that sees WebView2 and a real GPU |
| `node tools/perf-ui.mjs` and `start`, `screens`, `load`, `art`, `leaks`, `walks`, `info`, `gallery`, `taps`, `ways`, `trace` or `hour` | the page alone in headless Edge; `ways` is every way through the interface in CPU time and frames, `trace` the functions and forced layouts behind it, `hour` a session of an hour in fast motion; `--uis=old@<folder>,now@<folder>` compares. `--ipc=<ms>` is the way to the backend and back, `--delay=<ms>` the wait for a backdrop |
| `node tools/perf-play.mjs` | from Play to the launch screen; `--only=again` is a second start right after the game |
| `node tools/start-files.mjs` | what `main.js` loads, and through which module |
| `cargo run --release -p hex-sources --example scan_cost` | the scan, reader by reader |
| `cargo run --release -p hex-play --example frames_cost [seconds]` | the helper beside a running game ("Watch how smoothly games run"): processor time and memory with 60, 240 and 1000 pictures a second told through Windows, no game needed |
| `cargo run --release -p hex-store --example bench_core -- <scratch dir> [games] [reps]` | store, scan and art passes on a made-up library; `<scratch dir> squares` and `<scratch dir> emulated [games] [emulated]` for those |

* **Compare two builds in turns, in one call, and look at the ranges.** One run in favour of a change proves nothing on a PC that does other work. Numbers of two calls or two tables are not
  comparable; headless Edge draws in software at 60 Hz, so the GPU's part is far larger than on a real card.
* A bench that suddenly runs much better has to be looked at first: once a scan had replaced its 5000 games by the 26 of the mock.
* `4x` below: the CPU slowed four times by DevTools.

## Rules

### The start

* `js/head.js` (classic, before the styles) asks the first five questions and for the backdrop of last time (`hex.hero0`, same window size only) while the modules load; `ask()` in `api.js` takes
  each answer once. `update_view` is not among them: its answer is given once, and a locked profile must not use it up.
* What Home does not show loads behind its first picture (`afterPicture`, `mountSoon` in `js/lazy.js`), the scan about 1 s later (at once with an empty library), the other screens one by one while idle.
  The genres wait too, except on macOS or when a collection on Home needs them.
* A screen that Home does not need is a `lazyView` in `main.js`. **Outside such a screen, open it through `js/open.js`**; a static import of its view brings it back into the start.
* The first screen has one fade of 140 ms (`.screen.first`), nothing slides. Between screens the tiles come one after the other.
* The number of files decides more than their size: bundled in a trial, the page was ready in about three quarters of the time. The app has no build step for its page, so that is a decision, not a fix.

### Layers and motion

* **What rests uses `backwards` and no 3D transform**; `forwards` and `both` only where the last picture differs from the style. An animation that stays in force after its end keeps its element on
  a layer of its own, and every such layer is put together anew in each frame.
* Nothing is `infinite` while nothing happens, or the GPU draws every refresh for it. The backdrop of a game with several pictures and the ground of the setup are the two standing motions: 10 steps a second, 5 on battery
  (WebKit draws steps itself and gets a smooth curve).
* One element moves, not all: the tiles of Home sit in one `.track`, a move animates it and the two tiles that change their role (`views/row.js`).
* No motion runs on `setTimeout` or `setInterval`; the pad's stick scrolls by the time between frames. In normal use no WebView2 switch is set.
* An inherited CSS variable restyles everything below it: `--tint` sits on the info cards, not on `#app` (except in high contrast).
* `getAnimations()` and reads of positions flush styles and layout: read first, then write. What changes only with the window (the tabs at the top) is measured once per size.

### The pad

* The browser has no event for a button, only `getGamepads()`, and a press that is over between two readings is lost. While the pad is in use it is read on every frame **and by a timer of 8 ms between
  them**: frames wait for the compositor (100 ms apart while a page is drawn for the first time) although no script runs. The timer only counts presses and releases, with the same record of what is held;
  a held arrow and the right stick stay with the frames. At rest nothing changed (25 ms, 50 on battery).
* What the timer cannot help is a script longer than the press. `timestamp` of the pad does not either: it says that something changed, not which button nor how often.

### Pictures

* The backend serves copies in display size. A picture that fills the window is asked for with `fullSrc()` and placed with `frameHero()`, on Home as on the launch screen and in the statistics:
  another width, height or `crossorigin` is another picture to the browser, read and decoded again.
* `parts/nextup.js` holds the backdrop and the logo of the two neighbours once the focus rests (one on battery; none in the tray, with `lite` or a wallpaper), three window-sized pictures at most.
  A held arrow prepares nothing.
* The backdrop follows 170 ms after the focus rests, behind the Library 400 ms. It does not rotate under the Library or an overlay.
* Before an `<img>` leaves the page for good, take its address away: with a `src` that changes later Chromium never frees it, nor the elements around it.

### Lists and screens

* The Library and the search draw with one virtual grid (`views/vgrid.js`). A hidden Library or Store is marked stale, not redrawn.
* Trophies, statistics and drives keep their last answer (`parts/kept.js`; the statistics keep one more month, and the history as deep as it opens) and draw it in the first frame of the next visit.
  They ask again as before and draw anew only what differs.
* Under a held button the tiles of the Library do not fade (`quickTo` in `views/grid.js`, class `quick`): a ring that takes 160 ms is never seen on a tile that has the focus for 33, and each fade is a layer
  of its own. Held is what `input.js` says (`state.held`), not the time alone: on a slow PC a step takes longer than any limit. `.lib-scroll` is a layer of its own, or each step draws the whole window.
* The search keeps each title as joined strings and the list of games that can be found (`searchindex.js`, `libsearch.js`): no closures and no arrays per title and letter.
* The Store's catalogue appends tiles, it does not draw anew. An arrow press looks for what it can scroll without the insides of tiles (`CARDS` in `js/nav.js`); a new kind of tile is added there.
* Titles are compared with one `Intl.Collator`; `localeCompare` with options sets one up per call (5000 titles: 330 instead of 8 ms).
* The browser's focus for screen readers follows a held arrow ten times a second, not every frame.
* A game page asks each command once per opening. The page of the store is asked for 0.3 s after the first screen opens (`prefetchDetails`); a kept answer up to 30 days old is shown at once, and `details-updated` follows only if it reads differently. Rows that arrive never move the focus ring.

### Questions to the backend

* `library-changed` is parsed once for all listeners. A rescan that finds nothing new answers `null` and writes nothing.
* Play marks the button before the first question to the backend (`state.pressed`), so the first sign comes within a frame however slow the checks are; the word follows after 150 ms. After a game
  `game_end_now` ends the old run at once instead of waiting for the next rounds of the tracker.
* A store page paints up to three times: from its tile, from the disk (no request), from the shops (up to four calls to Steam, 200 ms apart). That answer waits at most 3 s for GOG, Epic and
  plati.ru, and 2 s for exchange rates if none are on disk; what is later arrives as `shop-changed` and is painted once more. Nothing of it runs at rest. The order: `docs/ARCHITECTURE.md`, "A store page in three questions".

### Store, scan and art passes

* No disk access while the store lock is held in a pass; look at the files first, then lock and apply.
* A pass saves and reports only when something changed. Background work calls `emit_library_if_changed`, user actions `emit_library_changed`.
* The page subscribes to events after its first `get_library` and then says so (`library_heard`); if a library was sent in between and differs from the one the page has, it is sent once more.
* One scan shares one reading of the list of installed programs (`reg::UninstallList`).
* `cover-checks.json` is a cache of the Steam stand-in verdicts; deleting it costs one full check.
* `library.json`: the text is made under the store lock, the disk is waited for without it (`Store::save_later`, `flush_later`, `PendingSave`). Writers take turns, and a sequence number keeps an older state from coming last. Sessions, sync, restore and exit write under the lock. Lock held: 3.65 -> 0.34 ms with 400 games, 16.9 -> 11.9 ms with 6000 (`bench_core`).
* A save is a copy with another name that takes the file's place. A process killed in the middle of one leaves the old or the new library, never a part (`a_process_killed_while_it_saves_leaves_a_whole_library`); the half-written copy goes at a start an hour later.
* A look at the launchers that finds no new id ends there: the tiles are not put together to say "nothing new" (3000 games: 30 ms of `library()` under the lock, now 1.3 ms of `copy_ids()`).
* The launch screen reads one list of programs per 250 ms for the game, its pre-launcher and the questions of the store, and none while the window of the game is shown. By the code 11 -> 4.5 lists a second while covering and 1.5 -> 0.5 while playing. The play time has its own list every 2 s.
* Windows 11 24H2 has a list of programs without their threads (`platform/windows/procs.rs`): median 16 -> 0.4 ms with 490 programs on a busy PC (`cost_of_a_list`, two runs). Before that version Toolhelp is used as ever.

### Threads and commands

* A plain `#[tauri::command] pub fn` runs on the thread of the window: only what answers from memory or has to do with the window (the list in `workers.rs`; its test fails for another). Everything else is
  `#[tauri::command(async)]`, or `async fn` with `spawn_blocking`.
* `(async)` on a plain function still blocks one of the threads that answer the page. Tauri has one per processor; `workers.rs` sees to eight at least, so that on a small PC a start (20 s for a cold
  store client) and a few pictures from the network do not hold up the rest.
* **A start into the tray** leaves the art pass and the accounts for the first look at Hex, or the end of the first minute (`background::once_seen`). An interrupted restore of saves is not put off. Friends and the
  shop ask nothing while hidden anyway.

## Numbers

### The real app (`hex-perf`, 238 Hz, 250 games with real art)

Measured before the December changes to the start, the backdrop and the large libraries ("Left"). Every transition has a p95 frame of 4.3 or 4.4 ms (one refresh) and, but for the first video
of a session, no frame over 33 ms; pinned to two cores (`--cores 2`) p95 is the same.

| | |
|---|---|
| input p95: Home by arrows / by pad / its rows | 5 / 8 / 4 ms |
| input p95: Library scroll / game page / Store / overlays | 11 / 5 / 5 / 6 ms |
| start, cold: ready / interactive | 0.53 / 1.11 s |
| RSS after the start / during scenarios | 459 / 525-555 MB |
| GPU dedicated, the same | 227 / 300-445 MB (short peaks; the browser sizes its texture cache itself) |
| idle CPU, visible without a pad / hidden in the tray | 0.9 / 0.3 % of a core |
| soak, 12 minutes | nodes, listeners and timers flat, JS heap 3.3 -> 3.4 MB, RSS 518 -> 546 MB (caches of pictures and decoders fill in the first ten cycles) |

### Short presses (`perf-ui.mjs taps`, headless Edge, 3000 games, 6 rounds in turns)

Lost of all presses of 30 / 45 / 60 / 80 ms, in %, worked out from the gaps between readings; the other ways lost under 3 % at full speed and now 0.

| | read on frames only | with the timer |
|---|---|---|
| game page opens: longest gap | 103 ms | 28 ms |
| lost | 20.5 / 10.5 / 4.6 / 0.7 | 0 / 0 / 0 / 0 |
| Store opens: longest gap | 121 ms | 21 ms |
| lost | 28.1 / 14.8 / 7.4 / 2.2 | 0 / 0 / 0 / 0 |
| game page opens, 4x: lost | 38.8 / 21.1 / 11.6 / 5.3 | 12.6 / 5.4 / 3.0 / 1.7 |
| Store opens, 4x: lost | 28.4 / 15.8 / 8.8 / 3.5 | 12.8 / 5.7 / 2.4 / 1.0 |

What is left at 4x are single scripts of 40 to 330 ms (the first drawing of a screen, the idle work after the start). With a real GPU frames are far closer together: no frame over 33 ms in `hex-perf`.

### The page alone (headless Edge)

| start, 3000 games, 4x, 30 ms per question, 60 ms per backdrop, median of 15 (min-max) | before `head.js` and the one fade | now |
|---|---|---|
| ready, ms | 511 (463-577) | 449 (424-516) |
| first Home, ms | 671 (607-802) | 607 (575-688) |
| nothing moves any more, ms | 1436 (1371-1522) | 804 (769-890) |

With a backend that answers at once, `head.js` brings nothing.

| | |
|---|---|
| Home, from the focus to the new backdrop (a picture takes the backend 120 ms) | p50 2 ms, p95 7 ms |
| Library, 5000 games, a held letter jump | p95 17 ms |
| arrow held in the Library, 5000 games: 1920x1080 / 2560x1080 / 3440x1440 | 52 / 49 / 21 frames a second |
| arrow held on Home, the same windows | 33 / 26 / 9 frames a second (the crossfade of window-sized pictures decides) |
| 2000 games, eight walks through every screen with other games each time (`walks`): nodes / listeners / JS heap / private memory of the renderer after the 2nd and the 8th | 6127, 6053 / 1320, 1325 / 16.8, 19.2 MB / 139, 157 MB |
| the pages of 100, 200, 300 games one after the other (`walks --pages=300 --walks=0`), JS heap | 13.5, 13.7, 14.0 MB (before the trophies of only the last 60 games were kept: 14.0, 15.4, 16.7) |
| main thread with no input: Home / beside a game, window seen / minimised | 1.4-2.1 / 0.4-0.9 / 0.1-0.8 ms a second (once 7.4 minimised) |
| 5000 games, sort / a letter in the search | 17 / 18-20 ms to the next frame; at 4x 29-147 / 99-106 ms |

### Rust side

`bench_core` on a made-up Steam library, median of five run medians, ms:

| step | 250 games | 5000 games |
|---|---|---|
| Steam scan | 12 | 114 |
| Steam art pass, all art cached | 15 | 328 |
| square pass, everything cached | 9.4 | 223 |
| save `library.json` | 4.9 | 32 |
| cover check, without / with saved verdicts | 245 / 5 | 4416 / 128 |
| one tile | 0.26 | 3.3 |

The ten small readers of launchers that are not there take 7 ms side by side, as in the app. 3000 + 10 000 emulated games: reading the collection 250 ms, `apply_scan` with its save 67 ms,
`library()` 44 ms, 5.6 MB for the page.

## At rest

Hex in the tray and nothing going on. `pulse.rs` holds the two ways to wait: `nap(seen, away)` keeps a loop's own pace while Hex is looked at and rounds the
long pause up to common half minutes while it is not, so all loops wake in one moment; `ring()` ends every rest at once (the window is back, a game came or went, a switch was
turned). `wake::rest` (friends, shop) and the pauses of the download service use the same half minutes. **A new timer, loop or poll is entered here**:
`tests/js/atrest.test.mjs` fails for a file with a wait that this section does not name.

| Rust, always there | seen | hidden | what it does |
|---|---|---|---|
| `background.rs` | 2 s | 30 s, four quick looks after a ring | looks at the window; notices that the PC slept (`wake.rs`), and while seen drives and power; on Windows every 10 s the names of the installed packages (`xboxinstall.rs`; about 1 ms), hidden only while an Xbox install asked for in Hex is open |
| `background.rs`, the guard of the page (Windows) | – | in the tray –; minimised or behind a game 5 s, 1 s while the page is asked for | whether a hidden page has to draw again. The window tells of its activation itself (`platform/activation.rs`); this is for an event that was missed |
| `outside.rs`, no thread of its own | 30 to 120 s | the same, on the wake-ups above | the list of processes, for games started elsewhere; off with its switch; 10 s apart only while a program may be a game |
| `state.rs`, the library writer | – | – | asleep on a bell in the store; a change rings, it is written a second later |
| `vibepollo.rs`, a new pad (XInput and the list of HID devices, nothing is opened) | 1.5 s | 1.5 s | only with "Big screen when a controller connects" on (off from the start); else asleep, a look at the switch every 10 min |
| `sync.rs` | 10 s | 60 s | the folder of the sync. Off: reads its switch every 2 min, hidden 10 min |
| `signins.rs` | 15 s | 2 min | the folder of the sign-ins. Off: as above |
| `downloads.rs`, `downloads/service.rs` | 20 s, busy 10 s, waiting 5 s | 60 s | progress of the stores' downloads, read from their files; one look more when the window comes to the front (10 s apart at least). A store that installed or removed a game by itself: the libraries are read again (30 s apart at least), one look after the other (`scanturn.rs`) |
| `friends.rs` | 60 s to 10 min | 5 min | nothing is asked while hidden; back on the screen it asks once, 3 s later, if the last try is older than 2 min |
| `shop.rs` | 60 s to 6 h | 5 min | nothing is asked while hidden |
| `updater.rs` | 6 h | 6 h | one small file from the release page |
| `saves/travel.rs` | 15 min | 15 min | saves of other PCs in the sync folder; off: returns at once |
| `family/mod.rs`, child profile only | 10 s | 30 s, 10 s beside a game | the clock of the play time |
| `phone.rs`, phone feature on only | 5 s | 30 s, 5 s with a phone at hand | whether the PC is still in the same home network |
| `online.rs` | – | – | asleep until the system says that a route came or went, then one look after 2 s of quiet (10 s at most). No timer: while there is no network, or on a system that does not tell, the supervisor above asks for a look every 30 s, only while Hex is seen |
| `phone/server.rs`, phone feature on only | 5 s | 5 s | sleeps in the system until a phone calls (`platform/lan.rs`); 5 s is the longest wait for the end of a lost address |

Hidden with the settings of a fresh install, counted in the code (not measured): 2 moments a minute in which everything happens; the phone feature adds 14 wake-ups.

**Beside a running game**, wake-ups a minute after the first one, counted in the code (not measured). The first minute is busier: a store's window may lie over the game, a splash make way for it.

| | before | now | what it does |
|---|---|---|---|
| `store/launch.rs` | 300 | 30 | the list of programs every 2 s, for the end and the play time. "Play" again, the end of Hex and a game followed from outside ring a bell |
| `stage.rs` | 400 | 120 | is the game's window there, who is in front: every 500 ms; 150 ms as soon as the window is gone or minimised. Hex coming to the front rings |
| `background.rs`, the guard | 96 | 12 | see above |
| all that rests while hidden | 2 moments | 2 moments | the table above; art, shop, friends, sync and sign-ins do nothing while a game runs |
| `frames.rs`, "Watch how smoothly games run" on | 12, two lists each | 12, one list each | the game's process numbers |
| `play/lib.rs`, the same switch, a process of its own | 240 | 240 | reads the frames |
| `family/mod.rs`, child profile | 6 | 6 | the clock of the play time |

Rust, only while something is going on, and over with it: `accounts.rs`, `accounts/accounts.rs`, `accounts/friends.rs`, `accounts/steam.rs`, `addons/host.rs`, `awake.rs` (downloads or a
stream keep the PC awake; a sleep timer that is set looks every 30 s; parked else), `backup.rs`, `commands.rs`, `details.rs`, `diag.rs` (the first two minutes), `display.rs`, `dldone.rs`, `family/ages.rs` (while a parent has the games of a child open), `downloads/butler/licence.rs`,
`downloads/butler/mod.rs`, `downloads/butler/rpc.rs`, `downloads/butler/signin.rs`, `downloads/butler/tool.rs`, `downloads/safe.rs`, `extras.rs`, `frames.rs` (a game runs and "Watch how smoothly games run" is on: its process numbers every 5 s, after two minutes every 15 s), `folderscan.rs` (once, 45 s after the start), `getlauncher.rs` (a launcher's setup is open: a look every 3 s whether it is there, for two hours at most), `gogstart.rs` (2 s, until a GOG game asked of Galaxy is up, over with the launch; 1 s for at most 25 s after an install asked of Galaxy), `libfacts.rs` (facts for the filters: 1.5 s between two hundreds of games, none while a game runs), `gamereturn.rs` (1.5 s at most after "Back to game"),
`hardware.rs`, `haptics/mod.rs` (parked without a rumble; a pad that is known is played on at once, the look for others comes 0.3 to 2 s after a press, once, in the silence), `macpads.rs`, `main.rs`, `mcp.rs`, `mcp/pipe.rs`, `media/mod.rs` (a walk that waits for the window looks once a minute),
`padmouse/mod.rs`, `phoneask.rs`, `platform/clientwin_linux.rs`, `platform/clientwin_macos.rs`, `platform/display_linux.rs`, `platform/drives.rs`, `platform/tool.rs` (a tenth of a second at a time while a tool is asked to stop, 5 s at most), `platform/steam_macos.rs` (once a second after Hex asked Steam to quit, until it is gone, 85 s at most), `platform/unix.rs`,
`platform/windows/desk.rs`, `platform/windows/pointer.rs`, `overlay/shot.rs`, `overlay/others.rs` (once for a screenshot or before Steam's overlay is opened, until Hex's own is off the screen), `overlay/web.rs` (once, up to a second, when the browser beside a game goes on to another game), `overlay/chatwin.rs` (a chat opened over a game stands beside it: a look every 0.7 s until it is closed or the game is in front again), `play/guard.rs` (once a second while Hex's overlay is open over a game, else asleep), `platform/surface.rs` (tests only: the made-up keys), `platform/surface_macos.rs` (the wait for a key on a Mac, in the helper only), `overlay/discord.rs` and `discord/link.rs` (the call of Discord, only when it is connected and only beside a game: asleep until Discord says something; who speaks is asked for only while the overlay is open), `play/lib.rs` (the helper beside a game, a process of its own that is there only with "Watch how smoothly games run" or Hex's overlay on, over with the game: four looks a second while frames are read, ten while a pad is plugged in for the overlay, else none), `platform/windows/toast.rs`, `prompts/mod.rs`, `prompts/after.rs` (40 looks a second at pads and the last input, ten seconds after a game at most), `saves.rs`, `selfshot.rs`, `shop/net.rs`, `shop/titleart.rs`, `shop/wishlist.rs`,
`sources/sqlite.rs`, `stage.rs`, `steamswitch.rs`, `storage.rs`, `store/artlink.rs`, `store/components.rs`, `store/diskuse.rs`, `store/enhance.rs`, `store/launch.rs` (a running game),
`addons/storage.rs`, `downloads/relocate.rs`, `platform/files.rs` (a file another program holds is tried again, a few times), `store/persist.rs`, `store/saves/travel/shelf.rs`, `store/sealed.rs`, `store/squareart.rs`, `store/steamart.rs`, `stream/wake.rs`, `syncfolder.rs`, `sysmod.rs`, `trophies.rs` (a scan of the library is open: one game every 12 s, none while a game runs),
`webprofile.rs` (macOS, after signing out: until WebKit lets go of the session, 4 s at most), `wakeup.rs` (a store's client that starts, 20 s at most), `webcrash.rs` (the web engine stopped: 1 s, 30 s while hidden, until the page is back), `webview_rt.rs`, `winstate.rs`, `xboxhelp.rs` (the help of a failed start asks why, 3 s at most).

The page has no repeating timer while the window is hidden and nothing is going on. `everySeen()` of `parts/quiet.js` stops with the window and runs once when it is back: `parts/topbar.js` (clock
15 s), `parts/hints.js` (2 s), `addons.js` (watchdog and tasks of add-ons, 60 s, only with such an add-on), `parts/couch.js` (system menu open), `parts/timeleft.js` (a child's profile only: the time
left, 60 s). Others live only as long as what they
belong to: `input.js` (a pad is there and the window is seen; every 8 ms for 1.5 s after a press), `parts/goodnight.js` (the countdown), `parts/idle.js` (ambient picture on battery), `parts/opening.js`, `parts/phonerows.js`,
`parts/pinpad.js`, `parts/streamplay.js`, `phone.js` (a phone is in use), `views/friends.js`, `views/padtest.js`, `parts/addondevpages.js`
(their screen is open), `searchindex.js` (titles taken apart, over in a second), `views/background.js` (the next picture of a game after 15 s; ends with the window and starts anew with it).
`addonupdates.js` looks once an hour what is due (each add-on once a day), hidden too. The guard also
finds a function that asks for itself again with `setTimeout`.

## Background mode, battery, weak PCs

* `background.rs` puts the launcher in background mode while the window is hidden or minimised or a game runs: priority BELOW_NORMAL, EcoQoS, WebView2 `MemoryUsageTargetLevel` Low (window out
  of sight), working set trimmed. All of it is undone on show. Store, friends, art and updates wait meanwhile.
* WebView2 is told when the window is hidden (`SetIsVisible`), or the page goes on drawing in the tray. `html.quiet` (hidden window or running game) pauses every CSS animation and any video (`parts/quiet.js`).
* `html.lite` switches blur and filters off for the session after three long tasks (> 80 ms) within 10 s.
* `html.battery`: the backdrop moves in 5 steps a second instead of 10 and changes every 30 s instead of 15 s; a pad nobody has touched for 30 s is read 20 times a second instead of 40. GPU process at
  rest, software drawing: Home 19-21 -> 10-11 % of a core, Library 22-23 -> 9-10, game page 16-17 -> 6-7. Watts were not measured.
* Pictures are resized by `available_parallelism() - 2` threads, six at most (1 in background), each on the lowest priority. All launchers are scanned side by side (`scan_all`).

## The texts in one file

All Russian and English texts are in `i18n.js`, one block per area (`// ==== <area>`). While many branches write texts at once, an area may have its own
`i18n<area>.js`, so that they do not meet in one file; every such file is one more to ask for at the start (27 of them cost about 45 ms at 4x). Afterwards
`node tools/fold-i18n.mjs` puts them back (`--check` says what will happen), then `npx eslint . && npm test && node tools/i18n.mjs && node tools/site/check-demo.mjs`.

## Tried and left out

* `modulepreload` for the whole module graph, and loading the styles of the other screens later: no gain beyond the noise in 21 to 31 starts.
* Building the Store and Settings while idle: the first way there dropped more frames, not fewer.
* Measuring the tiles of all pictures that arrive in one frame together: 18 % less layout under a held arrow, but the Library's first tiles came at 112 instead of 76 ms.
* One shade over the backdrop instead of three: 13 % at 3440x1440.
* Filters, shadows, badges and names of the tiles, switched off one by one: no share that could be told from the noise.
* Home under a held arrow without the logo, the buttons and the facts of the game: 241 and 228 instead of 266 and 245 ms of CPU to the right at 4x, 271 and 260 instead of 263 and 266 to the left: noise; the crossfade of the backdrop decides there.
* A layer of its own for the Store's scroller: no gain. The words of the search built while idle: 18 ms once against 0.9 MB for good.

## Left

* **To measure in the real WebView2**, after the changes of December: `start-cold`, `idle-visible` (a pad cost 5.8 % before its poll became lighter, the budget is 2 %), `home-keys`, `library-scroll`, the `big-*`
  scenarios and the soak.
* **`AppState::init` beside the window: not built.** Two starts of 0.4.9 (`logs/startup.log`): data 36-39 ms, window 195-222 ms, "window created" to "window shown" 46-50 ms, then 140-165 ms to "ui ready". The main
  thread handles messages while WebView2 is being made (`wait_with_pump` in wry), so a second start can come in before `app.manage(state)`, and nothing keeps a later handler from asking the state then: `app.state()`
  panics. At most the 36-39 ms can be won, less what the two take from each other.
* **The 46-50 ms before "window shown"**: put a `diag::step` after each of these and look at 20 starts: `winstate::restore_and_track` (size, place, maximise), `fullscreen::enter`, `sysmod::sync_tray` (makes the icon and
  its menu) and `win.show()`. The rest in between starts threads or reads one small file. If the tray icon costs most, it can come after `win.show()` unless the start is hidden: `setup` holds the main thread, so no
  close comes in between. That shows the window sooner, not the page.
* 5000 games at 4x: a key press in the search still takes more than the budget of 50 ms (typing "dark star" 262 -> 203 ms of CPU, late frames 33 -> 14). The Library under a held arrow: right 457 -> 316 ms,
  late frames 15 -> 7; down 551 -> 511 ms, 92 -> 65; by the wheel 47 -> 11 (medians of 7, software drawing). Measured again on a busy PC:
  search 227 -> 195 ms (9 rounds), right 435 -> 241, down 579 -> 455, late frames 74 -> 51, wheel 46 -> 11 (7 rounds); late frames under a held Down differ a lot from round to round. On Home the crossfade of the backdrop decides.
* One frame of 75-92 ms at the first video of a session: the GPU process sets up its video path. Not removable from the page; it falls on the still poster. The first trailer also leaves about 195 MB in
  Chromium's media stack, the second adds 10.
* Only a person at the PC can confirm: display pacing on 144 / 165 Hz or VRR monitors, GPU memory with a real library, rumble, the tray of the installed build.
