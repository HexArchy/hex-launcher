// A child sees in the settings exactly the rows it saw on 24 December 2026, wherever they stand by now: sorting the settings anew neither gives
// a child something new nor takes a row away. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { settings } from './helpers/settings.mjs';

const { open, keys } = await settings('#settings&screens&nonotes&steam&sm&child');
const { arrive } = await import('../../crates/hex-app/ui/js/ways.js');

const SAW = {
  home: null, language: null,   // not rows of the settings: the arranging screen, the list of the languages
  pictures: 'theme accent idle',
  window: 'fs start scale edges text contrast read motion',
  gamepad: 'try confirm dead vib sounds light',
  profiles: 'pf-default pf-p1 pf-p2',
  notifications: '',
};
/** Entries of the menu that are no page of the settings. */
const SCREENS = ['nav-whatplay', 'nav-stats', 'quit'];
/** Pages that were cut out of one of the pages above, so their entry is new and their rows are not. */
const CUT_OUT = ['screen'];

test('the menu of a child has the entries it had', async () => {
  await open(null);
  assert.deepEqual(keys().sort(), [...SCREENS, ...[...Object.keys(SAW), ...CUT_OUT].map((p) => 'nav-' + p)].sort());
});

test('every page of a child has its rows and no other', async () => {
  const want = {}, have = {};
  for (const [page, rows] of Object.entries(SAW)) for (const key of (rows || '').split(' ').filter(Boolean)) {
    const to = arrive(page, key);
    (want[to.page] ||= []).push(to.key);
  }
  for (const page of [...Object.keys(SAW), ...CUT_OUT]) {
    if (SAW[page] === null) continue;
    await open(page);
    const k = keys().filter((x) => !x.startsWith('note-'));
    if (k.length) have[page] = k.sort();
  }
  for (const k in want) want[k].sort();
  assert.deepEqual(have, want);
});
