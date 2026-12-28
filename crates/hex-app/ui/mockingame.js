// Mock of Hex's own overlay (src/overlay/ingame.rs). Design-time: &ingame (the trial is answered; without the flag nothing is offered, as in the app),
// &discord (its call is connected), &dcshared (Hex has an application of its own at Discord), &dcshut (which does not let this account in), &ingameoff (switched off), &ingameon (with its counter), with #...&frames also the counter; &guarded (the game on the page has a protection against cheating).
const flag = (k) => typeof location !== 'undefined' && location.hash.includes('&' + k);

export function makeIngameCommands() {
  const p = { on: !flag('ingameoff'), call: 'both', counter: flag('ingameon'), corner: 'topLeft', rest: false }, games = new Map();
  const OURS = flag('dcshared') ? '111111111111111111' : '';
  let app = flag('discord') ? '123456789012345678' : '';
  const dc = () => ({ linked: !!app, stale: false, app: app === OURS ? '' : app, shared: flag('dcshared') });
  const view = () => ({ offered: flag('ingame'), middle: true, ...p, counter: flag('frames') ? p.counter : null });
  const game = (id) => {
    const guarded = flag('guarded') || id.startsWith('riot:'), choice = games.has(id) ? games.get(id) : null;
    return { offered: flag('ingame') && (!guarded || (choice ?? p.on)), guarded, choice, all: p.on };
  };
  return {
    ingame_view: async () => view(),
    ingame_set: async ({ change }) => { if (!flag('ingame')) throw 'not here'; for (const [k, v] of Object.entries(change)) if (v != null) p[k] = v; return view(); },
    discord_view: async () => dc(),
    discord_page: async () => {},
    discord_link: async ({ app: own }) => { const id = own || OURS; if (!/^\d{17,20}$/.test(id)) throw 'number'; await new Promise((r) => setTimeout(r, 1200)); if (!own && flag('dcshut')) throw 'application'; app = id; return dc(); },
    discord_cancel: async () => {},
    discord_unlink: async () => { app = ''; return dc(); },
    ingame_game: async ({ id }) => game(id),
    ingame_game_set: async ({ id, choice }) => { if (choice == null) games.delete(id); else games.set(id, choice); return game(id); },
  };
}
