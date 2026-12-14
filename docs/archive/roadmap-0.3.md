# 0.3 roadmap (working notes for the build agents)

Owner's rules: do everything below, but **do not overload the UI**. Calm console-like screens; new options live in menus, sheets and second screens, not as walls of chips or extra buttons.

## UI rules (apply to every change)
- One primary row of controls per screen at most. Filters live in a single "Фильтры" sheet/panel opened by one control (and Select/View on the gamepad); the screen shows only a short summary of active filters ("Экшен · до 500 ₽ · ×") with one way to reset.
- Secondary actions go into the existing "…" / X menu, not new buttons.
- Data-heavy extras (PCGamingWiki, stats, price history, similar games) go on a second screen reached by "down", like the game details screen.
- Same look as what exists: white/grey only, current fonts/radii/focus rings, design units `--u` on a 2560×1440 canvas.
- Readable from a sofa: nothing meaningful under 28u.
- Art always fills its tile (crop around the logo/most detailed part). Never blurred side bars or letterboxing inside tiles; the only exception is a wide header in a portrait tile.
- Every screen works with mouse, keyboard and gamepad; no focus traps; Back always leaves; empty/loading/error states have one clear action.
- Every string in ru and en (ui/js/i18n.js). Every new backend command mirrored in ui/mock.js with realistic data.
- No API keys or logins are needed for anything shipped by default. Anything that needs a key (Steam Web API) is optional, off by default, the user types the key in settings; never test with a real key.
- Public no-key endpoints only; cache on disk; be gentle (rate limit, backoff), work offline from cache.

