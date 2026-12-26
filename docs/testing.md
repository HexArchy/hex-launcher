# Testing

## Unit tests

```
cargo test --workspace
```

Pure Rust tests of every crate (including the helpers of the UI test harness). No window is opened.

## The mocks and the real commands

The interface is tested on `ui/mock*.js`. `node tools/contract.mjs` (part of `npm test`, about ten seconds) reads the `#[tauri::command]` functions,
their serde types and the events out of the Rust sources and compares them with the calls in `api.js` and with what every command of the mock
answers and sends: names, casing, required arguments, missing fields, `null`, enum spellings, whole numbers, error texts. `--cmd=get_stats` shows
the answers of one command, `--sweep` tries every design switch of the mocks (some minutes). A new command or event may need sample arguments
or its form in `tools/contract/known.mjs`; the exceptions stand there too, each with its reason.

## UI end-to-end tests (`hex-e2e`)

`crates/hex-e2e` starts the real app (the "selftest" build), drives it over the DevTools protocol of WebView2 and
runs the same checks on every screen, so UI regressions show up without anyone looking at screenshots.

```
cargo run -p hex-e2e -- [--update-baseline] [--filter text]
```

What it does:

- Uses `<target>/selftest/release/hex-launcher.exe` (built on demand with `--build`, identifier `local.hex.selftest.e2e`,
  override with `--identifier`). Release build with `TAURI_CONFIG='{"identifier":"..."}'` as in the screenshot workflow.
- Starts it with `HEX_OFFSCREEN=1` + `HEX_WINDOW=1920x1080`: the window sits far outside every monitor, has no taskbar button
  and is never activated, so nobody is disturbed. `HEX_DATA` is a fresh copy of `tests/e2e/fixture` (ten fake games, setup done,
  no rescan), `HEX_NO_SCAN` (no look for games on this PC: the page asks for one after every load), `HEX_DRY_RUN`, `HEX_NO_ACCOUNTS`, `HEX_NO_ART`, `HEX_NO_UPDATE` and `HEX_NO_SHOP` are set: nothing is launched,
  no account is touched, no key is used. `HEX_NO_SHOP` means no request for the store at all, also none of the page's own; only
  `shop/wishlist.json` is written (it holds the region). The DevTools port is a free one picked per run.
- These switches (`HEX_ROUTE`, `HEX_SHOTS`, `HEX_TRAY`, `HEX_SIGNIN_TRACE`, `HEX_DRY_RUN`, `HEX_NO_UPDATE`, `HEX_ADDONS_REGISTRY`, `HEX_ADDONS_REGISTRY_KEY`, `HEX_WINDOW`, `HEX_OFFSCREEN`, `HEX_WEBVIEW_FORCE_FAIL`, `HEX_ACCOUNTS_PROBE`, `HEX_NO_SCAN`)
  are read only by debug builds and by builds whose identifier starts with `local.hex.selftest` (`crates/hex-app/src/devenv.rs`); a normal release
  build ignores them (audit L10). A selftest build for any other tool must keep that identifier prefix.
- Debug and selftest builds, runs with `HEX_OFFSCREEN` and any run without an interactive desktop never install or repair WebView2: they log the reason and exit with code 1 (`webview_policy.rs`).
- The page gets a fixed clock (2026-12-12 12:00, ticking), `&static` (no animation) and a fixed viewport
  (1920x1080, device scale 1), so screenshots are reproducible.
- Gamepad variants (`&pad`) install a fake `navigator.getGamepads()`: buttons go through the real polling code of `input.js`.
  Keyboard variants dispatch `keydown` events.
- Only the process it started is stopped at the end. A run whose fixture library changed on the way fails (exit code 2): its screens showed another library.

### Checks (run on every screen and every `check` step)

