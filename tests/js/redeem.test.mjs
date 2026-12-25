// A game key in the search: what counts as one, and that it goes nowhere but the clipboard. The search screen is the real one, everything
// around it is replaced. The keys are made up. Run: npm test (node only).
import test from 'node:test';
import assert from 'node:assert/strict';
import { registerHooks } from 'node:module';
import { app } from './helpers/dom.mjs';

const UI = '../../crates/hex-app/ui/js/';
const { keyOf, holdsKey } = await import(UI + 'keyshape.js');

const KEYS = ['AB1CD-EF2GH-IJ3KL', 'ABCDE-FGHIJ-KLMNO', 'ab1cd-ef2gh-ij3kl', 'AB1C-D2EF-GH3I-J4KL', 'A1B-CD2E-FG3H-IJ4K-LM5N', 'AAAAA-BBBBB-CCCCC-DDDDD-1EEEE', 'AB1CD2EF3GH4IJ5KL6'];
const TITLES = ['Half-Life 2', 'HALF-LIFE', 'SPIDER-MAN', 'half-life2', 'HALO', 'L4D2', 'X-COM', 'spider-man', 'counter-strike', 'grand-theft-auto', 'battlefield2042', 'f1-2023', 'GTA5', 'S.T.A.L.K.E.R.', 'nier-automata', 'Dota 2', '76561198000000000', 'ведьмак'];

test('what is a key', () => {
  for (const k of KEYS) assert.equal(keyOf(`  ${k} `), k.toUpperCase(), k);
  for (const s of [...TITLES, '', 'AB1CD-EF2GH', 'AB1CD-EF2GH-IJ3KL is it']) assert.equal(keyOf(s), null, s);
});

test('half a key is held back too, a title is not', () => {
  for (const s of TITLES) assert.ok(!holdsKey(s), s);
  for (const k of KEYS) {
    assert.ok(holdsKey(k), k);
    const second = k.indexOf('-') + 1;
    if (second && /\d[A-Z]/.test(k.slice(0, second))) for (let i = second; i <= k.length; i++) assert.ok(holdsKey(k.slice(0, i)), k.slice(0, i));
  }
});

// ---- the search screen
const x = (globalThis.hexKeys = { shop: [], asked: [], stored: [], said: [], logged: [], opened: [], menus: [], toasts: [], copied: [], child: false, listeners: [], state: { overlay: null, input: 'kbd' }, launchers: {} });
const G = 'const x = globalThis.hexKeys;';
const STUBS = {
  'dom.js': null, 'keyshape.js': null, 'redeem.js': null, 'searchindex.js': null,
  'fly.js': 'export const flyToPage = () => {};', 'offline.js': 'export const onNetworkBack = () => {};',
  'ipc.js': G + 'export const api = new Proxy({}, { get: (_, cmd) => async (...a) => { x.asked.push([cmd, ...a]); return cmd === "shopSearch" ? x.shop : undefined; } });',
  'state.js': G + `export const state = x.state; export const set = (s) => Object.assign(x.state, s); export const subscribe = (f) => x.listeners.push(f); export const isChild = () => x.child; export const returnTo = (to) => Object.assign(x.state, to);
    export const launcherInfo = (s) => x.launchers[s] || null; export const gameById = () => null; export const searchGames = (q) => (/half/i.test(q) ? [{ id: 'steam:1', title: 'Half' }] : []);
    export const recentlyPlayed = () => []; export const pageFromOverlay = () => {}; export const takeOverlayAt = () => null; export const warmSearch = () => {};`,
  'actions.js': 'export const play = () => {};', 'i18n.js': 'export const t = (k, p) => k + (p ? JSON.stringify(p) : "");',
  'util.js': 'export const debounce = (f) => (...a) => setTimeout(f, 0, ...a); export const sourceShort = (s) => s;',
  'a11y.js': G + 'export const say = (s) => x.said.push(s);', 'grid.js': 'export const repeated = () => new Set(); export const setFocusCell = () => {}; export const COLS = 6, STORE_COLS = 4;',
  'vgrid.js': 'export const createVGrid = () => ({ setList() {}, has: () => true, reveal() {} });', 'storecard.js': 'export const keepFaces = () => {}; export const createStoreCard = () => document.createElement("div");',
  'shop.js': 'export const openStorePage = () => {};', 'osk.js': 'export const openOsk = () => {}, closeOsk = () => {}, isOskOpen = () => false, oskTarget = () => null;',
  'scale.js': 'export const unitPx = () => 1;', 'nav.js': 'export const reveal = () => {};', 'ime.js': 'export const unfinished = () => false;',
  'settingsindex.js': 'export const findSettings = (q) => (q === "sound" ? [{ page: "sound", key: "s", label: "Sound" }] : []); export const learn = async () => {};',
  'menu.js': G + 'export const openMenu = (_, list, o) => x.menus.push([list, o]);', 'toast.js': G + 'export const toast = (s) => x.toasts.push(s);',
};
registerHooks({
  resolve: (spec, ctx, next) => {
    const name = spec.split('/').pop();
    return /\/ui\/js\/(views\/search|redeem)\.js$/.test(ctx.parentURL || '') && STUBS[name] ? { url: 'data:text/javascript,' + encodeURIComponent(STUBS[name]), shortCircuit: true } : next(spec, ctx);
  },
});
globalThis.MutationObserver = class { observe() {} };
globalThis.CSS = { escape: (s) => s };
globalThis.localStorage = { getItem: () => JSON.stringify(['doom', KEYS[0]]), setItem: (_, v) => x.stored.push(v), removeItem() {} };
Object.defineProperty(globalThis, 'navigator', { configurable: true, value: { clipboard: { writeText: async (s) => { x.copied.push(s); } } } });
for (const k of ['log', 'info', 'warn', 'error', 'debug']) { const was = console[k]; console[k] = (...a) => { x.logged.push(a.map(String).join(' ')); was(...a); }; }

