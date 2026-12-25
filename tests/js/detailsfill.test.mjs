// The second screen of a game page while its answers come in: what waits for the store, where the ring stands, what a newer answer changes.
// Run: npm test (node only, no browser).
import test, { afterEach } from 'node:test';
import assert from 'node:assert/strict';
import { app } from './helpers/dom.mjs';

const sleep = (ms) => new Promise((r) => { setTimeout(r, ms); });
const proto = Object.getPrototypeOf(app);
Object.assign(proto, { animate: () => ({ cancel() {} }), scrollTo() {}, blur() {}, contains(x) { return x === this || this.children.some((c) => c.contains(x)); } });
const asked = [], hear = {};
let answer = {}, wait = {};
globalThis.__TAURI__ = {
  core: { invoke: async (cmd, args) => { asked.push([cmd, args]); if (wait[cmd]) await sleep(wait[cmd]); return answer[cmd] ? answer[cmd](args) : null; } },
  event: { listen: async (name, fn) => { (hear[name] ||= []).push(fn); return () => {}; } },
};
const ui = '../../crates/hex-app/ui/js/';
const { state, set } = await import(ui + 'state.js');
const { setLang } = await import(ui + 'i18n.js');
const { createDetails, prefetchDetails } = await import(ui + 'views/details.js');
setLang('en');
Object.assign(state, { input: 'pad', screen: 'page' });

const about = (text, more = {}) => ({ hasData: true, source: 'steam', shortDescription: text, about: ['x'.repeat(80)], developers: [], publishers: [], genres: [], releaseDate: '', movies: [], screenshots: [], ...more });
const played = { count: 1, secs: 3600, sessions: [{ start: 1750000000, secs: 3600 }], removed: [] };
let nr = 0;
/** A page of a game nobody asked about yet, with `mine` for what this PC says and the store as slow as told. */
function open(installed, store, mine = {}) {
  const game = { id: 'steam:' + ++nr, source: 'steam', title: 'G' + nr, installed, copies: [] };
  Object.assign(state, { games: [game], baseGames: [game], pageId: game.id });
  answer = { get_game_details: store, game_sessions: () => ({ count: 0, sessions: [], removed: [] }), media_game: () => ({ items: [], total: 0 }), ...mine };
  const det = createDetails({ onUp() {} }), trace = [];
  const ring = () => { const s = det.el.querySelectorAll('.psect').find((x) => x.querySelector('.is-focus')); return s ? s.className.replace('psect ', '') : ''; };
  det.open(game);
  const t = setInterval(() => { const r = ring(); if (trace.at(-1) !== r) trace.push(r); }, 5);
  t.unref();   // a failed check above end() must not keep the run waiting for ever
  return { det, game, trace, ring, end() { clearInterval(t); det.reset(); } };
}
afterEach(() => { wait = {}; asked.length = 0; });

test('the ring waits for the first row and then stays on it', async () => {
  wait = { get_game_details: 250, get_game_news: 900 };
  const news = [{ at: 1, title: 'Patch', lead: '' }];
  const shop = open(false, () => about('words'), { game_sessions: () => played });
  await sleep(150);
  assert.equal(shop.ring(), '', 'the sessions are there, the words of the store will stand above them');
  await sleep(1000);
  assert.deepEqual(shop.trace, ['', 'about']);
  shop.end();
  const own = open(true, () => about('words'), { game_sessions: () => played, get_game_news: () => news });
  await sleep(1200);
  assert.deepEqual(own.trace, ['', 'sess'], 'the news came later');
  own.det.command('down');
  assert.equal(own.ring(), 'news');
  own.end();
});

test('one\'s own rows do not wait for a store that is slow or does not answer', async () => {
  wait = { get_game_details: 5000 };
  const slow = open(true, () => about('words'), { game_sessions: () => played });
  await sleep(60);
  assert.ok(slow.det.el.querySelector('.sess').firstChild);
  await sleep(700);
  assert.equal(slow.ring(), 'sess');
  slow.end();
  wait = {};
  const none = open(false, () => { throw new Error('net'); }, { game_sessions: () => played });
  await sleep(60);
  assert.ok(none.det.el.querySelector('.sess').firstChild);
  assert.equal(none.ring(), 'fix', '"Try again" stands on top');
  none.end();
  // the store gives up later than one's own rows came: the button has the mark, unless somebody went on
  for (const [went, at] of [[false, 'fix'], [true, 'sess']]) {
    wait = { get_game_details: 700 };
    const late = open(true, () => { throw new Error('net'); }, { game_sessions: () => played });
    await sleep(550);
    assert.equal(late.ring(), 'sess');
    if (went) late.det.command('right');
    await sleep(300);
    assert.equal(late.ring(), at);
    late.end();
  }
});

test('a newer answer changes the words in place: the open text stays open, the ring where it is', async () => {
  let text = 'old words';
  const shots = { screenshots: [{ thumb: 'https://a/t.jpg', full: 'https://a/f.jpg' }, { thumb: 'https://a/t2.jpg', full: 'https://a/f2.jpg' }] };
  const p = open(false, () => about(text, shots));
  await sleep(60);
  p.det.command('accept');   // the full text
  p.det.command('down'); p.det.command('right');
  const pic = p.det.el.querySelectorAll('.pshot')[1], full = () => p.det.el.querySelector('.pfull');
  assert.ok(pic.classList.contains('is-focus') && !full().hidden);
  text = 'new words';
  hear['details-updated'].forEach((f) => f({ payload: { id: p.game.id, kind: 'details' } }));
  await sleep(30);
  assert.match(p.det.el.querySelector('.pshort').textContent, /new words/);
  assert.equal(full().hidden, false);
  assert.equal(p.det.el.querySelectorAll('.pshot')[1], pic, 'the same pictures are not drawn again');
  assert.ok(pic.classList.contains('is-focus'));
  p.end();
  // closed: the next visit reads it
  text = 'newest words';
  hear['details-updated'].forEach((f) => f({ payload: { id: p.game.id, kind: 'details' } }));
  p.det.open(p.game);
  await sleep(30);
  assert.match(p.det.el.querySelector('.pshort').textContent, /newest words/);
  p.det.reset();
});

