// The friends panel on its mock: where it opens, a name looked for in a long list, and what Back does. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { app } from './helpers/dom.mjs';

const { setInterval: every } = globalThis;
globalThis.setInterval = (...a) => every(...a).unref();
location.hash = '#home&fmock&fmany&social&nowait&nonotes';
const ui = '../../crates/hex-app/ui/js/';
const { h } = await import(ui + 'dom.js');
const { api } = await import(ui + 'ipc.js');
const { state, set } = await import(ui + 'state.js');
const { loadLang, t } = await import(ui + 'i18n.js');
const { loadFriendsCfg, loadFriendsCount } = await import(ui + 'friends.js');
const { mountFriends } = await import(ui + 'views/friends.js');
const { menuCommand, isMenuOpen, closeMenu } = await import(ui + 'parts/menu.js');
const { isAskOpen, askCommand } = await import(ui + 'parts/ask.js');
await loadLang('en');
document.documentElement.classList.add('reduce-motion');
Object.getPrototypeOf(app).animate = () => ({});
Object.assign(state, { settings: await api.getSettings(), platform: await api.platformCapabilities(), games: (await api.getLibrary()).games });
await loadFriendsCfg(); await loadFriendsCount();
const root = h('div');
app.append(root, h('div', { id: 'menu', hidden: true }), h('div', { id: 'ask', hidden: true }));
const view = mountFriends(root);
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const open = async (at = null) => { set({ overlay: null }); await wait(5); set({ overlay: 'friends', overlayAt: at }); await wait(700); };
const rows = () => root.querySelectorAll('.fr-row'), text = (r) => (r.querySelector('.fr-nm') || r).textContent, sub = (r) => (r.querySelector('.fr-s') || { textContent: '' }).textContent;
const on = () => { const r = rows().find((x) => x.classList.contains('on')); return r ? text(r) : null; };
const title = () => root.querySelector('.fr-title').textContent;
const menu = () => document.querySelectorAll('.menu-item').map((b) => b.textContent);
const FOX = 'steam:76561198000000013', KATE = 'steam:76561198000000014';
async function find(name) {
  view.command('menu');
  assert.match(menu()[0], /^Find a friend/);
  menuCommand('accept'); await wait(500); if (isMenuOpen()) menuCommand('accept');
  await wait(20);
  assert.ok(isAskOpen());
  document.querySelectorAll('.ask-input').at(-1).value = name;
  askCommand('down'); askCommand('accept');
  await wait(20);
}

test('from the page of a game to the friend: on Join, or on the invitation when there is nothing to join', async () => {
  await open({ friend: FOX, top: true });
  assert.deepEqual([title(), on()], ['neon_fox', 'Join']);
  view.command('back');
  assert.equal(state.overlay, null, 'and Back leads to the page again, not to a list that was never opened');
  await open({ friend: FOX, top: true });
  const left = view.here();
  await open(left);
  view.command('back');
  assert.equal(state.overlay, null, 'also after the menu or another screen in between');
  await open({ on: 'f-' + FOX });
  view.command('accept');
  view.command('back');
  assert.deepEqual([title(), on(), state.overlay], ['Friends', 'neon_fox', 'friends'], 'from the list Back marks the friend in it');
  await open({ friend: KATE, top: true });
  assert.deepEqual([title(), on()], ['Kate', 'Invite to a game']);
  await open({ friend: KATE });
  assert.equal(on(), state.games.some((g) => g.id === 'steam:1245620') ? 'Game page' : 'Invite to a game', 'back from the page of the game as before');
  await open({ on: 'f-' + KATE });
  assert.deepEqual([title(), on()], ['Friends', 'Kate']);
  await open({ friend: 'steam:1', top: true });
  assert.equal(title(), 'Friends', 'somebody who is no longer there');
});

test('back from another screen the marked row is there at once, not when the list has been read again', async () => {
  await open({ friend: KATE });
  const at = view.here(), was = on();
  set({ overlay: null }); await wait(5);
  set({ overlay: 'friends', overlayAt: at }); await wait(5);
  assert.deepEqual([title(), on()], ['Kate', was]);
  await wait(700);
  assert.deepEqual([title(), on()], ['Kate', was]);
  set({ overlay: null }); await wait(5);
  set({ overlay: 'friends', overlayAt: null }); await wait(5);
  assert.equal(on(), null, 'opened anew it reads first');
  await wait(700);
});

