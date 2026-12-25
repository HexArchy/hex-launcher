// An item in Manage game. The answer says what happens: { toast }, { launch: { url } }, { play: '<id of a game>' }, or nothing.
hex.on('game.action', async ({ action, game }) => ({
  launch: { url: 'https://en.wikipedia.org/w/index.php?search=' + encodeURIComponent(game.title + ' video game') },
}));

// A button on the page of the add-on in Settings.
hex.on('command.run', async ({ command }) => {
  const games = (await hex.games.list()).filter((g) => g.installed);
  if (!games.length) return { toast: 'Install a game first' };
  return { play: games[Math.floor(Math.random() * games.length)].id };
});
