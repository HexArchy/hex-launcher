// Something happened, and Hex waits for no answer. The names are in "contributes.events" of hexaddon.json: game.started, game.stopped,
// library.changed, download.changed. Between two events the script may have been started anew: what has to last goes into hex.storage.
hex.events.on('game.stopped', async ({ game, seconds }) => {
  if (!game) return; // the user did not allow "games.read": a game ended, and nobody says which

  // all games in one value: an id is not always a valid key, and there are 128 keys at most
  const played = await hex.storage.get('played', {});
  played[game.id] = (played[game.id] ?? 0) + seconds;
  await hex.storage.set('played', played);

  if (seconds < 60) return;
  await hex.notify(game.title, Math.round(seconds / 60) + ' min now, ' + (played[game.id] / 3600).toFixed(1) + ' h since this add-on is here');
});
