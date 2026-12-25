// An arrow with nothing to move to scrolls the text around it, and never a list of its own beside it. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

const { edgeScroll } = await import('../../crates/hex-app/ui/js/nav.js');
globalThis.getComputedStyle = () => ({ overflowY: 'auto', overflowX: 'hidden' });

const list = (high) => ({ isConnected: true, scrollTop: 0, scrollLeft: 0, clientHeight: 500, clientWidth: 400, scrollHeight: high, scrollWidth: 400, contains: () => false, closest: () => null, getClientRects: () => [1], scrollTo(to) { this.scrollTop = to.top; } });
/** Two lists; the mark stands in the first, which has nothing to scroll. */
function page(own) {
  const left = list(500), right = list(2000), mark = { closest: (s) => (own && s === '[data-own-scroll]' ? left : null) };
  left.contains = (e) => e === mark;
  return { left, right, layer: { ...list(500), querySelector: () => mark, querySelectorAll: () => [left, right] } };
}

test('a text beside the marked button scrolls', () => {
  const p = page(false);
  assert.equal(edgeScroll(p.layer, 'down'), true);
  assert.ok(p.right.scrollTop > 0);
});

test('a list the focus can go to stays where it is', () => {
  const p = page(true);
  assert.equal(edgeScroll(p.layer, 'down'), false);
  assert.equal(p.right.scrollTop, 0);
  p.left.scrollHeight = 2000;
  assert.equal(edgeScroll({ ...p.layer }, 'down'), true, 'its own list still goes to its end');
  assert.ok(p.left.scrollTop > 0);
});
