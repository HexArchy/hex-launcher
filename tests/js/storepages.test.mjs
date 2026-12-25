// "Launchers and accounts" in every state: nobody signed in, an ended session, several accounts, a sign-in on its way, a launcher that is missing or
// hidden, no games, many stores, Minecraft and emulators. The real pages on the mocks. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { settings } from './helpers/settings.mjs';

const { api, state, set, wait, view, rows, open, keys, focused, title } = await settings('#settings&screens&nonotes&steam&sm&itch');
const { t } = await import('../../crates/hex-app/ui/js/i18n.js');
const { platformAccounts } = await import('../../crates/hex-app/ui/js/parts/accplat.js');

const lib = await api.getLibrary();
set({ games: lib.games, launchers: lib.launchers, dlStores: await api.downloadsStores() });
const row = (key) => { const r = rows().find((x) => x.dataset.key === key); return r && { label: r.querySelector('.st-l').textContent, desc: r.querySelector('.st-d').textContent, value: r.querySelector('.st-v').textContent, kind: r.dataset.kind, el: r }; };
const infos = () => document.querySelectorAll('.st-info').map((x) => x.textContent);
const ACC = structuredClone(state.accounts.length ? state.accounts : await api.getAccounts());
/** The page with other data than the mock has; `accounts`: what differs, by store. */
async function on(page, { accounts = {}, launchers, off = [], groups } = {}) {
  await open(page);
  const list = ACC.map((a) => ({ ...a, ...(a.canSignIn ? { state: 'signedOut', displayName: null, ownedCount: null, error: null, accountId: null } : {}), ...accounts[a.source] }));
  set({ accounts: list, settings: { ...state.settings, disabledSources: off }, ...(launchers ? { launchers } : { launchers: lib.launchers }), ...(groups ? { thirdParty: groups } : {}) });
  await wait(20);
}
const store = (source, gameCount, installed = true) => ({ source, installed, gameCount });
const inn = (displayName, more) => ({ state: 'signedIn', displayName, ownedCount: 38, accountId: displayName, ...more });

test('a store says how many games it has and who plays, or what to do', async () => {
  await on('stores', { accounts: { epic: inn('KnightX'), gog: inn('Old', { state: 'expired' }), ea: { state: 'signingIn' } }, launchers: [store('steam', 11), store('epic', 1), store('ea', 0), store('gog', 2), store('riot', 1)] });
  assert.equal(row('nav-store-epic').value, 'KnightX');
  assert.equal(row('nav-store-epic').desc, '1 игра');
  assert.equal(row('nav-store-gog').value, t('acc.signInAgain'));
  assert.equal(row('nav-store-ea').value, t('st.wait'));
  assert.equal(row('nav-store-ea').desc, t('set.l.noGames'));
  assert.equal(row('nav-store-riot').value, '', 'a store without a sign-in promises none');
  assert.match(row('nav-store-steam').desc, /^11 игр, \d аккаунт/);
  assert.deepEqual(keys().slice(-2), ['add', 'lib-now']);
});

test('nobody signed in: "sign in" stands at the store and is one press on its page, with the word about the password beside it', async () => {
  await on('stores', { launchers: [store('epic', 1)] });
  assert.equal(row('nav-store-epic').value, t('acc.signIn'));
  await on('store-epic', { launchers: [store('epic', 1)] });
  assert.equal(row('add-epic').label, t('acc.signIn'));
  assert.ok(infos().some((x) => x.includes(t('acc.privacy'))));
});

test('the page of a store starts where its row points: on the sign-in, never on the switch that hides the games', async () => {
  const start = async (p, more) => { await on('stores', { launchers: [store(p, 3)], ...more }); row('nav-store-' + p).el.click(); await wait(20); return focused(); };
  assert.equal(await start('epic'), 'add-epic');
  assert.equal(await start('gog', { accounts: { gog: inn('Old', { state: 'expired' }) } }), 'acc-Old');
  assert.equal(await start('epic', { accounts: { epic: inn('KnightX') } }), 'show', 'nothing to do: the top');
  assert.equal(await start('epic', { off: ['epic'] }), 'show', 'a hidden store: to show it again');
  assert.equal(await start('riot'), 'show');
  assert.equal(await start('steam'), 'acc-' + platformAccounts('steam').find((a) => a.active).id, 'several accounts: on the one in use, the others beside it');
});