const wait = () => new Promise((r) => setTimeout(r, 15));
const { mountSearch } = await import(UI + 'views/search.js');
const root = document.createElement('div');
app.append(root);
const screen = mountSearch(root);
const rows = () => root.querySelectorAll('.s-set');
async function type(text) {
  for (const k of ['asked', 'stored', 'said', 'menus', 'toasts', 'copied']) x[k].length = 0;
  x.state.overlay = 'search';
  const field = root.querySelector('.s-input');
  field.value = text;
  field.on.input.forEach((f) => f({}));
  await wait();
}
const holds = (list, key) => { const all = JSON.stringify(list).toUpperCase(); return key.split('-').some((part) => all.includes(part.toUpperCase())); };

test('a key makes one line, and no request, history, announcement or log line', async () => {
  for (const key of KEYS) {
    await type(key);
    assert.equal(rows().length, 1, key);
    assert.equal(x.asked.length, 0, 'nothing is asked of the shop');
    rows()[0].click();
    assert.equal(x.menus.length, 1);
    const [list, opts] = x.menus[0];
    assert.ok(!holds([list.map((i) => i.label), opts], key));
    await list[0].run();
    assert.deepEqual(x.copied, [key.toUpperCase()]);
    assert.deepEqual(x.asked, [['redeemOpen', list[0].label]], 'the store and nothing else');
    assert.equal(x.stored.length, 0, 'not remembered');
    assert.ok(!holds([x.said, x.toasts, x.logged], key));
    assert.ok(!holds(rows().map((r) => [r.textContent, r.dataset, r.attrs]), key));
  }
});

test('below what was found, and not for a child', async () => {
  await type('doom');
  assert.deepEqual([rows().length, x.asked.map((a) => a[0])], [0, ['shopSearch']], 'an ordinary search asks the shop');
  await type('sound');
  assert.ok(rows().length >= 1);
  x.child = true;
  await type(KEYS[0]);
  assert.deepEqual([rows().length, x.asked.length, x.stored.length], [0, 0, 0]);
  x.child = false;
  // an old entry of the history that looks like a key is not offered again
  await type('');
  assert.deepEqual(root.querySelectorAll('.s-q').map((q) => q.dataset.q), ['doom']);
});

test('what the store only guesses is said to be a guess, and the word stays as typed', async () => {
  const head = () => root.querySelectorAll('.s-head').at(-1).textContent;
  x.shop = [{ key: 'steam:1', title: 'Cyberpunk 2077', guess: true }];
  await type('cyberpnk');
  assert.deepEqual([head(), root.querySelector('.s-input').value, x.said.at(-1)], ['search.guess', 'cyberpnk', 'search.guess: Cyberpunk 2077']);
  x.shop = [{ key: 'steam:1', title: 'Cyberpunk 2077' }];
  await type('cyberpunk');
  assert.equal(head(), 'search.inStore');
  x.shop = [];
});

test('the shape only sorts the stores', async () => {
  const { storesFor } = await import(UI + 'redeem.js');
  assert.equal(storesFor('AB1CD-EF2GH-IJ3KL')[0], 'steam');
  for (const k of KEYS) assert.ok(storesFor(k).length >= 8 && new Set(storesFor(k)).size === storesFor(k).length);
  assert.ok(!storesFor(KEYS[0]).includes('ubisoft'), 'takes keys only in its program');
  x.launchers.ubisoft = { installed: true };
  assert.ok(storesFor(KEYS[0]).includes('ubisoft'));
});
