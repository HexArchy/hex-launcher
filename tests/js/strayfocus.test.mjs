// Enter belongs to the ring, unless Tab or a reader moved the browser's focus elsewhere: a ring that went on a moment ago is no such move.
// Before: Down on a game's page, then Enter as its first news lit up, started the game. Run: npm test (node only).
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

const { followSoon, strayFocus } = await import('../../crates/hex-app/ui/js/parts/a11y.js');

test('Enter goes to what is marked while the focus is still on its way there', () => {
  const layer = document.createElement('section'), [play, news, other] = ['play', 'news', 'other'].map(() => document.createElement('button'));
  let ring = play, active = document.body;
  for (const b of [play, news, other]) Object.assign(b, { tabIndex: 0, isConnected: true, matches: (s) => /button/.test(s), getClientRects: () => [1], checkVisibility: () => true, contains: (x) => x === b, focus: () => { active = b; } });
  if (typeof HTMLElement === 'undefined') globalThis.HTMLElement = play.constructor;
  layer.append(play, news, other);
  Object.assign(layer, { hidden: false, matches: (s) => s === '.screen', contains: (x) => layer.children.includes(x), querySelectorAll: () => (ring ? [ring] : []), querySelector: () => null });
  document.querySelector = (s) => (s === '.screen.active' ? layer : null);
  document.getElementById = () => null;
  Object.defineProperty(document, 'activeElement', { configurable: true, get: () => active });

  followSoon();
  assert.equal(strayFocus(), null);
  assert.equal(active, play, 'the focus is on the marked button');
  ring = news;   // the answer came, no key moved it
  assert.equal(strayFocus(), null, 'Enter is for the news, not for the button behind it');
  active = other;
  assert.equal(strayFocus(), other, 'Tab went there: Enter is for that');
});
