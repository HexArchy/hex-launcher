// What a row of Downloads says, where a game can go, and what stopping a download asks. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { app } from './helpers/dom.mjs';

const { setInterval: every } = globalThis;
globalThis.setInterval = (...a) => every(...a).unref();
const ui = '../../crates/hex-app/ui/js/';
const { state } = await import(ui + 'state.js');
const { api } = await import(ui + 'ipc.js');
const { setLang } = await import(ui + 'i18n.js');
const { setClock } = await import(ui + 'util.js');
const { describe, progressText, targetRows, downloadMenu, retryAction, failedInstall, moveOf, shortState, openDownloads, topDownloads, updatable, updateAll } = await import(ui + 'downloads.js');
const { menuCommand } = await import(ui + 'parts/menu.js');
Object.getPrototypeOf(app).animate = () => ({});
const layer = Object.assign(document.createElement('div'), { after() {} });
document.getElementById = (id) => (id === 'menu' ? layer : null);
setLang('ru');

const GB = 1024 ** 3;
const row = (x) => ({ id: 'steam:1', source: 'steam', title: 'X', kind: 'install', state: 'downloading', bytesDone: null, bytesTotal: null, etaSecs: null, actions: [], ...x });
const plain = (s) => s.replace(/\s+/g, ' ');
const shown = () => ({ title: layer.querySelector('.menu-title')?.textContent, note: layer.querySelector('.menu-note')?.textContent, items: layer.querySelectorAll('.menu-item').map((x) => x.textContent) });

test('state and size in the line, the time or the part at the right', () => {
  const d = row({ bytesDone: 31.4 * GB, bytesTotal: 105 * GB, estimated: true, etaSecs: 3060, speedBps: 2e7, drive: 'D:' });
  assert.equal(plain(describe(d)), 'Скачивается · ≈ 31 из 105 ГБ');
  assert.equal(progressText(d), 'Ещё 51 мин');
  assert.equal(progressText({ ...d, etaSecs: null }), '29%');
  assert.equal(progressText({ ...d, etaSecs: null, bytesTotal: null }), '');
  assert.equal(plain(describe(row({ bytesDone: 210 * 1024 ** 2, bytesTotal: 1.5 * GB }))), 'Скачивается · 210 МБ из 1,5 ГБ', 'two units are both said');
});

test('an update and a move are called so', () => {
  assert.equal(plain(describe(row({ kind: 'update', state: 'downloading', bytesDone: 2.1 * GB, bytesTotal: 6 * GB }))), 'Обновление скачивается · 2,1 из 6,0 ГБ');
  assert.equal(plain(describe(row({ kind: 'update', state: 'paused', bytesDone: 2.1 * GB, bytesTotal: 6 * GB }))), 'Обновление на паузе · 2,1 из 6,0 ГБ');
  assert.equal(describe(row({ kind: 'update', state: 'queued', wait: 'storeQueue', source: 'riot' })), 'Обновление начнёт Riot Client');
  assert.equal(describe(row({ kind: 'move', state: 'queued', wait: 'gameRunning' })), 'Перенос начнётся, когда вы закроете игру');
  assert.equal(describe(row({ state: 'queued', wait: 'gameRunning', waitFor: 'Живые обои' })), 'Начнётся, когда вы закроете «Живые обои»');
  for (const kind of ['install', 'update', 'move']) for (const wait of [null, 'gameRunning', 'otherDownload', 'closeClient', 'storeQueue', 'closingClient', 'yourAnswer', 'noConnection']) assert.doesNotMatch(describe(row({ kind, state: 'queued', wait })), /dl\.|[{}]/);
});

test('a failed row names what failed, once, and the drive', () => {
  const bad = (x) => plain(describe(row({ state: 'failed', ...x })));
  assert.equal(bad({ kind: 'move', issue: 'noSpace', drive: 'D:' }), 'Перенос не удался: на D: не хватает места');
  assert.equal(bad({ issue: 'noSpace', drive: '/' }), 'Установка не удалась. Не хватает места на диске');
  assert.equal(bad({ issue: 'signIn' }), 'Установка не удалась. Войдите в Steam снова');
  assert.equal(bad({ kind: 'move', issue: 'moveFailed' }), 'Перенос не удался. Игра осталась на прежнем месте');
  assert.equal(bad({ kind: 'update', issue: 'upToDate' }), 'Новой версии нет');
});

