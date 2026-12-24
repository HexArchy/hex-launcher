// What a changed library costs the page, and what it shows meanwhile: the row of Home, a hidden Home, the answers of a scan. Run: npm test (node only).
import test from 'node:test';
import assert from 'node:assert/strict';
import { app } from './helpers/dom.mjs';

location.hash = '#home/0';
globalThis.ResizeObserver ||= class { observe() {} };
Object.getPrototypeOf(app).animate = () => ({ cancel() {} });
const game = (id, more = {}) => ({ id, source: 'steam', title: id, installed: true, playtimeSecs: 0, lastPlayed: null, addedAt: null, hidden: false, collections: [], copies: [], heroes: [], ...more });
const lib = (games) => ({ games, launchers: [{ source: 'steam', installed: true, gameCount: games.length }], collections: [], smart: [] });
const listeners = new Map(), calls = [];
let answer = () => null;
globalThis.__TAURI__ = {
  core: { invoke: async (cmd) => { calls.push(cmd); return answer(cmd); } },
  event: { listen: async (ev, fn) => { listeners.set(ev, [...(listeners.get(ev) || []), fn]); return () => {}; } },
};
const send = (ev, payload) => (listeners.get(ev) || []).forEach((f) => f({ payload }));
const wait = (ms = 5) => new Promise((r) => { setTimeout(r, ms); });

const { state, set, setLibrary, homeGames } = await import('../../crates/hex-app/ui/js/state.js');
const { refresh, rescanLaunchers, bindBackendEvents } = await import('../../crates/hex-app/ui/js/actions.js');
const { loadGenres } = await import('../../crates/hex-app/ui/js/libdata.js');
const { mountHome } = await import('../../crates/hex-app/ui/js/views/home.js');
set({ settings: { ...state.settings, homePins: ['pin'] } });
bindBackendEvents();
await wait();
const order = () => homeGames().map((g) => g.id);

test('a started game goes to the front of the row while it starts, and nothing moves when it is over', async () => {
  const list = (played) => lib([game('pin', { lastPlayed: 10 }), game('old', { lastPlayed: 100 }), game('late', { lastPlayed: 900 }), game('new', played ? { lastPlayed: played } : {})]);
  setLibrary(list());
  assert.deepEqual(order(), ['pin', 'late', 'old', 'new']);
  send('game-state', { id: 'new', state: 'launching' });
  assert.deepEqual(order(), ['pin', 'late', 'old', 'new'], 'not before it runs');
  send('game-state', { id: 'new', state: 'running' });
  const during = order();
  assert.deepEqual(during, ['pin', 'new', 'late', 'old'], 'pinned games keep their place');
  // closed at once: no session, the library is the old one
  send('game-state', { id: 'new', state: 'stopped' });
  assert.deepEqual(order(), during);
  // a session: the library comes with its time
  send('library-changed', JSON.stringify(list(Math.floor(Date.now() / 1000))));
  assert.deepEqual(order(), during);
  // somebody else started it: it moves with its session, as before
  send('game-state', { id: 'old', state: 'running', outside: true });
  assert.deepEqual(order(), during);
  send('game-state', { id: 'old', state: 'stopped', outside: true });
});

test('a hidden Home is drawn once, on the way in, and right for whoever jumps to a new game', async () => {
  const root = document.createElement('div');
  app.append(root);
  set({ screen: 'home', focusId: 'late', lastGameId: 'late' });
  setLibrary(lib([game('late', { lastPlayed: 900 })]));
  const home = mountHome(root);
  await wait();
  const drawn = () => root.querySelectorAll('.tile').length, one = drawn();
  assert.equal(home.focusedGame().id, 'late');
  set({ screen: 'library' }); await wait();
  setLibrary(lib([game('late', { lastPlayed: 900 }), game('b')])); await wait();
  assert.equal(drawn(), one, 'nobody sees it');
  set({ screen: 'home' }); await wait();
  assert.equal(drawn(), one + 1);
  set({ screen: 'library' }); await wait();
  setLibrary(lib([game('late', { lastPlayed: 900 }), game('b'), game('c', { addedAt: Math.floor(Date.now() / 1000) })])); await wait();
  set({ screen: 'home', homeJump: 'recent' }); await wait();
  assert.equal(state.focusId, 'c', 'the notice "found" leads to the game that is new');
  assert.equal(home.focusedGame().id, 'c');
});

test('a scan: nothing new draws nothing, news come once, and whoever waited has them in place', async () => {
  let ver = state.libVer;
  await refresh({ silent: true });
  assert.equal(state.libVer, ver);
  // the event is still on its way when the answer is here
  answer = (cmd) => { if (cmd !== 'refresh') return null; setTimeout(() => send('library-changed', JSON.stringify(lib([game('found')]))), 60); return true; };
  await refresh({ silent: true });
  assert.equal(state.libVer, ver + 1);
  assert.equal(state.games[0].id, 'found');
  // a page that did not listen gets the library itself
  ver = state.libVer;
  answer = (cmd) => (cmd === 'refresh' ? lib([game('x')]) : null);
  await refresh({ silent: true });
  assert.deepEqual([state.libVer, state.games[0].id], [ver + 1, 'x']);
});

test('"Look for games again" is one scan', async () => {
  answer = () => [];
  calls.length = 0;
  assert.equal(await rescanLaunchers(), true);
  assert.deepEqual(calls.filter((c) => ['detect_launchers', 'refresh'].includes(c)), ['detect_launchers']);
  assert.equal(state.refreshing, false);
  answer = () => { throw 'broken'; };
  await assert.rejects(rescanLaunchers());
  assert.equal(state.refreshing, false);
});

test('what runs on a Mac is only asked on a Mac', async () => {
  answer = () => ({});
  calls.length = 0;
  await loadGenres();
  assert.ok(calls.includes('library_genres') && !calls.includes('library_platforms'));
  set({ platform: { os: 'macos', features: {} } });
  await loadGenres();
  assert.ok(calls.includes('library_platforms'));
});
