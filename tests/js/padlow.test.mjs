// When a pad is worth a word: its charge, and that it went away.
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

const { lowPads, goneCounts, SURE_MS } = await import('../../crates/hex-app/ui/js/parts/padlow.js');

const pct = (percent, more = {}) => ({ name: 'DualSense', percent, level: null, charging: false, ...more });
const lvl = (level, more = {}) => ({ name: 'Xbox', percent: null, level, charging: false, ...more });
const memory = () => ({ told: new Set(), empty: new Map() });
/** One look that says all it has to say. */
const look = (m, pads, now = 0) => { const l = lowPads(pads, m.told, m.empty, now); l.forEach((p) => m.told.add(p.key)); return l.map((p) => p.key); };

test('15 per cent is low, 16 is not, and a pad on the cable never', () => {
  assert.deepEqual(look(memory(), [pct(16)]), []);
  assert.deepEqual(look(memory(), [pct(15)]), ['DualSense#1']);
  assert.deepEqual(look(memory(), [pct(0)]), ['DualSense#1'], 'zero is a number too');
  assert.deepEqual(look(memory(), [pct(5, { charging: true }), lvl('empty', { charging: true })]), []);
  assert.deepEqual(look(memory(), [{ name: 'Pad', percent: null, level: null, charging: false }]), [], 'nothing known');
});

test('a pad that knows only levels has to say "empty" twice, a minute apart', () => {
  const m = memory();
  assert.deepEqual(look(m, [lvl('low')], 0), []);
  assert.deepEqual(look(m, [lvl('empty')], 1000), []);
  assert.deepEqual(look(m, [lvl('empty')], 1000 + SURE_MS - 1), []);
  assert.deepEqual(look(m, [lvl('empty')], 1000 + SURE_MS), ['Xbox#1']);
  const n = memory();
  look(n, [lvl('empty')], 0); look(n, [lvl('full')], 30000);
  assert.deepEqual(look(n, [lvl('empty')], 90000), [], 'full in between: it starts again');
  look(n, [], 100000);
  assert.deepEqual(look(n, [lvl('empty')], 200000), [], 'gone in between: it starts again');
});

test('told once, and again after it was charged', () => {
  const m = memory();
  assert.equal(look(m, [pct(12)]).length, 1);
  assert.equal(look(m, [pct(9)]).length, 0);
  look(m, [pct(25)]);
  assert.equal(look(m, [pct(14)]).length, 0, 'a number that jumps a little is no charging');
  look(m, [pct(14, { charging: true })]);
  assert.equal(look(m, [pct(14)]).length, 1);
  look(m, [pct(31)]);
  assert.equal(look(m, [pct(14)]).length, 1);
});

test('two pads of one name are two pads', () => {
  const m = memory();
  assert.deepEqual(look(m, [pct(80), pct(10)]), ['DualSense#2']);
  assert.deepEqual(look(m, [pct(10), pct(10)]), ['DualSense#1']);
});

test('a pad that went away is told only to who used it, and not when another one is there', () => {
  const gone = { others: false, sinceUsed: 5000, hidden: false, away: false };
  assert.equal(goneCounts(gone), true);
  for (const no of [{ others: true }, { sinceUsed: 60001 }, { hidden: true }, { away: true }]) assert.equal(goneCounts({ ...gone, ...no }), false, JSON.stringify(no));
});

test('the message of a pad that is back goes, another one stays', async (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const { padGone, padBack } = await import('../../crates/hex-app/ui/js/parts/padlow.js');
  const { toast } = await import('../../crates/hex-app/ui/js/parts/toast.js');
  const el = document.createElement('div'); el.attrs.id = 'toast'; document.body.append(el);
  const shown = () => el.classList.contains('show');
  let there = false;
  padGone(() => there, 1000); there = true; t.mock.timers.tick(2000);
  assert.equal(shown(), false, 'back within two seconds: nothing');
  there = false; padGone(() => there, 1000); t.mock.timers.tick(2000);
  assert.equal(shown(), true);
  padBack();
  assert.equal(shown(), false);
  padGone(() => false, 1000); t.mock.timers.tick(2000);
  toast('something else');
  padBack();
  assert.equal(shown(), true);
});
