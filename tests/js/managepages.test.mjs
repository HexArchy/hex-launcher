// The pages below "Manage game" on the mocks: where a menu starts, what stands first, what is said while Hex works.
// Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { app } from './helpers/dom.mjs';

const { setInterval: every } = globalThis;
globalThis.setInterval = (...a) => every(...a).unref();
const ui = '../../crates/hex-app/ui/';
location.hash = '#home/0&mods=warn&syncon';
const { api } = await import(ui + 'js/ipc.js');
const { state, set, setLibrary } = await import(ui + 'js/state.js');
const { t } = await import(ui + 'js/i18n.js');
const { closeMenu, menuCommand } = await import(ui + 'js/parts/menu.js');

const wait = (ms) => new Promise((r) => setTimeout(r, ms));
Object.getPrototypeOf(app).animate = () => ({});
Object.assign(state, { settings: await api.getSettings(), platform: await api.platformCapabilities(), env: await api.getEnvironment(), steamAcc: await api.steamAccounts() });
setLibrary(await api.getLibrary());
const menu = document.createElement('div');
menu.setAttribute('id', 'menu');
menu.after = () => {};
app.append(menu);

/** One page of its own; `command` is what a key does there. */
async function page(name, mount) {
  const root = document.createElement('div');
  app.append(root);
  const view = (await import(`${ui}js/views/${name}.js`))[mount](root);
  const row = (key) => root.querySelectorAll('.st-row').find((r) => r.dataset.key === key);
  return {
    root, row, command: view.command,
    keys: () => root.querySelectorAll('.st-row').map((r) => r.dataset.key),
    lines: () => [...root.querySelectorAll('.st-info'), ...root.querySelectorAll('.st-head')].map((r) => r.textContent),
    focused: () => root.querySelectorAll('.st-row').find((r) => r.classList.contains('on'))?.dataset.key,
    text: (key, cls) => { const e = row(key).querySelector(cls); return e.hidden ? '' : e.textContent; },
    open: async (id, ms = 500) => { closeMenu(); set({ overlay: null }); set({ manageId: id, overlay: name }); await wait(ms); },
  };
}
const item = () => menu.querySelectorAll('.menu-item').find((r) => r.classList.contains('on'));
const steam = state.games.find((g) => g.source === 'steam' && g.installed && !g.away);
const saves = await page('saves', 'mountSaves'), manage = await page('manage', 'mountManage');

test('a menu that shows a choice starts on it: a second press changes nothing', async () => {
  await saves.open(steam.id);
  saves.row('keep').click();
  assert.equal(item().getAttribute('aria-checked'), 'true');
  assert.equal(item().textContent.replace('✓', ''), '5');
  await manage.open(state.games.find((g) => g.rating && g.rating < 5 || !g.rating).id, 100);
  manage.row('rating').click();
  assert.equal(item().getAttribute('aria-checked'), 'true');
  closeMenu();
});

test('the warning about mods does not open on the row that removes it for good', async () => {
  const mods = await page('mods', 'mountMods');
  await mods.open(steam.id, 700);
  assert.equal(mods.focused(), 'play');
  assert.equal(mods.keys().at(-1), 'seen');
});
