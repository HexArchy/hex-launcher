// What the built-in speech says and with which voice (ui/js/parts/speak.js). Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

const { pickVoice, phrase } = await import('../../crates/hex-app/ui/js/parts/speak.js');

test('only a voice of this computer is used, never one that sends the text away', () => {
  const online = { lang: 'ru-RU', localService: false, default: true, name: 'online' };
  assert.equal(pickVoice([online], 'ru'), null);
  assert.equal(pickVoice([online, { lang: 'ru-RU', localService: true, name: 'a' }], 'ru').name, 'a');
  assert.equal(pickVoice([{ lang: 'en-GB', localService: true }], 'ru'), null);
  assert.equal(pickVoice([{ lang: 'en_GB', localService: true, name: 'a' }, { lang: 'en-US', localService: true, default: true, name: 'b' }], 'en').name, 'b');
  assert.equal(pickVoice([], 'en'), null);
});

test('a phrase is name, value, state and position, and only what is there', () => {
  assert.equal(phrase({ name: 'Portal 2' }), 'Portal 2');
  assert.match(phrase({ name: 'Portal 2', pos: [3, 214] }), /^Portal 2\. 3 \S+ 214$/);
  assert.equal(phrase({ name: ' Text\n size ', value: '112 %', stateText: '' }), 'Text size. 112 %');
  assert.ok(phrase({ name: 'word '.repeat(200) }).length <= 180);
});
