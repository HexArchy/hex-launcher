// A double click on Home starts the game it began on: the first click slides the tiles away from under the pointer. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { app } from './helpers/dom.mjs';

const Node = Object.getPrototypeOf(app);
Node.closest = function (s) { for (let n = this; n; n = n.parentElement) if (s[0] === '.' && n.names.has(s.slice(1))) return n; return null; };
const ui = '../../crates/hex-app/ui/js/';
const { createRow } = await import(ui + 'views/row.js');

const fire = (el, type, target, detail) => { for (const f of el.on[type]) f({ target, detail, preventDefault() {} }); };

test('Home: the second click counts for the tile of the first one, wherever it lands', () => {
  const picked = [], started = [];
  const row = createRow({ onPick: (i) => { picked.push(i); row.layout(i); }, onActivate: (i) => started.push(i), onMenu() {} });
  row.setEntries([0, 1, 2, 3].map((i) => ({ id: 'g' + i, game: { id: 'g' + i, title: 'G' + i } })), 0);
  const tiles = row.el.querySelectorAll('.tile');
  for (const under of [tiles[3], tiles[2], row.el]) {   // another tile, the same one, the gap between two
    picked.length = started.length = 0;
    row.layout(0);
    fire(row.el, 'click', tiles[2], 1);
    fire(row.el, 'click', under, 2);
    fire(row.el, 'dblclick', under, 2);
    assert.deepEqual([picked, started], [[2], [2]]);
  }
  // the big tile starts with the first click, once
  picked.length = started.length = 0;
  fire(row.el, 'click', tiles[2], 1); fire(row.el, 'click', tiles[2], 2); fire(row.el, 'dblclick', tiles[2], 2);
  assert.deepEqual([picked, started], [[2], []]);
});
