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
/** The other screens in the menu. */
const SCREENS = ['nav-whatplay', 'nav-stats', 'nav-media', 'nav-notifications'];
/** Pages that were cut out of the pages above or hold them, so their entry is new and the rows are not. */
const NEW = ['screen', 'system', 'region', 'start', 'backups', 'net'];
/** The row that leads to a page is no new thing either. */
const WAYS = ['nav-home', 'nav-region', 'nav-start', 'about'];

test('the menu and the settings of a child have the entries they had', async () => {
  await open(null);
  assert.deepEqual(keys().sort(), [...SCREENS].sort());
  await open('root');
  assert.deepEqual(keys(), ['nav-profiles', 'nav-pictures', 'nav-screen', 'nav-gamepad', 'nav-system']);
});

test('every page of a child has its rows and no other', async () => {
  const want = {}, have = {};
  for (const [page, rows] of Object.entries(SAW)) for (const key of (rows || '').split(' ').filter(Boolean)) {
    const to = arrive(page, key);
    (want[to.page] ||= []).push(to.key);
  }
  for (const page of [...Object.keys(SAW), ...NEW]) {
    if (SAW[page] === null || arrive(page).page !== page) continue;
    await open(page);
    const k = keys().filter((x) => !x.startsWith('note-') && !WAYS.includes(x) && !(page === 'region' && x === 'lang'));   // the list of the languages, now one row
    if (k.length) have[page] = k.sort();
  }
  for (const k in want) want[k] = [...new Set(want[k])].sort();   // two old rows may be one now
  assert.deepEqual(have, want);
});
