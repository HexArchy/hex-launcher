// The minute before a planned sleep takes every input for itself, and the words of the area. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

const { idleInput, guardInput } = await import('../../crates/hex-app/ui/js/parts/idle.js');
const { noteText } = await import('../../crates/hex-app/ui/js/system.js');
const words = await import('../../crates/hex-app/ui/js/i18ndlwake.js');

test('an input that stops the countdown does nothing else, the next one is free again', () => {
  let stopped = 0;
  assert.equal(idleInput(), false);
  guardInput(() => { stopped++; guardInput(null); });
  assert.equal(idleInput(true), true);
  assert.equal(idleInput(true), false);
  assert.equal(stopped, 1);
});

test('a finished download is told with its name, a hidden game without one', () => {
  const say = (title, body = '') => noteText({ kind: 'done', title, body });
  assert.ok(say('Hades').includes('Hades') && !say('Hades').includes('{'));
  assert.match(say('Hades', '2'), /Hades.*2/);
  for (const s of [say(''), say('', '3')]) assert.ok(s.length > 5 && !/[{}]/.test(s), s);
});

test('both languages have the same words', () => assert.deepEqual(Object.keys(words.ru), Object.keys(words.en)));
