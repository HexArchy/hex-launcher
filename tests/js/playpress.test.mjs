// A press on Play: one sign at once, one start, and never a button that says something else than what is going on. Run: npm test (node only, no browser).
import test, { afterEach } from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

const { setInterval: every } = globalThis;
globalThis.setInterval = (...a) => every(...a).unref();
const sleep = (ms) => new Promise((r) => { setTimeout(r, ms); });
const asked = [], answer = {}, wait = {}, hear = {};
globalThis.__TAURI__ = {
  core: { invoke: async (cmd, args) => { asked.push([cmd, args]); if (wait[cmd]) await sleep(wait[cmd]); return answer[cmd] ? answer[cmd](args) : null; } },
  event: { listen: async (name, fn) => { (hear[name] ||= []).push(fn); return () => {}; } },
};
const ui = '../../crates/hex-app/ui/js/';
const { state, set } = await import(ui + 'state.js');
const { setLang } = await import(ui + 'i18n.js');
const { play, pressOf, isStarting, stopWaiting, launchHelp, launchPhase, quitGame, isQuitting, bindBackendEvents } = await import(ui + 'actions.js');
const { isPromptOpen } = await import(ui + 'parts/prompt.js');
const { createGameBlock, playLabel, startHint } = await import(ui + 'parts/gameblock.js');
const { gameMenuItems, isMenuOpen, closeMenu } = await import(ui + 'parts/menu.js');
setLang('en');
bindBackendEvents();
Object.getPrototypeOf(document.createElement('div')).animate = () => ({});
const layer = Object.assign(document.createElement('div'), { after() {} });
const toasts = document.createElement('div');
document.getElementById = (id) => (id === 'menu' ? layer : id === 'toast' ? toasts : null);

const game = (id, more = {}) => ({ id, title: id, source: id.split(':')[0], installed: true, copies: [], ...more });
const one = game('epic:1'), two = game('epic:2'), itch = game('itch:1');
Object.assign(state, { games: [one, two, itch], baseGames: [one, two, itch] });
const tell = (id, st) => (hear['game-state'] || []).forEach((f) => f({ payload: { id, state: st } }));
const calls = (cmd) => asked.filter(([c]) => c === cmd).map(([, a]) => a);
const go = () => ({ state: 'go' });
answer.saves_ready = go;
/** The start is the one of "another way", by a launcher already chosen: no launch screen is needed to see how often it happens. */
const launch = (id = one.id, copy = null) => { let n = 0; const run = () => play(id, 'here', copy, async () => { n++; }); return { run, get n() { return n; } }; };

afterEach(async () => {
  for (const k of Object.keys(wait)) delete wait[k];
  for (const k of Object.keys(answer)) if (k !== 'saves_ready') delete answer[k];
  answer.saves_ready = go;
  for (const id of Object.keys(state.running)) { stopWaiting(id); tell(id, 'stopped'); }
  closeMenu();
  set({ running: {}, pressed: null });
  await sleep(5);
  asked.length = 0;
});

test('two presses 200 ms apart are one start, lit at once and in words after a moment', async () => {
  wait.saves_ready = 500;
  const l = launch(), first = l.run();
  assert.equal(state.pressed, one.id);
  assert.equal(pressOf(one.id), 'lit');
  assert.equal(playLabel(one), 'Play');
  assert.equal(isStarting(one.id), false);
  await sleep(200);
  assert.equal(playLabel(one), 'Launching...');
  assert.equal(isStarting(one.id), true);
  await l.run();
  await first;
  assert.equal(l.n, 1);
  assert.equal(calls('saves_ready').length, 1);
  assert.equal(state.pressed, null);
  assert.equal(state.running[one.id], 'launching');
});

test('every gate that says no lets the button go', async () => {
  answer.itch_licence = () => { throw new Error('no'); };
  const l = launch(itch.id);
  await l.run();
  assert.equal(state.pressed, null);
  // nothing was started and the next press works
  assert.deepEqual([l.n, state.running], [0, {}]);
  delete answer.itch_licence;
  await l.run();
  assert.equal(l.n, 1);
});

test('a start given up before it began does not begin, and a press on another game takes its place', async () => {
  wait.saves_ready = 250;
  const a = launch();
  let p = a.run();
  await sleep(180);
  assert.equal(gameMenuItems(one).find((x) => x.label === 'Stop waiting') != null, true);
  stopWaiting(one.id);
  assert.equal(playLabel(one), 'Play');
  await p;
  assert.deepEqual([a.n, state.pressed], [0, null]);
  p = a.run();
  await sleep(20);
  answer.itch_licence = () => null;
  const b = launch(itch.id);
  await b.run();
  await p;
  assert.deepEqual([a.n, b.n, state.pressed], [0, 1, null]);
});

