// The minute before a planned sleep takes every input for itself, and the words of the area. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

const { idleInput, guardInput } = await import('../../crates/hex-app/ui/js/parts/idle.js');
const { noteText } = await import('../../crates/hex-app/ui/js/system.js');
const { updateFact } = await import('../../crates/hex-app/ui/js/downloads.js');
const { canReturn } = await import('../../crates/hex-app/ui/js/gamereturn.js');
const { leftText } = await import('../../crates/hex-app/ui/js/parts/timeleft.js');
const { state } = await import('../../crates/hex-app/ui/js/state.js');
const { t } = await import('../../crates/hex-app/ui/js/i18n.js');
const words = await import('../../crates/hex-app/ui/js/i18ndlwake.js');

test('an input that stops the countdown does nothing else, the next one is free again', () => {
  let stopped = 0;
  assert.equal(idleInput(), false);
  guardInput(() => { stopped++; guardInput(null); });
  assert.equal(idleInput(true), true);
  assert.equal(idleInput(true), false);
  assert.equal(stopped, 1);
});

test('a finished download is told with its name, a hidden game without one', () => {
  const say = (title, body = '') => noteText({ kind: 'done', title, body });
  assert.ok(say('Hades').includes('Hades') && !say('Hades').includes('{'));
  assert.match(say('Hades', '2'), /Hades.*2/);
  for (const s of [say(''), say('', '3')]) assert.ok(s.length > 5 && !/[{}]/.test(s), s);
});

test('an update stands in the place of the size, with the numbers the store gives', () => {
  const GB = 1024 ** 3, g = { id: 'steam:1', source: 'steam', installed: true };
  const fact = (d, game = g) => { state.downloads = { active: d ? [{ id: 'steam:1', source: 'steam', kind: 'update', state: 'queued', ...d }] : [], recent: [] }; return updateFact(game); };
  assert.equal(fact(null), null);
  assert.equal(fact({ kind: 'move', state: 'downloading' }), null);
  assert.match(fact({ bytesTotal: 5 * GB, bytesDone: 0.8 * GB }).value, /^4[.,]2/);
  assert.equal(fact({}).value, t('upn.before'), 'Epic says that there is one, not how large');
  assert.match(fact({ state: 'downloading', etaSecs: 740 }).value, /12/);
  assert.match(fact({ state: 'downloading', bytesDone: GB, bytesTotal: 4 * GB }).value, /25/);
  assert.equal(fact({}, { ...g, installed: false }), null);
  state.running = { 'steam:1': 'running' };
  assert.equal(fact({}), null, 'the game runs already');
  state.running = {};
});

test('the button leads back only to a running game whose window is known', () => {
  state.running = { 'steam:1': 'running', 'steam:2': 'launching' };
  assert.equal(canReturn('steam:1'), false);
  state.gameWindows = { 'steam:1': true, 'steam:2': true };
  assert.deepEqual([canReturn('steam:1'), canReturn('steam:2'), canReturn('steam:3')], [true, false, false]);
  state.running = {}; state.gameWindows = {};
});

test('only a child with a limit sees what is left', () => {
  const as = (left, child = true, why = 'day') => { state.family = { child, profile: 'p2', children: { p2: { left, why } } }; return leftText(); };
  assert.match(as(42), /42/);
  assert.equal(as(0), t('fam.no.day'));
  assert.equal(as(0, true, 'evening'), t('fam.no.evening'));   // the same words as in the question
  assert.equal(as(null), '');
  assert.equal(as(42, false), '');
  state.family = null;
});

test('a dropped plan is told with its reason', () => {
  for (const title of ['sleep', 'shutdown']) for (const body of ['game', 'step', 'writing', 'refused']) assert.doesNotMatch(noteText({ kind: 'stayed', title, body }), /[{}]|note\./);
});

test('both languages have the same words', () => assert.deepEqual(Object.keys(words.ru), Object.keys(words.en)));
