// Every sample add-on and the template run in the real sandbox runtime and answer everything their manifest promises. Then the sandbox
// against add-ons that misbehave. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { sandbox, samples, stopAll, LIBRARY } from './helpers/sandbox.mjs';

test.afterEach(stopAll);

const GAME = { id: 'steam:10', title: 'Ten', source: 'steam', installed: true };
const items = (v) => (Array.isArray(v) ? v : v && v.items);
const ID = /^[A-Za-z0-9._:-]{1,64}$/;

function goodList(list, what, { launch = false, max = 30 } = {}) {
  assert.ok(Array.isArray(list) && list.length > 0 && list.length <= max, what + ': a list with something in it');
  assert.equal(new Set(list.map((x) => x.id)).size, list.length, what + ': every id once');
  for (const x of list) {
    assert.match(x.id, ID, what);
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
async function askAll(box, m) {
  const c = m.contributes || {};
  for (const s of c.homeSections || []) {
    const list = items(await box.invoke('home.section', { section: s.id }));
    goodList(list, 'home.section');
    for (const it of list) if (!it.launch && !it.game) goodAction(await box.invoke('tile.activate', { section: s.id, item: it.id }), 'tile.activate');
  }
  for (const s of c.librarySources || []) goodList(items(await box.invoke('library.games', { source: s.id })), 'library.games', { launch: true, max: 500 });
  for (const a of c.gameActions || []) goodAction(await box.invoke('game.action', { action: a.id, game: GAME }), 'game.action');
  for (const p of c.gamePanels || []) assert.ok((await box.invoke('game.panel', { panel: p.id, game: GAME })).ui.type, 'game.panel');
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

for (const s of samples()) {
  test('sample ' + s.name + ' runs', { skip: !s.code && 'no code in it' }, async () => {
    const box = sandbox(s.manifest, s.code, { texts: s.texts });
    try {
      await box.ready();
      await askAll(box, s.manifest);
      await box.ping();   // everything sent before it has arrived
      assert.deepEqual(box.refused, [], 'calls the gate would refuse');
      assert.deepEqual(box.logs.filter((l) => l.level === 'error'), []);
      assert.equal(box.dead, null);
      for (const st of (s.manifest.contributes || {}).stores || []) await useStore(box, st);
    } finally { box.stop(); }
  });
}

/** The life of a game in a store: every declared action, in an order a user could press them. */
async function useStore(box, st) {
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

// ---------------------------------------------------------------- add-ons that misbehave

const m1 = { apiVersion: 1, version: '1.0.0', permissions: ['games.read', 'storage'], contributes: {} };
const m2 = { ...m1, apiVersion: 2 };
async function boot(m, code, opt) { const box = sandbox(m, code, opt); try { await box.ready(); } catch { /* the test looks at .dead */ } return box; }

test('a broken script does not start, and says why', async () => {
  for (const [code, why] of [['hex.on("home.sections", () => [])', /unknown handler home\.sections/], ['nope();', /nope is not defined/], ['const x = ;', /Unexpected token/]]) {
    const box = await boot(m2, code);
    assert.match(String(box.dead), why);
    box.stop();
  }
});

test('API 2 calls tell an API 1 add-on what to change', async () => {
  const code = `hex.on('command.run', async ({ command }) => {
    const f = { refresh: () => hex.refresh(), get: () => hex.games.get('steam:10'), log: () => hex.log.info('x'), perms: () => hex.permissions.has('storage'), on: () => hex.events.on('game.started', () => {}) }[command];
    try { await f(); return { toast: 'worked' }; } catch (e) { return { toast: e.code + ': ' + e.message }; }
  });
  hex.on('task.run', async () => ({ kept: await hex.storage.get('none', 5), api: hex.apiVersion }));`;
  const box = await boot(m1, code);
  for (const command of ['refresh', 'get', 'log', 'perms', 'on']) assert.match((await box.invoke('command.run', { command })).toast, /^api_version: hex\..* needs API 2: write "apiVersion": 2/, command);
  assert.deepEqual(await box.invoke('task.run'), { kept: null, api: 1 }, 'what 0.4.9 answered');
  box.stop();
  const two = await boot(m2, code);
  for (const command of ['refresh', 'get', 'log', 'perms']) assert.equal((await two.invoke('command.run', { command })).toast, 'worked', command);
  assert.deepEqual(await two.invoke('task.run'), { kept: 5, api: 2 });
  two.stop();
});

test('an endless loop stops answering the watchdog, the host stays alive', async () => {
  const box = await boot(m2, 'hex.on("command.run", () => { for (;;); });');
  assert.equal(await box.ping(), true);
  box.invoke('command.run', { command: 'a' }).catch(() => {});
  await assert.rejects(box.ping(500), /no answer/);
  box.stop();
});

test('a flood of messages and a huge answer end the add-on', async () => {
  const flood = await boot(m2, 'hex.on("command.run", () => { for (let i = 0; i < 5000; i++) self.postMessage({ t: "pong" }); });');
  await assert.rejects(flood.invoke('command.run', { command: 'a' }), /messages in one second/);
  const huge = await boot(m2, 'hex.on("command.run", () => "x".repeat(20 * 1024 * 1024));');
  await assert.rejects(huge.invoke('command.run', { command: 'a' }), /16 MB/);
  const chatty = await boot(m2, 'hex.on("command.run", () => { for (let i = 0; i < 5000; i++) console.log(i); return { toast: "alive" }; });');
  assert.equal((await chatty.invoke('command.run', { command: 'a' })).toast, 'alive');
  assert.ok(chatty.logs.length <= 400);
  chatty.stop();
});

test('no way to the network, and no message kinds of its own', async () => {
  const box = await boot(m2, `hex.on('command.run', () => { self.postMessage({ t: 'frame' }); self.postMessage({ t: 'boot', code: '1' }); return [typeof fetch, typeof XMLHttpRequest, typeof WebSocket, typeof Worker, typeof importScripts]; });`);
  assert.deepEqual(await box.invoke('command.run', { command: 'a' }), Array(5).fill('undefined'));
  assert.equal(box.dead, null);
  box.stop();
});
