// "Shelves from Steam" on the page of Steam: there only with something to add, says what it is, adds once, is taken back. The real page on the mocks.
import test from 'node:test';
import assert from 'node:assert/strict';
import { settings } from './helpers/settings.mjs';

const { api, state, set, wait, rows, open, keys, focused } = await settings('#settings&screens&nonotes&steam&sm&shelves');
const { shelfLines } = await import('../../crates/hex-app/ui/js/parts/shelvesrow.js');
const { askCommand, isReviewOpen } = await import('../../crates/hex-app/ui/js/parts/ask.js');
const { undoLast } = await import('../../crates/hex-app/ui/js/undo.js');
const lib = await api.getLibrary();
set({ games: lib.games, launchers: lib.launchers });
const row = () => rows().find((r) => r.dataset.key === 'shelves');

test('the confirmation: hidden games are a number, six names at most, a collection with a rule says so', () => {
  const c = (name, games, partly = false) => ({ name, games, partly });
  assert.deepEqual(shelfLines({ favorites: 12, hidden: 5, leftOut: 0, collections: [c('A', 1), c('B', 2, true)] }),
    ['Избранное 12', 'Скрытые 5', 'A: 1 игра', 'B: 2 игры, только добавленные вручную']);
  const many = shelfLines({ favorites: 0, hidden: 0, leftOut: 3, collections: [...'ABCDEFGHIJ'].map((n) => c(n, 5)) });
  assert.deepEqual([many.length, many[5], many[6], many[7]], [8, 'F: 5 игр', '+ 4 коллекции', 'Нет в библиотеке Hex: 3 игры']);
});

test('nothing happens before the yes, then the row is gone until the change is taken back', async () => {
  await open('store-steam');
  assert.equal(row().querySelector('.st-l').textContent, 'Коллекции и избранное из Steam');
  assert.equal(row().querySelector('.st-d').textContent, 'Избранное 3, скрытые 5, коллекции 8');
  let taken = 0;
  const take = api.steamShelvesTake;
  api.steamShelvesTake = () => { taken++; return take(); };
  row().click(); await wait(50);
  assert.ok(isReviewOpen());
  askCommand('back'); await wait(50);
  assert.equal(taken, 0);
  row().click(); await wait(50);
  askCommand('down'); askCommand('accept'); if (isReviewOpen()) askCommand('accept');
  await wait(100);
  assert.equal(taken, 1);
  assert.ok(!keys().includes('shelves'));
  assert.ok(keys().includes(focused()), 'the row is gone, another one has the mark');
  assert.ok(state.undo);
  await undoLast(); await wait(100);
  assert.ok(keys().includes('shelves'));
});

test('no row when Steam has nothing new or its files cannot be read', async () => {
  const ask = api.steamShelvesPreview;
  for (const f of [async () => null, async () => { throw 'x'; }]) {
    api.steamShelvesPreview = f;
    await open('store-steam');
    assert.ok(keys().includes('steam-key') && !keys().includes('shelves'));
  }
  api.steamShelvesPreview = ask;
});
