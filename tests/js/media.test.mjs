// What the gallery says about a file. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

const { whenText, madeText, isPiece } = await import('../../crates/hex-app/ui/js/media.js');
const { t } = await import('../../crates/hex-app/ui/js/i18n.js');
const words = await import('../../crates/hex-app/ui/js/i18nmedia.js');

test('the year stands only in the date of another one', () => {
  const now = new Date(), y = now.getFullYear(), at = (d) => d.getTime() / 1000;
  assert.ok(!whenText(at(now)).includes(String(y)));
  assert.ok(whenText(at(new Date(y - 1, 5, 3, 12))).includes(String(y - 1)));
});

test('a piece of a clip is known by the name the backend gives it, and says so', () => {
  assert.deepEqual(['C:\\v\\2024-05-01 21-04-11 - clip.mp4', '/v/a - clip 12.mov', '/v/a - clipped.mp4', '/v/a - clip x.mp4', '/v/a - clip/b.mp4', '/v/a.mp4'].map(isPiece), [true, true, false, false, false, false]);
  const at = Date.now() / 1000;
  assert.equal(madeText({ at, path: '/v/a.mp4' }), whenText(at));
  assert.ok(madeText({ at, path: '/v/a - clip.mp4' }).endsWith(t('md.piece')));
});

test('both languages have the same words', () => assert.deepEqual(Object.keys(words.ru), Object.keys(words.en)));
