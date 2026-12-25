// The friends panel: who is offered for a merge, the game a friend plays, and that a waiting page takes no press. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { app } from './helpers/dom.mjs';

const ui = new URL('../../crates/hex-app/ui/js/', import.meta.url);
const { h } = await import(new URL('dom.js', ui));
const { likeliest, nowPlayed, makeFriendPages } = await import(new URL('parts/friendpages.js', ui));
const { openMenu, menuCommand, isMenuOpen, closeMenu } = await import(new URL('parts/menu.js', ui));
const { loadLang } = await import(new URL('i18n.js', ui));
const { api } = await import(new URL('ipc.js', ui));
const { state } = await import(new URL('state.js', ui));
const { askCommand } = await import(new URL('parts/ask.js', ui));
await loadLang('en');
document.documentElement.classList.add('reduce-motion');   // a closed menu is gone at once
app.append(h('div', { id: 'menu', hidden: true }), h('div', { id: 'ask', hidden: true }));
Object.getPrototypeOf(app).setSelectionRange = () => {};

const person = (key, name, ...accounts) => ({ key, name, state: 'online', accounts: (accounts.length ? accounts : [name]).map((n, i) => ({ platform: ['steam', 'epic'][i], id: key + i, name: n })) });

test('a merge offers the same name first, then a similar one, then the alphabet', () => {
  const me = person('a', 'Артём');
  const all = [person('z', 'Zoe'), person('b', 'Boris'), person('m', 'artem_92'), me, person('s', 'Something', 'x', 'АРТЕМ')];
  assert.deepEqual(likeliest(all, me).map((p) => p.key), ['m', 's', 'b', 'z']);
  assert.deepEqual(likeliest([person('1', 'Yu'), person('2', 'Al'), person('3', 'Vik Storm')], person('4', 'Vik_Storm')).map((p) => p.key), ['3', '2', '1'], 'short names are not similar to each other');
});

test('the game a friend plays is found by any of its versions', () => {
  const rows = [{ id: 'steam:1' }, { id: 'epic:x' }];
  assert.equal(nowPlayed(rows, { id: 'gog:1', copies: [{ id: 'gog:1' }, { id: 'epic:x' }] }), rows[1]);
  assert.equal(nowPlayed(rows, { id: 'steam:9' }), null);
  assert.equal(nowPlayed(rows, null), null);
});

/** The pages with a panel that only collects what they list. */
function panel({ social = false, open = () => {} } = {}) {
  const went = [], rows = [];
  let start = null, shown = null;
  const row = (label, desc, run, o = {}) => { rows.push({ label, desc, run, key: o.key }); return h('button', null, label); };
  const pages = makeFriendPages({ row, field: (label, desc, run, o) => row(label, desc, run, o), note: (s) => { rows.push({ note: s }); return h('p', null, s); }, head: () => h('div'), sec: (s) => { rows.push({ sec: s }); return h('h2', null, s); }, empty: () => h('div'),
    friend: (p, run) => { rows.push({ label: p.name, run }); return h('button', null, p.name); }, people: () => [person('a', 'Anna'), person('b', 'Boris')], go: (k) => { went.push(k); if (shown) shown[0] = k; }, back() {}, menu: (items, title) => openMenu(null, items, { title }), redraw() { if (shown) draw(...shown); }, reload: async () => {}, open, social: () => social, muted: () => [] });
  const draw = (kind, p) => { rows.length = 0; start = pages.render(kind, p).start; return rows; };
  /** From the friend to the list of games, as it stands when the backend has answered. */
  const games = async (p) => { shown = ['person', p]; draw('person', p).find((r) => r.key === 'invite').run(); await later(); return rows.map((r) => r.sec || r.key); };
  return { went, rows, draw, games, menu: (p) => pages.menu(p), start: () => start };
}

const later = () => new Promise((r) => setTimeout(r, 5));
/** The library and what the backend says about it; the third game is the one whose page is open, in a tile of two stores. */
function library(over = {}) {
  const g = (id, title, more = {}) => ({ id, title, source: id.split(':')[0], owned: true, installed: true, ...more });
  Object.assign(state, { screen: 'page', pageId: 'epic:c', running: {}, games: [g('steam:1', 'One'), g('steam:2', 'Two'), g('epic:c', 'Three', { copies: [{ id: 'epic:c', source: 'epic' }, { id: 'steam:3', source: 'steam' }] }), g('steam:4', 'Four')], ...over });
  api.socialGames = async () => ({ theirs: 'shown', rows: [{ id: 'steam:1', title: 'One', both: true }, { id: 'steam:2', title: 'Two', both: false }, { id: 'steam:3', title: 'Three', both: true }, { id: 'steam:4', title: 'Four', both: false }] });
}
const playing = (n) => ({ ...person('a', 'Anna'), game: { title: '', appid: n } });

