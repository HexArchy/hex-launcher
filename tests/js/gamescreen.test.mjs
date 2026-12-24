// "Screen and sound" of a game: the words for a choice, when there is a row, and the one suggestion.
import test from 'node:test';
import assert from 'node:assert/strict';
globalThis.document ??= { documentElement: {} };
globalThis.location ??= { hash: '' };
globalThis.localStorage ??= { getItem: () => null, setItem: () => {} };
const { sentence, soundName, screenLine, suggestion, screenName, shortModes, choices, takeFrom } = await import('../../crates/hex-app/ui/js/gamescreen.js');
const { setLang } = await import('../../crates/hex-app/ui/js/i18n.js');
setLang('en');

const m = (w, h, hz) => ({ w, h, hz });
const modes = [m(3840, 2160, 120), m(3840, 2160, 60), m(1920, 1080, 120), m(1920, 1080, 60)];
const tv = { id: 'tv', name: 'TV', main: false, mode: modes[1], hdr: false, modes };
const desk = { id: 'desk', name: '', main: true, mode: m(2560, 1440, 165), hdr: null, modes: [m(2560, 1440, 165)] };
const info = (over = {}) => ({ screens: [desk, tv], outputs: [], plans: [], streaming: false, pref: null, followed: true, hdrGame: false, ...over });
const onTv = { hdr: true, mode: modes[0], screen: { id: 'tv', name: 'TV' }, sound: { id: 'x', name: 'TV' } };

test('the choice is one sentence', () => {
  assert.equal(sentence(info()), null);
  assert.equal(sentence(info({ pref: {} })), null);
  assert.equal(sentence(info({ pref: onTv })), '4K, 120 Hz, HDR, on TV, sound on TV');
  assert.equal(sentence(info({ pref: { mode: m(2560, 1440, 165) } })), '2560×1440, 165 Hz');
});

test('a row only where something can be chosen and given back', () => {
  assert.equal(screenLine(info()).value, 'Leave as is');
  assert.equal(screenLine(info({ followed: false })), null);
  assert.equal(screenLine(info({ screens: [desk] })), null, 'one display with one mode');
  assert.equal(screenLine(info({ screens: [] })), null);
  assert.ok(screenLine(info({ screens: [], followed: false, pref: onTv })), 'what was chosen can be taken back');
});

test('one suggestion, only from what is known', () => {
  assert.equal(suggestion(info()), null);
  assert.equal(suggestion(info({ hdrGame: true })), null, 'this display cannot');
  assert.equal(suggestion(info({ hdrGame: true, pref: { screen: tv } })).kind, 'hdr');
  assert.equal(suggestion(info({ pref: { screen: tv } })).mode.hz, 120);
  assert.equal(suggestion(info({ pref: onTv, hdrGame: true })), null, 'all of it is chosen');
  assert.equal(suggestion(info({ pref: { screen: tv }, streaming: true })), null);
});

test('what another game has can be taken over', () => {
  const titles = { b: 'Beta', a: 'Alpha', c: 'Gamma' };
  const quiet = { plan: { id: 'power-saver', name: '' } };
  const from = (over) => takeFrom(info(over), (id) => titles[id]).map((x) => x.title);
  assert.deepEqual(from({}), []);
  assert.deepEqual(from({ others: { b: onTv, a: quiet, c: {}, gone: onTv } }), ['Alpha', 'Beta']);
  assert.equal(takeFrom(info({ others: { b: onTv } }), (id) => titles[id])[0].said, '4K, 120 Hz, HDR, on TV, sound on TV');
  assert.deepEqual(from({ others: { b: onTv, a: quiet }, pref: { ...onTv, modeOn: 'tv', screen: { id: 'tv', name: 'Television' } } }), ['Alpha'], 'the same is no choice');
});

test('displays without a name and twins are told apart', () => {
  assert.equal(screenName(info(), desk), 'Display 1');
  assert.equal(screenName(info(), tv), 'TV');
  const twin = { ...tv, id: 'tv2' };
  assert.equal(screenName(info({ screens: [tv, twin] }), twin), 'TV (2)');
});

test('a short list keeps the chosen mode', () => {
  assert.deepEqual(shortModes(modes, null), [modes[0], modes[2]]);
  assert.deepEqual(shortModes(modes, modes[3]), [modes[0], modes[3]]);
  const many = [5, 4, 3, 2, 1, 0].map((n) => m(1000 + n * 100, 800, 60));
  assert.equal(shortModes(many, many[5])[4], many[5]);
  assert.equal(choices(info({ screens: [desk] })).mode, false);
});

test('an output is called by its first name unless two share it', () => {
  const a = { id: '1', name: 'TV (NVIDIA High Definition Audio)' }, b = { id: '2', name: 'Speakers (Realtek(R) Audio)' };
  assert.equal(soundName(info({ outputs: [a, b] }), a), 'TV');
  assert.equal(soundName(info({ outputs: [a, b] }), b), 'Speakers');
  assert.equal(soundName(info({ outputs: [a, { id: '3', name: 'TV (Intel)' }] }), a), a.name);
});
