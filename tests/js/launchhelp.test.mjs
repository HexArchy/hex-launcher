// A start that failed: four ways on at most, and how long a message stays. Run: npm test (node only, no browser).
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
const { launchHelp } = await import(ui + 'actions.js');
const { closeMenu } = await import(ui + 'parts/menu.js');
const { readMs } = await import(ui + 'parts/toast.js');
Object.getPrototypeOf(app).animate = () => ({});
Object.assign(state, { settings: await api.getSettings(), games: (await api.getLibrary()).games });
setLang('ru');

const layer = Object.assign(document.createElement('div'), { after() {} });
document.getElementById = (id) => (id === 'menu' ? layer : null);
const items = () => layer.querySelectorAll('.menu-item').map((x) => x.textContent);

test('again, the launcher, a report, close', () => {
  const g = state.games.find((x) => x.source === 'steam');
  launchHelp(g.id, true, 'timed out');
  assert.deepEqual(items(), ['Повторить', 'Открыть Steam', 'Сообщить об ошибке', 'Закрыть']);
  closeMenu();
  launchHelp(g.id);
  assert.deepEqual(items(), ['Открыть Steam', 'Сообщить об ошибке', 'Перестать ждать', 'Закрыть']);
});

test('a message stays as long as it takes to read', () => {
  assert.equal(readMs('Готово'), 3000);
  assert.ok(readMs('Не скачалось. Проверьте интернет и попробуйте ещё раз') > 4000);
  assert.equal(readMs('а'.repeat(300)), 7000);
  assert.ok(readMs('下载失败。请检查网络连接，然后重试一次') > 4000, 'few characters, as many words');
});
