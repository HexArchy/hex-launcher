// The "..." menu of a game while it runs, and menus that come out of menus. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

const { setInterval: every } = globalThis;
globalThis.setInterval = (...a) => every(...a).unref();
const ui = '../../crates/hex-app/ui/js/';
const { state } = await import(ui + 'state.js');
const { setLang } = await import(ui + 'i18n.js');
const { gameMenuItems } = await import(ui + 'parts/menu.js');
setLang('en');
Object.getPrototypeOf(document.createElement('div')).animate = () => ({});
const layer = Object.assign(document.createElement('div'), { after() {} });
document.getElementById = (id) => (id === 'menu' ? layer : null);
const one = { id: 'epic:1', title: 'One', source: 'epic', installed: true, copies: [], collections: [] };
Object.assign(state, { games: [one], baseGames: [one], collections: ['Evening'] });
const labels = (o) => gameMenuItems(one, o).map((x) => x.label);

test('ending a game stands last and apart, and not at all where the page has a button for it', () => {
  state.running = { [one.id]: 'running' };
  const list = gameMenuItems(one, { page() {} });
  assert.deepEqual([list.at(-1).label, list.at(-1).sep, list[0].label], ['Quit game', true, 'Game page']);
  assert.ok(!labels({ onPage: true }).includes('Quit game'));
  state.running = { [one.id]: 'launching' };
  assert.ok(labels({ page() {} }).includes('Stop waiting'));
  assert.ok(!labels({ onPage: true }).includes('Stop waiting'));
  state.running = {};
  assert.ok(!labels({ page() {} }).includes('Quit game'));
});
