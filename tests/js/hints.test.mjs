// The hint bar says what a button does with the marked thing, and names no button that does nothing there. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { app } from './helpers/dom.mjs';

const { setInterval: every } = globalThis;
globalThis.setInterval = (...a) => every(...a).unref();

// ---- the selectors of js/parts/hints.js on the small page of the helper: compounds with :is, :not, [attribute], and the space between them
const cut = (s, sep) => { const out = ['']; let deep = 0; for (const c of s) { if ('(['.includes(c)) deep++; if (')]'.includes(c)) deep--; if (c === sep && !deep) out.push(''); else out[out.length - 1] += c; } return out.map((x) => x.trim()).filter(Boolean); };
const one = (n, s) => [...s.matchAll(/([.#]?[\w-]+)|\[([\w-]+)(?:="?([^\]"]*)"?)?\]|:(\w+)(?:\(((?:[^()]|\([^()]*\))*)\))?/g)].every(([, name, attr, value, fn, inner]) => {
  if (name) return name[0] === '.' ? n.names.has(name.slice(1)) : name[0] === '#' ? n.attrs.id === name.slice(1) : n.tag === name;
  if (attr) { const v = attr === 'hidden' ? (n.hidden ? '' : null) : attr.startsWith('data-') ? n.dataset[attr.slice(5)] : n.attrs[attr]; return v != null && (value == null || v === value); }
  return fn === 'is' ? is(n, inner) : fn === 'not' ? !is(n, inner) : fn === 'disabled' ? !!n.disabled : false;
});
const path = (n, parts) => one(n, parts.at(-1)) && (parts.length === 1 || (() => { for (let p = n.parentElement; p; p = p.parentElement) if (path(p, parts.slice(0, -1))) return true; return false; })());
const is = (n, s) => cut(s, ',').some((x) => path(n, cut(x, ' ')));
const Node = Object.getPrototypeOf(app);
const all = (n) => n.children.flatMap((c) => [c, ...all(c)]);
Node.animate = () => ({ finished: Promise.resolve(), cancel() {} });
Node.after = () => {};
Node.cloneNode ??= () => h('div');
Node.matches = function (s) { return is(this, s); };
Node.querySelectorAll = function (s) { return all(this).filter((n) => is(n, s)); };
Node.querySelector = function (s) { return this.querySelectorAll(s)[0] ?? null; };

const ui = '../../crates/hex-app/ui/js/';
const { h } = await import(ui + 'dom.js');
const { state, set } = await import(ui + 'state.js');
const { currentHints } = await import(ui + 'parts/hints.js');
const { openMenu, closeMenu } = await import(ui + 'parts/menu.js');
const { t } = await import(ui + 'i18n.js');

const game = (id, more) => ({ id, title: id, source: 'steam', installed: true, ...more });
state.games = [game('steam:1'), game('steam:2', { installed: false })];
/** The page has this and nothing else; the answer is { button: text key }. */
const bar = (patch, ...els) => { app.replaceChildren(...els); set({ overlay: null, undo: null, input: 'pad', ...patch }); return Object.fromEntries(currentHints()); };
const row = (more = {}, ...kids) => h('div', { class: 'st-row on', dataset: { kind: 'action' }, ...more }, ...kids);

test('A is called by what it does with the marked game, and is missing where nothing can be pressed', () => {
  const page = (cls, id, more) => h('div', { id: 'page', class: 'page' }, h('button', { class: cls, dataset: { id }, ...more }));
  const on = { screen: 'page' };
  assert.equal(bar(on, page('play is-focus', 'steam:1')).accept, 'play.play');
  assert.equal(bar(on, page('play is-focus', 'steam:2')).accept, 'play.install');
  assert.equal(bar({ ...on, running: { 'steam:1': 'running' }, gameWindows: { 'steam:1': true } }, page('play is-focus', 'steam:1')).accept, 'play.back');
  set({ running: {} });
  assert.equal(bar(on, page('more is-focus', '')).accept, 'hint.select');
  assert.equal(bar(on, page('play is-focus', 'steam:1', { 'aria-disabled': 'true' })).accept, undefined);
  assert.equal(bar(on, h('div', { id: 'page', class: 'page det' }, h('div', { class: 'pdet' }, h('div', { class: 'pcard focus', 'data-fact': '1' })))).accept, undefined, 'a card that only tells');
});

test('A list of rows: "Actions" only for a row that has some, no A for a row that is read', () => {
  const list = (r) => bar({ screen: 'home', overlay: 'copies' }, h('div', { id: 'copies' }, r));
  assert.deepEqual(list(row()), { accept: 'hint.select', back: 'hint.back' });
  assert.deepEqual(list(row({}, h('button', { class: 'st-more' }))), { accept: 'hint.select', menu: 'hint.actions', back: 'hint.back' });
  assert.deepEqual(list(row({ dataset: { kind: 'item' } })), { back: 'hint.back' });
});

test('The menu and the settings say where sound and power are, a deeper page keeps its three', () => {
  const at = (hidden) => bar({ overlay: 'settings' }, h('div', { id: 'settings' }, h('div', { class: 'st-tabs', hidden })));
  assert.deepEqual(at(false), { accept: 'hint.select', tabs: 'hint.tabs', system: 'hint.system', back: 'hint.back' });
  assert.deepEqual(at(true), { accept: 'hint.select', back: 'hint.back' });
});

test('The games of a child: "mark" on a game, "select" on the button above and on a page with none', () => {
  const kid = (...kids) => bar({ overlay: 'kidgames' }, h('div', { id: 'kidgames' }, ...kids)).accept;
  const empty = (hidden) => { const e = h('div', { class: 'empty-page' }); e.hidden = hidden; return e; };
  assert.equal(kid(h('button', { class: 'cbtn' }), empty(true)), 'hint.mark');
  assert.equal(kid(h('button', { class: 'cbtn focus' }), empty(true)), 'hint.select');
  assert.equal(kid(h('button', { class: 'cbtn' }), empty(false)), 'hint.select');
});

test('Moving a row: the bar has the arrows and "done", nothing about leaving', () => {
  const at = (cls, marked, ...keys) => bar({ overlay: 'arrange' }, h('div', { id: 'arrange', class: cls }, ...keys.map((key) => h('button', { class: key === marked ? 'st-row on' : 'st-row', dataset: { key } }))));
  const stays = { accept: 'hint.select', back: 'hint.back' }, moves = { ...stays, menu: 'set.h.move' };
  assert.deepEqual(at('', 'hr-b', 'pin-a', 'hr-a', 'hr-b', 'reset'), moves);
  assert.deepEqual(at('', 'pin-a', 'pin-a', 'hr-a', 'hr-b', 'reset'), stays, 'nothing to change places with');
  assert.deepEqual(at('', 'reset', 'pin-a', 'hr-a', 'hr-b', 'reset'), stays);
  assert.deepEqual(at('moving', 'hr-a', 'hr-a', 'hr-b'), { move: 'set.h.move', accept: 'hint.done' });
});

test('"What to play?": a queued game moves sideways only, and X says when there is no other game', () => {
  const at = (cls) => bar({ overlay: 'whatplay' }, h('div', { id: 'whatplay', class: cls }, h('button', { class: 'wp-art focus', dataset: { id: 'steam:1' } })));
  assert.deepEqual(at('next moving'), { sides: 'nx.move', accept: 'hint.done' });
  assert.equal(at('').menu, 'wp.another');
  assert.equal(at('last').menu, 'wp.putOff');
});

test('The search: a controller in the field is told how to get the keyboard back, nothing found has nothing to open', () => {
  const field = h('input', {}), page = (...x) => h('div', { id: 'search' }, field, ...x), at = (input, ...x) => bar({ overlay: 'search', input }, page(...x));
  document.activeElement = field;
  assert.equal(at('pad').accept, 'osk.title');
  assert.equal(at('pad', h('div', { class: 's-none' }, h('div', { class: 'empty' }))).accept, 'osk.title');
  assert.equal(at('kbd').accept, 'hint.open');
  assert.equal(at('kbd', h('div', { class: 's-none' }, h('div', { class: 'empty' }))).accept, undefined);
  document.activeElement = null;
});

test('The store: filters on the whole catalogue, undo while something can be undone', () => {
  const at = (storeTab, undo = null) => bar({ screen: 'store', storeTab, undo }, h('div', { id: 'store' }, h('div', { class: 'sbody' }, h('button', { class: 'scard focus', dataset: { key: 'steam:5' } }))));
  assert.equal(at('catalog').filters, 'hint.filters');
  assert.equal(at('deals').filters, undefined);
  assert.equal(at('deals').undo, undefined);
  assert.equal(at('deals', { run() {} }).undo, 'hint.undo');
  assert.equal(at('deals').accept, 'hint.open');
});

test('Every name of a button is a text', () => {
  for (const k of ['play.play', 'play.install', 'play.back', 'hint.select', 'hint.open', 'hint.done', 'hint.actions', 'hint.undo', 'hint.filters', 'osk.title', 'set.h.move']) assert.notEqual(t(k), k);
});

test('A menu starts on the choice that stands; switches and actions start at the top', () => {
  const menu = h('div', { id: 'menu' });
  app.replaceChildren(menu);
  const at = (list, opts) => { openMenu(null, list, opts); const i = menu.querySelectorAll('.menu-item').findIndex((x) => x.names.has('on')); closeMenu(); return i; };
  const it = (check) => ({ label: 'x', check, run() {} });
  assert.equal(at([it(false), it(false), it(true)]), 2);
  assert.equal(at([it(false), it(false), it(true)], { index: 1 }), 1);
  assert.equal(at([it(true), it(false), it(true)]), 0, 'two ticks are switches');
  assert.equal(at([{ label: 'x', run() {} }, it(true)]), 0, 'one switch among actions');
});

test('On the magnifier the bar names the button that searches from everywhere, five hints at most', () => {
  const root = document.documentElement, find = h('button', { dataset: { find: '1' } }), tab = h('button', {});
  root.classList.add('in-zone');
  for (const patch of [{ screen: 'home' }, { screen: 'library' }, { screen: 'store', storeTab: 'catalog' }]) {
    document.activeElement = find;
    const on = bar({ ...patch, undo: { run() {} } }, h('div', { id: 'topbar' }, find, tab));
    assert.equal(on.search, 'top.search', patch.screen);
    assert.ok(Object.keys(on).length <= 5, patch.screen);
    document.activeElement = tab;
    assert.equal(bar(patch, h('div', { id: 'topbar' }, find, tab)).search, undefined, patch.screen);
  }
  root.classList.remove('in-zone');
  document.activeElement = null;
});

test('Where Tab went on from the marked button, A is called by the button that has the focus', () => {
  const root = document.documentElement, more = h('button', { class: 'more' }), play = h('button', { class: 'play is-focus', dataset: { id: 'steam:1' } });
  const at = () => bar({ screen: 'page', input: 'kbd' }, h('div', { id: 'page', class: 'page' }, play, more));
  document.activeElement = more;
  assert.equal(at().accept, 'play.play');
  root.classList.add('off-mark');
  assert.deepEqual(at(), { accept: 'hint.select', menu: 'hint.actions', back: 'hint.back' });
  root.classList.remove('off-mark');
  document.activeElement = null;
});