| check | what it finds |
| --- | --- |
| `clip` | buttons, inputs, pills (`pill`, `chip`, `badge`, `capsule` classes) and focus rings cut by an `overflow` ancestor or the window. The ring is the `::after` box (position/size from the computed style) and every `[class*=ring]` child. Scroll containers are not treated as cuts, except for focus rings and the focused element. |
| `text` | text whose glyph box is cut by a clipping ancestor or itself: sideways, and vertically more than 0.1 em (descenders cut by `line-height` / `overflow:hidden`). |
| `ellipsis` | text truncated by `text-overflow: ellipsis` or `line-clamp` (warning: whether it is intended has to be decided by a human, see `[[allow]]`). |
| `textsize` | text under 28u (warning, `docs/ui-rules.md`). |
| `i18n` | raw keys on screen, unfilled `{placeholders}`, `undefined`/`NaN`, keys missing in ru or en (`i18nGaps`), English text in the Russian UI where a Russian string exists, Russian text in the English UI. |
| `focus` | exactly one focused element (`document.activeElement`, `.focus`, `.is-focus`; a focused tile and its inner button count once); also after each arrow of the walk; the walk must move the focus (no trap) and every step is re-checked for a cut focus ring. |
| `back` | `back = "home"`: up to four Back presses (Esc, or gamepad B) must return to Home with nothing open; `back = "menu"`: Back on Home opens the exit dialog and Back closes it. |
| `console` | `console.error`, uncaught exceptions, failed resource loads. |
| `visual` / `layout` | screenshot per case compared with the baseline by 8x8 blocks (a block counts when its mean difference is over 5/255; limit in percent of blocks: `visual_threshold`), plus the layout snapshot (rect of every button, heading and text element, tolerance `layout_tolerance_px`). |

Every finding is `error`, `warn` or `info`. Errors fail the run (exit code 1); warnings fail it with `--strict`.


### Reachability check (`reach`)

