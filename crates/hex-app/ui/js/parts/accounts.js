// Account cards: one pure model (text + actions per AccountInfo) shared by the wizard step and the Settings page.
import { t, plural } from '../i18n.js';
import { sourceName } from '../util.js';
import { accountSignIn, accountCancel, accountSignOut, accountSync, openDownload, openLauncher } from '../actions.js';

const ERR = {
  'sign-in-timeout': 'acc.err.timeout', 'window-failed': 'acc.err.window',
  'ea-token-not-captured': 'acc.err.ea', 'ea-site-changed': 'acc.err.ea',
};
/** Backend error codes are short English diagnostics; the user gets one plain sentence. */
export const accountError = (code) => t(ERR[code] || (/sync|fetch|list/i.test(String(code)) ? 'acc.err.sync' : 'acc.err.other'));

/**
 * { name, beta, status, sub, tone, actions }. tone: 'ok' | 'warn' | 'busy' | ''.
 * actions: [{ id, label, role }] role = main (the card's button) | launcher (open / download) | aux (menu only).
 */
export function accountModel(a) {
  const st = a.state;
  const signable = a.canSignIn && st !== 'unsupported';
  const launcher = a.launcherInstalled
    ? { id: 'open', label: t('acc.openLauncher'), role: 'launcher' }
    : { id: 'download', label: t('acc.download'), role: 'launcher' };
  const name = a.displayName || '';
  let status = t('acc.out'), sub = null, tone = '';
  const actions = [];
  if (st === 'unsupported' || !signable) {
    status = t('acc.unsupported');
    actions.push({ ...launcher, role: 'main' });
  } else if (st === 'signingIn') {
    status = t('acc.signingIn'); tone = 'busy';
    actions.push({ id: 'cancel', label: t('acc.cancel'), role: 'main' });
  } else if (st === 'signedIn' || st === 'syncing') {
    const n = a.ownedCount;
    if (st === 'syncing') { status = t('acc.syncing', { name }); tone = 'busy'; }
    else { status = n == null ? t('acc.in', { name }) : t('acc.inN', { name, n, w: plural('u.game', n) }); tone = 'ok'; }
    actions.push({ id: 'signout', label: t('acc.signOut'), role: 'main' }, { id: 'sync', label: t('acc.refresh'), role: 'aux' }, launcher);
  } else if (st === 'expired') {
    status = t('acc.expired'); sub = t('acc.expiredKeep'); tone = 'warn';
    actions.push({ id: 'signin', label: t('acc.signInAgain'), role: 'main' }, { id: 'signout', label: t('acc.signOut'), role: 'aux' }, launcher);
  } else {
    if (a.error) { status = accountError(a.error); tone = 'warn'; }
    actions.push({ id: 'signin', label: t('acc.signIn'), role: 'main' }, launcher);
  }
  if (a.source === 'steam' && a.localName) sub = sub ? sub + '  ·  ' + t('acc.local', { name: a.localName }) : t('acc.local', { name: a.localName });
  return { name: sourceName(a.source), beta: !!a.beta, status, sub, tone, actions };
}

export function runAccountAction(a, id) {
  switch (id) {
    case 'signin': return accountSignIn(a.source);
    case 'cancel': return accountCancel();
    case 'signout': return accountSignOut(a.source);
    case 'sync': return accountSync(a.source);
    case 'open': return openLauncher(a.source);
    case 'download': return openDownload(a.source);
    default: return null;
  }
}

/** Structural signature of the account list (what changes the cards). */
export const accountsSig = (list) => list.map((a) => [a.source, a.state, a.displayName, a.ownedCount, a.error, a.launcherInstalled, a.localName].join(':')).join('|');

/** Stores you can sign in to come first, the "visible when installed" ones after them; launcher-bar order inside each group. */
export const sortAccounts = (list) => [...list].sort((a, b) => (b.canSignIn ? 1 : 0) - (a.canSignIn ? 1 : 0));
