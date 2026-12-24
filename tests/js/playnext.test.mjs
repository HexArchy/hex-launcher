// "Play next": the order of the list, taking a game out and bringing it back to its place. Run: npm test (node only).
import test from 'node:test';
import assert from 'node:assert/strict';
import { registerHooks } from 'node:module';

globalThis.location = { hash: '', search: '' };
const { placeNext: mockPlace } = await import('../../crates/hex-app/ui/mockplay.js');
const x = (globalThis.hexNext = { state: { games: [], undo: null }, toasts: [], fail: null });
x.set = (id, on, before) => { if (x.fail) throw x.fail; mockPlace(x.state.games, id, on, before); };
const G = 'const x = globalThis.hexNext;';
const STUBS = {
  './ipc.js': G + 'export const api = { setPlayNext: async (id, on, before) => x.set(id, on, before) };',
  './state.js': G + 'export const state = x.state; export const gameById = (id) => x.state.games.find((g) => g.id === id);',
  './i18n.js': 'export const t = (k, v) => k + (v && v.t ? ":" + v.t : "");',
  './parts/toast.js': G + 'export const toast = (m) => x.toasts.push(m);',
  './undo.js': G + 'export const offerUndo = (text, how) => { x.toasts.push(text); x.state.undo = how; };',
};
registerHooks({ resolve: (s, ctx, next) => (STUBS[s] && /\/js\/(playnext|nextlist)\.js$/.test(ctx.parentURL) ? { url: 'data:text/javascript,' + encodeURIComponent(STUBS[s]), shortCircuit: true } : next(s, ctx)) });
const { nextGames, addNext, removeNext, placeNext } = await import('../../crates/hex-app/ui/js/playnext.js');

const ids = () => nextGames().map((g) => g.id).join('');
const start = (n, more = 2) => { x.state.games = [...'abcdefghijklmnop'].slice(0, n + more).map((id, i) => ({ id, title: id.toUpperCase(), hidden: false, playNext: i < n ? (i + 1) * 10 : null })); x.toasts = []; x.fail = null; };

test('sorted by place; hidden games and games without a place are not in it', () => {
  start(4);
  x.state.games[1].hidden = true;
  x.state.games[3].playNext = 5;
  assert.equal(ids(), 'dac');
  x.state.games[0].playNext = x.state.games[2].playNext;   // two PCs gave the same place
  assert.equal(ids(), 'dac');
});

test('a removed game comes back to its place', async () => {
  for (const id of ['a', 'b', 'd']) {
    start(4);
    await removeNext(id);
    assert.ok(!ids().includes(id));
    await x.state.undo.run();
    assert.equal(ids(), 'abcd');
  }
});

test('a full list says so and stays as it was', async () => {
  start(10);
  await addNext('k');
  assert.equal(ids(), 'abcdefghij');
  assert.deepEqual(x.toasts, ['nx.full']);
  assert.equal(await placeNext('j', 'a'), true, 'moving is always possible');
  assert.equal(ids(), 'jabcdefghi');
});

test('a failure is told', async () => {
  start(2);
  x.fail = new Error('disk');
  const log = console.error; console.error = () => {};
  try { assert.equal(await placeNext('b', 'a'), false); await removeNext('a'); } finally { console.error = log; }
  assert.deepEqual(x.toasts, ['nx.fail', 'nx.fail']);
  assert.equal(ids(), 'ab');
});
