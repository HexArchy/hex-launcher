// "Manage game": the order of its rows, how many there are, and that the search lands on every one of them. The real page on the mocks.
// Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { app } from './helpers/dom.mjs';

const { setInterval: every } = globalThis;
globalThis.setInterval = (...a) => every(...a).unref();
const ui = '../../crates/hex-app/ui/';
location.hash = '#home/0&manage&hasmods&room';
const { api } = await import(ui + 'js/ipc.js');
const { state, set, setLibrary } = await import(ui + 'js/state.js');
const { mountManage, openManage } = await import(ui + 'js/views/manage.js');
const { ACTIONS } = await import(ui + 'js/searchplaces.js');
const { t } = await import(ui + 'js/i18n.js');
const { closeMenu, isMenuOpen } = await import(ui + 'js/parts/menu.js');

const wait = (ms) => new Promise((r) => setTimeout(r, ms));
Object.getPrototypeOf(app).animate = () => ({});
Object.assign(state, { settings: await api.getSettings(), platform: await api.platformCapabilities(), env: await api.getEnvironment(), steamAcc: await api.steamAccounts() });
setLibrary(await api.getLibrary());
const menu = document.createElement('div');
menu.setAttribute('id', 'menu');
menu.after = () => {};
const root = document.createElement('div');
app.append(menu, root);
mountManage(root);

const rows = () => root.querySelectorAll('.st-row').map((r) => r.dataset.key);
const heads = () => root.querySelectorAll('.st-head').map((r) => r.textContent);
const focused = () => root.querySelectorAll('.st-row').find((r) => r.classList.contains('on'))?.dataset.key;
const item = () => menu.querySelectorAll('.menu-item').find((r) => r.classList.contains('on'))?.textContent;
const open = async (run, ms = 60) => { closeMenu(); set({ overlay: null, manageId: null }); await wait(5); run(); await wait(ms); };
const sources = [...new Set(state.games.map((g) => g.source))].map((s) => state.games.find((g) => g.source === s && g.installed && !g.away) || state.games.find((g) => g.source === s));
const steam = state.games.find((g) => g.source === 'steam' && g.installed && !g.away);

test('the disk, the launch, the library, "More...", and what removes the game last', async () => {
  await open(() => openManage(steam.id));
  const list = rows(), at = (k) => list.indexOf(k);
  assert.equal(list[0], 'saves');
  assert.equal(focused(), 'saves');
  assert.deepEqual(heads(), ['mg.launch', 'cg.sec', 'mg.remove'].map((k) => t(k)));
  assert.ok(at('opts') < at('look') && at('look') < at('more') && at('more') < at('uninstall'));
  assert.equal(at('uninstall'), list.length - 1);
  for (const k of ['verify', 'folder', 'app', 'copies']) assert.equal(at(k), -1, k + ' is behind "More..."');
});

test('at most twelve rows, and a first one that takes nothing away, for a game of every store', async () => {
  for (const g of sources) {
    await open(() => openManage(g.id));
    const list = rows();
    assert.ok(list.length > 0 && list.length <= 12, `${g.id}: ${list.length} rows, ${list}`);
    assert.ok(!['uninstall', 'cremove', 'move', 'more', 'hide'].includes(list[0]), `${g.id}: ${list[0]}`);
    assert.equal(isMenuOpen(), false);
  }
});

test('a game from two stores has its versions among the launch rows, and still at most twelve rows', async () => {
  const two = state.games.find((g) => g.copies && g.source === 'steam' && g.installed);
  state.dlStores = await api.downloadsStores();
  await open(() => openManage(two.id), 400);   // the mods come late
  const list = rows();
  assert.equal(list[list.indexOf('opts') - 1], 'copies');
  assert.ok(list.includes('mods') && list.includes('move') && list.length <= 12, `${list.length} rows, ${list}`);
  assert.ok(!list.includes('acc'), 'the Steam account gave its place');
  await open(() => openManage(two.id, 'acc'), 400);
  assert.ok(isMenuOpen() && item().startsWith(t('sw.row')), item());
});

test('the search lands on the row, or in "More..." on the thing itself, and starts nothing', async () => {
  const names = { verify: 'menu.verify', folder: 'menu.folder', copies: 'cp.join' };
  for (const g of sources.filter((x) => ['steam', 'gog', 'xbox', 'custom', 'emulators'].includes(x.source))) {
    for (const [id, [, run, fits]] of Object.entries(ACTIONS)) {
      if (!['move', 'opts', 'verify', 'open', 'rating', 'note', 'hide', 'account', 'copies', 'uninstall'].includes(id) || !fits(g)) continue;
      await open(() => run(g), 30);
      if (state.overlay !== 'manage') continue;   // to the drives: Hex cannot reach that launcher's own dialog
      const key = { open: 'folder', account: 'acc' }[id] || id, on = focused();
      if (on === 'more') {
        await wait(330);   // the menu waits for the page to stand
        assert.ok(isMenuOpen() && [t(names[key]), t('cp.row')].includes(item()), `${g.id} ${id}: ${item()}`);
      } else assert.ok(on === key || (id === 'opts' && on === 'args'), `${g.id} ${id}: ${on}`);
    }
  }
});
