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
const { setLang, t } = await import(ui + 'i18n.js');
const { launchHelp, launchPhase, play, quitGame, stopWaiting, bindBackendEvents } = await import(ui + 'actions.js');
const { playLabel } = await import(ui + 'parts/gameblock.js');
const { menuCommand, isMenuOpen, closeMenu } = await import(ui + 'parts/menu.js');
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

test('the title says why nothing started, as far as a player can use it', () => {
  const g = state.games.find((x) => x.source === 'steam'), why = (e) => { launchHelp(g.id, true, e); const s = layer.querySelector('.menu-title').textContent; closeMenu(); return s.split('. ').slice(1).join('. '); };
  assert.equal(why('the drive of this game is not connected'), t('emu.away'));
  assert.equal(why('saves are being restored'), t('launch.why.saves'));
  assert.equal(why('not supported: no launch info for gog:1'), t('launch.why.unknown'));
  assert.equal(why('game not found: Maker.Game_8wekyb3d8bbwe'), t('launch.why.file'));   // an Xbox game that was removed: its launcher is there
  assert.equal(why('something else'), '');
});

test('an Xbox game names a likely cause, with one way out on top and none for a child', async () => {
  const g = state.games.find((x) => x.source === 'xbox' && x.installed), was = api.xboxTrouble, title = () => layer.querySelector('.menu-title').textContent;
  const open = async (answer, ...a) => { api.xboxTrouble = answer; launchHelp(g.id, ...a); assert.equal(isMenuOpen(), false); await until(isMenuOpen); const r = [title(), items()]; closeMenu(); return r; };
  try {
    const [plain, usual] = await open(async () => null, true, 'timed out');
    assert.equal(usual[0], 'Повторить');
    const [why, rows] = await open(async () => 'services', true, 'timed out');
    assert.equal(why, plain + '. Возможно, не хватает компонента Windows «Службы игр»');
    assert.deepEqual(rows, ['Получить «Службы игр»', ...usual]);
    assert.deepEqual(await open(async () => 'gone', true, 'timed out'), [plain + '. ' + t('launch.why.file'), usual]);
    assert.deepEqual(await open(async () => { throw new Error('x'); }, true, 'timed out'), [plain, usual]);
    assert.deepEqual(await open(() => new Promise(() => {}), true, 'timed out'), [plain, usual], 'no answer');
    state.family = { ...state.family, child: true };
    const [forChild, kid] = await open(async () => 'services', true, 'timed out');
    assert.ok(forChild === why && !kid.includes('Получить «Службы игр»'));
  } finally { api.xboxTrouble = was; state.family = { ...state.family, child: false }; closeMenu(); }
  // the reason is known: nobody is asked, and a game that came meanwhile needs no help
  api.xboxTrouble = async () => { throw new Error('not asked'); };
  launchHelp(g.id, true, 'game not found: Contoso.Game_x');
  assert.ok(isMenuOpen() && title().endsWith(t('launch.why.file')));
  closeMenu();
  api.xboxTrouble = async () => { state.running = { [g.id]: 'running' }; return 'services'; };
  launchHelp(g.id, true, 'timed out');
  await rest(30);
  assert.equal(isMenuOpen(), false);
  state.running = {};
  api.xboxTrouble = was;
});

test('waiting is stopped only while the game is starting', () => {
  state.running = { a: 'launching', b: 'running' };
  stopWaiting('a');
  stopWaiting('b');
  assert.deepEqual(state.running, { b: 'running' });
  state.running = {};
});

const rest = (ms) => new Promise((r) => setTimeout(r, ms));
/** Until the condition holds: five seconds at most. */
async function until(ok) { for (let i = 0; i < 500 && !ok(); i++) await rest(10); assert.ok(ok()); }

test('a start that takes long can be given up, and the menu goes when the game comes', async () => {
  const g = state.games.find((x) => x.source === 'riot' && x.installed), was = api.thirdPartyPlay, now = Date.now;
  api.thirdPartyPlay = async () => {};   // "here": a start without the launch screen
  try {
    await play(g.id, 'here');
    assert.equal(launchPhase(g.id), 'start');
    await play(g.id);
    assert.equal(isMenuOpen(), false, 'nothing to say yet');
    Date.now = () => now() + 9000;
    assert.equal(launchPhase(g.id), 'wait');
    await play(g.id);
    assert.deepEqual(items(), ['Открыть Riot Client', 'Повторить', 'Перестать ждать']);
    assert.equal(layer.querySelector('.menu-title').textContent, playLabel(g));
    menuCommand('down'); menuCommand('down'); menuCommand('accept');
    assert.equal(state.running[g.id], undefined);
    Date.now = now;
    await play(g.id, 'here');
    Date.now = () => now() + 9000;
    await play(g.id);
    assert.ok(isMenuOpen());
    bindBackendEvents();
    await rest(50);
    await api.play(g.id);   // the mock: the game is there after a moment
    await until(() => state.running[g.id] === 'running');
    assert.equal(isMenuOpen(), false);
  } finally { Date.now = now; api.thirdPartyPlay = was; closeMenu(); }
});

test('a game that is being closed says so, and a press does not go back into it', async () => {
  const g = state.games.find((x) => x.source === 'steam' && x.installed), was = { quitGame: api.quitGame, gameProcessCount: api.gameProcessCount, gameReturn: api.gameReturn };
  let returned = 0, left = 1;
  Object.assign(api, { quitGame: async () => 1, gameProcessCount: async () => left, gameReturn: async () => { returned++; return true; } });
  Object.assign(state, { running: { [g.id]: 'running' }, gameWindows: { [g.id]: true } });
  assert.equal(playLabel(g), 'Вернуться в игру');
  const end = quitGame(g.id);
  assert.equal(playLabel(g), 'Закрываю...');
  await play(g.id);
  assert.equal(returned, 0);
  left = 0;
  await end;
  assert.equal(playLabel(g), 'Вернуться в игру');
  await play(g.id);
  await until(() => returned === 1);
  Object.assign(api, was);
  Object.assign(state, { running: {}, gameWindows: {} });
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
