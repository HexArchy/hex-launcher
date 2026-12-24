// Settings > Accounts rows: a list of platforms, each opening into its accounts, and a screen per account.
// The Steam client login of this PC (loginusers.vdf) and the store sign-in are merged into one person by SteamID64.
// The other platforms have one account each, keyed by their account id. Steam passwords are never handled here.
// This is the model; the view only draws it.
import { t, plural } from '../i18n.js';
import { state, feature, launcherInfo } from '../state.js';
import { sourceName, sourceApp, byLauncherOrder } from '../util.js';
import { steamList, switchSteam, forgetSteam } from '../steam.js';
import { accountSignIn, accountCancel, accountSync, accountSignOut, openLauncher, openDownload } from '../actions.js';
import { xboxSignIn, xboxCancel, xboxSignOut } from '../friends.js';
import { accountError, setupLabel } from './accounts.js';
import { lacksLauncher, lacksRow, offerOf, offerLabel } from '../getlauncher.js';
import { openMenu } from './menu.js';
import { awayRows } from './rows.js';

/** The platforms of the page, in the one launcher order. */
export const ACC_PLATFORMS = byLauncherOrder(['steam', 'ea', 'epic', 'gog', 'ubisoft', 'battlenet', 'xbox', 'riot', 'itch'], (p) => p);

const games = (n) => t('acc.games', { n, w: plural('u.game', n) });
const gamesPc = (n) => t('acc.gamesPc', { n, w: plural('u.game', n) });
/** "119 игр · 9 на этом ПК": the store list and what is installed here, in one line. */
const gamesBoth = (n, pc) => t('acc.gamesBoth', { n, w: plural('u.game', n), p: pc });

const signedIn = (a) => !!a && (a.state === 'signedIn' || a.state === 'syncing' || a.state === 'expired');

/**
 * Pure: the accounts of the Steam client (`local`: [{ steamId, name, avatar, active, games, remembered }]) and the store sign-in (`web`: AccountInfo or null)
 * as one list, one row per person. The two are the same person when the store account id is the SteamID64 of a local login.
 * Rows: [{ id, name, avatar, active, steam, web, sub }].
 */
export function mergeSteam(local, web) {
  const has = signedIn(web);
  const sameId = has && web.accountId ? local.find((a) => a.steamId === web.accountId) : null;
  // data without an id: the persona name is the same string on both sides; only an unambiguous match counts
  const byName = has && !web.accountId && web.displayName ? local.filter((a) => a.name === web.displayName) : [];
  const twin = sameId || (byName.length === 1 ? byName[0] : null);
  const rows = local.map((a) => {
    const w = twin === a ? web : null;
    const pc = a.games || 0;
    const sub = w && w.ownedCount != null ? gamesBoth(w.ownedCount, pc) : gamesPc(pc);
    return { id: a.steamId, name: a.name, avatar: a, active: !!a.active, steam: a, web: w, sub: sub + (a.remembered ? '' : '  ·  ' + t('sw.needsPw')) };
  });
  if (has && !twin) {   // a store sign-in of a person who is not saved in the Steam client of this PC
    rows.push({ id: 'web', name: web.displayName || sourceName('steam'), avatar: null, active: !local.length, steam: null, web, sub: web.ownedCount != null ? games(web.ownedCount) : t('acc.inShort') });
  }
  return rows;
}

/** The accounts of one platform: [{ id, name, sub, avatar, active, steam, web }] (see `mergeSteam`). */
export function platformAccounts(p) {
  if (p === 'steam') return mergeSteam(steamList(), state.accounts.find((a) => a.source === 'steam') || null);
  if (p === 'xbox') {
    const x = state.friendsCfg && state.friendsCfg.platforms.find((q) => q.platform === 'xbox');
    return x && x.connected ? [{ id: 'xbox', name: x.name || 'Xbox', active: true, sub: t('acc.xboxSub') }] : [];
  }
  const a = state.accounts.find((x) => x.source === p);
  if (!a || !signedIn(a)) return [];
  const sub = a.state === 'expired' ? t('acc.expired') : a.state === 'syncing' ? t('acc.syncShort') : a.ownedCount != null ? games(a.ownedCount) : t('acc.inShort');
  return [{ id: a.accountId || p, name: a.displayName || sourceName(p), active: true, web: a, sub }];
}

/** Hex can sign in there. */
export const supported = (p) => {
  if (p === 'xbox') return !!state.friendsCfg;
  const a = state.accounts.find((x) => x.source === p);
  return !!a && a.canSignIn && a.state !== 'unsupported';
};

export const isBusy = (p) => (p === 'xbox' ? !!(state.friendsCfg && state.friendsCfg.xboxBusy) : (state.accounts.find((a) => a.source === p) || {}).state === 'signingIn');

const busy = isBusy;
const gone = (acc) => !!acc.web && acc.web.state === 'expired';
/** The session of the store ended. */
export const needsSignIn = (p) => platformAccounts(p).some(gone);

/** itch.io signs in in the user's browser, the others in a window of Hex. */
const waitText = (p) => t(p === 'itch' ? 'acc.signingInWeb' : 'acc.signingIn');