test('a lost connection is a wait and no work for the top bar; a real failure says what is wrong', () => {
  const d = row({ kind: 'update', state: 'queued', wait: 'noConnection', external: true });
  for (const kind of ['install', 'update', 'move']) assert.equal(describe({ ...d, kind }), 'Нет связи. Steam продолжит сам');
  state.downloads = { active: [d, { ...d, id: 'steam:2', wait: 'gameRunning' }, { ...d, id: 'steam:3', wait: 'storeQueue' }], recent: [] };
  assert.equal(topDownloads().n, 0);
  state.downloads = { active: [{ ...d, external: false }], recent: [] };
  assert.equal(topDownloads().n, 1, 'one asked for in Hex');
  state.downloads = { active: [], recent: [] };
  const bad = (issue) => row({ kind: 'update', state: 'failed', issue });
  assert.equal(describe(bad('diskError')), 'Обновление не удалось. Steam не может записать или прочитать файлы на диске');
  for (const issue of ['fileLocked', 'noAccess', 'diskError']) assert.equal(retryAction(bad(issue)).label, 'Повторить');
  assert.match(retryAction(bad('notAvailable')).label, /Steam/);
});

test('an update Steam has put off says when, in the clock of the user', () => {
  const real = Date.now, noon = new Date(2026, 11, 23, 12).getTime(), RealDate = Date;
  globalThis.Date = class extends RealDate { constructor(...a) { super(...(a.length ? a : [noon])); } static now() { return noon; } };
  try {
    const at = (day, h, m) => describe(row({ kind: 'update', state: 'queued', wait: 'storeQueue', dueAt: new RealDate(2026, 11, day, h, m).getTime() / 1000 }));
    setClock('h23');
    assert.equal(at(23, 21, 30), 'Steam обновит сегодня в 21:30');
    assert.equal(at(24, 4, 5), 'Steam обновит завтра в 04:05');
    assert.equal(at(27, 4, 5), 'Steam обновит 27 декабря в 04:05');
    setClock('h12'); setLang('en');
    assert.equal(plain(at(23, 21, 30)), 'Steam updates it today at 9:30 PM');
    assert.equal(plain(at(27, 4, 5)), 'Steam updates it on December 27 at 4:05 AM');
    setLang('ru');
    assert.equal(at(23, 11, 0), 'Обновление начнёт Steam', 'the time has passed');
    assert.equal(describe(row({ kind: 'install', state: 'queued', wait: 'storeQueue', dueAt: noon / 1000 + 9999 })), 'Steam начнёт сам');
  } finally { setClock(''); globalThis.Date = RealDate; assert.equal(Date.now, real); }
});

test('no space: Enter makes room, the same again is in the menu', () => {
  const a = retryAction(row({ state: 'failed', kind: 'move', issue: 'noSpace', drive: 'D:' }));
  assert.ok(a.page, 'an arrow: it opens a page');
  assert.equal(a.label, 'Освободить место');
  a.more(null);
  assert.deepEqual(shown().items, ['Повторить']);
  assert.equal(retryAction(row({ state: 'failed', issue: 'folderTaken' })).more, undefined, 'nothing else than Enter does');
});

test('a place is a drive; its folder only between two on one drive', () => {
  const at = (path, drive, free = 41, fits = true) => ({ path, drive, freeBytes: free * GB, fits });
  const names = (list) => targetRows(list, () => {}).map((r) => plain(r.label));
  assert.deepEqual(names([at('C:\\Steam', 'C:'), at('E:\\SteamLibrary', 'E:')]), ['Диск C:', 'Диск E:']);
  assert.deepEqual(names([at('D:\\Steam', 'D:'), at('D:\\Old\\Games\\', 'D:')]), ['Диск D: · Steam', 'Диск D: · Games']);
  assert.deepEqual(names([at('D:\\A\\Steam', 'D:'), at('D:\\B\\Steam', 'D:')]), ['Диск D: · D:\\A\\Steam', 'Диск D: · D:\\B\\Steam']);
  assert.deepEqual(names([at('/home/deck/Games', ''), at('/', '/')]), ['/home/deck/Games', 'Системный диск']);
});

test('a drive that is too small says so and leads to its games instead of the queue', () => {
  const went = [];
  const [small, big, unknown] = targetRows([{ path: 'C:\\S', drive: 'C:', freeBytes: 41 * GB, fits: false }, { path: 'E:\\S', drive: 'E:', freeBytes: 812 * GB, fits: true }, { path: 'F:\\S', drive: 'F:', freeBytes: null, fits: null }], (x) => went.push(x.path), (d) => went.push('room ' + d));
  assert.deepEqual([small.desc, big.desc, unknown.desc], ['Мало места: свободно 41 ГБ', 'Свободно 812 ГБ', '']);
  small.run(); big.run(); unknown.run();
  assert.deepEqual(went, ['room C:', 'E:\\S', 'F:\\S']);
});

