// What the idle screen may show, and that its words exist in both languages. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

Object.assign(globalThis, { devicePixelRatio: 1, innerWidth: 1280, innerHeight: 800 });

const { state } = await import('../../crates/hex-app/ui/js/state.js');
const { pictures } = await import('../../crates/hex-app/ui/js/parts/idlescreen.js');
const words = await import('../../crates/hex-app/ui/js/i18nambient.js');

const game = (id, more = {}) => ({ id, title: id, source: 'steam', installed: true, hero: `https://x/${id}.jpg`, heroes: [], ...more });

test('hidden games and their screenshots never appear, also with "show hidden" on', () => {
  state.settings.showHidden = true;
  const secret = game('secret', { hidden: true }), a = game('a'), b = game('b');
  const list = pictures([secret, a, b], secret, [{ path: 'https://x/1.png', game: secret }, { path: 'https://x/2.png', game: undefined }, { path: 'https://x/3.png', game: a }]);
  assert.ok(!list.some((x) => x.id === 'secret'));
  assert.deepEqual(list.filter((x) => x.shot).map((x) => x.id), ['a']);
  state.settings.showHidden = false;
});

test('favourites only: nothing but them, never of a hidden or an unknown game, and the usual art when none is left', () => {
  const secret = game('secret', { hidden: true }), a = game('a'), b = game('b');
  const shot = (n, g) => ({ path: `https://x/${n}.png`, game: g });
  const list = pictures([secret, a, b], b, [shot(1, secret), shot(2, undefined), shot(3, a), shot(4, a)], true);
  assert.deepEqual(list.map((x) => [x.id, x.shot]), [['a', true], ['a', true]]);
  assert.deepEqual(pictures([secret, a, b], b, [shot(1, secret)], true).map((x) => [x.id, x.shot]).sort(), [['a', false], ['b', false]]);
});

test('the art behind the current screen comes first, every game once', () => {
  const games = 'abcdefgh'.split('').map((id) => game(id));
  const list = pictures(games, games[4]);
  assert.equal(list[0].id, 'e');
  assert.equal(new Set(list.map((x) => x.id)).size, 8);
});

test('games without a picture are left out', () => assert.deepEqual(pictures([game('a', { hero: null }), game('b')], null).map((x) => x.id), ['b']));

test('both languages have the same words', () => assert.deepEqual(Object.keys(words.ru), Object.keys(words.en)));