function platformDesc(p, list) {
  if (busy(p)) return waitText(p);
  if (!list.length) return t('acc.out');
  if (list.length === 1) return list[0].name + '  ·  ' + list[0].sub;
  const act = list.find((a) => a.active);
  return t('acc.count', { n: list.length, w: plural('u.account', list.length) }) + (act ? '  ·  ' + t('acc.activeIs', { name: act.name }) : '');
}

const confirm = (anchor, title, doLabel, run) => openMenu(anchor, [{ label: t('ask.cancel'), run: () => {} }, { label: doLabel, run }], { title });

/** Add: the platform's normal sign-in. A one-account platform asks first, because the new sign-in replaces the old one. */
export function addAccount(p, anchor) {
  const go = () => (p === 'xbox' ? xboxSignIn() : accountSignIn(p));
  if (busy(p)) return p === 'xbox' ? xboxCancel() : accountCancel();
  const have = platformAccounts(p);
  if (p === 'steam') return go();                       // Steam keeps every account its client knows; the store sign-in only adds the owned list
  if (have.length) return confirm(anchor, t('acc.replaceAsk', { name: have[0].name, app: sourceName(p) }), t('acc.replaceDo'), go);
  return go();
}

/** Status text of the store sign-in of an account. */
function storeStatus(acc) {
  const w = acc.web;
  if (!w) return t('acc.out');
  if (w.state === 'expired') return t('acc.expired');
  if (w.state === 'syncing') return t('acc.syncShort');
  return w.ownedCount != null ? t('acc.inShort') + '  ·  ' + games(w.ownedCount) : t('acc.inShort');
}

/**
 * The screen of one account: what is signed in where, and the actions (make active, sign in again, refresh, remove).
 * `acc` is a row of `platformAccounts(p)`; `ctl.anchor(key)` gives the element a confirmation menu opens at; `ctl.done()` leaves the screen.
 */
export function accountDetailRows(p, acc, ctl) {
  const rows = [];
  if (acc.active && acc.steam) rows.push({ key: 'who', kind: 'info', label: t('acc.active') });   // the title says the name
  if (p === 'xbox') rows.push({ key: 'st-xbox', kind: 'status', label: t('acc.xboxSub'), value: t('acc.inShort') });
  else rows.push({ key: 'st-store', kind: 'status', label: t('acc.store'), value: storeStatus(acc) });
  if (acc.steam) rows.push({ key: 'st-pc', kind: 'status', label: t('acc.onPc'), value: gamesPc(acc.steam.games || 0) + (acc.steam.remembered ? '' : '  ·  ' + t('sw.needsPw')) });
  if (acc.web && acc.web.error) rows.push({ key: 'st-err', kind: 'info', quiet: true, label: t('acc.err.' + (acc.web.error === 'sync-partial' ? 'partial' : 'sync')) });
  if (acc.steam && !acc.active && feature('steamSwitch')) rows.push({ key: 'act-active', kind: 'action', label: t('acc.makeActive'), run: () => switchSteam(acc.steam) });
  if (p === 'xbox') {
    rows.push({ key: 'act-relogin', kind: 'action', label: t('acc.reLogin'), run: () => xboxSignIn() });
    rows.push(...awayRows([{ key: 'act-remove', label: t('acc.removeIt', { name: acc.name }), run: () => confirm(ctl.anchor('act-remove'), t('set.f.xboxOutAsk'), t('acc.removeDo'), () => { xboxSignOut(); ctl.done(); }) }]));
    return rows;
  }
  const w = acc.web;
  if (state.accounts.some((a) => a.source === p && a.state === 'signingIn')) rows.push({ key: 'act-relogin', kind: 'action', label: t('acc.signingIn'), value: t('acc.cancel'), run: () => accountCancel() });
  else if (!w || w.state !== 'syncing') rows.push({ key: 'act-relogin', kind: 'action', label: t(w ? 'acc.reLogin' : 'acc.signIn'), desc: acc.steam && !w ? t('acc.reLoginStore') : '', run: () => accountSignIn(p) });
  if (w && w.state === 'signedIn') rows.push({ key: 'act-refresh', kind: 'action', label: t('acc.refresh'), run: () => accountSync(p) });
  if (w || (acc.steam && !acc.active)) {
    rows.push(...awayRows([{ key: 'act-remove', label: t('acc.removeIt', { name: acc.name }),
      run: () => confirm(ctl.anchor('act-remove'), acc.steam ? t('acc.removeSteamAsk', { name: acc.name }) : t('acc.removeAsk', { name: sourceName(p) }), t('acc.removeDo'), async () => {
        if (w) await accountSignOut(p);
        if (acc.steam && !acc.active) await forgetSteam(acc.steam);
        ctl.done();
      }) }]));
  }
  return rows;
}

/** What the sign-in is for. */
const signInFor = (p) => t(p === 'xbox' ? 'set.f.xboxNote' : ['steam', 'epic', 'ea'].includes(p) ? 'st.forFriends' : 'st.forGames');

