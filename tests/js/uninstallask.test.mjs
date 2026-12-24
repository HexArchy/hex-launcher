// One question before a game is uninstalled, whichever screen asks. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { app } from './helpers/dom.mjs';

const { setInterval: every } = globalThis;
globalThis.setInterval = (...a) => every(...a).unref();
const ui = '../../crates/hex-app/ui/js/';
location.hash = '#home&nonotes';
const { api } = await import(ui + 'ipc.js');
const { state } = await import(ui + 'state.js');
const { setLang } = await import(ui + 'i18n.js');
const { askUninstall } = await import(ui + 'parts/uninstallask.js');
const { uninstallGame } = await import(ui + 'actions.js');
Object.getPrototypeOf(app).animate = () => ({});
Object.assign(state, { settings: await api.getSettings(), games: (await api.getLibrary()).games });
setLang('ru');

const layer = Object.assign(document.createElement('div'), { after() {} });
document.getElementById = (id) => (id === 'menu' ? layer : null);
const shown = () => ({ title: ['.menu-title', '.menu-note'].map((c) => layer.querySelector(c).textContent).join(' '), items: layer.querySelectorAll('.menu-item').map((x) => x.textContent) });
const game = state.games.find((g) => g.title === 'ELDEN RING');

test('drive, room and what comes next, the same from both screens', async () => {
  await uninstallGame(game.id, null);
  const a = shown();
  assert.match(a.title, /^Освободится около .* Удалить «ELDEN RING» с диска D:\? /);
  assert.match(a.title, /Steam попросит подтверждение\.$/);
  assert.deepEqual(a.items, ['Отмена', 'Удалить игру'], 'the harmless one is in focus');
  askUninstall(game.id, { how: 'client', run() {}, disk: { title: game.title, source: 'steam', drive: 'D:', bytes: game.sizeBytes, shared: null } });
  assert.deepEqual(shown(), a);
});

test('a shared folder frees nothing, an unknown drive is not named', () => {
  askUninstall(game.id, { how: 'hex', run() {}, disk: { title: 'X', source: 'itch', drive: '', bytes: 5e9, shared: 'Y' } });
  assert.match(shown().title, /^Папка общая с «Y».* Удалить «ELDEN RING»\? Файлы игры не вернуть\.$/);
});

test('a store that removes the game itself is opened, and nothing is promised', () => {
  let went = 0;
  const ask = (how, source) => askUninstall('none:1', { how, run: () => went++, disk: { title: 'X', source, drive: 'D:', bytes: 5e9, shared: null } });
  ask('page', 'gog');
  assert.deepEqual(shown(), { title: 'Удалить «X» в GOG Galaxy? Удаление там: в меню игры', items: ['Отмена', 'Открыть GOG Galaxy'] });
  ask('windows', 'xbox');
  assert.deepEqual(shown(), { title: 'Удалить «X» в параметрах Windows? Там нажмите «Удалить»', items: ['Отмена', 'Открыть параметры Windows'] });
  assert.equal(went, 0);
});
