// The pictures of the neighbours on Home: which, and not under a held arrow. Run: npm test (node only).
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

const asked = [];
globalThis.Image = class {
  naturalWidth = 1920; naturalHeight = 1080;
  set src(u) { asked.push(decodeURIComponent(u).match(/([a-z])\.jpg/)[1]); setTimeout(() => this.onload(), 1); }
};
globalThis.devicePixelRatio = 1;
Object.defineProperty(document, 'hidden', { value: false, configurable: true, writable: true });
const { state, set } = await import('../../crates/hex-app/ui/js/state.js');
const { neighbours, startNextup } = await import('../../crates/hex-app/ui/js/parts/nextup.js');
const { takeHero } = await import('../../crates/hex-app/ui/js/parts/art.js');
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const list = [...'abcdefgh'].map((x, i) => ({ id: 'steam:' + x, source: 'steam', title: x, installed: true, lastPlayed: 1000 - i, playtimeSecs: 0, hero: `C:/${x}.jpg`, heroes: [] }));

test('first the one ahead, then the one behind; the way back turns it round', () => {
  const ids = (id) => neighbours(list, 'steam:' + id).map((g) => g.title).join('');
  assert.deepEqual([ids('c'), ids('d'), ids('c'), ids('a'), ids('h')], ['db', 'ec', 'bd', 'b', 'g']);
});

test('at rest the neighbours are loaded, one that is shown is taken over; a held arrow loads nothing', async () => {
  set({ games: list, screen: 'home', overlay: null, focusId: 'steam:b' });
  startNextup();
  for (let i = 0; i < 2000 && asked.length < 2; i++) await sleep(5);
  await sleep(100);   // and no third
  assert.deepEqual(asked.sort(), ['a', 'c']);
  asked.length = 0;
  await takeHero('http://heximg.localhost/' + encodeURIComponent('C:/c.jpg') + '?w=1920&h=1080');
  assert.deepEqual(asked, []);
  for (const x of 'cdefg') { set({ focusId: 'steam:' + x }); await sleep(40); }
  assert.deepEqual(asked, []);
  document.hidden = true;
  await sleep(500);
  assert.deepEqual(asked, [], 'nothing in the tray');
  document.hidden = false;
});
