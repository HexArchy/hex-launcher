// What a store page offers: the giveaway that runs now, and the order of the prices. Run: npm test (node only).
import test from 'node:test';
import assert from 'node:assert/strict';

const { giveawayOf, offersOf } = await import('../../crates/hex-app/ui/js/storeoffers.js');
const NOW = 1000;

test('a giveaway counts only while it runs', () => {
  const g = { key: 'epic:a', state: 'now', store: 'epic', url: 'https://x/a', endsAt: 2000 };
  assert.deepEqual(giveawayOf({ free: [g] }, 'epic:a', NOW), { url: 'https://x/a', endsAt: 2000, epic: true });
  assert.equal(giveawayOf({ free: [g] }, 'epic:b', NOW), null);
  assert.equal(giveawayOf({ free: [{ ...g, state: 'upcoming' }] }, 'epic:a', NOW), null);
  assert.equal(giveawayOf({ free: [{ ...g, endsAt: 900 }] }, 'epic:a', NOW), null, 'over');
  assert.equal(giveawayOf({ free: [{ ...g, url: '' }] }, 'epic:a', NOW), null, 'no page to claim it on');
  assert.equal(giveawayOf(null, 'epic:a', NOW), null);
});

test('a wished game that is free in another store is claimed there', () => {
  const w = (freeNow) => ({ free: [], wishlist: [{ key: 'steam:1', freeNow }] });
  assert.deepEqual(giveawayOf(w({ key: 'epic:one', url: 'https://x/1', endsAt: 2000 }), 'steam:1', NOW), { url: 'https://x/1', endsAt: 2000, epic: true });
  assert.equal(giveawayOf(w({ key: 'gog:one', url: 'https://x/1' }), 'steam:1', NOW).epic, false);
  assert.equal(giveawayOf(w(null), 'steam:1', NOW), null);
});

test('every offer stands once: the best, Steam, other stores, then the rest of the sellers', () => {
  const o = (provider, url) => ({ provider, url }), steam = o('steam', 's'), gog = o('gog', 'g'), a = o('plati', 'a'), b = o('plati', 'b');
  const page = { best: a, steam, official: [{ offer: null }, { offer: gog }], plati: { note: 'ok', offers: [a, b] } };
  assert.deepEqual(offersOf(page), { first: [a, steam, gog], more: [b] });
  assert.deepEqual(offersOf({ ...page, best: steam }), { first: [steam, gog], more: [a, b] });
  assert.deepEqual(offersOf({ ...page, best: { ...gog } }), { first: [gog, steam], more: [a, b] }, 'the best store is not repeated below');
  assert.deepEqual(offersOf({ ...page, settings: { active: { steam: false } } }).first, [a, gog], 'Steam prices are off');
  assert.deepEqual(offersOf({ best: null, steam: null, official: [], plati: { note: 'off', offers: [] } }), { first: [], more: [] });
});