Every screen with `[[screen]] reach = true` (the default; `reach-*` entries in `flows.toml` cover the routes that need data) is explored as a
graph from its entry focus: the runner presses ArrowUp / Down / Left / Right (the `&pad` variant presses the fake gamepad's dpad) and
records every focus it reaches. It then reports, with selectors:

- controls (buttons, pills, cards, toggles, inputs, links, rows, items below the fold) that no key sequence reaches;
- the start / end of a scroll container that is never shown (also when the content is moved by script), and the mouse wheel (`&kbd`) or the right
  stick (`&pad`) not scrolling an overflowing container;
- a focused element that is clipped by its scroll container or covered by the top bar, the hint bar or another layer;
- dead ends, focus traps (a node that cannot get back to the rest of the screen) and two focus rings at once;
- Back / Esc not closing an overlay.

A key that leaves the screen for good (Up on a game page is Back) is avoided in a second run that loads the route again. `skip = ["reach"]`
turns the check off for a screen; `"wheel"`, `"stick"` and `"reachback"` turn off single probes; a flow step `{ reach = true }` runs it
inside a flow. True exceptions (mouse-only twins of a key, carousels that are moved by script) go into `[[allow]]` with `check = "reach"`.

Store, friends, accounts, trophies and addons have no data in a clean e2e profile. A route can ask for the mock of a command group inside the
real app: `#store/deals&mock=shop`, `&mock=accounts.steam.friends`, `&mock=trophies`, `&mock=mcp`, `&mock=addons`, or `&mock=all`
(`MOCK_GROUPS` in `ui/api.js`). The rest of the app (library, settings) stays real.

The navigation engine itself lives in `ui/js/nav.js` (`reveal`, `edgeScroll`, `snapshot`, `changedSince`); screens call `reveal(el)` instead of `scrollIntoView`.

### Flows file

`tests/e2e/flows.toml` lists `[[screen]]` entries (route from `ui/js/hashstate.js`, languages, `&kbd`/`&pad` variants,
`wait_for`, `back`, `skip` of single checks, `visual = false` for screens with live data) and `[[flow]]` entries with steps:
`key` (`ArrowDown`, `Enter`, `Escape`, `ctrl+k`; pad variants press the matching pad button), `click`, `wait`, `gone`,
`expect`, `screen`, `focused`, `sleep`, `check`, `shot`. A failing step aborts that flow.

Intended exceptions are listed with a reason, never silently skipped:

```toml
[[allow]]
check = "ellipsis"
selector = ".tile .name"
screen = "home"          # optional
why = "long titles are cut by design"
```

### Baseline and report

- `tests/e2e/baseline/<case>.png` and `<case>.layout.json` are committed. After an intended UI change run
  `cargo run -p hex-e2e -- --update-baseline [--filter ...]`, look at the pictures, commit them.
- `--visual strict|warn|off` decides what a picture/layout difference does (default strict).
- The report is `<target>/e2e-report/index.html` (baseline | actual | changed blocks in red, side by side) and `report.json`.

### Options

`--filter <text>` (repeatable), `--update-baseline`, `--visual`, `--strict`, `--exe`, `--build`, `--no-build`, `--flows`,
`--baseline`, `--out`, `--window WxH`, `--identifier`, `--port`, `--part k/n`, `--known <file>`, `--list`.

### CI

Jobs `e2e-build`, `e2e-part` and `ui-e2e` of `.github/workflows/ci.yml`: the selftest build and the harness are built once (windows-latest), eight runners
take every eighth case each (`--part k/8`) with `--visual warn` (fonts and anti-aliasing of the runner differ from the developer PC the baseline was made on),
and `ui-e2e`, the required check, is green only when all of them are. On failure the reports are uploaded as `ui-report-<k>`.
The runner is an administrator, and WebView2 gives an elevated program nothing of its `WEBVIEW2_*` variables: the DevTools port comes through
`HEX_BROWSER_ARGS`, which a selftest build hands over in code.

`tests/e2e/known.txt` holds findings that were there before: they are reported as `known` and fail nothing, a new one does. The run writes what is
missing there to `known-new.txt` in its report. The list may only become shorter: take out what is fixed.

Job `ui-walk` runs `tools/walk.mjs` and `tools/a11y.mjs` on ten screens each, and `tools/align.mjs --quick` (sizes and places, two shapes of window), in the runner's own headless Edge,
without a build, when a pull request touches `crates/hex-app/ui`. Without `--routes` the first two also visit the screens of `tools/routes.mjs`. It is not a required check. The lists stand in the workflow: put a screen there when it is new or broke once.

### Writing UI that passes

Keep focus rings inside their clipping ancestors (padding on the row, not on the tile), give text with `overflow:hidden`
a line-height of at least 1.25 em, put every string into `i18n.js` in both languages, and give new screens a route in
`hashstate.js` plus an entry in `flows.toml`.

### Open findings

The last run left these. On 25 December 2026 neither could be seen on the mock any more, so the next run decides: strike them out
or fix them in the UI, do not allow-list them:

- `page.*`: on a game without art the title in the placeholder tile (`.ptile .ph`) is wider than the tile and cut (~5 px on the right).
- `store.kbd`: in the empty wishlist the button of the empty page keeps its focus class while the focus is on the tabs (only one ring is drawn).
- Warnings only: very long titles end with an ellipsis in the search/stats lists.

## Endurance (`tools/monkey.mjs`)

A player who presses quickly and without sense: one headless Edge on the mocks, a fake pad, the keyboard and the mouse, a thousand
presses or more in a minute. Meanwhile games start and end, downloads run, stores ask, friends can be joined, an update comes, the network goes, the library
is suddenly empty or huge and a child's profile takes over. No window is opened, nothing real is started or read.

```
node tools/monkey.mjs                         a new seed, about a minute
node tools/monkey.mjs --seed=42 --secs=300    this seed, longer
node tools/monkey.mjs --world='home/0&child' --lang=en
node tools/monkey.mjs --world='search/an' --play='key:ArrowDown say:prompt wait:200 pad:B check'
```

After every few presses it looks at what must always hold:

- no exception, no unhandled rejection, no `console.error` that the world did not ask for;
- exactly one visible focus, on the screen, with nothing over it;
- the hint bar offers a way back in every overlay, and a hint that is pressed changes something;
- Back leads Home from anywhere in at most 24 steps, and never does nothing three times in a row;
- no text `undefined`, `null`, `NaN`, `[object Object]` or a bare text key;
- back at Home, no part of the page is longer every time.

A finding prints its seed, its world and the shortest sequence that still shows it, as a command to paste (`--play`); `--shots=<folder>` adds a picture.
The exit code is 1 when something was found. The same seed plays the same worlds, but how far a press gets depends on the speed of the PC: the printed
sequence is what to keep, not the seed. "Not seen again when repeated" means that it hangs on the moment: run it a few times.

Steps: `pad:A` (`A B X Y LB RB LT RT V S L3 R3 U D L R`; `pad:D*400` holds it for 400 ms), `stick:1*200`, `key:Ctrl+f`, `click:x,y`, `right:x,y`, `move:x,y`, `wheel:x,y,300`,
`say:<event>` (the backend speaks: the list `EVENTS`), `wait:ms`, `check`, `hint:<name>`, `home`. Options: `--shrink=<seconds for each finding>` (0 = none; this time comes on top),
`--most=8` (findings after which it stops), `--ui=<folder>`, `--verbose`.

What to do with a finding: repair the cause and add a normal test (`tests/js/endurance.test.mjs`), or, when the screen is right, teach the tool the exception with its reason. A new
overlay or event of the backend belongs into `WORLDS` or `EVENTS`. It judges no looks: `tools/walk.mjs` and `tools/a11y.mjs` do.

## The engine of macOS (WKWebView)

The tests above see Chromium. On a Mac the same UI runs in Safari's engine, and two small tools show it there without a window on the screen
and without any permission question (no screen recording, no AppleScript).

**The mock UI.** On a Mac with the command line tools, in the repository:

```
node tools/legible.mjs --list > routes.txt        # any computer; the Mac needs no node
swiftc -O tools/mac/shots.swift -o /tmp/shots
/tmp/shots --out=/tmp/wk --routes-file=routes.txt --jpg [--sizes=1280x800,2560x1440] [--text=standard,largest] [--langs=ru,en]
```

It writes a picture and a `.json` of every page (console errors, blocked content, failed loads, the checks of `hex-e2e`, the place of every
element) and serves the files with the app's own rules (CSP). All pages (about 270) take a minute or two. `--live` leaves the animations on, `--js=<file>` runs a script
of yours in every page. Copy the folder to a computer with Edge and compare:

```
node tools/mac/pair.mjs --webkit=wk --out=pairs     # left WebKit, right Edge; lists what only one of them shows; two browsers at a time
```

A few units of difference in height are the font (San Francisco instead of Segoe UI). What counts: "only in WebKit" findings, "scroll bar takes
room", messages of the page. Known traps of this engine: `user-select` works only as `-webkit-user-select`, a `max-height` in percent of a flex item
is computed differently, there is no `requestIdleCallback`, `steps()` animations are drawn by the page and not by the compositor.

**The app itself.** A selftest build takes pictures of its own page: `HEX_SHOTS=<folder>:600,2000,quit` (milliseconds after the window is shown;
`quit` leaves the way "Exit" does, so the exit code can be checked). With `HEX_OFFSCREEN=1` it stays outside the screen, is silent and never becomes the active program (`lsappinfo front` shows which one is). Build with
`TAURI_CONFIG='{"identifier":"local.hex.selftest.mac"}'` and give the same switches as in the list above. Its page keeps no data between runs.

## When the web engine stops (by hand, Windows)

`webcrash.rs` brings the page back. Its decisions are unit tests; the real thing needs a selftest build with an own `HEX_DATA`, an own identifier and **without**
`HEX_OFFSCREEN` (such a window is never in front). End only processes below that Hex. In PowerShell, with `$hex` = the process id of the selftest Hex:

```
$all = Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'"
$engine = @($all | Where-Object ParentProcessId -eq $hex)[0].ProcessId
$page = @($all | Where-Object { $_.ParentProcessId -eq $engine -and $_.CommandLine -like '*--type=renderer*' }).ProcessId
Stop-Process -Id $page -Force      # the page
Stop-Process -Id $engine -Force    # the whole engine
```

Read the ids anew before every step, they change. `logs\startup.log` has a line `web engine: ...` for each.

1. End the page on Home: it is there again after about a second, on Home, and the arrow keys and the pad work without a click.
2. The same with a PIN on the profile (it asks again), in the tray and minimised (it comes back when the window is opened), and behind a running game (nothing
   happens over the game; after it Home comes, not a black screen).
3. End the page while the launch screen is up: it goes away, the game starts all the same.
4. End the page three times within five minutes: the box with "Restart Hex", "Save a report" and "Later". "Later", another window, back to Hex: it asks again.
5. End the engine with Hex in front: Hex starts again by itself. With another program in front it waits for its turn. With a game running and Hex in front it asks.
6. A page that does not answer: in a debug build F12, console, `while (true) {}`, then click into the page a few times. The log has the first report and "lost: false";
   the second one loads the page again. A loop of ten seconds instead must not do that.

## Where the pictures come from (by hand, before a release)

`cargo run -p hex-store --example art_all_stores -- --check` asks each source of pictures (Steam, Microsoft, PlayStation) about a few well-known games and
prints one line per source: found / asked, smallest width. Fewer than 100 requests, about a minute, no sign-in, no data folder, not in CI. Exit code 1: a source
found nothing at all, or a cover of Steam is under 600 px wide. PlayStation only warns.

## Performance harness (`hex-perf`)

`crates/hex-perf` drives the same selftest build as `hex-e2e` (off-screen, never activated, own data folder) and measures it: frame pacing, long tasks,
input-to-next-frame latency, layout / style / script time, JS heap, DOM nodes, listeners, timers, running animations, and the Windows counters of the app
and every WebView2 process it owns (RSS, private bytes, GPU dedicated / shared memory, CPU). Budgets and numbers: `docs/performance.md`.

```
cargo build --release -p hex-app --target-dir <dir>/selftest     # with TAURI_CONFIG='{"identifier":"local.hex.selftest.perf"}'
cargo run --release -p hex-perf -- [scenario ...] [--data <folder with a real library>] [--label name] [--compare results-old.json] [--trace]
```

Scenarios: `lint` (static CSS check: what is animated, `will-change`, `backdrop-filter`), `start-cold`, `start-warm`, `home-keys`, `home-pad`, `home-rows`,
`library-scroll`, `game-page`, `store`, `screens` (trophies, stats, settings), `overlays`, `trailer` (built-in player on a real Steam trailer; needs network),
`big-library`, `big-sort`, `big-search` (a made-up library of `--big-games`, default 5000, also with `--data`: scrolling, and single steps timed to the next frame),
`idle-visible`, `idle-visible-nopad`, `idle-hidden` (window hidden like in the tray), `idle-anim` (which infinite animations cost CPU), `soak` (default 20 minutes,
`--soak-min`). No scenario names = everything but `soak`.

Three more run only when named, also not with `all`: `idle-behind-game` (the real launch screen hands over to a black dummy window), `idle-minimised`,
`idle-foreign-full` (the dummy over a Hex that knows nothing of it). They put real windows on the main screen for about two minutes each and take the foreground,
so nobody can use the PC meanwhile; start them from a console that is in front. They run without the switches that keep a covered page drawing and note
`visibilityState`, CPU, memory (`before_*`: in front) and frames.

* `--data <dir>`: a data folder with a real library (only `library.json`, settings and the small caches are copied; art paths are read in place, nothing is written
  there). Without it `tests/e2e/fixture` is multiplied into `--games` (150) fake games without art.
* `--trace` records a Chrome trace per scenario and reports forced layouts and layout thrash (a script task that forces layout more than once).
* Environment switches: `HEX_PERF_TRACE_DIR=<dir>` writes the raw trace of every `--trace` scenario there; `HEX_PERF_ART=<folder with png/jpg>` gives every fake game one of those pictures as square art, cover and hero (art tiles instead of text placeholders); `HEX_PERF_COLD=1` skips the warm-up move before `home-keys` (measures the one-off GPU stall of the first tile move); `HEX_PERF_CSS=<css>` injects a style sheet after load (what does a rule cost).
* Results: `<target>/perf-report/results-<label>.json` and `summary-<label>.md`; `--compare` adds a before / after table. `--strict` makes a broken budget exit 1
  (CI does not: the job only reports).
* The refresh rate is measured from `requestAnimationFrame` at the start (an off-screen window reports the real rate of the monitor it sits on); budgets scale with it.
* The harness never captures the screen, stops only the process it started, and deletes only `%LOCALAPPDATA%\<identifier>\EBWebView` of its own selftest
  identifier (cold start).

CI: `.github/workflows/perf.yml` (windows-latest, manual and weekly, `continue-on-error`): builds the selftest exe, runs the scenarios with a 30 s idle window and uploads
the summaries. A hosted runner has no GPU, so only the trend counts there.
