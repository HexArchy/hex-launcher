// An empty Home and an empty Library: signing in comes first where a store is here and nobody is signed in, else a launcher. Run: npm test (node only).
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

const { setInterval: every } = globalThis;
globalThis.setInterval = (...a) => every(...a).unref();   // what the pages repeat does not keep the test running

const ui = '../../crates/hex-app/ui/js/';
const { state, set } = await import(ui + 'state.js');
const { t } = await import(ui + 'i18n.js');
const { noGames } = await import(ui + 'parts/nogames.js');

const acc = (source, st = 'signedOut', more = {}) => ({ source, state: st, canSignIn: true, ...more });
const first = (accounts, here) => { Object.assign(state, { accounts, launchers: here.map((source) => ({ source, installed: true, gameCount: 0 })), overlay: null, overlayAt: null }); return noGames().acts; };

test('launchers are here and nobody is signed in: the first button leads to where Hex can sign in', async () => {
  const acts = first([acc('steam'), acc('gog'), acc('epic'), acc('riot', 'unsupported', { canSignIn: false })], ['steam', 'riot', 'gog', 'epic']);
  assert.deepEqual(acts.map((a) => a.label), [t('nl.signIn'), t('cg.add')]);
  acts[0].run();
  assert.equal(state.overlay, 'settings');
  assert.equal(state.overlayAt.page, 'stores');
  assert.equal(state.overlayAt.key, 'nav-store-epic', 'the first of them that says "Sign in"');
  first([acc('steam'), acc('gog')], ['steam'])[0].run();
  assert.deepEqual([state.overlayAt.page, state.overlayAt.key], ['store-steam', 'add-steam'], 'one store: straight to its sign-in');
  set({ overlay: null });
});

test('no store to sign in to, or somebody is signed in already: a launcher to install', () => {
  for (const [accounts, here] of [[[], ['steam']], [[acc('epic')], []], [[acc('epic')], ['riot']], [[acc('epic'), acc('gog', 'signedIn')], ['epic', 'gog']], [[acc('epic', 'expired')], ['epic']]]) {
    assert.deepEqual(first(accounts, here).map((a) => a.label), [t('nl.install'), t('cg.add')]);
  }
});

test('a child is told what it always was', () => {
  state.family = { child: true };
  assert.equal(noGames().title, t('fam.empty'));
  state.family = null;
});
