// Settings: single games for Moonlight, the way to the sync, the log of the assistants. The real pages on the mocks. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { app } from './helpers/dom.mjs';

const { setInterval: every } = globalThis;
globalThis.setInterval = (...a) => every(...a).unref();
const ui = '../../crates/hex-app/ui/';
location.hash = '#settings&vpgames&vpdecline&mcpon&smnone';
const { api } = await import(ui + 'js/ipc.js');
const { state, set, setLibrary } = await import(ui + 'js/state.js');
const { t } = await import(ui + 'js/i18n.js');
const { menuCommand, isMenuOpen, closeMenu } = await import(ui + 'js/parts/menu.js');
const { mountSettings } = await import(ui + 'js/views/settings.js');

const wait = (ms) => new Promise((r) => setTimeout(r, ms));
Object.getPrototypeOf(app).animate = () => ({});
Object.assign(state, { settings: await api.getSettings(), platform: await api.platformCapabilities(), env: await api.getEnvironment(), shopSettings: await api.shopGetSettings() });
const GAMES = [['steam:1245620', 'ELDEN RING'], ['steam:1091500', 'Cyberpunk 2077'], ['steam:7', 'Seven']];
const library = (games) => setLibrary({ launchers: [], games: games.map(([id, title]) => ({ id, title, source: 'steam', installed: true })) });
library(GAMES);
const layer = Object.assign(document.createElement('div'), { after() {} }), byId = document.getElementById;
document.getElementById = (id) => (id === 'menu' ? layer : byId(id));
const root = document.createElement('div');
app.append(root);
const view = mountSettings(root);
const row = (key) => root.querySelectorAll('.st-row').find((r) => r.dataset.key === key);
const title = () => root.querySelector('.st-title').textContent;
const open = async (page) => { set({ overlay: null }); await wait(5); set({ overlay: 'settings', settingsPage: page }); await wait(300); };
const back = async () => { view.command('back'); await wait(60); };

test('ticked games are never dropped without a question', async () => {
  await open('stream');
  row('games').click(); await wait(60);
  await back();
  assert.equal(title(), t('set.cat.stream'), 'nothing was changed: Back leaves at once');
  row('games').click(); await wait(60);
  const one = root.querySelectorAll('.st-row').find((r) => r.dataset.key.startsWith('g-') && r.getAttribute('aria-checked') === 'false').dataset.key;
  row(one).click();
  await back();
  assert.ok(isMenuOpen(), 'it asks');
  closeMenu();
  assert.equal(title(), t('set.cat.streamgames'));
  await back();
  menuCommand('accept'); await wait(900);   // "Save", and the administrator's question is answered with no
  assert.equal(title(), t('set.cat.streamgames'), 'not saved: the page and the choice stay');
  assert.equal(row(one).getAttribute('aria-checked'), 'true');
  await back();
  menuCommand('down'); menuCommand('accept'); await wait(60);
  assert.equal(title(), t('set.cat.stream'), 'left without saving');
  assert.ok(!isMenuOpen(), 'and not asked twice');
});

test('Back asks only about what the player ticked, and "Save" leads out', async () => {
  library(GAMES.slice(1));   // a game of the list is not on this PC any more
  await open('stream');
  row('games').click(); await wait(60);
  await back();
  assert.ok(!isMenuOpen(), 'the player changed nothing');
  assert.equal(title(), t('set.cat.stream'));
  library(GAMES);
  row('games').click(); await wait(60);
  row('g-steam:7').click();
  location.hash = '#settings&vpgames&mcpon&smnone';   // nobody refuses now
  await back();
  menuCommand('accept'); await wait(900);
  assert.equal(title(), t('set.cat.stream'));
  assert.ok(!isMenuOpen(), 'and not asked twice');
  assert.ok(state.streaming.host.games.includes('steam:7'));
});

test('the page that needs the sync leads there, and Back returns', async () => {
  await open('stream');
  row('nav-sync').click(); await wait(100);
  assert.equal(title(), t('set.cat.sync'));
  await back();
  assert.equal(title(), t('set.cat.stream'));
});

test('the log says who asked for what, when and with which result, without the raw arguments', async () => {
  await open('mcplog');
  const said = (i) => [row('e-' + i).querySelector('.st-d').textContent, row('e-' + i).querySelector('.st-v').textContent];
  assert.match(said(0)[0], /Claude Desktop.*ELDEN RING/);
  assert.equal(said(3)[1], t('mcp.o.denied'));
  assert.match(said(4)[0], /hades$/);
  assert.doesNotMatch(root.textContent, /[{}]/);
  assert.ok(row('e-0').names.has('on'), 'the first line has the focus, not "Clear the log"');
});
