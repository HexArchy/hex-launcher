// How much a bright background is darkened behind the texts (js/parts/art.js): nothing on dark pictures, enough on bright ones, only the edge that needs it.
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

const { lightGrid, brightness } = await import('../../crates/hex-app/ui/js/parts/art.js');

const W = 64, H = 36;
const picture = (f) => lightGrid(Float32Array.from({ length: W * H }, (_, i) => f(i % W, Math.floor(i / W))), W, H);

test('a dark or medium picture stays as it is', () => {
  for (const v of [0, 40, 90, 125]) assert.deepEqual(brightness(picture(() => v)), { left: 0, bottom: 0, top: 0 });
  assert.deepEqual(brightness(undefined), { left: 0, bottom: 0, top: 0 });
});

test('a white picture is dark enough for the titles and darker still for the grey labels', () => {
  const b = brightness(picture(() => 255));
  assert.ok(255 * (1 - b.left) <= 102 && 255 * (1 - b.top) <= 114 && 255 * (1 - b.bottom) <= 88, JSON.stringify(b));
});

test('only the edge that is bright is darkened; one small light does not count', () => {
  const sky = brightness(picture((x, y) => (y < H * 0.24 ? 240 : 40)));
  assert.ok(sky.top > 0 && !sky.bottom && !sky.left, JSON.stringify(sky));
  assert.deepEqual(brightness(picture((x, y) => (x > 4 && x < 9 && y > 28 && y < 32 ? 255 : 30))), { left: 0, bottom: 0, top: 0 });
});

test('what counts is the part of the picture in the window', () => {
  const half = picture((x) => (x < W / 2 ? 255 : 20));
  assert.ok(brightness(half, [0, 0, 0.5, 1]).bottom > 0);
  assert.deepEqual(brightness(half, [0.5, 0, 1, 1]), { left: 0, bottom: 0, top: 0 });
});

test('a picture that is drawn at half its light needs nothing', () => assert.deepEqual(brightness(picture(() => 250), undefined, 0.5), { left: 0, bottom: 0, top: 0 }));

test('another screen names its own places, and beside the picture nothing is darkened', () => {
  const white = 'z'.repeat(96), black = '0'.repeat(96), texts = { top: [0, 0, 1, 0.11, 130], low: [0, 0.8, 1, 0.9, 130] };
  assert.deepEqual(brightness(white, undefined, 1, texts), { top: 0.49, low: 0.49 });
  assert.deepEqual(brightness(black, undefined, 1, texts), { top: 0, low: 0 });
  // a very wide screenshot: the window's top and bottom are its black bars
  assert.deepEqual(brightness(white, [0, -0.5, 1, 1.5], 1, texts), { top: 0, low: 0 });
  // only the upper part of the picture is bright
  assert.deepEqual(brightness('z'.repeat(24) + '0'.repeat(72), undefined, 1, texts), { top: 0.49, low: 0 });
});
