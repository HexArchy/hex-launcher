const STATES = [['new', 'Not started'], ['playing', 'Playing'], ['done', 'Done']];

// A block in Manage game. Hex asks when that page opens, and again with `action`, the id of a button, when the user presses one.
hex.on('game.panel', async ({ game, action }) => {
  if (!game.installed) return null; // nothing to say about this game: no block

  if (action) await hex.storage.set(game.id, action);
  const state = await hex.storage.get(game.id, 'new');

  /** @type {HexNode[]} */
  const buttons = STATES.filter(([id]) => id !== state).map(([id, name]) => ({ type: 'button', id, label: 'Mark as: ' + name }));
  return {
    ui: {
      type: 'stack',
      children: [{ type: 'row', label: game.title, value: STATES.find(([id]) => id === state)[1] }, ...buttons],
    },
  };
});