## Store
- Catalogue tab ("Каталог") on IStoreQueryService/Query (no key): grid with paging, sort (popular, new, discount, price, rating — map the undocumented `sort` numbers once and keep them as constants), filters: genre/tags (IStoreService/GetTagList, populartags), price cap, min discount, rating, released only, free-to-play, Russian interface / voice / subtitles, Steam Deck verified/playable, controller support, hide owned, hide "не интересует".
- Rows on the store front: Топ продаж, Новинки, Скоро выйдут (featuredcategories), genre rows that open the catalogue pre-filtered.
- Store game page: genres/tags, review score, release date, languages, Deck status, then a second screen with description, trailers, screenshots, reviews (reuse the library details screen), DLC, demo, similar games (Query by the game's top tags).
- Deals: sort + min discount. Free: tell "free forever" from "free this week".
- Wishlist: import by Steam profile link (public wishlist, no login), "+ в желаемое" from the tile menu, target price ("ждать ≤ N ₽"), price history chart, notification when hit.
- "Не интересует" and recently viewed (local).
- Loading skeletons, "updated N min ago", Retry on errors.
- After the user comes back to the window, refresh free games and ownership. Epic links use the launcher deep link when the Epic launcher is installed.
- Epic catalogue (graphql searchStore, unofficial — feature-flag and fail quietly) and GOG catalogue (catalog.gog.com) as extra sources in the catalogue/price comparison.
- Sale calendar (static list, easy to update), hardware check (this PC vs pc_requirements).

## Shell / input
- Button hint bar at the bottom (context aware, shows gamepad glyphs or keys by last input; small and quiet).
- LB/RB = top tabs always; LT/RT = page up/down; Select/View = filters; right stick = scroll.
- B/Esc on Home: small dialog Свернуть / Закрыть.
- On-screen keyboard for gamepad text input (search, profile link, target price).
- UI scale: lower bound for small windows + setting "Размер интерфейса".
- Readability pass: meaningful text ≥ 28u.

## Library / Home
- Library grid: reuse nodes / virtualize (1500+ games smooth).
- Filters (genre — from Steam appdetails genres, cached; status; text), one reset; segment "Скрытые"; useful empty states with an action.
- Collections (user lists), status Играю / Пройдено / В планах / Брошено.
- Home sections: Продолжить, Избранное, Недавно добавленные, Куплено — не установлено (keep the home row calm: sections, not more tiles at once).
- Recommendations "похоже на то, во что вы играли" (Query by tags of most played).

## Game page / data
- Launch options (arguments, pick exe), Verify files, Uninstall via launcher URIs (steam://validate, steam://uninstall, etc. per launcher where supported).
- Play sessions log (start/stop) → stats screen: today/week/month, top games, per-day chart; monthly view with a month picker.
- PCGamingWiki (Cargo API, by Steam appid): save locations, cloud saves, HDR, ultrawide, controller; shown on the details screen.
- Steam screenshots gallery (userdata/<id>/760/remote/<appid>/screenshots).
- HowLongToBeat (unofficial; feature-flag, fail quietly).
- Friends activity of a game: only with the optional Steam Web API key; hidden when not configured. (Achievements moved to Trophies below.)
- Trophies (console-style achievements): Steam achievements of the signed-in account, private profiles included (`access_token=` on GetPlayerAchievements + GetSchemaForGame; optional key; public profile XML as the last fallback). Rarity from GetGlobalAchievementPercentagesForApp (no key) -> tiers Ультраредкий < 5 %, Очень редкий < 15 %, Редкий < 50 %, Обычный; a "Платина" badge at 100 %. Game page: one line "23/50 · 46%"; details: Trophies row (earned latest first, then locked, hidden ones blurred); overview screen from Settings (not a tab). Details in docs/ARCHITECTURE.md ("Trophies").

## System
- Notification centre (wishlist price hit, new free game, new game found, update available) + optional Windows toast.
- Tray mode / start minimised, "open in big-screen mode by default".
- Settings: clear store/art cache (with size), export diagnostics, export/import settings + wishlist, themes/accent + custom wallpaper.
- Auto HDR / display mode per game (Windows DisplayConfig; opt-in per game, always restore on exit).
- Profiles (several users on one PC) — local only.

## Owner feedback (must do, 2026-12-12)
- Game page "…" menu is too long (10+ rows, words don't fit). Keep it to ~5 short items (Избранное, Статус/Коллекции, Открыть папку, Скрыть, "Управление игрой…"); everything else (launch options, verify, uninstall, display per game, Steam account) moves to a separate calm full screen "Управление игрой" with sections — no submenus with ▸ in the popup.
- Accounts: Settings > Аккаунты becomes a proper console-style screen: a list of platforms (Steam, EA/Origin, Epic, GOG, Ubisoft, Battle.net, Xbox…). Select a platform → it expands to its accounts (avatar, name, "N игр" under each) + "Добавить аккаунт". Select an account → actions: Сделать активным (switch), Войти заново (re-login), Удалить. Adding = the normal sign-in flow. Steam multi-account switching lives here, not as a flat list in menus.
- Game details "Сведения": the owner line ("N" grey circle + thin light text under the stats) looks crooked. Make the owner a normal stat cell in the same grid and type scale as "Время в игре" / "Последний запуск": label "Аккаунт", value = persona name (semibold, with the real Steam avatar 1em, never a letter placeholder); when it is not the active account add a quiet second line "не активен — переключим при запуске". Show the cell only when the user has 2+ Steam accounts. Same alignment, baseline and spacing as the neighbours.

## Next batch (owner, 2026-12-12): feel + video — after the current features run
- Haptics for every pad. DualSense/DualShock 4 over USB and Bluetooth via HID output reports from Rust (hidapi or Windows HID; rumble motors; DualSense: also light bar off/dim white, player LED; adaptive triggers only where it means something, e.g. a soft click on Play). Xbox/XInput pads: XInputSetState rumble (+ impulse triggers if reachable). Generic pads: Gamepad API vibrationActuator fallback.
  - A small haptics library of named patterns, short and subtle, tuned like a console system UI: focus move (tiny tick), row/page edge (soft bump), select (crisp click), back (lighter), open game/hero (slow swell), Play/launch (rising pulse), error/blocked (double tap), trophy unlocked (celebration). Rate-limited (no buzz when holding a direction), never during a game, off while the window is hidden.
  - Settings > Геймпад: "Вибрация" Выкл/Мягкая/Обычная/Сильная with a live preview; per-pad detection shown quietly. Default: Мягкая.
- Motion polish: every transition reviewed — hero crossfade + slight parallax, focus scale with spring easing, page slides, sheet/panel slide-ins, trophy pop; 60 fps on a mid PC (transform/opacity only, will-change scoped, no layout thrash); respects "reduced motion".
- Built-in console-style trailer player: Steam movies (HLS/DASH or mp4/webm from steamstatic) and screenshots played in-app, never a browser. Game page hero auto-plays the trailer muted after ~3 s of idle focus, fades back on move. Full-screen player: big calm controls overlay that hides after 2 s, gamepad (A play/pause, LT/RT or ←/→ seek 10 s, LB/RB prev/next trailer, Y quality, B back), scrubber with thumbnails if available, sound fades in/out, picks quality by window size, stops when the app hides, no stutter (preload next, decode on GPU via WebView2). Screenshots viewer in the same style.
- Library tile platform badge (round chip top-left): owner likes it as is — do not restyle it.
- Clipping (owner, again): no button, pill, ring or text may be cut by a scroll/overflow container anywhere. Every overflow:hidden/auto area keeps inner padding >= the focus ring + scale overshoot. Auditors: check every screen in focus state for flat-cut edges.
