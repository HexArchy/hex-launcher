// Shortcuts in every keyboard layout (js/keyname.js): the letter on the key, or its place where the layout has no Latin letters.
import test from 'node:test';
import assert from 'node:assert/strict';
import { letterOf } from '../../crates/hex-app/ui/js/keyname.js';

const k = (key, code) => letterOf({ key, code });

test('Latin layouts: what the key types, wherever it is', () => {
  assert.equal(k('f', 'KeyF'), 'f');
  assert.equal(k('F', 'KeyF'), 'f');   // Shift or Caps Lock
  assert.equal(k('z', 'KeyW'), 'z');   // AZERTY
  assert.equal(k(',', 'KeyM'), ',');   // AZERTY: Settings, not M
  assert.equal(k('M', 'Semicolon'), 'm');
});
test('layouts without Latin letters: the place of the key', () => {
  assert.equal(k('а', 'KeyF'), 'f');   // Russian
  assert.equal(k('б', 'Comma'), ',');
  assert.equal(k('я', 'KeyZ'), 'z');
  assert.equal(k('ㄹ', 'KeyF'), 'f');
  assert.equal(k('ƒ', 'KeyF'), 'f');   // Option+F on a Mac
  assert.equal(k('Dead', 'KeyK'), 'k');
});
test('keys that type nothing keep their name', () => {
  assert.equal(k('Enter', 'Enter'), 'Enter');
  assert.equal(k('ArrowLeft', 'ArrowLeft'), 'ArrowLeft');
});
