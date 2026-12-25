# System features: notifications, window, data, look, profiles, display

Backend: `crates/hex-app/src/{sysmod,notify,display,profiles}.rs` (the OS calls are in `hex-platform`), wishlist backup in `crates/hex-shop/src/backup.rs`.
UI: `ui/js/system.js`, `ui/js/theme.js`, `ui/css/theme.css`, settings pages in `ui/js/views/settings.js`, mocks in `ui/mocksys.js`.

## Notification centre
- Kinds: `price` (wishlist target reached), `free` (new free game), `found` (a scan found new games; never for the first scan or a launcher that was just added), `folder` (a new game in a folder of yours), `release` (a wished game is out), `update`, `done` (a download is ready to play), `stayed` (the PC did not go to sleep or off after the downloads, and why), `time` (a child's minutes), `data` (a damaged file was put right), `signin` (a store's session has ended).
- `signin` is told once, by the sync that finds out, never at the start for a store that is known to wait already. It never comes as a system notification, no in-app toast over a running game, and leaves the list by itself after the next good sync, sign-in or sign-out. No connection is no reason for it.
- `<profile>\notifications.json`, last 100. Facts are stored (game title, price text, count), the sentence is built by the UI (`noteText`), so it follows the UI language.
- A price note may repeat after a day (the shop re-arms targets), `done` and `data` whenever it happens again; everything else is told once.
- In-app: a quiet toast on arrival, a bell in the top bar only while something is unread, the list is the page "Notifications" (Enter opens the thing it is about, marks it read).
- System notification: off by default (store setting `notifyToast`, switch on that page), shown only when the window is not in front. On Windows it has Hex's own name and icon (the app id of the Start menu shortcut), and a click opens what the note is about while Hex runs, except over a game or in a locked profile. Switched off for Hex in Windows' settings means nothing is shown. A copy without the shortcut (portable, development) uses PowerShell's app id with the text passed in environment variables, and a click does nothing; macOS and Linux: see `docs/platform.md`.

## Window behaviour
- `tray`: close hides the window to a tray icon (Open / Quit). If the icon cannot be created the window does not hide.
- `startMinimized`: no window at start (tray on) or a minimised one.
- `bigScreen`: always start full screen, as the big screen. Not applied in design-time capture modes (`HEX_ROUTE`, `HEX_WINDOW`).
- "Exit Hex Launcher" (in the menu, and in the question "Leave Hex?" when Back would only hide Hex in the tray) really quits (`quit_app`); the display is given back first.

## Data
- Cache sizes: "store cache" = `shop\*` except `wishlist.json*`, plus `store-cache\`; "picture cache" = the art files the library points to inside `covers\` (Playnite-imported covers are not touched). Clearing art makes the art passes run again.
- Diagnostics: `<base>\backups\hex-diagnostics-<time>.txt` (versions, counts, settings, account states, last 300 log lines; titles, folders, names and keys are replaced).
- Backup: `<base>\backups\hex-backup-<time>.json` = everything the user made in Hex, for the active profile. The page Backups lists the files (no file dialog: works with a gamepad). What is in one and how it comes back: ARCHITECTURE.md, "Library backup and sync".

## Look
- `theme` (dark / graphite / black) and `accent` (white default; silver, grey: no colours, white/grey only) are attributes on `<html>`; the accent only colours the focus ring, switches, tab underline and the focused menu row.
- Wallpaper: an image inside `<profile>\wallpapers` (picked from a menu, folder opened from it). With a wallpaper set it replaces the game backgrounds everywhere except the game page.

## Profiles
- `<base>\profiles.json`; the default profile is the data root itself (no migration), others in `<base>\profiles\<id>`. Switching restarts the app.
- Per profile: library state, collections, wishlist, accounts, settings, notifications, display choices, art. Shared: WebView2 profile, optional components, logs, backups, window position.
- Sign-ins are per profile too: the stored keys and the browser data of the sign-in windows (`webview\accounts\<store>` in the profile's folder).

## Screen and sound of a game
- Row "Screen and sound" in "Manage game" with one page behind it: display, resolution and refresh rate, HDR, sound output, power plan. Off by default; only what the PC has is shown.
- Set right before the start command, given back when the game ends; the rules are in ARCHITECTURE.md, "Screen and sound of a game". Main display and mode are set for the moment only (`CDS_FULLSCREEN`, `SetDisplayConfig` without saving), so a restart of the PC undoes them by itself. HDR, sound output and power plan are kept by Windows and undone from `<base>\display-restore.json`.
- HDR uses the HDR calls of Windows 11 24H2 where they exist (they tell HDR from wide colour), else the older "advanced colour" ones.
