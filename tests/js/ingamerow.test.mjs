// Hex's own overlay: nothing is asked and nothing is shown without the feature; the row in the menu of a game says what holds.
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

const ui = '../../crates/hex-app/ui/js/';
const { api } = await import(ui + 'ipc.js');
const { set } = await import(ui + 'state.js');
const { ingameItem, ingamePage } = await import(ui + 'parts/ingamerow.js');
const { t } = await import(ui + 'i18n.js');
const rest = () => new Promise((r) => setTimeout(r, 5));
const asked = [], saved = [];
let answer = { offered: true, choice: null, all: false };
api.overlayInfo = async () => ({ steam: null, bar: null, steamOpen: false, byHand: [] });
api.ingameGame = async (id) => { asked.push(id); return answer; };
api.discordView = async () => null;
const open = async (id) => { set({ screen: 'page', pageId: id }); await rest(); };

test('without the feature nobody is asked', async () => {
  set({ platform: { features: { ingame: false } } });
  await open('steam:7');
  assert.deepEqual([asked, ingameItem('steam:7')], [[], null]);
  set({ platform: null });   // the question what this PC can do has failed
  await open('steam:6');
  assert.deepEqual([asked, ingameItem('steam:6')], [[], null]);
});

test('with it the row names what holds for this game', async () => {
  set({ platform: { features: { ingame: true } } });
  await open('steam:8');
  const all = ingameItem('steam:8').desc;
  assert.equal(ingameItem('steam:7'), null);
  answer = { offered: true, choice: true, all: false };
  await open('steam:9');
  assert.notEqual(ingameItem('steam:9').desc, all);
  answer = { offered: false, choice: null, all: false };
  await open('riot:1');
  assert.equal(ingameItem('riot:1'), null);
});

test('a protected game says why instead of offering a choice', async () => {
  answer = { offered: true, guarded: true, choice: null, all: true };
  await open('steam:10');
  const bar = document.createElement('div'), real = document.getElementById;
  document.getElementById = (id) => (id === 'toast' ? bar : real.call(document, id));
  const item = ingameItem('steam:10');
  assert.equal(item.desc, 'Недоступно: есть или может быть защита от читов');
  try { item.run(); } finally { document.getElementById = real; }
  assert.match(bar.textContent, /Hex здесь не открывается/);
});

test('the two buttons that open it have the names on the pad in use', async () => {
  api.ingameView = async () => ({ offered: true, on: true, call: 'both', counter: null, corner: 'topLeft' });
  const p = ingamePage(() => null, () => {}), value = (padKind) => { set({ padKind }); return p.rows().find((r) => r.key === 'call').value; };
  await p.load();
  assert.equal(value('xbox'), 'View и Menu вместе');
  assert.equal(value('ps'), 'Create и Options вместе');
  assert.equal(value('switch'), '− и + вместе');
  set({ padKind: 'xbox' });
});

test('the page has four rows, two of them only with numbers', async () => {
  let v = { offered: true, on: false, call: 'both', counter: null, corner: 'topLeft' };
  api.ingameView = async () => v;
  api.ingameSet = async (c) => { saved.push(c); v = { ...v, ...c }; return v; };
  const p = ingamePage(() => null, () => {}), keys = () => p.rows().map((r) => r.key);
  await p.load();
  assert.deepEqual(keys(), ['on']);
  p.rows()[0].run();
  await rest();
  assert.deepEqual(keys(), ['on', 'call']);
  v = { ...v, counter: false };
  await p.load();
  assert.deepEqual(keys(), ['on', 'call', 'counter']);
  saved.length = 0;
  p.rows()[2].run();
  await rest();
  assert.deepEqual([keys(), saved], [['on', 'call', 'counter', 'corner'], [{ counter: true }]]);
});

test('the call of Discord is a row of its own, and its silence leaves the page as it is', async () => {
  api.ingameView = async () => ({ offered: true, on: true, call: 'both', counter: null, corner: 'topLeft', middle: true });
  const p = ingamePage(() => null, () => {}), row = () => p.rows().find((r) => r.key === 'discord');
  api.discordView = async () => { throw 'gone'; };
  const err = console.error; console.error = () => {};
  try { await p.load(); } finally { console.error = err; }
  assert.deepEqual(p.rows().map((r) => r.key), ['on', 'call']);
  const says = async (v) => { api.discordView = async () => v; await p.load(); return row().value; };
  assert.equal(await says({ linked: true, stale: false, app: '1' }), t('ing.dc.yes'));
  assert.equal(await says({ linked: true, stale: true, app: '1' }), t('ing.dc.stale'));
  assert.equal(await says({ linked: false, stale: false, app: '' }), t('ing.dc.no'));
});

test('with an application of its own Hex connects Discord at one press', async () => {
  api.ingameView = async () => ({ offered: true, on: true, call: 'both', counter: null, corner: 'topLeft', middle: true });
  api.discordView = async () => ({ linked: false, stale: false, app: '', shared: true });
  const p = ingamePage(() => null, () => {}), row = () => p.rows().find((r) => r.key === 'discord'), linked = [];
  await p.load();
  api.discordLink = async (app) => { linked.push(app); return { linked: true, stale: false, app: '', shared: true }; };
  row().run();
  assert.equal(row().value, t('ing.dc.wait'), 'Discord is asked at once, without a page to read');
  await rest();
  assert.deepEqual([linked, row().value], [[''], t('ing.dc.yes')]);
});

test('the overlays of others: a switch each, the Game Bar without a question, the rest by name', async () => {
  api.ingameView = async () => ({ offered: true, on: false, call: 'both', counter: null, corner: 'topLeft' });
  api.discordView = async () => null;
  const p = ingamePage(() => null, () => {}), row = (k) => p.rows().find((r) => r.key === k);
  const says = async (v) => { api.overlayInfo = async () => ({ steam: null, bar: null, steamOpen: false, byHand: [], ...v }); await p.load(); return p.rows().map((r) => r.key); };
  assert.deepEqual(await says({}), ['on']);
  assert.deepEqual(await says({ steam: 'on', bar: 'on', byHand: ['Discord', 'AMD Software'] }), ['on', 'bar', 'steam', 'byhand']);
  assert.deepEqual([row('bar').on, row('steam').on, row('steam').desc, row('byhand').desc], [false, false, t('ov.steamHint'), 'Discord, AMD Software']);
  assert.deepEqual(await says({ steam: 'on' }), ['on', 'steam']);
  assert.equal(row('steam').desc, t('ov.steamPlain'), 'no button opens it on a Mac');
  const sent = [];
  api.overlaySet = async (c) => { sent.push(c); return { steam: 'on', bar: c.bar ? 'off' : 'on', steamOpen: false, byHand: [] }; };
  const bar = document.createElement('div'), real = document.getElementById;
  document.getElementById = (id) => (id === 'toast' ? bar : real.call(document, id));
  try {
    await says({ steam: 'off', bar: 'on' });
    row('bar').run(); await rest();
    assert.deepEqual([sent, row('bar').on], [[{ bar: true }], true]);
    await says({ steam: 'off', bar: 'off' });
    row('steam').run(); await rest();
  } finally { document.getElementById = real; }
  assert.deepEqual([sent[1], row('steam').on], [{ steam: false }, false], 'the way back asks nothing while Steam is closed');
});

test('the same as for all games is no choice of its own', async () => {
  answer = { offered: true, choice: null, all: true };
  await open('steam:20');
  assert.equal(ingameItem('steam:20').desc, t('ing.yes'));
});
