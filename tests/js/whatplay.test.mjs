// "What to play?": another game is never one that is on the screen, and an answered question keeps the mark. Run: npm test (node only).
import test from 'node:test';
import assert from 'node:assert/strict';
import { registerHooks } from 'node:module';
import './helpers/dom.mjs';

document.documentElement.classList.add('reduce-motion');   // this small page has no animations
const x = (globalThis.hexWhat = { asked: [], menu: null, data: { minutes: null, mode: 'any' }, refused: new Set() });
x.answer = (ask) => {   // like the backend: new objects every time
  if (ask) Object.assign(x.data, ask);
  return { picks: [...'abcdefgh'].filter((id) => !x.refused.has(id)).map((id) => ({ id, installed: true, reason: { kind: 'playing' } })), ...x.data, refused: x.refused.size, library: 8, together: true, learned: false };
};
const G = 'const x = globalThis.hexWhat;';
const STUBS = {
  '../ipc.js': G + 'export const imgUrl = () => null; export const onBackendEvent = () => {}; export const api = { suggestGames: async (a) => x.answer(a), suggestRefuse: async (id) => { x.refused.add(id); }, suggestReset: async () => {} };',
  '../actions.js': 'export const play = () => {}; export const install = () => {};',
  '../parts/menu.js': G + 'export const openMenu = (el, list) => { x.menu = list; };',
  '../parts/art.js': 'export const CORS = false; export const fillFace = () => {}; export const heroSrc = () => null; export const devW = () => 1; export const analyze = () => null; export const brightness = () => ({ all: 0 });',
  '../parts/toast.js': 'export const toast = () => {};', '../undo.js': 'export const undoLast = () => {};', '../offline.js': 'export const onNetworkBack = () => {};',
  './playnext.js': 'export const createNextPage = () => ({ el: document.createElement("div"), moving: false, reset() {}, close() {}, render() {}, focus() {}, command: () => true });',
};
registerHooks({ resolve: (s, ctx, next) => (STUBS[s] && /\/js\/views\/whatplay\.js$/.test(ctx.parentURL) ? { url: 'data:text/javascript,' + encodeURIComponent(STUBS[s]), shortCircuit: true } : next(s, ctx)) });
const { state, set, setLibrary } = await import('../../crates/hex-app/ui/js/state.js');
const { mountWhatPlay } = await import('../../crates/hex-app/ui/js/views/whatplay.js');
const { t } = await import('../../crates/hex-app/ui/js/i18n.js');

setLibrary({ games: [...'abcdefgh'].map((id) => ({ id, title: id, source: 'steam', installed: true, collections: [] })), launchers: [], collections: [], smart: [] });
const root = document.createElement('div');
root.hidden = true;
const view = mountWhatPlay(root);
const rest = () => new Promise((r) => setTimeout(r, 5));
const titles = () => root.querySelectorAll('.wp-t').map((e) => e.textContent).join('');
const open = async () => { set({ overlay: null }); await rest(); x.refused.clear(); x.data = { minutes: null, mode: 'any' }; set({ overlay: 'whatplay' }); await rest(); };

test('"Another" brings a game that is not on the screen, press after press', async () => {
  await open();
  assert.equal(state.overlay, 'whatplay');
  assert.equal(titles(), 'abc');
  for (const want of ['dbc', 'ebc', 'fbc', 'gbc', 'hbc', 'bc']) { view.command('menu'); await rest(); assert.equal(titles(), want); }
});

test('an answer leaves the mark on its question', async () => {
  await open();
  view.command('up'); view.command('right'); view.command('accept');
  x.menu.at(-1).run();
  await rest();
  const on = root.querySelectorAll('.wp-ask').map((e) => e.names.has('on'));
  assert.deepEqual(on, [false, true]);
  assert.equal(x.data.mode, 'together');
});

test('without another game to swap in the button says that it only puts this one off', async () => {
  await open();
  const word = () => [...new Set(root.querySelectorAll('.wp-no').map((e) => e.textContent))];
  for (let i = 0; i < 5; i++) { assert.deepEqual(word(), [t('wp.another')]); view.command('menu'); await rest(); }
  assert.equal(titles(), 'hbc');
  assert.deepEqual(word(), [t('wp.putOff')]);
  assert.ok(root.classList.contains('last'), 'the hint bar reads it');
  await open();
  assert.deepEqual(word(), [t('wp.another')]);
});