/**
 * The accounts on the page of a store (parts/storepages.js): who is signed in, the way to sign in, and beside it what Hex sees of that. Nothing for
 * a store without a sign-in. `ctl` = { anchor(key), account(acc) }.
 */
export function storeAccounts(p, ctl) {
  const list = platformAccounts(p), can = supported(p), a = state.accounts.find((x) => x.source === p);
  if (!can && !list.length) return [];
  const rows = [{ key: 'h-acc', kind: 'head', label: t('wz.s.accounts') + (a && a.beta ? ' (' + t('acc.beta') + ')' : '') }];
  for (const acc of list) {
    rows.push({ key: 'acc-' + acc.id, kind: 'nav', lead: acc.avatar ? null : p, avatar: acc.avatar || null, label: acc.name, desc: gone(acc) ? t('acc.expiredKeep') : acc.sub,
      value: gone(acc) ? t('acc.signInAgain') : list.length > 1 && acc.active ? t('acc.active') : '', run: () => ctl.account(acc) });
  }
  const wait = isBusy(p);
  if (a && a.error && !list.length && !wait) rows.push({ key: 'err', kind: 'info', label: accountError(a.error) });
  if (can) {
    const label = wait ? t('acc.cancel') : !list.length ? t('acc.signIn') : t(p === 'steam' ? 'acc.add' : 'acc.replaceDo') + '…';
    rows.push({ key: 'add-' + p, kind: 'action', icon: wait ? 'close' : 'plus', label, desc: wait ? waitText(p) : list.length ? '' : signInFor(p), run: () => addAccount(p, ctl.anchor('add-' + p)) });
  }
  const itch = p !== 'itch' ? [] : list.length ? [t('acc.itchKey')] : [t('acc.itchNote'), t('acc.itchPlain')];
  rows.push({ key: 'privacy', kind: 'info', quiet: true, label: [t('acc.privacy'), ...itch].join(' ') });
  return rows;
}

/**
 * Rows of the page. `open` = the expanded platform (or null). `ctl` = { toggle(p), anchor(key), account(p, acc) }.
 */
export function accountRows(open, ctl) {
  const itch = state.accounts.some((x) => x.source === 'itch' && signedIn(x));
  const rows = [{ key: 'intro', kind: 'info', label: t('acc.privacy') + (itch ? ' ' + t('acc.itchPlain') : '') }];
  if (!state.accounts.length && !state.friendsCfg) rows.push({ key: 'none', kind: 'info', quiet: true, label: t('acc.none') });
  for (const p of ACC_PLATFORMS) {
    if (p === 'itch' && !state.accounts.some((x) => x.source === p)) continue;   // a build that cannot sign in there
    const list = platformAccounts(p);
    const isOpen = open === p;
    const a = state.accounts.find((x) => x.source === p);
    if (!supported(p) && !list.length && (a || p === 'xbox')) {   // Ubisoft, Battle.net, Riot: no sign-in, their games come with the launcher. One row, and it does the one thing there is
      const here = a ? a.launcherInstalled : !!launcherInfo(p)?.installed, offer = here ? null : offerOf(p);
      if (offer === false) continue;   // no launcher for this system: nothing to press
      rows.push({ key: 'plat-' + p, kind: 'action', lead: p, label: sourceName(p), desc: here ? t('gl.comes') : setupLabel(p) || t('gl.missing'),
        value: here ? t('dl.a.openClient', { app: sourceApp(p) }) : offer ? offerLabel(offer) : '', run: () => (here ? openLauncher(p) : openDownload(p)) });
      continue;
    }
    rows.push({ key: 'plat-' + p, kind: 'nav', lead: p, open: isOpen, label: sourceName(p) + (a && a.beta ? ' (' + t('acc.beta') + ')' : ''),
      desc: platformDesc(p, list) + (lacksLauncher(p) ? '  ·  ' + t('gl.missing') : ''), run: () => ctl.toggle(p) });
    if (!isOpen) continue;
    for (const acc of list) {
      rows.push({ key: 'acc-' + p + '-' + acc.id, kind: 'account', sub: true, menu: true, lead: acc.avatar ? null : p, avatar: acc.avatar || null,
        label: acc.name, desc: acc.sub, value: acc.steam && acc.active ? t('acc.active') : '',
        run: () => ctl.account(p, acc) });
    }
    if (p === 'itch') {
      rows.push({ key: 'note-itch', kind: 'info', sub: true, quiet: true, label: list.length ? t('acc.itchKey') : t('acc.itchNote') + ' ' + t('acc.itchPlain') });
      if (a.error && !busy(p)) rows.push({ key: 'err-itch', kind: 'info', sub: true, quiet: true, label: accountError(a.error) });
    }
    if (supported(p)) {
      rows.push(...lacksRow(p, true));
      rows.push({ key: 'add-' + p, kind: 'action', sub: true, label: busy(p) ? t('acc.cancel') : t('acc.add'), desc: busy(p) ? waitText(p) : '', run: () => addAccount(p, ctl.anchor('add-' + p)) });
    }
  }
  return rows;
}