test('a list that was too old to say who plays starts on the first friend once it has been read, not on the closed group', async () => {
  const { friendsGet } = api;
  let old = true;
  api.friendsGet = async (...a) => { const v = await friendsGet(...a); if (old) { old = false; v.people = v.people.map((p) => ({ ...p, state: 'unknown', game: null, join: null })); } return v; };
  await open();
  api.friendsGet = friendsGet;
  assert.equal(on(), text(rows()[0]));
  assert.ok(rows().length > 5);
});

test('a name is found in a long list, also by the name of another account, and Back shows everyone first', async () => {
  await open();
  await find('  FROST ');
  assert.deepEqual(rows().map(text), ['Search: FROST', 'Show everyone', 'Frosty']);
  assert.equal(on(), 'Frosty');
  view.command('accept');
  assert.equal(title(), 'Frosty');
  view.command('back');
  assert.deepEqual(rows().length, 3, 'the search is still there after the page of a friend');
  view.command('back');
  assert.equal(state.overlay, 'friends');
  assert.ok(rows().length > 5);
  view.command('back');
  assert.equal(state.overlay, null);
  await open();
  await find('ded moroz');
  assert.deepEqual(rows().slice(2).map(text), ['Frosty'], 'the name of the account');
  await find('nobody at all');
  assert.equal(rows().length, 0);
  assert.match(root.querySelector('.fr-scroll').textContent, /Nobody found.*Show everyone/);
  view.command('accept');
  assert.ok(rows().length > 5);
  closeMenu();
});

test('who is offline says since when, who was there last comes first', async () => {
  await open({ off: true });
  const all = rows(), ivan = all.find((r) => text(r) === 'Ivan'), pavel = all.find((r) => text(r) === 'Pavel');
  assert.equal(sub(ivan), 'Offline · 3 hours ago');
  assert.equal(sub(pavel), 'Offline', 'Steam did not say');
  assert.equal(sub(all.find((r) => text(r) === 'Frosty')), t('fr.st.unknown'));
  assert.ok(all.indexOf(ivan) < all.findIndex((r) => text(r) === 'Olga') && all.findIndex((r) => text(r) === 'Olga') < all.indexOf(pavel));
});

test('the panel goes with its slide backwards, and at once when another page takes its place', async () => {
  await open();
  set({ overlay: null }); await wait(5);
  assert.deepEqual([root.hidden, root.inert], [false, true]);
  set({ overlay: 'friends' }); await wait(250);
  assert.deepEqual([root.hidden, root.inert], [false, false], 'opened again meanwhile');
  set({ overlay: null }); await wait(250);
  assert.equal(root.hidden, true);
  await open();
  set({ overlay: 'stats' }); await wait(5);
  assert.equal(root.hidden, true);
  set({ overlay: null }); await wait(5);
});

test('the menu offers to speak of everyone again only while the cards are on', async () => {
  const cfg = state.friendsCfg;
  for (const announce of [true, false]) {
    await open();
    state.friendsCfg = { ...cfg, social: true, muted: 2, announce };
    view.command('menu');
    assert.equal(menu().includes(t('soc.mutedMenu', { n: 2 })), announce);
    closeMenu();
  }
  state.friendsCfg = cfg;
});

test('a short list has nothing to find', async () => {
  const { friendsGet } = api;
  const first = (n) => { api.friendsGet = async (...a) => { const v = await friendsGet(...a); return { ...v, people: v.people.slice(0, n) }; }; };
  for (const [n, there] of [[15, false], [16, true]]) {
    first(n);
    await open();
    view.command('menu');
    assert.equal(menu().some((x) => /Find a friend/.test(x)), there, String(n));
    closeMenu();
  }
  api.friendsGet = friendsGet;
});

test('the list is read again when the stores answer again, though the PC never lost its network', async () => {
  await open();
  const { answersAgain } = await import(ui + 'offline.js'), ask = api.friendsGet, asked = [];
  api.friendsGet = (refresh) => { asked.push(refresh); return ask(refresh); };
  try { answersAgain(); await wait(700); } finally { api.friendsGet = ask; }
  assert.deepEqual(asked, [true]);
});
