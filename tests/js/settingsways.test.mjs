// Nothing a link could reach gets lost when the settings are sorted anew: every page and row there was on 24 December 2026 still arrives, through
// the list of js/ways.js where it moved. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { settings } from './helpers/settings.mjs';

const { open, keys, focused, title } = await settings('#settings&screens&nonotes&steam&sm');
const { t, i18nTables } = await import('../../crates/hex-app/ui/js/i18n.js');
const { PARENT, MOVED, arrive, wayTo } = await import('../../crates/hex-app/ui/js/ways.js');

const OLD = {
  root: 'nav-launchers nav-accounts nav-shop nav-friends nav-home nav-pictures nav-language nav-window nav-gamepad nav-profiles nav-links nav-data quit',
  links: 'nav-addons nav-mcp nav-phone nav-stream steamentry',
  launchers: 'tp lib-now lib-start hidden outside hltb report',
  accounts: 'plat-steam plat-epic plat-ea plat-riot plat-gog plat-battlenet plat-ubisoft plat-xbox signins ach profile steam-key',
  extras: 'plat-steam plat-epic plat-ea plat-riot plat-gog plat-battlenet plat-ubisoft plat-xbox signins ach profile steam-key',
  friends: 'master p-steam p-epic p-ea p-xbox',
  shop: 'region currency risky src-steam src-gog src-epic src-plati gog epic',
  pictures: 'theme accent wall idle steam bytitle ai comp',
  window: 'fs screen auto start tray scale edges text contrast read motion',
  gamepad: 'try pair confirm dead mouse vib sounds light',
  profiles: 'pf-default pf-p1 add addchild',
  data: 'bk-make bk-restore bk-sync saves nav-setup cache bug',
  addons: 'ad-dev.hex.random-game ad-dev.hex.theme-dusk ad-dev.example.shortcuts ad-dev.hex.ea-fix upd int-ea install dev',
  mcp: 'master',
  phone: 'on',
  stream: 'moon hex',
  sync: 'on',
  signins: 'on',
  notifications: 'toast updates',
  library: 'lib-now',
  setup: 'nav-setup',
};
/** Rows that are gone on purpose. */
const GONE = new Set(['launchers/hidden', 'root/quit', 'data/nav-setup', 'setup/nav-setup']);
/** The title of a page. */
const nameOf = (page) => (page.startsWith('store-') ? wayTo(page).split(', ').at(-1) : t('set.cat.' + page));

test('every old way arrives at its row', async () => {
  const lost = [];
  for (const [page, all] of Object.entries(OLD)) for (const key of all.split(' ')) {
    if (GONE.has(page + '/' + key)) continue;
    await open(page, key);
    const to = arrive(page, key);
    if (to.key ? focused() !== to.key : title() !== nameOf(to.page)) lost.push(`${page}/${key}: ${title()}, ${focused()}`);
  }
  assert.deepEqual(lost, []);
});

test('an old page alone arrives as well', async () => {
  for (const page of Object.keys(OLD)) {
    if (page === 'root') continue;
    await open(page);
    const to = arrive(page);
    assert.equal(title(), to.page === 'root' ? t('set.title') : nameOf(to.page), page);
    if (to.key) assert.equal(focused(), to.key, page);
  }
});

test('the list of ways has no circle and leads to pages with a name', () => {
  const { ru, en } = i18nTables();
  for (const [from, [page]] of Object.entries(MOVED)) assert.ok(['root', 'menu'].includes(page) || page.startsWith('store-') || (ru['set.cat.' + page] && en['set.cat.' + page]), from);
  for (const page of Object.keys(PARENT)) assert.ok(!MOVED[page], page + ' moved and is still a page');
  assert.equal(wayTo('mcplog').split(', ').at(-1), t('set.cat.mcplog'));
});

test('no text spells a way through the settings, it names the page', async () => {
  const { ALL } = await import('../../crates/hex-phone/web/texts.js');
  const { ru, en } = i18nTables(), bad = [];
  for (const [table, way] of [[ru, /(Настройки|Меню)»?, «?[А-Я]|Настройки >/], [ALL.ru, /(Настройки|Меню)»?, «?[А-Я]/], [en, /(Settings|Menu)"?, "?[A-Z]|Settings >/], [ALL.en, /(Settings|Menu)"?, "?[A-Z]|Settings of Hex, /]]) {
    for (const [k, v] of Object.entries(table)) if (way.test(String(v)) && !/^(phone\.netFail)$/.test(k)) bad.push(k + ': ' + v);   // that one is about the settings of Windows
  }
  assert.deepEqual(bad, []);
});

test('every link into the settings, in the app and in the lists of the tools, leads to a page that is there', async () => {
  const { readFileSync, readdirSync } = await import('node:fs');
  const text = (dir, re) => readdirSync(new URL('../../' + dir, import.meta.url)).filter((f) => re.test(f)).map((f) => readFileSync(new URL('../../' + dir + '/' + f, import.meta.url), 'utf8')).join('\n');
  const app = ['js', 'js/views', 'js/parts'].map((d) => text('crates/hex-app/ui/' + d, /\.js$/)).join('\n');
  const names = new Set([...[...app.matchAll(/settingsFrom\('([a-z-]+)'/g)].map((m) => m[1]), ...[...(text('tools', /\.mjs$/) + text('tests/e2e', /flows\.toml$/)).matchAll(/settings\/([a-z]+(?:-[a-z]+)?)/g)].map((m) => m[1])]);
  assert.ok(names.size > 20);
  const lost = [];
  for (const page of names) {
    const to = arrive(page);
    await open(page);
    if (['menu', 'root'].includes(to.page) ? page !== to.page : title() === t('hint.menu')) lost.push(page);
  }
  assert.deepEqual(lost, []);
});
