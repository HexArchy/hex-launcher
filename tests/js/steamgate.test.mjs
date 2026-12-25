// What Play on a Steam game waits for: who is signed in and whose game it is. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

const asked = [];
let slow = 0, active = 'a';
const users = () => [{ steamId: 'a', name: 'Ann' }, { steamId: 'b', name: 'Bob' }].map((u) => ({ ...u, accountName: u.name, remembered: true, active: u.steamId === active, avatar: null, games: 0 }));
const answer = { steam_accounts: () => ({ available: true, running: true, active, accounts: users() }), steam_game_owner: () => ({ steamId: 'a', name: 'Ann', active: active === 'a', remembered: true }) };
globalThis.__TAURI__ = { core: { invoke: (cmd, args) => { asked.push([cmd, args]); return new Promise((r) => { setTimeout(() => r(answer[cmd] ? answer[cmd]() : null), slow); }); } }, event: { listen: async () => () => {} } };

const { state } = await import('../../crates/hex-app/ui/js/state.js');
const { steamPlayGate } = await import('../../crates/hex-app/ui/js/steam.js');
const game = { id: 'steam:1', source: 'steam', installed: true, title: 'One' };
const known = () => { state.steamAcc = { ...answer.steam_accounts(), accounts: users().map((u) => ({ ...u, avatar: 'data:x', games: 7 })) }; };

test('the short look keeps the pictures and numbers that are known', async () => {
  known();
  active = 'a';
  assert.equal(await steamPlayGate(game), true);
  assert.deepEqual(asked.map(([c, a]) => [c, a.light]), [['steam_game_owner', undefined], ['steam_accounts', true]]);
  assert.ok(state.steamAcc.accounts.every((a) => a.avatar === 'data:x' && a.games === 7));
});

test('a disk that sleeps does not hold the game back for longer than 1.5 s', async (t) => {
  known();
  slow = 5000;
  t.mock.timers.enable({ apis: ['setTimeout'] });
  let may = null;
  steamPlayGate({ ...game, id: 'steam:2' }).then((x) => { may = x; });
  const after = async (ms) => { t.mock.timers.tick(ms); for (let i = 0; i < 50; i++) await null; };
  await after(0);
  await after(1400);
  assert.equal(may, null, 'the disk gets its time');
  await after(100);
  assert.equal(may, true);
});

test('joining a friend in a game of another account: the account changes first, then the start that joins goes on', async () => {
  const { menuCommand, isMenuOpen } = await import('../../crates/hex-app/ui/js/parts/menu.js');
  const { app } = await import('./helpers/dom.mjs');
  const layer = Object.assign(document.createElement('div'), { after() {}, hidden: true });
  layer.attrs.id = 'menu';
  app.append(layer, Object.assign(document.createElement('div'), { attrs: { id: 'toast' } }));
  Object.getPrototypeOf(app).animate = () => ({});
  slow = 0;
  const pick = async (id, own, status) => {
    known();
    active = 'b'; asked.length = 0;
    state.steamAcc.accounts.forEach((a) => { a.active = a.steamId === 'b'; });
    answer.steam_switch = () => { if (status === 'switched') active = 'a'; return { status, played: !own }; };
    const gate = steamPlayGate({ ...game, id }, () => true, own);
    for (let i = 0; i < 50 && !isMenuOpen(); i++) await new Promise((r) => { setTimeout(r, 10); });
    await new Promise((r) => { setTimeout(r, 700); });   // a menu that came late takes no choice at first
    menuCommand('accept');
    const goes = await gate;
    return [goes, asked.filter(([c]) => c === 'steam_switch').map(([, a]) => a.playId)];
  };
  assert.deepEqual(await pick('steam:3', true, 'switched'), [true, [null]]);
  assert.deepEqual(await pick('steam:4', true, 'login'), [false, [null]], 'Steam waits for a password: no start');
  assert.deepEqual(await pick('steam:5', false, 'switched'), [false, ['steam:5']], 'a normal start stays with the switch');
});
