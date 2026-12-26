// The settings the search finds are the rows of the pages, under the same names: the real pages are drawn on the mocks and compared with
// js/settingsindex.js. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { app } from './helpers/dom.mjs';

const { setInterval: every } = globalThis;
globalThis.setInterval = (...a) => every(...a).unref();   // what the pages repeat does not keep the test running
const ui = '../../crates/hex-app/ui/';
location.hash = '#settings&screens&nonotes';   // two displays, no messages
const { api } = await import(ui + 'js/ipc.js');
const { state, set } = await import(ui + 'js/state.js');
const { t, i18nTables, loadLang, lang } = await import(ui + 'js/i18n.js');
const { LANGS } = await import(ui + 'js/langs.js');
const { ROWS, findSettings, has, learn } = await import(ui + 'js/settingsindex.js');
const { mountSettings } = await import(ui + 'js/views/settings.js');
const { loadFriendsCfg } = await import(ui + 'js/friends.js');

const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const root = document.createElement('div');
Object.getPrototypeOf(app).animate = () => ({});
app.append(root);
Object.assign(state, { settings: await api.getSettings(), platform: await api.platformCapabilities(), env: await api.getEnvironment(), shopSettings: await api.shopGetSettings() });
await learn();
await loadFriendsCfg();
mountSettings(root);
const shown = () => root.querySelectorAll('.st-row').map((r) => ({ key: r.dataset.key, kind: r.dataset.kind, label: r.querySelector('.st-l').textContent }));
async function rowsOf(page) {
  set({ overlay: null }); await wait(5);
  set({ overlay: 'settings', settingsPage: page }); await wait(300);
  return shown();
}

/** Rows that are no setting with a name of its own: what a PC happens to have, or a step that only makes sense on the page. */
const ELSEWHERE = {
  system: /^(about|sandbox)$/,
  stores: /^nav-store-/, 'store-steam': /^(show|friends|open|get-.*|acc-.*|add-.*)$/, profiles: /./, backups: /^(b-.*|again|none|note)$/, net: /^note$/,
  addons: /^(ad-.*|bad-.*|upd|cat|install|steamentry|dev|none)$/,
};

test('every row of a page is known to the search, under the same name, and nothing else is', async () => {
  for (const page of Object.keys(ROWS)) {
    const rows = await rowsOf(page), known = ROWS[page];
    assert.ok(rows.length || !Object.keys(known).some((k) => has(page, k)), page + ' is empty');
    for (const r of rows) {
      assert.ok(r.label, `${page}/${r.key} has no name`);
      if (known[r.key]) assert.equal(r.label, t(known[r.key][0]), `${page}/${r.key}`);
      else assert.match(r.key, ELSEWHERE[page] || /^$/, `${page}/${r.key} is missing in js/settingsindex.js`);
    }
    for (const key of Object.keys(known)) if (has(page, key)) assert.ok(rows.some((r) => r.key === key), `${page}/${key} is not on its page`);
  }
});

test('names and words exist in Russian and English', () => {
  const { ru, en } = i18nTables();
  for (const [page, rows] of Object.entries(ROWS)) for (const [key, [label]] of Object.entries(rows)) assert.ok(ru[label] && en[label], `${page}/${key}: ${label}`);
});

const found = (q) => findSettings(q).map((x) => x.page + '/' + x.key);

test('the words people type lead to the setting', () => {
  assert.deepEqual(found('шрифт'), ['screen/size']);
  assert.deepEqual(found('font'), ['screen/size']);
  assert.ok(found('мышь').includes('gamepad/mouse'));
  assert.ok(found('Размер т').includes('screen/size'), 'a word that is not finished');
  assert.equal(found('автозапуск')[0], 'start/auto');
  assert.equal(found('overscan')[0], 'screen/edges');
  assert.ok(findSettings('экран').length <= 5);
});

test('a parent finds the child profile', () => {
  for (const q of ['родительский контроль', 'parental', 'дети', 'child']) assert.ok(found(q).includes('profiles/addchild'), q);
});

test('short or foreign queries bring no settings', () => {
  for (const q of ['', '  ', 'э', 'эк', 'half-life', 'ведьмак', '!!!', 'рифт']) assert.deepEqual(found(q), [], q);
});

test('what this system or a child profile does not have is not found', async () => {
  const { platform, family } = state;
  state.platform = { ...platform, features: { ...platform.features, tray: false, windowed: false } };
  assert.deepEqual(found('трее'), []);
  assert.deepEqual(found('автозапуск'), []);
  state.platform = platform;
  const ask = api.familyState;
  state.family = { ...(family || {}), child: true };
  api.familyState = async () => state.family;
  assert.deepEqual(found('автозапуск'), []);
  assert.deepEqual(found('валюта'), []);
  assert.deepEqual(found('трофеи'), []);
  assert.deepEqual(found('шрифт'), ['screen/size']);
  assert.deepEqual((await rowsOf('start')).map((r) => r.key), ['start']);
  assert.deepEqual((await rowsOf('region')).map((r) => r.key), ['lang']);
  api.familyState = ask;
  state.family = family;
});

