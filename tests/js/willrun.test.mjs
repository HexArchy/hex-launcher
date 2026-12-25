// The sentence of "will it run here" (js/parts/willrun.js): which one is said, and when it is said before installing.
import test from 'node:test';
import assert from 'node:assert/strict';
globalThis.document ||= { documentElement: {} };   // setLang marks the page
const { setLang } = await import('../../crates/hex-app/ui/js/i18n.js');
const { fitText, fitWarning } = await import('../../crates/hex-app/ui/js/parts/willrun.js');

const fit = (level, parts = [], more = {}) => ({ verdict: level && { level, parts, fine: [], need: null, have: null }, strange: [], newer: [], via: null, tier: null, rated: null, valve: null, firmware: null, wont: false, ...more });

test('a part newer than the tables is a "probably", never a promise or a "too weak"', () => {
  setLang('en');
  for (const level of ['well', 'enough', 'below']) assert.match(fitText(fit(level, level === 'below' ? ['memory'] : [], { newer: ['graphics'] })), /^Probably runs/);
  assert.match(fitText(fit('partly', ['graphics'], { newer: ['graphics'] })), /hard to compare/);
  assert.equal(fitText(fit('well')), 'Runs well on this PC');
  setLang('ru');
  assert.match(fitText(fit('enough', [], { newer: ['processor'] })), /^Скорее всего пойдёт/);
});

test('before installing only a warning is said', () => {
  setLang('en');
  for (const level of ['well', 'enough', 'below', 'partly', 'unsure']) assert.equal(fitWarning(fit(level, ['graphics'])), null, level);
  assert.equal(fitWarning({ ...fit('no', ['memory'], { wont: true }), verdict: { level: 'no', parts: ['memory'], need: 12, have: 8 } }), 'Needs 12 GB of memory, this PC has 8');
  assert.equal(fitWarning(null), null, 'nothing is known about the game');
  assert.equal(fitWarning(fit('no', ['disk'])), null, 'the drives say that themselves');
  assert.equal(fitWarning(fit(null, [], { via: 'crossover', tier: 'gold' })), null);
  assert.match(fitWarning(fit(null, [], { via: 'crossover' })), /only through CrossOver/);
  assert.equal(fitWarning(fit(null, [], { via: 'proton' })), null);
});

test('Linux: a game kept out by its anti-cheat says so, unless this PC is too weak anyway', () => {
  setLang('en');
  const all = fit('well', [], { via: 'proton', tier: 'borked', antiCheat: 'all', wont: true }), online = fit('well', [], { via: 'proton', tier: 'gold', antiCheat: 'online' });
  assert.match(fitText(all), /anti-cheat does not work on Linux/);
  assert.match(fitText(online), /No online play from Linux/);
  assert.equal(fitWarning(all), fitText(all));
  assert.equal(fitWarning(online), fitText(online), 'said before installing too');
  assert.match(fitText({ ...online, rated: 'deck', valve: 1 }), /^Not supported on Steam Deck/);
  const weak = { ...online, wont: true, verdict: { level: 'no', parts: ['memory'], need: 12, have: 8 } };
  assert.equal(fitWarning(weak), 'Needs 12 GB of memory, this PC has 8');
  const full = { ...online, verdict: { level: 'no', parts: ['disk'], need: 90, have: 8 } };
  assert.match(fitWarning(full), /anti-cheat/);
});

test('Valve\'s rating: the Deck, the Steam Machine and SteamOS each in their own words', () => {
  setLang('en');
  const rated = (on, valve, more = {}) => fitText(fit(null, [], { via: 'proton', rated: on, valve, ...more }));
  assert.equal(rated('deck', 3), 'Verified for Steam Deck');
  assert.equal(rated('machine', 2), 'Playable on Steam Machine, with some limits');
  assert.equal(rated('steamos', 2), 'Works on SteamOS', 'the best rating there is');
  assert.equal(rated('steamos', 3), 'Works on SteamOS');
  assert.equal(rated('steamos', 1), 'Not supported on SteamOS');
  for (const on of ['machine', 'steamos']) assert.match(rated(on, 1, { antiCheat: 'online' }), /anti-cheat blocks Linux$/);
  const weak = { level: 'no', parts: ['memory'], need: 12, have: 8 };
  assert.match(rated('steamos', 2, { verdict: weak, wont: true }), /^Needs 12 GB of memory/, 'nobody tried this computer');
  // a game with a Linux version: how well the parts do says more
  assert.equal(fitText(fit('well', [], { rated: 'steamos', valve: 2 })), 'Runs well on this PC');
  assert.equal(fitText(fit('unsure', [], { rated: 'steamos', valve: 2 })), 'Works on SteamOS');
  assert.equal(fitText(fit('well', [], { rated: 'steamos', valve: 1, wont: true })), 'Not supported on SteamOS');
});

test('Secure Boot or a TPM that is off: after a part that is too weak, before everything else, and before installing', () => {
  setLang('en');
  const off = fit('well', [], { firmware: 'secureBoot', newer: ['graphics'] });
  assert.equal(fitText(off), 'The game needs Secure Boot, and it seems to be off here');
  assert.equal(fitWarning(off), fitText(off));
  assert.match(fitText(fit(null, [], { firmware: 'tpm' })), /TPM 2\.0, and it seems/);
  const weak = { ...off, wont: true, verdict: { level: 'no', parts: ['memory'], need: 12, have: 8 } };
  assert.match(fitWarning(weak), /^Needs 12 GB of memory/);
  assert.match(fitText({ ...off, verdict: { level: 'no', parts: ['disk'], need: 60, have: 8 } }), /Secure Boot/, 'room can be made');
});
