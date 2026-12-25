// "Your year in games": clock changes, which pages there are, how they are worded. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';
import { zoneSteps } from '../../crates/hex-app/ui/js/zones.js';

globalThis.location ??= { hash: '' };
const { withTrophies, pageWords, gapText, against } = await import('../../crates/hex-app/ui/js/views/yearreview.js');
const { wrap } = await import('../../crates/hex-app/ui/js/parts/yearcard.js');

const at = (iso) => Date.parse(iso) / 1000;

test('every clock change is found to the minute', () => {
  const berlin = (ts) => (ts >= at('2025-03-30T01:00Z') && ts < at('2025-10-26T01:00Z') ? 120 : 60);
  const steps = zoneSteps(at('2025-12-24T12:00Z'), 1, berlin);
  assert.deepEqual(steps.slice(1), [[at('2025-03-30T01:00Z'), 120], [at('2025-10-26T01:00Z'), 60]]);
  assert.equal(zoneSteps(at('2025-12-24T12:00Z'), 1, () => 180).length, 1);
});

test('trophies come before the number of games; never more than eight facts', () => {
  const p = (...kinds) => kinds.map((kind) => ({ kind }));
  const kinds = (pages, tr) => withTrophies(pages, tr).map((x) => x.kind).join();
  const tr = { count: 3, name: 'N', id: 'a', game: 'A', rarity: null };
  assert.equal(kinds(p('hours', 'top', 'games'), tr), 'hours,top,trophies,games');
  assert.equal(kinds(p('hours', 'top'), null), 'hours,top');
  assert.equal(kinds(p('hours', 'top'), { count: 0 }), 'hours,top');
  assert.equal(kinds(p('hours', 'top', 'month', 'evening', 'find', 'back', 'finished', 'games'), tr), 'hours,top,month,evening,find,back,finished,trophies');
});

test('the first page says since when Hex counts, if that was within the year', () => {
  const page = { kind: 'hours', secs: 7200, count: 4 };
  const a = pageWords(page, { period: '2026', since: '2026-03-03', top: [] }), b = pageWords(page, { period: '2026', since: '2025-03-03', top: [] });
  assert.equal(a.big, '2');
  assert.match(a.note, /3/);
  assert.notEqual(a.note, b.note);
  assert.ok(!/undefined|NaN|\{/.test(JSON.stringify([a, b].map((x) => Object.values(x)))));
});

test('one line against the year before, only when there is one', () => {
  const r = (secs, games, before, soFar = false) => ({ secs: secs * 3600, games, soFar, before: before && { year: 2025, secs: before[0] * 3600, games: before[1] } });
  assert.equal(against('hours', r(100, 5, null)), '');
  assert.match(against('hours', r(138, 5, [100, 5])), /38.*2025/);
  assert.notEqual(against('hours', r(138, 5, [100, 5])), against('hours', r(62, 5, [100, 5])));
  assert.match(against('hours', r(100.5, 5, [100, 5])), /2025/);
  assert.match(against('games', r(1, 6, [1, 5])), /1 .*2025/);
  assert.equal(against('games', r(1, 5, [1, 5])), '');
  // a year that still runs is not called a smaller one
  assert.equal(against('hours', r(62, 4, [100, 5], true)) + against('games', r(62, 4, [100, 5], true)), '');
  assert.match(against('hours', r(138, 5, [100, 5], true)), /38/);
});

test('a break is told in months, then in years', () => {
  assert.match(gapText(122), /^4 /);
  assert.match(gapText(730), /^2 /);
});

test('a long name is broken into two lines and shortened', () => {
  const w = (s) => s.length;
  assert.deepEqual(wrap(w, 'one two three', 7, 2), ['one two', 'three']);
  const cut = wrap(w, 'one two three four five', 7, 2);
  assert.equal(cut.length, 2);
  assert.ok(cut[1].endsWith('…') && cut[1].length <= 7);
});

test('OK turns no page, and what was chosen for the picture survives turning back', async () => {
  document.documentElement.classList.add('reduce-motion');   // no animations here
  const make = document.createElement, pen = new Proxy({}, { get: (_, k) => (k === 'measureText' ? () => ({ width: 10 }) : () => pen), set: () => true });
  document.createElement = (tag) => { const e = make(tag); if (tag === 'canvas') e.getContext = () => pen; return e; };
  const { api } = await import('../../crates/hex-app/ui/js/ipc.js');
  let saved = 0;
  const review = { period: '2026', since: '2025-10-23', secs: 7200, games: 2, activeDays: 3, top: [{ id: 'a', title: 'A' }], pages: [{ kind: 'hours', secs: 7200, count: 3 }, { kind: 'games', count: 2 }] };
  Object.assign(api, { yearReview: async () => review, yearTrophies: async () => null, yearCanCopy: async () => true, yearPictureSave: async () => { saved++; return 'a/b/c.png'; } });
  const { menuCommand } = await import('../../crates/hex-app/ui/js/parts/menu.js');
  const { openYear } = await import('../../crates/hex-app/ui/js/views/yearreview.js');
  const root = make('div'), year = openYear(root, '2026', () => {});
  const wait = () => new Promise((r) => setTimeout(r, 20)), send = (...cmds) => cmds.forEach((c) => year.command(c));
  await wait();
  const page = () => root.querySelector('.yr-marks').children.findIndex((x) => x.classList.contains('now'));
  assert.equal(page(), 0);
  send('accept', 'accept', 'accept', 'accept');
  assert.deepEqual([page(), saved], [0, 0]);
  send('right', 'right');
  await wait();
  assert.equal(page(), 2);
  const row = (i) => root.querySelector('.yr-rows').children[i], tall = row(0).textContent;
  const menu = Object.assign(make('div'), { after() {} }), byId = document.getElementById;
  document.getElementById = (id) => (id === 'menu' ? menu : byId(id));
  send('down', 'left', 'right');   // the shape: its menu changes it, and Left is free for the arrow back
  assert.equal(row(0).textContent, tall);
  send('accept');
  menuCommand('down'); menuCommand('accept');
  document.getElementById = byId;
  assert.notEqual(row(0).textContent, tall);
  send('down', 'left', 'right', 'accept');   // the names of games: only OK changes the switch
  assert.deepEqual([page(), row(1).getAttribute('aria-checked')], [2, 'false']);
  const wide = row(0).textContent;
  send('up', 'up', 'left', 'right');
  assert.deepEqual([page(), row(0).textContent, row(1).getAttribute('aria-checked')], [2, wide, 'false']);
  await wait();
  document.createElement = make;
});
