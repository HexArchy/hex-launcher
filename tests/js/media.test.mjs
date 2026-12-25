// What the gallery says about a file, and the menu of one. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { registerHooks } from 'node:module';
import './helpers/dom.mjs';

const x = (globalThis.hexMedia = { menu: null, phones: async () => [], trim: async () => ({ secs: 6, starts: [0] }) });
const G = 'const x = globalThis.hexMedia;';
const STUBS = {
  './ipc.js': G + 'export const imgUrl = (p) => p; export const api = { phoneHere: () => x.phones(), mediaTrimInfo: () => x.trim(), mediaList: async () => ({ dirs: [], items: [], canCopy: true, canTrash: true, hdr: [] }) };',
  './parts/menu.js': G + 'export const openMenu = (at, list) => { x.menu = list; }; export const openSub = () => {};',
};
registerHooks({ resolve: (s, ctx, next) => (STUBS[s] && ctx.parentURL.endsWith('/js/media.js') ? { url: 'data:text/javascript,' + encodeURIComponent(STUBS[s]), shortCircuit: true } : next(s, ctx)) });

const { whenText, madeText, isPiece, mediaMenu, loadMedia } = await import('../../crates/hex-app/ui/js/media.js');
const { state } = await import('../../crates/hex-app/ui/js/state.js');
const { t } = await import('../../crates/hex-app/ui/js/i18n.js');
const words = (await import('../../crates/hex-app/ui/js/i18n.js')).media;

test('the year stands only in the date of another one', () => {
  const y = new Date().getFullYear(), at = (d) => d.getTime() / 1000;
  assert.ok(!whenText(at(new Date())).includes(String(y)));
  assert.ok(whenText(at(new Date(y - 1, 5, 3, 12))).includes(String(y - 1)));
});

test('a piece of a clip is known by the name the backend gives it, and says so', () => {
  assert.deepEqual(['C:\\v\\2024-05-01 21-04-11 - clip.mp4', '/v/a - clip 12.mov', '/v/a - clipped.mp4', '/v/a - clip x.mp4', '/v/a - clip/b.mp4', '/v/a.mp4'].map(isPiece), [true, true, false, false, false, false]);
  const at = Date.now() / 1000;
  assert.equal(madeText({ at, path: '/v/a.mp4' }), whenText(at));
  assert.ok(madeText({ at, path: '/v/a - clip.mp4' }).endsWith(t('md.piece')));
});

test('one menu over the tile and in the viewer; an answer that never comes takes only its row', async () => {
  await loadMedia();
  state.overlay = 'media';
  state.games = [{ id: 'g', title: 'G' }];
  const pic = { path: '/v/a.png', game: 'g' }, clip = { path: '/v/a.mp4', clip: true, game: 'g' }, trim = () => {};
  const rows = async (it, o) => { x.menu = null; await mediaMenu({ isConnected: true }, it, { trim, ...o }); return x.menu && x.menu.map((r) => r.label); };
  const names = (...k) => k.map((n) => t('md.' + n));
  assert.deepEqual(await rows(pic), names('fav', 'copy', 'reveal', 'useBg', 'delete'));
  assert.deepEqual(await rows(pic, { viewer: true }), names('copy', 'reveal', 'useBg', 'delete'));
  assert.deepEqual(await rows(clip), names('fav', 'trim', 'copy', 'reveal', 'delete'));
  assert.deepEqual(await rows(clip, { viewer: true }), names('trim', 'copy', 'reveal', 'delete'));
  x.phones = async () => [{ id: '1', name: 'P' }];
  assert.equal((await rows(pic))[0], t('md.toPhone'));
  x.phones = x.trim = () => new Promise(() => {});
  assert.deepEqual(await rows(clip), names('fav', 'copy', 'reveal', 'delete'));
  assert.equal(await rows(pic, { still: () => false }), null, 'another file is marked by now');
});

test('both languages have the same words', () => assert.deepEqual(Object.keys(words.ru), Object.keys(words.en)));

test('Up from the buttons of the viewer: nothing is marked, and the focus of the browser does not stay on the button either', async () => {
  const { createMediaViewer } = await import('../../crates/hex-app/ui/js/parts/mediaviewer.js');
  const proto = Object.getPrototypeOf(document.body), was = proto.focus;
  proto.focus = function () { document.activeElement = this; };
  Object.assign(globalThis, { devicePixelRatio: 1 });
  proto.decode = () => new Promise(() => {});
  const v = createMediaViewer({ onClose() {}, onEdit() {}, onAdd() {}, onHints() {} });
  v.open([{ path: 'C:/a.png', name: 'a.png', at: 1, size: 1 }], 0);
  v.command('down');
  const heart = v.el.querySelector('.is-focus');
  assert.ok(heart);
  heart.focus();   // parts/a11y.js follows the mark
  v.command('up');
  assert.equal(v.el.querySelector('.is-focus'), null);
  assert.equal(document.activeElement, v.el);
  v.close();
  proto.focus = was; delete document.activeElement;
});

test('a file that cannot be shown: a title, and the way to its folder only for whoever has the button', async () => {
  const { createMediaViewer } = await import('../../crates/hex-app/ui/js/parts/mediaviewer.js');
  const v = createMediaViewer({ onClose() {}, onEdit() {}, onAdd() {}, onHints() {} });
  const page = () => { v.open([{ path: 'C:/a.jxr', name: 'a.jxr', at: 1, size: 1, hdr: true }], 0); const e = v.el.querySelector('.mv-fail'), out = [e.querySelector('b').textContent, e.querySelector('span')?.textContent, e.querySelectorAll('button').length]; v.close(); return out; };
  assert.deepEqual(page(), [t('md.brokenHdr'), t('md.fromFolder'), 1]);
  state.family = { child: true };
  assert.deepEqual(page().filter(Boolean), [t('md.brokenHdr')]);
  state.family = null;
});

test('Trim: nothing is saved before something was cut off', async () => {
  const { openTrim } = await import('../../crates/hex-app/ui/js/parts/cliptrim.js');
  const proto = Object.getPrototypeOf(document.body);
  proto.pause = proto.load = () => {};
  const root = document.createElement('div');
  const trim = openTrim(root, { path: '/v/a.mp4' }, { secs: 6, starts: [0, 2] }, { muted: true, onClose() {}, onHints() {} });
  const off = () => root.querySelector('.tr-save').getAttribute('aria-disabled');
  const last = () => { trim.command('down'); trim.command('down'); return Object.fromEntries(trim.hints()).accept; };
  assert.equal(last(), undefined);
  assert.equal(off(), 'true');
  trim.command('up'); trim.command('left');
  assert.equal(off(), 'false');
  assert.equal(last(), 'hint.select');
  trim.command('up'); trim.command('right');
  assert.equal(off(), 'true');
  trim.dispose();
  // a clip is 6.03 long, the page and the mouse count in tenths: 6.0 is the whole of it
  const odd = openTrim(root, { path: '/v/b.mp4' }, { secs: 6.03, starts: [0] }, { muted: true, onClose() {}, onHints() {} });
  odd.command('left');
  assert.equal(off(), 'true');
  odd.command('left');
  assert.equal(off(), 'false');
  odd.dispose();
});
