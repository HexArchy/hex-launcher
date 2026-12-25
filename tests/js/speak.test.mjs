// What the built-in speech says and with which voice (ui/js/parts/speak.js). Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

const { pickVoice, phrase, wordsOf, titleOf, about } = await import('../../crates/hex-app/ui/js/parts/speak.js');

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

test('the question of a menu is its name, also when the name stands on the box inside the layer', () => {
  const layer = document.createElement('div'), box = document.createElement('div');
  layer.append(box);
  layer.querySelector = (s) => (s.includes('[role=menu]') ? box : null);   // the helper knows no selectors of attributes
  assert.equal(titleOf(layer), '');
  box.setAttribute('aria-label', 'Shut down the computer?');
  assert.equal(titleOf(layer), 'Shut down the computer?');
  layer.setAttribute('aria-label', 'Store');
  assert.equal(titleOf(layer), 'Store');
});

test('what stands in lines of its own is said as words of their own, a word is never torn', () => {
  const node = (display, ...inside) => Object.assign(document.createElement('div'), { display, childNodes: inside.map((x) => (typeof x === 'string' ? { nodeType: 3, textContent: x } : x)) });
  globalThis.getComputedStyle = (e) => ({ display: e.display });
  const sign = node('flex', 'EA'), row = node('flex', node('block', node('flex', 'Artyom', sign), node('block', 'Do', node('inline', 'ta'), ' 2')), node('none', 'gone'));
  sign.setAttribute('aria-hidden', 'true');
  assert.equal(wordsOf(row), 'Artyom Dota 2');
});

test('a button that shows only numbers says after a pause what it is, and nothing twice', () => {
  const button = (text, title) => Object.assign(document.createElement('button'), { title, matches: () => false, hasAttribute: () => false, childNodes: [{ nodeType: 3, textContent: text }] });
  assert.deepEqual(about(button('10:07', 'System')), ['10:07', 'System']);
  assert.deepEqual(about(button('Settings', 'Settings')), ['Settings', '']);
});
