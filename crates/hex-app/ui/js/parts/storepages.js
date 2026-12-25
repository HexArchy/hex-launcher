// Settings > "Launchers and accounts": one row per store, one page per store (whether its games show, its friends, trophies, accounts) and the
// page of one account. The rows of the accounts are in accplat.js, the setup of a launcher that is missing in getlauncher.js.
import { t, plural } from '../i18n.js';
import { api } from '../ipc.js';
import { state, feature, set, isChild, launcherFound, launcherGameCount, launcherInfo } from '../state.js';
import { sourceName, sourceApp, byLauncherOrder, gamesCountText, NOT_A_STORE } from '../util.js';
import { setLauncherEnabled, loadAccounts, loadThirdParty, openThirdParty, openLauncher, rescanLaunchers } from '../actions.js';
import { loadFriendsCfg, setFriendsCfg, askSteamKey, clearSteamKey, openSteamKeyHelp } from '../friends.js';
import { loadSteamAccounts } from '../steam.js';
import { askLauncher, offerLabel, offerOf, lacksLauncher, setupRow } from '../getlauncher.js';
import { ACC_PLATFORMS, accountDetailRows, gone, isBusy, needsSignIn, platformAccounts, storeAccounts, supported } from './accplat.js';
import { friendPlatforms } from './friendplats.js';
import { forgetOptional } from '../views/details.js';
import { openMenu } from './menu.js';
import { askText } from './ask.js';
import { lostRows } from './lost.js';
import { retroRow } from './retrorow.js';
import { shelvesRow } from './shelvesrow.js';
import { toast } from './toast.js';

const isOff = (p) => (state.settings.disabledSources || []).includes(p);
const group = (id) => state.thirdParty.find((g) => g.id === id) || null;
/** The instances of Prism Launcher belong to Minecraft: with its launchers found, they are a switch on that page. */
const inGroup = (p) => p === 'prism' && !!group('minecraft');
const hasPrism = (id) => id === 'minecraft' && launcherFound(launcherInfo('prism'));

/** The stores of the list: what is on this PC or has games here, and where somebody is signed in. */
export function storesHere() {
  const all = new Set([...state.launchers.map((l) => l.source), ...ACC_PLATFORMS]);
  return byLauncherOrder([...all], (p) => p).filter((p) => !NOT_A_STORE.includes(p) && !inGroup(p) && (launcherFound(launcherInfo(p)) || isBusy(p) || platformAccounts(p).length > 0));
}

/** What stands at the right of a store: who plays there, or what has to be done. */
export function storeValue(p) {
  if (isBusy(p)) return t('st.wait');
  if (needsSignIn(p)) return t('acc.signInAgain');
  const list = platformAccounts(p);
  if (list.length) return (list.find((a) => a.active) || list[0]).name;
  return supported(p) && p !== 'xbox' ? t('acc.signIn') : '';   // the games of Xbox need no sign-in, only its friends
}

function storeDesc(p) {
  if (isOff(p)) return t('wz.l.off');
  const n = platformAccounts(p).length;
  return gamesCountText(launcherGameCount(p)) + (n > 1 ? ', ' + t('acc.count', { n, w: plural('u.account', n) }) : '') + (lacksLauncher(p) ? '  ·  ' + t('gl.missing') : '');
}

/**
 * What a module of pages gives to views/settings.js:
 *   pages: { id: (arg) => rows }, load: { id: async (arg) => false when it failed }, blank: { id: () => true while nothing true can be said },
 *   title: (id, arg) => the name of a page that has none in the dictionary ("set.cat.<id>"), gone: (id, arg) => true when what it shows is no more.
 * A page about one thing is "store-steam": id "store", arg "steam". Where it hangs stands in js/ways.js, the names of its rows in js/settingsindex.js.
 * `s`: { rl, nav, show(page, row), back(), rerender(), current() the open page with its arg, read(page) again, confirm(anchor, title, label, run), data, partRow, part }.
 */
