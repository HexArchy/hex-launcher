// The addresses a store tile asks for. Run: npm test (node only).
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

globalThis.location ??= { protocol: 'http:', hash: '', search: '' };
const { storeArtUrls, fillStoreFace } = await import('../../crates/hex-app/ui/js/parts/storecard.js');
const { api } = await import('../../crates/hex-app/ui/js/ipc.js');
const { state } = await import('../../crates/hex-app/ui/js/state.js');

test('a tile without a picture asks for its title only while covers go by title', async () => {
  const asked = [], was = state.settings;
  api.shopArtSearch = async (title) => { asked.push(title); return []; };
  api.shopTitleArt = async () => null;
  const look = async (title, settings) => { state.settings = settings; fillStoreFace(document.createElement('span'), [], title); await new Promise((r) => setTimeout(r, 20)); };
  await look('Alan Wake', { downloadArt: false, artByTitle: true });
  await look('Alan Wake', { downloadArt: true, artByTitle: false });
  assert.deepEqual(asked, []);
  await look('Alan Wake', { downloadArt: true, artByTitle: true });
  assert.deepEqual(asked, ['Alan Wake'], 'and the "no" of before is not remembered');
  state.settings = was;
});

test('an own picture is asked for in full wherever it stands in the list', () => {
  const urls = storeArtUrls(['https://x/a.jpg', 'C:/art/b.jpg', 'C:/art/c.jpg']);
  assert.equal(urls.length, 3);
  assert.equal(urls[0], 'https://x/a.jpg');
  assert.ok(urls[1].endsWith(encodeURIComponent('C:/art/b.jpg')), urls[1]);
  assert.ok(!urls.some((u) => u.includes('?w=')), urls.join(' '));
});
