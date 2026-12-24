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
const { t, i18nTables } = await import(ui + 'js/i18n.js');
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
  set({ overlay: 'settings', settingsPage: page === 'root' ? null : page }); await wait(300);
  return shown();
}

/** Rows that are no setting with a name of its own: what a PC happens to have, or a step that only makes sense on the page. */
const ELSEWHERE = {
  root: /^(nav-(whatplay|stats|notifications|downloads|media|trophies|library|storage|friends-list|links)|offer.*|about|sandbox|tile-.*)$/,
  launchers: /^(l-.*|tp.*)$/, friends: /^(p-.*|open|social-muted)$/, accounts: /^(plat-.*|signins|retro)$/, shop: /^src-/, profiles: /./,
};

test('every row of a page is known to the search, under the same name, and nothing else is', async () => {
  for (const page of Object.keys(ROWS)) {
    const rows = await rowsOf(page), known = ROWS[page];
    assert.ok(rows.length, page + ' is empty');
    for (const r of rows) {
      assert.ok(r.label, `${page}/${r.key} has no name`);
      if (known[r.key]) assert.equal(r.label, t(known[r.key][0]), `${page}/${r.key}`);
      else assert.match(r.key, ELSEWHERE[page] || /^$/, `${page}/${r.key} is missing in js/settingsindex.js`);
    }
    const links = page === 'root' ? await rowsOf('links') : [];
    for (const key of Object.keys(known)) if (has(page, key)) assert.ok([...rows, ...links].some((r) => r.key === key), `${page}/${key} is not on its page`);
  }
});

test('names and words exist in Russian and English', () => {
  const { ru, en } = i18nTables();
  for (const [page, rows] of Object.entries(ROWS)) for (const [key, [label]] of Object.entries(rows)) assert.ok(ru[label] && en[label], `${page}/${key}: ${label}`);
});

const found = (q) => findSettings(q).map((x) => x.page + '/' + x.key);

test('the words people type lead to the setting', () => {
  assert.deepEqual(found('шрифт'), ['window/text']);
  assert.deepEqual(found('font'), ['window/text']);
  assert.ok(found('мышь').includes('gamepad/mouse'));
  assert.ok(found('Размер т').includes('window/text'), 'a word that is not finished');
  assert.equal(found('автозапуск')[0], 'window/auto');
  assert.equal(found('overscan')[0], 'window/edges');
  assert.ok(findSettings('экран').length <= 3);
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
  assert.deepEqual(found('цены'), []);
  assert.deepEqual(found('трофеи'), []);
  assert.deepEqual(found('шрифт'), ['window/text']);
  const rows = (await rowsOf('window')).map((r) => r.key);
  assert.deepEqual(rows, ['fs', 'start', 'scale', 'edges', 'text', 'contrast', 'read', 'motion']);
  api.familyState = ask;
  state.family = family;
});

test('links to a page that was dissolved lead to its rows', async () => {
  const rows = await rowsOf('extras');
  assert.ok(rows.some((r) => r.key === 'plat-steam') && rows.some((r) => r.key === 'ach'));
  assert.equal(findSettings('howlongtobeat')[0].page, 'launchers');
});

test('window and start is no longer than it was', async () => {
  assert.ok((await rowsOf('window')).length <= 11);
});

test('messages come first and are read once they are seen, but stay marked until the page is left', async () => {
  const items = [{ id: 2, kind: 'free', key: 'a', title: 'A', body: '', at: 2, read: false }, { id: 1, kind: 'free', key: 'b', title: 'B', body: '', at: 1, read: true }];
  const asked = [], read = api.notesRead, list = api.notesList;
  api.notesRead = async (id) => { asked.push(id); items.forEach((n) => { n.read = true; }); };
  api.notesList = async () => ({ items: items.map((n) => ({ ...n })), unread: items.filter((n) => !n.read).length });
  const rows = await rowsOf('notifications');
  assert.deepEqual(rows.map((r) => r.key), ['note-2', 'note-1', 'toast', 'updates', 'clear']);
  assert.deepEqual(asked, [null], 'once');
  assert.equal(state.notes.unread, 0);
  const mark = () => root.querySelectorAll('.st-row')[0].querySelector('.st-v').textContent;
  assert.equal(mark(), t('set.n.new'));
  await rowsOf('window'); await rowsOf('notifications');
  assert.equal(mark(), '');
  Object.assign(api, { notesRead: read, notesList: list });
});
