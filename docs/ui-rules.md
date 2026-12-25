# UI rules

The owner's rules for every screen. The e2e checks (`docs/testing.md`) enforce some of them; the rest is on the reviewer.

## Calm

- One primary row of controls per screen at most. Filters live in one sheet opened by one control (Select/View on the gamepad); the screen shows only a short summary of active filters ("Action · under 500 ₽ · ×") with one way to reset.
- Secondary actions go into the existing "…" menu, not into new buttons. Keep that menu to about five short items; longer lists become a calm full screen with sections (like "Manage game"), never submenus.
- Data-heavy extras (PCGamingWiki, stats, price history, similar games) go on a second screen reached by "down", like the game details screen.
- Empty, loading and error states have one clear action. A whole page that is empty, was not read or still loads looks the same everywhere: `emptyState()` or, in place of a list, `emptyPage()` (`js/parts/empty.js`): a title, at most one line that says what to do, one button with the focus, in the middle. A second button only where both really help.

## Look

- A console home screen: the focused game's art full-bleed and bright, soft dark gradients only at the edges.
- White and grey only: accents are white, surfaces are white or black at low opacity. No coloured glows, gradient accents, chip rows or emoji (inline SVG glyphs). Trophy metals are the one exception (muted, `css/trophies.css`).
- Current fonts, radii and focus rings. Every size is `calc(N * var(--u))` with `--u = min(100vw/2560, 100vh/1440)`, so every window size shows the same picture. Text has its own unit, see "Larger text and higher contrast".
- Readable from a sofa: nothing meaningful under 28u.
- Art always fills its tile (crop around the logo or the most detailed part). No blurred side bars or letterboxing inside tiles; the only exception is a wide header in a portrait tile.
- Nothing may be cut by a scroll or overflow container: every `overflow: hidden/auto` area keeps inner padding of at least the focus ring plus the focus scale.

## The grid

One place and one size for one role, in units of the 2560x1440 canvas. The variables are at the top of `css/base.css`; a screen uses them and has no numbers of its own.

| Role | Place and size |
|---|---|
| Side margin | 230 (`--side`): title, tabs, rows, first tile; back button at 110 |
| Top line | middle at 85 (`--head-mid`): back, title, buttons at the right, top bar; second line of a title (`.st-sub`) from 123; the parent's name above a deeper title (`.st-over`) is a note that ends where the title begins |
| Tabs, list | tabs from 176, a list from 190, the tiles of the menu from 250 |
| Title | `--fs-title` 60, weight 400; the name of a game `--fs-name` 64; the one question of a whole screen `--fs-big` 80 |
| Heading | `--fs-head` 48/600: a dialog, an empty page, a number that counts |
| Row, section | `--fs-row` 38: name of a row 500, name of a section 600, main button |
| Control | `--fs-ctl` 34: buttons 600, values 400, rows of menus, panels and half-width lists |
| Text, note | `--fs-text` 30 to read, `--fs-note` 28 for a second line; the name of a group of rows is a note in capitals |
| White | names #fff, on pictures `--text-soft`, values `--text-dim`, notes `--text-quiet` |
| Heights | row 104 at least (`--h-row`), button 84 (`--h-btn`), main button and what stands beside it 94, round button 96 |
| Corners | small picture 20 (`--r-pic`), row, card and field 26 (`--r-plate`), dialog and menu 36 (`--r-box`), a pill half its height |
| Side panel | 960 wide (`--w-panel`), title on the top line |

The right edge of a row says what it does (`js/parts/rows.js`), and the values before a sign end at one line; a value without a sign ends at the outer edge, under the signs and switches:

| Row | Right edge | In code |
|---|---|---|
| switch | the switch | `kind: 'toggle'` |
| choice: a menu or a field | arrow down | `kind: 'action', chev: true` |
| opens a page | arrow to the right | `kind: 'nav'` |
| acts at once | nothing | `kind: 'action'` |
| takes something away, after a question | bin | `danger: true` |
| asks for the PIN first | lock | `locked: true` |
| only tells | nothing, a lighter name | `kind: 'item'` |

From heading to heading every row has a picture in front, or none. A list of games, accounts or add-ons that ends in a command gives the command an `icon`; a store or an account that belongs to a single row is its `mark`, beside the value or 48 before the switch.

A grid of tiles reaches from margin to margin on every shape of window: a wider one gets more tiles, not larger ones (`columns()` in `js/scale.js`; 8 covers and 4 store tiles at 16:9, 11 and 6 at 21:9, 17 and 9 at 32:9). Never count on
a number of columns: `COLS` and `STORE_COLS` (`js/views/grid.js`) change with the window, and what cut a list into rows does it again on `resize`.

