// Asks an add-on for everything its manifest promises, the way Hex does, and checks the answers. Used by the tests of the samples and by
// `hex-addon test` (crates/hex-addon-cli), which carries this file inside.
import assert from 'node:assert/strict';
import { LIBRARY } from './sandbox.mjs';

const GAME = { id: 'steam:10', title: 'Ten', source: 'steam', installed: true };
const items = (v) => (Array.isArray(v) ? v : v && v.items);
const ID = /^[A-Za-z0-9._:-]{1,64}$/;

function goodList(list, what, { launch = false, max = 30 } = {}) {
  assert.ok(Array.isArray(list) && list.length > 0 && list.length <= max, what + ': a list with something in it');
  assert.equal(new Set(list.map((x) => x.id)).size, list.length, what + ': every id once');
  for (const x of list) {
    assert.match(String(x.id), ID, `${what}: "${x.id}" is not an id: letters, digits, . _ : - and up to 64 of them`);
    assert.ok(typeof x.title === 'string' && x.title.trim() && x.title.length <= 80, what + ': a title');
    if (launch) assert.ok(x.launch, what + ': a launch');
    if (x.game) assert.ok(LIBRARY.some((g) => g.id === x.game), what + ': a game of the library');
  }
}
function goodAction(v, what) {
  if (v === undefined || v === null) return;
  for (const k of Object.keys(v)) assert.ok(['toast', 'launch', 'play'].includes(k), what + ': unknown answer ' + k);
  if (v.launch) assert.match(v.launch.url || v.launch.exe, /^(https:\/\/|[A-Z]:\\|\/)/, what);
}

/** Asks for all the manifest names, the way Hex does. */
export async function askAll(box, m) {
  const c = m.contributes || {};
  for (const s of c.homeSections || []) {
    const list = items(await box.invoke('home.section', { section: s.id }));
    goodList(list, 'home.section');
    for (const it of list) if (!it.launch && !it.game) goodAction(await box.invoke('tile.activate', { section: s.id, item: it.id }), 'tile.activate');
  }
  for (const s of c.librarySources || []) goodList(items(await box.invoke('library.games', { source: s.id })), 'library.games', { launch: true, max: 500 });
  for (const a of c.gameActions || []) goodAction(await box.invoke('game.action', { action: a.id, game: GAME }), 'game.action');
  for (const p of c.gamePanels || []) { const v = await box.invoke('game.panel', { panel: p.id, game: GAME }); if (v != null) assert.ok(v.ui && v.ui.type, 'game.panel answers { ui: { type: ... } }, or null when there is nothing to show'); }
  for (const s of (c.storeSources || []).filter((x) => x.kind === 'deals')) goodList(items(await box.invoke('store.data', { source: s.id })), 'store.data', { max: 60 });
  for (const p of c.metadata || []) assert.ok(await box.invoke('metadata.get', { provider: p.id, game: GAME }), 'metadata.get');
  for (const h of c.launchHooks || []) goodAction(await box.invoke('launch.' + h.when, { hook: h.id, game: GAME }), 'launch.' + h.when);
  for (const x of c.commands || []) goodAction(await box.invoke('command.run', { command: x.id }), 'command.run');
  for (const x of c.tasks || []) await box.invoke('task.run', { task: x.id });
  for (const provider of m.overrides || []) {
    const caps = c.provider.capabilities;
    if (caps.includes('library')) {
      const list = items(await box.invoke('provider.library', { provider }));
      goodList(list, 'provider.library', { max: 1000 });
      if (caps.includes('launch')) for (const g of list) { const r = await box.invoke('provider.launch', { provider, game: g.id }); assert.ok(r.launch, 'provider.launch'); goodAction(r, 'provider.launch'); }
    } else if (caps.includes('art')) assert.ok(await box.invoke('provider.art', { provider, game: { id: GAME.id, title: GAME.title } }), 'provider.art');
  }
  for (const name of c.events || []) box.event(name, name.startsWith('game.') ? { game: GAME, seconds: 60 } : { total: 3, installed: 2 });
}

/** The life of a game in a store: every declared action, in an order a user could press them. */
export async function useStore(box, st) {
  const ask = (what, q = {}) => box.invoke('store.' + what, { store: st.id, ...q });
  const has = (c) => st.capabilities.includes(c), target = { drive: 'D:', freeBytes: 1e12 };
  const games = items(await ask('library'));
  goodList(games, 'store.library', { max: 1000 });
  const state = async (game) => (items(await ask('downloads')).find((d) => d.game === game) || {}).state;
  const free = games.find((g) => !g.installed), own = games.find((g) => g.installed);
  if (has('install')) goodAction(await ask('install', { game: free.id, target }), 'store.install');
  if (has('progress')) assert.equal(await state(free.id), 'downloading');
  if (has('pause')) { await ask('pause', { game: free.id }); assert.equal(await state(free.id), 'paused'); await ask('resume', { game: free.id }); assert.equal(await state(free.id), 'downloading'); }
  if (has('cancel')) { await ask('cancel', { game: free.id }); assert.equal(await state(free.id), undefined); }
  if (has('launch')) goodAction(await ask('launch', { game: own.id }), 'store.launch');
  if (has('update')) {
    assert.ok(own.updateAvailable, 'something to update');
    await ask('update', { game: own.id });
    for (let i = 0; i < 40 && await state(own.id) !== 'done'; i++) await new Promise((r) => setTimeout(r, 100));
    assert.equal(await state(own.id), 'done');
    assert.equal(items(await ask('library')).find((g) => g.id === own.id).updateAvailable, false);
  }
  if (has('move')) await ask('move', { game: own.id, target });
  if (has('uninstall')) { goodAction(await ask('uninstall', { game: own.id }), 'store.uninstall'); assert.equal(items(await ask('library')).find((g) => g.id === own.id).installed, false); }
}
