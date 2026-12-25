// Back on a page of Settings goes to where the page was opened from: exactly one step. The real page on the mocks. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { app } from './helpers/dom.mjs';

const { setInterval: every } = globalThis;
globalThis.setInterval = (...a) => every(...a).unref();
const ui = '../../crates/hex-app/ui/';
location.hash = '#settings';
const { api } = await import(ui + 'js/ipc.js');
const { state, set, settingsFrom, returnTo } = await import(ui + 'js/state.js');
const { t } = await import(ui + 'js/i18n.js');
const { mountSettings } = await import(ui + 'js/views/settings.js');

const wait = (ms) => new Promise((r) => setTimeout(r, ms));
Object.getPrototypeOf(app).animate = () => ({});
Object.assign(state, { settings: await api.getSettings(), platform: await api.platformCapabilities(), env: await api.getEnvironment(), shopSettings: await api.shopGetSettings() });
const root = document.createElement('div');
app.append(root);
const view = mountSettings(root);
const keys = () => root.querySelectorAll('.st-row').map((r) => r.dataset.key);
const isMenu = () => state.overlay === 'settings' && keys().includes('nav-storage');
const back = async () => { view.command('back'); await wait(20); };
const from = async (overlay, page) => { set({ overlay }); await wait(5); settingsFrom(page); await wait(120); };

test('the bell: Back leaves to the screen below, not to the menu', async () => {
  await from(null, 'notifications');
  assert.equal(root.querySelector('.st-title').textContent, t('set.cat.notifications'));
  await back();
  assert.equal(state.overlay, null);
});

test('a page opened from a panel goes back to the panel', async () => {
  for (const [overlay, page] of [['friends', 'friends'], ['friends', 'accounts'], ['trophies', 'accounts']]) {
    await from(overlay, page);
    assert.equal(state.overlay, 'settings');
    assert.ok(!keys().includes('open'), 'no second way to the panel this page came from');
    await back();
    assert.equal(state.overlay, overlay, page);
  }
});

test('deeper pages first go up to the page that was opened', async () => {
  await from(null, 'devices');
  root.querySelectorAll('.st-row').find((r) => r.dataset.key === 'nav-sync').click();
  await wait(60);
  await back();
  assert.ok(keys().includes('nav-signins'));
  await back();
  assert.equal(state.overlay, null);
});

test('a page below a page says whose it is, the others do not', async () => {
  const over = () => { const el = root.querySelector('.st-over'); return el.hidden ? '' : el.textContent; };
  const open = async (page) => { set({ overlay: null }); await wait(5); set({ overlay: 'settings', settingsPage: page }); await wait(120); return over(); };
  for (const p of ['sync', 'phone', 'signins']) assert.equal(await open(p), t('set.cat.devices'), p);
  assert.equal(await open('mcp'), t('set.cat.addons'));
  assert.equal(await open('mcplog'), t('set.cat.mcp'));
  assert.equal(await open('data'), t('set.cat.system'));
  for (const p of ['screen', 'devices', 'addons']) assert.equal(await open(p), '', p);
});

test('the same page opened from the menu goes back to the menu, also after the bell', async () => {
  await from(null, 'notifications');
  await back();
  set({ overlay: 'settings', settingsPage: 'notifications' }); await wait(120);
  await back();
  assert.ok(isMenu());
});

test('Start over a screen: the menu, and Back or Start again is that screen as it was left', async () => {
  const at = { keep: true, line: 'x' };
  for (const [way, leave] of [['back', 'back'], ['start', 'settings']]) {
    set({ overlay: 'manage' }); await wait(5);
    settingsFrom('menu', null, at); await wait(120);
    assert.ok(isMenu(), way);
    let got = null;
    const stop = (await import(ui + 'js/state.js')).subscribe((k) => { if (k.has('overlay') && state.overlay === 'manage') got = state.overlayAt; });
    view.command(leave); await wait(20);
    stop();
    assert.equal(state.overlay, 'manage', way);
    assert.equal(got, at);
    assert.equal(state.overlayAt, null, 'nothing is left for the next screen');
  }
});

