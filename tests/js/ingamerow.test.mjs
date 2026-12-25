// Hex's own overlay: nothing is asked and nothing is shown without the feature; the row in the menu of a game says what holds.
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

const ui = '../../crates/hex-app/ui/js/';
const { api } = await import(ui + 'ipc.js');
const { set } = await import(ui + 'state.js');
const { ingameItem, ingamePage } = await import(ui + 'parts/ingamerow.js');
const rest = () => new Promise((r) => setTimeout(r, 5));
const asked = [], saved = [];
let answer = { offered: true, choice: null, all: false };
api.overlayInfo = async () => ({ offered: false, game: null });
api.ingameGame = async (id) => { asked.push(id); return answer; };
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
