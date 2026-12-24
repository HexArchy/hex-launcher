// A start that failed or takes too long: the ways on, and how long a message stays. Run: npm test (node only, no browser).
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
const { launchHelp, stopWaiting } = await import(ui + 'actions.js');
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
  assert.deepEqual(items(), ['Повторить', 'Проверить файлы', 'Открыть Steam', 'Сообщить об ошибке', 'Перестать ждать']);
  closeMenu();
  const own = state.games.find((x) => x.source === 'custom' || x.source === 'riot');   // Hex has no way to check these files
  launchHelp(own.id);
  assert.ok(!items().includes('Проверить файлы'));
  closeMenu();
});

test('waiting is stopped only while the game is starting', () => {
  state.running = { a: 'launching', b: 'running' };
  stopWaiting('a');
  stopWaiting('b');
  assert.deepEqual(state.running, { b: 'running' });
  state.running = {};
});

test('a message stays as long as it takes to read', () => {
  assert.equal(readMs('Готово'), 3000);
  assert.ok(readMs('Не скачалось. Проверьте интернет и попробуйте ещё раз') > 4000);
  assert.equal(readMs('а'.repeat(300)), 7000);
  assert.ok(readMs('下载失败。请检查网络连接，然后重试一次') > 4000, 'few characters, as many words');
});

test('a report that could not be sent keeps the words: in the file, and for the next try', async () => {
  const { reportBug } = await import(ui + 'actions.js');
  const { isAskOpen } = await import(ui + 'parts/ask.js');
  const byId = document.getElementById;
  document.getElementById = (id) => (id === 'app' ? app : byId(id));
  const saved = [], was = { bugReportPreview: api.bugReportPreview, sendBugReport: api.sendBugReport, exportDiagnostics: api.exportDiagnostics };
  let why = 'report not sent: io';
  api.bugReportPreview = async () => ({ version: '1', os: 'x', diagnostics: 'd' });
  api.sendBugReport = async () => { if (why) throw new Error(why); return '20261224-aaaaaa'; };
  api.exportDiagnostics = async (text) => { saved.push(text); };
  const box = () => app.querySelector('.ask'), field = () => box().querySelector('.ask-input');
  const until = async (ok) => { for (let i = 0; i < 200 && !ok(); i++) await new Promise((r) => setTimeout(r, 5)); assert.ok(ok()); };
  const send = async (type) => {
    const all = reportBug();
    await until(() => isAskOpen() && field());
    const before = field().value;
    if (type) field().value = type;
    box().querySelector('.ask-ok').click();
    await until(() => isAskOpen() && !field());
    box().querySelector('.ask-ok').click();
    await all;
    return before;
  };
  assert.equal(await send('the game is black'), '');
  assert.deepEqual(saved, ['the game is black']);
  why = 'too many reports';
  assert.equal(await send(), 'the game is black');
  why = '';
  assert.equal(await send(), 'the game is black');
  const last = reportBug();
  await until(() => isAskOpen() && field());
  assert.equal(field().value, '');   // it went: the next one is a new one
  box().querySelector('.ghost').click();
  await last;
  Object.assign(api, was);
  document.getElementById = byId;
});
