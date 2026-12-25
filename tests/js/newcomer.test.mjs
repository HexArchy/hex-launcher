// What somebody meets in the first minutes: the dot on the gear leads to what it announces, a launcher that is here is not called missing,
// a game added by hand carries no "+". The real views on the mocks. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { app } from './helpers/dom.mjs';
import { settings } from './helpers/settings.mjs';

const { state, set, wait, open, focused } = await settings('#home&screens&nonotes&offer');
const { t } = await import('../../crates/hex-app/ui/js/i18n.js');
const { mountTopbar } = await import('../../crates/hex-app/ui/js/parts/topbar.js');
const { offerAtStart, offerDot } = await import('../../crates/hex-app/ui/js/parts/places.js');
const { accountModel } = await import('../../crates/hex-app/ui/js/parts/accounts.js');
const { cellFor } = await import('../../crates/hex-app/ui/js/views/grid.js');

test('the dot on the gear stays until its row was seen, and the gear leads there', async () => {
  const bar = document.createElement('div');
  app.append(bar); mountTopbar(bar);
  const gear = async () => { set({ overlay: null }); await wait(5); bar.querySelectorAll('button').find((b) => b.getAttribute('aria-label') === t('set.title')).click(); await wait(250); };
  set({ settings: { ...state.settings, setupOffer: 'new' } }); offerAtStart();
  await open('root');
  assert.ok(offerDot(), 'the settings do not show the row');
  await gear();
  assert.equal(focused(), 'offer');
  assert.ok(!offerDot());
  await gear();
  assert.equal(focused(), 'nav-stores', 'afterwards the gear opens the settings');
});

test('a store without a sign-in: only a launcher that is missing is called missing', () => {
  const says = (launcherInstalled) => accountModel({ source: 'riot', state: 'unsupported', canSignIn: false, launcherInstalled }).status;
  assert.equal(says(true), t('acc.noNeed'));
  assert.equal(says(false), t('gl.missing'));
});

test('a tile names the store of its game, and nothing for a game added by hand', () => {
  const mark = (g) => !!cellFor({ id: 'x', title: 'X', installed: true, ...g }, { showSource: true }).querySelector('.lmark');
  assert.ok(mark({ source: 'epic' }) && mark({ source: 'custom', addon: 'a' }));
  assert.ok(!mark({ source: 'custom' }));
});