test('an account whose password Steam asks for: the word about it stands at the way to play from it', async () => {
  const steamAcc = state.steamAcc, other = { ...steamAcc.accounts.find((a) => !a.active), remembered: false };
  await on('store-steam');
  set({ steamAcc: { ...steamAcc, accounts: steamAcc.accounts.map((a) => (a.steamId === other.steamId ? other : a)) } }); await wait(20);
  row('acc-' + platformAccounts('steam').find((a) => a.steam && a.steam.steamId === other.steamId).id).el.click(); await wait(20);
  assert.equal(row('act-active').desc, t('sw.needsPw'));
  assert.ok(!row('st-pc').value.includes(t('sw.needsPw')));
  set({ steamAcc });
});

test('a sign-in on its way can be stopped, a failed one says why', async () => {
  await on('store-gog', { accounts: { gog: { state: 'signingIn' } } });
  assert.equal(row('add-gog').label, t('acc.cancel'));
  assert.equal(row('add-gog').desc, t('acc.signingIn'));
  await on('store-gog', { accounts: { gog: { error: 'sign-in-timeout' } } });
  assert.ok(infos().includes(t('acc.err.timeout')));
  assert.equal(row('add-gog').label, t('acc.signIn'));
});

test('an account opens below its store, and Back walks the same way out', async () => {
  await on('store-epic', { accounts: { epic: inn('KnightX') } });
  row('acc-KnightX').el.click(); await wait(20);
  assert.equal(title(), 'KnightX');
  assert.ok(keys().includes('act-remove') && keys().includes('act-refresh'));
  view.command('back'); await wait(20);
  assert.equal(title(), 'Epic Games');
  row('acc-KnightX').el.click(); await wait(20);
  set({ accounts: state.accounts.map((a) => (a.source === 'epic' ? { ...a, state: 'signedOut', displayName: null } : a)) }); await wait(20);
  assert.equal(title(), 'Epic Games', 'the account is gone, its page too');
  view.command('back'); await wait(20);
  assert.equal(title(), t('set.cat.stores'));
});

test('a hidden store stays in the list and says so', async () => {
  await on('stores', { off: ['epic'], launchers: [store('epic', 1)] });
  assert.equal(row('nav-store-epic').desc, t('wz.l.off'));
  await on('store-epic', { off: ['epic'], launchers: [store('epic', 1)] });
  assert.equal(row('show').el.getAttribute('aria-checked'), 'false');
  assert.equal(row('show').desc, t('st.off'));
});

test('X on a store has its own menu, one that is not on this PC has none', async () => {
  await on('stores', { accounts: { gog: inn('Old') }, launchers: [store('steam', 11)] });
  assert.equal(row('nav-store-steam').el.querySelector('.st-more').hidden, false);
  assert.equal(row('nav-store-gog').el.querySelector('.st-more').hidden, true);
});

test('a store that is not here is not in the list, a link still opens its page and offers its launcher', async () => {
  await on('stores', { launchers: [store('steam', 11), store('ubisoft', 0, false)] });
  assert.ok(!keys().includes('nav-store-ubisoft'));
  await on('store-ubisoft', { launchers: [store('steam', 11), store('ubisoft', 0, false)] });
  await wait(100);
  assert.equal(title(), 'Ubisoft');
  assert.ok(keys().includes('get-ubisoft') && !keys().includes('show'));
});

test('nothing found: one line and the two ways on', async () => {
  const { steamAcc, friendsCfg } = state;
  await on('stores', { launchers: [], groups: [] });
  set({ steamAcc: { accounts: [] }, friendsCfg: null }); await wait(20);
  assert.deepEqual(keys().filter((k) => k !== 'nav-store-emulators'), ['add', 'lib-now']);
  set({ steamAcc, friendsCfg });
});

test('twenty stores are twenty rows of one list', async () => {
  const all = ['steam', 'epic', 'ea', 'riot', 'gog', 'battlenet', 'ubisoft', 'xbox', 'itch', 'amazon', 'rockstar', 'vkplay', 'wargaming', 'lesta', 'hoyoplay', 'humble', 'indiegala', 'gamejolt', 'legacy', 'hydra'];
  await on('stores', { launchers: all.map((s, i) => store(s, i)) });
  assert.equal(keys().filter((k) => k.startsWith('nav-store-') && !/minecraft|roblox|emulators/.test(k)).length, 20);
});

