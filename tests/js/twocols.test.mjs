// Two lists side by side: every arrow leads where the eye expects it, and nothing runs out at an end.
import test from 'node:test';
import assert from 'node:assert/strict';
import { twoStart, twoFit, twoStep } from '../../crates/hex-app/ui/js/parts/twocols.js';

const walk = (n, cmds, at = twoStart()) => cmds.split(' ').reduce((a, c) => twoStep(n, a, c), at);
const say = (a) => (a.above ? 'above' : `${a.col}:${a.rows[a.col]}`);

test('up and down stay in their list, left and right remember the row', () => {
  const n = { above: false, cols: [12, 5] };
  assert.equal(say(walk(n, 'up')), '0:0');
  assert.equal(say(walk(n, 'down down right')), '1:0');
  assert.equal(say(walk(n, 'down down right down left')), '0:2');
  assert.equal(say(walk(n, 'down down right down left right')), '1:1');
  assert.equal(say(walk(n, 'right down down down down down down')), '1:4');
  assert.equal(say(walk(n, 'left')), '0:0');
  assert.equal(say(walk(n, 'pageRight')), '0:5');
  assert.equal(say(walk(n, 'pageRight pageRight pageRight')), '0:11');
  assert.equal(say(walk(n, 'last pageLeft')), '0:6');
});

test('the button above is reached with up only, and down leads back to the row', () => {
  const n = { above: true, cols: [3, 2] };
  assert.equal(say(twoFit(n, twoStart())), '0:0', 'not the first focus');
  assert.equal(say(walk(n, 'up')), 'above');
  assert.equal(say(walk(n, 'up up left right')), 'above');
  assert.equal(say(walk(n, 'right up down')), '1:0');
  assert.equal(say(walk(n, 'up first')), '0:0');
});

test('an empty list is passed over, a shorter one takes the row back', () => {
  assert.equal(say(walk({ above: false, cols: [4, 0] }, 'down right')), '0:1');
  assert.equal(say(twoFit({ above: false, cols: [0, 3] }, twoStart())), '1:0');
  assert.equal(say(twoFit({ above: true, cols: [0, 0] }, twoStart())), 'above', 'a page with one button');
  assert.equal(say(twoFit({ above: false, cols: [2, 1] }, { above: false, col: 0, rows: [9, 9] })), '0:1');
});
