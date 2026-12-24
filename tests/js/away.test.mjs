// Games on a drive that is not connected: what a tile says and what is offered. Run: npm test (node only).
import test from 'node:test';
import assert from 'node:assert/strict';
globalThis.window ??= globalThis;
globalThis.document ??= { documentElement: {}, addEventListener: () => {} };
globalThis.location ??= { hash: '', search: '' };
globalThis.localStorage ??= { getItem: () => null, setItem: () => {} };
globalThis.matchMedia ??= () => ({ matches: false, addEventListener: () => {} });
globalThis.addEventListener ??= () => {};
const { isAway, isReady } = await import('../../crates/hex-app/ui/js/state.js');
const { canManage, canUninstall } = await import('../../crates/hex-app/ui/js/actions.js');
const { canMove } = await import('../../crates/hex-app/ui/js/downloads.js');
const { playLabel } = await import('../../crates/hex-app/ui/js/parts/gameblock.js');
const { setLang } = await import('../../crates/hex-app/ui/js/i18n.js');
setLang('en');

const game = (over) => ({ id: 'steam:1', source: 'steam', title: 'One', installed: true, ...over });

test('a game on a missing drive says so and offers neither to install nor to remove', () => {
  for (const source of ['steam', 'epic', 'gog', 'xbox', 'riot']) {
    const g = game({ id: source + ':1', source, away: true });
    assert.equal(playLabel(g), 'Drive offline');
    assert.ok(isAway(g) && !isReady(g) && !canManage(g) && !canUninstall(g) && !canMove(g), source);
  }
});
test('with the drive back it is a game like any other', () => {
  assert.equal(playLabel(game()), 'Play');
  assert.ok(!isAway(game()) && isReady(game()) && canManage(game()) && canUninstall(game()));
  assert.equal(playLabel(game({ installed: false })), 'Install');
});
test('an emulated game reported as not installed waits for its drive', () => {
  assert.equal(playLabel(game({ id: 'emulators:ps2.one', source: 'emulators', system: 'PlayStation 2', installed: false })), 'Drive offline');
});
