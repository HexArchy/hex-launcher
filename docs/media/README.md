# Screenshots and media for the README

The READMEs reference these files: 1920x1080 PNG, English UI, no personal names, no real account data, no real paths. Keep each under about 1 MB.

`node tools/site/shots.mjs <built site> [name ...]` makes all of them except `store.png` and `friends.png`, headless, from the site's demo (open-source games) and
the launcher's own mock data; the app is not started. `<built site>` is the output of `tools/build-site.ps1`. Look at every picture before you commit it.
`store.png` and `friends.png` are older captures: their screens show covers of commercial games.

The table says what each picture has to show. All of them were made again on 25 December 2026, except these:

- to be made again, by hand: `store.png` (the Store looks different now) and `friends.png` (the lines under the title);
- `hero.gif`, `hero.mp4` and the video of the site: still right but for two words in the hint bar (`Enter` says "Play" now, the key for "Actions" is
  `Shift F10`) and three more covers in the row. Make them again when the look of Home changes: every version adds some 17 MB to the repository.

| file | what it shows |
|---|---|
| `home.png` | Home: big art of the selected game, one row of covers, play time, Play button |
| `game.png` | Game page: logo, background, Play, play time, size, launcher |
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
