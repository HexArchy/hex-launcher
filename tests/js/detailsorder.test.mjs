// The second screen of a game page: one's own things first when the game is installed, the store's words first when it is not.
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

const { sectionOrder } = await import('../../crates/hex-app/ui/js/views/details.js');

test('an installed game starts with what is one\'s own, then what is new', () => {
  const own = sectionOrder(true), shop = sectionOrder(false);
  const at = (list, ...keys) => keys.map((k) => list.indexOf(k));
  const rising = (list) => list.every((x, i) => x >= 0 && (!i || x > list[i - 1]));
  assert.ok(rising(at(own, 'fix', 'left', 'sess', 'mine', 'tro', 'news', 'about', 'trailers', 'shots', 'reviews', 'pcgw')));
  assert.ok(rising(at(shop, 'fix', 'price', 'left', 'about', 'fit', 'trailers', 'shots', 'news')));
  assert.deepEqual([...own].sort(), [...shop].sort(), 'no section is lost');
});
