// What tools/monkey.mjs found: cards that share one mark, a focus that is nowhere or under something else. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { app } from './helpers/dom.mjs';

const { setInterval: every } = globalThis;
globalThis.setInterval = (...a) => every(...a).unref();
globalThis.MutationObserver ||= class { observe() {} takeRecords() {} };
globalThis.CSS ||= { escape: String };
const root = document.documentElement, sleep = (ms) => new Promise((r) => { setTimeout(r, ms); });
const fire = (e, k) => { for (const f of e.on[k] || []) f({ target: e }); };
Object.assign(Object.getPrototypeOf(app), {
  focus() { if (document.activeElement === this) return; document.activeElement = this; fire(this, 'focus'); },
  blur() { if (document.activeElement === this) document.activeElement = document.body; },
  contains(x) { return x === this || this.children.some((c) => c.contains(x)); }, hasAttribute(k) { return k in this.attrs; }, matches: () => false, setSelectionRange() {}, scrollTo() {}, animate: () => ({ cancel() {} }),
});
document.activeElement = document.body;
document.addEventListener ||= () => {};
location.hash = '#home&screens&nonotes';
const ui = '../../crates/hex-app/ui/js/';
const { state, set } = await import(ui + 'state.js');
const { cardShown, askText, askCommand } = await import(ui + 'parts/ask.js');
const { mountPrompts, isPromptOpen, promptCommand } = await import(ui + 'parts/prompt.js');
const { createViewer } = await import(ui + 'parts/viewer.js');
const { showJoinCard, stepAside, closeJoinCard } = await import(ui + 'parts/joincard.js');
const { mountSearch } = await import(ui + 'views/search.js');
mountPrompts();
const waits = { source: 'steam', kind: 'install', id: 'steam:1', title: 'Hades' };

test('of two cards the one that stays keeps the keys', async () => {
  cardShown('update', true);
  const answer = askText({ title: 'Name' });
  askCommand('back');
  assert.equal(await answer, null);
  assert.ok(root.classList.contains('ask-open'), 'the update is still there');
  cardShown('update', false);
  assert.ok(!root.classList.contains('ask-open'));
});

test('a question of a store waits until the update is answered', async () => {
  set({ card: 'upd-ready' });
  set({ prompts: [waits] });
  await sleep(20);
  assert.equal(isPromptOpen(), false);
  set({ card: null });
  await sleep(900);
  assert.equal(isPromptOpen(), true);
  promptCommand('back');
  assert.equal(isPromptOpen(), false);
  set({ prompts: [] });
});

test('a child is not offered the browser, which its profile refuses', () => {
  const web = (family) => {
    state.family = family;
    const v = createViewer();
    v.open('video', [{ dash: 'https://example.com/a.mpd' }], 0);   // nothing here can play it
    const b = v.el.querySelector('.vweb');
    return !b.hidden;
  };
  const before = state.family;
  assert.equal(web(null), true);
  assert.equal(web({ child: true }), false);
  state.family = before;
});

test('the card about a friend goes out of the way of the ring, and stays where neither corner is free', async () => {
  const tile = document.createElement('button');
  app.append(tile);
  const place = (tileAt) => {
    tile.getBoundingClientRect = () => tileAt;
    const card = app.querySelector('.joincard');
    card.getBoundingClientRect = () => (card.classList.contains('low') ? { left: 1300, right: 1800, top: 700, bottom: 950 } : { left: 1300, right: 1800, top: 350, bottom: 600 });
    return async () => { stepAside(); await sleep(10); return card.classList.contains('low'); };
  };
  const query = document.querySelector;
  document.querySelector = (s) => (s === '.screen.active' ? { querySelector: () => null, querySelectorAll: () => [tile] } : query.call(document, s));
  globalThis.HTMLElement ||= Object;
  tile.matches = () => true;
  Object.assign(state, { input: 'pad', overlay: null });
  showJoinCard({ key: 'k', name: 'Anna', title: 'Hades', gameId: 'steam:1' });
  assert.equal(await place({ left: 100, right: 300, top: 400, bottom: 500 })(), false, 'not in the way');
  assert.equal(await place({ left: 1400, right: 1700, top: 400, bottom: 500 })(), true);
  assert.equal(await place({ left: 1400, right: 1700, top: 750, bottom: 900 })(), false, 'and back');
  assert.equal(await place({ left: 1400, right: 1700, top: 300, bottom: 1000 })(), false, 'as high as the screen');
  closeJoinCard();
  document.querySelector = query;
  tile.remove();
});

test('the field one was typing in has the focus again after a card came over it', async () => {
  const { followSoon } = await import(ui + 'parts/a11y.js');
  const layer = document.createElement('div'), card = document.createElement('div'), field = document.createElement('INPUT'), query = document.querySelector, byId = document.getElementById;
  for (const e of [layer, card, field]) Object.assign(e, { isConnected: true, tabIndex: 0, getClientRects: () => [1] });
  Object.assign(field, { tagName: 'INPUT' });
  layer.append(field); app.append(layer, card);
  let open = false;
  document.querySelector = (s) => (/prompt/.test(s) ? (open ? card : null) : null);
  document.getElementById = (id) => (id === 'search' ? layer : null);
  state.overlay = 'search';
  field.focus();
  const go = async (on) => { open = on; root.classList.toggle('ask-open', on); followSoon(); await sleep(150); };
  await go(true);
  assert.equal(document.activeElement, card);
  await go(false);
  assert.equal(document.activeElement, field);
  document.querySelector = query; document.getElementById = byId; state.overlay = null;
  field.blur(); layer.remove(); card.remove();
});

test('a search that finds nothing keeps the focus in its field', async () => {
  const el = document.createElement('div');
  app.append(el);
  const search = mountSearch(el);
  Object.assign(state, { input: 'kbd', games: [], overlay: null });
  search.open('zzzz');
  await sleep(0);
  const field = el.querySelector('.s-input');
  assert.equal(document.activeElement, field);
  for (const k of ['Tab', 'ArrowDown']) {
    for (const f of field.on.keydown) f({ key: k, preventDefault() {}, stopPropagation() {} });
    assert.equal(document.activeElement, field, k);
  }
  field.blur();
  for (const c of ['right', 'left', 'down', 'up']) { search.command(c); assert.equal(document.activeElement, field, c); field.blur(); }
  document.activeElement = document.body;   // on a result, and the browser takes back what was typed
  for (const f of field.on.input) f({});
  assert.equal(document.activeElement, field, 'undo');
  set({ overlay: null });
});
