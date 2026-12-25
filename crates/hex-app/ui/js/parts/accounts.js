// Account cards: one pure model (text + actions per AccountInfo) shared by the wizard step and the Settings page.
import { t, plural } from '../i18n.js';
import { sourceName, byLauncherOrder } from '../util.js';
import { focusedButton } from '../dom.js';
import { state, launcherFound, launcherInfo } from '../state.js';
import { setupRow } from '../getlauncher.js';
import { downloadLabel } from '../downloads.js';
import { accountSignIn, accountCancel, accountSignOut, accountSync, openDownload, openLauncher } from '../actions.js';
import { openMenu } from './menu.js';

const ERR = {
  'sign-in-timeout': 'acc.err.timeout', 'session-timeout': 'acc.err.timeout', 'window-failed': 'acc.err.window',
  'ea-token-not-captured': 'acc.err.ea', 'ea-site-changed': 'acc.err.ea',
  'butler-failed': 'acc.err.butler', 'network': 'acc.err.network', 'rate-limited': 'acc.err.rate', 'sync-partial': 'acc.err.partial', 'profile-locked': 'acc.err.locked',
  'session-expired': 'acc.err.expired', 'sign-in-failed': 'acc.err.signin', 'sync-failed': 'acc.err.sync', 'io': 'acc.err.sync',
};
/** Backend error codes are short diagnostics (`AccError::code` and the app's own); the user gets one plain sentence. */
export const accountError = (code) => t(ERR[code] || (/sync|fetch|list/i.test(String(code)) ? 'acc.err.sync' : 'acc.err.other'));

/**
 * { name, beta, status, sub, tone, actions }. tone: 'ok' | 'warn' | 'busy' | ''.
 * actions: [{ id, label, role }] role = main (the card's button) | launcher (open / download) | aux (menu only).
 */
export const setupLabel = (source) => { const d = setupRow(); return d && d.source === source && !['done', 'failed'].includes(d.state) ? downloadLabel(d) : ''; };
export function accountModel(a) {
  const st = a.state;
  const signable = a.canSignIn && st !== 'unsupported';
  const launcher = a.launcherInstalled
    ? { id: 'open', label: t('acc.openLauncher'), role: 'launcher' }
    : { id: 'download', label: setupLabel(a.source) || t('acc.download'), role: 'launcher' };
  const name = a.displayName || '';
  let status = t('acc.out'), sub = null, tone = '';
  const actions = [];
  if (st === 'unsupported' || !signable) {
    status = t(a.launcherInstalled ? 'acc.noNeed' : 'gl.missing');
    actions.push({ ...launcher, role: 'main' });
  } else if (st === 'signingIn') {
    status = t('acc.signingIn'); tone = 'busy';
    actions.push({ id: 'cancel', label: t('acc.cancel'), role: 'main' });
  } else if (st === 'signedIn' || st === 'syncing') {
    const n = a.ownedCount;
    if (st === 'syncing') { status = t('acc.syncing', { name }); tone = 'busy'; }
    else { status = n == null ? t('acc.in', { name }) : t('acc.inN', { name, n, w: plural('u.game', n) }); tone = 'ok'; }
    // the harmless action is the card's button and the first menu item; signing out is last and always asks first
    if (st !== 'syncing') actions.push({ id: 'sync', label: t('acc.refresh'), role: 'main' });
    actions.push(launcher, { id: 'signout', label: t('acc.signOut'), role: 'aux' });
    if (a.error && st !== 'syncing' && !(a.error === 'network' && state.offline)) { sub = accountError(a.error); if (a.error !== 'sync-partial') tone = 'warn'; }
  } else if (st === 'expired') {
    status = t('acc.expired'); sub = t('acc.expiredKeep'); tone = 'warn';
    actions.push({ id: 'signin', label: t('acc.signInAgain'), role: 'main' }, { id: 'sync', label: t('acc.refresh'), role: 'aux' }, launcher, { id: 'signout', label: t('acc.signOut'), role: 'aux' });
  } else {
    if (a.error) { status = accountError(a.error); tone = 'warn'; }
    actions.push({ id: 'signin', label: t('acc.signIn'), role: 'main' }, launcher);
  }
  if (a.source === 'steam' && a.localName) sub = sub ? sub + '  ·  ' + t('acc.local', { name: a.localName }) : t('acc.local', { name: a.localName });
  return { name: sourceName(a.source), beta: !!a.beta, status, sub, tone, actions };
}

/** There is a sign that the user has this store: an account, its launcher, or games from it. */
export const usesStore = (a) => !!a.launcherInstalled || !['signedOut', 'unsupported'].includes(a.state) || launcherFound(launcherInfo(a.source));

/** Signing out deletes the key and the owned list: it asks first, "Cancel" is the pre-selected item. */
function confirmSignOut(a, anchor) {
  openMenu(anchor || focusedButton(), [
    { label: t('acc.cancel'), run: () => {} },
    { label: t('acc.signOutOf', { name: sourceName(a.source) }), run: () => accountSignOut(a.source) },
  ]);
}

export function runAccountAction(a, id, anchor) {
  switch (id) {
    case 'signin': return accountSignIn(a.source);
    case 'cancel': return accountCancel();
    case 'signout': return confirmSignOut(a, anchor);
    case 'sync': return accountSync(a.source);
    case 'open': return openLauncher(a.source);
    case 'download': return openDownload(a.source);
    default: return null;
  }
}

/** Structural signature of the account list (what changes the cards). */
export const accountsSig = (list) => list.map((a) => [a.source, a.state, a.displayName, a.ownedCount, a.error, a.launcherInstalled, a.localName, setupLabel(a.source)].join(':')).join('|');

/** Launcher-bar order, the same as Settings > Launchers and the wizard. */
export const sortAccounts = (list) => byLauncherOrder(list);
