// The lists of others that Hex carries (tools/data.mjs): the files are whole, the readers of their sources work. Run: npm test (nothing is fetched).
import test from 'node:test';
import assert from 'node:assert/strict';
import { LISTS, OLD, anticheat, cards, read, stale } from '../../tools/data.mjs';

test('every list says its day, its source and when somebody looked for a newer one', () => {
  for (const l of LISTS) {
    const r = read(l);
    assert.match(r.day, /^20\d\d-\d\d-\d\d$/, l.name);
    assert.ok(r.checked >= r.day, l.name);
    assert.ok(r.rows.length > 200 && l.licence && l.what.some((w) => w.includes(l.source) && /licence/.test(w)), l.name);
    assert.deepEqual([...new Set(r.rows)], r.rows, 'nothing twice');
  }
});

test('a list is old after 60 days, and one without a day too', () => {
  const now = Date.parse('2026-12-24'), of = (days) => stale(now, [{ name: 'x', checked: days === null ? undefined : new Date(now - days * 86_400_000).toISOString().slice(0, 10) }]);
  assert.deepEqual([of(0), of(OLD)], [[], []]);
  assert.match(of(OLD + 1)[0], /"x".*61 days.*--renew x/);
  assert.equal(of(null).length, 1);
});

test('the sources are read', () => {
  const game = (steam, status, more = {}) => ({ storeIds: { steam }, status, dateChanged: '2026-03-04T00:00:00Z', ...more });
  assert.deepEqual(anticheat(JSON.stringify([game('30', 'Denied'), game('4', 'Broken'), game('5', 'Supported'), game('6', 'Denied', { native: true }), { status: 'Denied' }])), ['4 B 2026-03', '30 D 2026-03']);
  const ids = '10de  NVIDIA Corporation\n\t2684  AD102 [GeForce RTX 4090]\n\t\t1043 88e2  A board [GeForce RTX 1]\n\t22ba  AD102 High Definition Audio Controller [GeForce RTX 4090]\n1234  Other\n\t0001  X [GeForce RTX 2]\n' +
    '1002  Advanced Micro Devices, Inc. [AMD/ATI]\n\t73bf  Navi 21 [Radeon RX 6800/6800 XT / 6900 XT]\n8086  Intel Corporation\n\t56a0  DG2 [Arc A770]\nC 03  Display controller\n';
  assert.deepEqual(cards(ids), ['AMD Radeon RX 6800/6800 XT / 6900 XT', 'Intel Arc A770', 'NVIDIA GeForce RTX 4090']);
});
