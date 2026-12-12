// Settings > Accounts, PS5 style: a list of platforms; the chosen one opens into its accounts (avatar, name, "N игр") and "Добавить аккаунт".
// An account opens a small menu: Сделать активным / Войти заново / Удалить. Steam's several local accounts are switched here (no passwords:
// Steam shows its own sign-in window when it needs one). One model for the rows; the view only draws them.
import { t, plural } from '../i18n.js';
import { state } from '../state.js';
import { sourceName } from '../util.js';
import { steamList, switchSteam, forgetSteam } from '../steam.js';
import { accountSignIn, accountCancel, accountSync, accountSignOut, openLauncher, openDownload } from '../actions.js';
import { xboxSignIn, xboxCancel, xboxSignOut } from '../friends.js';
import { accountModel } from './accounts.js';
import { openMenu } from './menu.js';
import { toast } from './toast.js';

/** Order of the list: the stores that can sign in first, Xbox, then the ones that only show installed games. */
export const ACC_PLATFORMS = ['steam', 'ea', 'epic', 'gog', 'ubisoft', 'battlenet', 'xbox', 'riot'];

const games = (n) => t('acc.games', { n, w: plural('u.game', n) });
const gamesPc = (n) => t('acc.gamesPc', { n, w: plural('u.game', n) });

/** The accounts of one platform: [{ id, name, sub, avatar, active, kind, steam, web }]. */
export function platformAccounts(p) {
  if (p === 'steam') {
    const list = steamList();
    const web = state.accounts.find((a) => a.source === 'steam');
    const storeIn = web && (web.state === 'signedIn' || web.state === 'syncing' || web.state === 'expired');
    if (list.length) {
      const rows = list.map((a) => ({ id: a.steamId, name: a.name, avatar: a, active: a.active, steam: a,
        sub: gamesPc(a.games || 0) + (a.remembered ? '' : '  ·  ' + t('sw.needsPw')) }));
      // the store sign-in (owned games list) is its own row, with refresh and sign-out
      if (storeIn) rows.push({ id: 'web', name: t('acc.store'), active: false, web, sub: (web.displayName ? web.displayName + '  ·  ' : '') + (web.ownedCount != null ? games(web.ownedCount) : t('acc.inShort')) });
      return rows;
    }
    // Steam's client has no saved accounts on this PC, but the store sign-in knows one
    if (web && (web.state === 'signedIn' || web.state === 'syncing' || web.state === 'expired')) {
      return [{ id: 'web', name: web.displayName || sourceName('steam'), active: true, web, sub: web.ownedCount != null ? games(web.ownedCount) : t('acc.inShort') }];
    }
    return [];
  }
  if (p === 'xbox') {
    const x = state.friendsCfg && state.friendsCfg.platforms.find((q) => q.platform === 'xbox');
    return x && x.connected ? [{ id: 'xbox', name: x.name || 'Xbox', active: true, sub: t('acc.xboxSub') }] : [];
  }
  const a = state.accounts.find((x) => x.source === p);
  if (!a || !(a.state === 'signedIn' || a.state === 'syncing' || a.state === 'expired')) return [];
  const sub = a.state === 'expired' ? t('acc.expired') : a.state === 'syncing' ? t('acc.syncShort') : a.ownedCount != null ? games(a.ownedCount) : t('acc.inShort');
  return [{ id: p, name: a.displayName || sourceName(p), active: true, web: a, sub }];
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

/** Items of the menu of one account. */
export function accountItems(p, acc, anchor) {
  const items = [];
  if (acc.steam) {
    if (!acc.active) items.push({ label: t('acc.makeActive'), run: () => switchSteam(acc.steam) });
    items.push({ label: t('acc.remove'), run: () => confirm(anchor, t('acc.removeSteamAsk', { name: acc.name }), t('acc.remove'), () => forgetSteam(acc.steam)) });
    return items;
  }
  if (p === 'xbox') {
    items.push({ label: t('acc.reLogin'), run: () => xboxSignIn() });
    items.push({ label: t('acc.remove'), run: () => confirm(anchor, t('set.f.xboxOutAsk'), t('acc.remove'), xboxSignOut) });
    return items;
  }
  const a = acc.web;
  if (a.state !== 'syncing') items.push({ label: t('acc.reLogin'), run: () => accountSignIn(p) });
  if (a.state === 'signedIn') items.push({ label: t('acc.refresh'), run: () => accountSync(p) });
  items.push({ label: t('acc.remove'), run: () => confirm(anchor, t('acc.removeAsk', { name: sourceName(p) }), t('acc.remove'), () => accountSignOut(p)) });
  return items;
}

/**
 * Rows of the page. `open` = the expanded platform (or null). `ctl` = { toggle(p), anchor(key) }.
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
        run: () => openMenu(ctl.anchor('acc-' + p + '-' + acc.id), accountItems(p, acc, ctl.anchor('acc-' + p + '-' + acc.id)), { title: acc.name }) });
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