test('links to a page that was dissolved lead to its rows', async () => {
  const rows = await rowsOf('extras');
  assert.ok(rows.some((r) => r.key === 'steam-key') && rows.some((r) => r.key === 'ach'));
  assert.equal(findSettings('howlongtobeat')[0].page, 'net');
});

test('with the overlay of Hex the switch of its numbers stands on its page', async () => {
  const was = state.platform, view = { offered: true, on: true, call: 'both', counter: true, corner: 'topLeft' };
  state.platform = { ...was, features: { ...was.features, ingame: true } };
  api.ingameView = async () => view;
  const screen = await rowsOf('screen'), own = await rowsOf('ingame');
  assert.ok(screen.length <= 7 && screen.some((r) => r.key === 'nav-ingame'));
  assert.deepEqual(own.map((r) => r.key), ['on', 'call', 'frames', 'counter', 'corner', 'discord']);
  for (const r of own) assert.equal(r.label, t(ROWS.ingame[r.key][0]));
  state.platform = was;
});

test('while the overlay of Hex is off nothing leads to it, in any language, and its words change nothing', async () => {
  const was = state.platform, rows = ['ingame', 'nav-ingame'], ask = api.ingameView, now = lang(), asked = [];
  api.ingameView = async () => { asked.push(1); return { offered: false, on: true, call: 'both', counter: true, corner: 'topLeft' }; };
  // switched off, and an answer that never came: main.js goes on without one
  for (const platform of [{ ...was, features: { ...was.features, ingame: false } }, null]) {
    state.platform = platform;
    await learn();
    const screen = await rowsOf('screen');
    assert.ok(screen.some((r) => r.key === 'frames') && !screen.some((r) => r.key === 'nav-ingame'), 'the switch of "How games run" stays where it was');
    for (const l of LANGS.map((x) => x.id)) {
      await loadLang(l);
      for (const key of Object.keys(i18nTables().en).filter((k) => k.startsWith('ing.') || k === 'set.cat.ingame')) {
        assert.ok(!findSettings(t(key), 50).some((r) => r.page === 'ingame' || rows.includes(r.key)), l + ': ' + key);
      }
    }
    await loadLang('ru');
    for (const q of ['оверлей', 'overlay', 'ingame', 'оверлей звук', 'overlay sound']) assert.deepEqual(findSettings(q), [], q);
  }
  assert.deepEqual(asked, [], 'and the backend is not asked');
  state.platform = was; await loadLang(now); api.ingameView = ask;
});

test('at most seven rows a page', async () => {
  for (const page of ['screen', 'system', 'region', 'start', 'net']) assert.ok((await rowsOf(page)).length <= 7, page);
});

test('messages come first and are read once they are seen, but stay marked until the page is left', async () => {
  const items = [{ id: 2, kind: 'free', key: 'a', title: 'A', body: '', at: 2, read: false }, { id: 1, kind: 'free', key: 'b', title: 'B', body: '', at: 1, read: true }];
  const asked = [], read = api.notesRead, list = api.notesList;
  api.notesRead = async (id) => { asked.push(id); items.forEach((n) => { n.read = true; }); };
  api.notesList = async () => ({ items: items.map((n) => ({ ...n })), unread: items.filter((n) => !n.read).length });
  const rows = await rowsOf('notifications');
  assert.deepEqual(rows.map((r) => r.key), ['note-2', 'note-1', 'nav-notices', 'clear']);
  assert.deepEqual(asked, [null], 'once');
  assert.equal(state.notes.unread, 0);
  const mark = () => root.querySelectorAll('.st-row')[0].querySelector('.st-v').textContent;
  assert.equal(mark(), t('set.n.new'));
  await rowsOf('start'); await rowsOf('notifications');
  assert.equal(mark(), '');
  Object.assign(api, { notesRead: read, notesList: list });
});

test('without a pad its page has pairing, and the search still leads there', async () => {
  const old = { hapticStatus: api.hapticStatus, couchStatus: api.couchStatus, macPads: api.macPads };
  Object.assign(api, { hapticStatus: async () => [], couchStatus: async () => ({ pads: [] }), macPads: async () => [] });
  await rowsOf('gamepad');   // the first answer is on its way while the page is drawn
  assert.deepEqual((await rowsOf('gamepad')).map((r) => r.key), ['pair']);
  assert.ok(found('вибрация').includes('gamepad/vib'));
  Object.assign(api, old);
  await rowsOf('gamepad');
  assert.ok((await rowsOf('gamepad')).some((r) => r.key === 'vib'));
});

test('an add-on is a row that opens, with its state as a word', async () => {
  await rowsOf('addons');
  const rows = root.querySelectorAll('.st-row').filter((r) => /^ad-/.test(r.dataset.key));
  assert.ok(rows.length > 1 && state.addons.some((a) => a.enabled) && state.addons.some((a) => !a.enabled));
  assert.deepEqual(rows.map((r) => [r.dataset.kind, r.querySelector('.st-v').textContent]), state.addons.map((a) => ['nav', t(a.enabled ? 'addon.state.on' : 'addon.state.off')]));
});
