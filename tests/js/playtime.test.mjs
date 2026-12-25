// What the game page says about play time. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';

globalThis.localStorage ??= { getItem: () => null, setItem() {} };
globalThis.location ??= { hash: '', search: '' };
const { playtimeInfo, fmtLast, sourceApp, sourceName } = await import('../../crates/hex-app/ui/js/util.js');

const g = (source, more = {}) => ({ source, playtimeSecs: 0, lastPlayed: null, ...more });

test('a launcher that does not count: no time and no date rather than "never"', () => {
  for (const s of ['ea', 'ubisoft', 'battlenet', 'xbox', 'rockstar']) {
    assert.equal(playtimeInfo(g(s)).text, '', s);
    assert.equal(fmtLast(g(s)), '', s);
  }
});

test('a launcher that always counts says so', () => {
  assert.notEqual(playtimeInfo(g('steam')).text, '');
  assert.notEqual(fmtLast(g('steam')), '');
});

test('time that was counted is shown', () => {
  assert.notEqual(playtimeInfo(g('ea', { playtimeSecs: 600, playtimeFrom: 'store' })).text, '');
});

test('on Linux the games of Epic, GOG and Amazon are opened by Heroic, and the button says so', () => {
  for (const s of ['epic', 'gog', 'amazon', 'heroic']) assert.equal(sourceApp(s, true), 'Heroic Games Launcher', s);
  assert.deepEqual([sourceApp('epic', false), sourceApp('gog', false), sourceApp('steam', true), sourceName('epic')], ['Epic Games Launcher', 'GOG Galaxy', 'Steam', 'Epic Games']);
});
