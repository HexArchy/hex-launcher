// Hidden games are in their tab only, and whoever had them in the lists is told so once. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

const { setInterval: every } = globalThis;
globalThis.setInterval = (...a) => every(...a).unref();
const ui = '../../crates/hex-app/ui/';
const { api } = await import(ui + 'js/ipc.js');
const { state, libraryGames } = await import(ui + 'js/state.js');
const { tellHiddenMoved } = await import(ui + 'js/system.js');
const { t } = await import(ui + 'js/i18n.js');

const bar = document.createElement('div');
document.getElementById = (id) => (id === 'toast' ? bar : null);
document.visibilityState = 'visible';
const games = [{ id: 'steam:1', source: 'steam', title: 'A', installed: true }, { id: 'steam:2', source: 'steam', title: 'B', installed: true, hidden: true }];

test('the old switch shows them in no list any more, the tab still has them', () => {
  Object.assign(state, { games, segment: 'installed', settings: { ...state.settings, showHidden: true } });
  assert.deepEqual(libraryGames().map((g) => g.id), ['steam:1']);
  state.segment = 'hidden';
  assert.deepEqual(libraryGames().map((g) => g.id), ['steam:2']);
});

test('one message, once', async () => {
  state.settings = { ...await api.getSettings(), showHidden: true };
  await tellHiddenMoved();
  assert.equal(bar.textContent, t('lib.hiddenMoved'));
  assert.equal((await api.getSettings()).showHidden, false);
  bar.textContent = '';
  await tellHiddenMoved();
  assert.equal(bar.textContent, '');
});

test('nothing hidden, or a child: silence', async () => {
  state.settings = { ...state.settings, showHidden: true };
  state.games = games.slice(0, 1);
  await tellHiddenMoved();
  Object.assign(state, { games, family: { child: true } });
  await tellHiddenMoved();
  assert.equal(bar.textContent, '');
});
