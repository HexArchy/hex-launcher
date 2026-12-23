import test from 'node:test';
import assert from 'node:assert/strict';
import { setLang } from '../../crates/hex-app/ui/js/i18n.js';
import { releaseWords, releaseRank } from '../../crates/hex-app/ui/js/parts/release.js';

globalThis.document ||= { documentElement: {} };   // setLang marks the page
const now = new Date(2026, 11, 24, 12).getTime(), DAY = 86400;
const at = (days, releaseBy = 'day') => ({ comingSoon: true, releaseAt: now / 1000 + days * DAY, releaseBy });
const utc = (y, m, d, releaseBy) => ({ comingSoon: true, releaseAt: Date.UTC(y, m - 1, d, 8) / 1000, releaseBy });

test('a release date in words, both languages', () => {
  const both = (item, ru, en) => { setLang('ru'); assert.equal(releaseWords(item, now), ru); setLang('en'); assert.equal(releaseWords(item, now), en); };
  both(at(0.1), 'сегодня', 'today');
  both(at(1), 'завтра', 'tomorrow');
  both(at(2), 'через 2 дня', 'in 2 days');
  both(at(12), 'через 12 дней', 'in 12 days');
  both(at(21), 'через 21 день', 'in 21 days');
  both(at(78), '12 марта 2027', 'March 12, 2027');
  both(utc(2027, 12, 31, 'year'), 'в 2027 году', 'in 2027');
  both(utc(2027, 6, 30, 'quarter'), 'в 2 квартале 2027', 'in Q2 2027');
  both(utc(2027, 5, 31, 'month'), 'в мае 2027', 'in May 2027');
});

test('no date, or one that has passed, has no words', () => {
  assert.equal(releaseWords({ comingSoon: true, releaseAt: null }, now), null);
  assert.equal(releaseWords(at(-2), now), null);
  assert.equal(releaseWords(null, now), null);
});

test('the nearest release leads, games without a date follow, then what is out', () => {
  const list = [{ n: 'out', comingSoon: false, releaseAt: 5 }, { n: 'someday', comingSoon: true, releaseAt: null }, { n: 'late', ...at(300, 'year') }, { n: 'soon', ...at(3) }, { n: 'overdue', ...at(-3) }];
  list.sort((a, b) => { const x = releaseRank(a, now), y = releaseRank(b, now); return x === y ? 0 : x - y; });
  assert.deepEqual(list.map((x) => x.n), ['soon', 'late', 'someday', 'overdue', 'out']);
});
