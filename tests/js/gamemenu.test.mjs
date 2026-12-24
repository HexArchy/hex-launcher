// The "..." menu of a game while it runs, and menus that come out of menus. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

const { setInterval: every } = globalThis;
globalThis.setInterval = (...a) => every(...a).unref();
const ui = '../../crates/hex-app/ui/js/';
const { state } = await import(ui + 'state.js');
const { setLang } = await import(ui + 'i18n.js');
const { gameMenuItems, openMenu, openSub, menuCommand, isMenuOpen, isSubMenu, closeMenu } = await import(ui + 'parts/menu.js');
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

const shown = () => layer.querySelectorAll('.menu-item').map((x) => x.textContent), marked = () => layer.querySelectorAll('.menu-item').find((x) => x.classList.contains('on'))?.textContent;

test('Back in a second menu leads to the first one, on the row that opened it', () => {
  const done = [];
  const third = () => openSub([{ label: 'yes', run: () => done.push('yes') }], 'third?');
  const second = () => openSub([{ label: 'x', run() {} }, { label: 'deeper', run: third }], 'second');
  const first = () => openMenu(null, [{ label: 'a', run() {} }, { label: 'b', run() {} }, { label: 'more', run: second }]);
  first();
  assert.equal(isSubMenu(), false);
  menuCommand('up'); menuCommand('accept'); menuCommand('down'); menuCommand('accept');
  assert.deepEqual([shown(), isSubMenu()], [['yes'], true]);
  menuCommand('back');
  assert.deepEqual([shown(), marked(), isSubMenu()], [['x', 'deeper'], 'deeper', true]);
  menuCommand('accept'); menuCommand('back');   // there and back once more
  menuCommand('back');
  assert.deepEqual([shown(), marked(), isSubMenu()], [['a', 'b', 'more'], 'more', false]);
  menuCommand('back');
  assert.equal(isMenuOpen(), false);
  // the menu key and an answer close everything
  first(); menuCommand('up'); menuCommand('accept'); menuCommand('menu');
  assert.equal(isMenuOpen(), false);
  first(); menuCommand('up'); menuCommand('accept'); menuCommand('down'); menuCommand('accept'); menuCommand('accept');
  assert.deepEqual([done, isMenuOpen()], [['yes'], false]);
});

test('a question that waits for its answer is nothing to go back to, nor is a menu that opened later', async () => {
  const said = [];
  openMenu(null, [{ label: 'go on', run: () => openSub([{ label: 'x', run() {} }], 'next') }], { title: 'sure?', onclose: () => said.push('closed') });
  menuCommand('accept');
  assert.deepEqual([said, isSubMenu()], [['closed'], false]);
  menuCommand('back');
  assert.equal(isMenuOpen(), false);
  openMenu(null, [{ label: 'ask first', run: async () => { await null; openSub([{ label: 'x', run() {} }], 'late'); } }]);
  menuCommand('accept');
  await null; await null;
  assert.deepEqual([isMenuOpen(), isSubMenu()], [true, false]);
  closeMenu();
});

test('the question about a collection leads back to the list of collections', () => {
  openMenu(null, gameMenuItems(one, { page() {} }));
  const press = (s) => layer.querySelectorAll('.menu-item').find((x) => x.textContent.includes(s)).click();
  press('collections'); press('Delete'); press('Evening');
  assert.equal(marked(), 'Cancel');
  menuCommand('back');
  assert.deepEqual(shown(), ['Evening']);
  closeMenu();
});
