// The mark held through the tiles of the Library does not fade; a single step and the mouse do. Run: npm test (node only).
import test, { mock } from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

const { state } = await import('../../crates/hex-app/ui/js/state.js');
const { quickTo } = await import('../../crates/hex-app/ui/js/views/grid.js');

test('held is what moves again within an eighth of a second, and not with the mouse', () => {
  let now = 10000;
  mock.method(performance, 'now', () => now);
  const step = (id, ms) => { now += ms; return quickTo(id); };
  state.input = 'kbd';
  assert.equal(step('a', 1000), false, 'the first step');
  assert.equal(step('b', 400), false, 'before a held key repeats');
  assert.equal(step('c', 33), true);
  assert.equal(step('c', 5), true, 'the row that scrolls in belongs to the same step');
  assert.equal(step('d', 100), true, 'a held pad');
  assert.equal(step('d', 500), false, 'at rest the list is drawn as ever');
  assert.equal(step('e', 200), false, 'fast presses, one by one');
  state.held = true;
  assert.equal(step('g', 300), true, 'held on a PC that needs long for a step');
  assert.equal(step('h', 2000), false, 'a move of its own, long after');
  state.held = false;
  state.input = 'mouse';
  assert.equal(step('f', 20), false);
  mock.restoreAll();
});