test('Start over a screen: from the other tab Back leads there too, and two screens never lead to each other for ever', async () => {
  set({ overlay: 'downloads' }); await wait(5);
  settingsFrom('menu', null, {}); await wait(120);
  view.command('nextTab'); await wait(20);
  await back();
  assert.equal(state.overlay, 'downloads');
  // its own Back leads to the settings: from there Back does not lead to it again
  set({ overlay: 'settings', overlayAt: { page: 'menu', key: null } }); await wait(120);
  await back();
  assert.equal(state.overlay, null);
});

test('Start over a screen, then a tile of the menu: Back is the menu, and Back again the screen Start was pressed on', async () => {
  const at = { keep: true, line: 'saves' }, tile = async (o) => { set({ overlay: o }); await wait(5); }, home = async () => { set({ overlay: 'settings', settingsPage: 'menu' }); await wait(120); };
  const start = async (o, x) => { settingsFrom('menu', null, x); await wait(120); assert.ok(isMenu(), o); };
  set({ overlay: null }); await wait(5);
  await tile('manage'); await start('manage', at);
  await tile('downloads'); await home();   // a tile's screen leaves by itself, with no word about where from
  await tile('stats'); await home();
  let got = null;
  const stop = (await import(ui + 'js/state.js')).subscribe((k) => { if (k.has('overlay') && state.overlay === 'manage') got = state.overlayAt; });
  await back();
  stop();
  assert.equal(state.overlay, 'manage');
  assert.equal(got, at, 'on its row');

  // Start once more on the screen of the tile: one step after the other, back to the first
  await start('manage', at);
  await tile('downloads'); await start('downloads', {});
  await back(); assert.equal(state.overlay, 'downloads');
  await home(); assert.ok(isMenu());
  await back(); assert.equal(state.overlay, 'manage');

  // the screen Start was pressed on is the one of the tile: they do not lead to each other for ever
  set({ overlay: null }); await wait(5);
  await tile('downloads'); await start('downloads', {});
  await tile('downloads'); await home();
  await back(); assert.equal(state.overlay, null);

  // nothing of it is left for a Start on Home
  await tile('manage'); await start('manage', at);
  set({ overlay: null }); await wait(5);
  await home(); await back();
  assert.equal(state.overlay, null);
});

test('the bell, a note, the place it leads to: Back is the note, and Back again leaves to where the bell was', async () => {
  set({ overlay: null, screen: 'home' });
  await from(null, 'notifications');
  await wait(100);
  root.querySelectorAll('.st-row').find((r) => r.dataset.key === 'note-3').click();
  await wait(60);
  assert.equal(state.overlay, null, 'the store');
  const { backToOverlay } = await import(ui + 'js/state.js');
  assert.ok(backToOverlay());
  await wait(120);
  assert.ok(keys().includes('note-3'));
  await back();
  assert.equal(state.overlay, null, 'not the menu, which was never opened');
});

test('the search over the page of the bell: Back is the note again, and Back once more leaves to where the bell was', async () => {
  await from(null, 'notifications');
  const at = { ...view.here(), keep: true };
  set({ overlay: 'search' }); await wait(5);
  returnTo({ overlay: 'settings', at }); await wait(120);
  assert.equal(root.querySelector('.st-title').textContent, t('set.cat.notifications'));
  await back();
  assert.equal(state.overlay, null);
});

test('the search over a page of Settings: Back is on the same row again, and then goes up as before', async () => {
  set({ overlay: null }); await wait(5);
  set({ overlay: 'settings', settingsPage: 'devices' }); await wait(120);
  view.command('down');
  const row = root.querySelectorAll('.st-row').find((r) => r.names.has('on')).dataset.key, at = { ...view.here(), keep: true };
  assert.deepEqual(at, { page: 'devices', key: row, keep: true });
  set({ overlay: 'search' }); await wait(5);
  returnTo({ overlay: 'settings', at }); await wait(120);
  assert.equal(root.querySelector('.st-title').textContent, t('set.cat.devices'));
  assert.equal(root.querySelectorAll('.st-row').find((r) => r.names.has('on')).dataset.key, row);
  await back();
  assert.ok(keys().includes('nav-devices'));
  await back();
  assert.equal(state.overlay, null);
});
