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

test('a disk that sleeps does not hold the game back for longer than 1.5 s', async () => {
  known();
  slow = 5000;
  const from = performance.now();
  assert.equal(await steamPlayGate({ ...game, id: 'steam:2' }), true);
  const took = performance.now() - from;
  assert.ok(took > 1300 && took < 1900, String(took));
});
