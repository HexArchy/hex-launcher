# Square tile art (Home row)

Code: `crates/hex-store/src/squareart.rs`, UI side `ui/js/parts/art.js` (`fillFace`). Once per start, in the background, polite (one worker, a pause after every request).

Per game (grouped by normalised title; by hand only one game that Xbox shows with an event banner, `overrides.rs`) the best available file wins:

1. **Xbox / Microsoft Store** square `BoxArt` (`art-sq-xbox.jpg`): `displaycatalog.mp.microsoft.com` autosuggest + product, image from `store-images.s-microsoft.com`. No key, no account. A game installed from the Xbox app is asked for by its package first; there the package name must match, not the title.
2. **PlayStation Store** square key art, image type 10, 1024 x 1024 (`art-sq-psn.jpg`): `store.playstation.com/store/api/chihiro/.../tumbler/US/en/999/<title>`, image hosts `apollo2.dl.playstation.net` / `vulcan.dl.playstation.net`. No key, no account. This is the older public catalogue endpoint of the store; it can change or disappear, then the step simply misses.
3. **Composed** (`art-sq-c3.jpg`, local): cover-cropped hero around its most detailed part + the transparent game logo centred on a soft shadow (Steam `library_hero` + `logo.png` from the shared CDN, already fetched by the Steam art pass).
4. **Fitted cover** (`art-sq-fb.jpg`, local): when nothing above exists (Epic, GOG, third-party, Battle.net games with only a cover) the whole cover or key art is fitted inside the square over a blurred, darkened copy of itself (`compose_fit`). Nothing is cut off. Once the picture is at least 600 px on its shorter side the file is `art-sq-fit.jpg`, and the one from a smaller picture goes.
   Games that only itch.io has: the cover the itch app shows (`img.itch.zone`, `itchart.rs`), fitted into this square and into the portrait cover (`art-itch-cover.jpg`). Only the picture is requested.
5. **Logo-preserving crop** in the UI (`art.js`) only when the game has no art file at all that the pass can read.

Games of a launcher group (`thirdparty:`, e.g. Minecraft) may also match a store title of the form "Name: subtitle" (Minecraft: Java & Bedrock Edition for PC), nothing else (`family_ok`). The pass also runs, local only, when "download art" is switched off.

Matching is strict and platform neutral: normalised title (case, punctuation, TM / R signs, apostrophes), console tags (PS4, PS5, PS Vita) and a trailing "(launcher)" tag are ignored; the product must be a full game (no bundle, theme, add-on, season pass, soundtrack); edition or sequel words that our title lacks reject the match; the plainest title wins among equals. A low-confidence match is a miss. Misses are remembered 30 days (`sqx:` Xbox, `sqp:` PSN), a dead network ends the pass and remembers nothing. Results are cached next to the other art (`covers/<game>/`) and never fetched twice.

Refresh: `cargo run -p hex-store --example fetch_square -- <data-root> --refresh` forgets remembered misses and asks again (`Options.refresh`). Deleting `art-sq-*.jpg` in a game's cover folder re-fetches that game.

Terms caveat: both catalogues are public web endpoints used only by title lookup (only the title is sent), cached, rate limited, and the pictures are shown locally in the user's own launcher, never redistributed. They are not official APIs of Microsoft or Sony and carry no stability promise; Epic and GOG publish no square art without sign-in, so those games rely on a store match or the composed / cropped fallback.
