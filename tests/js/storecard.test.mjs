// The addresses a store tile asks for. Run: npm test (node only).
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

globalThis.location ??= { protocol: 'http:', hash: '', search: '' };
const { storeArtUrls } = await import('../../crates/hex-app/ui/js/parts/storecard.js');

test('an own picture is asked for in full wherever it stands in the list', () => {
  const urls = storeArtUrls(['https://x/a.jpg', 'C:/art/b.jpg', 'C:/art/c.jpg']);
  assert.equal(urls.length, 3);
  assert.equal(urls[0], 'https://x/a.jpg');
  assert.ok(urls[1].endsWith(encodeURIComponent('C:/art/b.jpg')), urls[1]);
  assert.ok(!urls.some((u) => u.includes('?w=')), urls.join(' '));
});
