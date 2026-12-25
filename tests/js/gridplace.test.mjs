// A grid scrolled by itself (wheel, right stick) does not leave its mark behind. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { app } from './helpers/dom.mjs';

Object.getPrototypeOf(app).insertBefore = function (e) { this.append(e); };
const ui = '../../crates/hex-app/ui/js/';
const { createVGrid, tileRowU } = await import(ui + 'views/vgrid.js');
const { unitPx } = await import(ui + 'scale.js');
const { COLS } = await import(ui + 'views/grid.js');
const { h } = await import(ui + 'dom.js');

test('Out of sight, the mark goes to the nearest whole row of the same column; in sight it stays', () => {
  const grid = h('div'), scroll = h('div'), row = tileRowU() * unitPx();
  scroll.clientHeight = Math.round(row * 2.8);   // two whole rows above the hint bar
  const vg = createVGrid({ scroll, grid });
  vg.setList(Array.from({ length: COLS * 10 - 3 }, (_, i) => ({ id: 'g' + i, title: 'G' + i, source: 'steam', installed: true })));
  const at = (rows) => { scroll.scrollTop = rows * row; };
  at(0);
  assert.equal(vg.seen(2), 2);
  assert.equal(vg.seen(COLS + 2), COLS + 2);
  assert.equal(vg.seen(COLS * 6 + 2), COLS + 2, 'scrolled up: the last whole row');
  at(4.5);
  const near = vg.seen(2);
  assert.equal(near % COLS, 2);
  assert.ok(near >= COLS * 4 && near <= COLS * 5 + 2, 'scrolled down: the first whole row, got ' + near);
  at(8);
  assert.ok(vg.seen(COLS - 1) < COLS * 10 - 3, 'never past the end');
  assert.equal(vg.seen(-1), -1);
});
