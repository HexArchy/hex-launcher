// Back on a page of Settings goes to where the page was opened from: exactly one step. The real page on the mocks. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { app } from './helpers/dom.mjs';

const { setInterval: every } = globalThis;
globalThis.setInterval = (...a) => every(...a).unref();
const ui = '../../crates/hex-app/ui/';
location.hash = '#settings';
const { api } = await import(ui + 'js/ipc.js');
const { state, set, settingsFrom } = await import(ui + 'js/state.js');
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
