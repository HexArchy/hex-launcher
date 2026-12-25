// The tile row of Home: how many games stand before the library, which ones, and what happens to a game that has no tile there. Run: npm test (node only).
import test from 'node:test';
import assert from 'node:assert/strict';
import { app } from './helpers/dom.mjs';

location.hash = '#home/0';
globalThis.ResizeObserver ||= class { observe() {} };
Object.getPrototypeOf(app).animate = () => ({ cancel() {} });
const NOW = Math.floor(Date.now() / 1000), DAY = 86400;
const game = (id, more = {}) => ({ id, source: 'steam', title: id, installed: true, playtimeSecs: 0, lastPlayed: null, addedAt: null, hidden: false, collections: [], copies: [], heroes: [], ...more });
const lib = (games) => ({ games, launchers: [{ source: 'steam', installed: true, gameCount: games.length }], collections: [], smart: [] });
const listeners = new Map();
globalThis.__TAURI__ = {
  core: { invoke: async () => null },
  event: { listen: async (ev, fn) => { listeners.set(ev, [...(listeners.get(ev) || []), fn]); return () => {}; } },
};
const send = (ev, payload) => (listeners.get(ev) || []).forEach((f) => f({ payload }));
const wait = (ms = 5) => new Promise((r) => { setTimeout(r, ms); });

const { state, set, setLibrary, homeGames, homeLeft, libraryCount, SPECIAL_LIB } = await import('../../crates/hex-app/ui/js/state.js');
const { bindBackendEvents } = await import('../../crates/hex-app/ui/js/actions.js');
const { mountHome } = await import('../../crates/hex-app/ui/js/views/home.js');
bindBackendEvents();
const root = document.createElement('div');
app.append(root);
const home = mountHome(root);
const order = () => homeGames().map((g) => g.id);
const tiles = () => root.querySelectorAll('.tile').length;
/** g0 was played last, then g1, ... */
const many = (n, more = () => ({})) => Array.from({ length: n }, (_, i) => game('g' + i, { lastPlayed: NOW - (i + 1) * DAY, ...more(i) }));
const pin = (...ids) => set({ settings: { ...state.settings, homePins: ids } });
async function open(games, focus = null) { set({ startedAt: {}, running: {}, homeMove: null, focusId: null, lastGameId: null, screen: 'home' }); setLibrary(lib(games)); await wait(); if (focus) { set({ focusId: focus, lastGameId: focus }); await wait(); } }

test('fourteen games at most, the library right behind them, and it says how many more there are', async () => {
  pin();
  await open([...many(30), game('owned', { installed: false }), game('secret', { hidden: true })]);
  assert.deepEqual(order(), many(14).map((g) => g.id));
  assert.equal(tiles(), 15);
  for (let i = 0; i < 14; i++) { assert.notEqual(state.focusId, SPECIAL_LIB); home.command('right'); }
  assert.equal(state.focusId, SPECIAL_LIB, 'fourteen steps');
  assert.equal(homeLeft(), 17, 'what is not installed is in the library too, what is hidden is not');
  home.command('first'); assert.equal(state.focusId, 'g0');
  home.command('last'); assert.equal(state.focusId, SPECIAL_LIB);
});

test('a tiny library, one with nothing installed and none at all', async () => {
  pin();
  await open(many(3));
  assert.deepEqual([order().length, homeLeft(), libraryCount(), tiles()], [3, 0, 3, 4]);
  await open(many(20, () => ({ installed: false })));
  assert.deepEqual([order().length, homeLeft()], [14, 6]);
  await open([]);
  assert.deepEqual([order().length, state.focusId], [0, SPECIAL_LIB]);
});

test('pinned games always stay, and the game that was started has a tile behind them', async () => {
  const pins = many(30).slice(10).map((g) => g.id);
  pin(...pins);
  await open(many(30));
  assert.deepEqual(order(), pins, 'twenty of them');
  send('game-state', { id: 'g3', state: 'running' });
  assert.deepEqual(order(), [...pins, 'g3']);
  pin(...pins.slice(0, 5));
  assert.equal(order().length, 14);
  assert.deepEqual(order().slice(0, 7), [...pins.slice(0, 5), 'g3', 'g0']);
});

test('what was just installed comes right after the game played last, however old the game is', async () => {
  pin();
  await open([...many(30), game('bought long ago', { installedAt: NOW - 60 }), game('new', { addedAt: NOW - 2 * DAY + 60 }), game('back again', { lastPlayed: NOW - 900 * DAY, installedAt: NOW - 30 }), game('old news', { installedAt: NOW - 20 * DAY })]);
  assert.deepEqual(order().slice(0, 5), ['g0', 'back again', 'bought long ago', 'new', 'g1']);
  assert.ok(!order().includes('old news'));
});

test('a game without a tile gets one when it is asked for, and keeps it', async () => {
  pin();
  await open(many(30));
  set({ focusId: 'g25', lastGameId: 'g25' }); await wait();   // "What to play?", a shortcut on the desktop
  assert.deepEqual([order()[0], order().length, home.focusedGame().id], ['g25', 14, 'g25']);
  home.command('right'); await wait();
  assert.deepEqual([state.focusId, order()[0]], ['g0', 'g25']);
  // started from its launcher, not by Hex
  await open(many(30));
  send('game-state', { id: 'g20', state: 'running', outside: true }); await wait();
  assert.equal(order()[0], 'g20');
  send('game-state', { id: 'g20', state: 'stopped', outside: true }); await wait();
  assert.equal(order()[0], 'g20', 'it does not vanish before its session is saved');
  // one that has a tile stays where it is
  const was = order();
  send('game-state', { id: 'g5', state: 'running', outside: true });
  assert.deepEqual(order(), was);
  send('game-state', { id: 'g5', state: 'stopped', outside: true });
  // a hidden game is not brought here
  await open([...many(20), game('secret', { hidden: true })]);
  set({ focusId: 'secret' }); await wait();
  assert.ok(!order().includes('secret'));
});

test('the tile under the focus goes away: the focus stays beside it', async () => {
  pin('g0', 'g1', 'g29');
  await open(many(30), 'g29');
  pin('g0', 'g1'); await wait();   // unpinned, and too long ago to stay
  assert.ok(!order().includes('g29'));
  assert.equal(state.focusId, 'g2');
  pin();
  await open(many(8), 'g7');
  setLibrary(lib(many(7))); await wait();
  assert.equal(state.focusId, 'g6', 'the last one: the one before it');
});

test('a step along the row does not sort the library again', async () => {
  pin();
  let reads = 0;
  await open(many(300).map((g) => { const at = g.lastPlayed; return Object.defineProperty(g, 'lastPlayed', { enumerable: true, get: () => { reads++; return at; } }); }), 'g0');
  reads = 0;
  for (let i = 0; i < 14; i++) { home.command('right'); await wait(0); }
  assert.equal(state.focusId, SPECIAL_LIB);
  assert.ok(reads < 300, `${reads} reads for fourteen steps`);
});
