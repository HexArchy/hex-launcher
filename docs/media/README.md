# Screenshots and media for the README

The READMEs reference these files: 1920x1080 PNG, English UI, no personal names, no real account data, no real paths. Keep each under about 1 MB.

`node tools/site/shots.mjs <built site> [name ...]` makes all of them except `store.png` and `friends.png`, headless, from the site's demo (open-source games) and
the launcher's own mock data; the app is not started. `<built site>` is the output of `tools/build-site.ps1`. Look at every picture before you commit it.
`store.png` and `friends.png` are older captures: their screens show covers of commercial games.

The table says what each picture has to show. Compared with the interface on 25 December 2026, these show an older one and have to be made again:
`game`, `library`, `downloads`, `store`, `trophies`, `stats`, `addons`, `mcp` (whole parts look different), and `home`, `gamepad`, `gallery`, `friends` (small things:
the name of the game twice, words of the hint bar, captions, the lines under the title). `wizard` is still right. `hero.gif`, `hero.mp4` and `social-preview.png` were not compared.

| file | what it shows |
|---|---|
| `home.png` | Home: big art of the selected game, one row of covers, play time, Play button |
| `game.png` | Game page: logo, background, Play, play time, trophies strip |
| `library.png` | Library: installed games as a grid, tabs, Filters |
| `gallery.png` | Screenshots and clips |
| `downloads.png` | Downloads: one queue for all stores |
| `store.png` | Store: the wishlist with prices |
| `trophies.png` | Trophies: games by completion, recently earned |
| `friends.png` | Friends list with online status |
| `stats.png` | Statistics, Overview: the last 30 days, most played |
| `addons.png` | Settings > Add-ons: one row each, On or Off at the right |
| `mcp.png` | Settings > Add-ons > AI assistants (MCP), switched on |
| `gamepad.png` | Home with gamepad button hints in the bottom bar |
| `wizard.png` | First-run wizard, launchers step |
| `hero.gif`, `hero.mp4` | the README hero: the live demo of the site, Play, the launch, a game, the return. Made by `tools/site/media.mjs`; the GIF stays under 8 MB |
| `social-preview.png` | 1280x640 social preview (the build copies it to the site as og.png); upload it in the repository settings |
