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

test('a tile that got no picture without a network asks again when it is back, one that has a picture does not', async () => {
  const { app } = await import('./helpers/dom.mjs');
  const { fillStoreFace } = await import('../../crates/hex-app/ui/js/parts/storecard.js');
  const { answersAgain } = await import('../../crates/hex-app/ui/js/offline.js');
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));
  const tile = (url) => { const f = Object.assign(document.createElement('span'), { isConnected: true }); app.append(f); return fillStoreFace(f, [url], 'Abc', { lookup: false }); };
  const pic = (f) => f.querySelector('img'), tell = (el, what) => el.on[what].forEach((fn) => fn());
  const bad = tile('https://x/bad.jpg'), good = tile('https://x/good.jpg');
  tell(Object.assign(pic(good), { naturalWidth: 460, naturalHeight: 215 }), 'load');
  tell(pic(bad), 'error');
  await wait(650);   // the one retry of a dropped request
  tell(pic(bad), 'error');
  assert.equal(pic(bad), null);
  const had = pic(good);
  answersAgain(); await wait(5);
  assert.ok(pic(bad), 'asked for again');
  assert.equal(pic(good), had, 'left alone');
});