test('inviting from the page of a game: that game comes first, once', async () => {
  library();
  let ui = panel({ social: true });
  assert.deepEqual(await ui.games(playing(2)), ['find', 'This game', 'g-steam:3', 'Playing now', 'g-steam:2', 'You both have', 'g-steam:1', 'Your games', 'g-steam:4']);
  assert.equal(ui.start(), 'g-steam:3', 'found by the other version of the tile');
  library({ pageId: 'steam:2' });
  ui = panel({ social: true });
  assert.deepEqual((await ui.games(playing(2))).slice(0, 4), ['find', 'Playing now', 'g-steam:2', 'You both have'], 'the friend plays exactly this one');
  assert.equal(ui.start(), 'g-steam:2');
  for (const over of [{ screen: 'home' }, { screen: 'storepage' }, { pageId: 'custom:x' }]) {
    library(over);
    ui = panel({ social: true });
    assert.deepEqual((await ui.games(playing(2))).slice(0, 3), ['find', 'Playing now', 'g-steam:2'], JSON.stringify(over));
  }
});

const check = { title: 'One', copy: 'steam:1', mine: 'steam', friend: 'steam', friendId: 'a0', installed: true, better: false, has: null, url: null, link: null, verdict: { kind: 'together' } };
const LINK = 'steam://joinlobby/1/5/7';
/** The invitation to a game, and what was asked for its link. */
async function invitation(session, over = {}) {
  library(over);
  const asked = [], ui = panel({ social: true });
  api.socialCheck = async () => check;
  api.socialSession = async (id) => { asked.push(id); return session(ui); };
  await ui.games(playing(2));
  ui.rows.find((r) => r.key === 'g-steam:1').run();
  await later(); await later();
  return { asked, ui, text: () => ui.rows.find((r) => r.key === 'edit').label, offers: () => ui.rows.some((r) => r.key === 'session') };
}

test('the link to the running game goes into the invitation by itself', async () => {
  let i = await invitation(() => LINK, { running: { 'steam:1': 'running' } });
  assert.deepEqual(i.asked, ['steam:1']);
  assert.ok(i.text().includes(LINK) && !i.offers());
  i = await invitation(() => null, { running: { 'steam:1': 'running' } });
  assert.ok(i.asked.length === 1 && !i.text().includes('joinlobby') && i.offers(), 'no session: the row stays');
  for (const running of [{}, { 'steam:1': 'closing' }, { 'steam:2': 'running' }]) {
    i = await invitation(() => LINK, { running });
    assert.ok(!i.asked.length && i.offers(), JSON.stringify(running));
  }
  let answer = null;
  i = await invitation(() => new Promise((r) => { answer = r; }), { running: { 'steam:1': 'running' } });
  i.ui.rows.find((r) => r.key === 'edit').run();
  document.querySelectorAll('.ask-input').at(-1).value = 'In five minutes?';
  askCommand('down'); askCommand('accept');
  await later();
  answer(LINK);
  await later();
  assert.equal(i.text(), 'In five minutes?', 'what somebody wrote is not written over');
  // the answer comes while somebody writes: the text they save has no link, so the row that adds it has to stay
  i = await invitation(() => new Promise((r) => { answer = r; }), { running: { 'steam:1': 'running' } });
  i.ui.rows.find((r) => r.key === 'edit').run();
  answer(LINK);
  await later();
  askCommand('back');
  await later();
  assert.ok(!i.text().includes(LINK) && i.offers());
});

test('the page of a friend: the invitation is always there, an app only where nobody can chat', () => {
  const p = person('a', 'Anna', 'Anna', 'Anna');
  p.accounts[0].canChat = true; p.accounts[1].canClient = true;
  const ui = panel();
  assert.deepEqual(ui.draw('person', p).map((r) => r.label), ['Invite to a game', 'Message on Steam']);
  ui.rows[0].run();
  assert.deepEqual(ui.went, ['ask'], 'invitations are off: the page that asks');
  p.accounts[0].canChat = false;
  assert.deepEqual(ui.draw('person', p).map((r) => r.label), ['Invite to a game', 'Open Epic Games']);
  p.accounts[1].canClient = false;
  assert.match(ui.draw('person', p)[1].note, /No way to write/);
});

test('merging and separating ask first, with Cancel in front', () => {
  const p = person('a', 'Anna', 'Anna', 'Anna'), ui = panel();
  const last = ui.menu(p).at(-1);
  assert.equal(last.label, 'Separate the accounts');
  last.run();
  assert.ok(isMenuOpen());
  menuCommand('accept');   // the second of two quick presses
  assert.ok(!isMenuOpen());
  ui.draw('same', p)[0].run(h('button'));
  assert.ok(isMenuOpen(), 'nothing is merged by the press that picks');
  closeMenu();
});