The name of a game stands once at its tile: under it when it has a picture (in the library while it has the focus), on it when it has none (`.ph`). Nothing is written over a cover: the mark of the store stands before the name under it (`.lname .src`).

A message (`toast()`) stands in the strip of the hint bar, where no screen has a control, and the bar gives way meanwhile; the button in it shows the key that does the same.

A list of games has a picture in front of every name: `gameIcon()`, in a row of `js/parts/rows.js` `gameThumb()` (both `js/parts/art.js`), shows the mark of the store when the game has none. A list that scrolls fades out at its edge (`softTop()` in `js/dom.js`), it is never cut through a row. Where rows are left below and none lies across the edge, a list of `createRows()` shows the small arrow of Home there by itself.

The menu of a row opens at the right, by the value it changes, and leaves the names of the rows in sight. The menu of a game never covers the game's large name: it stands beside it or above it. A choice of one of several starts on the one that is ticked, by itself (`openMenu`).

A viewer (a picture, a video) that was opened with keys or a controller shows no buttons that only repeat a key: the hint bar names them. The mouse and a finger get the buttons.

Dialogs have their buttons at the right, the main one first and Cancel last; one button is white at a time, the one with the focus. A menu of ways to go on has the best way first and Cancel last; one that asks for a yes has Cancel first ("Input" below).

Check: `node tools/align.mjs --quick` after a change of css, without `--quick` for every route at five sizes (`--shots=<dir>` keeps pictures). It fails on whatever is off this grid;
what may differ is in `TOLERATED` with its reason. `tests/js/grid.test.mjs` (in `npm test`) looks for sizes, whites and corners of one's own in the css.

## Larger text and higher contrast

Settings > Screen and text has a text size (100, 112, 125 %) and a higher contrast mode. A screen follows both when:

- `font-size` under 60u comes from the table above (they follow `--ut`), a number of its own is `calc(N * var(--ut))`, not `--u`; the same for a `line-height` or `height` given in units that has to follow the text. Titles of 60u and more, tiles, icons and margins stay in `--u`.
- A box that holds text has `min-height` or room for 125 %; a row of text and controls may wrap or shorten its longest part with an ellipsis. A list scrolls, a screen without a scroll area leaves about 15 % of its height free.
- A row height known to JS is computed with `textScale()` (`js/scale.js`, like `tileRowU()` in `vgrid.js`) and measured again on `resize`, which both settings of size fire.
- Secondary text is `var(--text-dim)` or `var(--text-quiet)`, never dimmed with `opacity`. Text on a picture stands on a scrim or a plate that `css/access.css` can make denser (`html.hc`). Text that cuts itself with an ellipsis cuts its wide shadow too, a grey box on bright art: give it room as in `css/base.css`.
- What has to give way only at the larger sizes goes to `css/access.css` under `.big-text`.

Check: `node tools/legible.mjs --routes=<your route> --contrast --shots=<dir>` reports what gets cut, overlaps, stays small or falls under 4.5:1 compared with the standard size. Add the route to the list in that file.
`node tools/walk.mjs --routes=<your route>` goes down every row of it with a fake pad, there and back, and reports rows that do nothing, a Back that lands elsewhere, lost focus, console errors and holes in texts. It should report nothing.

## For people who cannot see the screen

Hex draws its own focus (a class on a tile or a row). `js/parts/a11y.js` moves the browser's focus to that element after every key and every change of the
page, so a screen reader says what is marked. A new screen gets this for free when:

- The marked element carries `focus`, `is-focus` or `on` and is a `button` (or an `input`), not a `div`.
- It has a name: its text, or `aria-label` when it shows only a picture or a sign. What stands beside the name (price, launcher, "not installed") is `aria-description`.
- Its state is an attribute, not only a look: `aria-checked`, `aria-pressed`, `aria-current`, `aria-expanded`. A choice in a menu is `check: true`, never a "✓" in the label.
- A tile of a long list is `role="option"` in a `role="listbox"` and gets its place with `placed(el, i, n)` (`views/grid.js`): only a part of the list is in the page.
- The screen has one `h1` (`.sr-only` when it shows none). A dialog takes its name from its `h1` / `h2`; everything behind it is hidden from readers by `a11y.js`.
- A message goes through `toast()` or `say()`. No other `aria-live` on text that counts or measures.
- Nothing is said by colour alone, nothing is lost with a message: what a message offers (Undo) has a place in a menu as well.

Check: `node tools/a11y.mjs --routes=<your route>` walks the screen with keys, reads the accessibility tree of the browser after every step and should report
nothing; `--say` prints what a reader hears. Add the route to the list in that file.
The built-in speech (`js/parts/speak.js`, "Read the screen aloud") reads the same names and states, so it needs no work of its own.