test('Minecraft is a row like a store, with its launchers on one page', async () => {
  const groups = [{ id: 'minecraft', name: 'Minecraft', current: 'a', chosen: false, launchers: [{ id: 'a', name: 'A' }, { id: 'b', name: 'B', needsJava: true }] }];
  await on('stores', { launchers: [store('steam', 11), store('prism', 3)], groups });
  assert.ok(!keys().includes('nav-store-prism'), 'one Minecraft, not two');
  row('nav-store-minecraft').el.click(); await wait(250);
  set({ thirdParty: groups }); await wait(20);
  assert.equal(title(), 'Minecraft');
  assert.deepEqual(keys(), ['show', 'tpl-a', 'tpl-b']);
  assert.equal(row('tpl-b').desc, t('tp.needsJava'));
});

test('friends of a store: a switch once somebody is signed in, and it also ends "friends are off"', async () => {
  await on('store-epic', { accounts: { epic: inn('KnightX') } });
  const cfg = { enabled: false, platforms: [{ platform: 'epic', connected: true, on: false, name: 'KnightX' }] }, real = api.friendsSetConfig, asked = [];
  set({ friendsCfg: cfg }); await wait(20);
  assert.equal(row('friends').desc, t('fr.off'));
  api.friendsSetConfig = async (p) => { asked.push(p); return cfg; };
  row('friends').el.click(); await wait(20);
  api.friendsSetConfig = real;
  assert.deepEqual(asked, [{ platform: 'epic', on: true }, { enabled: true }]);
});

test('friends of one store, with friends off as a whole: the other stores stay off, as their switches said', async () => {
  await on('store-epic', { accounts: { epic: inn('KnightX') } });
  const real = api.friendsSetConfig, asked = [], platform = (platform, on, connected = true) => ({ platform, connected, on, name: 'x' });
  const start = { enabled: false, platforms: [platform('epic', true), platform('steam', true), platform('ea', false), platform('xbox', true, false)] };
  const press = async (answer) => {
    asked.length = 0;
    set({ friendsCfg: structuredClone(start) }); await wait(20);
    api.friendsSetConfig = async (p) => { asked.push(p); return answer(p); };
    row('friends').el.click(); await wait(30);
  };
  await press((p) => ({ ...state.friendsCfg, ...('enabled' in p ? p : { platforms: state.friendsCfg.platforms.map((x) => (x.platform === p.platform ? { ...x, on: p.on } : x)) }) }));
  assert.deepEqual(asked, [{ platform: 'steam', on: false }, { platform: 'epic', on: true }, { enabled: true }]);
  await press(() => Promise.reject(new Error('no')));
  assert.deepEqual(asked, [{ platform: 'steam', on: false }], 'not saved: nothing comes on');
  api.friendsSetConfig = real;
});

test('a child has nothing of this', async () => {
  const { family } = state, ask = api.familyState;
  state.family = { ...(family || {}), child: true }; api.familyState = async () => state.family;
  for (const p of ['stores', 'store-steam']) { await open(p); assert.deepEqual(keys(), [], p); }
  state.family = family; api.familyState = ask;
});

test('a store that asks for a sign-in opens on the row that signs in, not on the switch that hides its games', async () => {
  const at = () => { const r = rows().find((x) => x.classList.contains('on')); return r && r.dataset.key; };
  const here = [store('epic', 1), store('gog', 2)];
  await on('stores', { accounts: { gog: inn('Old', { state: 'expired' }) }, launchers: here });
  row('nav-store-gog').el.click(); await wait(20);
  assert.equal(at(), 'acc-Old');
  row('acc-Old').el.click(); await wait(20);
  assert.equal(at(), 'act-relogin');
  view.command('back'); view.command('back'); await wait(20);
  assert.equal(at(), 'nav-store-gog', 'Back is where it was');
  row('nav-store-epic').el.click(); await wait(20);
  assert.equal(at(), 'add-epic');
  await on('stores', { accounts: { epic: inn('KnightX') }, launchers: here });
  row('nav-store-epic').el.click(); await wait(20);
  assert.equal(at(), 'show', 'nothing to do: the page from its top');
});
