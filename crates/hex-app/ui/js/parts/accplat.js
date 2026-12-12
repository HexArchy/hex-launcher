// Settings > Accounts, PS5 style: a list of platforms; the chosen one opens into its accounts (avatar, name, "N игр") and "Добавить аккаунт".
// One person is one row: the Steam client login of this PC (loginusers.vdf) and the store sign-in ("Вход в магазин") are merged by SteamID64
// (EA / Epic / GOG / Ubisoft / Battle.net / Xbox have one account each, keyed by their account id, so they never double either).
// An account opens its own screen: sign-in status, "Сделать активным" / "Войти заново" / "Обновить список" / "Удалить". Steam's several local accounts
// are switched here (no passwords: Steam shows its own sign-in window when it needs one). One model for the rows; the view only draws them.
import { t, plural } from '../i18n.js';
import { state } from '../state.js';
import { sourceName } from '../util.js';
import { steamList, switchSteam, forgetSteam } from '../steam.js';
import { accountSignIn, accountCancel, accountSync, accountSignOut, openLauncher, openDownload } from '../actions.js';
import { xboxSignIn, xboxCancel, xboxSignOut } from '../friends.js';
import { accountModel } from './accounts.js';
import { openMenu } from './menu.js';

/** Order of the list: the stores that can sign in first, Xbox, then the ones that only show installed games. */
export const ACC_PLATFORMS = ['steam', 'ea', 'epic', 'gog', 'ubisoft', 'battlenet', 'xbox', 'riot'];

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

const supported = (p) => {
  if (p === 'xbox') return !!state.friendsCfg;
  const a = state.accounts.find((x) => x.source === p);
  return !!a && a.canSignIn && a.state !== 'unsupported';
};

const busy = (p) => (p === 'xbox' ? !!(state.friendsCfg && state.friendsCfg.xboxBusy) : (state.accounts.find((a) => a.source === p) || {}).state === 'signingIn');

function platformDesc(p, list) {
  if (busy(p)) return t('acc.signingIn');
  if (!supported(p) && !list.length) return t('acc.unsupported');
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
  rows.push({ key: 'who', kind: 'info', label: acc.name + (acc.active && acc.steam ? '  ·  ' + t('acc.active') : '') });
  if (p === 'xbox') rows.push({ key: 'st-xbox', kind: 'status', label: t('acc.xboxSub'), value: t('acc.inShort') });
  else rows.push({ key: 'st-store', kind: 'status', label: t('acc.store'), value: storeStatus(acc) });
  if (acc.steam) rows.push({ key: 'st-pc', kind: 'status', label: t('acc.onPc'), value: gamesPc(acc.steam.games || 0) + (acc.steam.remembered ? '' : '  ·  ' + t('sw.needsPw')) });
  if (acc.web && acc.web.error) rows.push({ key: 'st-err', kind: 'info', quiet: true, label: t('acc.err.' + (acc.web.error === 'sync-partial' ? 'partial' : 'sync')) });
  if (acc.steam && !acc.active) rows.push({ key: 'act-active', kind: 'action', label: t('acc.makeActive'), run: () => switchSteam(acc.steam) });
  if (p === 'xbox') {
    rows.push({ key: 'act-relogin', kind: 'action', label: t('acc.reLogin'), run: () => xboxSignIn() });
    rows.push({ key: 'act-remove', kind: 'action', label: t('acc.remove'), run: () => confirm(ctl.anchor('act-remove'), t('set.f.xboxOutAsk'), t('acc.remove'), () => { xboxSignOut(); ctl.done(); }) });
    return rows;
  }
  const w = acc.web;
  if (!w || w.state !== 'syncing') rows.push({ key: 'act-relogin', kind: 'action', label: t('acc.reLogin'), desc: acc.steam && !w ? t('acc.reLoginStore') : '', run: () => accountSignIn(p) });
  if (w && w.state === 'signedIn') rows.push({ key: 'act-refresh', kind: 'action', label: t('acc.refresh'), run: () => accountSync(p) });
  if (w || (acc.steam && !acc.active)) {
    rows.push({ key: 'act-remove', kind: 'action', label: t('acc.remove'),
      run: () => confirm(ctl.anchor('act-remove'), acc.steam ? t('acc.removeSteamAsk', { name: acc.name }) : t('acc.removeAsk', { name: sourceName(p) }), t('acc.remove'), async () => {
        if (w) await accountSignOut(p);
        if (acc.steam && !acc.active) await forgetSteam(acc.steam);
        ctl.done();
      }) });
  }
  return rows;
}

/**
 * Rows of the page. `open` = the expanded platform (or null). `ctl` = { toggle(p), anchor(key), account(p, acc) }.
 */
export function accountRows(open, ctl) {
  const rows = [{ key: 'intro', kind: 'info', label: t('acc.privacy') }];
  if (!state.accounts.length && !state.friendsCfg) rows.push({ key: 'none', kind: 'info', quiet: true, label: t('acc.none') });
  for (const p of ACC_PLATFORMS) {
    const list = platformAccounts(p);
    const isOpen = open === p;
    const a = state.accounts.find((x) => x.source === p);
    rows.push({ key: 'plat-' + p, kind: 'nav', lead: p, open: isOpen, label: sourceName(p) + (a && a.beta ? ' (' + t('acc.beta') + ')' : ''),
      desc: platformDesc(p, list), run: () => ctl.toggle(p) });
    if (!isOpen) continue;
    for (const acc of list) {
      rows.push({ key: 'acc-' + p + '-' + acc.id, kind: 'account', sub: true, menu: true, lead: acc.avatar ? null : p, avatar: acc.avatar || null,
        label: acc.name, desc: acc.sub, value: acc.steam && acc.active ? t('acc.active') : '',
        run: () => ctl.account(p, acc) });
    }
    if (supported(p)) {
      rows.push({ key: 'add-' + p, kind: 'action', sub: true, label: busy(p) ? t('acc.cancel') : t('acc.add'), desc: busy(p) ? t('acc.signingIn') : '', run: () => addAccount(p, ctl.anchor('add-' + p)) });
    } else {
      // Ubisoft / Battle.net / Riot: the backend cannot read their libraries by sign-in; their installed games come with the launcher
      rows.push({ key: 'note-' + p, kind: 'info', sub: true, quiet: true, label: t('acc.noSignIn', { name: sourceName(p) }) });
      const m = a ? accountModel(a) : null;
      const l = m && m.actions.find((x) => x.role === 'main' || x.role === 'launcher');
      if (l) rows.push({ key: 'open-' + p, kind: 'action', sub: true, label: l.label, run: () => (l.id === 'download' ? openDownload(p) : openLauncher(p)) });
    }
  }
  return rows;
}