## Input

- Every screen is at most three steps from Home: a tile of the menu (`parts/places.js`), not a row among the settings. A game menu has six rows at most, the hint bar five hints; the rest goes to "Manage game". That has twelve rows at most: the game on the disk (saves, mods, moving) first, then the launch, then the library, one row "More..." for what is rare, and what removes the game last (`tests/js/managerows.test.mjs`). A new action goes behind "More..."; the search opens that menu on it.
- One game at a time: Play beside a running game asks whether to close that one first, with "Play without closing" as the third way (`closeFirst()` in `js/actions.js`).
- A switch that holds for all games is in Settings once. A game's page answers it with "As for all games", "Yes" or "No" and shows what "all" is now.
- Home has eleven games before the library at most, so that the library, the 12th tile, is in sight when Home opens (`homeGames()` in `js/state.js`): the pinned ones, all of them even when there are more, then the game played last, what was added or installed in the last two weeks, then by last played. The library is the last tile, never an earlier one. Whoever sends the player to a game on Home sets `focusId`: a game without a tile gets one behind the pinned ones (`callHome()`). Check: `tests/js/hometiles.test.mjs`.
- Start opens "Menu", eight tiles that lead to other screens, from every screen; Back, or Start again, leads to the screen and the row it was pressed on (`here` of a view says what else it needs; false: a picture is open or something is being moved); the gear opens "Settings" beside it, eight entries with a picture. Both are seen without scrolling, and neither gets a ninth. A new setting goes to the page below them where a player would look for it; where a page hangs stands in `js/ways.js`, its rows by name in `js/settingsindex.js`, and what moves gets a line in `MOVED`. What has to do with a store goes to "Launchers and accounts", with another device to "Phone and other PCs", with Hex itself to "System". A setting that belongs to a screen has a short way there in the "Actions" of that screen (Store, Friends). At most seven rows of its own on a page, and a second line only where the name of the row is not enough. Rare options (launch options of a game, rare filters) wait behind one row and show at once when they are in use.
- Y (Ctrl+F) searches from every tab, from the menu and from the screens it leads to; Back out of the search is on the row it was pressed on (`searchFrom` in `js/state.js`).
- X and every "..." button are called "Действия" / "Actions" (`hint.actions`), Start is "Меню" / "Menu". Only a button that does one thing at once is called by that thing.
- Every screen works with mouse, keyboard and gamepad. No focus traps; Back always leaves. On Home it asks; with a gamepad that is mostly one Back too many, so the question starts on Cancel there and Start leads on to the menu.
- One stick and one button are enough to leave a page: Left, where nothing stands further left, marks the arrow at the top left (`js/backarrow.js`), and on the first screen of Start Right leads on from it to "Menu" and "Settings". Friends and the system menu are panels at the right edge: there the same Left is one step back, and from the first level it closes them; only a row whose value Left changes (volume, the sleep timer) keeps it, and the questions ignore it. A held Left never leaves. In the controller test the arrows of a pad only light: there Back leaves. A page gets this for free with a `.st-back` button; what carries something carries the class `moving` meanwhile. Check: `tests/js/backarrow.test.mjs`.
- Back goes exactly one step back. A menu that came out of another one is a step too: Back leads to the one before, and the hint bar says "Back" there instead of "Cancel". A page of Settings that is opened from outside the menu (the bell, a panel, an empty screen) is opened with `settingsFrom()` (`js/state.js`), and Back returns there.
- What takes something away stands last on its page, under a heading of its own, and its row names what goes: `awayRows()` (`js/parts/rows.js`). In a menu that asks, "Cancel" is the first item; when another item is the usual way on, only the focus starts there (`index`). Check: `tests/js/awayrows.test.mjs`.
- What comes by itself takes no choice for its first 0.6 s (`calm()` in `js/parts/menu.js`), so a thumb on its way to something else answers nothing. Back works at once, always, and so do the arrows. A menu that opens after an event of the backend is opened with `byItself: true`. One that answers a press after something was asked for gets `pressedAt`, the time of that press: it opens like any other menu, and only after more than a second counts as coming by itself. The cards of `js/parts/prompt.js` and the question of an update follow the same rule. No screen has a time of its own for this. Check: `tests/js/calm.test.mjs`.
- LB/RB (Ctrl+Left/Right) switch the sections of the screen one is on, and nothing else (`js/sections.js`): Home its top tabs (Games, Store), the Library, the Store, Statistics, a game's trophies, "What to play?" their row of tabs, Media its months, Start its two sections (Menu, Settings). They stop at the first and the last section and never lead to another screen, except from Home to the Store; Back leads from there to Home. A screen without sections ignores them, and nothing moves behind a viewer, a sheet or a menu. The focus goes to the first item of the section, or to where one was in it. A section is a word, the one shown is white with a short line under it (56 u), never a pill. The hint bar calls it "Tabs" everywhere (in Media "Month": there are headings, no tabs), and only where it works (Home has its five hints already). Fingers tap the section; the phone remote has only arrows, OK and Back.
- Holding Up in a grid ends at its first row; only a press of its own leads on into the tabs and the top bar.
- A list scrolled by the wheel or the right stick takes its mark along: once the marked tile is out of sight, the one under the mouse or the nearest one in view has it (`seen()` in `js/views/vgrid.js`). A double click means the tile its first click hit.
- LT/RT page (from letter to letter in the library by name), Select/View opens filters, the right stick scrolls and its click (R3, F10, the clock) opens the system menu over any screen. It is called "Звук и питание" / "Sound and power"; "Система" / "System" is only the entry of the settings. The hint bar at the bottom follows the last input device and covers no text: a list that runs to the edge of the window ends its mask at `var(--strip)`, and `legible.mjs --fit` reports what still lies under the bar.

