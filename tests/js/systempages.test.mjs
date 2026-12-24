// Settings > System: what a joined choice says of the two settings behind it, and what it stores. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { settings } from './helpers/settings.mjs';

const { open, keys } = await settings('#settings&screens&nonotes');
const { noticesNow, platiNow, artNow, socialNow, storeNow, storePatch } = await import('../../crates/hex-app/ui/js/parts/systempages.js');
const { state } = await import('../../crates/hex-app/ui/js/state.js');
const { api } = await import('../../crates/hex-app/ui/js/ipc.js');
const { loadShopSettings } = await import('../../crates/hex-app/ui/js/shop.js');

test('a joined choice names what an older Hex stored', () => {
  assert.deepEqual([[false, false], [false, true], [true, false], [true, true]].map(([toast, up]) => noticesNow({ notifyUpdates: up }, { notifyToast: toast })), ['off', 'off', 'some', 'all']);
  assert.deepEqual([platiNow({ region: 'US' }), platiNow({ region: 'RU' }), platiNow({ region: 'RU', hideRiskySellers: false })], ['off', 'safe', 'all']);
  assert.deepEqual([artNow({}), artNow({ artByTitle: false }), artNow({ downloadArt: false, artByTitle: true })], ['title', 'number', 'off']);
  assert.deepEqual([socialNow({ social: false, announce: true }), socialNow({ social: true }), socialNow({ social: true, announce: true })], ['off', 'on', 'card']);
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
