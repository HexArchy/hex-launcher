// How many tiles stand in a row on every shape of window (js/scale.js). Run: npm test (node only).
import test from 'node:test';
import assert from 'node:assert/strict';

const { columns, widthU, setScreenEdges } = await import('../../crates/hex-app/ui/js/scale.js');
const at = (w, h) => { globalThis.innerWidth = w; globalThis.innerHeight = h; return [columns(265, 24), columns(530, 40, 0.1), columns(531, 25, 0.1)]; };

test('covers, store tiles and pictures by the shape of the window', () => {
  for (const [w, h, want] of [
    [2560, 1440, [8, 4, 4]], [1920, 1080, [8, 4, 4]], [1366, 768, [8, 4, 4]], [1280, 800, [8, 4, 4]], [1280, 720, [8, 4, 4]],
    [3440, 1440, [11, 6, 6]], [2560, 1080, [11, 6, 6]], [5120, 1440, [17, 9, 9]], [3840, 1080, [17, 9, 9]],
  ]) assert.deepEqual(at(w, h), want, w + 'x' + h);
});

test('they always fit between the margins', () => {
  for (let w = 700; w <= 5200; w += 37) for (const h of [720, 1080, 1440]) {
    const [covers, cards] = at(w, h);
    assert.ok(covers === 1 || covers * 265 - 24 <= widthU() + 1.1, w + 'x' + h);
    assert.ok(cards === 1 || (widthU() + 40) / cards >= 530 * 0.9 - 1, w + 'x' + h);
  }
});

test('the screen edges setting takes nothing away', () => {
  globalThis.document = { documentElement: { style: { setProperty() {} }, classList: { toggle() {} }, lang: 'en' } };
  globalThis.window = { dispatchEvent() {} };
  setScreenEdges(30);
  assert.deepEqual(at(2560, 1440), [8, 4, 4]);
  setScreenEdges(0);
});
