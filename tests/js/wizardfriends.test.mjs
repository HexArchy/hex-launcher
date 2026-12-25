// The setup and the consent to invitations: a sign-in on its page of friends switches them on before the page is left. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { app } from './helpers/dom.mjs';
import { settings } from './helpers/settings.mjs';

const { state, set, wait } = await settings('#home&nofacc&nonotes&nowait');
const { mountWizard } = await import('../../crates/hex-app/ui/js/views/wizard.js');
const { setFriendsCfg, xboxSignOut } = await import('../../crates/hex-app/ui/js/friends.js');
const root = document.createElement('div');
app.append(root);
mountWizard(root);
const until = async (what, ok) => { for (let i = 0; i < 200 && !ok(); i++) await wait(50); assert.ok(ok(), what); };
const press = (k) => { const b = root.querySelectorAll('.wz-f').find((x) => x.dataset.k === k); assert.ok(b, 'no button ' + k); b.click(); };
const cfg = () => [state.friendsCfg.enabled, state.friendsCfg.social];
const open = async () => { set({ overlay: null }); await wait(5); set({ wizardStart: 'friends', overlay: 'wizard' }); await wait(100); };
/** From the page of friends to the end of the setup. */
async function through() {
  const has = (k) => root.querySelectorAll('.wz-f').some((x) => x.dataset.k === k);
  press('next');
  for (let i = 0; i < 6 && !has('finish'); i++) { await wait(60); if (!has('finish')) press(has('next') ? 'next' : 'skip'); }
  await wait(600);   // the last page writes what was chosen
}

test('friends that a sign-in on the page switched on are agreed to with it; whoever had them on before is still asked', async () => {
  await setFriendsCfg({ enabled: false });
  await open();
  press('f-xbox');
  await until('signed in', () => state.friendsCfg.platforms.some((p) => p.connected) && state.friendsCfg.enabled);
  assert.deepEqual(cfg(), [true, false], 'the sign-in alone is no consent');
  await wait(100);
  await through();
  assert.deepEqual(cfg(), [true, true]);

  await setFriendsCfg({ enabled: false }); await setFriendsCfg({ enabled: true });   // as an older Hex left it
  await open(); await through();
  assert.deepEqual(cfg(), [true, false]);
  await xboxSignOut();
});

test('the pages of "more": Back leads to the row of the menu, or to the search that opened them', async () => {
  const leave = async (wizardMore) => { set({ overlay: null }); await wait(5); set({ overlay: 'wizard', wizardMore }); await wait(100); press('back'); await wait(20); return state.overlay; };
  assert.equal(await leave(true), 'settings');
  assert.equal(await leave('search'), null, 'the search comes back by itself');
  set({ overlay: null }); await wait(5);
});

test('an Xbox session that could not be removed is told, on signing out and on signing in', async () => {
  const { api } = await import('../../crates/hex-app/ui/js/ipc.js');
  const { xboxSignIn } = await import('../../crates/hex-app/ui/js/friends.js');
  const { t } = await import('../../crates/hex-app/ui/js/i18n.js');
  const box = document.createElement('div'); box.setAttribute('id', 'toast'); document.body.append(box);
  const said = () => box.textContent, was = [api.friendsXboxSignIn, api.friendsXboxSignOut];
  api.friendsXboxSignIn = api.friendsXboxSignOut = () => Promise.reject('profile-locked');
  for (const act of [xboxSignOut, xboxSignIn]) {
    await act();
    assert.ok(said().includes(t('acc.err.locked')), act.name + ': ' + said());
  }
  [api.friendsXboxSignIn, api.friendsXboxSignOut] = was;
});
