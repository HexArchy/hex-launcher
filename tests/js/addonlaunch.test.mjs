// What a press on something of an add-on may lead to: a program only after a yes, a refused link never. Run: npm test (node only).
import test from 'node:test';
import assert from 'node:assert/strict';
import { registerHooks } from 'node:module';

const x = (globalThis.hexLaunch = { calls: [], asked: [], toasts: [], played: [], games: new Map(), state: { addons: [{ id: 'a', name: 'Hex', enabled: true, permissions: [], contributes: {} }], addonSections: {} } });
Object.assign(globalThis, { location: { protocol: 'http:' }, window: { addEventListener() {} } });
const none = (...names) => names.map((n) => `export const ${n} = () => {};`).join('');
const G = 'const x = globalThis.hexLaunch;';
const STUBS = {
  './ipc.js': G + 'export const isTauri = false; export const api = { addonsLaunch: async (id, l, yes) => { x.calls.push(!!yes); if (l.refused) throw { code: "link_refused", message: "no" }; if (l.exe && !yes) throw "needs_confirm:" + l.exe; }, addonsSanitizeRich: async (id, kind, v) => v };',
  './state.js': G + 'export const state = x.state; export const gameById = (id) => x.games.get(id);' + none('set', 'composeGames', 'registerHomeRows', 'isAddonRow'),
  './edits.js': none('storeTitle'),
  './i18n.js': 'export const lang = () => "en"; export const t = (k, v) => k + (v && v.n ? "(" + v.n + ")" : "");',
  './parts/toast.js': G + 'export const toast = (m) => x.toasts.push(m);',
  './parts/quiet.js': 'export const everySeen = () => () => {};',
  // like the real menu: it closes, and says so, before the chosen item runs
  './parts/menu.js': G + 'export const openMenu = (at, list, o) => { x.menu = { title: o.title, labels: list.map((i) => i.label), pick: (n) => { o.onclose(); if (n !== null) list[n].run(); } }; };',
  './addonstores.js': none('storeGames', 'storesOf', 'activateStoreGame', 'forgetStores'),
  './addonevents.js': none('bindAddonEvents'),
  './addondev.js': none('bootDev'),
  './addonupdates.js': none('loadUpdates', 'bootUpdates'),
  '../mockaddons.js': G + 'export const mockHandle = async (id, method) => { x.asked.push(method); return {}; };',
  './actions.js': G + 'export const play = (id) => x.played.push(id);',
};
registerHooks({ resolve: (s, ctx, next) => (STUBS[s] && ctx.parentURL.endsWith('/js/addons.js') ? { url: 'data:text/javascript,' + encodeURIComponent(STUBS[s]), shortCircuit: true } : next(s, ctx)) });
const { openTarget, follow, activateAddonGame, runLaunchHooks, gamePanels, toGame } = await import('../../crates/hex-app/ui/js/addons.js');
const tick = () => new Promise((r) => setTimeout(r, 5));
test.beforeEach(() => { x.calls = []; x.toasts = []; x.played = []; });

test('a program starts after a yes, and only then', async () => {
  for (const [pick, calls] of [[1, [false, true]], [0, [false]], [null, [false]]]) {
    x.calls = [];
    const done = openTarget('a', { exe: 'C:\\G\\x.exe -one' });
    await tick();
    assert.ok(x.menu.title.includes('addon.exe.ask(Hex)') && x.menu.title.includes('C:\\G\\x.exe -one'), 'whose it is and the whole command');
    assert.equal(x.menu.labels[0], 'ask.cancel', 'the first choice is no');
    x.menu.pick(pick);
    await done;
    assert.deepEqual(x.calls, calls);
  }
});

test('a refused link says so and opens nothing', async () => {
  await activateAddonGame({ addon: { id: 'a', kind: 'home', launch: null, refused: true } });
  await activateAddonGame({ addon: { id: 'a', kind: 'home', launch: { refused: 1 } } });
  assert.deepEqual(x.toasts, ['addon.linkRefused', 'addon.linkRefused']);
});

test('play starts an installed game, never an install, and a message says it is an add-on', async () => {
  x.games = new Map([['s:1', { id: 's:1', installed: true }], ['s:2', { id: 's:2', installed: false }], ['s:3', { id: 's:3', installed: true, hidden: true }]]);
  for (const play of ['s:1', 's:2', 's:3', 's:4']) await follow('a', { play });
  assert.deepEqual(x.played, ['s:1']);
  assert.deepEqual(x.toasts, ['addon.noGame', 'addon.noGame', 'addon.noGame']);
  await follow('a', { toast: 'Sign in' });
  assert.equal(x.toasts.pop(), 'addon.from(Hex) · Sign in');
});

test('a hidden game is not there for an add-on: no hook, no panel, no metadata, no tile of it', async () => {
  const permissions = ['launch.hooks', 'game.panels', 'metadata', 'games.read'].map((name) => ({ name, granted: true }));
  const contributes = { launchHooks: [{ id: 'k', when: 'before' }], gamePanels: [{ id: 'p', title: 'P' }], metadata: [{ id: 'm', title: 'M' }] };
  const a = { id: 'h', name: 'H', enabled: true, hasEntry: true, permissions, contributes };
  const was = x.state.addons;
  x.state.addons = [a];
  x.games = new Map([['s:1', { id: 's:1', title: 'Seen', installed: true }], ['s:3', { id: 's:3', title: 'Secret', installed: true, hidden: true }]]);
  const ask = async (id) => { x.asked = []; await runLaunchHooks('before', x.games.get(id)); await gamePanels(x.games.get(id)); return x.asked; };
  assert.deepEqual(await ask('s:1'), ['launch.before', 'game.panel', 'metadata.get']);
  assert.deepEqual(await ask('s:3'), []);
  assert.equal(toGame(a, 'home', 's', { id: 'i', title: 'T', game: 's:1' }).id, 's:1');
  assert.equal(toGame(a, 'home', 's', { id: 'i', title: 'T', game: 's:3' }).id, 'addon:h:home:s:i', 'its own tile, as for a game that is not in the library');
  x.state.addons = was;
});
