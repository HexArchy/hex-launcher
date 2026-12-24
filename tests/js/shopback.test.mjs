// Games bought on a store's site appear when Hex is back. Run: npm test (node only).
import test from 'node:test';
import assert from 'node:assert/strict';
const { storeOfPage, watchStores } = await import('../../crates/hex-app/ui/js/shopback.js');

const EPIC = 'https://store.epicgames.com/ru/p/dysmantle', STEAM = 'https://store.steampowered.com/app/620';

function world(over = {}) {
  const w = { t: 1e6, asked: [], found: [], timers: [], fresh: false, ok: true, seen: true, ...over };
  w.watch = watchStores({
    ready: () => w.ok, seen: () => w.seen, now: () => w.t,
    sync: async (s) => { w.asked.push(s); if (w.fails) throw new Error('no answer'); return w.fresh; },
    found: (s) => w.found.push(s), later: (fn, ms) => w.timers.push({ fn, ms }),
  });
  w.tick = async (ms) => { w.t += ms; for (const x of w.timers.splice(0)) x.fn(); await new Promise((r) => setImmediate(r)); };
  return w;
}

test('only pages where something can be bought count', () => {
  assert.equal(storeOfPage(EPIC), 'epic');
  assert.equal(storeOfPage('https://store.epicgames.com/free-games'), 'epic');
  assert.equal(storeOfPage(STEAM), 'steam');
  assert.equal(storeOfPage('https://www.gog.com/en/game/firewatch'), 'gog');
  assert.equal(storeOfPage('https://www.gog.com/game/firewatch'), 'gog');
  for (const no of ['https://store.steampowered.com/news/app/620', 'https://plati.market/itm/1', 'https://steamcommunity.com/dev/apikey', 'https://evil.example/https://www.gog.com/game/x', '', null]) assert.equal(storeOfPage(no), null, String(no));
});

test('coming back asks the store that was opened, once, and tells the screens', async () => {
  const w = world({ fresh: true });
  await w.watch.back();
  assert.deepEqual(w.asked, [], 'nothing was opened');
  w.watch.opened(EPIC);
  await w.watch.back();
  await w.watch.back();
  assert.deepEqual([w.asked, w.found], [['epic'], ['epic']]);
});

test('a store is asked at most once in two minutes, however often the window changes', async () => {
  const w = world();
  w.watch.opened(STEAM);
  for (let i = 0; i < 5; i++) { await w.watch.back(); w.t += 10000; }
  w.watch.opened(STEAM);
  await w.watch.back();
  assert.deepEqual(w.asked, ['steam']);
  assert.equal(w.timers.length, 1, 'one later look, not one per return');
  w.fresh = true;
  await w.tick(120000);
  assert.deepEqual([w.asked, w.found], [['steam', 'steam'], ['steam']]);
});

test('without news it stops by itself', async () => {
  const w = world();
  w.watch.opened(STEAM);
  await w.watch.back();
  await w.tick(120000);
  await w.tick(120000);
  assert.equal(w.asked.length, 2);
  assert.equal(w.timers.length, 0);
  await w.tick(3600000);
  await w.watch.back();
  assert.equal(w.asked.length, 2, 'an old visit is forgotten');
});

test('signed out, in trouble or without an answer: silence', async () => {
  const w = world({ ok: false });
  w.watch.opened(EPIC);
  await w.watch.back();
  assert.deepEqual(w.asked, []);
  const f = world({ fails: true });
  f.watch.opened(EPIC);
  await f.watch.back();
  assert.deepEqual([f.asked, f.found], [['epic'], []]);
});

test('out of sight nothing is asked', async () => {
  const w = world();
  w.watch.opened(EPIC);
  await w.watch.back();
  w.seen = false;
  await w.tick(120000);
  assert.deepEqual(w.asked, ['epic']);
});
