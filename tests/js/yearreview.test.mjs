// "Your year in games": clock changes, which pages there are, how they are worded. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';
import { zoneSteps } from '../../crates/hex-app/ui/js/zones.js';

globalThis.location ??= { hash: '' };
const { withTrophies, pageWords, gapText } = await import('../../crates/hex-app/ui/js/views/yearreview.js');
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
