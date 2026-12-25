// The rating rule of the library filter and of smart collections. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { matcher, rulesOf, needsData, splitRules } from '../../crates/hex-app/ui/js/rules.js';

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

test('good for: only what is known to fit; an unknown game is left out, and an unknown value is no rule', () => {
  const list = [{ id: 'a' }, { id: 'b' }, { id: 'c' }], goodFor = { a: { pad: true, sofa: false }, b: { pad: false } };
  const hits = (v) => list.filter(matcher({ goodFor: v }, { genres: {}, hours: {}, goodFor, now: 0 })).map((g) => g.id).join('');
  assert.equal(hits('pad'), 'a');
  assert.equal(hits('sofa'), '');
  assert.deepEqual(rulesOf({ goodFor: 'pad' }), { goodFor: 'pad' });
  assert.deepEqual(rulesOf({ goodFor: 'constructor' }), {});
  assert.equal(needsData({ goodFor: 'lang' }), true);
});

test('store: a game owned in two stores is a game of both, whichever copy starts', () => {
  const list = [{ id: 'a', source: 'steam', copies: [{ source: 'steam' }, { source: 'gog' }] }, { id: 'b', source: 'gog' }, { id: 'c', source: 'steam' }];
  const hits = (source) => list.filter(matcher({ source }, { genres: {}, hours: {}, now: 0 })).map((g) => g.id).join('');
  assert.deepEqual([hits('gog'), hits('steam'), hits('epic')], ['ab', 'ac', '']);
});

test('games by how they run on a Mac', () => {
  const how = { a: 'native', b: 'crossover', c: 'no' }, list = ['a', 'b', 'c', 'd'].map((id) => ({ id }));
  const hits = (v, mac) => list.filter(matcher({ mac: v }, { mac })).map((g) => g.id).join('');
  const run = (g) => how[g.id] || null;
  assert.deepEqual([hits('native', run), hits('crossover', run), hits('maybe', run), hits('native')], ['a', 'b', '', '']);
  assert.equal(hits('no such', run), 'abcd', 'a value of another build is ignored');
});
