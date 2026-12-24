// Mock of Hex's own overlay (src/overlay/ingame.rs). Design-time: &ingame (the trial is answered; without the flag nothing is offered, as in the app),
// &ingameon (switched on), with #...&frames also the counter.
const flag = (k) => typeof location !== 'undefined' && location.hash.includes('&' + k);

export function makeIngameCommands() {
  const p = { on: flag('ingameon'), call: 'both', counter: flag('ingameon'), corner: 'topLeft' }, games = new Map();
  const view = () => ({ offered: flag('ingame'), ...p, counter: flag('frames') ? p.counter : null });
  const game = (id) => ({ offered: flag('ingame') && !id.startsWith('riot:'), choice: games.has(id) ? games.get(id) : null, all: p.on });
  return {
    ingame_view: async () => view(),
    ingame_set: async ({ change }) => { if (!flag('ingame')) throw 'not here'; Object.assign(p, change); return view(); },
    ingame_game: async ({ id }) => game(id),
    ingame_game_set: async ({ id, choice }) => { if (choice == null) games.delete(id); else games.set(id, choice); return game(id); },
  };
}
