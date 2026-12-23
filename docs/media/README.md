# Screenshots and media for the README

The READMEs reference these files: 1920x1080 PNG, English UI, no personal names, no real account data, no real paths. Keep each under about 1 MB.

`node tools/site/shots.mjs <built site> [name ...]` makes all of them except `store.png` and `friends.png`, headless, from the site's demo (open-source games) and
the launcher's own mock data; the app is not started. `<built site>` is the output of `tools/build-site.ps1`. Look at every picture before you commit it.
`store.png` and `friends.png` are older captures: their screens show covers of commercial games.

| file | what it shows |
|---|---|
| `home.png` | Home: big art of the selected game, one row of covers, play time, Play button |
| `game.png` | Game page: logo, background, Play, play time, trophies strip |
| `library.png` | Library grid with the filter summary line |
| `gallery.png` | Screenshots and clips |
| `downloads.png` | Downloads: one queue for all stores |
| `store.png` | Store tab: free games and deals rows |
| `trophies.png` | Trophies screen with rarity tiers |
| `friends.png` | Friends list with online status |
| `stats.png` | Monthly stats with the month picker |
| `addons.png` | Settings > Addons: a few rows with switches |
| `mcp.png` | Settings > MCP: the switch, the client config and the audit list |
| `gamepad.png` | Home with gamepad button hints in the bottom bar |
| `wizard.png` | First-run wizard, launchers step |
| `hero.gif`, `hero.mp4` | the README hero: the live demo of the site, Play, the launch, a game, the return. Made by `tools/site/media.mjs`; the GIF stays under 8 MB |
| `social-preview.png` | 1280x640 social preview (the build copies it to the site as og.png); upload it in the repository settings |
