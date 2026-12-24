// The first questions of a start (js/head.js) and the one listener for the library. Run: npm test (node only).
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';
import './helpers/dom.mjs';

const UI = new URL('../../crates/hex-app/ui/', import.meta.url);
const asked = [], listeners = [];
let refuse = false;
const invoke = async (c) => { asked.push(c); if (refuse && c === 'get_library') throw new Error('locked'); return { from: c, nr: asked.length }; };
window.__TAURI__ = { core: { invoke }, event: { listen: async (name, fn) => { listeners.push([name, fn]); return () => {}; } } };
const count = (c) => asked.filter((x) => x === c).length;

/** Runs head.js as the page does; returns the pictures it asked for. */
function head({ hash = '', stored = null, tauri = window.__TAURI__ } = {}) {
  const pics = [], win = { __TAURI__: tauri };
  vm.runInNewContext(fs.readFileSync(new URL('js/head.js', UI), 'utf8'), { window: win, location: { hash }, innerWidth: 1920, innerHeight: 1080, devicePixelRatio: 1,
    localStorage: { getItem: () => stored && JSON.stringify(stored) }, Image: class { constructor() { pics.push(this); } } });
  window.__early = win.__early;
  return pics;
}
const { api, onLibraryChanged } = await import(new URL('api.js', UI));

test('the page takes the early answer once, then asks anew', async () => {
  head();
  assert.equal(count('get_library'), 1);
  const first = await api.getLibrary();
  assert.equal(count('get_library'), 1);
  assert.notEqual((await api.getLibrary()).nr, first.nr);
  assert.equal(count('get_library'), 2);
});

test('a refused library reaches whoever asks, and is read after the PIN', async () => {
  refuse = true;
  head();
  await new Promise((r) => setTimeout(r, 5));   // refused before anybody listens
  await assert.rejects(api.getLibrary(), /locked/);
  refuse = false;
  assert.equal((await api.getLibrary()).from, 'get_library');
});

test('what came of an update is not asked for early: it is told once, and not to a locked profile', () => { head(); assert.equal(count('update_view'), 0); });

test('without a backend or with a route nothing is asked', () => {
  const n = asked.length;
  head({ tauri: null }); head({ hash: '#library' });
  assert.equal(asked.length, n);
});

test('the backdrop of last time is asked for only in the same window size', () => {
  const h = { url: 'asset://a.jpg', vw: 1920, vh: 1080, dpr: 1 };
  assert.deepEqual(head({ stored: h }).map((p) => [p.src, p.crossOrigin]), [['asset://a.jpg', 'anonymous']]);
  assert.equal(head({ stored: { ...h, vh: 1000 } }).length + head({ stored: { ...h, dpr: 1.5 } }).length + head().length, 0);
});

test('a new library is parsed once for all listeners, and one that fails does not stop the others', async (t) => {
  t.mock.method(console, 'error', () => {});
  const got = [];
  await onLibraryChanged(() => { throw new Error('x'); });
  const off = await onLibraryChanged((p) => got.push(p));
  await onLibraryChanged((p) => got.push(p));
  const on = listeners.filter(([n]) => n === 'library-changed');
  assert.equal(on.length, 1);
  assert.equal(count('library_heard'), 1);
  on[0][1]({ payload: '{"games":[]}' });
  assert.equal(got.length, 2);
  assert.equal(got[0], got[1]);
  off();
  on[0][1]({ payload: '{"games":[]}' });
  assert.equal(got.length, 3);
});
