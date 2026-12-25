// The network that comes back, told by the system or by a store that answers again.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';
const { state, set } = await import('../../crates/hex-app/ui/js/state.js');
const { onNetworkBack, answersAgain } = await import('../../crates/hex-app/ui/js/offline.js');
const settle = () => new Promise((r) => setTimeout(r, 0));

test('screens fill themselves when the network is back, and when the stores answer again behind a hotel sign-in', async () => {
  let n = 0;
  const off = onNetworkBack(() => { n++; });
  const now = Date.now();
  answersAgain(now); await settle();
  assert.equal(n, 1, 'the PC never saw its network go');
  answersAgain(now + 5000); await settle();
  assert.equal(n, 1, 'a store that comes and goes does not make every screen ask each time');
  answersAgain(now + 120000); await settle();
  assert.equal(n, 2);
  set({ offline: true }); await settle();
  answersAgain(now + 600000); await settle();
  assert.equal(n, 2, 'no network is no network');
  set({ offline: false }); await settle();
  assert.equal(n, 3);
  assert.equal(state.offline, false);
  off();
});

test('the names of the store filters come by themselves once the store answers', async () => {
  const { api } = await import('../../crates/hex-app/ui/js/ipc.js');
  const { cat, openGrid, refillCatalog } = await import('../../crates/hex-app/ui/js/catalog.js');
  const { shopCatalogMeta: meta, shopCatalog: page } = api, quiet = console.error;
  console.error = () => {};
  try {
    api.shopCatalogMeta = api.shopCatalog = async () => { throw 'network'; };
    openGrid({ tags: [19] });
    await settle();
    assert.ok(!cat.meta && cat.offline);
    api.shopCatalogMeta = async () => ({ genres: [], tags: [{ id: 19, name: 'Action' }], offline: false });
    api.shopCatalog = async () => ({ items: [], nextStart: 0, hasMore: false, total: 0, offline: false });
    refillCatalog();
    await settle();
    assert.equal(cat.meta && cat.meta.tags[0].name, 'Action');
    assert.equal(cat.offline, false);
  } finally { Object.assign(api, { shopCatalogMeta: meta, shopCatalog: page }); console.error = quiet; }
});
