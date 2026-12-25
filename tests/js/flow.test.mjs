// Between the screens: the ground of a page goes softly, a list drawn again keeps its pictures, a step on Home is felt as a step, and the
// first frame has one title. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import './helpers/dom.mjs';

const { setInterval: every } = globalThis;
globalThis.setInterval = (...a) => every(...a).unref();
globalThis.MutationObserver = class { observe() {} takeRecords() { return []; } disconnect() {} };
const ui = '../../crates/hex-app/ui/';
const { api } = await import(ui + 'js/ipc.js');
const { state, set } = await import(ui + 'js/state.js');
const { groundOf, going } = await import(ui + 'js/parts/ground.js');
const { keepFaces } = await import(ui + 'js/parts/storecard.js');
const { padCommand } = await import(ui + 'js/haptics.js');

test('a page over a bright one has the ground, the bright ones have none', () => {
  assert.equal(groundOf({ overlay: 'settings', screen: 'home' }), 'settings');
  assert.equal(groundOf({ overlay: null, screen: 'store' }), 'store');
  for (const screen of ['home', 'page']) assert.equal(groundOf({ overlay: null, screen }), null);
});

test('the ground starts from what is seen, holds under the next dark page and ends clear', () => {
  const dark = going(0.8, true, false, false), bright = going(0.8, false, false, false), calm = going(0.8, true, false, true);
  assert.deepEqual(dark.frames, [{ opacity: 0.8 }, { opacity: 0.8, offset: 0.66 }, { opacity: 0 }]);
  assert.deepEqual(bright.frames, [{ opacity: 0.8 }, { opacity: 0 }]);
  assert.ok(bright.ms < dark.ms && calm.ms <= 120);
  for (const still of [true, false]) {
    const at = going(1, true, true, still).frames.map((f) => f.offset).filter((x) => x != null);
    assert.deepEqual(at, [...at].sort((a, b) => a - b), 'the browser refuses offsets out of order');
  }
});

test('a list drawn again keeps the pictures that stand there, and only the same ones', () => {
  const face = (of, loaded) => { const f = document.createElement('div'); f.className = 'sface' + (loaded ? ' loaded' : ''); f._of = of; f.replaceWith = (o) => { f.now = o; }; return f; };
  const old = [face('a', true), face('b', false)], fresh = ['a', 'b', 'c', 'a'].map((x) => face(x, false)), list = document.createElement('div');
  list.append(...fresh);
  keepFaces(old, list);
  assert.deepEqual(fresh.map((f) => f.now), [old[0], undefined, undefined, undefined]);
});

test('Home says only where the focus goes: that is a step, and no move is an edge', async () => {
  const felt = [];
  api.haptic = async (name) => { felt.push(name); return true; };
  Object.assign(state, { settings: { ...(await api.getSettings()), vibration: 'soft' }, input: 'pad', focusId: 'a' });
  const press = async (run) => { felt.length = 0; padCommand('right', run); await new Promise((r) => setTimeout(r, 200)); return felt; };
  await new Promise((r) => setTimeout(r, 300));   // the same event is dropped for a moment, counted from the start of the program
  assert.deepEqual(await press(() => { set({ focusId: 'b' }); return true; }), ['focus']);
  assert.deepEqual(await press(() => true), ['edge']);
});

test('the first frame has one title: the top line knows its screen before the program does', () => {
  assert.match(readFileSync(new URL(ui + 'index.html', import.meta.url), 'utf8'), /id="app"[^>]* data-top="home"/);
});
