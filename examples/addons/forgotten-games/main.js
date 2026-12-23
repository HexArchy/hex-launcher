// Forgotten games: a Home row built from the library, refreshed when a game ends.

hex.on('home.section', async () => {
  const { days } = await hex.settings.get();
  const limit = Date.now() / 1000 - days * 86400;
  const games = await hex.games.list();
  return games
    .filter((g) => g.installed && g.lastPlayed && g.lastPlayed < limit)
    .sort((a, b) => a.lastPlayed - b.lastPlayed)
    .slice(0, 12)
    .map((g) => ({ id: g.id, title: g.title, game: g.id }));   // `game`: Hex shows the real game with its own art
});

// The game that just ended is not forgotten any more.
hex.events.on('game.stopped', () => hex.refresh());