test('asked ahead, the page asks no second time; without a network nothing is asked', async () => {
  answer = { get_game_details: () => about('words') };
  await prefetchDetails('steam:77');
  await prefetchDetails('steam:77');
  set({ offline: true });
  assert.equal(await prefetchDetails('steam:78'), null);
  set({ offline: false });
  assert.deepEqual(asked.filter(([c]) => c === 'get_game_details').map(([, a]) => a.id), ['steam:77']);
});

test('a game of the family says so beside its store, any other nothing', async () => {
  const p = open(true, () => about('words'));
  await sleep(30);
  assert.doesNotMatch(p.det.el.querySelector('.about').textContent, /from your family/);
  p.end();
  const f = open(true, () => about('words'));
  f.game.family = true;
  await sleep(30);
  assert.match(f.det.el.querySelector('.about').textContent, /Steam · from your family/);
  f.end();
});

test('who plays this game comes from the friends list, and only while it is on', async () => {
  const dota = { title: 'Dota 2', appid: 570 };
  const person = (key, more) => ({ key, name: key, state: 'online', gamePlatform: 'steam', join: null, accounts: [], ...more });
  let view = { enabled: true, people: [] };
  const p = open(true, () => about('words'), { friends_get: () => view }), id = p.game.id;
  const here = { title: 'G', appid: +id.split(':')[1] };
  const cards = () => p.det.el.querySelector('.friends').querySelectorAll('.friend');
  await sleep(30);
  assert.equal(cards().length, 0, 'nobody plays: no block');
  const again = async (v) => { view = v; p.det.open(p.game); await sleep(30); };
  await again({ enabled: true, people: [person('steam:1', { game: here }), person('xbox:2', { game: { title: p.game.title }, gamePlatform: 'xbox', join: 'xbox:2' }), person('steam:3', { game: dota }), person('steam:4', { game: null })] });
  assert.equal(cards().length, 2, 'another game and no game are not shown');
  assert.match(cards()[0].textContent, /Steam/);
  assert.match(cards()[1].textContent, /You can join/);
  cards()[1].click();
  assert.equal(state.overlay, 'friends');
  assert.deepEqual(state.overlayAt, { friend: 'xbox:2', top: true });
  set({ overlay: null, overlayAt: null });
  await again({ enabled: true, people: Array.from({ length: 12 }, (_, i) => person('steam:' + i, { game: here })) });
  assert.equal(cards().length, 8);
  await again({ enabled: false, people: [person('steam:1', { game: here })] });
  assert.equal(cards().length, 0, 'switched off');
  assert.ok(!asked.some(([c]) => c === 'get_friends'));
  p.end();
});

test('a hundred trophies come in pieces, all of them', async () => {
  const items = Array.from({ length: 60 }, (_, i) => ({ id: 't' + i, name: 'T' + i, tier: 'common', unlocked: false, rarity: 50 }));
  const p = open(true, () => about('words'), { get_trophies: () => ({ total: 60, unlocked: 0, percent: 0, items }) });
  await sleep(15);
  const n = () => p.det.el.querySelector('.tro').querySelectorAll('.locked').length;
  assert.ok(n() <= 24, String(n()));
  await sleep(400);
  assert.equal(n(), 60);
  p.end();
});

test('opened again it starts at its top, with the ring there', async () => {
  const p = open(true, () => about('words'), { game_sessions: () => played, get_game_news: () => [{ at: 1, title: 'Patch', lead: '' }] });
  await sleep(300);
  const first = p.ring();
  p.det.command('down'); p.det.command('down');
  assert.notEqual(p.ring(), first);
  p.det.reset();
  p.det.open(p.game);
  await sleep(50);
  assert.equal(p.ring(), first);
  p.end();
});

test('an arrow to the side before the ring is there brings the ring', async () => {
  wait = { get_game_details: 5000 };
  const p = open(false, () => about('words'), { game_sessions: () => played });
  await sleep(60);
  assert.equal(p.ring(), '');
  p.det.command('right');   // it scrolled the row under the place where the ring came then
  assert.equal(p.ring(), 'sess');
  p.end();
});

test('the total of the sessions stands only where there are several', async () => {
  const at = 1750000000, cards = (p) => p.det.el.querySelectorAll('.psect').find((x) => x.className.includes('sess')).querySelectorAll('.pfact').length;
  const once = open(true, () => about('words'), { game_sessions: () => ({ count: 1, secs: 4800, sessions: [{ start: at, secs: 4800 }], removed: [] }) });
  await sleep(30);
  assert.equal(cards(once), 1);
  once.end();
  const twice = open(true, () => about('words'), { game_sessions: () => ({ count: 2, secs: 9600, sessions: [{ start: at, secs: 4800 }, { start: at - 9000, secs: 4800 }], removed: [] }) });
  await sleep(30);
  assert.equal(cards(twice), 3);
  twice.end();
});
