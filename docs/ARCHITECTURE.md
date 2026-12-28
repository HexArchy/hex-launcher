# Hex Launcher architecture and contracts

Hex Launcher is a game launcher for Windows, macOS and Linux (Rust, Tauri 2, static HTML/CSS/ES-module UI). UI text: Russian and English through one i18n module, German, French, Spanish, Brazilian Portuguese, Polish, Turkish, Ukrainian, simplified Chinese, Japanese and Korean in files of their own ([languages.md](languages.md)).
This document holds the contracts between the crates, the backend and the UI. Build and test commands are in `AGENTS.md`.

## Workspace

| crate | owns | depends on |
|---|---|---|
| `hex-core` | pure types and traits, no IO, serde camelCase wire format | serde, thiserror |
| `hex-sources` | one isolated adapter per launcher, `all_sources()`, `scan_all()`; detection of third-party launchers | core, platform |
| `hex-store` | persistence, merge of scans with user state, image allow-list, art pipeline, Playnite import, launch service, game saves, play log, merge rules of backup and sync | core, sources, platform |
| `hex-accounts` | store accounts: key vault, login-window navigation policy, per-store clients (Steam, Epic, GOG, EA beta), owned games, play times, friends, trophies, Steam account switch, sign-in transfer. No Tauri, no UI | core, sources, platform |
| `hex-downloads` | downloads, updates and moves per store: backends, one queue, safe writes to launcher files, butler for itch.io | core, sources, store, platform |
| `hex-shop` | store tab: prices, free games, wishlist (`docs/store-spec.md`) | core, sources, store |
| `hex-addons` | addon manifest, permissions, `AddonHost::call` gate, signatures, updates, catalogue (`docs/addons.md`) | none |
| `hex-addon-cli` | `hex-addon`, the command line for authors: new, check, test, key, pack, sign, verify | addons, platform |
| `hex-platform` | OS capability traits and adapters (`docs/platform.md`) | core |
| `hex-mcp` | MCP server for AI assistants (`docs/mcp.md`); the app plugs its data in through a trait | none |
| `hex-phone` | Hex on the phone: page, home-network server, pairing, fixed command list (`docs/phone.md`); the app plugs its data in through a trait | platform |
| `hex-frames` | how smoothly a game ran, out of the moments of its frames; no IO, no clock | serde |
| `hex-play` | the helper beside a running game (`hex-launcher --frames`): its frames, and Hex's own overlay | frames, platform |
| `hex-discord` | the voice call of the Discord client on this PC; no window, no storage | sources |
| `hex-overlays` | overlays of the launchers: when one may be switched off for a game, and Steam's own switch for it | store, platform |
| `hex-setup` | the setup program people download (Windows only) | none |
| `hex-app` | Tauri shell: thin commands, events, `heximg` and `hexaddon` protocols, `ui/` | all of the above but `hex-addon-cli` and `hex-setup` |
| `hex-mcp-dev`, `hex-e2e`, `hex-perf` | development tools: dev MCP server, UI tests, performance harness (`docs/testing.md`) | none |

A signature in `hex-core` or a `pub` item listed here is a contract. If a change is unavoidable, update this document in the same commit.

## Core types (hex-core)

* `Source` enum, wire = lowercase string: `steam epic ea riot gog battlenet ubisoft xbox itch amazon rockstar vkplay wargaming lesta hoyoplay humble indiegala gamejolt legacy prism hydra heroic lutris crossover thirdparty emulators custom`.
  `Source::ALL` is the launcher-bar order (Steam, Epic, EA, Riot, GOG, Battle.net, Ubisoft, Xbox, itch.io, Amazon Games, Rockstar, VK Play, Wargaming, Lesta, HoYoPlay, Humble, IndieGala, Game Jolt, Legacy Games, Prism/MultiMC instances, Hydra, Heroic, Lutris, CrossOver, third-party,
  emulators, Custom). `make_id(native) -> "steam:578080"`.
* `Game` (wire, camelCase): the TS block below. Pictures are absolute local file paths, never URLs. Optional fields are present as `null`; those marked `?` there are left out when empty.
* `ScannedGame`: what an adapter reports (`source, nativeId, title, installed, installDir?, sizeBytes?, playtimeSecs, lastPlayed?, cover?, hero?, logo?, icon?, exeHint?, away?, system?, files?, runner?, family?`),
  no user state. `Game::merge(scanned, &UserState)` takes the newer last-played; play time: section "Play time".
* `UserState { favorite, hidden, playtimeSecs, lastPlayed?, sessions: [{start, secs}], status?, collections, rating?, note?, playNext?, trophyPins? }`: survives rescans.
  `rating` (1..5) and `note` are written to every copy of a tile, like the status, and are left out when empty. An unreadable value reads as none.
  `playNext` is the place in "Play next" (section "What to play"); `Game.playNext` repeats it and is left out when the game is not in the list.
* `LaunchCmd` is data, never executed in sources: `{"kind":"uri","uri":"steam://rungameid/1"}` or
  `{"kind":"exe","exe":"x.exe","args":[],"cwd":null}`.
* `LauncherInfo { installed, exe? }`, `SourceError` (`NotInstalled | Unsupported | Io | Parse | Other`).
* `trait LibrarySource: Send + Sync { id(); detect() -> LauncherInfo; scan() -> Result<Vec<ScannedGame>, SourceError>;
  launch_cmd(&Game); install_cmd(&Game); open_launcher_cmd() }` (the last three return `Result<LaunchCmd, SourceError>`).
* `Settings` (see below), `LibraryPayload`, `LauncherSummary`, `GameStateEvent`, `GameRunState`, `summarize_launchers()`.
* `SCHEMA_VERSION = 1`.

### Rules for sources
Read-only. Four other places write to a launcher's files: `hex-downloads` (see "Downloads"), the Steam account switch and Hex's own entry in Steam (`hex-accounts`) and the streaming host entry (`hex-app/src/vibepollo.rs`). Copy database files before opening. Never read tokens, cookies or passwords. Never sign in, never execute or install anything.
Return `LaunchCmd` data only. One failing source must not break others: `scan_all` isolates `Err` and panics per source.
Custom games have no adapter: the store owns them (`hex-store/src/custom.rs`).

## IPC contract (Tauri commands and events)

JSON, camelCase. Tauri maps JS argument keys camelCase -> Rust snake_case, so JS passes `{ id }`, `{ source }`, `{ settings }`, `{ fullscreen }`.
Every command returns a Promise; errors reject with a plain string: a short code the UI words, or English diagnostic text. Calls of an add-on (`addons_entry`, `addons_call`, `addons_sanitize*`, `addons_provider_sanitize`) reject with `{code, message}`.