export function createStorePages(s) {
  const { rl, rerender } = s;
  const retro = retroRow(rl, rerender), shelves = shelvesRow(rerender);
  let scanning = false, emu = null, extras = null, who = null, groupsRead = false;   // who: { p, id }, the account whose page is open

  const loadEmulators = async () => { emu = await api.emulatorsInfo().catch(() => null); };
  const loadGroups = () => s.part('tp', async () => { const ok = await loadThirdParty(); groupsRead = ok !== false; return ok; });
  const loadExtras = () => s.part('store-extras', async () => { extras = await api.getExtrasSettings(); set({ steamKeySet: !!extras.hasKey }); });
  /** The launchers first, then their games. */
  async function rescan() {
    if (scanning || state.refreshing) return;
    scanning = true; rerender();
    try { if (!await rescanLaunchers()) return; toast(t(state.games.length ? 'toast.refreshed' : 'home.empty')); await Promise.all([loadEmulators(), loadGroups()]); } catch (e) { console.error(e); toast(t('set.l.scanFail')); }
    finally { scanning = false; rerender(); }
  }

  const showRow = (p, label, desc, key = 'show') => ({ key, kind: 'toggle', label, desc: isOff(p) ? t('st.off') : desc, on: !isOff(p), run: () => setLauncherEnabled(p, isOff(p)) });
  /** X on a store: its first switch and its launcher, without the way to its page. */
  const quick = (p) => () => openMenu(rl.el('nav-store-' + p), [
    { label: t(isOff(p) ? 'st.unhide' : 'st.hide'), run: () => setLauncherEnabled(p, isOff(p)) },
    ...(launcherInfo(p)?.installed && !['prism', 'emulators'].includes(p) ? [{ label: t('dl.a.openClient', { app: sourceApp(p) }), run: () => openLauncher(p) }] : []),
  ], { title: sourceName(p), align: 'right' });

  function emulatorsHere() {
    const n = launcherGameCount('emulators'), names = (emu && emu.names) || [];
    return isOff('emulators') || n || names.length ? { n, names: names.slice(0, 3).join(', ') + (names.length > 3 ? ' +' + (names.length - 3) : '') } : null;
  }

  /** Every store that is not in the list. One where Hex can sign in opens its page: installing and signing in stand there side by side. */
  async function addStore() {
    const from = s.current(), pressedAt = performance.now(), here = new Set(storesHere());
    const { main, rest } = await (await import('./nolauncher.js')).launcherOffers();
    if (s.current() !== from || state.overlay !== 'settings') return;
    const page = (p) => ({ label: sourceName(p), run: () => s.show('store-' + p) });
    const missing = (list) => list.filter((o) => !here.has(o.source) && !inGroup(o.source)).map((o) => (supported(o.source) ? page(o.source) : { label: o.app, run: () => askLauncher(o.source) }));
    const offered = new Set([...main, ...rest].map((o) => o.source)), other = missing(rest);
    // a store without a launcher for this system still has a sign-in
    const first = [...missing(main), ...ACC_PLATFORMS.filter((p) => supported(p) && !here.has(p) && !offered.has(p)).map(page)];
    const show = (list, at = null) => openMenu(rl.el('add'), list, { title: t('st.which'), align: 'right', pressedAt: at });
    if (!first.length && !other.length) toast(t('nl.nothing'));
    else if (!first.length || !other.length) show([...first, ...other], pressedAt);
    else show([...first, { label: t('nl.others'), sep: true, run: () => show(other) }], pressedAt);
  }

  /** The page of a store opens on what its row says there is to do: "Sign in" is not the switch that hides the games. */
  function showStore(p) {
    s.show('store-' + p);
    if (isOff(p) || isBusy(p)) return;
    const list = platformAccounts(p), over = list.find(gone), used = list.find((a) => a.active);
    if (over) rl.focusKey('acc-' + over.id); else if (storeValue(p) === t('acc.signIn')) rl.focusKey('add-' + p);
    else if (list.length > 1 && used && feature('steamSwitch')) rl.focusKey('acc-' + used.id);   // the row names the account in use: to another one
  }

  function stores() {
    const list = storesHere(), e = emulatorsHere(), setup = state.launcherSetup && !list.includes(state.launcherSetup.source) ? setupRow() : null;
    const row = (id, more) => ({ key: 'nav-store-' + id, kind: 'nav', lead: id, label: sourceName(id), run: () => showStore(id), ...more });
    const rows = list.map((p) => row(p, { desc: storeDesc(p), value: storeValue(p), more: launcherFound(launcherInfo(p)) ? quick(p) : null }));
    for (const g of state.thirdParty) {
      const n = g.launchers.length, own = hasPrism(g.id) && !isOff('prism') && launcherGameCount('prism');
      rows.push(row(g.id, { label: g.name, desc: (own ? gamesCountText(own) + ', ' : '') + t('tp.count', { n, w: plural('u.launcher', n) }) }));
    }
    rows.push(...s.partRow('stores', 'tp', t('set.l.tp')).map((r) => ({ ...r, icon: 'restart' })));
    if (e) rows.push(row('emulators', { desc: isOff('emulators') ? t('wz.l.off') : gamesCountText(e.n), more: quick('emulators') }));
    if (!rows.length) rows.push({ key: 'none', kind: 'info', label: t('set.l.none') });
    if (state.accLost) rows.push({ key: 'part-acc', kind: 'action', icon: 'restart', label: t('wz.s.accounts'), desc: t('set.partFail'), value: t('cat.retry'), run: loadAccounts });
    return [...rows,
      { key: 'add', kind: 'action', chev: true, icon: 'plus', desc: setup ? setup.title + ': ' + setup.own.text : t('st.addHint'), run: addStore },
      { key: 'lib-now', kind: 'action', icon: 'search', value: scanning || state.refreshing ? t('set.lib.scanning') : '', run: rescan }];
  }

  // ---- the page of one store

  function friendsRow(p) {
    const c = state.friendsCfg, m = c && friendPlatforms(c).find((x) => x.platform === p);
    if (!m) return [];
    const row = { key: 'friends', label: t('st.friends', { app: sourceName(p) }) };
    // while nobody is signed in, the sign-in of the page is the one for the friends too
    if (!m.connected) return platformAccounts(p).length && !m.busy ? [{ ...row, kind: 'action', desc: t('set.f.steamNeed'), value: m.actionLabel, run: m.act }] : [];
    const on = c.enabled && m.on;
    return [{ ...row, kind: 'toggle', on, desc: t(!c.enabled ? 'fr.off' : m.viaKey ? 'set.f.viaKey' : 'st.friendsHint'),
      run: async () => {
        if (c.enabled) { await setFriendsCfg({ platform: p, on: !on }); return; }
        // with friends off as a whole the switch of every store showed off: only this one comes on
        const others = (now) => friendPlatforms(now).filter((x) => x.platform !== p && x.on);
        for (const x of others(c)) await setFriendsCfg({ platform: x.platform, on: false });
        if (others(state.friendsCfg).length) return;   // not saved
        await setFriendsCfg({ platform: p, on: true });
        await setFriendsCfg({ enabled: true });
      } }];
  }

  async function saveExtras(patch) {
    try { extras = await api.setExtrasSettings(patch); forgetOptional(); }
    catch { console.error('extras settings rejected'); toast(t('toast.saveFail')); }
    rerender();
  }
  async function askProfile() {
    const v = await askText({ title: t('set.x.profileAsk'), hint: t('set.x.profileAskHint'), placeholder: t('set.x.profilePh'), okLabel: t('lo.save'), value: extras.profile || '' });
    if (v) saveExtras({ profile: v });
  }
  /** Friends and trophies that do not show with a private profile: the user's own key, or another profile. */
  function closedMenu() {
    const key = state.steamKeySet;
    openMenu(rl.el('steam-key'), [
      { label: t(key ? 'ra.change' : 'ra.enter') + '…', desc: t(key ? 'wz.f.keySet' : 'wz.f.keyHint'), run: askSteamKey },
      { label: t('wz.f.keyHow'), run: openSteamKeyHelp },
      { label: t('set.x.profile') + '…', desc: extras.profile || t('set.x.profileHint'), run: askProfile },
      ...(key ? [{ label: t('set.x.keyClear'), sep: true, run: clearSteamKey }] : []),
      ...(extras.profile ? [{ label: t('set.x.profileClear'), sep: !key, run: () => saveExtras({ profile: '' }) }] : []),
    ], { title: t('st.closed'), align: 'right' });
  }
  const steamRows = () => (!extras ? s.partRow('store-steam', 'store-extras', t('set.x.ach')) : [
    { key: 'ach', kind: 'toggle', label: t('set.x.ach'), desc: t('set.x.achHint'), on: !!extras.enabled, run: () => saveExtras({ enabled: !extras.enabled }) },
    { key: 'steam-key', kind: 'action', chev: true, label: t('st.closed'), desc: t('st.closedHint'), value: t(state.steamKeySet || extras.profile ? 'st.closedOn' : 'st.closedNone'), run: closedMenu },
    ...shelves.rows(),
  ]);

  function launcherRow(p) {
    const l = launcherInfo(p), a = state.accounts.find((x) => x.source === p);
    // a store without a sign-in: its games come with the launcher, so that is what there is to press
    if (l ? l.installed : a && a.launcherInstalled) return supported(p) || p === 'prism' ? [] : [{ key: 'open', kind: 'action', label: t('dl.a.openClient', { app: sourceApp(p) }), desc: ACC_PLATFORMS.includes(p) ? t('gl.comes') : '', run: () => openLauncher(p) }];
    if (state.dlStores.some((x) => x.source === p && x.level === 'full')) return [];   // itch.io: Hex installs its games itself
    const offer = offerOf(p), v = state.launcherSetup, on = v && v.source === p && v.phase !== 'done' && v.phase !== 'failed';
    return offer ? [{ key: 'get-' + p, kind: 'action', label: offerLabel(offer), desc: on ? setupRow().own.text : t('gl.missing'), run: () => askLauncher(p) }] : [];
  }

  function groupPage(g) {
    const many = g.launchers.length > 1;
    return [
      ...(hasPrism(g.id) ? [showRow('prism', t('st.prism'), gamesCountText(launcherGameCount('prism'))), { key: 'h-tp', kind: 'head', label: t('st.launchers') }] : []),
      // a .jar launcher and no Java on this PC: listed so the user knows why it is missing, but it cannot be started
      ...g.launchers.map((l) => (l.needsJava ? { key: 'tpl-' + l.id, kind: 'status', lead: l.id, label: l.name, desc: t('tp.needsJava') }
        : { key: 'tpl-' + l.id, kind: 'action', lead: l.id, label: l.name, desc: many && l.id === g.current ? t(g.chosen ? 'tp.last' : 'tp.def') : '', value: t('tp.open'), run: () => openThirdParty(g.id, l.id, l.name) })),
    ];
  }

  function emulatorsPage() {
    const e = emulatorsHere() || { n: 0, names: '' }, waits = !isOff('emulators') && emu && emu.waiting;
    return [
      showRow('emulators', t('st.emus'), [gamesCountText(e.n), e.names].filter(Boolean).join('  ·  ')),
      ...(waits ? [{ key: 'emu-wait', kind: 'info', quiet: true, label: t('emu.waiting', { n: waits, w: plural('u.gameWait', waits) }) }] : []),
      ...retro.rows(),
    ];
  }

  function store(p) {
    const g = group(p);
    if (g) return groupPage(g);
    if (p === 'emulators') return emulatorsPage();
    const l = launcherInfo(p), rows = [];
    if (launcherFound(l)) rows.push(showRow(p, t('st.show', { app: sourceName(p) }), gamesCountText(launcherGameCount(p, l.gameCount))));
    rows.push(...friendsRow(p), ...(p === 'steam' ? steamRows() : []), ...launcherRow(p));
    if (state.accLost && ACC_PLATFORMS.includes(p)) rows.push(...lostRows(t('acc.none'), loadAccounts));
    else rows.push(...storeAccounts(p, { anchor: (k) => rl.el(k), account: (acc) => { who = { p, id: acc.id }; s.show('account-' + p, gone(acc) ? 'act-relogin' : null); } }));
    return rows;
  }

  // ---- the page of one account

  const account = (p) => (who && who.p === p && platformAccounts(p).find((a) => a.id === who.id)) || null;
  const read = (fn) => async (one) => (isChild() ? undefined : fn(one));   // a child has none of these pages, and the backend refuses what they ask

  return {
    pages: {
      stores, store,
      account: (p) => accountDetailRows(p, account(p), { anchor: (k) => rl.el(k), done: () => { if (s.current() === 'account-' + p) s.back(); } }),
    },
    load: {
      stores: read(async () => { loadSteamAccounts(true); loadFriendsCfg(); await Promise.all([loadEmulators().then(rerender), loadGroups(), loadAccounts()]); }),
      store: read(async (p) => { if (p === 'steam') await Promise.all([loadExtras(), shelves.load()]); else if (p === 'emulators') await retro.load(); }),
    },
    title: (id, one) => (id === 'store' ? (group(one) || { name: sourceName(one) }).name : id === 'account' ? (account(one) || { name: sourceName(one) }).name : ''),
    gone: (id, one) => (id === 'account' ? !account(one) : id === 'store' && groupsRead && !group(one) && one !== 'emulators' && !ACC_PLATFORMS.includes(one) && !launcherInfo(one)),
  };
}
