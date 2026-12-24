// Keys that belong to the input method reach no screen; what follows them does.
import test from 'node:test';
import assert from 'node:assert/strict';
import { mountIme, unfinished } from '../../crates/hex-app/ui/js/ime.js';

test('Enter that takes a word is not an Enter of the page', () => {
  let hear = null;
  globalThis.window = { addEventListener: (type, fn, capture) => { assert.deepEqual([type, capture], ['keydown', true]); hear = fn; } };
  mountIme();
  const heard = (e) => { let stopped = false, prevented = false; hear({ key: 'Enter', target: { tagName: 'INPUT' }, ...e, stopImmediatePropagation: () => { stopped = true; }, preventDefault: () => { prevented = true; } }); assert.ok(!prevented, 'the input method keeps its key'); return !stopped; };
  assert.equal(heard({ isComposing: true, keyCode: 229 }), false);
  assert.equal(heard({ isComposing: false, keyCode: 229 }), false, 'Safari: the word is already taken');
  assert.equal(heard({ isComposing: false, keyCode: 13 }), true);
  assert.equal(heard({ isComposing: true, keyCode: 229, target: { tagName: 'TEXTAREA' } }), false);
  assert.equal(heard({ isComposing: false, keyCode: 229, target: { tagName: 'BODY' } }), true);
  delete globalThis.window;
});

test('half a word is no search', () => {
  assert.equal(unfinished({ isComposing: true, data: 'ni hao' }), true);
  assert.equal(unfinished({ isComposing: true, data: 'ぜる' }), true);
  assert.equal(unfinished({ isComposing: true, data: '엘' }), false);
  assert.equal(unfinished({ isComposing: false, data: 'a' }), false);
});
