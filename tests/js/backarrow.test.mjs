// The way back with the arrows and one button (ui/js/backarrow.js): Left to the arrow, on to the sections of Start, and into the page again. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { app } from './helpers/dom.mjs';

const { state, set } = await import('../../crates/hex-app/ui/js/state.js');
const { enterHead, headCommand, isInHead } = await import('../../crates/hex-app/ui/js/backarrow.js');

let covered = null, pressed = [];
const Node = Object.getPrototypeOf(app);
Object.assign(Node, { matches(s) { return this.names.has(s.slice(1)); }, contains(e) { return e === this || this.children.some((c) => c.contains(e)); } });
const all = Node.querySelectorAll;
Node.querySelectorAll = function (s) { return s.includes(', ') ? this.children.filter((c) => s.split(', ').some((x) => c.names.has(x.slice(1)))) : all.call(this, s); };
let x = 0;
const button = (name) => { const b = document.createElement('button'), at = ++x * 10; b.className = name; b.getBoundingClientRect = () => ({ left: at, top: 0, width: 2, height: 2 }); b.addEventListener('click', () => pressed.push(name)); b.at = at + 1; return b; };
const page = (...names) => { const e = document.createElement('div'); e.append(...names.map(button)); return e; };
let layer;
document.elementFromPoint = (px) => (covered && covered === layer ? null : layer.children.find((b) => b.at === px) || null);
const marked = () => layer.children.findIndex((b) => b.names.has('is-focus'));

test('Left marks the arrow, "yes" presses it once, and the page has the keys again', () => {
  layer = page('st-back');
  assert.equal(enterHead(layer), true);
  assert.deepEqual([marked(), isInHead()], [0, true]);
  assert.equal(headCommand('left', layer), true);
  assert.equal(marked(), 0);
  assert.equal(headCommand('accept', layer), true);
  assert.deepEqual([pressed, marked(), isInHead()], [['st-back'], -1, false]);
  assert.equal(headCommand('accept', layer), false);
});

test('beside the arrow stand the two sections of Start; past the last one, or down, is the page', () => {
  layer = page('st-back', 'st-tab', 'st-tab');
  enterHead(layer);
  headCommand('right', layer); headCommand('right', layer);
  assert.equal(marked(), 2);
  headCommand('left', layer);
  assert.equal(marked(), 1);
  headCommand('right', layer); headCommand('right', layer);
  assert.deepEqual([marked(), isInHead()], [-1, false]);
  enterHead(layer);
  assert.equal(headCommand('down', layer), true);
  assert.equal(isInHead(), false);
});

test('Back, Start and the like stay with the page, also from the arrow', () => {
  layer = page('st-back');
  for (const cmd of ['back', 'settings', 'search', 'menu']) { enterHead(layer); assert.equal(headCommand(cmd, layer), false); assert.equal(isInHead(), false); }
});

test('no arrow, one behind a picture, or something being carried: Left does nothing', () => {
  layer = page('st-tab');
  assert.equal(enterHead(layer), false);
  layer = covered = page('st-back');
  assert.equal(enterHead(layer), false);
  covered = null;
  layer.className = 'moving';
  assert.equal(enterHead(layer), false);
});

test('another screen, or the mouse, takes the mark away', async () => {
  for (const change of [{ overlay: 'stats' }, { screen: 'library' }]) {
    layer = page('st-back');
    enterHead(layer);
    set(change); await new Promise((r) => setTimeout(r, 20));
    assert.equal(isInHead(), false, JSON.stringify(change));
  }
  state.input = 'kbd';
  layer = page('st-back');
  enterHead(layer);
  set({ input: 'pad' }); await new Promise((r) => setTimeout(r, 20));
  assert.equal(isInHead(), true);
  set({ input: 'mouse' }); await new Promise((r) => setTimeout(r, 20));
  assert.equal(isInHead(), false);
});
