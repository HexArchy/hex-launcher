// The rating rule of the library filter and of smart collections. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { matcher, rulesOf, splitRules } from '../../crates/hex-app/ui/js/rules.js';

const games = [{ id: 'a', title: 'A', rating: 5 }, { id: 'b', title: 'B', rating: 3 }, { id: 'c', title: 'C', rating: null }, { id: 'd', title: 'D' }];
const ids = (rules) => games.filter(matcher(rules, { genres: {}, hours: {}, now: 0 })).map((g) => g.id).join('');

test('rating: at least, exactly, none', () => {
  assert.equal(ids({ rating: { min: 4 } }), 'a');
  assert.equal(ids({ rating: { min: 3 } }), 'ab');
  assert.equal(ids({ rating: { min: 3, max: 3 } }), 'b');
  assert.equal(ids({ rating: { max: 3 } }), 'b', 'a game without a rating is not a low one');
  assert.equal(ids({ rating: { none: true } }), 'cd');
});

test('platform: only the games of that console', () => {
  const list = [{ id: 'a', system: 'PlayStation 2' }, { id: 'b', system: 'PSP' }, { id: 'c' }];
  assert.deepEqual(list.filter(matcher({ system: 'PSP' }, { genres: {}, hours: {}, now: 0 })).map((g) => g.id), ['b']);
  assert.deepEqual(rulesOf({ system: null, genre: null }), {});
});

test('a rating rule of a later version is kept and ignored', () => {
  const rules = { rating: { near: 4 } };
  assert.equal(ids(rules), 'abcd');
  assert.deepEqual(splitRules(rules), { known: {}, unknown: rules });
  assert.deepEqual(rulesOf({ text: '', rating: { min: 5 } }), { rating: { min: 5 } });
});
