// What a store page offers: the giveaway that runs now, and the order of the prices. Run: npm test (node only).
import test from 'node:test';
import assert from 'node:assert/strict';

const { giveawayOf, offersOf, offerKey, tilePage, overTile, waitsAt } = await import('../../crates/hex-app/ui/js/storeoffers.js');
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

const ON = { steam: true, gog: true, epic: false, plati: true }, FREE = { owned: false, gameId: null, installed: false };
const priced = (minor, fetchedAt, stale = false) => ({ money: { minor, currency: 'RUB' }, rub: minor, fetchedAt, stale });
const tile = (more = {}) => ({ key: 'steam:1', title: 'One', image: 'i', hero: 'h', ownership: FREE, inWishlist: false, price: priced(500, 10), ...more });

test('a tile is enough for the first frame of its page', () => {
  const p = tilePage('steam:1', 'One', tile(), 'https://s/1', null, ON);
  assert.deepEqual(offersOf(p).first.map((o) => [offerKey(o), o.url, o.price.rub]), [['steam', 'https://s/1', 500]]);
  assert.deepEqual(p.pending, ['steam', 'gog', 'plati'], 'only shops that are switched on are waited for');
  assert.equal(p.info, null);
  const wish = tilePage('steam:1', null, tile({ price: priced(500, 10), priceNow: priced(400, 20), inWishlist: true, target: { minor: 300, currency: 'RUB' } }), 'u', null, ON);
  assert.equal(wish.steam.price.rub, 400, 'a wished game knows a newer price');
  assert.equal(wish.target.minor, 300);
  assert.equal(offersOf(tilePage('steam:1', 'One', tile({ price: null, comingSoon: true }), 'u', null, ON)).first.length, 0);
});

test('a tile that does not know whose the game is shows nothing', () => {
  assert.equal(tilePage('epic:a', 'A', { key: 'epic:a', title: 'A', image: null, hero: null }, 'u', null, ON), null);
  assert.equal(tilePage('steam:1', 'One', null, 'u', null, ON), null);
});

test('an epic tile gives an offer of epic', () => {
  const p = tilePage('epic:a', 'A', tile({ key: 'epic:a' }), 'u', null, ON);
  assert.equal(p.steam, null);
  assert.deepEqual(offersOf(p).first.map(offerKey), ['epic']);
});

test('the disk does not take back what the tile said, and an old price keeps its mark', () => {
  const t1 = tilePage('steam:1', 'One', tile(), 'u', null, ON), steam = (price) => ({ provider: 'steam', url: 'u', price });
  const bare = { ownership: FREE, best: null, steam: null, official: [], plati: { note: 'noData', offers: [] } };
  assert.equal(overTile(bare, t1).steam.price.rub, 500, 'not on disk');
  const old = steam(priced(700, 5, true));
  assert.equal(offersOf(overTile({ ...bare, best: old, steam: old }, t1)).first[0].price.rub, 500, 'the tile is newer');
  const newer = steam(priced(700, 15, true)), shown = offersOf(overTile({ ...bare, best: newer, steam: newer }, t1)).first;
  assert.deepEqual([shown.length, shown[0].price.rub, shown[0].price.stale], [1, 700, true]);
  assert.equal(overTile({ ...bare, steam: old }, null).steam, old);
  const own = { ...bare, ownership: { owned: true } };
  assert.equal(overTile(own, t1), own, 'nothing to buy');
});

test('the waiting row stands where the answer will', () => {
  assert.equal(waitsAt({ pending: ['gog', 'plati'] }), 'top');
  assert.equal(waitsAt({ pending: ['gog'] }), 'end');
  assert.equal(waitsAt({ pending: [] }), null);
  assert.equal(waitsAt({}), null, 'an answer of an older kind');
});

test('rows of sellers are told apart by their page', () => {
  assert.notEqual(offerKey({ provider: 'plati', url: 'a' }), offerKey({ provider: 'plati', url: 'b' }));
});