test('stopping what is half there is asked, stopping what has not begun stands behind "Cancel"', async () => {
  const sent = [];
  api.downloadsRequest = async (id, action) => { sent.push(action); return 'quiet'; };
  const d = row({ id: 'itch:1', source: 'itch', bytesDone: 210 * 1024 ** 2, bytesTotal: GB, speedBps: 8 * 1024 ** 2, drive: 'D:', actions: [{ action: 'cancel', route: 'quiet' }] });
  downloadMenu(d, null);
  assert.equal(shown().title, 'X');
  assert.equal(plain(shown().note), '8 МБ/с · D:');
  menuCommand('accept');
  assert.deepEqual(shown(), { title: 'Удалить скачанное (210 МБ)?', note: undefined, items: ['Отмена', 'Прекратить загрузку'] });
  menuCommand('accept');
  assert.deepEqual(sent, [], 'the first answer is No');
  downloadMenu(d, null); menuCommand('accept'); menuCommand('down'); menuCommand('accept');
  assert.deepEqual(sent, ['cancel']);
  const waits = { ...d, state: 'queued', bytesDone: null };
  downloadMenu(waits, null);
  assert.deepEqual(shown().items, ['Отмена', 'Прекратить загрузку']);
  menuCommand('accept');
  assert.deepEqual(sent, ['cancel'], 'two quick presses end nothing');
  downloadMenu(waits, null); menuCommand('down'); menuCommand('accept');
  assert.deepEqual(sent, ['cancel', 'cancel']);
  downloadMenu({ ...waits, actions: [{ action: 'cancel', route: 'clientWindow' }] }, null);
  assert.equal(shown().items.length, 1, "the store's own window asks for itself");
});

test('update all takes only what a store keeps waiting and Hex can start, and says which program closes', async () => {
  const act = (route, action = 'update') => [{ action, route }];
  const d = row({ kind: 'update', state: 'queued', wait: 'storeQueue', external: true, actions: act('clientRestart') });
  const no = [{ external: false }, { store: 'Shop' }, { own: {} }, { wait: 'noConnection' }, { wait: 'gameRunning' }, { kind: 'install' }, { state: 'paused' }, { actions: act('clientWindow') }, { actions: act('quiet', 'cancel') }];
  assert.equal(updatable([d, ...no.map((x) => ({ ...d, ...x }))]).length, 1);
  const riot = { ...d, id: 'riot:a', source: 'riot', actions: act('quiet') }, sent = [];
  api.downloadsUpdateAll = async (ids) => { sent.push(ids); return { queued: ids.length, failed: 0 }; };
  updateAll([d, { ...d, id: 'steam:2' }, riot], null);
  assert.deepEqual(shown(), { title: 'Обновить все (3)?', note: 'Steam закроется на несколько секунд', items: ['Отмена', 'Обновить все (3)'] });
  menuCommand('accept');
  assert.equal(sent.length, 0, 'the first answer is No');
  updateAll([d, { ...d, id: 'steam:2' }, riot], null); menuCommand('down'); menuCommand('accept');
  updateAll([riot, { ...riot, id: 'riot:b' }], null);
  assert.deepEqual(sent, [['steam:1', 'steam:2', 'riot:a'], ['riot:a', 'riot:b']], 'nothing closes: no question');
});

test('the game knows its failed install and its running move', () => {
  const g = { id: 'steam:1', source: 'steam', installed: false };
  state.downloads = { active: [row({ id: 'steam:2', kind: 'move', bytesDone: 4 * GB, bytesTotal: 10 * GB })], recent: [row({ state: 'failed', issue: 'noSpace' })] };
  assert.equal(failedInstall(g).issue, 'noSpace');
  assert.equal(failedInstall({ ...g, installed: true }), null);
  assert.equal(shortState(moveOf('steam:2')), '40%');
  assert.equal(moveOf('steam:1'), null);
  state.downloads = { active: [row({ state: 'queued' })], recent: state.downloads.recent };
  assert.equal(failedInstall(g), null, 'it is tried again');
  state.downloads = { active: [], recent: [] };
});

test('Downloads goes back to the screen that opened it', () => {
  state.overlay = 'storage'; openDownloads('steam:1', { id: 'steam:1' });
  assert.deepEqual(state.downloadsFrom, { overlay: 'storage', at: { id: 'steam:1' } });
  state.overlay = null; openDownloads();
  assert.equal(state.downloadsFrom, null);
});

test('from the empty page to the library and Back to it', async () => {
  const { set, backToOverlay } = await import(ui + 'state.js');
  const { mountDownloads } = await import(ui + 'views/downloads.js');
  const root = document.createElement('div'), page = mountDownloads(root);
  Object.assign(state, { downloads: { active: [], recent: [] }, addonDownloads: [], prompts: [], dlRead: 'ok', screen: 'home', overlay: null });
  set({ overlay: 'downloads' });
  await null;
  page.command('accept');
  assert.deepEqual([state.screen, state.overlay], ['library', null]);
  assert.ok(backToOverlay());
  assert.deepEqual([state.screen, state.overlay], ['home', 'downloads']);
  set({ overlay: null });
});
