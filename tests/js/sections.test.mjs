// LB / RB: the section beside, and nothing at the ends.
import test from 'node:test';
import assert from 'node:assert/strict';
import { beside } from '../../crates/hex-app/ui/js/sections.js';

test('one section further, none past the ends', () => {
  const l = ['a', 'b', 'c'];
  assert.deepEqual(l.map((x) => beside(l, x, 1)), ['b', 'c', null]);
  assert.deepEqual(l.map((x) => beside(l, x, -1)), [null, 'a', 'b']);
  assert.equal(beside(l, 'gone', 1), null, 'a section that is not shown now');
  assert.equal(beside([], 'a', -1), null);
});
