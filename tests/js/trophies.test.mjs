// The trophy screens: which categories a list has, and how the day of a trophy is written. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

const { catsOf } = await import('../../crates/hex-app/ui/js/views/gametro.js');
const { dayOf } = await import('../../crates/hex-app/ui/js/trophies.js');

test('categories only while they show something different, so none of them is ever empty', () => {
  const list = (...on) => on.map((unlocked) => ({ unlocked }));
  assert.deepEqual(catsOf(list(true, false)), ['all', 'earned', 'locked']);
  assert.deepEqual(catsOf(list(true, true)), []);
  assert.deepEqual(catsOf(list(false)), []);
  assert.deepEqual(catsOf([]), []);
});

test('the year stands with the day only when it is another one', () => {
  const now = new Date(2026, 11, 24), at = (y, m, d) => new Date(y, m, d, 12).getTime() / 1000;
  assert.doesNotMatch(dayOf(at(2026, 1, 3), 'long', now), /2026/);
  assert.match(dayOf(at(2026, 1, 3), 'long', now), /3/);
  assert.match(dayOf(at(2025, 11, 31), 'short', now), /2025/);
});
