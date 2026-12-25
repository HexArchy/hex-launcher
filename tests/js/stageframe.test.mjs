// The launch screen on a page that is not drawn. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

const { frame, preText } = await import('../../crates/hex-app/ui/js/parts/stage.js');
const { setLang } = await import('../../crates/hex-app/ui/js/i18n.js');

test('a hidden page gets no frames, and the return from a game ends all the same', async () => {
  globalThis.requestAnimationFrame = () => 0;
  let late;
  const never = new Promise((r) => { late = setTimeout(() => r('stuck'), 3000); });
  assert.equal(await Promise.race([frame().then(() => 'went on'), never]), 'went on');
  clearTimeout(late);
});

test('a page that is drawn goes on with the frame', async () => {
  globalThis.requestAnimationFrame = (fn) => setTimeout(fn, 0);
  const from = performance.now();
  await frame();
  assert.ok(performance.now() - from < 200);
});

test('a window that grows is measured when it covers the screen, also when the page hears of it before the answer', async () => {
  const { grown } = await import('../../crates/hex-app/ui/js/parts/stage.js');
  const heard = new Set(), resize = () => [...heard].forEach((f) => f());
  globalThis.addEventListener = (k, f) => { if (k === 'resize') heard.add(f); };
  globalThis.removeEventListener = (k, f) => heard.delete(f);
  globalThis.screen = { width: 1920, height: 1080 };
  const size = (w, h) => { globalThis.innerWidth = w; globalThis.innerHeight = h; };
  const took = async (p) => { const from = performance.now(); await p; return performance.now() - from; };
  // first the size, then the answer
  size(1280, 720);
  let first = grown(new Promise((r) => { setTimeout(r, 150); }));
  setTimeout(() => { size(1920, 1080); resize(); }, 20);
  assert.ok(await took(first) < 140);
  assert.equal(heard.size, 0, 'the listener is gone');
  // the size fits already
  assert.ok(await took(grown(new Promise(() => {}))) < 20);
  // a bar stays: the size that came is the one
  size(1280, 720);
  first = grown(Promise.resolve());
  setTimeout(() => { size(1920, 1040); resize(); }, 20);
  const bar = await took(first);
  assert.ok(bar > 90 && bar < 300, String(bar));
  // no window at all: 400 ms like before
  size(1280, 720);
  const none = await took(grown(Promise.resolve()));
  assert.ok(none > 380 && none < 700, String(none));
});

test('a client that only opened the page: the screen says which button to press', () => {
  setLang('ru');
  assert.equal(preText('play', 'battlenet'), 'Нажмите «Играть» в Battle.net');
  setLang('en');
  assert.equal(preText('play', 'battlenet'), 'Press Play in Battle.net');
  assert.notEqual(preText('store', 'battlenet'), preText('play', 'battlenet'));
  assert.notEqual(preText('signIn', 'battlenet'), preText('play', 'battlenet'));
});