test('another game pressed while the saves of the first are looked at: that one starts, and the first asks nothing any more', async () => {
  answer.saves_ready = ({ id }) => (id === one.id ? { state: 'ask', token: 't', cards: [{ here: true, bytes: 1, at: 1 }, { bytes: 1, at: 2 }] } : go());
  wait.saves_ready = 60;
  const a = launch(), b = launch(two.id), p = a.run();
  await sleep(20);
  await b.run();
  await p;
  assert.deepEqual([a.n, b.n, state.pressed, isPromptOpen()], [0, 1, null, false]);
});

test('given up and pressed again while the saves are looked at: one look, one start', async () => {
  wait.saves_ready = 80;
  const l = launch(), p = l.run();
  await sleep(20);
  stopWaiting(one.id);
  await l.run();
  await p;
  assert.deepEqual([l.n, calls('saves_ready').length], [1, 1]);
});

test('the licence of a start that was given up is not asked for', async () => {
  answer.itch_licence = () => 'text';
  wait.itch_licence = 40;
  const l = launch(itch.id), p = l.run();
  await sleep(10);
  stopWaiting(itch.id);
  await Promise.race([p, sleep(300)]);
  assert.deepEqual([l.n, isPromptOpen()], [0, false]);
});

test('after a game: the old run is ended for the copy that was started, then comes the start', async () => {
  state.running = { [one.id]: 'closing' };
  const { started } = await import(ui + 'copies.js');
  started.set(one.id, 'gog:9');
  const order = [];
  answer.game_end_now = () => { order.push('end'); setTimeout(() => { order.push('told'); tell('gog:9', 'stopped'); }, 30); return true; };
  answer.saves_ready = () => { order.push('saves'); return go(); };
  state.games = state.baseGames = [{ ...one, copies: [{ id: 'gog:9', source: 'gog', installed: true }] }, two, itch];
  const l = launch(), p = l.run();
  assert.equal(playLabel(one), 'Launching...', 'the word comes at once');
  await l.run();
  await p;
  started.delete(one.id);
  assert.deepEqual(calls('game_end_now').map((a) => a.id), ['gog:9']);
  assert.deepEqual([order, l.n, state.running], [['end', 'told', 'saves'], 1, { [one.id]: 'launching' }]);
});

test('the end that nobody tells any more does not hold the start back', async () => {
  state.running = { [one.id]: 'closing' };
  answer.game_end_now = () => true;
  const l = launch(), from = performance.now();
  await l.run();
  assert.equal(l.n, 1);
  assert.ok(performance.now() - from < 2900);   // half a second; one that is not over is waited for three at least
});

test('a game that came back by itself is not started a second time', async () => {
  state.running = { [one.id]: 'closing' };
  answer.game_end_now = () => { setTimeout(() => tell(one.id, 'running'), 30); return false; };
  const l = launch();
  await l.run();
  assert.deepEqual([l.n, state.pressed, state.running[one.id]], [0, null, 'running']);
  assert.ok(state.startedAt[one.id] > 0);
});

test('waited in vain: it is said', async (t) => {
  state.running = { [one.id]: 'closing' };
  answer.game_end_now = () => false;
  const now = performance.now.bind(performance), l = launch();
  let ahead = 0;
  t.mock.method(performance, 'now', () => now() + ahead);
  const p = l.run();
  ahead = 60000;
  await p;
  assert.deepEqual([l.n, state.pressed, state.running[one.id]], [0, null, 'closing']);
  assert.match(toasts.textContent, /still closing/);
  assert.equal(playLabel(one), 'Play');
});

test('"Try again" ends the old run too, and keeps what was to be started', async () => {
  answer.game_end_now = () => false;
  const l = launch();
  await l.run();
  assert.equal(launchPhase(one.id), 'start');
  launchHelp(one.id);
  assert.ok(isMenuOpen());
  [...layer.querySelectorAll('.menu-item')].find((x) => x.textContent === 'Try again').click();
  assert.equal(playLabel(one), 'Launching...');
  for (let i = 0; i < 100 && l.n < 2; i++) await sleep(10);
  assert.deepEqual([l.n, calls('game_end_now').length, state.running[one.id]], [2, 1, 'launching']);
  // the backend waits five minutes for a game that never came, and starts nothing meanwhile: it has to let that one go
  assert.deepEqual(calls('game_end_now')[0], { id: one.id, waiting: true });
});

test('"Stop waiting" is told to the backend, and the next press on Play asks the store again', async () => {
  const l = launch();
  await l.run();
  stopWaiting(one.id);
  await sleep(5);
  assert.deepEqual(calls('launch_give_up'), [{ id: one.id }]);
  assert.equal(playLabel(one), 'Play');
  answer.game_end_now = () => { tell(one.id, 'stopped'); return true; };
  await l.run();
  assert.deepEqual(calls('game_end_now'), [{ id: one.id, waiting: true }]);
  assert.deepEqual([l.n, state.running[one.id]], [2, 'launching']);
  // a start that came after all needs nothing of this
  stopWaiting(one.id);
  tell(one.id, 'running');
  tell(one.id, 'stopped');
  await l.run();
  assert.deepEqual([l.n, calls('game_end_now').length], [3, 1]);
});

