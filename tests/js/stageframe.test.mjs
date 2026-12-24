// The launch screen on a page that is not drawn. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

const { frame } = await import('../../crates/hex-app/ui/js/parts/stage.js');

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
