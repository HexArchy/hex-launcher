// The order in which pictures are loaded ahead of time. Run: npm test (node only).
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

const asked = [], open = [];
globalThis.Image = class {
  naturalWidth = 300; naturalHeight = 300;
  set src(u) { asked.push(u); open.push(() => this.onload()); }
};
const { state } = await import('../../crates/hex-app/ui/js/state.js');
const { warm, isReady, stats } = await import('../../crates/hex-app/ui/js/parts/artcache.js');
Object.defineProperty(document, 'hidden', { value: false, configurable: true });
document.hasFocus = () => true;
const settle = async (left = 0) => { for (let i = 0; i < 2000 && (i < 40 || open.length || stats().active || stats().queued > left); i++) { open.shift()?.(); await new Promise((r) => setTimeout(r, 2)); } };
const local = (n) => 'http://heximg.localhost/' + n, shop = (n) => 'https://cdn.example/' + n;

test('what is about to be opened comes first and in its order, also what already waits', async () => {
  state.settings = { downloadArt: true };
  warm(['a', 'b', 'c', 'd', 'e'].map(shop));
  warm(['x', 'd', 'y'].map(shop), 1);
  await settle();
  assert.deepEqual(asked.map((u) => u.at(-1)), ['x', 'd', 'y', 'a', 'b', 'c', 'e']);
});

test('pictures of a store that may not be asked do not hold up the own files', async () => {
  asked.length = 0;
  state.settings = { downloadArt: false };
  warm([shop('no'), local('1'), local('2')]);
  await settle(1);
  assert.deepEqual(asked, [local('1'), local('2')]);
});

test('a full store does not push out the tiles of Home', async () => {
  state.settings = { downloadArt: true };
  warm([local('home')], 0, { owner: 'home' });
  await settle();
  warm(Array.from({ length: 80 }, (_, i) => shop('s' + i)));
  await settle();
  assert.ok(isReady(local('home')) && isReady(shop('s79')) && !isReady(shop('s0')));
});
