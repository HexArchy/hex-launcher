// Random game: a row on Home with a few random games from the library.
// Runs in a sandbox: the only way out is the `hex` object. Needs the permissions listed in hexaddon.json.

function shuffle(list) {
  const a = list.slice();
  for (let i = a.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1));
    [a[i], a[j]] = [a[j], a[i]];
  }
  return a;
}

// Hex asks for the row at start, after a change of the add-on, its settings or its permissions, and when Settings > Add-ons opens. It
// keeps the answer in between, so opening Home does not shuffle again. `game` points at a real library game: Hex shows it with its own art
// and plays it when the tile is chosen, so this addon never needs to touch art or launch commands.
hex.on('home.section', async () => {
  const { count, installedOnly } = await hex.settings.get();
  const games = await hex.games.list();
  const pool = games.filter((g) => !installedOnly || g.installed);
  const picks = shuffle(pool).slice(0, count);
  await hex.storage.set('last', picks.map((g) => g.id));   // storage is private to this addon and has a quota
  return { items: picks.map((g) => ({ id: g.id, title: g.title, game: g.id })) };
});
