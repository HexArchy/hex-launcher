# UI rules

The owner's rules for every screen. The e2e checks (`docs/testing.md`) enforce some of them; the rest is on the reviewer.

## Calm

- One primary row of controls per screen at most. Filters live in one sheet opened by one control (Select/View on the gamepad); the screen shows only a short summary of active filters ("Экшен · до 500 ₽ · ×") with one way to reset.
- Secondary actions go into the existing "…" menu, not into new buttons. Keep that menu to about five short items; longer lists become a calm full screen with sections (like "Управление игрой"), never submenus.
- Data-heavy extras (PCGamingWiki, stats, price history, similar games) go on a second screen reached by "down", like the game details screen.
- Empty, loading and error states have one clear action.

## Look

- A console home screen: the focused game's art full-bleed and bright, soft dark gradients only at the edges.
- White and grey only: accents are white, surfaces are white or black at low opacity. No coloured glows, gradient accents, chip rows or emoji (inline SVG glyphs). Trophy metals are the one exception (muted, `css/trophies.css`).
- Current fonts, radii and focus rings. Every size is `calc(N * var(--u))` with `--u = min(100vw/2560, 100vh/1440)`, so every window size shows the same picture.
- Readable from a sofa: nothing meaningful under 28u.
- Art always fills its tile (crop around the logo or the most detailed part). No blurred side bars or letterboxing inside tiles; the only exception is a wide header in a portrait tile.
- Nothing may be cut by a scroll or overflow container: every `overflow: hidden/auto` area keeps inner padding of at least the focus ring plus the focus scale.

## Input

- Every screen works with mouse, keyboard and gamepad. No focus traps; Back always leaves.
- LB/RB switch the top tabs, LT/RT page, Select/View opens filters, the right stick scrolls and its click (R3, F10, the clock) opens the system menu over any screen. The hint bar at the bottom follows the last input device.

## Motion

- Animate only `transform` and `opacity`, scope `will-change`, no layout thrash; 60 fps on a mid-range PC. Honour `prefers-reduced-motion` and `Settings.reduceMotion`.

## Text and data

- Every string in Russian and English in `ui/js/i18n.js`; `i18nGaps()` must be empty.
- Every backend command has an answer with realistic data in `ui/mock*.js`.
- Nothing shipped by default needs an API key or a login. Anything that does (the Steam Web API key) is optional, off by default and typed by the user in Settings.
- Public no-key endpoints only; cache on disk, rate limit, back off, work offline from the cache.
- No inline scripts (CSP `script-src 'self'`), no CDN.
