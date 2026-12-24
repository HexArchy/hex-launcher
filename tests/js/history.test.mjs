// The day list of the history: it starts at any day, grows both ways and says where it ends. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

globalThis.location ??= { hash: '' };
const { historyDays } = await import('../../crates/hex-app/ui/js/views/history.js');

const date = (n) => new Date(Date.UTC(2026, 8, 30 - n)).toISOString().slice(0, 10);   // n days before 30 September
const data = (n, more = false, removed = []) => ({ more, removed, days: Array.from({ length: n }, (_, i) => ({ date: date(i), secs: 60, items: [{ id: 'g', title: 'G', start: 0, secs: 60 }] })) });
function open(d, from) {
  const rows = [], ways = [];
  const list = historyDays(d, () => null, (el, x, day) => { rows.push(day); return el; }, { earlier: (el) => { ways.push('earlier'); return el; }, removed: (el) => { ways.push('removed'); return el; } }, from);
  return { list, rows, ways, shown: () => list.el.children.filter((c) => c.dataset.date).map((c) => c.dataset.date) };
}

test('it starts at the day asked for; the days above come in their order', () => {
  const o = open(data(100), 50);
  assert.equal(o.shown()[0], date(50));
  assert.ok(o.list.newer());
  assert.deepEqual(o.shown().slice(0, 41), Array.from({ length: 41 }, (_, i) => date(10 + i)));
  assert.ok(o.list.newer());
  assert.equal(o.shown()[0], date(0));
  assert.equal(o.list.newer(), false);
  while (o.list.more());
  assert.deepEqual(o.shown(), Array.from({ length: 100 }, (_, i) => date(i)));
  assert.equal(o.rows.length, 100, 'no day twice');
});

test('the end: a way to older days, or the word that there are none', () => {
  const older = open(data(3, true, [{}]));
  assert.deepEqual(older.ways, ['earlier', 'removed']);
  const all = open(data(3));
  assert.deepEqual(all.ways, []);
  assert.equal(all.list.el.children.length, 4, 'three days and one line');
  const none = open(data(0, false, [{}]));
  assert.deepEqual(none.ways, ['removed'], 'everything taken out can still come back');
});
