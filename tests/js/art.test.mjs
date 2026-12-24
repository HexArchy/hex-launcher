// How a picture that fills the window is placed, whole or cut to the window by the backend. Run: npm test (node only).
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

const { framing, heroEntry, fullSrc, focusPos } = await import('../../crates/hex-app/ui/js/parts/art.js');
globalThis.devicePixelRatio = 1;
const pic = (naturalWidth, naturalHeight) => ({ naturalWidth, naturalHeight });
/** Detail of a picture `n` samples wide with its subject at `at` (0 to 1). */
const detail = (n, at) => Array.from({ length: n }, (_, i) => (Math.abs(i / n - at) < 0.06 ? 'z' : '2')).join('');
const hero = { path: 'C:/a.jpg', width: 3840, height: 1240 };

test('a cut picture shows the same part as the whole one', () => {
  // the backend keeps the window and 30 % of what is left over, from the middle
  const full = 3840 * (1080 / 1240), view = 1920, cut = view + (full - view) * 0.3, off = (full - cut) / 2;
  for (const at of [0.35, 0.42, 0.5, 0.58, 0.65]) {   // a subject further out was cut off, then the middle is shown
    const whole = framing(pic(3840, 1240), { p: [detail(64, at), ''] }, hero);
    const part = framing(pic(cut, 1080), { p: [detail(64, (at * full - off) / cut), ''] }, hero);
    const left = [whole.view[0] * full, off + part.view[0] * cut];
    assert.ok(Math.abs(left[0] - left[1]) < 0.05 * view, `${at}: ${left}`);
  }
});

test('a whole picture of unknown size keeps its limits, a tall one its top', () => {
  assert.equal(framing(pic(3840, 1240), { p: [detail(64, 0.02), ''] }, undefined).x, 35);
  assert.ok(framing(pic(1200, 1000), { p: ['', detail(53, 0.9)] }, undefined).y <= 22);
  assert.equal(focusPos('', 0.5, 50), 50);
});

test('the entry is found by the address that was asked for', () => {
  assert.equal(heroEntry({ heroes: [{ path: 'C:/b.jpg' }, hero] }, fullSrc(hero.path)), hero);
  assert.match(fullSrc(hero.path), /\?w=1920&h=1080$/);
  assert.match(fullSrc(hero.path, 2560, 1440), /\?w=2560&h=1440$/);   // the window grows for the launch screen
});
