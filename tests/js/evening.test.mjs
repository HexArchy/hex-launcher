// One evening on the sofa: another game while the first one runs, the planned sleep, the edges of the menu. Run: npm test (node only, no browser).
import test, { beforeEach } from 'node:test';
import assert from 'node:assert/strict';
import { app } from './helpers/dom.mjs';

const { setInterval: every } = globalThis;
globalThis.setInterval = (...a) => every(...a).unref();
const ui = '../../crates/hex-app/ui/js/';
location.hash = '#home&nonotes';
const { h } = await import(ui + 'dom.js');
const { api } = await import(ui + 'ipc.js');
const { state } = await import(ui + 'state.js');
const { t } = await import(ui + 'i18n.js');
const { gameNow, returnToGame } = await import(ui + 'gamereturn.js');
const { joinFriend } = await import(ui + 'social.js');
const { menuCommand, isMenuOpen, closeMenu } = await import(ui + 'parts/menu.js');
const { openCouch, couchCommand, closeCouch } = await import(ui + 'parts/couch.js');
const { showNight } = await import(ui + 'parts/goodnight.js');
const { createRows } = await import(ui + 'parts/rows.js');
const COLS = 4;   // tiles in a row (parts/rows.js)
globalThis.screen = { width: 1920, height: 1080 };
globalThis.getComputedStyle = () => ({});
document.documentElement.classList.add('reduce-motion');   // a closed menu is gone at once
const bar = h('div', { id: 'toast' });
app.append(h('div', { id: 'menu', hidden: true }), bar);
Object.assign(Object.getPrototypeOf(app), { animate: () => ({ cancel() {} }), getAnimations: () => [], scrollIntoView() {}, contains: () => false });
const game = (n) => ({ id: 'steam:' + n, source: 'steam', title: 'Game ' + n, owned: true, installed: true });
const settle = (ms = 20) => new Promise((r) => setTimeout(r, ms));
let now = 5000;
performance.now = () => (now += 1000);   // no press is a hurried one
beforeEach(() => Object.assign(state, { games: [game(1), game(2)], running: {}, gameWindows: {}, startedAt: {}, overlay: null, addons: [] }));

test('of two running games the system menu is about the one that was in front last', async () => {
  const was = api.gameReturn;
  api.gameReturn = async () => true;
  Object.assign(state, { running: { 'steam:1': 'running', 'steam:2': 'running' }, gameWindows: { 'steam:1': true, 'steam:2': true } });
  assert.equal(gameNow(), 'steam:2');
  await returnToGame('steam:1');
  assert.equal(gameNow(), 'steam:1');
  state.gameWindows = { 'steam:2': true };
  assert.equal(gameNow(), 'steam:2', 'one without a window comes after it');
  api.gameReturn = was;
});

test('leaving Hex says that the planned sleep goes with it', async () => {
  const was = api.couchStatus;
  for (const action of ['sleep', 'shutdown', null]) {
    api.couchStatus = async () => ({ audio: null, power: { sleep: true, shutdown: true }, later: { available: false, action, at: null } });
    openCouch('exit');
    await settle();
    assert.equal(app.querySelector('.cm-warn')?.textContent ?? null, action && t('night.off.' + action) + '.');
    couchCommand('back');
    closeCouch();
  }
  api.couchStatus = was;
});

test('the question over a running game does what was planned', async () => {
  const did = [], was = { couchLater: api.couchLater, couchPower: api.couchPower };
  Object.assign(api, { couchLater: async (a) => { did.push(['later', a]); }, couchPower: async (...a) => { did.push(a); } });
  for (const [action, title] of [['sleep', 'night.game'], ['shutdown', 'night.gameOff']]) {
    did.length = 0;
    showNight({ action, left: 0, ask: true });
    assert.equal(document.querySelector('.menu-title').textContent, t(title));
    menuCommand('down'); menuCommand('accept');
    await settle();
    assert.deepEqual(did, [['later', null], [action, true]]);
  }
  closeMenu();
  Object.assign(api, was);
});

test('a page of tiles only stops at its edges, one with rows below goes round', () => {
  const list = h('div'), rl = createRows(list), tiles = Array.from({ length: COLS * 2 }, (_, i) => ({ key: 't' + i, kind: 'tile', label: 'T' + i }));
  const at = (from, cmd) => { rl.focusKey(from); rl.command(cmd); return rl.current().key; };
  rl.render(tiles);
  assert.deepEqual([at('t1', 'up'), at('t' + (COLS + 1), 'down'), at('t1', 'down'), at('t' + (COLS + 1), 'up')], ['t1', 't' + (COLS + 1), 't' + (COLS + 1), 't1']);
  rl.render([...tiles, { key: 'row', kind: 'action', label: 'Row' }]);
  assert.deepEqual([at('t1', 'up'), at('t' + (COLS + 1), 'down'), at('row', 'down')], ['row', 'row', 't1']);
});

test('joining a friend offers to close the running game, and does nothing without a yes', async () => {
  const did = [], was = { quitGame: api.quitGame, gameProcessCount: api.gameProcessCount, gameEndNow: api.gameEndNow, socialJoin: api.socialJoin, gameWindow: api.gameWindow };
  Object.assign(api, {
    quitGame: async (id, force) => { did.push(['quit', id, force]); return 1; }, gameProcessCount: async () => 0, gameWindow: async () => false,
    gameEndNow: async (id) => { did.push(['over', id]); state.running = {}; return true; }, socialJoin: async (key) => { did.push(['join', key]); throw 'gone'; },   // the start ends there
  });
  state.running = { 'steam:1': 'running' };
  await joinFriend('steam:7', 'steam:2');
  assert.ok(isMenuOpen());
  assert.equal(document.querySelector('.menu-title').textContent, t('soc.closeAsk', { t: 'Game 1' }));
  menuCommand('accept');   // Cancel is first
  await settle();
  assert.deepEqual(did, []);
  await joinFriend('steam:7', 'steam:2');
  menuCommand('down'); menuCommand('accept');
  for (let i = 0; i < 100 && did.length < 3; i++) await settle(50);
  assert.deepEqual(did, [['quit', 'steam:1', false], ['over', 'steam:1'], ['join', 'steam:7']]);
  // one that is only starting is not closed from here
  did.length = 0;
  state.running = { 'steam:1': 'launching' };
  await joinFriend('steam:7', 'steam:2');
  assert.ok(!isMenuOpen());
  assert.equal(bar.textContent, t('soc.e.busy'));
  Object.assign(api, was);
});
