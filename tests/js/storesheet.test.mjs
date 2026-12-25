// The filter sheet of the store: rare filters wait behind one row, one in use shows at once. And a catalogue that cannot be reached: its
// button has the mark. Run: npm test (node only).
import test from 'node:test';
import assert from 'node:assert/strict';
import { app } from './helpers/dom.mjs';

const proto = Object.getPrototypeOf(app);
Object.assign(proto, { animate: () => ({ cancel() {} }), scrollTo() {}, blur() {}, matches: () => false, contains(x) { return x === this || this.children.some((c) => c.contains(x)); } });
let front = null;
globalThis.__TAURI__ = {
  core: { invoke: async (cmd) => (cmd === 'shop_front' ? front() : cmd === 'shop_home' ? {} : cmd === 'shop_recent' ? [{ key: 'steam:1', title: 'Seen', source: 'steam' }] : null) },
  event: { listen: async () => () => {} },
};
const UI = '../../crates/hex-app/ui/js/';
const { openFilters, closeFilters, sheetCommand } = await import(UI + 'parts/filtersheet.js');
const { defaultQuery, loadFront } = await import(UI + 'catalog.js');
const sleep = (ms) => new Promise((r) => { setTimeout(r, ms); });

const rows = () => app.querySelectorAll('.fs-row').map((r) => r.dataset.id || 'buttons');
const marked = () => app.querySelectorAll('.fs-row').find((r) => r.classList.contains('focus')).dataset.id;

test('rare filters wait behind one row, and what it opens has the mark', () => {
  openFilters(defaultQuery(), null, () => {});
  assert.deepEqual(rows(), ['tags', 'price', 'disc', 'rating', 'owned', 'more', 'buttons']);
  for (let i = 0; i < 5; i++) sheetCommand('down');
  sheetCommand('accept');
  assert.deepEqual(rows(), ['tags', 'price', 'disc', 'rating', 'owned', 'release', 'ru', 'deck', 'free', 'pad', 'ign', 'buttons']);
  assert.equal(marked(), 'release');
  closeFilters();
});

test('a rare filter in use shows at once', () => {
  openFilters({ ...defaultQuery(), releasedOnly: false, comingSoon: true, ru: 'voice' }, null, () => {});
  assert.deepEqual(rows(), ['tags', 'price', 'disc', 'rating', 'owned', 'release', 'ru', 'more', 'buttons']);
  for (let i = 0; i < 7; i++) sheetCommand('down');
  sheetCommand('accept');
  assert.equal(marked(), 'deck', 'the first new one');
  closeFilters();
});

test('a catalogue that cannot be reached marks its button, unless one chose a game', async () => {
  const { state, set } = await import(UI + 'state.js');
  Object.assign(state, { screen: 'home', storeTab: 'catalog', input: 'pad', store: null });
  const { mountStore } = await import(UI + 'views/store.js');
  const root = document.createElement('div');
  app.append(root);
  const view = mountStore(root);
  const focus = () => { const el = root.querySelectorAll('.focus').at(-1); return el ? el.className + ' ' + el.textContent : ''; };
  front = async () => { await sleep(40); throw new Error('net'); };
  set({ screen: 'store' });
  await sleep(20);
  assert.match(focus(), /Seen/, 'what was viewed lately stands there first');
  await sleep(60);
  assert.doesNotMatch(focus(), /Seen/);
  assert.match(focus(), /empty-btn/);
  view.command('down');
  assert.match(focus(), /Seen/);
  loadFront(true);
  await sleep(80);
  assert.match(focus(), /Seen/, 'chosen by hand: it stays');
});

test('the mouse takes the mark along to a button: one is white, the marked one', async () => {
  const { state } = await import(UI + 'state.js');
  state.input = 'mouse';
  openFilters(defaultQuery(), { genres: [], tags: [{ id: 1, name: 'One' }] }, () => {});
  await sleep(620);   // a sheet that slides in under a resting pointer takes no hover
  const enter = (el) => el.on.pointerenter.forEach((f) => f());
  const sel = () => app.querySelectorAll('.fs-btn').filter((b) => b.classList.contains('sel') || b.classList.contains('focus'));
  assert.equal(sel().length, 0);
  const [show, reset] = app.querySelectorAll('.fs-btn');
  for (const b of [reset, show]) { enter(b); assert.deepEqual(sel(), [b]); }
  sheetCommand('first'); sheetCommand('accept');
  const [all, done] = app.querySelectorAll('.fs-btn');
  for (const b of [done, all]) { enter(b); assert.deepEqual(sel(), [b]); }
  closeFilters();
});