test('a game that was given up and comes while it is asked for again is not started twice', async () => {
  const l = launch();
  await l.run();
  stopWaiting(one.id);
  answer.game_end_now = () => { tell(one.id, 'running'); return false; };
  await l.run();
  assert.deepEqual([l.n, state.pressed, state.running[one.id]], [1, null, 'running']);
});

test('a game started again while it was being closed is neither "closing" nor asked to go', async () => {
  answer.quit_game = () => 1;
  answer.game_process_count = () => 1;
  answer.game_end_now = () => { tell(one.id, 'stopped'); return true; };
  state.running = { [one.id]: 'running' };
  const q = quitGame(one.id);
  assert.equal(isQuitting(one.id), true);
  await sleep(20);
  set({ running: { [one.id]: 'closing' } });   // the launch screen has seen the game go
  await launch().run();
  assert.equal(isQuitting(one.id), false);
  assert.equal(playLabel(one), 'Launching...');
  await q;
  assert.equal(isMenuOpen(), false);
});

test('a drive that is looked for: one look, and the game goes on to its start when it is back', async () => {
  const away = { ...itch, away: true };
  state.games = state.baseGames = [one, two, away];
  answer.refresh = answer.get_library = () => ({ games: [one, two, itch], collections: [] });
  answer.itch_licence = () => { throw new Error('no'); };   // far enough: no launch screen here
  wait.refresh = 200;
  const p = play(itch.id);
  assert.equal(pressOf(itch.id), 'lit');
  await sleep(170);
  assert.equal(playLabel(away), 'Drive offline');
  await play(itch.id);
  await p;
  assert.deepEqual([calls('refresh').length, calls('itch_licence').length, state.pressed], [1, 1, null]);
});

test('the button: lit, then the ring and the word, then as before', async () => {
  state.games = state.baseGames = [one, two, itch];
  const b = createGameBlock({ onPlay: () => {}, onMore: () => {} }), has = (c) => b.play.classList.contains(c);
  wait.saves_ready = 250;
  const p = launch().run();
  b.update(one);
  assert.deepEqual([has('lit'), has('busy'), b.play.getAttribute('aria-disabled')], [true, false, 'true']);
  await sleep(180);
  b.update(one);
  assert.deepEqual([has('lit'), has('busy')], [false, true]);
  stopWaiting(one.id);
  b.update(one);
  assert.deepEqual([has('lit'), has('busy'), b.play.getAttribute('aria-disabled')], [false, false, 'false']);
  await p;
});

test('the hint bar names what the press does with this game, and nothing while the press is looked at', async () => {
  const away = game('gog:1', { installed: false }), word = (g, r) => { set({ running: r ? { [g.id]: r } : {} }); return startHint(g); };
  assert.deepEqual([word(one), word(away), word(one, 'closing')], ['play.play', 'play.install', 'play.play']);
  assert.equal(word(one, 'running'), null);   // no window to go back to
  set({ gameWindows: { [one.id]: true } });
  assert.equal(word(one, 'running'), 'play.back');
  set({ gameWindows: {}, running: {} });
  wait.saves_ready = 100;
  const p = launch().run();
  assert.equal(startHint(one), null);
  assert.equal(startHint(two), 'play.play');
  await p;
});

test('beside a running game Play asks first: nothing, close it and play, or both', async () => {
  const say = (i) => { layer.querySelectorAll('.menu-item')[i].click(); };
  answer.quit_game = () => 1;
  answer.game_process_count = () => 0;
  answer.game_end_now = () => true;
  tell(two.id, 'running');
  const l = launch();
  let p = l.run();
  await sleep(20);
  assert.ok(isMenuOpen() && layer.textContent.includes(two.id));
  say(0);
  await p;
  assert.deepEqual([l.n, calls('quit_game').length, state.pressed], [0, 0, null]);
  p = l.run();
  await sleep(20);
  say(1);
  await p;
  assert.deepEqual([l.n, calls('quit_game').length], [1, 1]);
  stopWaiting(one.id);
  tell(one.id, 'stopped');
  p = l.run();
  await sleep(20);
  say(2);
  await p;
  assert.deepEqual([l.n, calls('quit_game').length, state.running[two.id]], [2, 1, 'running']);
});

test('no question when the other game does not close, runs on another PC, or this start is one for another PC', async () => {
  answer.quit_game = () => 0;
  answer.game_process_count = () => 1;
  tell(two.id, 'running');
  const l = launch(), p = l.run();
  await sleep(20);
  layer.querySelectorAll('.menu-item')[1].click();
  await p;
  assert.equal(l.n, 0, 'it still runs: nothing starts, and the menu offers to force it');
  assert.ok(isMenuOpen());
  closeMenu();
  let far = 0;
  await play(one.id, 'here', null, async () => { far++; }, 'Desk');
  assert.equal(far, 1);
  stopWaiting(one.id);
  (hear['game-state'] || []).forEach((f) => f({ payload: { id: two.id, state: 'running', outside: true } }));
  await l.run();
  assert.equal(l.n, 1);
});
