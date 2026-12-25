// The pointer is away while a pad is used in full screen, and only then.
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

const on = {};
globalThis.addEventListener = (k, f) => { (on[k] ||= []).push(f); };
const fire = (k) => (on[k] || []).forEach((f) => f({}));
Object.assign(globalThis, { devicePixelRatio: 1 });

const { state, set } = await import('../../crates/hex-app/ui/js/state.js');
const { mountPadCursor } = await import('../../crates/hex-app/ui/js/input.js');
const settle = () => new Promise((r) => setTimeout(r, 20));

test('a pad in full screen has no pointer; a window, the mouse and another window have', async () => {
  const root = document.createElement('div'), gone = () => root.classList.contains('padcursor');
  Object.assign(state, { input: 'pad', fullscreen: true });
  mountPadCursor(root);
  assert.equal(gone(), true, 'at once');
  const to = async (patch) => { set(patch); await settle(); return gone(); };
  assert.equal(await to({ fullscreen: false }), false, 'in a window');
  assert.equal(await to({ fullscreen: true }), true);
  assert.equal(await to({ input: 'mouse' }), false, 'a click or a moved mouse');
  assert.equal(await to({ input: 'kbd' }), false, 'the keyboard leaves it');
  assert.equal(await to({ input: 'pad' }), true);
  fire('blur');
  assert.equal(gone(), false);
  assert.equal(await to({ input: 'kbd' }), false);
  assert.equal(await to({ input: 'pad' }), false, 'still away');
  fire('focus');
  assert.equal(gone(), true);
});
