// A row on Home with library games that were played only for a short time.

const MAX_TILES = 30; // Hex shows no more in one row
const TILE_ID = /^[A-Za-z0-9._:-]{1,64}$/; // a game with another id cannot be named in a tile

const t = hex.i18n.t;

// Hex asks again by itself after a change of a setting, so it is enough to read the settings here each time.
hex.on('home.section', async () => {
  const { maxHours, installedOnly } = await hex.settings.get();

  const games = (await hex.games.list())
    .filter((game) => TILE_ID.test(game.id))
    .filter((game) => game.installed || !installedOnly)
    .filter((game) => game.playtimeSeconds <= maxHours * 3600)
    .sort((a, b) => a.playtimeSeconds - b.playtimeSeconds || a.title.localeCompare(b.title))
    .slice(0, MAX_TILES);

  if (!games.length) {
    return [{ id: 'empty', title: await t('empty', { hours: maxHours }), subtitle: await t('emptyHint') }];
  }
  // `game` makes Hex draw the game with its own picture and start it when it is pressed.
  return Promise.all(games.map(async (game) => ({
    id: game.id,
    title: game.title,
    subtitle: game.playtimeSeconds > 0
      ? await t('played', { minutes: Math.ceil(game.playtimeSeconds / 60) })
      : await t('never'),
    game: game.id,
  })));
});

// Only the "nothing found" tile has no game behind it. Pressing it does nothing.
hex.on('tile.activate', () => null);
