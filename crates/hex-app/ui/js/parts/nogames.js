// No game at all: what an empty Home and an empty Library say, and the first thing to do about it. Its buttons are nolauncher.js, loaded when pressed.
import { t } from '../i18n.js';
import { state, isChild, launcherInfo, settingsFrom } from '../state.js';
import { byLauncherOrder } from '../util.js';
import { loadAccounts } from '../actions.js';
import { childEmpty } from '../family.js';

const later = (act) => () => import('./nolauncher.js').then((m) => m[act]()).catch((e) => console.error(e));

/**
 * Launchers are here and nobody is signed in: [page, row] of the settings to begin with. Their games would come with the sign-in, another launcher brings
 * none. One store: its page, on the row that signs in. Several: their list. There Steam names who plays on this PC, so the focus goes to one that says "Sign in".
 */
function whereToSignIn() {
  if (state.accounts.some((a) => ['signedIn', 'syncing', 'expired', 'signingIn'].includes(a.state))) return null;
  const can = state.accounts.filter((a) => a.canSignIn && a.state === 'signedOut' && (launcherInfo(a.source) || {}).installed);
  if (!can.length) return null;
  if (can.length === 1) return ['store-' + can[0].source, 'add-' + can[0].source];
  return ['stores', 'nav-store-' + byLauncherOrder(can, (a) => a.source).find((a) => a.source !== 'steam').source];
}

let asked = false;
/** For emptyState(). Drawn again when `accounts` changes: they are read only now, a start with games does not need them. */
export function noGames() {
  if (isChild()) return childEmpty();
  if (!asked) { asked = true; loadAccounts(); }
  const at = whereToSignIn(), add = { label: t('cg.add'), run: later('addGame') };
  if (at) return { title: t('home.empty'), hint: t('nl.signInHint'), acts: [{ label: t('nl.signIn'), run: () => settingsFrom(...at) }, add] };
  return { title: t('home.empty'), hint: t('home.emptyHint'), acts: [{ label: t('nl.install'), run: later('installLauncher') }, add] };
}
