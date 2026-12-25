// Settings > System: what a joined choice says of the two settings behind it, and what it stores. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { settings } from './helpers/settings.mjs';

const { open, keys } = await settings('#settings&screens&nonotes');
const { noticesNow, platiNow, artNow, storeNow, storePatch } = await import('../../crates/hex-app/ui/js/parts/systempages.js');
const { state } = await import('../../crates/hex-app/ui/js/state.js');
const { api } = await import('../../crates/hex-app/ui/js/ipc.js');
const { loadShopSettings } = await import('../../crates/hex-app/ui/js/shop.js');

test('a joined choice names what an older Hex stored', () => {
  assert.deepEqual([[false, false], [false, true], [true, false], [true, true]].map(([toast, up]) => noticesNow({ notifyUpdates: up }, { notifyToast: toast })), ['off', 'off', 'some', 'all']);
  assert.deepEqual([platiNow({ region: 'US' }), platiNow({ region: 'RU' }), platiNow({ region: 'RU', hideRiskySellers: false })], ['off', 'safe', 'all']);
  assert.deepEqual([artNow({}), artNow({ artByTitle: false }), artNow({ downloadArt: false, artByTitle: true })], ['title', 'number', 'off']);
});

test('one switch for prices and games: half of it is off and says so, a press makes both the same', () => {
  const s = { active: { gog: true, epic: true }, sources: {}, epicCatalog: false };
  assert.deepEqual(storeNow(s, 'gog'), { on: true, half: '' });
  assert.deepEqual(storeNow(s, 'epic'), { on: false, half: 'prices' });
  assert.deepEqual(storeNow({ active: { gog: false }, sources: {} }, 'gog'), { on: false, half: 'games' });
  assert.deepEqual(storePatch({ sources: { plati: true } }, 'epic', true), { sources: { plati: true, epic: true }, epicCatalog: true });
});

test('a Steam price that was switched off comes back, there is no switch for it any more', async () => {
  const { shopGetSettings, shopSetSettings } = api, sent = [];
  api.shopGetSettings = async () => ({ region: 'RU', sources: { steam: false, gog: false } });
  api.shopSetSettings = async (s) => { sent.push(s); return s; };
  await loadShopSettings();
  assert.deepEqual(sent.map((s) => s.sources), [{ steam: true, gog: false }]);
  api.shopGetSettings = async () => sent[0];
  await loadShopSettings();
  assert.equal(sent.length, 1, 'only once');
  Object.assign(api, { shopGetSettings, shopSetSettings });
  await loadShopSettings();
});

test('a system without messages, windows or a tray has no rows for them', async () => {
  const { platform } = state;
  state.platform = { ...platform, features: { ...platform.features, notifications: false, windowed: false, tray: false } };
  await open('start');
  assert.deepEqual(keys(), ['updates']);
  state.platform = platform;
  await open('start');
  assert.deepEqual(keys(), ['auto', 'start', 'tray', 'notices']);
});

test('how many copies of saves are kept is one setting for all games, and says so where all copies are', async () => {
  await open('backups');
  assert.deepEqual(keys().slice(0, 3), ['bk-make', 'saves', 'keep']);
  await api.savesSet({ keep: 10 });
  assert.equal((await api.savesSettings()).keep, 10);
  assert.equal((await api.savesInfo('gog:1')).keep, 10);
  await api.savesSet({ keep: 5 });
});

test('friends are one consent: it comes with the switch and goes with it, and the card is a switch of its own', async () => {
  const { switchFriends, loadFriendsCfg } = await import('../../crates/hex-app/ui/js/friends.js');
  const { setSocial } = await import('../../crates/hex-app/ui/js/social.js');
  const cfg = () => { const c = state.friendsCfg; return [c.enabled, c.social, c.announce]; };
  await loadFriendsCfg();
  assert.deepEqual(cfg(), [false, false, false]);
  await open('net');
  assert.ok(!keys().includes('social'), 'nothing to say about friends that are off');
  await switchFriends(true);
  assert.deepEqual(cfg(), [true, true, false], 'nothing shows itself before its own switch');
  await open('net');
  assert.deepEqual(keys().slice(0, 3), ['master', 'social', 'art']);
  await setSocial({ on: true, announce: true });
  assert.deepEqual(cfg(), [true, true, true]);
  await switchFriends(false);
  assert.deepEqual(cfg(), [false, false, false]);
});