| command | args | returns |
|---|---|---|
| `get_library` | none | `LibraryPayload` |
| `refresh` | none | `null \| true \| LibraryPayload` (rescans all launchers off the UI thread; looks go one after the other, a request that waited for one that began after it does not look again (`scanturn.rs`); `null`: nothing new, `true`: the library went out as `library-changed`, `LibraryPayload`: the same for a page that does not listen yet) |
| `library_heard` | none | `null` (called once per load of the page, after its `listen('library-changed')` has resolved: events sent before that were lost) |
| `game_end_now` | `{id, waiting?}` | `boolean` (Play was pressed while the last run of this game is only waited out: `true` when that run was ended now, `false` when nothing was ended. `waiting: true`: the game of that run never came and the user gave it up, so it ends too unless something of the game runs) |
| `launch_give_up` | `{id}` | `null` ("Stop waiting": the client is not asked for the game again; a game that still comes is followed as ever) |
| `play` | `{id}` | `null` (returns once the command is issued; progress via `game-state`) |
| `play_direct` | `{id}` | `null` ("Start without Galaxy": the GOG game's own program, once, after the `stage` event `late` and while its launch still waits) |
| `xbox_trouble` | `{id}` | `"gone"` (Windows does not have this Xbox game any more), `"services"` (a GDK game without Gaming Services) or `null` (nothing known, also after 3 s); asked only when the help menu of a failed start opens (`xboxhelp.rs`) |
| `open_gaming_services` | none | `null` (their page in the Microsoft Store) |
| `stage_begin` | `{id, away?}` | `null` (`away`: the game runs on another PC, the window to wait for is the streaming program's; launch screen: window full screen and topmost; a watcher waits for the game's window and emits `stage`) |
| `stage_handoff` | none | `null` (the page has faded to black: the window steps down right below the game's window) |
| `stage_show` | none | `null` (the window that waits for the user above the launch screen: to the front again; a permission prompt: Hex is minimised so the taskbar can be reached) |
| `update_view` | none | `{state: UpdateState|null, outcome: {ok, version, notes, place}|null, check: {phase, version}}`: an update question that is open, once after a restart how the update ended, and what the last look for a new version found (`phase`: `none` (this build or system has no updates), `idle`, `checking`, `newest`, `offline`, `failed`, `found`, `later`); the event `update-checked` brings the same `check` |
| `update_answer` | `{answer: "taken"|"yes"|"no"|"place"|"seen"|"again"|"page", place?}` | `boolean`, false when there was nothing to answer. `place` is the page's own note of where the user is; `page` opens the page of that release in the browser, `again` looks for a new version now and asks even about one that was put off |
| `prompts_view` | none | `[{source, id:string|null, title:string|null, kind, canShow}]`: questions the stores ask in their own windows (`src/prompts`) |
| `prompt_show` | `{source}` | `bool`: that window to the front; `false`: the system refused. With kind `silent` the client is opened |
| `prompt_dismiss` | `{source}` | `null`: no more waiting; the store's window is left alone |
| `itch_licence` | `{id}` | `string|null`: the whole licence the user has to accept before the first start |
| `itch_licence_answer` | `{id, accept}` | `bool`: the user's own choice goes to butler; `play` answers `licence` while one is open |
| `stage_end` | none | `null` (launch screen left or finished: not topmost, windowed again if it was) |
| `install` | `{id}` | `"installer"` (the store's install dialog was requested) or `"launcher"` (no install link for this store: only its launcher was opened) |
| `open_launcher` | `{source}` | `null` |
| `open_folder` | `{id}` | `null` (the file manager on `installDir`) |
| `storage_overview` | none | `{drives, games, small, measure}`: drives with used/free/games bytes, installed games largest first; `small`: `{drive, count, bytes}[]`, emulated games without a row of their own; `sizeBytes` includes `modsBytes`, mods outside of the game's folder (disk space screen, `storage.rs`) |
| `storage_measure` / `storage_cancel` | `{force}` / none | `null` (measures game folders whose manifest has no size: one idle-priority thread, waits while a game runs, cached in `disk-sizes.json`; the same thread runs quietly 20 s after a library scan, and the library's `sizeBytes` takes a measured size when the launcher states none) |
| `storage_remove` | `{id}` | `"direct" \| "page" \| "setup" \| "launcher"`: how the game's own launcher was asked (`setup`: an uninstaller opens, a GOG game's own `unins000.exe` without Galaxy, or the one of Riot, Battle.net and EA, `hex-sources/src/removal.rs`: only what the game's entry in the Windows list says, compared part by part and never run as it stands); Hex deletes nothing, it watches for the game to go and rescans |
| `storage_room` | `{source, need}` | `null` when `need` bytes fit where that launcher installs, else `{short: {name, free}, fits}` |
| `set_favorite` | `{id, favorite}` | `null`, emits `library-changed` |
| `set_hidden` | `{id, hidden}` | `null`, emits `library-changed` |
| `set_rating` | `{id, rating: 1..5 \| null}` | `null`, emits `library-changed`; the user's own rating, `Game.rating` |
| `game_note` | `{id}` | the user's private note or `null`. The only way to read it: it is not in `Game`, so library payloads, MCP and add-ons never carry it |
| `set_game_note` | `{id, note}` | `null`; plain text up to 1000 characters, an empty one removes the note |
| `game_copies` | `{id}` | `CopyInfo[]` (`id, source, title, installed, installDir, sizeBytes, playtimeSecs, playtimeFrom, lastPlayed, front, preferred, away`; the copy Play starts first) |
| `save_smart_collection` | `{id: string\|null, name, rules}` | `SmartCollection` (created or changed), emits `library-changed`; rejects with `name taken` when an ordinary or smart collection has the name |
| `delete_smart_collection` | `{id}` | `null`, emits `library-changed` |
| `update_games` | `{ids, change}`, `change` = `{kind:"favorite"\|"hidden", on}`, `{kind:"status", status: string\|null}` or `{kind:"collection", name, on}` (adding creates a missing collection) | `{token, count}`; one save and one `library-changed` for any number of games, unknown ids are skipped |
| `set_play_next` | `{id, on, before?}` | `null`; puts the game before the game `before`, or last; `on: false` takes it out. A new game is refused with `full` when ten are in the list |
| `undo_update_games` | `{token}` | number of games put back; only the newest `update_games` of this run, only the field it changed |
| `library_hltb` | `{warm}` | `{enabled, hours: {[gameId]: number}}` main-story hours from the disk cache; `warm` also looks missing games up in the background, one in two minutes, only while the user's switch is on (then `genres-updated`) |
| `set_preferred_copy` | `{id, on}` | `null`, emits `library-changed` (`on: false`: back to the automatic choice) |
| `separate_copy` | `{id}` | `null`, emits `library-changed` (undoes a join, else splits a same-title copy off) |
| `join_games` | `{id, other}` | `null`, emits `library-changed` |
| `set_user_title` | `{id, title: string\|null}` | `null`, emits `library-changed` (null, empty or the original: back to the original) |
| `pick_user_art` | `{id, kind: "cover"\|"hero"\|"logo"\|"icon", title, filter, own}` | `bool` (false: the file dialog was cancelled) |
| `set_user_art_from_steam` | `{id, kind, appid}` | `null`, emits `library-changed` |
| `reset_user_edit` | `{id, kind: "title"\|<picture>\|null}` | `null` (null: everything), emits `library-changed` |
| `get_settings` | none | `Settings` |
| `set_settings` | `{settings}` (only the changed fields) | `Settings` (clamped, persisted) |
| `window_minimize` / `window_close` | none | `null` |
| `window_toggle_maximize` | none | `bool` (is maximized afterwards) |
| `window_is_maximized` | none | `bool` |
| `window_set_fullscreen` | `{fullscreen}` | `null` (also saved as `startFullscreen`) |
| `full_screen_displays` | none | `{offered:boolean, screens:{id,name,w,h}[], together:boolean}`: the displays full screen can go to; `name` is empty when the display does not say it. `offered` is false with one display (unless another one was chosen), under Wayland and in Game Mode. `together`: with several, whether Hex can keep everything it starts on its own (`sameScreen`; Windows) |
| `get_components` | none | `ComponentInfo[]` (optional downloadable components; today only `realesrgan`) |
| `install_component` | `{id}` | `ComponentInfo` (state `downloading`; returns at once, progress via `component-progress`) |
| `remove_component` | `{id}` | `ComponentInfo` (stops the enhancer, deletes the folder) |

Library, game page and system commands without a section of their own (the rest is documented with its feature below):

| command | args | returns |
|---|---|---|
| `set_status` | `{id, status: "playing"\|"done"\|"planned"\|"dropped"\|null}` | `null` |
| `create_collection` / `delete_collection` | `{name}` | the stored name / `null` |
| `set_in_collection` | `{id, name, on}` | `null` |
| `library_genres` | `{lang}` | `{[gameId]: {id, name}[]}` from the disk cache only |
| `library_platforms` | `{lang}` | `{[gameId]: {windows, mac, linux, wine?}}` from the disk cache only |
| `warm_genres` | `{lang}` | `bool`; first asks for categories, systems and languages of all games without a page, a hundred at a time (`store-cache/facts.json`, 30 days; `libfacts.rs`; genres are not in it), then fetches the missing pages slowly in the background; `genres-updated` after each. A page always wins |
| `library_good_for` | `{lang}` | `{gameId: {pad?, sofa?, online?, offline?, lang?}}`: played with a controller to the end, several people at one screen, together online, should work without a network (`false`: only played over the internet; Steam's marks, and by themselves the games of Riot, Wargaming, Lesta, HoYoPlay and the emulators), texts or voices in `lang`. From the same cached pages as the genres, no request; a field that is missing is unknown |
| `network_gone` | `{}` | `bool`: this computer has no way out. `false` also when the system cannot tell |
| `quit_game` | `{id, force}` | number of windows or processes reached. `false` asks the windows to close, `true` ends the processes inside the install folder, never launchers or anti-cheat |
| `game_window` | `{id}` | `true` when the running game has a window Hex can bring to the front. Only processes the launch tracker counts to that game, no store helper; `false` on Wayland and in Game Mode |
| `game_return` | `{id}` | brings that window to the front (`ClientWindows`, activation only, the process is never opened); `false`: no window, or the system did not switch |
| `game_process_count` | `{id}` | how many processes `quit_game` would reach |
| `games_running` | `{}` | the `game-state` payloads of what runs now, for a page that was loaded later |
| `frames_view` / `frames_set` | `{}` / `{on}` | `{available, on, access: "given"\|"afterSignIn"\|"missing", given}` ("Watch how smoothly games run"); `given`: the right came through Hex |
| `frames_allow` | `{on}` | the same; gives this Windows account the right to see frames and switches on, or takes back what Hex gave and switches off. Else `declined` (Windows got no yes), `cannot` (this PC does not let it be changed) or `failed`, and nothing has changed |
| `frames_last` | `{id}` | how the game ran the last time, any copy: `{at, secs, word?, why?, fps?, low?, stutters, lost}`, or `null`; `frames-changed` (the id) when there is a new one |
| `ingame_view` / `ingame_set` | `{}` / `{change: {on?, call?, counter?, corner?, rest?}}` | `{offered, on, call: "both"\|"middle", middle: bool /* that button can be told here */, counter: bool \| null /* no frames are read */, corner, rest: bool \| null /* Steam is closed beside games of other launchers; null: no Steam that Hex may close */}` ("Hex over games"); a grown-up only |
| `ingame_game` / `ingame_game_set` | `{id}` / `{id, choice: bool \| null}` | `{offered, guarded, choice, all}`; `null`: as for all games. The event `ingame-pictures` (the id) asks the page for the captures of that game |
| `session_fix` | `{id /*the copy*/, start, secs, pin?}` | `null`; how long a recorded session counts, 0 = not at all, never more than it was. Emits `library-changed`. In a child's profile only with a parent's PIN |
| `get_game_details` | `{id, lang}` | `{appid, hasData, shortDescription, about[], developers[], publishers[], releaseDate, genres[], movies[{id, name, thumbnail, mp4, webm, hls, dash}], screenshots[{thumb, full}], sizeBytes, source}` |
| `get_game_reviews` | `{id, lang}` | `{hasData, scoreDesc, score, positivePct, total, items[{text, up, hours}]}` |
| `get_game_post` | `{id, post, lang}` | one post of the list below that came without its text (`more`), or `null`. Only a post the list on disk names; kept for 30 days |
| `get_game_news` | `{id, lang}` | `{id, at, title, lead, blocks[], cut, url, more, from: "steam"/"riot"}[]`, rejects when nothing could be read: the developer's own update notes from Steam news, newest first, at most 10, 6 h on disk, older when offline. In the language of the interface where the studio wrote them in it: the store's event list gives the words, matched by the second of the post; which posts are shown is decided by the English ones. VALORANT and League of Legends (also from Epic): the list of their own site and the text of the newest post, two requests; the others have `more`. `blocks` is a flat list made by `hex_shop::markup` (`k`: `h`, `p`, `q`, `li`, `img`, `table`), never markup |
| `help_places` | `{id, lang}` | `{places: {kind, url, host, count, ru}[], partial}`: where a stuck player finds help for this game, best first, at most 6 (`hex_shop::guides`: Steam community guides, wiki, PCGamingWiki, Discord or site; Wikidata is CC0). Only what is known to exist; `partial`: a service did not answer. Asked for only when the user opens the list |
| `help_open` | `{id, kind, achievement, to, lang}` | opens a place of the list just given, by its `kind`, or (`kind` null) a web search for the game or one achievement; `to`: `browser` or `phone` (rejects without a connected phone and for hidden games). The page never sends an address; it is checked in Rust again (`guides::allowed`) |
| `game_updated_since` | `{id}` | when Steam updated the game after it was last played (from the local `appmanifest`, no network), else `null` |
| `get_store_size` | `{id, lang}` | bytes or `null` |
| `get_pcgw` | `{id}` | `{title, url, saves[], saveRows[{os, path}], cloud, hdr, ultrawide, controller, net}` or `null` (PCGamingWiki) |
| `get_hltb` | `{id, title: string\|null}` | `{name, main, plus, full}` or `null` (HowLongToBeat, only while switched on) |
| `get_extras_settings` / `set_extras_settings` | none / `{enabled?, key?, profile?, hltb?}` | `{enabled, hasKey, profile, hltb}`; the key itself is never returned |
| `get_launch_options` | `{id}` | `{args, exe, exes[], tasks[{name, exe, args, primary}] (starts GOG lists by name, `goggame-<id>.info`), argsDirect, canVerify, canUninstall, manageOpensPage, ownUninstaller, skipArg, skipLauncher, galaxy}` |
| `proton_info` | `{id}` | `{tools: [{name, label}], current, canSet, running}`; `null` where Steam does not play the game through Proton (always outside Linux) |
| `proton_set` | `{id, tool, anyway}` | `{info, saved}`; `tool: null` = as Steam decides. Errors `saves` (nothing changed, `anyway` goes on without a copy), `gone`, `unreadable`, `dry-run`, `busy` and those of the account switch |
| `proton_open` | `{id}` | the game's properties in Steam |
| `discord_view` / `discord_link` / `discord_cancel` / `discord_unlink` / `discord_page` | `{}` / `{app}` / `{}` / `{}` / `{}` | `{linked, stale, app, shared}`; `shared`: Hex has an application of its own at Discord, and an empty `app` links through it. `discord_link` waits for the person's answer in Discord. Errors `number`, `closed`, `busy`, `declined`, `application`, `network`, `failed`. `discord_page` opens Discord's page for developers; a grown-up only |
| `overlay_info` | - | `{steam, bar, steamOpen, byHand: [name]}`: the overlays of other programs. `steam`, `bar` (Game Bar): `"on"`, `"off"` (switched off by Hex, which can put it back) or null (not here, or off without Hex); `steamOpen`: Steam would be closed and started again; `byHand`: running programs whose overlay only they themselves switch off |
| `overlay_set` | `{steam?, bar?}` (`true`: off) | the same; each by itself, `false` puts back what was there before. `steam` closes a running Steam and starts it again: the UI asks before. Errors `busy`, `not here`, `game-running` and the others of `SwitchError`, `unreadable`, `write-failed` |
| `set_launch_options` | `{id, args, exe: string\|null, skip?}` | `null` |
| `game_verify` / `game_uninstall` | `{id}` | `null`: the store's launcher is asked and does it. Only an itch.io game Hex installed is deleted by Hex (butler) |
| `steam_properties` | `{id}` | `null`: Steam's window for this installed game (`steam://gameproperties/<appid>`, an undocumented link): branch, language, DLC |
| `open_external` | `{url}` | `null`; https only, on hosts of Steam, `www.protondb.com` and `cmsassets.rgpub.io` (Riot trailers) |
| `path_list` / `path_picked` | `{dir: string\|null}` / `{path: string\|null}` | `{path, parent, folders[{name, path}], files[{name, path}]}` / `null`: the file list in the page when the system has no dialog; works only while a `pick-path` question is open |
| `platform_capabilities` | none | `{os, capabilities[{capability, support}], features}`, see `docs/platform.md` |
| `screen_reader` | none | `bool`: a screen reader runs, the built-in speech keeps quiet |
| `speak_aloud` | `{text, lang}` | `bool`: said by a voice of the system (`""` = stop). `false` on Windows and macOS, where the page speaks by itself |
| `mac_pads` | none | `{name, battery, charging}[]` (empty off macOS) |
| `haptic` | `{name}` | `bool`; `false`: the page may use the browser's Gamepad API. Names: `focus edge select back open launch error trophy preview` |
| `haptic_status` | none | `{kind, conn}[]` |
| `display_info` | `{id}` | `{screens: [{id, name, main, mode: {w, h, hz}, hdr: bool\|null, modes[]}], outputs: [{id, name, current}], plans: [{id, name, current}], streaming, pref, here:id\|null /*where a game without a display of its own opens; null = the main one*/, others, followed, hdrGame}`; `hdrGame` only from PCGamingWiki facts already on disk |
| `display_set_pref` | `{id, pref: {hdr, mode, modeOn, screen, sound, plan}\|null}`; the three devices are `{id, name}` | `null`; error `untried` for a mode nobody has seen on that display |
| `display_try` | `{screen, mode}` | seconds until it goes back by itself; errors `busy`, `streaming`, `gone`, `failed` |
| `display_try_end` | `{keep}` | `true`: seen in time, may be saved. The old mode comes back either way |
| `get_launch_mode` / `enter_big_screen_cmd` | none | `{bigScreen, noSound, play}` (`noSound`: started with `--no-sound`; `play`: a game id from `--play=`, given once, else `null`; `play-asked` tells a running page to ask) / `null` |
| `vibepollo_status` | none | `{found, name, installed, games: id[], ownList}` (`ownList`: its configuration names another list of apps, which Hex leaves alone) |
| `vibepollo_add` / `vibepollo_remove` | none | `{status, elevated}` (remove takes the single games off too) |
| `stream_*` | | see [Playing from another PC](#playing-from-another-pc) |
| `list_wallpapers` / `open_wallpapers_folder` | none | `{name, path}[]` / `null` |
| `notes_list` | none | `{items[{id, kind, title, body, at, read, key}], unread}`: the notification centre, at most 100 |
| `notes_read` / `notes_clear` | `{id: number\|null}` (null: all) / none | unread count / `null` |
| `profiles_list`, `profile_create`, `profile_rename`, `profile_delete` | none, `{name}`, `{id, name, pin?}`, `{id, pin?}` | `{id, name, active, child}[]`; at most 8, the first profile has an empty name until it gets one |
| `profile_switch` | `{id, pin?}` | `null`; restarts the launcher |
| `family_*` (17 commands) | see "Family" | the state of the PINs and child profiles |
| `cache_info` / `clear_cache` | none / `{kind: "store"\|"art"}` | `{storeBytes, artBytes}` |
| `get_data_notices` | none | `{kind, file}[]`: `restored`, `mended`, `reset`, `undone`, `undoLost`. The page tells the worst one; `open_data` leaves a note of kind `data` for each (`title` = the kind, `key` = the file), which opens Backups |
| `export_diagnostics` | `{text?}` | path of the redacted report in `backups/`, below what the user wrote when it could not be sent; also shown in the file manager |
| `bug_report_preview` | none | `{version, os, diagnostics}`: everything a report would hold besides the user's text (`bugreport.rs`; free text goes through `scrub.rs`). Kept until the next one |
| `send_bug_report` | `{text, withDiagnostics}` | report number; posts the previewed text to `hexlauncher.hexarch.me/report`, only on the user's press; an error when nothing was previewed |
| `quit_app` | none | `null` |

Store tab (`src/shop.rs`, types in `hex-shop`). `docs/store-spec.md` has `shop_home`, `shop_search`, `shop_page`, `shop_wishlist_add`,
`shop_wishlist_remove`, `shop_wishlist_import_steam`, `shop_get_settings`, `shop_set_settings`, `shop_open_external`, `shop_mark_seen`, `shop_rates`. Besides these:

| command | args | returns |
|---|---|---|
| `shop_page` | also `cached?: boolean` | `StorePage`, see "A store page in three questions" |
| `redeem_open` (`src/redeem.rs`) | `{source}` | opens the place where this store takes a game key. The key is never an argument: `ui/js/redeem.js` puts it in the clipboard |
| `shop_front` | `{lang}` | `{topSellers, newReleases, comingSoon, genres, updatedAt, offline}` |
| `shop_catalog` | `{query: CatalogQuery}` | `{items, nextStart, hasMore, total, offline, stale}` |
| `shop_catalog_meta` | `{lang}` | `{genres, tags, currency, priceSteps, offline}` |
| `shop_catalog_extra` | `{source: "gog"\|"epic"}` | `CatalogItem[]` |
| `shop_related` | `{key, lang}` | `{dlc, demo, similar, byDeveloper, developer, offline}` |
| `shop_hardware` | `{key, lang}` | `{verdict: {level, parts, fine, need, have}\|null, strange, newer, via: "crossover"\|"proton"\|null, tier, rated: "deck"\|"machine"\|"steamos"\|null, valve, firmware: "secureBoot"\|"tpm"\|null, wont, antiCheat: "all"\|"online"\|null, antiCheatAt, text: {min, rec}}`; `null` for a game that is installed or was played here. Riot's games: Riot's own list (`fit/riot.rs`), only on Windows. Judged by `hex_shop::fit` (own classes of cards and processors, unknown stays unknown); the PC comes from `SystemInfo::hardware()` and is not sent anywhere. `newer`: parts from after the tables ([will-it-run.md](will-it-run.md)); `wont`: a real obstacle, the install dialog repeats the sentence |
| `shop_wont_run` | `{lang}` | keys of the wished games with a real obstacle, from pages kept on disk; missing pages are fetched one in 15 s and show the next time |
| `shop_ignore` | `{key, on}` | `null` |
| `shop_wishlist_target` | `{key, minor: number\|null}` | the target price as `Money` or `null` |
| `shop_wishlist_import_profile` | `{input}` | `{added, total, status}` |
| `shop_recent` | none | `StoreItem[]` |
| `shop_sales` | none | `{id, store, startsAt, endsAt, active}[]`, only dates the store has published |
| `shop_refresh` | `{force?}` | `null` |
| `shop_title_art` | `{title}` | a `data:` URL or `null` |
| `shop_art_search` | `{term}` | `StoreItem[]` |

**A store page in three questions.** Hex asks Steam's store at most 150 times in five minutes, 200 ms apart, so a page asks only for what it shows. `api.steampowered.com` (names, sale ends, news) is counted apart with the same numbers, and so is background work (60, 600 ms apart): `Gates` in `hex-shop/src/net.rs`. The first request refused in a window is a line in the log.

| `cached` | what comes | what it costs |
|---|---|---|
| left out | everything in one answer; `pending` is empty. Nothing in the UI asks it | up to four calls to Steam, and the slowest shop |
| `true` | what is on disk, however old (`price.stale`, `price.fetchedAt`). Without a page on disk: `title` as handed over, `steam`, `best`, `info` are `null` | no request, a few ms; "recently viewed", wishlist and price history stay as they are |
| `false` | the full answer | up to four calls to Steam; three seconds at most for GOG, Epic and plati.ru |

`pending` names the shops (`steam`, `gog`, `epic`, `plati`) whose answer is not in the page: one row "comparing" stands for them instead of "no data" (whatever
`plati.note` and `official[].note` say), and `best` is only the best so far. The page asks in this order:

1. At once, without a question: the tile it was opened from (`title`, `image`, `hero`, `price` or `priceNow`, `ownership`, `inWishlist`; `tilePage` in `ui/js/storeoffers.js`). A tile
   without `ownership` or `inWishlist` is not enough for a page.
2. `shop_page {key, title, lang, cached: true}` and `shop_page {key, title, lang, cached: false}` together. The first is painted only while the second is not
   there; the second replaces it, the focus stays on the row with the same key (`steam`, `gog`, `epic`, `plati:<url>`, `fold`, `target`, `req`). The row "comparing" stands on
   top while plati.ru is pending (mostly the cheapest) and below the prices for the other shops, so an answer takes the place that waited for it. What was changed by hand meanwhile
   (wishlist, target price, not interested) wins over an answer asked for before.
3. With `pending` in the second answer: on `shop-changed {what: "page", key}` once more with `cached: true`. What is `pending` in that answer did not answer
   and is shown as "no data"; it is not asked for again until the page is opened anew. The event may come before the second answer is painted: remember it.

A page asked again after a purchase (`onBought`) uses `cached: false`. `shop-changed` with `page` or `rates` needs no `shop_home`; on `rates` the page drops
`state.shopRates` and asks `shop_rates`, which waits two seconds at most.

`shop_wishlist_add` answers once the game is saved: `priceNow` is `null` unless its price was known. `shop-changed {what: "wishlist"}` comes twice, at once
and with the price. Until the second one a tile without a price must not say that the game is not sold here.

The catalogue and the arrow keys need no new question. `shop_catalog` gives the next page for `query.start = nextStart`; items of earlier pages do not
change with it, so cells are appended. A cell is drawn anew when one of these differs: `price`, `free`, `ownership`, `inWishlist`, `ignored`, `score`, `comingSoon`;
all of them after `libVer`. Cards (`.scard`, `.tile`, `.wtile`, `.pcard`) never scroll, so a scan for scrolling areas may leave them out with all they hold.

MCP server settings (`src/mcp.rs`, `docs/mcp.md`): `mcp_get`, `mcp_set_enabled {enabled}`, `mcp_revoke` (new token) and `mcp_forget_clients` return
`{enabled, running, error, protocol, exe, claudeDesktop, claudeCode, generic, trusted[]}`; `mcp_audit {limit?}` returns `{at, client, tool, outcome, note}[]`, `mcp_audit_clear` empties it;
`mcp_answer {id, decision: "once"|"always"|"deny"}` answers an `mcp-confirm` question.

Hex on the phone (`src/phone.rs`, `docs/phone.md`): `phone_status`, `phone_set_enabled {enabled}`, `phone_code {show}` (a new pairing code, or none) and `phone_remove {id}` return
`{enabled, active, net: "off"|"on"|"public"|"none"|"busy", knowsPublic, networkSettings, addresses[], code: {code, left}|null, devices: {id, name, seen, here, answers}[], full}` (the last four only while on).
`phone_report {report: {front, screen, overlay, layer, hidden, field: {id, label, value, max, lines}|null}, lang}` tells what is on screen, only while a phone is connected (`ui/js/phone.js`);
`phone_here` lists the phones that have the page open (`{id, name}[]`), for "To the phone" in the gallery. `phone_network_settings` opens the network page of Windows. The phone's own requests are not commands of this list: they end in the `phone-*` events below.

```ts
type Source = "steam"|"epic"|"ea"|"riot"|"gog"|"battlenet"|"ubisoft"|"xbox"|"itch"|"amazon"|"rockstar"|"vkplay"|"wargaming"|"lesta"|"hoyoplay"|"humble"|"indiegala"|"gamejolt"|"legacy"|"prism"|"hydra"|"heroic"|"lutris"|"crossover"|"thirdparty"|"emulators"|"custom";
interface HeroArt { path:string; width:number; height:number; kind:"hero"|"upscaled"|"lanczos"|"background"|"playnite"|"screenshot"|"storehero"|"user" }
interface ComponentInfo { id:string; version:string; state:"absent"|"downloading"|"ready"|"failed"; progress:number /*0..1*/; error:string|null; sizeBytes:number|null }
interface Game { id:string; source:Source; system?:string /*console of an emulated game*/; title:string; installed:boolean; away?:true /*its drive is not connected*/; owned:boolean /*installed or bought on a signed-in account*/; family?:true /*played through the Steam family, no copy bought*/; installDir:string|null; sizeBytes:number|null;
  playtimeSecs:number; playtimeFrom:'store'|'playnite'|'hex'; lastPlayed:number|null; cover:string|null; hero:string|null; heroes:HeroArt[]; logo:string|null; icon:string|null;
  square:string|null /*square tile art*/; favorite:boolean; hidden:boolean; exeHint:string|null; status:string|null; collections:string[]; rating:number|null; addedAt:number|null; installedAt?:number /*installed on this PC while Hex looked*/; playNext?:number;
  originalTitle?:string /*only when the user renamed the game*/; edited?:("title"|"cover"|"hero"|"logo"|"icon")[] /*what the user changed*/;
  copies?:{ id:string; source:Source; installed:boolean; away?:true }[] /*only on a tile with several copies, the tile's own id first*/ }
interface LauncherSummary { source:Source; name:string; installed:boolean; gameCount:number; installedCount:number }
interface LibraryPayload { games:Game[]; launchers:LauncherSummary[]; collections:string[]; smart:SmartCollection[] }
interface Settings { view:"home"|"library"; segment:"installed"|"all"|"favorites"|"hidden"; sort:"recent"|"added"|"name"|"time"|"size";
  launcher:Source|null; coverSize:number /*120..360*/; showHidden:boolean /*0.4 and older; read once for one message, then off*/; startFullscreen:boolean; rescanOnStart:boolean; gogGalaxy:boolean /*GOG games through Galaxy, default false*/; reduceMotion:boolean; aiUpscale:boolean /*opt-in, default false*/;
  textSize:"auto"|"standard"|"large"|"largest" /*auto = Environment.textScale*/; contrast:"auto"|"on"|"off" /*auto = prefers-contrast or a contrast theme of the system*/; readAloud:boolean /*a voice of the system names what has the focus; default false*/;
  homeRows:{id:string;on:boolean}[] /*order and switches of the Home rows, at most 80*/; homePins:string[] /*game ids at the front of Home, at most 60*/ /*both keep ids the UI does not know*/;
  setupDone:boolean; setupOffer:string; language:string /*"auto" or a code of hex_core::Lang: en ru de fr es pt-BR pl tr uk zh-CN ja ko*/; downloadArt:boolean; artByTitle:boolean; autostart:boolean; disabledLaunchers:Source[] /*from setupDone on: next section*/;
  uiScale:number /*80..150*/; tray:boolean; startMinimized:boolean; bigScreen:boolean; bigScreenOnPad:boolean; vibration:"off"|"soft"|"normal"|"strong"; uiSounds:boolean; padConfirm:"auto"|"bottom"|"right"; padDeadZone:number /*percent, 5..40*/; padMouse:boolean; padMouseSpeed:"slow"|"standard"|"fast"; padMouseHint:boolean /*its explanation was shown*/; lightBar:"keep"|"dim"|"off";
  theme:"dark"|"graphite"|"black"; accent:"white"|"silver"|"grey"; wallpaper:string|null;
  idleScreen:0|3|5|10 /*minutes without input until the idle screen, 0 = off*/; idleShots:boolean /*it shows the user's screenshots too*/; idleFavs:boolean /*it shows the favourites of the gallery and nothing else, while there are any*/;
  fullScreenOn:{id:string; name:string}|null /*the display for full screen, null = where the window is; away = the same*/; sameScreen:boolean /*games and store windows open on the display Hex is on*/; screenEdges:number /*tenths of a percent that stay free on each side, 0..50*/;
  notifyUpdates:boolean /*"download finished" also for updates a store made by itself*/; noticeOutside:boolean /*see "Games started elsewhere"; default true*/ }
```

`LibraryPayload.launchers`, in `Source::ALL` order: Steam, Epic, EA, Riot, GOG, Battle.net, Ubisoft and Xbox always; itch.io, Amazon, Rockstar, the launchers of `hex-sources::more` and Hydra when installed or with games; Heroic, Lutris, CrossOver, third-party, emulators and custom only with games.
Counts exclude hidden games. The UI dims launchers with `gameCount == 0` and moves them to the end.

Events (Tauri `listen`):

| event | payload |
|---|---|
| `library-changed` | `LibraryPayload`, or the same as a JSON string (`onLibraryChanged` reads both) |
| `details-updated` | `{id, kind: "details"\|"reviews"}`: a newer answer for that game is on disk |
| `storage-changed` | `{state: idle\|running\|paused, done, total}` (measuring progress; sizes or removals may have changed) |
| `library-save` | `{ok}`: library changes cannot be written to disk (full, read-only), or can again |
| `prompts-changed` | `{items, died: Source|null}`: the questions of the stores changed; `died`: a client closed with its question open |
| `game-state` | `{id:string, state:"launching"|"running"|"stopped", outside?:true}`; `outside`: started elsewhere, see "Games started elsewhere" |
| `stage` | `{id:string, phase:"game"|"cover"|"back"|"launcher"|"front"|"late"|"wake", store?:string, reason:""|"exit"|"focus"|"foreign"|"timeout"|"stopped"|"game"|"steam"|"store"|"play"|"gone"|<prompt kind>}` (`game`: the game's window is in front, fade out and call `stage_handoff`; `cover`: the window handed to closed while the game runs, fade back from black to the launch screen; `back`: return to the launcher; `launcher`: a pre-launcher (`game`) or Steam's question about launch arguments (`steam`), a store window that stays (`store`), a client that only opened the game's page, where the user presses Play (`play`), or a store's question (a prompt kind) is above the launch screen, `gone` when it closed, `store`: whose window it is when that is not the game's own store; `front`: the game's minimised window is being restored, do not start the return; `wake`: the store in `reason` is being started first) |
| `component-progress` | `ComponentInfo` (every change while installing, and after install/remove) |
| `genres-updated` | a number; cached genres or play times (HowLongToBeat) grew, read them again |
| `window-fullscreen` | `bool` |
| `power-source` | `bool`: the computer runs from its battery (first answer: `Environment.onBattery`) |
| `drives-changed` | nothing; a drive or memory card came or went, the page calls `refresh` |
| `system-woke` | nothing; the computer slept and the network is back (or a minute has passed) |
| `network-gone` | `bool`; the network went (`true`) or is back (`false`), told once per change |
| `big-screen` | `{launch, play?}`: big-screen mode was asked for; `play`: and this game |
| `notes-changed` | unread count |
| `note-open` | id of the note whose system notification was clicked (Windows); never in a locked profile |
| `download-done` | `{id, title, kind, more}` while Hex is in front; `title` and `id` are empty for a hidden game |
| `couch-later` | `{action, left, timer}`: the countdown to a planned sleep or shutdown runs; `{action, left: 0, ask: true}`: the time has come over a running game and Hex asks; `{action: null}`: it is over |
| `play-asked` | none: a second start named a game, `get_launch_mode` has it |
| `app-command` | `"settings"`: chosen in the menu bar of macOS |
| `shop-changed` / `shop-badge` | `{what: "home"\|"wishlist"}`: that part of the store tab changed; `{what: "rates"}`: `shop_rates` has new ones; `{what: "page", key}`: the shops that were `pending` on this page are through / `bool` |
| `shop-target-hit` | `{key, title, to}[]`: wishlist games that reached the user's price |
| `mcp-changed` / `mcp-confirm` | none / `{id, client, gameId, title}`: an assistant wants to start this game |
| `phone-changed` | `{active, paired}`: the state of Settings > Phone and other PCs > Phone; `paired` = the name of a phone just let in |
| `phone-step` / `phone-text` / `phone-play` / `phone-note` | `{step, screen, overlay, layer}` / `{field, text, done}` / a game id / a game id (its note was written on the phone): what an allowed phone asked for (main window only) |
| `pick-path` | `{title, folder: bool}`: choose a path in the page (no system dialog, or a controller was used last: every command that opens a file or folder dialog takes `own: bool` for that, set in `ui/api.js`) |

Events of one feature are in its section: `prepare-progress`, `account-changed`, `signin-share-changed`, `launcher-setup-changed`, `steam-accounts-changed`, `downloads-changed`, `friends-changed`, `social-joinable`,
`media-changed`, `trophies-changed`, `custom-drop`, `folder-scan`, `folder-drop`, `saves-changed`, `sync-changed`, `sync-password`, `settings-changed`, `update-changed`, `pad-mouse`,
`frames-changed`, `family-lock`, `family-changed`, `family-answer`.

`ui/api.js` is the only place that calls `window.__TAURI__`; everything else uses `api.*`, `onLibraryChanged`, `onGameState`, `imgUrl`.
When `window.__TAURI__` is absent it uses `ui/mock.js` (same commands and shapes, made-up games, simulated play).


## Distribution backend (wizard, setup, installer) - contract

Hex Launcher is installed by other people on their own computers. Nothing may depend on one machine: no fixed drive, user name or game id. A launcher that
is absent only means fewer sources. The text of the interface lives in `ui/js/` (`i18n.js`: ru, en; `lang/`: the others), what the native side says itself in `src/texts.rs` and `lang/`; else the backend only returns data and English diagnostics.

### Settings added (hex-core `Settings`, camelCase, every field optional on read)

| field | default | meaning |
|---|---|---|
| `setupDone` | false | the first-run wizard was completed or skipped. THE flag the brief calls "onboarded" (JSON key `onboarded` is also accepted on read, written as `setupDone`). Migration: an existing library without the key is treated as done, `downloadArt` = true |
| `setupOffer` | "" | steps the first start left out: `new` (not shown yet), `seen` (its row is in the menu), "" (nothing to offer: all of their pages were seen, or it was turned down). Not taken from a backup |
| `autostart` | false | start with the system (`"<exe>" --autostart`): `HKCU\...\Run` value `Hex Launcher`, an XDG autostart file or a LaunchAgent. `set_settings` applies it; the returned `Settings.autostart` is the REAL state (false if the write failed or macOS holds the entry back; then `autostartBlocked: true` comes with it) |
| `disabledLaunchers` | [] | launchers the user switched off in the wizard / settings. Their games disappear from `Game` list and counts, they are not scanned; the launcher stays in `launchers[]` with `installed` as detected and `gameCount` 0 |
| `language`, `downloadArt` | auto, true | language of the UI; fetch pictures from the stores |
| `artByTitle` | true | also send the names of games to the search of Steam, Microsoft and PlayStation for pictures (only with `downloadArt`). `Store::may_send_title` / `may_fetch_art` are the one place that decides; both say no for hidden games |

### Commands added

| command | args | returns |
|---|---|---|
| `get_environment` | none | `Environment` |
| `detect_launchers` | none | `LauncherDetection[]` (async: runs a real scan of every adapter, stores the result, emits `library-changed`; seconds on a big library) |
| `detection_report` | none | `string` (async: the detection report of the last scan, per adapter: paths and registry keys checked, entries read and dropped with the reason; probes every adapter when nothing was scanned yet; profile folder written as `%USERPROFILE%`; first the store files that are missing, unreadable or in an unknown format, without games or accounts) |
| `detect_playnite` | none | `PlayniteInfo` (cheap, file checks only) |
| `import_playnite` | none | `PlayniteImportReport` (async; needs `PlayniteInfo.found`; emits `library-changed`; rejects with an English string on failure) |
| `cancel_component` | `{id}` | `ComponentInfo` (stops a running download as soon as the next data chunk arrives, state becomes `absent`, partial files are deleted). Retry = `install_component` again |
| `start_preparation` | none | `PrepareState` (returns at once; does scan -> Steam art -> enhancer in the background, idempotent while running) |

```ts
interface Environment { version:string; clock:string /*time of day as the system writes it: h23, h12 or a locale tag, '' unknown; util.js clockText / clockOpts*/; textScale:number /*text size of the OS in %, 100 when unknown*/; highContrast:boolean /*Linux only, elsewhere the media query says it*/;
  panelMm?:number /*diagonal of the built-in screen when it is the only one that is on; read once, by the first start*/; onBattery:boolean;
  systemLanguage:string /*a code as in Settings.language, en when Hex does not speak it*/; vulkan:boolean /*the AI enhancer can run: vulkan-1.dll on Windows, libvulkan.so.1 on Linux, always true on macOS*/; sandboxOff:boolean /*this run has no WebView2 sandbox*/; dataDir:string; portable:boolean /*data lives next to the exe*/; installedGameCount:number }
interface LauncherDetection { source:Source; name:string; installed:boolean /*launcher found on this PC*/; gameCount:number; installedCount:number; enabled:boolean /*not in disabledLaunchers*/; error:string|null }
interface PlayniteInfo { found:boolean; dataDir:string|null; reason:"ok"|"no-playnite"|"no-exporter"|"no-powershell" }
interface PlayniteImportReport { imported:number; matched:number; unmatched:number; duplicates:number; imagesCopied:number; imagesFailed:number }
interface PrepareState { phase:"idle"|"scanning"|"art"|"done"; done:number; total:number /*units of the current phase; total 0 = unknown*/;
  label:string|null /*launcher name or game title being processed*/; offline:boolean /*art downloads could not reach the network*/; error:string|null }
```

`detect_launchers` returns one entry per adapter in `Source::ALL` order (no `custom`). The UI shows `installed` ones with logo, `gameCount` and a toggle that writes
`disabledLaunchers` through `set_settings`; the rest quietly as "not found". `PlayniteInfo.found` is true only when Playnite's `library\games.db` AND its `LiteDB.dll` exist and
`tools\export-playnite.ps1` (shipped next to the exe) and `powershell.exe` are present. Playnite is only ever read (copies of its files).

Events added: `prepare-progress` (payload `PrepareState`, at most about 5 per second). `component-progress` already carries real download progress (0..1) for the 45 MB archive;
`failed` with `error` is e.g. offline, checksum mismatch or no disk space: the UI turns `error` into plain Russian/English and offers Retry.
The wizard flow the backend supports: `get_environment` -> (language) -> `detect_launchers` -> `detect_playnite` / `import_playnite` -> `install_component` / `cancel_component`
-> `set_settings{startFullscreen, autostart, ...}` -> `set_settings{setupDone:true}` + `start_preparation`. Nothing is written to the PC outside the data root except the autostart
entry (and what the installer does).

### Portability rules (audit result)

* No machine path in code: the VALORANT art folder is gone (`ImportOptions.art_dir` defaults to `None`); Playnite folders come from `%APPDATA%` / `%LOCALAPPDATA%`; Steam, Epic, EA, Riot,
  GOG, Ubisoft, Battle.net are found through registry and well-known per-user locations on every PC.
* EA offer ids come only from local evidence: the EA app logs on that PC, remembered in `<data root>\ea-offers.json` (so rotated logs do not change a game's id). No built-in table.
  Steam art for Apex-like cross-store games is chosen by title match, not by a fixed id table.
* Data root: `HEX_DATA`, else `<exe dir>/data` if it exists, else `%USERPROFILE%\.hex-launcher` on Windows, `$XDG_DATA_HOME/hex-launcher` on Linux, `~/Library/Application Support/Hex Launcher` on macOS.

### Installer

`cargo tauri build --bundles nsis` (tauri-cli installed with `cargo install tauri-cli --version "2.13.1" --locked --root target/tools`; this version, because `hooks.nsh` uses variables of its NSIS template), config `crates/hex-app/tauri.conf.json` + `crates/hex-app/installer/`:
per-machine NSIS (`installMode: perMachine`: `C:\Program Files\Hex Launcher`, the installer and every update ask for administrator rights; an old per-user copy in `%LOCALAPPDATA%\Hex Launcher` is removed after install, its shortcuts re-pointed on update), languages Russian + English, start-menu shortcut always, desktop shortcut optional (MUI finish-page checkbox), WebView2 bootstrapper
on every first install (`hooks.nsh`: over HTTPS, run only when Microsoft signed it; Tauri's own section is off because NSIS downloads over plain HTTP), upgrade in place over an older version, uninstaller asks whether to remove user data (default: keep; asks only about `%USERPROFILE%\.hex-launcher`, deletes nothing else; administrator rights never follow a junction in a user's folder).
`tools\export-playnite.ps1` and `THIRD-PARTY-NOTICES.txt` are installed next to the exe. Output: `dist\HexLauncher-<version>-windows-x64-plain.exe` (this NSIS file: updater, winget, scripts) and
`dist\HexLauncher-Setup-<version>.exe` (`crates/hex-setup` with the same file inside: what people download). Neither has an Authenticode signature (README says so).

**The setup program** (`crates/hex-setup`, Windows only, no WebView2) is picture and sound; NSIS stays the only thing that writes files, registry and shortcuts.
`show.rs` is the state machine, `work.rs` the installation behind the trait `Hands` (both tested with fakes), `synth.rs` computes the sounds, `win/` is the system.
* Any argument that starts with `/` (`/S`, `/D=`, `/P /UPDATE` ...) goes straight to the NSIS file, without a window, and its exit code comes back. `--preview` shows every
  screen (keys are listed there) and never unpacks or starts anything; `--preview --sounds <folder>` plays other files with the same names. `--check` only verifies the file inside (CI).
* The NSIS file is unpacked into a new folder only this user can write to, held open against writing, compared by SHA-256, started, and removed afterwards. DLLs come from System32 only.
* Private switches of `installer/hooks.nsh`: `/HEXUI=<token>` (stages are written to `HKLM\Software\Hex Launcher\Hex Launcher`, `SetupStage` = `<token> <word>`), `/HEXNODESKTOP`, `/HEXRECT=@<file>`.
* Pictures without a window: `cargo run -p hex-setup --example studio -- screens <dir>` (also `opening`, `finish`, `sounds`, `film`). `ui/media/opening.mp3` is its `opening.wav` at 96 kbit/s.
* `tools/installer-art.mjs` draws the NSIS bitmaps and the background of the macOS disk image from the same material.

## Images

Game image fields are absolute file paths. The UI converts them with `imgUrl(path, width?, height?)` to `http://heximg.localhost/<encodeURIComponent(path)>` on Windows and
`heximg://localhost/...` elsewhere (custom protocol `heximg`); `?w=<px>` gives a smaller copy, cached in `thumbs/`; `&h=<px>` names the height it is shown at (a server that does not crop ignores it). A file is served only with an image extension, no `..`, and either referenced
by a known game or inside `covers/`, `thumbs/`, `wallpapers/` or `useart/`; captures of the gallery also when they are in its index. Everything else is 403. `data:` URLs pass through unchanged (mock).
A missing image (`null` or 404) must render a generated gradient tile with the title. `Game.heroes` lists every background candidate with its size (see "Art pipeline").

## Smart collections

A library filter saved under a name; it is evaluated by the UI (`ui/js/rules.js`) every time, so it updates itself. `LibraryPayload.smart` is
`SmartCollection[]` = `{ id, name, rules }`; its Home row id is `smart:<id>`. Stored in `library.json` as
`smartCollections: { "version": 1, "items": [...] }`. All rules must hold:

| rule | value |
|---|---|
| `source`, `collection`, `text` | string (launcher id, ordinary collection name, part of the title) |
| `genre` | Steam genre id |
| `status` | `playing`, `done`, `planned`, `dropped` or `open` (neither done nor dropped) |
| `installed`, `favorite` | boolean |
| `rating` | `{min?, max?}` of 1 to 5 (a game without a rating never matches) or `{none: true}` |
| `goodFor` | `pad`, `sofa`, `online`, `offline` or `lang` (`library_good_for`); a game nothing is known about does not match, and the filter sheet says how many those are |
| `timeToBeat`, `size` | `{min?, max?}` in hours / GB on disk |
| `played` | `{never: true}`, `{withinDays: n}` or `{notForDays: n}` |

Compatibility: a rule with an unknown name or an unreadable value is ignored when matching and written back unchanged on every edit (the sheet says
so). Unknown item fields, unreadable items and a block of unknown shape are kept too; a block of unknown shape is never written to. New rules
therefore need no version bump; bump `version` only when an existing rule changes its meaning.

## Persistence (hex-store)

`library.json` holds `scanned` (live scans), `owned` (accounts), `imported` (Playnite), `user`, `launchers` and the user's own rules and edits. It and `settings.json` carry `schemaVersion`; a file with a newer schema is refused, never overwritten.
Writes are temp file + fsync + rename, with the last good copy in `<name>.bak`.
A failing source keeps its previous games. `Store` is wrapped in `Arc<Mutex<_>>` by the app.

Files Hex writes. "Data root" is shared by all profiles; the first profile lives in the data root itself, others in `profiles/<id>/`:

| where | files | written by |
|---|---|---|
| data root | `pins.json`; `family.json`; `family-time.json` (all three in "Family") | `family/` |
| | `frames-access.json` (the account Hex put into "Performance Log Users") | `frames.rs` |
| | `profiles.json`; `window.json`; `display-restore.json`; `webview-mode.txt`; `web-crashes.txt` | `profiles.rs`; `winstate.rs`; `display.rs`; `main.rs`; `webcrash.rs` |
| | `webview/` (WebView profile; `accounts/<store>` and the Xbox sign-in below it) | the WebView |
| | `logs/startup.log`, `startup.prev.log` | `diag.rs` |
| | `backups/` (`hex-backup-*.json`, `hex-diagnostics-*.txt`) | `backup.rs`, `bugreport.rs` |
| | `save-backups/` | `hex-store::saves` |
| | `tools/` (`realesrgan`, butler, `webview2`) | `components.rs`, `butler/tool.rs`, `webview_rt.rs` |
| | `addons/` (packages, `state.json`, `.data/<id>.json`) | `hex-addons` |
| | `mcp.json`, `mcp-token.bin`, `mcp-audit.jsonl`; `secrets/` (Windows) | `mcp.rs`; `hex-platform` |
| | `ingame.json`, `discord.json` | `overlay/ingame.rs`, `overlay/discord.rs` |
| profile | `phone.json`, `phone.bin` (paired phones, sealed) | `phone.rs`, `hex-phone` |
| | `library.json`, `settings.json`, `open-sessions.json`, `disk-sizes.json`, `cover-checks.json`, `ea-offers.json`, `thirdparty-choice.json`, `gamefolders.json`, `what-to-play.json` | `hex-store`, `hex-sources`, `hex-app` |
| | `xbox-products.json` | `xboxinstall.rs` |
| | `display-prefs.json`, `launch-options.json`, `mods-seen.json`, `notifications.json`, `extras.json`, `frames.json` | `hex-app` |
| | `accounts.dat` (sealed), `accounts-cache.json`, `signin-share.json` | `hex-accounts`, `signins.rs` |
| | `friends.json`, `friends-cache.json`, `friends-art.json` | `friends.rs` |
| | `downloads.json`, `downloads-journal.json` (and `-2`, `-3`…), `launcher-backups/<store>/`, `itch/` | `hex-downloads` |
| | `sync.json`, `library-sync.json` | `sync.rs` |
| | `stream.json`; `shortcuts/` (icons); `update.json`, `update.at` | `stream/`; `shortcut.rs`; `updater.rs` |
| | `save-travel.json` | `saves/travel.rs` |
| | `media-index.json`, `media-thumbs/`, `media-marks.json` | `media/` |
| | `shop/` (`wishlist.json`, `prices.json`, caches) | `hex-shop` |
| | `store-cache/` (details, reviews, ProtonDB, PCGamingWiki, HowLongToBeat, trophies), `covers/`, `thumbs/` | caches, fetched or made again; `covers/` also holds the pictures imported from Playnite |
| | `wallpapers/` (put there by the user), `useart/` | `artedit.rs` |
| | `restore-undo/`, `restore-replaced/`, `tmp/` | `undo.rs`, Playnite import |

Files of other programs Hex changes: Steam `loginusers.vdf` (copy in `.vdf.bak`) and, on Linux and macOS, `registry.vdf`; Steam and Epic install records (see "Downloads");
the streaming host's `apps.json` (copy in `.bak`) and `hex-launcher.png` beside it. In a folder the user chose: `Hex Launcher/{Sync,Pictures,Backups,Sign-in}`.

Public store API (final): `Store::{open, paths, settings, set_settings, games, game, library, scan_errors, apply_scan, set_favorite, set_hidden,
record_session, user_state_mut, save, is_image_allowed}`, `Paths`, `LaunchService::{new, play, run_untracked, is_active}`, `LaunchSink`,
`LaunchError`, `playnite::import_playnite(&mut Store, &Path) -> Result<ImportReport, StoreError>`.

Additive store API (hex-store, implemented):

* One tile per title: `Store::games()` and `library()` fold copies of the same normalised title (`hex_sources::normalize_title`, apostrophes removed)
  from several launchers into one `Game`: the representative copy is the installed one, then launcher-bar order, then most played; playtime is that
  copy's (section "Play time"), last played the newest, favourite = any copy, hidden = all copies, missing cover/hero/logo/icon borrowed from other copies.
  `Store::game(id)` still returns one exact copy (what `play`/`install` must use); `tile(id)`, `copies(id)` (best first) and `alternatives(id)`
  (the other copies) expose the folding. `set_favorite`/`set_hidden` apply to every copy of the tile. Launcher counts count tiles.
  `Game.copies` lists the copies for the UI, `game_copies` gives their details.
* Import layer: `Store::set_imported`, `is_live`, `imported_ids`. Live scan data wins field by field; art is filled from the import. Imported entries are never
  "installed" (install state belongs to the adapters) and survive `apply_scan`. Playnite playtime / last played are merged into `UserState` with `max`.
* `Store::open_warnings()`: an unreadable `library.json`/`settings.json` is moved to `<name>.corrupt-<unix>` and its `.bak` is used; a NEWER schema is still refused.
  Without a good `.bak` the library, start options, display choices, wish list, game folders and downloads leave out only the values that do not fit (`persist::read_json_mended`). What is
  left takes the place of the damaged file and is on the disk before that one is moved aside, so the next start finds it; without room the damaged file stays. A library read so
  counts for sync as one put back, so nothing is taken for deleted. Only a file that is no JSON at all starts empty.
* `profiles.json` that cannot be read (held, newer) ends the start with a message: Hex never opens another profile's library instead. When it is lost, the profiles are found again by their folders.
* Small files outside `persist` (sign-ins, secrets, files of Steam and the streaming host) are written with `hex_platform::files::replace`: beside, flushed, renamed, tried again while a scanner holds the old one.
* **Between versions**: `crates/hex-app/tests/fixtures/0.4.9` is a data folder written by that release; `upgrade_tests.rs` opens it with
  `state::open_data`, the function the app starts with. A new part of the data folder is opened there too. Launchers that 0.4.9 does not know are kept
  under `laterLaunchers` in the library, the settings and a backup. When an adapter learns to find games it used to miss, raise `SCAN_RULES` (`store.rs`,
  `scanRules` in the library): the next scan of each launcher then brings them in without announcing them. A new copy of a hidden game is hidden too.
  Back to 0.4.x and forward again: that release keeps what it does not know in the library and the settings and never opens the files it has no name
  for, but writes two files anew without the parts it does not know. `profiles.json` (a profile created, deleted or switched there): the `tag` of the
  backups, so those made before no longer ask for the PIN of their profile, and the `child` mark, which `family.json` still holds. `launch-options.json`
  (any launch option changed there): `mods`, so every game starts the plain way until its way is chosen again. And while 0.4.x runs there are no PINs, no
  child profiles and no lock: it does not know them.
* `SharedStore = Arc<Mutex<Store>>`; `launch::StoreSink::new(store, on_state, on_changed)` is a ready `LaunchSink` that records sessions and calls back (store lock released first).
* `LaunchService::with_options(sink, LaunchOptions{dry_run, poll, start_timeout, exit_grace, min_session_secs, ..}, Arc<dyn ProcessSource>)`; `dry_run` executes nothing.
* `playnite::import_export_file(&mut Store, &Path, &ImportOptions)`: imports the JSON written by `tools\export-playnite.ps1`; `import_playnite(store, path)` accepts
  such a file or a Playnite data dir (runs the script first). `cargo run -p hex-store --example import_playnite -- <export.json> [data-root]`.

## Art pipeline and optional components (hex-store)

Nothing here depends on this PC: the Steam folder comes from the detected launcher, a missing launcher just means fewer sources. The Steam pass contacts only
`store.steampowered.com`, `*.steamstatic.com`, `www.protondb.com` and one address of `api.steampowered.com` (`steamart::url_allowed`) with a Steam app id; titles without one are searched there (`artlink.rs`).
Newer games have their pictures only under `<hash>/name`: Steam's app list on this PC says where, else `GetItems` of `api.steampowered.com`, 100 apps in one request (`steamassets.rs`). Square tiles and games
without a hero use the public Microsoft and PlayStation store catalogues by title (Xbox games by package first), itch.io games `img.itch.zone` (`squareart::url_ok`, `docs/square-art.md`). No sign-in, no key. IGDB, Epic key art
and Playnite's metadata backend are NOT used; `Fetcher` is the extension point.

Per game, `covers/<game>/` (Steam copies, and Apex under any launcher, share `steam_<appid>`):
`art-hero.*` Steam `library_hero` (2x preferred), `art-bg.*` store `background_raw` (1438x810), `art-shot-1/2.*` the first screenshots (both only fetched while no
key art is at least 2560 px wide or 1080 px tall, once, misses remembered 30 days under `<appid>:details`), `hero.*` the Playnite import, `art-hero-x.*` / `art-hero-p.*` Xbox / PlayStation store art,
`art-sq-*.jpg` the square tiles,
`art-hero-ai.jpg` / `art-hero-lz.jpg` derived files (below). Originals are never modified; one is removed only when Steam has another picture now:
`art-src.json` keeps Steam's address of cover, hero and logo, a different one is fetched (at most 40 pictures in a pass), and what was derived from the old
picture goes with it and is made again.

`hex_store::heroes::inventory` lists what exists with its real pixel size; the list ends up in `Game.heroes` (`[{path,width,height,kind}]`, kinds `hero`,
`upscaled`, `lanczos`, `background`, `playnite`, `screenshot`, `storehero`; `user` is the user's own picture) and `Game.hero` is always the first entry. Order: key art that is at least 2560 wide or 1080 tall first (widest
first), other key art next, gameplay screenshots last; an AI result removes the Lanczos one from the list. The UI should pick, for its window, the entry that
needs the least enlargement (never more than about 1.8x in device pixels when something better exists) and fall back to `hero`.

Enhancer (`hex_store::enhance`, one background thread, started by the app after the Steam pass and whenever `aiUpscale` or the component changes):
for every game whose widest original key art is under 2560 px wide AND under 1240 px tall, installed games first, one job at a time:
* component ready and `Settings.aiUpscale`: `realesrgan-ncnn-vulkan -n realesrgan-x4plus -s 4` (below-normal priority, no window), result resized to at most
  5120 px wide, JPEG q90 -> `art-hero-ai.jpg` (Back 4 Blood 1920x620 -> 5120x1653, about 10 s on a current GPU);
* otherwise Lanczos3 x2 (at most 3840 px wide) with a mild unsharp mask -> `art-hero-lz.jpg`, replaced later by the AI result.
It waits while any game is launching or running (`LaunchService::any_active`) and kills a running engine for that (the job is retried). A failure is remembered 30 days
(`ai:<folder>`, `lz:<folder>` in `art_failed`). `ArtService::{kick, stop_and_wait}` control it; `cargo run --release -p hex-store --example enhance_art -- [data-root] [--enable]`
runs the whole pipeline in the foreground.

Components (`hex_store::components`, `<data>\tools\<id>`): `Components::{info, engine, start_install, remove}`. State is `absent | downloading | ready | failed`
with progress 0..1 (`component-progress` event). Opt-in: nothing is downloaded until `install_component`. The pinned archive of Real-ESRGAN v0.2.5.0 from GitHub
(one per OS: windows, macos, ubuntu) is verified against its own SHA-256 BEFORE unpacking; unpacking rejects `..`, absolute paths, links, more than 2000 entries or 1 GiB, and goes to a scratch folder that replaces
`tools\realesrgan` only when complete. `Ready` = executable and the `realesrgan-x4plus` model files present (an already unpacked copy is reused). The component folder can be
deleted with `remove_component`.


## Launch service and anti-cheat safety

`play` executes the `LaunchCmd` (Uri through the shell, Exe via spawn), emits `launching`, then watches for a process whose image path lies under
`installDir` using a read-only process list only (`/proc` on Linux, `ps` on macOS). On Windows: one `CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS)` for pid + name, and the image path per pid from `NtQuerySystemInformation(SystemProcessIdInformation)`, which needs no process handle (module snapshots are NOT used: they open the process internally). A match also needs `exeHint` when the adapter provides one. A hit emits `running`; no match for `exit_grace` (8 s, bridges bootstrap exe -> game exe) ends the session (sessions under 5 s are dropped). A `Uri` launch of a game with no `installDir` cannot be tracked: `launching`, then `stopped` after 15 s. Only protocol URIs are accepted (`scheme://...`, never `file:`); how they are opened: "Launch screen", last paragraphs.
NEVER `OpenProcess`, handles, injection, hooks or memory access on game processes (Vanguard, EAAC and others). Emits `running`, then `stopped`,
and reports a `Session{start, secs}` to the sink, which records it and emits `library-changed`.
`play` on an already active game returns `LaunchError::AlreadyRunning`.

### Games started elsewhere (`hex_store::outside`, `hex-app/src/outside.rs`)

A game started from Steam, a shortcut or another launcher while Hex runs or waits in the tray is counted like one started here: history, the year, the copy of its saves, "Now playing", a child's time.
The switch is `Settings.noticeOutside` (Settings > System > Privacy; on by default: without it the numbers Hex shows are wrong without a word, and it reads nothing Hex does not read anyway). A child's profile always notices.

* **Reading.** The same process list as above, nothing else. Only names and paths inside the install folder of a known, installed game matter; the rest is forgotten at once, written nowhere and not logged.
* **Doubt means no.** Not matched: helpers, launchers, anti-cheat, updaters and crash reporters (the rules of the launch service), a folder that two games share, a folder that is a drive, a system or a launcher folder, emulators, the instances of other launchers, own games that start a general program or need arguments.
* **What such a game does not get**: screen settings, mods, the launch screen, streaming, and no "Quit": `quit_game` reaches nothing, the menu does not offer it. Sessions under a minute are dropped. The store's hours are never touched.
* **Cost.** No system tells an ordinary program about new processes for free: hooks are forbidden here, WMI polls itself or wants an administrator, the process connector of Linux wants root, macOS has it only for apps with a window. So the list is read, seldom: first 20 s after the start,
  then with a pause of 3000 times what the last look took, 30 to 120 s (10 s only while a candidate is being made sure of). No installed game with a folder, or the switch off: no look at all. No thread and no timer of its own; it goes with the 2 s tick of `background.rs`. A look takes about 5 ms with 400 processes.
  A noticed game is then watched every 5 s.
* **Limits.** The first half minute, up to two, of a game is missing. A game that was already running when Hex started counts from then on. When a PC streams to another one, both may count.

### Launch screen (`hex-app/src/stage.rs`, `ui/js/parts/stage.js`)

Play opens a full-screen launch screen built from the page itself: the screens around the backdrop recede (scale, fade), the backdrop (the game's hero art, crossfaded in first when another one shows) pushes in with a bloom and a light sweep, the logo (or title) lifts from its place to the centre with a glow, a loading light sits under it; the return is the mirror (black -> backdrop and logo -> the logo flies home -> the screens flow back in).

`stage_begin` makes OUR window full screen and topmost, so store windows (Steam "Launching...", Riot Client, Epic, EAC splash) and other programs that grab the foreground stay hidden under it.

A watcher (30 ms) classifies the foreground window as ours / the game / maybe the game / a helper / foreign. The game: a window of the game's processes covering half its monitor or more (full screen, borderless, a large window), of no helper exe (`is_helper_exe`: BattlEye `*_BE.exe` / BEService, EasyAntiCheat and `start_protected_game.exe`, `*launcher*` bootstraps, crash reporters, Vanguard UI, overlays, installers); for an untracked game a window that fills the monitor of a program that is no store, shell or helper. Maybe the game: a mid-sized window (960x540 or more) of the game, handed to only after 12 s in front (a windowed game; splashes go sooner). A helper's or a small window of the game keeps the screen up without the 25 s foreign give-up (a BattlEye / EAC launcher box stays hidden under it).

Game in front -> `stage{game}` -> the page fades to black -> `stage_handoff` places our window right below the game (never hidden or minimised, so when the game closes Windows activates the launcher, not the desktop).

A client that is no known question gets the screen too (`client_stays`), whichever store it is of (EA's or Rockstar's for a Steam game): in front for 10 s, for 20 s when a program of the game runs or Steam started it, and a window that opened under the launch screen after 20 s or 40 s. Steam's own window on a Steam game never: its log says what it asks. Battle.net in front of a game it cannot be told to start (`page_only`: WoW Classic, test realms) gets it after 2 s, as `play`.

Gives up (`back`) after 75 s without a game window, 25 s of a foreign window in front (our window then goes right below that window: a store asking for sign-in or an update stays visible), or a tracked launch that stopped. A game window that exists behind a store window holding the foreground for 3 s is handed over to as well.

Playing: back when our window gets the focus (reason `exit` when the game's window is gone, else `focus`), or the game is gone: a Steam game when `RunningAppID` is back to 0 for 1.2 s, others when no game process (or, untracked, no process with the game window's exe name) is left for 6 s. A closed window alone is never an exit. Within 45 s of the hand-off (3 times at most), our window getting the focus because the window handed to closed while the game still runs is a bootstrap making way: the window goes topmost again and `stage{cover}` brings the launch screen back until the real game window is in front. The page answers Windows activating it only if the backend has not said why within 260 ms; on `exit` the game's running state becomes `closing` (the Play button already says Play; pressing it waits for `stopped`).

Pre-launchers (`Pre`): a game's own launcher window with a Play button (known exes: Bethesda's `Fallout4Launcher` / `FalloutLauncher(Steam)` / `FalloutNVLauncher` / `SkyrimLauncher` / `SkyrimSELauncher` / `OblivionLauncher` / `Morrowind Launcher`, CD Projekt RED's `REDprelauncher` / `REDlauncher`, Larian's `LariLauncher`, Paradox's `dowser` / `Paradox Launcher`; visible anywhere in the z-order for 0.4 s), another launcher-like window of the game's processes for 2 s (a `*launcher*` exe of the game's folder anywhere in the z-order, or a fixed dialog (title bar, no minimise / maximise box, no sizing border) smaller than a windowed game in front; never an anti-cheat, crash-report, installer or overlay exe (`is_guard_exe`), never a splash without a title bar or a box under 480x300), or, for a Steam game started with arguments (`steam://run`, which Steam always asks the user to confirm), a Steam window in front for 2 s before the game runs (once per launch): our window goes right below it (`stage{launcher}`: the page keeps the backdrop and says "Press Play in the game's launcher" / "Confirm the launch in Steam's window"), the pre-launcher gets the foreground once, and no timeout runs while it is up (the stop of the launch still ends it). It stays above us (re-placed every 0.5 s) until it closes or a big game window is up; then the launch screen covers again (`stage{launcher, gone}`) until the game's window is in front. At most 4 per launch. The list is `hex-store/src/prelaunch.rs`, which the launch service uses too: a pre-launcher is not the game (no play time), and while one of this launch is up the game stays `launching`; `REDlauncher` and Paradox's launcher run outside the game folder and are found by name (`LaunchService::prelauncher_pids`; one that was open before the launch counts only after a pre-launcher of the game's folder ran). 60 s after it closed without a game the launch is over.

### Questions of the stores (`hex-app/src/prompts/`, `ui/js/prompts.js`, `ui/js/parts/prompt.js`)

A store's agreement, install dialog, sign-in or component installer opens in a window of the store, which could stay behind the full-screen window. `prompts::expect(app, source, game, why)` is called right before Hex asks a store for something: windows open at that moment are not questions. A thread then looks every 0.3 s (2 s while a download only runs, 10 s while a game runs). A new window of the client or of an installer it started (path and parent process, `who.rs`; never a title) is raised once, or the client's main window when no new one comes in 2.5 s; when it closes Hex waits 0.7 s for a second question and returns to the front. Nothing is raised while a game runs or the user is in another program: then a notification, the tray and the download list say it. `watch.rs` is the pure decision logic. Kinds: `agreement install uninstall signIn cloud launchChoice arguments installer admin window silent`; `canShow` is false for a permission prompt that is already on top. On the launch screen `LaunchEyes` reads Steam's `logs/console_log.txt` ("waiting for user response to ShowEula") and lifts that window. While the system's permission prompt is up nothing is raised and our window is not topmost.

**Coming back by itself.** After "install" and "verify" Hex returns as soon as the store was seen to begin: the game turns busy in `downloads_view` (Steam's check from `content_log.txt`) and was not busy when the question was asked. Until then the downloads are looked at every 2 s. A store that shows nothing of it (EA, Ubisoft, GOG) keeps its window until the user leaves it.

**The first start of the day** (`src/wakeup.rs`). When Steam or the Riot Client is not running, `play` starts it in its own tray mode (`-silent`, `--launch-background-mode`) and sends the start when it is up and signed in, or after 20 s in any case. `stage{wake, reason: <store>}` puts "Waking up Steam" on the launch screen; leaving that screen meanwhile ends the launch (`play` answers `cancelled`). Not for a Steam without a remembered account, nor in Game Mode. Epic is not woken: its program ends the hidden start for a link.

**After a game** (`Why::After`, `prompts/after.rs`, called by `stage.rs` after `back (exit)`). For ten seconds, when the main window of the game's own store takes the front and that window was known while the game ran, Hex comes forward once. Not after any key, mouse or pad input since the game closed (or where the system cannot tell), not while another game runs or starts, not during a permission prompt, not while the desktop is streamed, not over a window that is new: that one may ask about cloud saves and is treated as a question. The activation is of Hex's own window (`set_focus`): it shares no input queue and waits for no other program. The client is never closed, minimised or moved.

An open question blocks Pause of that store, because pausing closes the client. The user answers, never Hex: no window is read, typed into, moved or closed, and clicked only by the pad in the user's hand (next paragraph). The one question shown inside Hex is the licence of an itch.io game, because butler hands over its whole text and takes the answer. The windows come from `hex_platform::ClientWindows`; `Support::Partial` means "minimised" is not exact, so only windows with a new id count there; unsupported (Wayland, Game Mode) follows nothing.

**The pad as a mouse** (`src/padmouse`, settings `padMouse` and `padMouseSpeed`). When Hex has just brought a store's window to the front (`prompts`, `prompt_show`, a store's question on the launch screen; never a game's own pre-launcher), the pad moves the pointer in it: right stick pointer, RT or "yes" left click, LT right click, left stick wheel, "no" Escape, the left face button the system's on-screen keyboard, Start back to Hex. `gate.rs` decides (pure): it is over for good when Hex, a running game or, for 1.5 s, another program is in front; it waits during the permission prompt and while the picture of the desktop is older than 1.5 s. `hands.rs` turns buttons and sticks into actions (pure): nothing is pressed in a window before every button was up in it. `drive.rs` is the only caller of `PointerControl`'s input methods and asks the desktop again right before every event: the window in front, and for clicks and the wheel also the one under the pointer, must belong to the store (or be the keyboard Hex opened). A long pseudo-random test holds that rule. It stands down when another program moves the pointer with the same stick (a Steam desktop layout), and says so once when the system ignores it (a window with administrator rights). Meanwhile the page hears `pad-mouse` (`true` / `false`) and leaves the pad alone.

| Command | Arguments | Answer |
|---|---|---|
| `pad_mouse_view` | | `{usable, allowed, ready}`: possible on this system, permitted by it (macOS: Accessibility), and switched on too |
| `pad_mouse_ask` | | shows the system's question for the permission |
| `pad_is_ours` | | `bool`: the page lost the focus and a button was pressed; `false` when another window covers at least half of its screen or the pad steers a store's window |
| `pad_touched` | | a pad is used in the focused window, every 30 s at most (`padawake.rs`): the system's minutes until the screen goes off start again (`KeepAwake::touched`; Windows, no request is held). A screen saver with a password still comes |

A game window that comes up minimised (its restored size covering half its monitor) is restored (`ShowWindowAsync(SW_RESTORE)`) and given the foreground, and so is the game's window when it minimises within 20 s of the hand-off while our window or a store client got the foreground (`stage{front}` holds the page's return): twice per launch at most, 2 s apart.

Right after the hand-off a store client's window (Riot Client, Epic, Steam, ...) holding the foreground over a game window that is already shown gets the game's window brought to the front the way Alt+Tab does it (`Front`: input shared with the foreground thread for the moment, `BringWindowToTop` + `SetForegroundWindow` on the game's window): at most twice, 2 s apart, only in the first 60 s of play.

Only our own window is moved; other windows are only observed (`GetForegroundWindow`, `EnumWindows`, `GetWindowRect`) apart from that activation (and the pre-launcher's) and the restore of a minimised game window during the launch, and the one move of `samescreen.rs` below; never restyled, hidden or sent input, no process handles.

The cursor is hidden over the launch screen and the return until the mouse really moves (`html.nocursor`), and processes start without the "app starting" cursor: a launcher URI goes straight to its registered handler's `shell\open\command` and absolute programs start through `CreateProcessW` with `STARTF_FORCEOFFFEEDBACK` (`hex-platform/src/windows/quiet.rs`; unusual handlers fall back to the shell). The background mode does not throttle while the screen shows.

macOS / Linux: the same flow with Tauri's always-on-top instead of the z-order hand-off (`set_always_on_top(false)` steps down); the foreground is the frontmost app (`NSWorkspace`) on macOS and unknown on Linux (the screen then hands off once the game runs: Steam `RunningAppID` from `registry.vdf`, or the game's processes from `/proc`).

## Window

Borderless (`decorations:false`) on Windows and Linux, own titlebar with `data-tauri-drag-region` and buttons calling `window_*` commands; macOS uses the overlay title bar. Default 1460x950, min 1180x680, background `#000000`. Single instance: a second start focuses the existing window. Optional tray (see `docs/system-batch.md`).
CSP: `script-src 'self'`, so no inline scripts and no CDN. No bundler: the UI is plain files in `crates/hex-app/ui`.

## Shortcut to one game

"Manage game" puts a file on the desktop (`shortcut_make {id}`, `hex-app/src/shortcut.rs`, trait `Shortcuts`): `.lnk`, `.desktop` or a small `.app`. It runs Hex with `--play=<id>` and nothing else.
The argument takes one id of the form `stream::host::good_id`; everything else on the command line is ignored. A running Hex gets it through the single-instance plugin, shows its window and emits
`play-asked`; the page asks `get_launch_mode` and starts the game like a press on Play, so the PIN, a child's rules and time, launch options and played time hold. A game the library does not show is not started: with
hidden games behind a PIN the PIN is asked first, otherwise the page says that the game is gone. Any program of the same user can do this, as it can start the game itself; no other command can be given this way.
Hidden games get no shortcut. A file of somebody else with the same name is left alone (`Name (Hex)`), a shortcut to the same game is written again. Pictures: `<profile>/shortcuts` (macOS: inside the bundle).

## Downloads (hex-downloads + hex-app/src/downloads.rs)

Types and `trait DownloadBackend` are in `hex-core/src/downloads.rs`. A backend reads the client's local files and returns data: what is
downloading (`DownloadItem`), what it supports here (`BackendInfo`), and for an action a plan of steps. It never starts, closes or writes
anything. `DownloadService` polls the backends, keeps one queue, and carries the steps out through `trait Host`; one ticker thread, 2 s
while something moves, up to 60 s when idle or while a game runs.

| Command | Answer |
|---|---|
| `downloads_view` | `DownloadsView {active, recent, speedBps}`; also the payload of the event `downloads-changed` |
| `downloads_stores` | `BackendInfo[]`: level, actions with their route, drive choice |
| `downloads_plan {id, action, size, variant}` | `DownloadPlan {route, targets, preferred, sizeBytes, variants}`; changes nothing. `preferred` is the drive to offer first, the one with the most room; a target has `fits` |
| `downloads_request {id, action, target, size, variant}` | queues it, returns the route; errors are issue codes (`noSpace`, `unknownFormat`, ...) |
| `downloads_update_all {ids}` | `{queued, failed}`: the waiting updates of the stores' own queues, at most 200. One restart per store, one start of a client that updates by itself (Riot), never a window |
| `downloads_clear` | forgets the finished ones |
| `couch_later {action: sleep\|shutdown\|null}` | plans it for when the downloads are done, or forgets it; refused while nothing downloads; `null` ends the sleep timer too |
| `couch_timer {minutes}` | the sleep timer, 1 to 720 minutes; one plan at a time. `couch_status.later.at` is its end (Unix seconds) |
| `itch_games` | ids of the itch.io games Hex installed itself; only these can be deleted from Hex |

**Awake** (`hex-app/src/awake.rs`). While a download moves, the computer does not fall asleep by itself (the screen may). Not counted: paused, failed, waiting for an answer or a closed client; no new bytes for 15 min;
a step without bytes for more than 60 min; a line that only waits its turn for 15 min; anything after 12 h without a break (with a plan the bytes alone count). On battery nothing is held, unless "sleep when done" was chosen, and then down to 20 %. The hold belongs to the process, so a crash ends it.
The setup of a missing launcher counts like a download while it is fetched and checked, and as a step without bytes while its window is open; one that waits to be opened does not.
**Sleep or shut down when done**: chosen in the system menu or in Downloads, in memory only; the restart for another profile takes it along (`HEX_PLAN` in the environment), and the question before leaving Hex says that it goes. 90 s without a working download, then a countdown of 60 s on the screen, or as a system notification. Any input (system-wide where the system tells),
or a sleep in between cancels it (a gap of 20 s between two looks counts as one, so a countdown never runs out right after waking up); a new download only postpones it.
A game changes nothing while something downloads, and a store that stopped for the game (`gameRunning`) is waited for. When all is done over a running game Hex asks, as the sleep timer does: nothing happens without a yes, no answer for 60 min drops it, and the end of the game starts the 60 s.
While Hex itself writes (saves, backup, sync, a move, its own update) it waits, for 60 min at most. A shutdown is dropped, not done, when a step without bytes has shown nothing for 60 min.
A plan dropped by itself leaves one note of kind `stayed` (`title` = `sleep`/`shutdown`, `body` = `game`, `step`, `writing`, `refused`); one the player ended leaves none.
**Sleep timer**: the same plan with an end instead of downloads, so the same 60 s, the same waiting while Hex writes; it holds nothing awake. Over a running game it asks and never sleeps without a yes; no answer for 60 min drops it.
**Finished** (`hex-app/src/dldone.rs`): gathered for 15 s (3 s in front), held while a game runs, told once: a quiet line in front, else a note of kind `done` with a system notification. Updates of a store's own need `notifyUpdates`.

`route` tells the UI what will be seen: `quiet`, `clientRestart` (closed by its own exit, back in the tray), `clientClosed` (the user quits
it), `clientStops` (closed by its own exit, stays closed until resume), `clientWindow` (the store's own window).

Rules for writing to a launcher:
* Only through `safe.rs`: check format and version, journal, backup in `<profile>/launcher-backups/<store>/`, atomic write, read back;
  any failure rolls everything back, and an unfinished journal is rolled back at the next start. What cannot be ended then (a file is held, a drive
  is away) keeps its journal, and later work takes the next free name.
* Only the game's own record: Steam `appmanifest_<id>.acf` (and the workshop record on a move), Epic's classic `.item` and
  `LauncherInstalled.dat`. Anything unfamiliar: write nothing, answer `unknownFormat`, offer the store's window.
* The client must be closed. Steam is asked to exit with `-shutdown` and is never killed; not while a game runs or something downloads.
  The one exception is Pause: Steam is asked to exit when this is its only active download and no game runs, checked again right before asking.
* Never to get past ownership, a licence agreement, DRM, anti-cheat or payment. Unowned, unreleased or EULA games go to the store's window.
* A move copies to `<name>.hex-moving`, checks it, switches the record, and only then deletes the old folder. Links are refused.

Steam gives no live byte count, so progress is its logged rate multiplied by time and marked `estimated`.
What its scheduler gave up with (`content_log.txt`) is judged by `steam::verdict`: no connection is a wait (`noConnection`, Steam goes on by itself), a running game another one, and only what stays until somebody acts is
`failed` with an issue of its own (`noSpace`, `diskError`, `noAccess`, `fileLocked`, `notAvailable`, else `storeError`). Results of a run that touched only workshop items are not the game's; a new start of Steam clears them all.
`dueAt` (Unix seconds, only on a queued update in the store's queue while its client runs): when Steam will start it, from "Update delayed for N secs" in the same log. More than 15 minutes away it does not hold up "sleep when done".
A helper started through Steam (`is_tool_appid`: a wallpaper, SteamVR) is no game: the looks go on and the computer may sleep. It still keeps Steam from being closed; `waitFor` names it, never a hidden game.
What Steam installs or removes by itself is noticed by `installed_mark()`: the installed ids per library folder, from the manifests of the same look. A difference inside a folder that was there both times, and that no finished
download explains, calls `Host::library_changed`, which reads the libraries again, at most once in 30 s. Hex coming to the front looks at once (at most every 10 s).

### itch.io through butler (`hex-downloads/src/butler`, `hex-app/src/itch.rs`)

itch.io is a *driving* backend (`drives()`): it has no client to watch, `act()` does the work and `keep()` runs every tick.
* **Tool** (`tool.rs`): butler 15.32.0 from broth.itch.zone, in the shared tools folder, chosen by OS and CPU (`spec(os, arch)`). SHA-256 of the archive
  and of each file is fixed in the source; the files are hashed again before every start. A new version needs new sums there. The process goes
  through `ProcessLauncher::spawn_tool` (no console window) and talks JSON-RPC on a loopback port only (`rpc.rs`).
* **Lifetime**: started on demand, stopped after 45 s without work and when Hex exits; `--destiny-pid` ends it if Hex crashes.
* **Sign-in** (`signin.rs`): OAuth with PKCE on itch.io's page in the user's browser, answer on `http://127.0.0.1:<port>/callback`. The client id
  is public and stands in `hex-app/src/itch.rs`; `HEX_ITCH_CLIENT_ID` at build time replaces it, and an empty one removes the itch.io card.
* **Data**: `<profile>/itch/{butler.db, library.json, queue.json}`. The access key is only in butler's own `butler.db`, not encrypted: butler has no
  other place for it, and the owner accepted this on 2026-12-23 as the one exception to "tokens live only in the OS secret store". What Hex does
  about it: the folder is closed to other users (`Paths::close_to_others`), the key is wiped from the file after sign-out (butler deletes only the
  row), and the README and the Accounts page say so. Nothing in this folder joins a backup, sync, the diagnostics, an addon or MCP. The itch app's database is only read; a game known to both is shown once.
* **Sign-out** discards unfinished downloads. With no installed game left, `<profile>/itch` and the tool are deleted (also after the last uninstall, or a first sign-in that was given up); it never downloads the tool and works offline.
* **Pause**: butler has none for a single download. Hex stops its queue and starts it again without the held ones.
* **Not possible**: games that ask for a licence before the install, and browser games.

## Design rules (UI)

The rules are in `docs/ui-rules.md`. Input: mouse (click focuses, double click plays, wheel over the row moves focus, wheel below it opens the game page), keyboard, gamepad (A play, B back, X menu, Y search, LB/RB sections of the screen, Options settings). What the buttons and sticks of each pad mean (dead zone, "yes" on the bottom or the right, faster repeat, pads without a standard mapping, a stick that never rested) is `ui/js/padlogic.js`, without the browser in it; `input.js` only decides when they count: a button held while Hex gets the focus back has to be let go first.

Screens live in `ui/js/views` (Home, Game page, Library, Store, Search, Settings, wizard, ...), shared pieces in `ui/js/parts`.
Design-time only: without `window.__TAURI__` the UI uses the mocks and understands a URL hash for screenshots; the routes and flags are listed at the top of `ui/js/hashstate.js`.
`ui-dev/mock-local.js` (gitignored, outside the embedded `ui/`) points the mock at real art from the Steam library cache.

## hex-sources: what is implemented

* `hex_sources::normalize_title(&str) -> String`: stable merge key (lowercase, no trademark signs, punctuation collapsed, leading "the" and
  trailing "... edition" dropped). The store uses it to fold the same game from several launchers into one tile, preferring `installed`.
* Native ids: Steam appid; Epic `AppName`; EA offer id (`Origin.OFR.x.y`, else `content-<id>`); Riot `<product>.<patchline>` (`valorant.live`);
  GOG `gameID`; Ubisoft install id; itch.io game number; Amazon product id; Rockstar title id (`rdr2`); Battle.net uid (`prometheus`);
  Xbox package family name (`Contoso.Racer_8wekyb3d8bbwe`).
* Epic's per-user launcher (`epic.rs`, `read_log`, also used by `hex-downloads`): the last line of an install in `installations.jsonl` counts. An install with a
  `parentInstallationId` or `isFab` is no game. `complete:false` after a complete line of the same folder, with the game's files still there, is an update: the game stays installed.
  Names: `cache\<environment>\catalog-cache.json`, `import-scan\v1-items`, the classic launcher, the folder.
* Launch data: Steam `steam://rungameid/ID`; Epic `com.epicgames.launcher://apps/<AppName>?action=launch&silent=true`;
  EA `origin2://game/launch/?offerIds=<content ids of the installed copy, else the offer>&autoDownload=1` (also its install); Riot `RiotClientServices.exe --launch-product=P --launch-patchline=L`;
  GOG `GalaxyClient.exe /launchViaAutostart /gameId=<id> /command=runGame /path=<folder>` only with the setting `gogGalaxy` (off by default), Galaxy on the PC and no launch options of the game's own (`gogstart.rs`: when no game comes the user is asked, nothing starts by itself), else the exe from the registry; Ubisoft `uplay://launch/ID/0`; Rockstar `Launcher.exe -launchTitleInFolder <folder>`; Amazon Games `amazon-games://play/<id>`; itch.io `itch://caves/<installed copy>/launch`; Battle.net `Battle.net.exe --exec="launch CODE"` (asked again while the client is starting), test realms and WoW Classic by their page (`--game= --gamepath= --productcode=`);
  Xbox `explorer.exe shell:AppsFolder\<family>!<app id>` (the app id is read again at every launch, from the game's own package; all packages and drives are read only where that folder does not say it).
* Xbox (`xbox.rs` over `hex_platform::packages`, Windows, no administrator rights): packages of the per-user registry list, confirmed by
  `GetPackagesByPackageFamily`; files from `<drive>\XboxGames\<title>\Content` (`.GamingRoot` names the folder), else the package folder.
  A package is a game only with a `MicrosoftGame.config`, an entry in Gaming Services, `xboxservices.config` or an `ms-xbl-<title id>`
  protocol. `ms-resource:` titles go through `SHLoadIndirectString`. Uninstall opens the game's page in Windows settings, install its Microsoft
  Store page: by the `StoreId` of its `MicrosoftGame.config` when the game was ever seen here (`xbox-products.json` in the profile, at most 2000), else by the family.
  `xboxinstall.rs`: every 10 s the supervisor compares the names of the installed packages; when others have stayed for three looks the Xbox games are read, and
  the libraries only if those are others. Not while a game runs; hidden only while an install asked for in Hex is open (12 hours at most), which then ends with "ready to play" (`dldone.rs`).
  The launch service follows the game folder and any `WindowsApps\<name>_*_<publisher>` process, because Windows may report either.
* Steam lists installed games plus owned ones Steam has local art/playtime for with `appinfo` type `Game`; tools, runtimes and Spacewar are
  dropped; playtests and public test versions show while they are installed. A game Steam cannot name now (its list of apps is unreadable) comes without a title, and
  `apply_scan` gives it the one the library knew or leaves it out. `cargo run -p hex-sources --example scan [-- -v]` prints what each adapter sees on this PC.
* Smaller launchers (`more/`, one file each; its head names where every fact comes from). All read files and registry only, cap a file at 32 MiB,
  and drop ids, folders and programs that point outside the game's folder:

  | Launcher | Installed games | Start | Uninstall |
  |---|---|---|---|
  | VK Play | its uninstall entries | `vkplay://play/<id>` | `vkplay://uninstall/<id>` |
  | Wargaming, Lesta Game Center | the centre's `apps` files, uninstall entries; `game_info.xml`, `metadata.xml` | the program named by `metadata.xml` | `wgc_api.exe --uninstall` |
  | HoYoPlay | its registry keys, one per game | the game's program (Windows asks for administrator rights) | in the client |
  | Humble App | `config.json` | `humble://launch/<id>` | `humble://uninstall/<id>` |
  | IndieGala, Game Jolt | the client's JSON lists | the game's program | in the client |
  | Legacy Games | its registry keys, one per game | the game's program | the game's own `Uninstall.exe` |
  | Prism Launcher, MultiMC | `instances/*/instance.cfg`, only instances played once | the launcher with `--launch <instance>` | in the launcher |

* A game bought on Steam or Epic that EA, Ubisoft Connect, Rockstar or a launcher of `more/` also registers stays that store's copy (`util::copy_of_other_store`).
* Following a game: any process of its folder that is no helper (`quit::is_side_process`: anti-cheat, crash reporters, `gamelaunchhelper.exe`,
  store clients). An exe hint names the game's own process; when only another one stays for 20 s, that one is the game (`launch::Watch`).
* Minecraft's launchers run it with a Java of their own folder and may close then: a Java window that is new since the launch counts as the game
  (`Matcher::with_java`; for an instance of Prism or MultiMC only when it stays, and only the first one: a later Java is another instance or program). The launcher of the Microsoft Store is followed by its package.
* "Stop waiting" (`launch_give_up`) leaves the start followed, but the next Play may end it as long as nothing of the game runs.

## UI, wizard, i18n (current)

- UI is plain ES modules in `crates/hex-app/ui`. `api.js` is the only Tauri touchpoint (falls back to `mock.js` in a plain browser).
- All strings go through `js/i18n.js` (`settings.language` = auto or a language of `js/langs.js`, change reloads the page). Other languages than ru and en are loaded when used: [languages.md](languages.md).
- The background art pass starts only when `downloadArt && setupDone`.
- First run (`!setupDone`) shows three steps of the setup wizard (`views/wizard.js`): welcome, launchers, preparing. With exactly one launcher that has games the launchers step is left out. Done with a gamepad in a window, the last step has one switch, "Full screen", already on. Two more pages, accounts (with the
  Playnite import when it was found) and friends (one switch), wait behind one row of the menu ("Finish setup", `parts/places.js`, `setupOffer`) and end on Home. The whole setup runs once, for a new profile; every step can be skipped and changed later in Settings, and the search finds "Import from Playnite" on a PC that has it: welcome + language (default `Environment.systemLanguage`),
  launchers (`detect_launchers`, toggles write `disabledSources`, stored as `disabledLaunchers`), accounts, friends, Playnite import (only when `detect_playnite.found`), picture quality (Steam art, opt-in Real-ESRGAN,
  Vulkan warning from `Environment.vulkan`), window (fullscreen, autostart), preparing (`start_preparation`, progress from `prepare-progress`; can be left running).
  The choices are committed in one `set_settings` when the last step starts.
- `views/settings.js` has two sections on its first screen. "Menu" (Start, Ctrl+,): the tiles of the other screens (`parts/places.js`). "Settings" (the gear, `#settings/root`; while the gear has its dot it leads to "Finish setup" in the menu): eight
  entries. LB/RB switch them, each remembers its entry while Hex runs. A new screen gets a tile there and passes `settings` as the way back; Back lands on `nav-<id>`.
- The pages: `parts/storepages.js` (launchers and accounts), `parts/systempages.js` (System), other modules in `js/parts`, the rest in `views/settings.js`. Where a page hangs and where an old one went: `js/ways.js`. Rows are
  updated in place (switches animate, focus survives live progress).
- `launchermark.js` draws neutral monograms instead of launcher logos (no third-party art shipped).
- `i18n.js` has `i18nGaps()` (ru and en must have the same keys; `node tools/i18n.mjs` for the other languages) and `setSystemLang()` (system language from `get_environment`).
- Fullscreen (F11 / top bar button) is persisted as `startFullscreen`; window size and position are restored otherwise.
- Hero and logo choice, tint, crop analysis and the place of a picture in the window (`framing`) live in `parts/art.js` (cached in localStorage); `parts/nextup.js` loads the neighbours' ahead.
- Bright backgrounds: `analyze` also keeps how light the picture is in 12 x 8 cells; `brightness` turns the part in the window into three strengths (left, bottom, top) before the layer is shown, and `.s-bright` in `css/base.css` darkens only those edges. Below 130 of 255 there is no such layer. "What to play?" (`TEXTS` in `js/views/whatplay.js`) darkens its whole background, the viewer of the gallery (`js/parts/mediaviewer.js`) only a narrow edge under its texts, by the picture as it is zoomed or the frame of the clip, and it fades away with them. Mock: `&brightart`; check: `node tools/legible.mjs --contrast --low`.
- `cargo run --release -p hex-store --example dump_library -- out.json` dumps the real library; copy it to `crates/hex-app/ui-dev/mock-real.json` (gitignored, deliberately OUTSIDE `ui/`, which Tauri embeds into the exe) for browser previews with `&real`; serve `crates/hex-app` as the web root and open `/ui/index.html`.

## Installer notes

* Build: `powershell -NoProfile -ExecutionPolicy Bypass -File tools\build-installer.ps1` (stages `ui/` without `mock-real.json` / `mock-local.js` into `target\ui-dist`, remaps the build
  user's folder out of the binary, runs `cargo tauri build --bundles nsis`, writes the installer and `SHA256SUMS.txt` to `dist\`). `tools\gen-notices.ps1` regenerates `THIRD-PARTY-NOTICES.txt`.
* Installed layout: `hex-launcher.exe`, `uninstall.exe`, `THIRD-PARTY-NOTICES.txt`, `tools\export-playnite.ps1`. Language follows Windows (English fallback), no language prompt.
* Silent install (`/S`, `/D=<dir>` last) also creates the desktop shortcut (Tauri behaviour); `/NS` skips shortcuts. Interactive installs ask on the finish page, unchecked by default.
* Uninstall (`/S` keeps all data). Data folder `%USERPROFILE%\.hex-launcher` is deleted only with the "delete my data" box or `/DELETEAPPDATA`, never on upgrade.

## Accounts (sign-in wizard, owned games) - IPC contract

Goal: games that are bought but not installed show up in the library. Sign-in happens ONLY on the store's own page, in a separate Tauri window of Hex Launcher
(label `signin`, own WebView profile `<data>/webview/accounts/<store>`); itch.io signs in through butler in the user's browser ("Downloads"). Hex never sees a password. Research and endpoints: `docs/ACCOUNTS-RESEARCH.md`.
Built in `hex-accounts` (vault, per-store clients, parsers); the window and commands live in `hex-app/src/accounts.rs`.

### Commands

| command | args | returns |
|---|---|---|
| `get_accounts` | none | `AccountInfo[]` (Steam, Epic, EA, Riot, GOG, Battle.net, Ubisoft, and itch.io when this build has a client id; each card carries `accountId` (SteamID64 / Epic account id / GOG user id of the stored sign-in, null when signed out or unknown; the UI merges it with the Steam client login of the same SteamID64); cheap: reads stored metadata, file checks, `loginusers.vdf`; no network) |
| `sign_in` | `{source}` | `AccountInfo` (opens the login window and resolves when it closed: signed in, cancelled, closed by the user or failed; failure/cancel keeps the previous state and sets `error` on failure). Emits `account-changed` with `state:"signingIn"` at start. After success it syncs the owned games and emits `library-changed`. Rejects with an English string only for programming errors (`unsupported`, unknown source, another sign-in already open) |
| `cancel_sign_in` | none | `null` (closes the login window; the pending `sign_in` resolves with the unchanged `AccountInfo`) |
| `sign_out` | `{source}` | `AccountInfo` (deletes the stored token AND the store's WebView profile folder, drops owned-only games of that store, emits `account-changed` + `library-changed`) |
| `sync_account` | `{source}` | `AccountInfo` (re-fetches owned games with the stored token; refreshes the token first; emits `account-changed`, `library-changed`; expired token -> `state:"expired"`, owned games stay in the library). Also asked without a word when Hex is looked at again after a store's page was opened from it (`shopback.js`: signed-in stores only, each at most once in two minutes), so a game bought or claimed there is in the library at once |
| `open_store_download` | `{source}` | `null` (official download page in the default browser) |
| `launcher_setup_info` | `{source}` | `{app, via, here, bytes}` or `null` (nothing to get on this system); `bytes: null`: only the page |
| `launcher_setup_view` | none | `{source, app, phase, bytesDone, bytesTotal, issue, startedAt, finishedAt}` or `null`; also the payload of `launcher-setup-changed` |
| `launcher_setup_start`, `launcher_setup_open`, `launcher_setup_cancel` | `{source}`, none, none | download and check the setup of a launcher, open its window, stop ([launchers.md](launchers.md)) |

Event `account-changed`: payload `AccountInfo` (every state change, also during sync).

```ts
type AccountState = "signedOut"|"signingIn"|"signedIn"|"syncing"|"expired"|"unsupported";
interface AccountInfo {
  source: Source;
  accountId: string|null;
  name: string;                // launcher display name
  launcherInstalled: boolean;  // launcher found on this PC (card shows "Open launcher" vs "Install the launcher")
  canSignIn: boolean;          // steam, epic, gog, ea, itch; false for riot, battlenet, ubisoft (state "unsupported": the card says "No sign-in needed" when its launcher is here)
  beta: boolean;               // true for ea
  state: AccountState;
  displayName: string|null;    // "Signed in as <displayName>"
  ownedCount: number|null;     // N games, null until the first sync
  lastSync: number|null;       // unix seconds
  localName: string|null;      // steam only: PersonaName from the Steam client's loginusers.vdf ("In the Steam client: <name>"), no sign-in needed
  error: string|null;          // short English diagnostic of the last failed sign-in/sync (UI shows its own text); null when ok
}
```

`Game` gets one more wire field `owned: boolean` (always present): true when the game is installed OR an account says it is bought. `installed` keeps its meaning
(files on this PC). An owned-only game has `installed:false, owned:true`; a local scan and an account entry for the same game are ONE entry through the existing
merge (same `id` = `<source>:<nativeId>`, then the title fold). `LauncherSummary.gameCount` counts tiles incl. owned-only, one with copies from several stores for each of them; `installedCount` stays installed only.
UI tabs "Installed" / "All owned" = `Settings.segment` `installed|all`; owned-only games appear in `all`.
A game the account played through its Steam family (`family_shared`) has `family:true` and stays while Steam names it: not installed `owned:false`, installed `owned:true`, and never
"in the library" for the store (`Game::is_bought`). Neither the flag nor a name known only from the family is synced or backed up.
Owned-only games have no `installDir`; the UI shows "Install" -> `install` instead of "Play".

Install URIs (data in `hex-accounts`, opened by the shell): `steam://install/<appid>`, `com.epicgames.launcher://apps/<appName>?action=install`,
GOG `GalaxyClient.exe /gameId=<id> /command=installGame` (Windows; after ten seconds without a window of Galaxy or a download, 25 when Galaxy had to start; a Galaxy that has to start is started without the command and gets it once its lock files in `%ProgramData%\GOG.com\Galaxy\lock-files` say that it listens, then the page (`gogstart.rs`, `galaxylocks.rs`); on macOS at once `goggalaxy://openGameView/<id>`), EA / Ubisoft / Riot / Battle.net: open the launcher. Download pages: `store.steampowered.com/about`, `store.epicgames.com/download`,
`gog.com/galaxy`, `ea.com/ea-app`, `ubisoft.com/en-us/ubisoft-connect`, `download.battle.net`, `playvalorant.com`.

### Storage and safety

* `<data>\accounts.dat`: JSON of tokens, sealed with Windows DPAPI (CurrentUser) or, on macOS / Linux, with a key kept in the Keychain / Secret Service (`docs/platform.md`). Metadata for the cards and the owned lists are kept in `<data>\accounts-cache.json`
  (no secrets: display name, count, last sync, owned game ids/titles). Tokens never go to logs, `library.json` or any host except that store's own API hosts.
* Login window: only the store's hosts and the sign-in pages of the accounts that store's page offers (`hosts::social_providers`: Epic Google/Apple/Facebook/Xbox/PlayStation/Nintendo/Steam/LEGO/VK, GOG Google/Steam/Discord/Xbox, EA Google/Facebook/Apple/Steam/Xbox/PlayStation; exact host names, https on the default port only, only in that store's window) may be loaded in it as a page or pop-up (frames inside a page are not gated, but never see the helper or the nonce); any other navigation is cancelled (an https page of another site with a hint in the window; http, other schemes and localhost silently) (it never opens the default browser: a code could not come back from there). Google's own refusal of an embedded window gets its own hint; the user agent is never changed. The host line and lock of the
  window title come from the real current URL. Captures (page-helper bridge, GOG redirect) are https-only and carry a per-window nonce (`n=`; GOG: `state`, which must come back unchanged), so a script of another page on an allowed host cannot hand Hex a foreign code. (GOG's `state` is in the sign-in URL, so a script on a GOG page that carries it could read it; the store's own pages are trusted that far, as the Epic and EA helper pages are.)
* Sign-out generation (`Accounts::epoch`): `sign_out_keys` bumps it under the vault lock; a running sync or sign-in window stores nothing afterwards (`Cancelled`). One sync per store (`sync_lock`); sign-out waits for it, then clears the owned layer and removes the profile. If the profile folder cannot be removed the card says so and the next sign-in refuses to start on it (`profile-locked`; `drop_session`, also run at start). Epic's access token is also ended on the server (best effort).
* Sign-in transfer to the user's other computer (`handover`, `signins.rs`, off by default; design and limits in `docs/SIGNIN-TRANSFER.md`): a key is never
  copied, the other device gets a second session of its own or a note to sign in by hand. Files in `<folder>/Hex Launcher/Sign-in/`, state in `accounts.dat`, switch and folder in
  `signin-share.json`. Commands: `signin_share_status`, `signin_share_enable {on}`, `signin_share_folder {path: string|null, title, own}`, `signin_share_ask`, `signin_share_cancel`, `signin_share_ignore {id}`,
  `signin_share_unlink {id}` and `signin_share_skip {store: string|null}` return `{enabled, busy, folder, suggestions, offer[{store, name, byItself}], asks, pending: {code, until}|null, todo, links[{id, label, at, gave, items, leaving}], note}`;
  `signin_share_find` returns `{folder, name, devices[]}` or `null`, `signin_share_give {id, code}` returns `{status, byItself[], byHand[]}`. Event `signin-share-changed`. No answer holds a key; `status` holds the code of the open request, for this window only.
* Degraded fetches (`Owned.complete == false`: Steam userdata fallback, failed Epic catalog chunks, GOG lookups, EA paging cut, empty list) are merged with `Store::merge_owned` (add/update only), never `set_owned`. Layer merge takes the larger playtime / last_played.
* Card errors are short codes (`AccError::code`: network, rate-limited, ea-site-changed, sync-failed, sync-partial, session-expired, profile-locked, ...); the UI shows them on every state. Steam/EA `NeedsSession` only marks the account expired when the store was reachable and the profile has no session; offline is a soft `network` note.
* Steam and EA keep their real credential in the WebView profile; `sign_out` deletes that folder. Expired -> `state:"expired"`, library keeps owned games.
* Tests use fixtures and mocks only; no real sign-in is ever made by the build or by tests.

### Wire name of the switched-off launchers (verified in the real app)

The backend serialises the list as `disabledLaunchers` (alias `disabledSources` on read only). serde treats the alias as the same field, so a settings
object holding both keys is rejected as a duplicate and `set_settings` fails. The UI keeps `disabledSources` internally and `ui/api.js` converts at the
boundary (`toBackend` / `fromBackend`): exactly one key goes out, and the reply is folded back. Never send both.

### Accounts: how it is built (hex-accounts + hex-app/src/accounts.rs)

* **Store layer**: `Store::set_owned(source, games) / clear_owned(source) / owned_count(source)`. The owned layer sits between the live scan and the Playnite import
  (`effective_base`: scan > owned > import, each fills the art the stronger one lacks), survives `apply_scan`, is persisted in `library.json` (`owned`), entries are forced to
  `installed:false`. `Game.owned = installed || id in the owned layer and not family`; a tile is owned when any copy is.
* **Sign-in window** (`label signin`, 520x760, own WebView2 profile `<data>\webview\accounts\<store>`): `on_navigation` asks `nav::decide_n(store, url, nonce)`: `Allow` (https on the store's
  hosts or its providers' sign-in hosts, `hosts::login_host_allowed`), `Capture` (the page-helper bridge below; Epic `https://localhost/launcher/authorized?code=` only without a nonce, i.e. never in the app; GOG `https://embed.gog.com/on_login_success?...code=`: navigation cancelled, code kept),
  `External` (any other https host: cancelled, a hint in the window), `Block` (http, file, javascript, data, custom schemes, localhost). A pop-up the page opens ("Continue with Google":
  GOG and EA post the result back to their opener, Epic too) gets one real pop-up window (`signin-popup-N`) (only for an https page: an empty `about:blank` pop-up, which any frame could fill, is refused) in the same WebView2 environment, with the same gate, capture slot and page
  helper; a second request reuses it, a background refresh gets none, and it closes with the sign-in window or when its page calls `window.close()` (WebView2 then destroys only the
  webview: the empty window is noticed and destroyed).
  The window title shows the real host and "HTTPS, secure connection" (updated about once a second); closing the window or `cancel_sign_in` = cancel.
* **Page helpers and the nonce**: WebView2 runs init scripts in every document, every frame and every host of the window. `nav::page_script` wraps the helper so that it returns before
  the helper (with the nonce inside) is evaluated unless the document is the top frame of an https page (default port) on one of the store's helper hosts (Epic `www.epicgames.com`, EA `www.ea.com` and `ea.com`).
  Provider pages never run it and cannot read the nonce, so they cannot make a capture.
* **Page -> Rust channel without IPC** (remote pages get no Tauri IPC, the window is not in any capability): a page helper script navigates to `https://hex.invalid/capture?kind=...`,
  `on_navigation` cancels it and keeps the value (Epic: authorization code from the JSON redirect page; EA: the Bearer sniffed on `drop-api.ea.com` requests).
* **Per store**: Steam = cookie `steamLoginSecure` read with `cookies_for_url` (`<steamid>||<JWT>`), `IPlayerService/GetOwnedGames` with the JWT (names, hours, date of the last session; 5 tries on 429), fallback
  `dynamicstore/userdata` + local titles + at most 25 `appdetails` lookups per sync; the profile folder is the real credential, a dead token is re-read in a hidden window of the same
  profile (`refresh_session`). Epic = launcher client, code -> `eg1` tokens, refresh when under 10 min left, library pages + catalog titles (cached, DLC/add-ons dropped).
  GOG = Galaxy client, code -> tokens (refresh token rotates and is re-stored), `galaxy-library` releases (fallback `embed.gog.com/user/data/games`), `api.gog.com/products/<id>` titles (cached, DLC dropped).
  EA (beta) = sign-in at `myaccount.ea.com`, then `www.ea.com/sales/deals` is loaded in the same window and the sniffer reports the Bearer; owned games by the persisted GraphQL query
  (hash and variables in one constants block in `ea.rs`); any shape/hash change gives the card error `ea-site-changed`. Ubisoft, Riot, Battle.net: `state:"unsupported"`.
* **Errors on the card** (`AccountInfo.error`, short English codes, never secrets): `sign-in-timeout` (15 min), `ea-token-not-captured`, `window-failed`, `session expired`, `ea-site-changed`,
  `network: ...`, `rate limited`. State `expired` is set by a rejected/expired key; the owned games stay in the library until sign-out.
* **Vault file**: magic `HEXACC1\0`; an `accounts.dat` that cannot be opened is renamed `accounts.dat.unreadable`.
  HTTP goes through `UreqHttp`: https only, API hosts of that store only (`hosts::api_host_allowed`), no redirects, error text without query strings.
* **Background**: one sync of every signed-in account about 6 s after start (`HEX_NO_ACCOUNTS=1` disables it). Debug builds: `HEX_ACCOUNTS_PROBE=steam,epic,gog,ea` opens each login page hidden with a
  throw-away profile under `HEX_DATA`, prints where it ended up, checks that a foreign host is refused and the bridge works, exits (no input, nothing read).
* **Not verified with real accounts** (rule: nobody signs in during development): the redirect after a real Epic/GOG login, Steam cookie format today, the Epic `categories` filter on a real library,
  `embed.gog.com/user/data/games` with a Bearer, the EA token capture and GraphQL shape (fixtures are hand-written from the Playnite plugin's code), all install URIs, token lifetimes.

## Friends (panel, wizard step, settings page) - contract

One merged friends list from the accounts the user is signed in with (Steam, Epic, EA beta) plus an optional Xbox sign-in; Steam also works without a sign-in when the user's optional Web API key sees the friend list (row says "Seen through your Steam Web API key", on automatically). No chat inside Hex, nothing is sent anywhere except each platform's own API host. Research and per-platform facts: docs/ACCOUNTS-RESEARCH.md section 9.

* **Off until chosen**: `friends.json` (`enabled`, `off` = platforms switched off, `links` = manual groups of account keys, `apart` = accounts never joined by name) and `friends-cache.json` (last answer, names and states). Both live in the profile's data folder; switching a platform off, signing out, or switching friends off deletes that data from the cache file at once.
* **Commands** (hex-app `friends.rs`, camelCase args): `friends_get(refreshNow) -> View { enabled, people[], platforms[{platform,state,note,count}], inGame, online, updatedAt, social, muted[] }`, `friends_count -> { enabled, inGame, online }` (cache only, no network),
  `friends_get_config -> { enabled, platforms[{platform,on,connected,name,beta,viaKey}], linked, xboxBusy, social, announce, muted }` (`muted`: a count), `friends_set_config({enabled?, invites?, platform?, on?})` (`invites`: with the consent to invitations), `friends_link(key, other)` ("Merge with another friend"), `friends_unlink(key)`,
  `friends_open(platform, id, action: chat|client|profile)` (`client`: the platform's own app; chat and client go through `prompts::expect(.., Why::Chat)`, so the window comes in front and Hex comes back), `friends_xbox_sign_in`, `friends_xbox_cancel`, `friends_xbox_sign_out`. Event `friends-changed` (`{ enabled, inGame, online }`) after every refresh or link change.
* **Person**: `{ key, name, avatar, state: online|away|offline|unknown, game?: { title, appid? }, gamePlatform?, lastSeen?, accounts[{platform,id,name,canChat,canProfile,canClient}], join?: account key }`. Merging (`hex-accounts::friends::merge`): manual links first, then the same normalised name on a different platform, the account's or the one the user gave it (an Epic alias, `Friend.nick`; it is the name shown, `accounts[].name` stays the real one: profile links and MCP use that); two friends of one platform are never joined by name; `apart` stops name joins. Order: in game (by title), online/away, offline/unknown (last seen, then names). `lastSeen` is Steam's `lastlogoff`, kept in `friends-cache.json` and deleted with it.
* **Schedule and limits**: the panel refreshes when it opens and every 150 s while open; a background check about every 10 minutes (first after 40 s, not while a game runs) only updates the count on the top-bar icon. Back on the screen or after a game (`background.rs` -> `friends::nudge`) the count is told again at once and, 3 s later, asked for when the last try is older than 2 minutes. A status is shown for 20 minutes after the platform's last answer (`PlatStatus.good`, `is_fresh`); then its people stay in the list with the state `unknown`, no game and no way to join, whatever reads the view. Each platform is asked at most once per 45 s whoever asks (`Friends::gate`); a failed platform keeps its old list and shows one quiet line ("Epic Games: sign in again", "no connection, showing the last list", ...). Steam batches 100 ids per call; a dead Steam key is re-read from Steam's web profile when the panel is open, and by the background check at most once in 12 hours.
* **Writing, inviting, joining** (hex-app `social/`, UI `social.js`, `parts/friendpages.js`, `parts/joincard.js`). One consent: `switchFriends` (`friends.js`; the panel, the setup and Settings > System > Privacy) sets `social.on` in `friends.json` (`social { on, announce, muted }`) with the friends, the text beside it says what Steam is asked, and friends off takes it back. So does the setup when a sign-in on its page switched friends on. Friends that came on without that text (a sign-in elsewhere, a file of 0.1.0) are asked once, by the first "Invite". `announce` is the one switch in Settings: the card. It is off until it is pressed there and goes with the consent; `Friends::open` takes it off where an older Hex wrote it as on without one. Hex never sends: it makes a text in the page, copies it and opens the platform's chat. The text never reaches the backend. `social_games(key) -> { theirs: shown|private|unknown, rows[{id,title,both}] }` (asks Steam for that friend's games, memory only, 30 min), `social_check(key, id) -> { title, verdict { kind: together|sameStore|noConsole|limited|noOnline|unknown, store?, account?, note? }, copy, mine, installed, friend, friendId, better, has?, url?, link? }` (hidden games are refused; PCGamingWiki gets the appid or the title), `social_session(id)` (link into the user's own Steam lobby, on a press, or once when the invitation opens while the Steam copy runs), `social_join(key)` (asks Steam again, then a tracked launch with `steam://joinlobby/...`; errors `gone | busy | not installed | no copy`), `social_mute(key, on)`, `social_set({on?, announce?, unmute?})`. Event `social-joinable { key, name, title, platform, gameId }`: at most one per refresh and once per friend and lobby, never while a game runs or the window is in the background. A lobby id is `#[serde(skip)]`: not on disk, not in the page, not for MCP or add-ons. The rules of the verdict: `social/together.rs`; facts: docs/ACCOUNTS-RESEARCH.md section 11.
* **Art of friends' games**: a game of another platform has no Steam appid; the backend finds it by title with the public store search while "Covers from the internet" goes by title (`api/storesearch`, rate gate of the shop, at most 6 lookups per refresh, answers kept in `friends-art.json`, a miss is remembered as 0, deleted with the friends) and fills `game.appid` in the view. The panel tile uses the Steam header (shaped for the tile) first, then the owned game's library hero or cover, then the platform mark.
* **EA (beta)**: `hex-accounts::friends::fetch_ea` asks the juno gateway with the EA token Hex already holds; the answer shape is UNVERIFIED (tolerant parser), any failure is a quiet state and the panel prints no line for it.
* **UI**: top-bar friends icon (hidden while off) with the number of friends in game; right-side panel (`#friends` overlay): "In game" (art + title), "Online", "Offline" (collapsed); Enter / X on a friend = their page (`ui/js/parts/friendpages.js`): join, invite to a game, write (an app without a direct chat only when no account can chat), open the game; behind "…" the profiles, the switch of the join card, merging and separating. While something loads nothing is marked. Without a network the panel is a plain list of names. With more than 15 people the "…" menu of the list can find one by any of their names; the search of Hex does not know friends. Wizard step "Friends" after "Accounts" (applied only when the step was visited) and Settings > System > Privacy show the same list (`ui/js/parts/friendplats.js`): one row per platform (Steam, Xbox, Epic Games, EA) with icon, name, status and either "Sign in" (the platform's normal sign-in; no switch while the account is not connected) or the switch. The dot of a friend in game is a solid dot with a ring. mock: `ui/mockfriends.js`.
* **Design-time flags**: `#friends&fmock` (panel from the mock inside the real app), `/off` (offline group open), `&nofriends`, `&nofacc`, `&fempty`, `&ferr`, `&floading`, `&fmany`, `#wizard/friends`, `#settings/friends`.

## Screenshots and clips (gallery, game page row) - contract

The user's own captures from all games in one place. `hex-app/src/media/`: `places.rs` (where the folders are), `scan.rs` (walk, index), `sight.rs` (whose picture it is, and who may see it), `marks.rs` (favourites, looked at), `serve.rs` (the `heximg:` side), `send.rs` (to the phone), `trim.rs` (a piece of a clip; the cut itself is `hex-store/src/mp4cut.rs`). UI: `js/media.js`, `views/media.js` (overlay `media`), `parts/mediagrid.js`, `parts/mediaviewer.js`, `parts/cliptrim.js`; mock `mockmedia.js`, route `#media[/<game index>[&pick]]` (flags `media10k`, `medianone`, `mediafail`, `mediascan`, `favs`, `nohdr`, `nodelete`, `sendbig`, `notrim`, `trimfull`; `shotsnew` for the game page).

* **Sources** (read only): Steam `userdata/*/760` and saved recordings `userdata/*/gamerecordings/clips` or, when the user moved them, `clips` in the folder `GameRecording\BackgroundRecordPath` of `userdata/*/config/localconfig.vdf` names, the Xbox Game Bar folder, NVIDIA (only files with its own name pattern), AMD `Radeon ReLive`, GOG Galaxy, Ubisoft Connect, Medal, the screenshot folders emulators name in their settings. OBS (its default names in the folder of its profile) and the system's own screenshot folder hold more than games: from them only files made while a game ran through Hex are taken. Epic and EA have no screenshot function of their own. Links and cloud-only files are skipped; 50,000 files at most. Not found: MKV files (no web view plays them).
* **Matching**, best clue first: the Steam app id of the path, the title in the file name, a folder named like a game, the session that ran at that time (until 2 minutes after its end). Anything else is "Other".
* **Who sees what** (`sight.rs`): pictures follow their game. A hidden game's are only in the list asked for this game, a game behind the PIN has none, a child sees only the pictures of the allowed games and never "Other". `heximg:` asks the same rule, and a change of who may see what (`media::forget`) throws the answer away. A child may look and mark favourites; delete, folder, clipboard, phone and backgrounds are closed (`family/gate.rs`).
* **Commands** (camelCase): `media_list(rescan, game?) -> { dirs, sep, games, items: [[dir, name, takenAt, size, game | -1]], favourites: [index], scanning, truncated, canCopy, canTrash, hdr: ["jxr", ...] }` (newest first), `media_game(id) -> { items: [{ path, takenAt, size }] (40 at most), total, fresh }` (`fresh`: taken in the last session and not looked at), `media_seen(id | null)`, `media_favourite(path, on)`, `media_delete(path)` (into the bin or not at all; the HDR twin and the small copies go too), `media_send(path, device)` (errors `big`, `kind`, `recording`, `away`; devices: `phone_here`), `media_trim_info(path) -> { secs, starts } | null`, `media_trim(path, from, to) -> { name, at, size }` (errors `full`, `folder`), `media_reveal(path)`, `media_copy(path)`, `media_poster(path, jpeg)`, `media_set_wallpaper(path) -> path` (a copy in `wallpapers/`, in place of the one chosen before; error `not-image`), `media_set_backdrop(id, path)` (writes the `hero` of the user edits, see "Names and pictures of the user"). Event `media-changed`.
* **Choosing a background**: `openMedia({ game, pick: true })` ("Name and pictures") shows only the usable pictures of this game; confirm sets the background and goes back.
* **Trim**: "Trim" is in the menu of a clip (`mediaMenu`, the same over a tile and in the viewer) when `media_trim_info` can read the clip. MP4 and MOV only, the same code on every system: the samples between two moments are copied into a new file with a new list of contents, so nothing is decoded or encoded, no other program is needed and the picture stays as it was. Therefore a piece begins at a key frame, and the start on the page moves from one to the next; the end can be anywhere. All pictures and sound tracks stay (time codes, chapters and tags do not). Not offered: files in fragments, several edits, encrypted ones, WebM, Steam recordings, clips under two seconds. The original is opened for reading only; the piece is written to `.hex-clip-<pid>.tmp` beside it and gets its name (`<name> - clip[ n].mp4`, never one in use) when it is complete, with the time of the original, so it stays with the same game.
* **HDR**: a JPEG XR or HEIF with an ordinary picture of the same name beside it is left out of the list. One alone is tone-mapped once by the system's decoder (`HdrPictures`) into `media-thumbs`; where there is none, its tile says HDR and the viewer that it cannot be shown.
* **Steam recordings** are DASH: `session.mpd` is the entry, `dashplay.js` plays it with the pieces from `heximg:` (hence `heximg` in `connect-src`: the player has to `fetch` the list and the pieces, which `media-src` does not cover. It is the one origin of Hex's own protocol, without a wildcard; a path would add nothing, since the same bytes may already be read through `img-src` and a canvas. The handler decides: only the main window, only its origin, only files of the index). A piece is served only when the list beside it is in the index. Steam deletes them itself, so Hex does not offer it.
* **Safety**: every path from the page must be in the index, and its canonical path must still lie inside its source folder. The page cannot name a folder. No capture is changed or uploaded; a chosen background is a copy in `useart/`.
* **Cost**: the walk runs on a low-priority thread and waits while the launcher is in the background. `media-index.json` gives the list at once on the next start; `media-thumbs` holds at most 200 MB and is part of the picture cache in Settings. Clips go out in 2 MB ranges. Stills of clips are drawn by the page one at a time, never while a game runs. 10,000 files: `cargo test -p hex-app ten_thousand -- --ignored --nocapture`.
* **Test switch**: `HEX_MEDIA_HOME=<dir>` (test builds) replaces the profile with `<dir>` (its `Videos`, `Pictures`, `Documents`), `<dir>/Steam` and `<dir>/Emulator`; with `HEX_WINDOW` and without it nothing is scanned.

## Trophies (game page line, details row, overview screen) - contract

Steam achievements shown the console way. Pure logic (parsing, tiers, joining, the fetch order) is `hex-accounts::trophies`; `hex-app/src/trophies.rs` keeps the identity, the disk cache, the rate gate, the library scan and the commands.

* **Sources, best first**: (1) the signed-in Steam access token (`access_token=` on `ISteamUserStats/GetPlayerAchievements` + `GetSchemaForGame`), which also reads private profiles; (2) the optional Web API key of the extras (`key=`, same two calls); (3) the public community XML `steamcommunity.com/profiles/<id>/stats/<appid>/achievements/?xml=1` (public profiles only: names, descriptions, icons, unlock time). A refused or unknown token falls through to the next source; nothing is an error on screen.
  Names, both pictures, the hidden flags and the rarity come from one public call without a key, `IPlayerService/GetGameAchievements` (`fetch_looks`; Valve's published list does not name it). The player's list alone says what is earned and which trophies there are. An answer without a list means unknown. Then the older ways: `GetSchemaForGame` with the key, `GetGlobalAchievementPercentagesForApp` for the rarity, and the public page of the game (`trophypage.rs`): `steamcommunity.com/achievements/<appid>`, since December 2026 JSON in the page (`valve-ssr-data`), or the older `/stats/<appid>/achievements/` rows. Redirects are followed by hand, three at most, on steamcommunity.com only; a page in neither form is "ask again", never "no pictures".
  **What rests on pages Steam is moving:** source (3). Games with a list under a name (Portal, CS2) already redirect; Hex asks for the named XML then. When the XML goes (a redirect elsewhere, 410, or a page that is no XML), the game shows what is cached or in the Steam client's files, Steam is not treated as down, and after three such games in a row the overview says in one line that a sign-in is needed (`publicGone`). **Not verified with a real account** (rule: nobody signs in during development): that Steam accepts `access_token` on these two methods; the fallbacks exist for that reason. Epic: no documented achievements endpoint is reachable with the launcher token, so there are no Epic trophies yet.
* **Tiers** (`tier_of`): < 5 % ultraRare ("Ultra rare"), < 15 % veryRare, < 50 % rare, otherwise common; no figure = common. The UI says them in words. A cup in a metal (the only colour in the UI, muted tones in `css/trophies.css`) stands only for what it is: the grade a PlayStation game gave its trophy (`graded`), and platinum for a finished game.
* **Commands** (camelCase): `get_trophies(id, lang) -> GameTrophies | null` (`{ appid, unlocked, total, percent, platinum, source: token|key|public|local|retro|rpcs3, items[{ id, name, desc, icon, hidden, unlocked, at, rarity, tier, graded?, canShow? }] }`; earned first, latest first, then locked: easy ones, hidden last; a locked hidden trophy has an empty name and description; `canShow`: its name is known here), `show_trophy(id, trophy, lang) -> { name, desc } | null` (what one hidden trophy is, from the disk; the player asks for it in the trophy list, and it stays there until the screen is left) and `trophies_overview(lang, mode: view|scan|rescan) -> { publicGone, available, scanning, scanDone, scanTotal, totals{ultraRare,veryRare,rare,common}, earned, platinums, recent[], games[] }`. Event `trophies-changed`: `{ scan }` while the library is read, `{ gameId, title, gained[], count }` after a play session.
* **Cache and limits**: `store-cache/trophy-<appid>-<steamid>-<lang>.json` (6 h for a game page, 24 h for the overview scan) and `trophy-meta-<appid>-<lang>.json` (names, pictures and rarity; so a refresh is one call. After 7 days only Steam's mark of the list is asked for, and the list is read again when the mark changed or the rarity is 28 days old). One rate gate for all of it (400 ms apart, 120 calls per 5 minutes); a failure pauses trophy requests for 10 minutes and the old cache is shown. Icons are accepted only as Steam image paths and rebuilt on one steamstatic host. The overview scan reads played Steam games only, in the background, and stops at the first failure. It takes a game that was never read, one that was played since the last read (24 h at least between two reads), and any game after 30 days (7 when nobody knows when it was played); at most 150 per run, the last played first. `rescan` ("Refresh") takes every game.
* **Pinned trophies**: `get_trophy_pins(id) -> string[]`, `set_trophy_pins(id, pins)` (five at most, kept per tile in `UserState::trophy_pins`, synced and in backups). Pinned ones still to earn stand first in the game's list, in every order; the first with a name is on the trophy line of the game page. An earned one is no longer shown as pinned. A trophy that is still secret cannot be pinned, not even after it was shown, and one that became secret is never named.
* **RPCS3** (`hex-accounts::ps3trophy`, `hex-app/src/emutrophies.rs`): `TROPCONF.SFM`, `TROP_<nn>.SFM`, `TROPUSR.DAT` and the pictures in `<dev_hdd0>/home/<user>/trophy/<set>/`, read only. The set is the one the game's own `TROPDIR` names; of several users the one who played last. The metal is the game's own (`graded`), so it is not in `totals`. The format is described in the head of `ps3trophy.rs`.
* **RetroAchievements** (`hex-accounts::retroach`): `retro_account() -> { user, refused, possible }`, `set_retro_account(user, key)` (rejects with `user`, `key`, `network`; an empty name removes it). The name and web API key are in the vault. A game is matched by the MD5 their emulators use, for consoles whose games are one file (also alone in a `.zip`); no discs, no `.7z`, no title matching. `store-cache/ra-list-<console>.json` 30 days, `ra-game-<user>-<game>.json` 6 h (24 h for the overview, 40 games per visit). One call a second, 60 in five minutes. The logic of their achievements is never asked for.
* **After a game**: when a play session ends the game is read again after 12 s (Steam syncs late); new unlocks come as a quiet toast ("Trophy: ..."). The first read of a game never toasts old trophies.
* **Limits and failure rules**: one Steam account is read (the launcher keeps one Steam sign-in; no multi-account merge). A refused token (401/403, or a 400 that is not "no stats") with nothing from the public profile is "could not ask": nothing is cached as "no trophies" and the scan waits 10 min. Our own call cap never marks Steam as failed. The library scan reads one game per 12 s so game pages keep headroom. Without the schema, locked trophies stay secret and the game is not cached. Games with no rarity data are asked once per meta TTL.
* **UI**: one line under the game's details ("23/50 · 46%", cup, thin bar; the platinum badge at 100 %), a Trophies row on the details screen, the overview screen from the tile "Trophies" of the menu (not a tab): the games on the left, the last trophies on the right (`parts/twocols.js` says where the arrows lead), X reads the library again. Design-time: `#trophies&tmock`, `#page/<n>&tmock` (the mock inside the real app), flags `&notroacct`, `&tropins`, `&trops3`, `&trogone`, `&ranokey`, `&rabad`, `&troempty`, `&tscan`, `&notrophy`.

## Steam account switcher
Quick switching between the Steam accounts remembered on this PC; no password is ever read or typed (Steam shows its own sign-in if it needs one).
Logic and tests: `hex-accounts/src/steamswitch.rs` (loginusers.vdf parse/edit that keeps formatting, avatars from `config/avatarcache`, game owner from `appmanifest_*.acf` `LastOwner`, the switch itself). Registry and processes sit behind the `SteamEnv` trait (real one in `hex-app/src/steamswitch.rs`, which refuses to write/shut down/start anything under `cargo test`; tests use a fake Steam folder and fake registry).
Switch order: ask Steam to exit (`steam.exe -shutdown`, wait up to 45 s; on timeout nothing is changed) -> `.bak` + edit `MostRecent` in loginusers.vdf -> `AutoLoginUser` + `RememberPassword=1` -> start Steam (`-silent` if it ran silent). A failure after the shutdown still restarts Steam. Refused while a Steam game launched by Hex is running.
Commands: `steam_accounts(light?) -> {available, running, active, accounts[{steamId, name, accountName, remembered, active, avatar, games}]}`, `steam_game_owner(id) -> {steamId, name, active, remembered} | null` (reads that game's manifest only); `light` leaves out `avatar` and `games`, for the question before Play,
`steam_switch(steamId, playId?) -> {status: already|switched|login, played}`, `steam_forget(steamId)` (refused while Steam runs and for the active account); event `steam-accounts-changed` (the answer of `steam_accounts`). UI: `ui/js/steam.js` (Settings > Launchers and accounts > Steam, "..." menu item, owner line on the game page, "switch and play?" before Play on another account's game). Mock: `ui/mocksteam.js` (`&smock` inside the real app; flags nosteam, steamone, steamlogin, steamfail, steamrun).

### Hex in the Steam library
`steam_entry_status -> {available, installed, running}`, `steam_entry_set(on) -> the same`; errors `no-steam | no-account | unreadable | busy` and those of the switch. UI: one row in Settings > Add-ons (`ui/js/parts/steamrow.js`), which asks when Steam runs. `available` is false without Steam, without an account that has signed in, for a Steam in Flatpak or Snap (it cannot start a program outside) and where Steam must stay up (Game Mode).
* **Format** (`hex-accounts/src/steamshortcuts.rs`): `userdata/<account>/config/shortcuts.vdf` is Valve's binary KeyValues (Source SDK 2013). The code finds where each entry lies and cuts or inserts bytes there, so entries of others and unknown fields stay byte for byte; a file with anything it cannot measure is refused. The writer takes any name, program and options: single games could be added with it.
* **Steps** (`hex-accounts/src/steamentry.rs`): try the edit -> close Steam (the switch's own steps) -> read again, because Steam writes the file when it closes -> pictures into `config/grid` -> copy to `shortcuts.vdf.hex-bak`, new file by rename -> start Steam if it ran. A Steam that was closed stays closed.
* **Whose is it**: Hex's entry has the launch option `--big-screen`; Hex's pictures (`crates/hex-app/steam`, drawn by `node tools/steam-art.mjs`) carry a text near their start. Undo takes off only those. An entry the user made by hand for the same program is not doubled or changed, it only gets the pictures it does not have. When Hex has moved, its entry gets the new path and keeps its number.

### Collections and favourites from Steam
`steam_shelves_preview -> {favorites, hidden, collections[{name, games, partly}], leftOut} | null` (`null`: nothing Hex does not have already), `steam_shelves_take -> {favorites, hidden, collections, games}`, `steam_shelves_undo -> number of games`. UI: one row on the page of Steam (`ui/js/parts/shelvesrow.js`), only while there is something to add; refused in a child's profile. Mock: `&shelves`.
* **Format** (`hex-platform/src/steam/collections.rs`): `userdata/<account>/config/cloudstorage/cloud-storage-namespace-<n>.json`, an array of `[key, {value, is_deleted}]` with JSON in `value`. The file is Valve's own and undocumented: an entry the code cannot follow is skipped. A collection Steam fills by a rule (`filterSpec`) holds only the games added by hand (`partly`).
* **What is added** (`hex-store/src/shelves.rs`): only marks that are off, for every copy of the game; nothing is removed. A collection of the same name gets the games, a smart collection keeps its name and the list becomes "name (Steam)". The undo holds exactly what was off, in memory. The files are read when the page opens and at the press, never in the background, and never written.

### Proton version of one game (Linux)
One row among the launch options of a game (`ui/js/parts/protonrow.js`), for installed games of Steam that Steam plays in their Windows version: it was told to, has a `compatdata` folder for them, or there is no Linux version. The choice is Steam's own setting, so nothing is stored in Hex.
* **Format** (`hex-platform/src/steam/compat.rs`): `CompatToolMapping` in `config/config.vdf`, a block per app number; no block = Steam decides (`0` is Steam's choice for all games and stays alone). The file also holds a sign-in, so only the one block is cut or inserted, every other byte stays, and the edit is read again before it counts. A file the code cannot follow is refused.
* **Versions**: Valve's from the app facts of `891390` in `appinfo.vdf` when they are installed, others from `compatibilitytools.d`. Names are never guessed: without those facts Valve's versions are missing from the list. Nothing is downloaded.
* **Steps** (`hex-app/src/proton.rs`, `hex-accounts/src/steamcompat.rs`): copy the saves (`saves`) -> try the edit -> close Steam -> read again -> `config.vdf.hex-bak`, new file by rename with the same permissions -> start Steam if it ran. Refused while a game runs. Where Steam must stay up (Game Mode) the row only shows the choice and opens the game's properties in Steam.
* Mock: `ui/mockgoodfor.js` (`&ptn`, `ptnhost`, `ptnnone`, `ptnfail`, `ptngone`).

## Hydra, custom games, monthly stats

* **Hydra** (`hex-sources/src/hydra.rs`, `Source::Hydra`): read-only. The library lives in a LevelDB (`%APPDATA%\hydralauncher\hydra-db`, or
  `hydralauncher-native\hydra-db` for the native rewrite; the newer one wins; on Linux and macOS the same folders below `~/.config` and `~/Library/Application Support`). The scan copies the folder (without `LOCK`) to a scratch dir and
  reads the copy with `rusty-leveldb`, so Hydra can stay open and its data is never written. Keys `!games!<shop>:<objectId>`, JSON values;
  only games with an existing `executablePath` and no `isDeleted` are imported. The id is `hydra:<shop>:<objectId>` (`hydra:steam:123` also
  gives the Steam appid for art). A stamp (file count, bytes, newest mtime) skips the re-read when nothing changed. Launch = the exe itself
  (cwd = its folder) with the normal session tracking; on Linux and macOS Hydra's own link `hydralauncher://run?shop=..&objectId=..` instead, because most
  of its games are Windows programs and Hydra knows their Wine or Proton (never tried on a real one). No install button. The row appears only when Hydra is installed or has games;
  `disabled_sources` switches it off like the others.
* **CrossOver / Whisky** (macOS; `hex-platform/src/stores/bottles.rs` reads, `hex-sources/src/bottles.rs`, `Source::Crossover`): every bottle
  with a `drive_c` (CrossOver `~/Library/Application Support/CrossOver/Bottles/*` and the folder chosen in its settings, Whisky `~/Library/Containers/com.isaacmarovitz.Whisky/Bottles/*`)
  while the app that runs it is installed. Games: Steam for Windows inside the bottle (every library of its `libraryfolders.vdf`; what lies on a drive that is not connected stays in the library; id
  `crossover:<app>:<bottle>/steam/<appid>`, started through that Steam with `steam://rungameid/<id>`; the app id gives art and store data) and
  the Start Menu / Desktop `.lnk` shortcuts minus uninstallers, documents and store clients. Start: CrossOver `wine --bottle <name> start /unix <file>`,
  Whisky `env WINEPREFIX=<bottle> <Whisky wine64> start /unix <file>`. The program a shortcut names is the hint for play time (`winepath.rs` turns the paths of Windows into those of the Mac and back). No install button; the row appears only with games.
  `library_platforms` adds `wine` (ProtonDB tier, cached `<appid>-proton.json`, 7 days) for Windows-only Steam apps; Home on
  macOS lists native games, installed ones and, once CrossOver is installed, platinum / gold ones; the info card shows "On Mac".
* **Custom games** (`hex-store/src/custom.rs`, `hex-app/src/customgames.rs`): `.exe`, `.lnk` and `.url` (protocol links only) are added from the
  library "…" menu or by dropping files on the window (event `custom-drop` `{added[], rejected, confirm[]}`). Ids are `custom:<hash of the target>`. The title
  comes from the exe's version info, else the folder. Args reuse `launch_opts`. Commands: `pick_game_file(title, filter) -> path | null`, `preview_custom_game(path) -> {path, title, target, args}`,
  `add_custom_game(path) -> {id, title, existing}`, `update_custom_game(id, title?, path?)`, `remove_custom_game(id)`, `get_custom_info(id) -> {file, kind}`,
  `art_candidates(id, query?, auto) -> {linked, current, query, candidates, offline}`, `set_art_link(id, appid | null)`. The mock has the same set (`mockcustom.js`).
* **Folder of games** (`hex-store/src/folderscan.rs` finds, `hex-app/src/folderscan.rs` runs, `ui/js/views/folderscan.js`): one proposal per subfolder
  with title, program and `sure` (`high | medium | low`, plus `why`). Nothing is run or followed (links, junctions); caps: 2,000 folders, 500 rows,
  60 s, 4 levels. Folders of a store (install dirs, store marker files) and of existing custom games are left out. The list stays in the backend:
  `folder_pick(title, own)`, `folder_scan_start(path)` (picked, dropped or remembered paths only), `folder_scan_state`, `folder_scan_cancel`,
  `folder_scan_edit(id, title?, program?, path?)`, `folder_scan_add(ids)`, `folder_scan_undo`; `folder_list` / `folder_forget` for the remembered
  folders (`gamefolders.json` per profile, with what was already offered). Events: `folder-scan` `{phase, done, total}` (any phase but `scan`: ask for
  the state again), `folder-drop` (path). 45 s after the start remembered folders are checked once; new games only give a note (kind `folder`).
  Nothing is looked up online for the review list (names in the folder can be private): pictures come from the normal pass after a game is added.
  A missing folder or drive never changes the library. A GOG start line with arguments is never ticked until the user has seen it.
* **Pictures by title** (`hex-store/src/artlink.rs`): a game without a Steam id is searched on `store.steampowered.com/api/storesearch`. An exact
  normalised-title match is linked automatically (`art_links`, key `\u{1}<appid>` in the title map); otherwise the "Game pictures" screen offers
  the candidates. `appid_for` order: `steam:` id, explicit link, `hydra:steam:<n>`, title match.
* **Play log** (`hex_store::playlog`): sessions live in `UserState.sessions` of `library.json`, at most 2000 per game (older ones are merged per day, then dropped; `playtimeSecs` is a counter of its own and
  never changes by that). `open-sessions.json` in the profile's folder notes running games once a minute (`LaunchSink::checkpoint`); what a crash leaves there is recorded once at the next start, then the file goes.
  It is `{ open: { id: { start, secs } }, unsaved: [[id, { start, secs }]] }`: a finished session moves to `unsaved` in its final form before it goes into the library and leaves only when `library.json` is on disk
  (`OpenSessions::record`). A session that overlaps a recorded one of the same game is the same play and never counts again. A journal that cannot be read (held by a program, newer schema) is not overwritten.
  `live-sessions.json` (`{ sessions: { id: { start, secs } } }`, the journal of some development builds) is read at start too and removed; nothing writes it. A game a rescan dropped while it ran keeps its time.
  A gap of a minute or more between two polls is sleep and not counted; half an hour or more ends the session (`Tick::Split`). A corrected system clock moves the start of an open session. Overlapping games
  each count their own time. Statistics, history and the year read `Store::play_log()` (`playrows.rs`): tiles, not copies; hidden games are left out and never named; a game that left the library keeps its hours, with an empty
  title when nothing remembers it. Two copies that ran at the same time count that time once. Everything shown per day cuts sessions at local midnight, and a session on both sides counts on both days.
  `play_history(tzOffsetMin, zones?, to?) -> { days: [{ date: "YYYY-MM-DD", secs, items: [{ id, title, start, secs, continued, copy, session, now, full }] }], more, removed: [Played] }` (the latest 60 days with games, newest first; `continued` = the part after midnight; with `to`, a date, every day down to that one and 60 before it: "Earlier days" and a jump to an old day);
  `game_sessions(id) -> { count, secs, sessions: [Played], removed: [Played] }` (all copies of the game, the latest 20). `Played` = `{ copy, title, start, secs, full }`.
* **The days of the statistics** (`views/stats.js`) are one stop for keys and the pad, a group with a button per day (a day without games is a disabled one): left / right move over them (in "By month" over the edge into the next month), the line under the big number says the day,
  accept opens the history there and Back returns to the same bar (`jump`). `historyDays` builds the list from any day on, `newer()` the days above it. The mouse goes through that layer to the bars.
* **Where you left off** (`ui/js/parts/leftoff.js`, drawn by `views/details.js`): the first section of a game's second screen, only when it was not played for 21 days (`isAway`) and there are
  at least two of: a session, the own note, own captures, dated trophies. It uses `game_sessions`, `game_note`, `media_game` and `get_trophies`, asked beside the details and drawn after 400 ms at
  the latest; what comes later joins. The row "My screenshots" then leaves out the three pictures shown here. The update notes use the last start too: how many are newer, and a line on the first older one.
* **Correcting a session** (`session_fix`; `ui/js/parts/sessionfix.js`): in the history (menu of a row) and on the second screen of a game. The recorded session stays as it was; `UserState.extra["cut:<start>"]` says how long it counts, and every reader of the play log goes through
  `UserState::corrected`. So it can be taken back at any time (the message, "Back to its real length", "Removed sessions" under the last day), it cannot get longer than it was, and a sync never brings the old length back: the correction is a value of its own and the last change wins.
  Not touched: the hours of the store, and what a child has used up of today (that is the parent's "more time").
* **What to play** (`hex_store::suggest`, pure; `src/suggest.rs` gathers): `suggest_games(minutes?, mode?: any|continue|new|together, lang) -> { picks: [{ id, installed, reason }], minutes, mode, refused, library, together, learned, offline? }`; without `mode` the
  last answers are used. `reason` = `{ kind: left{hours} | usual{minutes} | lastPlayed{at} | played{secs, viaHex} | playing | story{hours} | planned | likeGame{genre, title} | neverStarted{sure} | added | together{with: local|coop|online} }`, worded by the UI (`wp.why.*`).
  Installed games first; hidden, running, `done` and `dropped` games never. `suggest_refuse(id)` keeps a game (every copy) away for 3 days, the second
  time for 10, then for 30; playing it forgives. A genre that is turned down often sinks, a game shown on several days without being played too, and the three picks differ in series and genre.
  Demos, soundtracks, servers and tools are never offered; online-only games get no story reasons. "An hour" and the other times go by how long the sessions of a game usually are
  (play log, three sessions at least). `together` takes games for several players only (categories of the cached Steam page; `together: false` in the answer = none is known, the UI does not offer it). `suggest_reset()` forgets everything learned (`learned` tells whether there is anything). Answers and memory: `what-to-play.json` in the
  profile's folder. Only cached data is read (HowLongToBeat only while it is switched on, genres from `appdetails`), never the network. Mocks of both: `ui/mockplay.js`.
* **Play next** (`hex_store::playnext`; `js/playnext.js`, `js/views/playnext.js`): an ordered list of at most ten games, the first page of "What to play?"; with an empty list that page and the tabs do not exist.
  There is no list in the file: each game has a place, `UserState.playNext` (smaller = sooner, gaps between them, renumbered when a gap is used up), so moving one game writes one value, and backup
  and sync carry it like any other field: two PCs that moved different games keep both moves, for the same game the later one wins. After a sync there may be more than ten; all are shown and nothing can be
  added until there is room. `done` and `dropped` take the place away, undo brings both back. Hidden games keep their place and are not shown. The picks leave these games out.
  When a game is completed, its message names the next one of the list and F2 / View opens it while the message stands (`state.goNext`, `js/undo.js`). The phone page shows and orders the list too (docs/phone.md).
* **Stats**: `get_stats(tzOffsetMin, month?, zones?) -> { totalSecs, totalSessions, today, week, month, days, top, recent, monthly, months, years, monthTold }`: `monthly` is a `MonthView` for `YYYY-MM` (default the current
  month), `months` the months with data plus the current one, newest first;
  `years` / `monthTold` say which years, and whether the shown month, have enough for "Your year in games". `zones` = `[[unix, minutes ahead of UTC], ...]`, every clock change of the last years (`ui/js/zones.js`), so an
  evening of last summer is cut at the midnight of that summer (`hex_store::zone`); without it `tzOffsetMin` counts for all days.
* **Your year in games** (`hex_store::wrapup`, pure; `src/yearreview.rs`; `ui/js/views/yearreview.js`): `year_review(period: "2026" | "2026-11", tzOffsetMin, zones?) -> Review | null`,
  `Review = { period, since, soFar, secs, games, activeDays, before: { year, secs, games } | null, top: [{ id, title, secs }], pages: [{ kind, id, title, secs, date, count, late }] }`, `kind` = `hours | top | month | evening | find | back | finished | games`. Only the play log
  counts: a store's total has no days. A page is there only when the data carries it, and `null` means too little to tell: a year needs 5 h on 5 days and 5 pages and is told from 1 December, a month 3 h on 3 days and 3 pages once it is over.
  `before` is the year before, only when Hex counted from its first day on; the pages say in one line how much more or less it was.
  An evening belongs to the day it began (days start at 05:00 there). `year_trophies(period, tzOffsetMin, zones?, lang) -> { count, name, id, game, rarity } | null`: Steam trophies with a date, from disk only.
  The picture at the end is drawn on a canvas (`parts/yearcard.js`); `year_picture_save(period, png) -> path` puts it into `Pictures/Hex Launcher` and never over another file, `year_picture_show(path)`,
  `year_picture_copy(period, png)`, `year_picture_can_copy()`. Only PNG of 1080x1350 or 1920x1080 is taken. Nothing of this goes to the network. Mock: `ui/mockyear.js`.

## Copies of one game
`hex-store/src/copies.rs`: titles fold copies into tiles; `CopyRules` (`copyRules` in `library.json`, absent until used) hold what the user changed: `preferred`, `split`, `joined`. Rules name copy ids and stay while a copy is away. A tile's id is the id of the copy Play starts, so it can change: the UI finds a tile by any of its copies' ids (`gameById`) and moves open screens, focus and running games to the new id (`ui/js/copies.js`). User state stays per copy; a tile shows favourite and collections of all of them, and the play time of the first one's store (below). A chosen copy that is not installed never hides an installed one.

## Play time

`Game.playtimeSecs` is one number everywhere (tile, game page, Home, sorting, "What to play", MCP) and `playtimeFrom` says who counted it. The rule is
`Hours` in `hex-core/src/game.rs` and `tile_hours` in `hex-store/src/store.rs`:

* **Counts of different clients are never added.** Steam also counts while the EA app it opened is running. A tile takes the number of the store whose copy
  Play starts, so choosing another copy changes it at once. Several ids of one client (EA: bought offer and installed game) give the larger number.
* Hex's own sessions are one client whichever copy they started, so they add up over the copies of a tile.
* Shown is the **larger** of the store's number and Hex's own, never the sum. Normally that is the store's. Hex's is larger while the store has not caught up
  or was offline, or when it reports nothing; the label then says "via Hex". A number imported from Playnite counts as Hex's and is labelled as imported.
* A game without a number or a date shows neither, unless its launcher always tells (`COUNTS`, `KNOWS_PLAYED` in `ui/js/util.js`): "never played" would be a guess.
* The statistics screen, the history and the session list stay Hex's own play log: stores give totals, not days.

| Store | Where its number comes from |
|---|---|
| Steam | `localconfig.vdf`, with a sign-in `GetOwnedGames` |
| Epic | with a sign-in: one request for all games (`hex-accounts/src/playtimes.rs`) |
| GOG | GOG Galaxy's local database (`hex-sources/src/gog.rs`: `GameTimes`, `LastPlayedDates`); with a sign-in, games Galaxy has no time for |
| EA | with a sign-in (beta, tied to ea.com's front end) |
| itch.io, Hydra | their local databases |
| Heroic, Lutris | `store/timestamp.json`; `lutris --list-games --json`. Heroic's count of an Epic or GOG game is shown as that store's: Heroic reports it there |
| Prism Launcher, MultiMC | `instance.cfg` of the instance |
| Ubisoft | no time, only when it was last played: the date of the newest file in the launcher's `savegames\<account>\<id>` (`hex-sources/src/ubisoft.rs`) |
| Battle.net, Riot, Rockstar, Amazon, the other launchers of `more/` | nothing Hex can read with what it has: Hex's own time |
| Xbox | Hex's own time: the account has it, but Hex promises that the Xbox sign-in is used only for friends (`set.f.xboxNote`) |

GOG and EA answer per game: a sync asks for at most 40, games installed or played lately first, an answer is kept for a day (an hour for those), and the first
refusal ends it. The answers live in the accounts cache until sign-out; a failure keeps the last ones and never fails the sync.

## How games run

Off from the start; refused in a child's profile; Windows only (`FrameSource`, [platform.md](platform.md)). While it is off nothing is measured and no process is there.

* **Way.** `hex-app/src/frames.rs` hears of a running game (started by Hex or noticed), starts `hex-launcher --frames` (`hex-play`) and writes the process numbers of the game into its input, again when they change. The helper
  reads the events graphics programs send for diagnosis (event tracing session `HexLauncherFrames`, only a few event numbers, only these processes; the system core as well when nothing came for 10 s, for Vulkan and OpenGL). It looks four times a second whose window
  is in front. The end of its input ends it, so it never outlives Hex or the game; it then writes one line of JSON. The game is not opened, hooked or read. One game at a time.
* **After a crash.** The session has a fixed name: the next reading, and the start of Hex while the switch is on, end an old one. A helper that says nothing for 8 s is ended and its session with it.
* **Protection against cheating.** For Riot's games, for a game with Easy Anti-Cheat, BattlEye or EA AntiCheat in its folder, and as soon as such a program runs (`is_anticheat` in `prompts/who.rs`: also PunkBuster, GameGuard, XIGNCODE, nProtect, Ricochet), nothing is measured (`why: "guarded"`). What runs from the start of Windows on does not count here: Vanguard, FACEIT, the service of PunkBuster.
* **Numbers** (`hex-frames`; the constants with their reasons are in `lib.rs`). Counted: the game is in front, no gap of 1 s or more, without the first 30 s and 3 s after each return. Stutter: at least 1.5 times and 10 ms longer than the median of the
  last second, and at least 20 ms; less than 250 ms apart is one. `lost` = what those frames took longer than usual / counted time: below 0.1 % `smooth`, up to 1 % `sometimes`, above `often`; `slow` = no stutters but under 25 FPS. Fewer than three stutters are
  `smooth`, fewer than one a minute never `often`. `low` = 1000 / the 99th percentile of the frame time.
* **Long and still no stutter:** the five frames before or after are as long and at most 30 ms (a slower stretch); up to four frames together keep the beat (the queue in front of the screen took it); the game goes on at that length; more than five stutters in
  10 s with another pace after them, or a gap of loading right after them (a scene was loaded); it stands between frames the card draws. Two kinds of traces guard this: `tests/calm.rs` (games somebody calls smooth, and beside each rule one that does stutter)
  and `tests/made_up.rs` (the numbers). The idea of time lost and of frames judged by their own pace is Stuttometer's; no code of it is used.
* **Unknown** (`why`): under 5 counted minutes or 1,000 frames (`short`), mostly not in front (`away`), `noFrames`, `generated` (a program says so, or more than a fifth of the frames come in bursts of a long one and one to three very short ones), `onDemand`
  (a fifth of the time in frames of 100 ms and more, the others quick: a visual novel that draws when something changes), `lost` events, `noRight`, `guarded`, `failed`. Then no number is given. Frames that DLSS or FSR draw inside the game look like its own; the page says that they may be part of the number.
* **Cost** (`cargo run --release -p hex-play --example frames_cost`): the helper stays under 0.2 % of one core and at about 12 to 14 MB up to 1000 frames a second. Hex reads the list of programs (8 to 16 ms of work with 450 to 490 of them, 0.4 ms from Windows 11 24H2 on) every 5 s, after two minutes every 15 s.
* **The right.** Windows shows these events to administrators and to the group "Performance Log Users" (S-1-5-32-559), whose members' programs can all read them; it holds from the next sign-in on. Hex asks when the switch is turned on and the right is missing, in one
  sentence, Cancel first (`parts/framesrow.js`). A yes runs `hex-launcher --frames-access add <account>` elevated (Windows asks as well; same checks as the Vibepollo helper; only accounts of persons are taken). What Hex gave stands in `frames-access.json`, written before
  Windows is asked and taken out again after a no. Switching off offers to give it back (`remove`); a right that was there before is left alone. A right that disappears while the switch is on is asked for again with the next press. Uninstalling Hex does not take it back.
* **Kept:** the last time of each game in `<profile>/frames.json`, at most 5000; switching off deletes them. Not in backups or the sync: the numbers belong to this PC.
* **UI:** `parts/framesline.js` (line on the game's page, cards of the second screen), `parts/framesrow.js` (the switch, Settings > Screen and text).
* **By hand:** `hex-play` has an ignored test `a_real_game` that listens to the real system; its comment says how.

## The overlays of other programs

Settings, Hex over games: a switch for the Game Bar and one for Steam's overlay, for all games, each with its way back. Both untouched from the start, and Hex never changes them by itself; they do not depend on Hex's own overlay. The Game Bar goes at one press. Steam's asks first: purchases go with it, and Steam is started again.

* **Steam** (`hex-overlays/src/steam.rs`, `change.rs`): `EnableGameOverlay` in `UserLocalConfigStore/system` of `userdata/<account>/config/localconfig.vdf`, for every account on this PC; every other byte stays, a file that is not as expected is left alone. The key is known from other projects, not from Valve. Steam writes the file when it
  ends, so it is closed for this and started again as it was (`hex_accounts::steamswitch::while_closed`), never under a running game, and not when nothing has to change.
* **Game Bar** (`OverlaySurface::bar`): `AppCaptureEnabled`, `GameDVR_Enabled` and `UseNexusForGameBarEnabled` of the account. Win+G still opens it.
* **The others** (`others.rs`) say nowhere where their switch is kept, so Hex names those that run and changes nothing: Discord, NVIDIA App, AMD Software, EA app, Ubisoft Connect, GOG Galaxy, Battle.net. Epic's overlay is part of the games and has no switch.
* **Back.** What was there before, also "no such line", is in `<data>/overlays.json` before anything is written. Back puts only that back; what the person has changed in Steam or Windows since stays. A copy lies beside Steam's file (`.hex-bak`). When half of it fails, the first half is put back.
* **What is lost** is said before: purchases, invitations, chat and screenshots in Steam's games, on Windows perhaps a pad that works through Steam Input; recording with Game Bar. How much memory it saves was not measured, so no number is promised.
* **What Hex has in place of it:** friends, joining and inviting, chat, guides, discussions, trophies, the player's note, volume, a screenshot (`overlay/shot.rs`, Windows). What only a program inside of the game can show, it cannot: the payment and the invitation a game itself asks Steam's overlay for.
* **Steam's own overlay from Hex.** For these two it can stay on while the Game Bar goes. The last line behind "Beside the game" then opens it: Hex closes, and when the game is in front it presses Shift+Tab as a keyboard would (`SendInput`), nothing else is ever pressed. The line is there for a game of Steam, when its overlay is on for who is signed in and still opens with that key. Windows only.
* **The screenshot** is the picture Windows shows on that screen (`OverlaySurface::shoot`, GDI), taken 150 ms after the overlay has made itself empty, into the folder of the Game Bar with a name like its own, so the gallery knows the game. No question to the game's process. An HDR screen comes out as an ordinary picture. macOS would ask for a permission, so there is no button.
* **Steam beside games of others** (`overlay/rest.rs`, `rest` in `ingame.json`, off from the start): closed when a game of another launcher has started through Hex, opened again as it was when the last game is over. Not under a game of Steam or one that lies in its folders, not while it downloads, not when it runs Hex. If Hex ends before the game, Steam stays closed.
* **UI:** rows `bar`, `steam`, `byhand` and `rest` in `parts/ingamerow.js`, mock `mockoverlay.js` (with `&ingame`: `&ovlopen`, `&ovlnone`, `&ovlfail=<code>`).

## Hex over a running game

One overlay for all: friends of every platform, the voice call of Discord, trophies, volume, a browser, and the windows of Discord and Steam beside the game. Windows and macOS (`Capability::Overlay`); on from the start, and it opens only at a press. A choice made before stays.
Off: nothing starts and nothing is registered.

* **What it is not.** The overlays of Steam and Discord are drawn by their own code inside of the game, and neither offers a way to open, move or replace them from outside. Hex does not hook them and never touches a game: it asks the programs themselves and draws the answer in a window of its own. Their overlays stay as they are until a person switches them off (above).
* **Not tried yet:** a real gamepad over real games on Windows (`hex-play/examples/overlay_trial.rs`, by hand). The game hears the pad while the overlay is open, so the overlay says to pause it the first five times it opens (`opened` in `ingame.json`). How it is opened is said twice while a game starts (`tellHow` in `parts/ingamerow.js`).
* **VAC** leaves no file in the folder of a game. Steam's list of apps names it (`common/category/category_8`, `hex_platform::steam::has_vac`); an app that list does not know counts as guarded.
* **Discord** (`hex-discord`, `overlay/discord.rs`): the local connection of the Discord client (pipe `discord-ipc-N`, a socket elsewhere), scopes `rpc`, `rpc.voice.read` and `rpc.voice.write`. Discord gives these to an application only for its owner and up to 50 testers, so Hex comes with one application for all (`hex_discord::OURS`, a public number): one press in Settings, and Discord asks. It asks as well, once, when Discord is opened beside a game (`offer`): the window is there whatever comes of it, a no is final (`again` in `discord.json`), and an account Discord turns away is asked after 30 days. Whom Discord turns away there makes an application of their own and enters its number. There is no secret (PKCE) and no server of ours. The number is in `<data>/discord.json`, the key in the secret store of the system.
  `talk.rs` knows no pipe and no clock, `link.rs` moves the bytes. One connection beside a game that the overlay may lie over, none before and none after; who speaks is asked for only while the overlay is open. Discord undoes the microphone Hex has switched off when the connection ends, so it stays until the person has switched it on again. The helper gets the changed card alone (`Tell::Call`).
  The window of Discord cannot be read instead: on Windows Discord draws it itself (December 2026) and shows the system's accessibility interface not one element.
  Signing in was tried with a real Discord and Hex's application (macOS, December 2026, by the owner of the application). A real call over a real game, and what Discord answers an account that is no tester, are tested against a made-up Discord only.
* **Beside the game** (`cards.rs`, `Window`): the browser of Hex with a search, the guides or the community of the game; Steam's chat when Steam runs, Discord when it runs (during a call its card leads there instead). The real window of a program is opened by a fixed link and stands beside the game as the chat does.
* **The browser** (`overlay/web.rs`, `web.js`): one window of the system's web engine, label `beside-web`, with a profile of its own (`webview/beside-web`), apart from the sign-ins of the stores. It has no capability, so no page reaches a command of Hex. Only `https`; links to programs and downloads are refused, what wants a second window opens in the same one. A bar of Hex is put into every page (closed shadow root, words and places as JSON in front of the script): back, search or address, guides, community, to the game.
  The one thing a page can ask for is to close the window, by an address that is never loaded. Escape and the pad's Menu close it, B goes back and closes on the first page, the D-pad goes from link to link, the stick scrolls, Y is the address; with a pad in the hand the bar stays and names its buttons, and a field that is pressed brings a keyboard on the screen (A types, X deletes, Y space, Menu sends); while the window has the focus the pad is not Hex's (`pad_is_ours`). Guides and community are Steam's pages when Steam knows the game (`details::known_appid`, no network), else the guides are a search. The last page of each game is kept in memory and goes with the game.
  All achievements of the game (`steamcommunity.com/stats/<n>/achievements`, no sign-in) are the first line behind the trophies.
  Closed, or when the game is over, the window is destroyed and the engine's processes with it. In a test build `HEX_BROWSE=<game id>|<title>|<script>` opens it at the start and runs the script in the page.
* **On a Mac** (`surface_macos.rs`): a panel that is never active, above full screen and on every Space; Core Graphics and Core Text draw into memory, a layer for each sheet; hot keys through Carbon, which needs no permission. The window goes when the overlay closes, so that macOS shows the game directly again. No frame counter (Metal tells nobody) and no button in the middle (macOS keeps it); a window is opened but not placed. The helper is a program without a sign in the Dock and goes with Hex: alone it would keep macOS from opening Hex.
  Measured in memory on an M-series Mac at 3456 x 2234: 8 MB before it is first opened, 46 ms to the first picture, 10 ms after that, 4 to 6 ms a step, 40 MB while it is open. Two pools of its own empty what AppKit puts aside; without them each opening kept 12 MB. What the first picture has loaded (26 MB) stays until the process ends, so Hex puts a fresh helper in its place when the overlay has been closed for ten seconds (`frames.rs`, `UNUSED`). The real window over a game has not been measured.
* **`FOCUS`** stays off, and there is no setting for it: the game hears every key Hex does not take. On only when the second round over real games shows that they do not minimise or go silent, and get the keyboard back.
* **Way.** `frames.rs` starts the same helper for the overlay, for the numbers or for both, and never beside a protection against cheating, whatever is set. Where one cannot be ruled out (the folder of the game is not known or was not looked through to the end, the list of programs failed, FACEIT or the service of PunkBuster runs), the overlay stays closed too and only the numbers are read. It looks for one every 5 s, later every 15 s, and once more when the overlay is about to open. The helper gets lines of JSON besides the process numbers (`hex-play/src/wire.rs`): `setup` (settings and
  every word it shows), `page` (cards and buttons) and `answer` (what became of a join or an invitation), and says what was chosen. It knows no texts, no launcher and no account number of a friend. Each choice runs through the same function as the command of the page, and through `family::may`.
* **The page** (`overlay/cards.rs`, pure): friends, the call, beside the game, trophies, the note, today: the first four that have something to say; buttons Hex, screenshot, captures, volume, quit. A child gets trophies, the time left and no friends, call, chat or numbers.
  Nothing waits for the network: `ingame.rs` takes what is on the disk. Friends are those of `friends.rs`, by its rules (a status counts for 20 minutes, names and links of a person, the one consent to invitations); beside a game nobody asks for them, so an overlay that opens does, if the last answer is older than two minutes, and gets a second page. A profile that waits for its PIN gets no page, and locking it closes the overlay. It is made at the start, when the buttons of the pad go down (`soon`, half a second before it opens) and when it opens; a key that calls with a page older than 20 s waits up to 60 ms for a new one. At most 40 friends, long names cut: a line the helper cannot read ends it.
* **A friend** (first 40, whoever plays the same first): *join* (Steam, the same game, invitations switched on: `social_join`), *invite* (`social_session` for the link; the words go to the clipboard and, on Windows, with Ctrl+V into the line of this friend's chat if *write* is pressed within a minute and that chat has the keyboard; sending it stays with the person) and *write* (the launcher's own chat). Nothing of it happens without a press; an answer that takes longer than 12 s is "no answer".
* **The chat beside the game** (`overlay/chatwin.rs`): the store's own window is found by its program and by what changed since the press, put on the right side of the game's screen (`ClientWindows::place_beside`), and put back when the person returns to the game or closes it; then the game gets the
  keyboard again. The first place is known in memory only. Typing there needs a keyboard: the pad is no mouse while a game runs, and the list says so. The buttons that open the overlay lead back to the game from any window Hex has put beside it (`Said::Away`, `chatwin::home`); in front of another program they do nothing.
* **The helper.** `menu.rs` (what a press does), `paint.rs` (plates and words in the measures of `ui/css/base.css`, cut into sheets: shade, clock, cards, buttons, panel, hints, counter), `beside.rs` (when), `guard.rs`. Only what is seen has pixels, only a sheet that differs is drawn and handed over; the counter looks once a second.
  Closed, there is no window and nothing that draws, and nobody wakes up until the hot key, a line from Hex or a new device does (`Keys::wait`, its bell). A pad that is plugged in is asked ten times a second, and frames are taken four times a second while they are measured. It opens over the game in front, never over exclusive full
  screen (`covered`: the log says that it was called there), and closes when the game is left or its screen changes. When the thread that draws stands still for four seconds while it is open, the helper ends itself: Windows then takes its window and gives the keys back.
* **On Windows, measured** over a full-screen window of our own at 3840 x 2160: 3 MB before it is first opened, 17 to 23 MB open, 6 MB five seconds after it was closed; 47 ms of processor for opening once, none while it is closed or stands still.
* **The window** (`hex-platform/src/surface.rs`, `windows/surface.rs`): topmost, passes every click on, never activated (with `FOCUS`: by Hex alone), DirectComposition; drawn by Direct2D into memory and handed over by a software device. Keys are the system's hot keys: Ctrl+Shift+H (the same on a Mac, where the texts say ⌃⇧H), and arrows, Enter, Escape and Shift+Tab while it is open; a held Enter or Escape counts once. Shift+Tab only closes it: Hex gives way to Steam's overlay, which sees the same press.
* **Press:** View and Menu held for half a second, or the middle button (`hex-platform/src/padcall.rs`).
* **Kept:** `<data>/ingame.json`, for every profile of this PC: a grown-up sets it for a child too. Not in backups or the sync.
* **A protected game** (`guarded`: Riot's, or files of such a protection in every copy on this PC, or a folder that could not be looked through) has no row while the overlay is off, and while it is on one that says why it stays closed.
* **UI:** `parts/ingamerow.js` (page of Settings, which then also holds the switch "Watch how smoothly games run"; row in the menu of a game's page), mock `mockingame.js` (`&ingame`, `&ingameon`, `&guarded`, with `&frames` the counter).
* **What it costs while it is off:** nothing is asked, read or registered. Direct2D, Direct3D, DirectComposition and DirectWrite are loaded when something is drawn for the first time (`/DELAYLOAD` in `hex-app/build.rs`; as ordinary imports they cost every start of Hex and of the helper 3 to 4 ms and 1.4 MB). New pads are announced by the system only to a session that wants to sleep (`PadSession::wake_by`).
* **Without a window:** `cargo run --release -p hex-play --example overlay_shots -- <folder> [picture of a game]` draws every state into PNG files; `-- cost <width> <height>` opens, steps and closes in memory (`surface::rehearsal`) and says memory, times and how often it woke up. The swap chains and the compositor of a real window are not in these numbers.


## Names and pictures of the user
`hex-store/src/useredits.rs`, commands in `hex-app/src/artedit.rs`, screen "Name and pictures" (`views/artedit.js`, overlay `artedit`, route `#library/<tab>/<n>&artedit`; mock `mockedit.js`, flags `edited`, `edfail=<code>`, `edcancel`).

* **Storage**: `userEdits` in `library.json`: `{ [gameId]: { title?, cover?, hero?, logo?, icon?, n } }`, a picture is `{ file, width, height, sha? }` with a bare file name in `useart/` of the data folder. Nothing is written to a launcher's files, and a rescan never touches the edits: they are laid over the games when the library is read.
* **Tile and copies**: an edit belongs to the tile and is kept on every copy, so another chosen copy, or a copy that leaves, changes nothing. A new copy with the same store title inherits it. Split: both halves keep the look, later edits are separate. Join: the game the join was started from decides, what it lacks comes from the other; undoing the join gives each its own back.
* **The store title still decides** which copies are one game and every lookup (Steam art, HowLongToBeat, PCGamingWiki, friends). The user's name is for show, sort, search and rules (the order by name and its letter jump leave out a leading `The`, `A`, `An`: `js/titlekey.js`); search and rules match the original too. A custom game has no store title, its name is the user's.
* **Pictures**: PNG, JPEG, `.ico` or `.icns` (its PNG entries) by content, on every system, 40 MB and 16,384 px a side at most, no network paths; decoded, turned by EXIF, scaled and written anew. 1 GiB for all of them. A file goes when no edit and no kept automatic backup names it any more (`backup::sweep_pictures`). Errors: `network, too-big, not-image, too-small, io, full, none, offline`.
* **Backup and sync**: a backup carries all of it (`looks`). So does sync; a picture is known by `sha` (SHA-256 of its file), which older records get at the first run.
* Backgrounds chosen by older versions (`media.json`, `backdrops/`) move here at the first start.

## Game saves (backup and restore)

Engine: `hex-store::saves` (no Tauri, all tests on temp folders). App side: `hex-app/src/saves.rs`. Screen: `ui/js/views/saves.js`, opened from Manage game; mock route `#page/<i>&saves` with `&savesnone`, `&saveslarge`, `&savesrun`, `&savesfail`.

| Command | Args | Returns |
|---|---|---|
| `saves_info` | `id` | `SavesInfo { places, expected, registry, byStore, backups, autoOwn: bool or null, autoAll, keep, cloud: { name, sure } or null, running, lastError, busy: "backup" / "restore" / null, interrupted, travel: { own: bool or null, all, no, error, maxBytes, maxFiles } or null }` |
| `saves_backup` | `id, allowLarge` | `{ status: "done" / "unchanged" / "large", bytes, files }`; on `large` ask, then call again with `allowLarge` |
| `saves_restore` | `id, backup` | bool: true when the current saves were kept as a safety backup, false when there were none |
| `saves_delete` | `id, backup` | - |
| `saves_set` | `id?, auto?, autoAll?, keep?, travel?, travelAll?`; `auto` and `travel` are the answer of one game: `"all"` (as for all games), `"yes"` or `"no"` | - |
| `saves_settings` | - | `{ autoAll, keep, travelAll: bool or null }` (null: the library is not synced) |
| `saves_ready` | `id` | before Play: `{ state: "go" / "ask" / "wait", label, why, cards: [{ here, label, at, secs, bytes }], token }`; puts newer saves of another PC in place when that is safe |
| `saves_choose` | `id, token, second` | bool; false: the question is an old one, call `saves_ready` again |
| `saves_skip` | `id` | start without what is not here yet |
| `saves_place` | `id, key, what: "open" / "exclude" / "include" / "remove"` | - |
| `saves_open_backups` | `id` | - |
| `saves_pick_folder` | `id, title, own` | bool, false when cancelled |

Errors are codes the UI words (`sv.e.*`): `broad path network link empty locked full large toobig changed damaged running unfinished io`. Event `saves-changed { id }`: a backup or restore ended, also an automatic one. `Pcgw.saveRows: [{ os, path }]` holds the save paths of the PCGamingWiki page the app already caches.

Where the folders come from (`saves.rs` `gather`), each place once and only when it exists: the wiki's rows that speak about this copy (`row_fits`); then what the store itself names (`saves/named.rs`); then Steam's cloud folder; then the user's own.
- GOG: `clientId` of `goggame-<id>.info` (`hex_sources::gog::info`) and Galaxy's own configuration at `remote-config.gog.com`, which GOG does not document. Asked only where the wiki is asked, answers in `store-cache/gog-saves-<client id>.json`: 30 days, "not known" one day, a network error nothing.
- Epic: `CloudSaveFolder` and `CloudSaveFolder_MAC` of the catalogue the library is read with (`Accounts::epic_saves`); entries of an older build are renewed 200 a sync.
- A store's text counts only when it begins with a known variable and names a folder below it; no other variable, `..`, `:` or wildcard. Then `resolve` and `Guard` as for the wiki.
- A store's folder that holds one of the wiki or the user, or lies in one, is left out: theirs stays as exact, and as switched off, as it is.
- `cloud`: the store's "yes" counts more than the wiki. GOG's "no" counts only where the wiki names no cloud, because GOG says "no" for a number it does not know as well. The same for carrying saves to another PC.
- Xbox: `Packages\<family>\SystemAppData\wgs` or `xgs` is Xbox's own save store. Neither it nor a folder around it is ever a place, whoever names it; `byStore` says so, and only its existence is looked at.

Storage: `<default data root>/save-backups/<game>/<unix ms>-<manual|auto|safety|before|choice|incoming>/{manifest.json,data/}`, `config.json` and `journal/` next to it; shared by all profiles. The number of backups kept is counted per kind, so automatic ones never push out manual ones.

Rules that must stay true:
- A backup only reads the originals. It is written under a temporary name, checked by SHA-256, then renamed.
- A restore checks the backup, makes a safety backup, stages the files next to the saves, checks again that nothing changed and the game is not running, writes the journal, then swaps by rename. A failure is undone at once, a crash on the next start; files written since the crash are never overwritten.
- Paths go through `Guard`: absolute, no `..`, no network paths, no links out of the folder, never a drive root, home, Documents, AppData or another shared folder as a whole.
- "Running" is decided from the process list, Hex's own launches and Steam's `RunningAppID`; no process is ever opened. While a restore runs, Play is refused.
- Registry saves are not copied, and the screen says so.
- Going on on another PC: `hex-store::saves::travel` and `hex-app/src/saves/travel.rs`, rules in [SYNC.md](SYNC.md#game-saves). Files are replaced only when Play is pressed (`ui/js/savesgate.js`, or `play_asked` for a start from elsewhere), always
  through the same restore. The folder is reached only through `Shelf`; with a password its `Cover` is the key (`saves/sealed.rs`). Mock: `#page/<i>&saves&syncon`, and `&play=<id>` with `&svask`, `&svwait`, `&svtook`, `&svaway`.

## Family: PINs and child profiles

`hex-app/src/family/` (`mod.rs` rules and commands, `gate.rs` what may be asked, `pin.rs`, `clock.rs`), UI `js/family.js`, `parts/pinpad.js`, `parts/familyrows.js`,
`views/kidgames.js`. Its place is Settings > Who is playing; one game can also be allowed from "Manage game" > "More..." (`allowForChild`); without a PIN and without a child profile nothing of it is seen or runs.

* **What it is.** It keeps people out of the screen, not out of the files, and the page says so. Whoever can delete files of this Windows / macOS / Linux user can undo it.
* **PIN.** 4 to 6 digits, argon2id with a random salt per PIN, in `pins.json`. After 5 wrong tries there is a wait (30 s, then longer, at most 15 minutes) which a restart does not
  shorten. A child's own PIN ends that count too, but only until 40 wrong tries have come together; then every wrong try waits until an adult's PIN is given. A damaged file keeps the lock. The reset is deleting `pins.json` while Hex is closed: nothing else is lost, the rules of the children stay, and Settings > Who is playing says
  for a while that somebody did it.
* **Where the PIN is asked**: at the start of Hex and on the way into the profile (`enter`), for hidden games (`hidden`), or both. Hidden games then are missing everywhere until their
  tab is opened, and are put away again on Home. Closing the window to the tray locks again; while a game runs, with the end of the game.
* **The gate.** `family::gated` stands in front of `generate_handler!`. While locked only `LOCKED` answers, in a child's profile also `CHILD` with the game it names. A command in none
  of the lists is refused, and `every_command_was_decided_about_once` fails until it is put into one: **a new command needs a line in `gate.rs`**, and in `CHILD_MAY` of
  `ui/mockfamily.js` when a child may use it.
* **The view.** `hex_store::View` narrows the `Store` itself, so lists, search, statistics, suggestions, the assistant and the phone cannot name another game. Questions about running
  programs use `every_copy`; sync and backup write the whole library. A new list in `hex-store` has to go through `shown_ids` / `in_view`.
* **Every start** ends in `play_impl`, which asks `family::may_start`; `--play=<id>` waits for the PIN and then goes the same way. Playing from another PC is closed to a child. The assistant (MCP) answers nothing in a locked or a child's profile, add-ons are not loaded, the phone is
  not started in a child's profile (but see "Ask a parent") and shows no games while locked, and the background work of accounts, shop, friends, sync, downloads and folders does not begin for a child.
* **Rules** (`family.json`, base folder): `{games[], minutes?, until?, freeMinutes?, freeUntil?, freeDays}` per child (the free ones: absent = as on other days, 0 = no limit; `freeDays` bit 0 is Monday, default Saturday and Sunday); `games` holds every copy of a chosen tile. Changing them needs the PIN of an adult's profile; it
  opens the page for ten minutes or until Settings is closed. The last PIN of an adult cannot be removed while a child profile exists. A child cannot change its own rules, nor be
  switched to another profile without a PIN of its own.
* **Time** (`family-time.json`): only while a game runs that Hex started or noticed, by the monotonic clock. The day never goes back, so a clock set back gives nothing; a clock set forward uses
  up the next day. Another time zone is followed from the next day on. One note 10 minutes and one 1 minute before the end through the usual notifications (kind `time`).
  **Hex never closes or touches the game**; it only starts no new one. A parent gives 15 or 30 minutes with the PIN.
  Which weekday it is comes from the same ledger; until six in the morning the evening of the day before counts. When the ledger is ahead of the clock, or Hex was ended in the middle
  of a game (`playing` still set in the file), the child's page says so to a parent. Nothing is charged for it: Hex cannot know how long the game went on. A grant with the PIN starts the days anew by the clock.
* **What the time limit can and cannot do.** Hex starts no game after the time is up. A game started elsewhere it cannot stop: it counts the time, tells the child once that the time is up, and tells the parent on the child's page when that was and how many minutes (`lateAt`, `late`).
  It never closes a game. It does not see programs that are not in its library, games it is in doubt about, or anything while Hex is not running or another profile is open. Whoever needs a real lock uses the family settings of the system beside it.
* **"Ask a parent"** (`family/ask.rs`, `phoneask.rs`): one question at a time, five minutes, one answer. It opens the phone page of a grown-up profile for that question only
  ([phone.md](phone.md), "A child's question"); without such a phone the PIN is asked. An allowed game joins with every copy (`Store::whole_game`); the child is not told its title.
* **Age ratings** (`family/ages.rs`, on the page "Games for ..."). They help a parent to choose and decide nothing: "Up to 12" marks tiles, the parent saves them after a look at the number, and a rating
  that comes later marks nothing. `may_start` does not know them. Source: the `ratings` block of Steam's public `appdetails` answer, from `store-cache` in any language and of any age; what is missing is asked for by the open page,
  one app after another, at least 1.5 s apart, never beside `warm_genres` or a running game, and only while the parent's ten minutes last (`is_parent`, which does not prolong them). The app is the one an id names (`steam:`, or inside
  a Hydra or CrossOver id, of any copy); a title is not enough, another game of the same name has another age. The files of the other stores that Hex reads carry no board's age: those games say "no rating".
  Order: the board of the store region, PEGI, ESRB, USK, GRAC, then the age Steam works out from the publisher's answers (`rating_generated`), which is called "Steam" and never by the name of a board. A category that only advises to be with the child ("PG") or an unknown word is no rating.
* **Naming a board.** Read on 24 December 2026; this is what the pages say, not legal advice. [PEGI](https://pegi.info/page/terms-use): its trademarks and logos need its consent, and rating a product with them needs a signatory of its code.
  [ESRB](https://www.esrb.org/terms-of-use/): "any use of such marks" without written permission is prohibited, and it counts the letters E, E 10+, T, M, AO and RP among them; no robots on its site. [USK](https://usk.de/en/home/age-classification-for-games-and-apps/graphic-templates/):
  logo and age symbols are registered trademarks, to be used only for the rated version. None of the three says anything about naming a rating in plain words; the terms of the other boards were not looked up.
  So Hex shows no logo, symbol, colour or letter of a board, only a number ("13+") and once on the page the board's name as the source, claims no tie to it, asks none of their sites, and rates nothing itself.
* **Backup and sync.** Sync never runs in a child's profile (`sync::takes_part`), so its sessions stay in it. No hash and no rule is in a backup, a sync file or a sign-in transfer. A backup only says that the profile was protected (`familyLock`: `pin` / `child`) and the
  restore page says that the lock has to be set anew. A restore never touches a lock that is there.
* **A backup of a profile with a PIN.** The folder `backups` is shared by all profiles, so `backup::read_named`, the only way to what is in a file, asks `family::may_open_backup` before the
  preview and before the restore, also in that profile itself. A backup names its profile twice: `profile` is the name, for people; `profileTag` is a random number from `profiles.json`, made with the
  first backup, which ties it to that profile on this PC (every PC has a "default"). A child's backup opens with its own PIN or a parent's. The PIN holds for ten minutes for backups of that profile, or until Hex is locked.
  No tag, an unknown one, a deleted profile or no PIN there (also after a reset): nobody is asked, as nobody may lose data over it. Backups made before the tag existed are therefore open.
  It guards the screen, not the file: a backup is plain text, its checksum finds damage and proves nothing, and whoever edits the file can take the tag out.
* **Commands**: `family_state`, `family_unlock {pin}`, `family_lock`, `family_hidden {open, pin?}`, `family_pin_set {profile, pin?, next?}`, `family_pin_asks {enter, hidden, pin?}`,
  `family_parent {pin}`, `family_parent_end`, `family_child_new {name}`, `family_child_set {profile, rules}`, `family_child_end {profile}`, `family_week {profile, tzOffsetMin}` -> `{minutes, games, more}` (seven days, from the sessions of the child's own library; the names of the four most played),
  `family_more {minutes, profile?, pin?}`, `family_ask {game?, lang}` (true: a phone was asked), `family_ask_end`, `family_allow {game, pin?}`, `family_ages {ids, lang, fetch}` -> `{board, steps, ages: {id: {age, by?} or null}}` (null: no rating; no entry: not known yet; `fetch`: Steam is asked about the first id); `phone_answers {id, on}` in a grown-up profile. Errors: `family:<wrong:s|wait:s|pin|none|last|digits|broken|locked|child|game|day|evening|hidden>`. Events: `family-lock` (start over),
  `family-changed`, `family-answer {a}` (`15`, `30`, `game`, `no`, null = nobody).

## Mods of a game

Reading: `hex-store::mods` (no Tauri, no network, writes nothing; fixtures for every format in `mods/tests.rs`). Where the programs are: `hex-platform::modtools`. App side: `hex-app/src/mods.rs`.
Screen: `ui/js/views/mods.js`, opened from its row in Manage game, which is there only when something was found or the chosen setup is gone. Mock route `#home/<i>&mods[=<what>]` (`mockmods.js`).

| Command | Args | Returns |
|---|---|---|
| `mods_info` | `id` | `{ waiting, groups: [{ id, kind, name, detail?, mods: [{ name, version?, off, item? }], on, total, bytes?, always, manager, folder }], ways: [{ id, mods, name, detail? }], chosen, gone, warning }`; `waiting`: a game runs, nothing was read |
| `mods_names` | `id` | `{ [Workshop item]: name or null }` from the cache (14 days) or Steam; `null`: Steam does not show the item |
| `mods_choose` | `id, way` | - ; `way` is an id of `ways`, "" the plain start |
| `mods_open` | `id, group, what: "manager" / "folder" / "workshop", item?` | - |
| `mods_seen` | `id, key` | - ; the warning is not said again |

| found | read from | started with |
|---|---|---|
| Steam Workshop | `steamapps/workshop/appworkshop_<app>.acf`, `content/<app>/` | always loaded by the game |
| Mod Organizer 2 | `ModOrganizer.ini` (global and portable instances), `profiles/*/modlist.txt` | `ModOrganizer.exe -i <instance> -p <profile> run -e <title>` |
| Vortex | `vortex.deployment*.json` in the game's folder, `__vortex_staging_folder` | no documented way; what it deployed loads by itself |
| r2modman, Thunderstore Mod Manager | `profiles/<name>/mods.yml` | Doorstop arguments that point at the profile; Windows, once the manager has put Doorstop into the game's folder |
| Prism Launcher, MultiMC | `instance.cfg`, `mmc-pack.json`, `mods/` | `--launch <instance>`, while the Minecraft tile starts that launcher |
| BepInEx | `BepInEx/plugins`, `doorstop_config.ini` | loaded by itself; Doorstop argument for one start without it (or with it, when its settings switch it off) |
| SMAPI | `Mods/**/manifest.json` | `StardewModdingAPI.exe`; elsewhere its installer replaces the start script, so always |
| REDmod | `mods/*/info.json` | `-modded` |
| UE4SS, `~mods` folders of Unreal games, loaders of the official Minecraft launcher | their folders | always loaded |

Rules that must stay true:
- No file of a game, a manager or a loader is changed, and no single mod is switched. A way is only another program, another file of the game or arguments.
- The choice is `mods` in `launch-options.json`. It belongs to this PC: a backup leaves it out, and restoring one keeps what is here. At the start the way is looked up again; if it is gone, the game does not start and the UI offers the page, because saves made with mods can be damaged without them.
- The page sends names of groups and ways, never a path or a command.
- A warning is a fact from local files: an anti-cheat's own files beside a loader, or a loader older than `LastUpdated` of the game's manifest. `mods-seen.json` keeps what was read; a later update of the game is said again.
- All files are untrusted: sizes, counts and depth have limits (`mods/files.rs`), names lose control characters, the walk follows no link, network shares are never opened, and the reading stops when a game starts.
- Mods outside of the game's folder (Workshop, staging folder, profiles) are part of its size in Disk space (`modsBytes`).

## State, exit and security rules (audit 2026-12-12)

* **Exit.** Every way the process ends (tray Quit, `--close`, main window closed without tray, profile switch, updater, `RunEvent::Exit`) goes through
  `sysmod::shutdown_cleanup`: `LaunchService::shutdown_and_wait(2 s)` stops the trackers (a running game is recorded as a session and `Stopped` is emitted),
  then the display is restored and the pad released. It runs once; a second caller waits for the first. The updater passes it as `on_before_exit`. New `play`
  calls are refused once shutdown began. Closing the launcher while a game runs restores the display anyway (a log line says so).
* **Idle screen** (`ui/js/parts/idle.js` watches, `ui/js/parts/idlescreen.js` shows and loads on first use; `Settings.idleScreen`, off by default). One timer compares the time of the last input;
  `idleInput()` sees every key, pointer and pad press before `input.js` and takes the one that wakes. `busy()` is the list of what it must not cover (a running game, downloads, first start, a text
  field, a question, a playing video, a window without focus), checked before it starts and on every state change; the battery is asked at the start and every five minutes. It holds no wake lock and plays no video, so the system's
  own screen-off comes as usual. Design time: `#home/2&idle`.
* **No network** (`hex-app/src/online.rs`, `ui/js/offline.js`; `state.offline`). `SystemStatus::watch_network` calls when the routes change (Windows `NotifyRouteChange2`, Linux a netlink socket, macOS the notice
  `com.apple.system.config.network_change`), then `SystemStatus::network` is asked: offline is only a computer without any way out, by its own routing table; nothing is sent. A network without internet, or a system that cannot
  tell, is not offline. Offline there is a sign beside the clock, `suggest_games` leaves out what is not installed and what is known to be online only (`offline` in its answer: the picks that should work), the page of such a game
  says so, and everything can still be started. When the network is back, the pauses after failed requests end, the background loops that ran without it are due at once, and `onNetworkBack(fn)` lets a screen that
  misses something ask again, without moving the focus. `HEX_OFFLINE` (selftest builds) shows it. Design time: `&offline`, with `&nonet` the store has saved data, `&netback=<ms>`.
* **System menu** (`hex-app/src/couch.rs`, `ui/js/parts/couch.js`; F10, right stick click, the clock). `couch_status() -> { audio: {volume, muted, outputs: [{id, name, current}]} | null,
  battery: {percent, charging} | null, network: {kind: wifi|wired|other|offline, internet} | null, pads: [{name, percent, level, charging}], power: {sleep, restart, shutdown}, later: {available, action, at} }`;
  what is null, false or empty is not drawn. `couch_volume({volume?, muted?})`, `couch_output({id}) -> audio`, `couch_power({action: sleep|restart|shutdown, withGame})`.
  The UI asks first (Cancel has the focus, a held key or a press within 0.7 s never answers); the backend refuses while a game runs unless `withGame` is set, and a second
  request within 5 s. Restart and shut down never force programs to close and then leave through `sysmod::quit`. `HEX_DRY_RUN` replaces sound and power with `hex_platform::couch::DryRun`
  and keeps the autostart entry in memory.
* **Updates.** `updater.rs` tells the page its state (`update-changed`: `null` or `{phase: ask|download|wait|install|refused|failed, version, current, notes, progress: 0..1|null, error}`),
  `ui/js/parts/update.js` draws it and answers. A page that does not take the question within 8 s gets the system's own box. While the Windows installer works in passive mode, its window
  is invisible and `hex-setup-view.exe` (hex-setup without a payload, inside the NSIS file) shows the same picture in the place of the window (`update.at` in the profile's folder, written when the window closes). The page shows four stills of that picture
  (`ui/media/update-0..3.webp`): the download lights three of the five pieces, the installer the other two, and the bar counts the same way.
  **News:** a release section of `CHANGELOG.md` starts with the same few points twice, under `### In short` and `### Коротко` (at most 6 of 90 characters, the same number in both).
  `tools/release-notes.mjs <version>` checks that and prints the section; the release workflow and `tools/release.ps1` stop without it. The card shows the block in the language of the user;
  where it is missing, only the version and a button to the page of the release.
  **When something goes wrong:** the installer checks the room first and renames the old program (`hex-launcher.<tick>.old`) until the new one is written, so another user of the computer may go on
  using it. On a failure `.onInstFailed` puts it back and starts it; after success Tauri's template starts the new one. Nothing else starts Hex. NSIS waits for its button after a failure and its window
  is invisible, so the picture presses it (`crates/hex-setup/src/follow.rs`), leaves when the installer is gone, and ends itself when its own frames stop for 5 s. Without the picture the NSIS window shows itself; when the picture is ended by force during the copying and NSIS then has to stop,
  a second copy of the same program without a window (`hex-setup-keep.exe`, `follow::Keep`) presses the button.
  `update.json` in the profile's folder keeps version, notes and place for the next start, which reads it once. Hex 0.4.9 and older left no such file: whoever comes from them gets the same card once, with the news from `CHANGELOG.md` in the program and one line about the keys (`version.txt` beside it notes that it was told; a new user gets the file at the first start and no card). The question appears only while the main window is visible and not minimised and no game runs (otherwise retried every 10 minutes);
  the notification centre always gets the new version first, and opening that note asks again. A refused permission or a failure leaves the old version running and says so; the check goes on in 6 hours.
* **Settings are a patch.** `set_settings` takes a JSON object with only the changed fields (`commands::merge_settings`; unknown keys ignored, `null` clears
  optional fields, `disabledSources`/`onboarded` aliases accepted). The UI sends the view fields from `persistView` and the changed field from `patchSettings`;
  only the newest reply is applied. Autostart is written to the system only when the patch contains it.
* **Forward compatibility.** `Settings`, `UserState` and the top level of `library.json` keep keys they do not know (`extra`, `#[serde(flatten)]`) and write them
  back. `SCHEMA_VERSION` stays 1 (a bump would make older builds refuse the files). Per-game scan fields (`ScannedGame`) are not covered yet.
* **Threads and locks.** `heximg://` is an asynchronous scheme handler on the blocking pool; its allow-list is `Store::image_index()`, an `RwLock`ed snapshot
  rebuilt on library changes (no store mutex, hash lookup). Store-touching commands are `#[tauri::command(async)]` (not on the UI thread). `persist::write_json_atomic`
  copies the `.bak` at most every 30 s per file (first replacement per run and a missing `.bak` always).
* **Clocks.** `hex_core::age_secs(now, then)` treats a timestamp more than 5 minutes in the future as infinitely old (caches refresh, back-offs end).
* **Pad watcher.** A new pad opens big-screen mode only with the option on, not while a launcher-started game runs, not within 30 s after a resume from sleep and
  not over a foreign fullscreen window.
* **Single instance.** `--close` finds the running instance by the single-instance mutex `<identifier>-sim`, not by a window title (an Explorer folder called
  "Hex Launcher" matched). `diag::init` runs inside `setup`, i.e. only in the primary instance. A second start with no main window ends the process.
* **Full screen on a chosen display** (`fullscreen.rs`, setting `fullScreenOn`): Hex moves its own window (`set_fullscreen_on_monitor`) and changes no display. `DisplayControl::places` names the displays, their place says which one the
  window system means. A window that is full screen already stays where it is until the choice changes; a display that is away is said nothing about. The launch screen follows the window.
* **Everything on the display of Hex** (`samescreen.rs`, setting `sameScreen`, on; Windows). With two displays or more a game and the windows of stores open where Hex is. A window that opened elsewhere is moved over with
  `ClientWindows::bring_to` (a plain `SetWindowPos` that is not waited for): a store's when it came up after Hex asked that store for something or when Hex brings it forward, a pre-launcher's when it is lifted, the game's at most three
  times in its first ten seconds, so that nobody fights with a user who drags it away. Not for a game with a display of its own, not while somebody streams from this PC, never a window in exclusive full screen (a display chosen for that game is for it), and a store's window that
  was open before stays where the user keeps it. Windows of Hex's own (sign-in, browser) are centred on the same display. No display is
  changed: with the one of Hex as the main one for the time of a game, the other went black for three seconds (tried with two virtual displays).
* **Screen edges** (setting `screenEdges`; `js/scale.js`, `css/edges.css`, page `views/edges.js`): `--edge` makes one unit smaller and insets `#app`; grounds and pictures go on to the glass. New full-screen layers belong into the lists of `css/edges.css`.
* **Ways through the settings** (`js/ways.js`): which page hangs below which, where moved pages and rows stand now (old links keep arriving), and `wayTo(page)`, the only place a way is put into words. A page or a row that moves gets its old name there; `tests/js/settingsways.test.mjs` opens every old way.
* **Settings by name** (`js/settingsindex.js`): label and condition of every settings row; the pages and the search read them from there. What else people type for a row, a screen or an action stands in one table, `js/searchwords.js` (loaded with the search); the screens, tabs and game actions the search opens are in `js/searchplaces.js`. A result opens the place, it never acts. How a typed text is understood is `js/searchfind.js`: the word and its other forms (`js/searchstem.js`), words that mean the same, the other keyboard layout, names written by ear, slips; then the words are weighed, and words nobody knows count as the name of a game, so that nothing unrelated is shown. What a language says everywhere is one file per language, `js/searchlang/*.js`, loaded for the current one only; `node tools/search-words.mjs de` lists what is still empty. The queries are a test table, `tests/js/searchwords.test.mjs`; the lists in `tests/js/wishes` measure it with wishes written before they were tried (`tests/js/searchwishes.test.mjs`).
* **Screen and sound of a game** (`display.rs`, `sysmod.rs`; page `views/gamescreen.js`). `LaunchSink::before_start` runs on the thread of the start, before the command: `Controller::begin` compares
  what the game wants with what is, writes `display-restore.json` (`{games, changes: [{what: main|mode|hdr|sound|plan, from, to, was?}], at}`), then changes. Only for a game whose end is seen (`LaunchService::can_follow`).
  `Stopped`, a failed start, the exit and the next start put things back (`settle`), each only if it still is what we set: a change by the user stays. What cannot be put back now (display away, stream open)
  stays in the record and is tried again after 5 s, 10 s ... 1 min (from 5 s again when the PC wakes up), for 30 days. A second game runs with the first one's settings while that one runs, then gets its own
  (`hand_over`). A game whose processes are gone is given back at once when another one starts (`before_game`), not when its end is told some seconds later. A shutdown that fails sets the running games again
  (`display_again`). A game that outlived a crash of Hex is found again (`seen_running`) and keeps its screen. A mode has to be seen once (`try_mode`, 15 s) and is used only on the display it was seen on (`modeOn`). With `HEX_DRY_RUN` all of it works on `hex_platform::fakepc`.
  Under Wayland the program that changes one display has to say where the others stand: `hex_platform::screens` works that out for Plasma (`kscreen.rs`) and GNOME (`mutter.rs`). Its snapshot is `was`, with the
  exact rate, the scale and the places, and only what the desktop offers then is set from it. Plasma saves what is set (`DisplayControl::lasting`), so there a display that is away is waited for, and after a crash
  of Hex the next start puts it back; GNOME is asked for a temporary change, which a new sign-in ends.
* **Steam Web API key.** Lives in the account vault under `steam-web-api-key`; `extras.json` has only the switches. An older plain-text key is migrated at start
  and removed from `extras.json` and its `.bak`.
* **Vibepollo entry and elevation.** `apps.json` of Sunshine/Apollo/Vibepollo sits in an admin-owned folder, but the entry we add points at `hex-launcher.exe`,
  which is in a folder the user can write to. If the host started entries elevated or as SYSTEM, anything that replaced our exe would run with those rights.
  So the entry is explicitly unelevated (`"elevated": false` on the app and on its prep command; asserted in a test) and the help text must not suggest
  changing that. Only the file write itself may ask for UAC (`--vibepollo add|remove|games` re-run through `runas` when `apps.json` is not writable): that helper edits
  `apps.json` and nothing else. Users who run the host as a service with "Run as administrator" forced for all apps should install Hex Launcher to
  `Program Files` (admin-writable only) before adding the entry.

## Library backup and sync

`hex-app/src/backup.rs` (commands, sections, transaction), `hex-store`: `libdata` (what of `library.json` is the user's and how it merges), `sealed` (checksum), `undo` (all or nothing).
Game saves are another feature; the two are named apart in the UI.

- One file, `<data>/backups/hex-backup-<UTC time>.json`; `hex-backup-auto-*` are the ones Hex makes before a restore (last 10 kept). It covers the active profile.
- Shape: `{ app, version, createdAt, format: 2, minFormat, profile, profileTag?, auto, library, settings, shop, display, launch, looks, folders, sha256 }`. `sha256` is the last member and covers every byte before it.
  Format 1 (up to 0.4.9: settings, shop, display, no checksum) is still read. A reader refuses `minFormat` above its own and ignores sections and keys it does not know.
- **How a new area joins**, by where its data is:
  - a field of `UserState`: nothing to do, it travels and syncs by itself, unless its value is a path or its name looks like a secret. Free text of the user
    that may begin like a path is `libdata::OWN_WORDS` (the note); a field that belongs to the whole tile is listed in `libsync::of_tile`;
  - a field of `Settings` (Home rows, pins, text size, contrast): nothing to do. Settings are per profile and so is a backup;
  - a new key of `library.json`: one line in `libdata::KEYS` with the rule that merges it;
  - a file of its own: one `Section` in `backup::SECTIONS` (`part` = the switch it belongs to, `file` = what is put back when a restore fails, `reload` = drop what is in memory);
  - pictures the user chose: keep them in a folder of the profile, carry them by file name with `pack_picture` and check them again on the way in (see `looks` and `Store::restore_edits`). Never store the path in a field that travels.
    A restore leaves the old picture file in place, because the automatic backup only names it; `sweep_pictures` removes it once no automatic backup does.

  Then add the area to the test `everything_reaches_a_new_pc_and_survives_a_reopen`.
- Never joins: what is going on right now (`open-sessions.json`, the download queue and journal, pending save backups) and what is true for one PC only (paths, sizes on disk, store choices, caches, `cover-checks.json`).
  Paths are dropped on the way out and on the way in (`libdata::drop_paths`). Two kinds are carried on purpose and checked here: the file of a game added by hand (not there = not installed) and remembered folders of games (not there = left out).
- Copy rules merge per game: a choice made here stays the newest. A smart collection whose name is taken gets a number. Names and pictures of games (`looks`): a field set here stays when adding; at most 30 MB of pictures in a backup the user makes, large PNGs as JPEG; the preview says how many are missing.
- Order at start: `backup::recover_at_start`, `Store::open`, `OpenSessions::recover`. A cut-off restore is undone first, then the interrupted session is counted on the right library.
- Every write of the library goes through `Store::write_library` or `mark_dirty`: both move `change_count`, which sync watches. A way around them would leave changes unsent. `replace_library` and `reload` drop `schemaVersion` from the unknown keys, as opening must when it is written separately.
- Never in it: accounts, tokens, API keys, add-ons and their settings, the MCP config, the Steam profile id, wallpapers, caches. Fields and launch arguments that look like secrets are dropped even if a later version puts them in one of the parts.
- Restore: preview (changes nothing), safety backup, copies of the files into `<profile>/restore-undo`, apply, remove the copies. A failed step puts them back; after a crash `recover_at_start` does, before the store is opened. That a change is over is written down (`done`, by the id of the record) before its record is deleted, so an undeletable record never brings old files back. If putting back fails, Hex tells it and does not open the data; what a recovery replaced stays in `restore-replaced/` (the last three), and `get_data_notices` says so (`undone`, `undoLost`).
- "Add" keeps what is here and fills in what is missing. Play time: a session is known by its start, so nothing counts twice; the total never falls below either side. "Make it like the backup" sets every key the file knows. Settings are always replaced, one by one, without autostart, wallpaper and the wizard flag.

| Command | Args | Returns |
|---|---|---|
| `backup_create` | none | file name |
| `backup_list` | none | `{name, at, size, auto, shared}[]`, newest first |
| `backup_preview` | `name, pin?` | what is inside, `merge` and `replace` effects (`own`: the own games that are new or would start something else, each with program and arguments, shown before the restore button); rejects with `tooBig`, `damaged`, `notOurs`, `newer`, `unreadable`, `family:pin:<profile>` (give its PIN) and the other refusals of a PIN |
| `backup_restore` | `name, parts: ("library"\|"settings"\|"wishlist"\|"options")[], replace, pin?` | `{settings, safety}`; rejects with the same codes, `safety` or `failed`: then nothing was changed |
| `backup_open_folder` | none | opens the folder; an error when it could not |

### Sync between PCs

Off by default, no server. `hex-store/src/libsync.rs` has the merge rules as pure functions (and a simulation of three PCs), `hex-app/src/sync.rs` the files and the timing.

- The folders on offer come from `platform::get().clouds()`, the cloud of the system first (iCloud Drive on a Mac, OneDrive on Windows; Linux has none of its own). Hex signs in nowhere: the cloud's own program moves the files.
- What travels and what stays, for every kind of data: [SYNC.md](SYNC.md). A new one gets its line there.
- With a password all files are sealed: `synckey.rs` has the key, the file format and the lock file, `synclock.rs` the states and the switch, [SYNC.md](SYNC.md#the-password-of-the-folder) the attack table. The paths below are the ones without a password.
- `<chosen folder>/Hex Launcher/Sync/<device id>.json`, one sealed file per PC with the full merged state. A PC writes only its own file, reads all `*.json`, and never deletes one. Damaged, half-copied or locked files
  are left out until the next run; conflicted copies merge without effect,
  also those in a doubled folder (`Hex Launcher 2`). A file that is still in the cloud (cloud-only on Windows, dataless or an `.icloud` stub on a Mac) is requested, counted as `away` and never read as empty. `syncfolder.rs` reads on a
  thread of its own with a time limit: a hanging drive holds up nothing.
- With `sync_backups` on, backups are copied to `<chosen folder>/Hex Launcher/Backups` (each PC a weekly one, its last five kept). `backup_list` shows them with `shared: true`. Copies of game saves do not go there.
- Names are compared in NFC, because a Mac may hand them out decomposed.
- `<profile>/sync.json` is this PC's config (`enabled, folder, device, ...`), `<profile>/library-sync.json` the replica: the merged state plus what the library looked like after the last run.
  A difference from that is an edit of the user. `syncRev` in `library.json` tells whether the library belongs to the replica; an older or reset library only gets filled, it deletes nothing.
- Values are registers `[ms, device, value]`, the last change wins and is always stamped after the value it replaces; deletions are kept as `null`. Play time = union of sessions + the larger time without sessions.
- In the merged state (`Doc`): `games` (`UserState`, unknown fields too; nothing that looks like a path or a secret) and `spaces`, keyed lists: `col`, `smart`, `custom`, `art` (`libsync.rs`); `names`, `split`, `first`, `join`, `look` (from `library.json`) and
  `set`, `pins`, `rows`, `wish`, `wishOff`, `wishSet` (from other files, `syncmore::More`; read and written by `hex-app/src/syncrest.rs`). **New data is a new space, never a new field of `Doc` or `GameDoc`**: an older Hex carries spaces it does not know and drops fields.
- A space this PC has not told about yet (it joins, or was just updated) is written after the others were read, with the lowest stamp: it fills gaps and overrules nothing. Settings nobody chose are not told at all.
- Ids with one title are one tile for the merge, over all PCs (`syncmore::kin`); `elsewhere` in `library.json` has the titles of ids only other PCs have, so their sessions count for the tile here.
- Order of a run: settings and wishlist, then the replica, then the library. A crash in between repeats, it loses nothing. A settings or wishlist file that was missing or damaged at the start is only filled (`settings_doubtful`, `Wishlist::doubtful`).
- Pictures the user gave to games: `<chosen folder>/Hex Launcher/Pictures/<sha256>.jpg|png`, written once by whoever has them. Taken in only with the right checksum and after decoding; until then the game keeps its look. One that no file names is deleted after 30 days, and only when every file could be read.
- A game added by hand elsewhere has the folder `<other-pc>` (`custom::AWAY`): not installed until the user picks its file. Removing such an entry stays local; a file of this PC is never dropped because of another.
- Runs 8 s after the start, within 40 s of a change here or in the folder, every five minutes, on exit (2 s at most), never while a game runs. While nobody looks at Hex the folder is not asked: only changes made here go out (within a minute), else one run an hour, and one look at the folder as soon as Hex is looked at again. A safety backup is made when it is turned on and at most daily before foreign changes.

| Command | Args | Returns |
|---|---|---|
| `sync_status` | none | `{enabled, folder, running, lastOk, error, devices: {label, at, here}[], waiting, away, newer, suggestions, backups, turnOn, noCloud, protected, askAgain, open}` |
| `sync_choose` | `path` (one of `suggestions`) or null for the system dialog, `title`, `own` | the status; turns sync on |
| `sync_enable` | `on` | the status |
| `sync_now` | none | the status |
| `sync_backups` | `on` | the status; keeps backups in the folder too |
| `sync_protect` | `password` | the status; sets or changes the password of the folder. After `askPassword` / `passwordChanged` it starts the folder anew |
| `sync_unlock` | `password` | the status; rejects with `wrongPassword` |
| `sync_unprotect` | none | the status; takes the password off, after `passwordGone` it goes along with the PC that did |

Errors: `noFolder`, `noWrite`, `safety`, `inHex`, `otherProfile`, `full` (the disk of this PC), `failed`; about the password `askPassword`, `passwordChanged`, `passwordGone`, `lockWait`, `wrongPassword`, `weakPassword`, `notYet`. Events: `sync-changed` (no payload): a run started or ended; `sync-password` (once per start): the password is needed; `settings-changed` (`Settings`): a run brought settings of another PC.

## Interface sounds

`ui/js/sounds.js`, imported by `haptics.js` only while `uiSounds` is on: the same events the pad feels, plus keys, clicks and new notes. The tones are made with WebAudio. Silent while a game runs, without focus, in the tray and in the idle pictures; a step sooner than 170 ms
after the last one makes no sound; the audio device is given back after 4 s. `node tools/sounds.mjs` renders them without playing and fails when one is too loud, too long or clicks.

## Playing from another PC

Code: `hex-app/src/stream/` (`mod.rs` what is offered and the start, `wake.rs` Wake-on-LAN, `host.rs` single games on the host's list), `hex-platform/src/moonlight.rs` (`StreamClient`),
`hex-app/src/vibepollo.rs` (the "Hex Launcher" entry), `ui/js/stream.js` (which PC for which game), `ui/js/parts/streamplay.js` (the wait and the start), `ui/js/parts/streamrows.js` (Settings).
There is no streaming protocol and no pairing of our own: Moonlight does both.

- **Moonlight's settings are read, never written**: per paired PC the id, name, network card address, addresses and list of apps. The file also holds its private key; the reader takes named values only and that is not one of them.
  Start: `moonlight stream <id of the PC> <app>`, no shell; an app whose name would read as an option is not offered. The process ends with the session, so it is what the launch service watches.
- **What is offered**: an app with the game's name → the game; else, when the PC says it has the game, its "Hex Launcher" or "Desktop"; when it says nothing, those only for a game that is not here. A synced PC without Moonlight: Steam games,
  through the game's page in Steam, where the user presses Stream (Steam documents no link that starts a stream from a chosen PC).
- **What the other PC has** comes from its sync file: `"pc": {"v": 1, "installed": [ids]}`, written only with `stream_tell` on. Ids only; an id that looks like a path is left out. `Store::listable_installed` decides what may be named outside of this PC (never a hidden game), for this list and for the host's; a further rule belongs there; another `v` is ignored; older versions of Hex skip the key.
- **Waking**: Moonlight's port is tried first; a magic packet goes out only from a home-network address, to its broadcast address, every 10 s for two minutes at most, until the user stops it. The address is the one Moonlight learnt or the one typed (`stream.json`).
- **Play time is counted once**, by the PC the game runs on when Hex is there; that reaches this one through sync. This PC counts only a game started by its own name on a host without Hex. Trophies, saves and the display mode of this PC are left alone in every case.
- **GeForce NOW** (`stream/cloud.rs`, `hex-platform/src/geforcenow.rs`) is one more target when its app is installed. NVIDIA documents no way to start it at a game from outside, so Hex opens the shortcut the user made in that app (found by the game's
  name) and otherwise the app only, and says which. No row for an installed game without a shortcut. Its catalogue is not known here: "will it run here" says "may have it". Nothing is followed and no time is counted.
- **Single games on the host's list** start `hex-launcher.exe --big-screen --play=<id>`; only entries with Hex's own mark are changed or removed.

| Command | Args | Returns |
|---|---|---|
| `stream_view` | none | `{client, pcs: {id, name, paired, hex, desktop, games, known, has, steam, wake, mac}[], sync, tell, others}` (`games`: offered by name, `has`: installed there, `known`: it says so); `cloud`: null without the GeForce NOW app, else `{games: ids with a shortcut, shortcuts: a new one would be found}` |
| `cloud_start` | `id` | true: GeForce NOW starts at the game, through the user's shortcut; false: only the app opened; errors `noCloud`, `gone` |
| `bluetooth_open` (`couch.rs`) | none | null; opens the system's Bluetooth page |
| `autostart_open` (`setup.rs`) | none | null; opens System Settings > Login Items (macOS) |
| `stream_start` | `pc`, `how` = `game`, `hex`, `desktop`, `steam`, `id?` | null; errors `gone`, `noMoonlight`, `notPaired`, `failed` |
| `stream_open` | none | null; opens Moonlight |
| `stream_site` | none | null; opens Moonlight's site in the browser |
| `stream_reach` | `pc` | `up`, `asleep` (can be woken) or `silent` |
| `stream_wake` / `stream_wake_stop` | `pc` / none | `up`, `late` or `stopped` / null |
| `stream_set_mac` | `pc`, `mac` (empty: forget it) | the view; error `badMac` |
| `stream_tell` | `on` | null |
| `stream_host_games` | `ids` (the whole list) | `{status, elevated}`; errors `tooMany`, `declined`, `failed` |

## Add-ons

See [addons.md](addons.md) (developer guide, API reference, permission model, signatures, update file and catalogue formats). Code: crate `hex-addons` (manifest, permissions, the `AddonHost::call` gate, storage, package checks `package.rs`, signatures `sign.rs`, the files read from the web `registry.rs`, the stop list `stops.rs`, translations in the check `texts.rs`, updates `updates.rs`, packing `author.rs`; pure and tested, the web comes in as a function), `crates/hex-app/src/addons.rs` (Tauri commands, the `hexaddon://` protocol that serves the sandbox frame, fetch, launch), `ui/js/addons.js` (sandbox frames, timeouts, content), `ui/addon-runtime/frame.js` (the frame / worker relay). Samples: `examples/addons/`.

What an add-on may open is decided in `links.rs` (a page: a list of allowed forms, written again from the known parts; a store's start link only for the add-on that replaces it) and `programs.rs` (`launch.exe`: path rules by the shape of the path, the same on every system); `addons_launch` resolves the real file, asks the platform whether it can be started (`gamefiles::startable`), rejects with `needs_confirm:<command>` until this exact command was confirmed, and starts it through the platform's launcher. `src/sync.rs` and `tests/js/addonsdk.test.mjs` keep the guide, the types and the schema in step with the code; `tests/js/addonruntime.test.mjs` runs every sample in the real sandbox script.

Commands: `addons_list`, `addons_install(path, older, otherAuthor)` (rejects with `ask:older:<id>:<version>` or `ask:other_author:<id>` until the user said yes), `addons_pick(folder, title, filter, own) -> string|null` (a `.hexaddon` file or a folder; `own`: Hex's own list, for a controller), `addons_remove`, `addons_set_enabled`, `addons_set_permission`, `addons_grant_all`, `addons_entry`, `addons_call(id, method, params)`, `addons_sanitize(id, kind, value)`, `addons_launch`, `addons_set_setting`, `addons_themes`, `addons_active_theme`, `addons_set_theme`, `addons_strike`, `addons_open_folder`. Updates and the catalogue (`src/addons_updates.rs`, UI `ui/js/addonupdates.js`): `addons_updates -> {on, catalog, ready, trials}`, `addons_look(pressed) -> {asked, problems, stopped}`, `addons_set_looks(on)`, `addons_update(id, seen, grant)` (`seen`: the new permissions the user was shown; others reject with `ask:permissions`), `addons_update_result(id, started)` (the first start decides whether the version before comes back), `addons_catalog(pressed)`, `addons_catalog_open(id)`, `addons_catalog_install(id, older, otherAuthor)`; the author's key: `addons_dev_key`, `addons_dev_key_create`. On disk: `addons/.updates/` (checked packages that wait), `.prev-<id>/` (the version before, until the new one has started); in `state.json` per add-on the author's key. API 2 (`src/addons_dev.rs`): `addons_broken`, `addons_event(name, data)`, `addons_store_answer(id, store, kind, value)`, `addons_drives`, `addons_tasks_due`, `addons_warnings -> {kind: "restored"|"reset"|"notSaved"|"otherAuthor"|"stopped", message}[]`, `addons_sanitize_rich(id, kind, value)`, `addons_wallpaper_apply(addon, id) -> path`, folders an add-on may start programs from: `addons_add_exe_root(id, path)`, `addons_remove_exe_root(id, path)`. Replacing an integration: `addons_providers`, `addons_set_override(builtin, addon, acknowledged)`, `addons_clear_override(builtin)`, `addons_route(builtin, cap) -> {source: "builtin"|"addon", addon}`, `addons_provider_failed(builtin, reason) -> bool`, `addons_provider_ok(builtin)`, `addons_provider_sanitize(addon, builtin, cap, value)`. And for developer mode `addons_dev_get`, `addons_dev_set(on)`, `addons_dev_link(path)`, `addons_dev_create(path, name)`, `addons_dev_reload(id)`, `addons_dev_poll`, `addons_dev_check(target)`, `addons_dev_pack(id) -> {folder, signed}`, `addons_dev_log(id, after)`, `addons_dev_log_clear(id)`, `addons_dev_note(id, level, text)`. UI: `ui/js/addonstores.js` (stores and their downloads, `state.addonDownloads` in the shape of `DownloadItem`), `addonevents.js`, `addondev.js`. All mirrored in `ui/mockaddons.js`.

## Security hardening (audit 2026-12-12, `docs/archive/2026-12-12-security-audit.md`)

* **heximg** answers only the webview labelled `main` (sign-in and Xbox windows get 403), names only the launcher's own origin in `Access-Control-Allow-Origin`, sets `nosniff`, and refuses UNC paths
  (`hex_store::is_unc`). Pictures are decoded with limits (16384 px a side, 512 MiB; `hex_store::images::Limited`).
* **The downloaded WebView2** needs read and execute for `S-1-15-2-1` and `S-1-15-2-2` on its folder (`hex_platform::folderrights`): looked at before every start with it, given when missing, one line in the log. Where they were missing and the window is still refused, the sandboxed ways come once more before the last one.
* **WebView2 without the Chromium sandbox** is a per-run fallback only: `webview-mode.txt` never records it (an old `|1` is ignored), SmartScreen protection stays on,
  `Environment.sandboxOff` makes Settings show a notice.
* **Launching**: a URI must use a launcher or web scheme (`launch::scheme_allowed`). `add_custom_game` / `update_custom_game` accept only paths the user chose through
  `pick_game_file` or a drop (one-time grants in `customgames.rs`); UNC paths and interpreters (cmd, powershell, mshta, ...) are refused. A shortcut with arguments is
  shown (`preview_custom_game`) and added only after a confirmation; a dropped one waits in `custom-drop.confirm`.
* **Navigation**: the main window may only navigate to its own pages (`nav_allowed` in `main.rs`). CSP has `object-src 'none'; base-uri 'none'; form-action 'none'` and `frame-src` limited to `hexaddon` and `https://www.youtube-nocookie.com` (sandboxed trailer iframe); `connect-src` adds only the three Steam video hosts (DASH segments), `media-src` adds `blob:` (MSE).
* **Per-window command ACL (not done)**: every command is allowed for the `main` window through `capabilities/default.json`; remote sign-in windows cannot call commands in Tauri 2.13
  (they are remote origins and have no capability). A `tauri_build` app manifest listing the more than 400 commands would add a second list to keep in sync with `main.rs`; it was left out on purpose.
* **Elevated helper** (`--vibepollo add|remove|games <list>`; the list is checked again on the other side: ids of a fixed alphabet, 40 at most): first call is `SetDefaultDllDirectories(System32)`; in a release build it runs only from `Program Files` or `%LOCALAPPDATA%\Hex Launcher`.
  Installs are per-machine (Program Files, not user-writable) since 0.4.6; the `%LOCALAPPDATA%` location is still accepted for copies installed before that. Adding the entry through the host's local API is not done.
* **Windows programs** (`rundll32`, `powershell`, `explorer`, `expand`, `icacls`, `whoami`) are started by absolute path (`hex_store::sysdir`). The WebView2 bootstrapper must have the exact Microsoft subject.
* **Test switches** (`HEX_ROUTE`, `HEX_DRY_RUN`, `HEX_NO_UPDATE`, `HEX_ADDONS_REGISTRY`, `HEX_ADDONS_REGISTRY_KEY`, `HEX_WINDOW`, `HEX_OFFSCREEN`, ...) work only in debug and `local.hex.selftest*` builds (`devenv.rs`).
* `ui_log` caps `kind` (16 chars), strips control characters and has a 256 KiB budget per run; the sign-in nonce comes from `getrandom`.
* The `--mcp` companion runs first in `main`, before `diag::init` and the single-instance plugin.

## Third-party launchers (Minecraft and other families)

A game family played through many launchers is ONE library game. Types in `hex-core/src/thirdparty.rs` (`LauncherGroup`, `GroupLauncher`),
detection in `hex-sources/src/thirdparty/`, `Source::Thirdparty` (wire `thirdparty`, game id `thirdparty:<group id>`, e.g. `thirdparty:minecraft`).

* **Data-driven.** `defs.rs` is a table: `GROUPS` -> `GroupDef { id, name, launchers }` -> `LauncherDef { id, name, windows, linux, macos }`, each OS a
  list of `Rule`s (`Exe` path template, `Glob`, Windows `Uninstall` entry / Store `Appx` package, Linux `Flatpak` / `Desktop` entry, macOS `Bundle`).
  Adding a launcher or a whole family (another game with many launchers) is adding rows; the engine, the IPC and the UI do not change.
  Loose files (a `TLauncher*.jar` in Downloads) count only when the launcher's own data folder exists (`proof`); installers (`*install*`, `*setup*`)
  never match. A `.jar` starts through Java (`JAVA_HOME`, the runtime Minecraft's launcher unpacked, system JVM folders, `PATH`); no Java: not listed.
* **Offline and read-only.** Files, the Windows uninstall list and Store package list, `.desktop` files, Flatpak folders, app bundles. Nothing is run,
  downloaded or sent. All access goes through the `Probe` trait, so the tests use a fake PC per OS (`thirdparty/tests.rs`).
* **Detected for Minecraft:** official launcher (Windows `Program Files (x86)\Minecraft Launcher`, uninstall entry, Microsoft Store / Xbox package
  `Microsoft.4297127D64EC6`; Linux `/opt/minecraft-launcher`, `.desktop`, Flatpak `com.mojang.Minecraft`; macOS `Minecraft.app`), TLauncher, Prism
  Launcher, MultiMC, PolyMC, ATLauncher, GDLauncher, CurseForge, Modrinth App, SKLauncher, Lunar Client, Badlion Client, Feather Client,
  LabyMod Launcher, Technic Launcher, FTB App.
* **Library tile.** `ThirdPartySource` scans one game per found group. Playing it starts the launcher picked last (`<data>/thirdparty-choice.json`,
  `{ "minecraft": "prism" }`), else the first found. With several launchers and no pick the UI opens a picker (`pickThirdParty`, also "Choose launcher"
  in the game's "..." menu); picking starts the game and is remembered. The tile has no icon of its own: art comes from the usual by-title pipeline
  or the "Game pictures" screen, otherwise the placeholder with the title.
* **Commands:** `third_party_groups` (-> `LauncherGroup[]`: `id`, `name`, `launchers[{id,name,needsJava}]`, `current`, `chosen`), `third_party_open(group, launcher)`
  (Settings list: no session, nothing remembered), `third_party_play(group, launcher)` (remember + start with session tracking). Mock: `mock.js`,
  `&mock=thirdparty` inside the real app (`&tp=one` / `&tp=none` for one launcher / nothing found).
* **UI.** Settings > Launchers and accounts: a family (Minecraft) is a row like a store, hidden when nothing is found; its page (`store-minecraft`) lists the launchers, each launchable;
  rows are keyed `tpl-<launcher>`; works with keyboard and gamepad like the rest of the list.

## Games of emulators

`hex-sources/src/emulators/`: one source (`Source::Emulators`) for RetroArch playlists (`.lpl`), Dolphin, PCSX2, DuckStation, PPSSPP, RPCS3, Cemu, the Ryujinx family and
ES-DE / EmulationStation `gamelist.xml` (with the folders EmuDeck sets up). Every game carries its console's name (`Game.system`), shown where others show the launcher.

* **What is read:** the lists of an emulator and the game folders set in it, nothing else. Games, BIOS files and cores are never searched for, named, linked or fetched. Every file
  is untrusted: sizes, depth and counts are capped, a broken file gives no games, network-share paths are refused, at most 20 000 games are taken.
* **One tile per game:** discs, regions and versions of one game on one console are one tile; titles lose the tags of a dump (`title.rs`). The id is `emulators:<system>.<slug>`,
  made from the file name, so a corrected title keeps favourites and play time. These tiles never fold with PC games of the same title (`group::own_tile`).
* **Start:** the emulator with its own arguments and the path as one argument, no shell; Flatpak and `.app` included. A game whose list has no core chosen in RetroArch is not shown,
  only counted. `exe_hint` holds the emulator's process names joined with `|` (`launch.rs`, `Matcher.names`). The log gets the number of arguments, never the path.
* **Portable copies:** the screen "Folder of games" also looks for emulators (`added.rs`: by file name, 3 folders deep, no links, nothing is run). A ticked one is written to
  `gamefolders.json` (`folders[].emulators`), where the adapter reads it at every scan. Forgetting the folder takes its games out; notes and times stay under their ids. A backup carries
  the folder, not the emulator: the next look offers it again.
* **A drive that is away:** `ScannedGame.files` and `.runner` say what a game needs. `Store::apply_scan` keeps a game that left the scan as not installed while the drive of one of them
  is not connected; with the drive present it is gone. The play button says so, looks again when pressed and then starts the game.
  Every other store: next section.
* **Size:** `diskuse::measure_files` sums the files, what a `.cue`, `.gdi` or `.m3u` names in its own folder, or the game's folder. The quiet worker keeps them in `disk-sizes.json`
  (`emulated`, by id). In Storage games of 100 MB and more get rows (300 at most), the others one line. Hex deletes none: disc files can be shared by several lists.
* **Pictures:** the emulator's own covers first, then RetroArch's of the same game under another name (`retroarch::covers`); a later release on Steam counts as the same game (`pick_console`); the lookup by title (same switches as elsewhere) only for games without one, played ones first, 60 per pass.
* **Left out on purpose:** launch arguments, and what belongs to the PC game of that title: save copies, requirements, Steam's trophies, reviews, updates (`details.rs`, `resolve_appid`).
* **Command:** `emulators_info` -> `{ names:string[], waiting:number }`. **UI:** the page `store-emulators` in Settings > Launchers and accounts (a switch, RetroAchievements), hidden when there is no emulator; the row `system`
  in the library filter (also a rule of smart collections), only when such games exist. Mock: `&emus`, `&emuwait`, `&emuaway`, `&fsemu`, `&lfp=<console>`.

## Games on a drive that is not connected

A game of any store or an own game stays installed (`Game.away`), keeps its place, time and collections, and offers neither "Install" nor "Uninstall".

* **Is the drive there:** `hex-platform/src/drives.rs` (`is_away`, `there`). The root is asked once per scan on its own thread, with a limit (3 s for a share, 12 s for a
  disk that has to spin up); nothing below a root without an answer is touched. A folder that is missing on a drive that is there means what it always did: not installed.
* **Adapters** report what the store's record names with `ScannedGame.away` instead of dropping it (`util::kept`). Where only the folder is known (Steam's library list, EA,
  Wargaming, Prism) they report `util::unseen`: a placeholder for every game the library knew there.
* **Away or removed** (`hex-store/src/away.rs`): the store's record no longer names the game: it is gone. The record is on the missing drive too: the last known state holds, for
  180 days from the first day the drive was missed; then the game counts as not installed. The user's data stays in both cases. Nothing is written to a store's files.
* **Back again:** a new drive is seen by `wake.rs` as before; a share is no new drive to the system, so `wake.rs` asks for it every 30 s while games wait for one.
* **UI:** `isAway` / `isReady` in `state.js`. Play looks again first, then says which game needs its drive. `play_impl` refuses too (phone, assistants). Mock: `&drvaway`.
