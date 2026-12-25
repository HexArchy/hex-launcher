# Screenshots and media for the README

The READMEs reference these files: 1920x1080 PNG, English UI, no personal names, no real account data, no real paths. Keep each under about 1 MB.

`node tools/site/shots.mjs [name ...]` makes all of them, headless, from the launcher's own interface and the sample data of `tools/site/shots-sample.js`; the app is
not started and nothing comes from the network. Look at every picture before you commit it. All of them were made on 25 December 2026.

What is on them is made up: hours, prices, friends, trophies and which launcher a game belongs to. The games are the open-source ones of the site's demo; the store
and the downloads show eight games that do not exist, because a price on a free game would be false. The READMEs say so under the pictures.

`node tools/site/launchers.mjs` draws `launchers.svg`, the names of what Hex finds. A new launcher goes there and into the table of both READMEs.

`hero.gif`, `hero.mp4` and the video of the site are right but for two words in the hint bar (`Enter` says "Play" now, the key for "Actions" is `Shift F10`) and three
more covers in the row. Make them again when the look of Home changes: every version adds some 17 MB to the repository.

| file | what it shows |
|---|---|
| `home.png` | the lead picture. Home: big art of the selected game, one row of covers, play time, Play button, gamepad hints |
| `game.png` | Game page: logo, background, Play, play time, size, launcher |
| `whatplay.png` | What to play?: suggestions from the library |
| `library.png` | Library: installed games as a grid, tabs, Filters |
| `gallery.png` | Screenshots and clips |
| `downloads.png` | Downloads: one queue for all stores |
| `store.png` | Store: the wishlist with prices |
| `trophies.png` | Trophies: games by completion, recently earned |
| `friends.png` | Friends list with online status |
| `stats.png` | Statistics, Overview: the last 30 days, most played |
| `wizard.png` | First-run wizard, launchers step |
| `hero.gif`, `hero.mp4` | the video behind "Watch the video" (the GIF is not in the READMEs any more): the live demo of the site, Play, the launch, a game, the return. Made by `tools/site/media.mjs`; the GIF stays under 8 MB |
| `social-preview.png` | 1280x640 social preview (the build copies it to the site as og.png); upload it in the repository settings |
