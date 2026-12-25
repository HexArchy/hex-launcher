// Search: opened from the Store its cards come first, from everywhere else the library does. The real screen on the mocks.
// Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { app } from './helpers/dom.mjs';

const { setInterval: every } = globalThis;
globalThis.setInterval = (...a) => every(...a).unref();
globalThis.MutationObserver = class { observe() {} };
globalThis.CSS = { escape: (s) => s };
const ui = '../../crates/hex-app/ui/js/';
location.hash = '#home/0';
const { api } = await import(ui + 'ipc.js');
const { state, set, setLibrary } = await import(ui + 'state.js');
const { mountSearch } = await import(ui + 'views/search.js');
const { t } = await import(ui + 'i18n.js');
Object.assign(state, { settings: await api.getSettings(), platform: await api.platformCapabilities(), input: 'kbd' });
setLibrary(await api.getLibrary());
const root = document.createElement('div');
app.append(root);
const view = mountSearch(root), wait = (ms) => new Promise((r) => setTimeout(r, ms));
const scroll = root.querySelector('.s-scroll'), place = (cls) => scroll.children.findLastIndex((e) => e.classList.contains(cls));   // the last: this document leaves a moved element behind
Object.assign(scroll, { scrollTop: 0, clientHeight: 700 });
Object.assign(root.querySelector('.s-input'), { focus() {}, blur() {} });
const grid = scroll.querySelector('.lib-grid');
Object.assign(grid, { offsetTop: 0, insertBefore: (el) => grid.append(el) });

async function look(screen) {
  set({ overlay: null, screen }); await wait(5);
  view.open('dead'); await wait(1500);
  view.command('down');
  return { first: view.here().id, order: [place('lib-grid'), place('s-sets'), place('s-sgrid')] };
}

test('the first press down lands on a card of the store there, on a game of the library elsewhere', async () => {
  for (const [screen, inShop] of [['home', false], ['store', true], ['home', false]]) {
    const { first, order: [lib, sets, shop] } = await look(screen);
    assert.equal(!state.games.some((g) => g.id === first), inShop, `${screen}: ${first}`);
    assert.ok(lib < sets && (inShop ? shop < lib : shop > sets), `${screen}: what is seen stands in the same order`);
  }
});

test('a store that did not answer is named instead of the spelling', async () => {
  const ask = api.shopSearch, says = () => root.querySelector('.s-scroll').textContent;
  set({ overlay: null, screen: 'home' }); await wait(5);
  try {
    for (const [answer, hint] of [[() => Promise.reject('network'), 'cat.offline'], [async () => [], 'search.noneChild']]) {
      api.shopSearch = answer;
      set({ overlay: 'search' });
      view.open('zzqqxx'); await wait(500);
      assert.ok(says().includes(t(hint)), hint + ': ' + says());
      set({ overlay: null }); await wait(5);
    }
  } finally { api.shopSearch = ask; }
});