- A finger can do everything too, without a new button for it (`js/touch.js`): a tap is a click, holding opens the "..." menu of the thing under it, a swipe scrolls or, where nothing scrolls, goes one step as Down and Up do, a swipe from the left edge is Back.
  Nothing may appear on hover only. Buttons may be small to look at: a tap that misses by up to 28 units counts for the nearest one. Check: `node tools/touch.mjs` (`--mouse`: as in Game Mode, `--sizes`: what is under 7 mm on a 7" screen).
- A row that is dragged sideways gets `dragscroll.js`; it sets the `touch-action` it needs.

## Motion

- Animate only `transform` and `opacity`, scope `will-change`, no layout thrash; 60 fps on a mid-range PC. Honour `prefers-reduced-motion` and `Settings.reduceMotion`.
- Between screens the picture leads: the backdrop stays or grows at once, the old words are gone within 120 ms, the new ones come after 90 ms, and Back is the same move reversed. Input works from the first frame.
- `js/parts/ground.js` lets the dark ground of a page go softly when it is left, so two dark pages in a row never show the bright backdrop between them. A new full page with a ground of its own gives it the class `g-<id>` too. A list drawn again keeps the pictures that stand there (`keepFaces`), the heights of its cards and its sideways place: Back must find every tile where it was.
- A word for waiting ("Loading...") shows only after half a second. A full-window move ends within about a second; one that has to go on uses `steps()` at 10 a second.

## Text and data

- One word for one thing (`tests/js/words.test.mjs`). A backup is a "копия", the same game from two stores is a "версия". What is not chosen: Авто / Automatic, Как в Windows / Same as Windows, Не менять / Leave as is. No is Отмена / Cancel (nothing happens), Позже / Later (Hex asks again) or Закрыть / Close (nothing to decide); "Не сейчас" / "Not now" only on a countdown. The title of a question ends with the question, its button says what it does. A toast stays 3 to 7 s after its length: give a time only for a reason.
- A page or a row of the settings that moves leaves its old name in `MOVED` of `ui/js/ways.js`; a link, a search result and an old text still arrive. A text names the page only, never the way to it: where the way is needed, `wayTo(page)` builds it.
- A settings row gets its name and condition in `ui/js/settingsindex.js` and the everyday words for it, Russian and English, in `ui/js/searchwords.js` (words that mean the same everywhere: `ui/js/searchlang/ru.js` and `en.js`). A layer that fills the screen is checked with `&edges=50` (mock): words inside the border, ground and pictures up to the edge of the window.
- Every string in Russian and English in `ui/js/i18n.js`, in the block of its area; `i18nGaps()` must be empty. Other languages are translated from these ([languages.md](languages.md)): leave room, German is about a third longer.
- A box with words of the interface has no fixed width that they must fit into: it grows, the row wraps, or the list scrolls, and it stays 56u away from the edge of the window. Such a word never ends in "…" (only names from outside may). Check: `node tools/legible.mjs --fit --routes=<your route>` (German, Russian, Portuguese, two sizes, standard and largest text).
- Every backend command has an answer with realistic data in `ui/mock*.js`.
- Nothing shipped by default needs an API key or a login. Anything that does (the Steam Web API key) is optional, off by default and typed by the user in Settings.
- Public no-key endpoints only; cache on disk, rate limit, back off, work offline from the cache.
- No inline scripts (CSP `script-src 'self'`), no CDN.
