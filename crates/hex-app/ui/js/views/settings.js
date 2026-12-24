// Settings: PS5-style full-screen list. Root = categories, each opens a page of rows (toggle / radio / action / note).
// Rows are keyed and updated in place, so switches animate and focus survives live updates (download progress, scans).
import { h, ico } from '../dom.js';
import { api, onMcpChanged } from '../ipc.js';
import { state, set, subscribe, launcherFound, launcherGameCount, feature, takeOverlayAt, isChild } from '../state.js';
import { saveDiag, reportBug, copyDetectionReport, patchSettings, refresh, installComponent, cancelComponent, setLauncherEnabled, setAutostart, loadAccounts, loadThirdParty, loadComponents, openThirdParty } from '../actions.js';
import { accountRows, accountDetailRows, platformAccounts } from '../parts/accplat.js';
import { lacksRow } from '../getlauncher.js';
import { openMenu } from '../parts/menu.js';
import { toggleFullscreen } from '../parts/topbar.js';
import { lostRows } from '../parts/lost.js';
import { awayRows, createRows } from '../parts/rows.js';
import { saveShopSettings, loadRates, shopSources } from '../shop.js';
import { REGION_CURRENCY } from '../regions.js';
import { sourceName, plainError, fmtSize, LAUNCHER_ORDER, OPTIONAL_LAUNCHERS, NOT_A_STORE, byLauncherOrder, gamesCountText, normalize } from '../util.js';
import { askText } from '../parts/ask.js';
import { toast } from '../parts/toast.js';
import { THEMES, ACCENTS, CONTRASTS } from '../theme.js';
import { placeTiles, offerRows, offerSeen } from '../parts/places.js';
import { loadNotes, noteText, noteAge, openNote, markAllRead, clearNotes } from '../system.js';
import { loadMedia } from '../media.js';
import { openPadTest } from '../open.js';
import { openEdges, edgeText } from './edges.js';
import { readPads, askPadMouse, anyPad } from '../pads.js';
import { openArrange } from './arrange.js';
import { openFriends, loadFriendsCfg, setFriendsCfg, askSteamKey, clearSteamKey, openSteamKeyHelp } from '../friends.js';
import { setSocial } from '../social.js';
import { friendPlatforms } from '../parts/friendplats.js';
import { forgetOptional } from './details.js';
import { t, plural, lang, cap } from '../i18n.js';
import { LANGS, langInfo } from '../langs.js';
import { loadSteamAccounts } from '../steam.js';
import { createSteamRow } from '../parts/steamrow.js';
import { buzz, sound, syncSounds } from '../haptics.js';
import { createAddonPages } from '../parts/addonrows.js';
import { createBackupPages } from '../parts/backuprows.js';
import { createFamilyPages } from '../parts/familyrows.js';
import { createSyncPage } from '../parts/syncrows.js';
import { createStreamPages } from '../parts/streamrows.js';
import { createSigninPage } from '../parts/signinrows.js';
import { retroRow } from '../parts/retrorow.js';
import { createPhonePage } from '../parts/phonerows.js';
import { createDevPages } from '../parts/addondevpages.js';
import { applyAddonTheme } from '../addontheme.js';
import { named } from '../settingsindex.js';
import { beside } from '../sections.js';
import { TOPS, parentOf, split, arrive } from '../ways.js';
import { createStorePages } from '../parts/storepages.js';
import { createSystemPages } from '../parts/systempages.js';
import { askDisplays, fullScreenChoice } from '../displays.js';
import { loadAddons, loc, addonWallpapers, applyAddonWallpaper } from '../addons.js';


const AI = 'realesrgan';
const KNOWN = LAUNCHER_ORDER;
// the store's countries: the ones first in the menu, then every country Steam prices in a known currency (hex-shop offers.rs STEAM_REGIONS)
const REGIONS = ['RU', 'KZ', 'UZ', 'BY', 'UA', 'TR', 'AR', 'US', 'DE', 'PL'];
const ALL_REGIONS = Object.keys(REGION_CURRENCY);
const CURRENCIES = ['RUB', 'USD', 'EUR', 'KZT', 'UZS', 'BYN', 'UAH', 'TRY'];   // first in the menu; the rest come from the CBR list
const uiLang = lang;
const regionName = (r) => { try { return new Intl.DisplayNames([uiLang()], { type: 'region' }).of(r); } catch { return r; } };
const currencyName = (c) => { let n = c; try { n = new Intl.DisplayNames([uiLang()], { type: 'currency' }).of(c); } catch { /* the code */ } return n === c ? c : `${cap(n)} (${c})`; };
const byName = (name) => (a, b) => name(a).localeCompare(name(b), uiLang());
/** A value of the text size or the contrast; what follows the system has one name everywhere. */
const wordOf = (key, x) => t(x === 'auto' ? 'set.lang.auto' : key + x);
const langName = (l) => (l === 'auto' ? t('set.lang.auto') : langInfo(l)?.name || l);

/**
 * A long list in the popup menu: "Найти..." on top (types into the usual text box, works with the on-screen keyboard), then the frequent
 * choices, then everything by name. A search shows its matches in the same menu.
 */
function pickSearch(anchor, { title, first, all, name, current, pick }) {
  const item = (v) => ({ label: name(v), check: v === current, run: () => pick(v) });
  const rest = all.filter((v) => !first.includes(v)).sort(byName(name));
  const find = async () => {
    const q = await askText({ title, placeholder: t('set.shop.findHint') });
    if (!q) return;
    const n = normalize(q);
    const hits = [...first, ...rest].filter((v) => v && (normalize(name(v)).includes(n) || normalize(v) === n));
    openMenu(anchor, hits.length ? hits.map(item) : [{ label: t('set.shop.findNone'), run: find }], { title: q, align: 'right' });
  };
  openMenu(anchor, [{ label: t('set.shop.find') + '…', run: find }, ...first.map((v, i) => ({ ...item(v), sep: i === 0 })), ...rest.map((v, i) => ({ ...item(v), sep: i === 0 }))], { title, align: 'right' });
}

/** The rows of a page: named from the index, without those this system or a child profile does not have, and no title over nothing. */
const shownRows = (rows, page) => {
  const left = named(page, rows).map((r) => (isChild() && ['nav-home', 'nav-pictures', 'nav-window', 'nav-system'].includes(r.key) ? { ...r, desc: '' } : r));
  return isChild() ? left.filter((r, i) => r.kind !== 'head' || (left[i + 1] && left[i + 1].kind !== 'head')) : left;
};

export function mountSettings(root) {
  const back = h('button', { class: 'st-back ringable', type: 'button', 'aria-label': t('set.back'), onclick: () => goBack() }, ico('back'));
  const title = h('h1', { class: 'st-title' }, t('set.title'));
  const over = h('p', { class: 'st-over', hidden: true });
  const list = h('div', { class: 'st-list', role: 'group' });
  const tabBtn = (id, label) => h('button', { class: 'st-tab', type: 'button', onclick: () => showTop(id) }, label);
  const tabs = { menu: tabBtn('menu', t('hint.menu')), root: tabBtn('root', t('set.title')) };
  const tabBar = h('nav', { class: 'st-tabs', 'aria-label': t('hint.tabs') }, tabs.menu, tabs.root);
  root.append(back, tabBar, over, title, list);

  let page = null, top = 'menu', scanning = false, accOpen = null, tpOpen = false, tpGroup = null, accDetail = null;   // page: null on the first screen, `top` is its section; accDetail = { p, id }: the screen of one account
  const rl = createRows(list);
  let addonsFi = 0;
  const cameBy = {};   // page -> the row that opened it: Back returns there
  const topKey = {};   // section of the first screen -> the entry used last, as long as Hex runs
  const below = { rl, show: (p) => open(p), isPage: (p) => page === p, rerender: () => { if (page === 'data' || page === 'accounts' || page === 'devices' || (page && !TOPS.includes(parentOf(page)))) render(); } };
  const bk = createBackupPages(below), sync = createSyncPage(below), signins = createSigninPage(below), retro = retroRow(rl, below.rerender);
  const away = createStreamPages({ rl, show: (p) => open(p), back: () => goBack(), rerender: () => { if (page === 'stream' || page === 'streamgames') render(); } });
  const phone = createPhonePage({ rl, isPage: (p) => page === p, rerender: () => { if (page === 'phone') render(); } });
  let wantKey = null;   // the row a link points at; its page may still be loading
  let cameFrom = null;   // { page, overlay, at }: this page was opened from there (the results of the search, the bell), and Back returns there
  const ap = createAddonPages({ rl, current: () => page, show: (p) => (DEV_UP[p] ? below2(p) : open(p)), openHere: (id) => { page = 'addons'; ap.openDetail(id); }, back: () => goBack(), isDetail: () => page === 'addon', rerender: () => render(), devEntry: () => dev.entry() });
  const DEV_UP = { addonupd: 'addons', addoncat: 'addons', addonnew: 'addoncat', addonmore: 'addon', addondev: 'addons', addonlog: 'addondev', addoncheck: 'addondev' };   // where Back goes from the developer pages
  const devFi = {};   // page -> the row to come back to
  const dev = createDevPages({ rl, current: () => page, rerender: () => render(), details: (id) => { page = 'addons'; ap.openDetail(id); },
    show: (p) => below2(p) });
  function below2(p) { devFi[page] = rl.fi; page = p; rl.fi = 0; render(true); }
  /** The launchers first, then their games. */
  const rescan = async () => {
    if (scanning || state.refreshing) return;
    scanning = true; render();
    try { await api.detectLaunchers(); await loadEmulators(); await part('tp', loadThirdParty); await refresh(); } catch (e) { console.error(e); toast(t('set.l.scanFail')); }
    scanning = false; render();
  };
  // data of the pages that ask the backend when opened (re-rendered when the answer comes)
  const data = { themes: [], activeTheme: null, cache: null, walls: [], busy: '', extras: null, pads: null, padMouse: null, mcp: null, mcpLog: null };
  // A page of several parts: each is read on its own, and one that failed has a row in its place.
  const parts = new Set();
  const part = async (k, fn) => {
    let ok = false;
    try { ok = (await fn()) !== false; } catch (e) { console.error(e); }
    if (ok) parts.delete(k); else parts.add(k);
    render();
  };
  const partRow = (p, k, label) => (parts.has(k) ? [{ key: 'part-' + k, kind: 'action', label, desc: t('set.partFail'), value: t(reading.has(p) ? 'store.loading' : 'cat.retry'), run: () => read(p) }] : []);
  // A loader answers false when the read failed. `lost` keeps those pages, `reading` the ones whose answer is still on its way.
  const load = {
    gamepad: async () => {
      const each = (k, fn) => fn().then((v) => { data[k] = v; render(); }).catch((e) => console.error(e));
      await Promise.all([each('pads', readPads), each('padMouse', askPadMouse)]);
    },
    stream: () => away.load(),
    devices: async () => { if (!isChild()) await Promise.all([sync.load(), signins.load()]); },
    screen: async () => { await askDisplays(); render(); },
    shots: async () => { try { const l = (await loadMedia()).items.filter((x) => !x.clip); data.hasShots = !isChild() && l.length > 0; data.hasFavs = l.some((x) => x.fav && x.game); render(); } catch (e) { console.warn('shots', e); } },   // no screenshots: no switch for them
    data: async () => {
      await Promise.all([part('cache', async () => { data.cache = await api.cacheInfo(); }), part('saves', async () => { data.saves = await api.savesSettings(); }), bk.load()]);
    },
    profiles: () => fp.load(),
    launchers: async () => { await Promise.all([loadEmulators().then(() => render()), part('tp', loadThirdParty), part('extras', loadExtras)]); },
    notifications: () => loadNotes(),
    friends: () => loadFriendsCfg(),
    accounts: async () => { loadSteamAccounts(true); loadFriendsCfg(); if (!isChild()) { retro.load(); part('extras', loadExtras); } await loadAccounts(); },
    addons: () => { if (!isChild()) steamRow.load(); return loadAddons(); },
    pictures: async () => {
      if (isChild()) { await load.shots(); return; }
      await Promise.all([load.shots(), part('themes', async () => { [data.themes, data.activeTheme] = await Promise.all([api.addonsThemes(), api.addonsActiveTheme()]); }),
        part('walls', async () => { data.walls = await api.listWallpapers(); }), part('comp', () => onComp() ? true : loadComponents())]);
    },
    mcp: async () => { try { data.mcp = await api.mcpGet(); } catch (e) { console.error(e); return false; } render(); },
    phone: () => phone.load(),
    mcplog: async () => { try { data.mcpLog = await api.mcpAudit(60); } catch (e) { console.error(e); return false; } render(); },
  };
  const lost = new Set(), reading = new Set();
  async function read(p) {
    const [id, one] = split(p);
    if (!load[id] || reading.has(p)) return;
    reading.add(p);
    if (lost.has(p) || parts.size) render();   // tried again: the row says so
    const ok = await load[id](one);
    reading.delete(p);
    if (ok === false) lost.add(p); else lost.delete(p);
    if (state.overlay === 'settings' && page === p) render();
  }
  // pages that say nothing true before their data is there
  const blank = { accounts: () => !state.accounts.length, friends: () => !state.friendsCfg, mcp: () => !data.mcp, mcplog: () => !data.mcpLog, phone: () => !phone.ready(), profiles: () => !fp.loaded() };
  const pageLost = (p, text) => lostRows(text, () => read(p), reading.has(p));
  const blankRows = (p) => (reading.has(p) && !lost.has(p) ? [{ key: 'wait', kind: 'info', quiet: true, label: t('store.loading') }] : pageLost(p, t(p === 'accounts' ? 'acc.none' : 'set.loadFail')));
  // the assistant side changed something (a call was logged, "always allow" was stored): refresh the page that shows it
  onMcpChanged(() => { if (state.overlay === 'settings' && (page === 'mcp' || page === 'mcplog')) load[page](); });
  const confirm = (anchor, title, doLabel, run) => openMenu(anchor, [{ label: t('ask.cancel'), run: () => {} }, { label: doLabel, run }], { title });
  const fp = createFamilyPages({ rl, show: (p) => open(p), back: () => goBack(), rerender: () => { if (state.overlay === 'settings') render(); }, confirm });
  const steamRow = createSteamRow({ rl, rerender: () => { if (page === 'addons') render(); }, confirm });
  const sizeText = (b) => (b == null ? '' : b <= 0 ? t('set.d.empty') : fmtSize(b));

  const onComp = () => state.components[AI] || null;
  /** The first screen, on the section and the entry used last. */
  function showTop(id, animate = true) {
    if (!page) keepTop();
    top = id; page = null; rl.fi = 0; render(animate);
    if (topKey[top]) rl.focusKey(topKey[top]);
  }
  const keepTop = () => { const r = rl.current(); if (r) topKey[top] = r.key; };
  const goBack = () => {
    if (cameFrom && page === cameFrom.page && cameFrom.below) {
      const { below, before } = cameFrom;
      cameFrom = before; page = below.page; rl.fi = 0; render(true); rl.focusKey(below.key);
      return;
    }
    if (cameFrom && page === cameFrom.page) { set({ overlay: cameFrom.overlay, overlayAt: cameFrom.at }); return; }
    if (!page) { set({ overlay: null }); return; }
    if (page === 'addon') { page = 'addons'; rl.fi = addonsFi; render(true); return; }
    if (DEV_UP[page]) { page = DEV_UP[page]; rl.fi = devFi[page] || 0; render(true); return; }
    const from = page, up = parentOf(page);
    if (TOPS.includes(up)) { showTop(up); return; }
    page = up; rl.fi = 0; render(true);
    if (cameBy[from]) { if (rl.el(cameBy[from])) rl.focusKey(cameBy[from]); else wantKey = cameBy[from]; }
  };
  /** A short way to a row of a page that hangs elsewhere: Back returns here, not to the page above it. */
  const jump = (p, key) => {
    const r = rl.current(), below = { page, key: r && r.key };
    cameFrom = { page: p, below, before: cameFrom };
    open(p);
    if (rl.el(key)) rl.focusKey(key); else wantKey = key;
  };
  const open = (p) => {
    if (p === 'addon') { addonsFi = rl.fi; page = p; rl.fi = 0; render(true); return; }
    const up = parentOf(p), r = rl.current();
    if (!page && up === top) keepTop();
    else if (page === up && r) cameBy[p] = r.key;
    page = p; rl.fi = 0; lost.delete(p); read(p); render(true);
    if (p === 'restore') bk.load(); if (p === 'sync') sync.load(); if (p === 'signins') signins.load();
  };

  // a feature this OS lacks is hidden; until the platform answer arrives (or when it fails) everything shows

  // "Сторонние лаунчеры": an accordion (the list of launchers > a family such as Minecraft > the launchers found for it). Hidden when nothing is found.
  const thirdPartyRows = () => {
    const groups = state.thirdParty;
    if (!groups.length) return [];
    const toggle = (key, fn) => { fn(); render(); rl.focusKey(key); };
    const rows = [{ key: 'tp', kind: 'nav', lead: 'thirdparty', open: tpOpen, label: t('set.l.tp'), desc: groups.map((g) => g.name).join(', '), run: () => toggle('tp', () => { tpOpen = !tpOpen; if (!tpOpen) tpGroup = null; }) }];
    if (!tpOpen) return rows;
    for (const g of groups) {
      const isOpen = tpGroup === g.id, n = g.launchers.length;
      rows.push({ key: 'tpg-' + g.id, kind: 'nav', sub: true, open: isOpen, lead: g.id, label: g.name, desc: t('tp.count', { n, w: plural('u.launcher', n) }), run: () => toggle('tpg-' + g.id, () => { tpGroup = isOpen ? null : g.id; }) });
      if (!isOpen) continue;
      for (const l of g.launchers) {
        // a .jar launcher and no Java on this PC: listed so the user knows why it is missing, but it cannot be started
        if (l.needsJava) { rows.push({ key: `tpl-${g.id}-${l.id}`, kind: 'status', sub: 2, lead: l.id, label: l.name, desc: t('tp.needsJava') }); continue; }
        rows.push({ key: `tpl-${g.id}-${l.id}`, kind: 'action', sub: 2, lead: l.id, label: l.name, desc: l.id === g.current ? t(g.chosen ? 'tp.last' : 'tp.def') : '', value: t('tp.open'), run: () => openThirdParty(g.id, l.id, l.name) });
      }
    }
    return rows;
  };

  /** One switch for the games of all emulators. Nothing is said when none is on this computer. */
  const emulatorRows = (l) => {
    const on = !(state.settings.disabledSources || []).includes('emulators'), e = data.emu || { names: [], waiting: 0 }, n = launcherGameCount('emulators', l ? l.gameCount : 0);
    if (on && !n && !e.names.length) return [];
    const names = e.names.slice(0, 3).join(', ') + (e.names.length > 3 ? ' +' + (e.names.length - 3) : '');
    return [{ key: 'l-emulators', kind: 'toggle', lead: 'emulators', label: sourceName('emulators'), on, run: () => setLauncherEnabled('emulators', !on),
      desc: on ? [gamesCountText(n), names].filter(Boolean).join('  ·  ') : t('wz.l.off') },
    ...(on && e.waiting ? [{ key: 'emu-wait', kind: 'info', quiet: true, label: t('emu.waiting', { n: e.waiting, w: plural('u.gameWait', e.waiting) }) }] : [])];
  };
  const loadEmulators = async () => { data.emu = await api.emulatorsInfo().catch(() => null); };

  /** What the pages in files of their own work with: parts/storepages.js says what it is. */
  const shared = { rl, nav, show: (p) => open(p), back: () => goBack(), rerender: () => { if (state.overlay === 'settings') render(); }, current: () => page, read: (p) => read(p), confirm, data, part, partRow };
  const modules = [createStorePages(shared), createSystemPages(shared)];
  for (const m of modules) { Object.assign(load, m.load); Object.assign(blank, m.blank); }

  // ---- page definitions
  const pages = {
    // the two sections of the first screen: the places to go, and the settings, eight entries that are seen at once
    menu: () => [...placeTiles(() => open('notifications')), ...offerRows(() => rl.el('offer'))],
    root: () => [
      nav('stores', 'set.cat.stores', 'set.cat.storesHint', { icon: 'bag' }),
      nav('profiles', 'set.cat.profiles', 'set.cat.profilesHint', { icon: 'friends', value: fp.name() }),
      nav('pictures', 'set.cat.pictures', 'set.cat.picturesHint', { icon: 'picture' }),
      nav('screen', 'set.cat.screen', 'set.cat.screenHint', { icon: 'fullscreen' }),
      nav('gamepad', 'set.cat.gamepad', 'set.cat.gamepadHint', { icon: 'pad' }),
      nav('devices', 'set.cat.devices', 'set.cat.devicesHint', { icon: 'phone' }),
      nav('addons', 'set.cat.addons', 'set.cat.addonsHint', { icon: 'puzzle', value: state.addons.some((a) => a.enabled) ? String(state.addons.filter((a) => a.enabled).length) : '' }),
      nav('system', 'set.cat.system', 'set.cat.systemHint', { icon: 'settings' }),
    ],

    // what has to do with another device; the sign-ins come first while another computer waits for an answer
    devices: () => {
      const rows = [nav('phone', 'set.cat.phone', 'set.cat.phoneHint'), nav('stream', 'set.cat.stream', 'set.cat.streamHint'), sync.row()];
      return signins.asked() ? [signins.row(), ...rows] : [...rows, signins.row()];
    },

    launchers: () => {
      const map = new Map(state.launchers.map((l) => [l.source, l]));
      const all = byLauncherOrder([...KNOWN, ...state.launchers.map((l) => l.source).filter((s) => !KNOWN.includes(s))], (s) => s);
      const found = all.filter((s) => !NOT_A_STORE.includes(s) && launcherFound(map.get(s)));
      const missing = KNOWN.filter((s) => !found.includes(s) && !OPTIONAL_LAUNCHERS.includes(s)).map(sourceName);
      const off = new Set(state.settings.disabledSources || []);
      const rows = [{ key: 'intro', kind: 'info', label: t('set.l.intro') }];
      if (!found.length) rows.push({ key: 'none', kind: 'info', label: t('set.l.none') });
      for (const s of found) {
        const n = launcherGameCount(s, map.get(s).gameCount);
        rows.push({ key: 'l-' + s, kind: 'toggle', lead: s, label: sourceName(s), desc: off.has(s) ? t('wz.l.off') : gamesCountText(n),
          on: !off.has(s), run: () => setLauncherEnabled(s, off.has(s)) }, ...(off.has(s) ? [] : lacksRow(s)));
      }
      rows.push(...emulatorRows(map.get('emulators')), ...thirdPartyRows(), ...partRow('launchers', 'tp', t('set.l.tp')));
      if (missing.length && found.length) rows.push({ key: 'missing', kind: 'info', quiet: true, label: t('set.l.missing') + ': ' + missing.join(', ') });
      const cfg = state.settings;
      rows.push({ key: 'h-lib', kind: 'head', label: t('set.cat.library') },
        { key: 'lib-now', kind: 'action', value: scanning || state.refreshing ? t('set.lib.scanning') : '', run: rescan },
        { key: 'outside', kind: 'toggle', desc: t('set.d.outsideHint'), on: cfg.noticeOutside, run: () => patchSettings({ noticeOutside: !cfg.noticeOutside }) });   // with a PIN on them they show only in their own tab
      const x = data.extras;
      if (x) rows.push({ key: 'hltb', kind: 'toggle', desc: t('set.x.hltbHint'), on: !!x.hltb, run: () => saveExtras({ hltb: !x.hltb }) });
      rows.push(...partRow('launchers', 'extras', t('set.x.hltb')), { key: 'report', kind: 'action', desc: t('set.l.reportHint'), run: copyDetectionReport });
      return rows;
    },

    accounts: () => [...accountRows(accOpen, {
      toggle: (p) => { accOpen = accOpen === p ? null : p; render(); rl.focusKey('plat-' + p); },
      anchor: (k) => rl.el(k),
      account: (p, acc) => { accDetail = { p, id: acc.id }; open('account'); },
    }), ...achievementRows()],

    account: () => {
      const acc = accDetail && platformAccounts(accDetail.p).find((a) => a.id === accDetail.id);
      if (!acc) return [{ key: 'gone', kind: 'info', label: t('addon.removed') }];
      return accountDetailRows(accDetail.p, acc, { anchor: (k) => rl.el(k), done: () => { if (page === 'account') goBack(); } });
    },

    friends: () => {
      const c = state.friendsCfg;
      const rows = [{ key: 'intro', kind: 'info', label: t('wz.f.local') }];
      rows.push({ key: 'master', kind: 'toggle', desc: t('wz.f.masterHint'), on: c.enabled, run: () => setFriendsCfg({ enabled: !c.enabled }) });
      if (c.enabled) {
        rows.push({ key: 'social', kind: 'toggle', desc: t('soc.setHint'), on: c.social, run: () => setSocial({ on: !c.social }) });
        if (c.social) rows.push({ key: 'social-card', kind: 'toggle', desc: t('soc.setCardHint'), on: c.announce, run: () => setSocial({ announce: !c.announce }) });
        if (c.social && c.muted) rows.push({ key: 'social-muted', kind: 'action', label: t('soc.setMuted'), desc: t('soc.setMutedHint', { n: c.muted }), run: () => setSocial({ unmute: true }) });
        if (c.social) rows.push({ key: 'social-note', kind: 'info', quiet: true, label: t('soc.setNote') });
      }
      for (const m of friendPlatforms(c)) {
        // not connected: the row signs in (the platform's normal flow); a switch appears only once the account is connected
        if (!m.connected) rows.push({ key: 'p-' + m.platform, kind: 'action', mark: m.platform, label: m.name, desc: m.status, value: m.actionLabel, run: m.platform === 'steam' && !m.busy ? () => steamFriends(m.act) : m.act });
        else rows.push({ key: 'p-' + m.platform, kind: 'toggle', mark: m.platform, label: m.name, desc: m.status, on: m.on, run: () => setFriendsCfg({ platform: m.platform, on: !m.on }) });
      }
      rows.push({ key: 'xbox-note', kind: 'info', quiet: true, label: t('set.f.xboxNote') });
      if (c.linked) rows.push({ key: 'linked', kind: 'info', quiet: true, label: t('set.f.linked', { n: c.linked }) });
      if (c.enabled && !(cameFrom && cameFrom.overlay === 'friends')) rows.push({ key: 'open', kind: 'nav', label: t('set.f.open'), run: () => openFriends('settings', { page: 'friends', key: 'open' }) });
      return rows;
    },

    pictures: () => {
      const c = onComp(), s = state.settings;
      const busy = c && c.state === 'downloading', ready = c && c.state === 'ready', failed = c && c.state === 'failed';
      const mb = c && c.sizeBytes ? Math.round(c.sizeBytes / 1048576) : 45;
      const aiOn = !!(s.aiUpscale && ready) || !!busy;
      const noVulkan = !!(state.env && state.env.vulkan === false);
      const wp = s.wallpaper ? (data.walls.find((w) => w.path === s.wallpaper) || { name: s.wallpaper.split(/[\\/]/).pop().replace(/\.[^.]+$/, '') }).name : t('set.p.wallNone');
      const rows = [
        { key: 'nav-home', kind: 'nav', desc: t('set.cat.homeHint'), run: () => openArrange('settings') },
        { key: 'theme', kind: 'action', chev: true, value: data.activeTheme ? loc(data.activeTheme.name) : t('theme.' + (s.theme || 'dark')),
          run: () => openMenu(rl.el('theme'), [...THEMES.map((x) => ({ check: !data.activeTheme && (s.theme || 'dark') === x, label: t('theme.' + x), run: () => pickTheme(x) })),
            ...data.themes.map((th) => ({ check: !!data.activeTheme && data.activeTheme.addon === th.addon && data.activeTheme.id === th.id, label: loc(th.addonName) + '  ·  ' + loc(th.name), run: () => pickAddonTheme(th) }))], { title: t('set.p.theme') }) },
        ...partRow('pictures', 'themes', t('set.p.addonThemes')),
        { key: 'accent', kind: 'action', chev: true, value: t('accent.' + (s.accent || 'white')),
          run: () => openMenu(rl.el('accent'), ACCENTS.map((x) => ({ check: (s.accent || 'white') === x, label: t('accent.' + x), run: () => patchSettings({ accent: x }) })), { title: t('set.p.accent') }) },
        { key: 'wall', kind: 'action', chev: true, value: wp, run: () => wallpaperMenu() },
        { key: 'idle', kind: 'action', chev: true, desc: t('set.w.idleHint'), value: idleText(state.settings.idleScreen || 0),
          run: () => openMenu(rl.el('idle'), [...[0, 3, 5, 10].map((n) => ({ label: idleText(n), check: (state.settings.idleScreen || 0) === n, run: () => patchSettings({ idleScreen: n }) })),
            ...(state.settings.idleScreen && data.hasShots ? [{ label: t('set.w.idleShots'), sep: true, check: !!state.settings.idleShots, run: () => patchSettings({ idleShots: !state.settings.idleShots, idleFavs: false }) }] : []),
            ...(state.settings.idleScreen && (data.hasFavs || state.settings.idleFavs) ? [{ label: t('set.w.idleFavs'), sep: !data.hasShots, check: !!state.settings.idleFavs, run: () => patchSettings({ idleFavs: !state.settings.idleFavs, idleShots: false }) }] : [])], { title: t('set.w.idle') }) },
        ...partRow('pictures', 'walls', t('set.p.wallList')),
        { key: 'steam', kind: 'toggle', desc: t('set.p.steamHint'), on: s.downloadArt !== false, run: () => patchSettings({ downloadArt: !(s.downloadArt !== false) }) },
        ...(s.downloadArt === false ? [] : [{ key: 'bytitle', kind: 'toggle', desc: t('set.p.titleHint'), on: s.artByTitle !== false, run: () => patchSettings({ artByTitle: s.artByTitle === false }) }]),
        // one switch: it downloads the network by itself and stops the download when it is turned off again
        { key: 'ai', kind: 'toggle', on: aiOn && !noVulkan, bar: busy ? c.progress : null,
          desc: noVulkan ? t('set.p.noVulkan') : busy ? t('set.p.busy', { p: Math.round(c.progress * 100) }) : failed ? plainError(c.error) : t(ready ? 'set.p.aiHint' : 'set.p.aiGet', { mb }),
          run: () => {
            if (noVulkan) return;
            if (busy) cancelComponent(AI);
            else if (aiOn) patchSettings({ aiUpscale: false });
            else if (ready) patchSettings({ aiUpscale: true });
            else installComponent(AI);
          } },
        ...partRow('pictures', 'comp', t('set.p.ai')),
        { key: 'sounds', kind: 'toggle', on: !!s.uiSounds, run: async () => { const on = !s.uiSounds; await patchSettings({ uiSounds: on }); if (on && await syncSounds()) sound('select'); } },
      ];
      return rows;
    },

    shop: () => {
      const s = state.shopSettings || { region: 'RU', hideRiskySellers: true };
      const act = shopSources(s), catOk = (k) => (s.sources || {})[k] !== false;
      return [
        { key: 'intro', kind: 'info', label: t('set.shop.regionHint') },
        { key: 'h-prices', kind: 'head', label: t('set.shop.hPrices') },
        { key: 'region', kind: 'action', chev: true, value: regionName(s.region),
          run: () => pickSearch(rl.el('region'), { title: t('set.shop.region'), first: REGIONS, all: ALL_REGIONS, name: regionName, current: s.region, pick: async (r) => { await saveShopSettings({ region: r }); rl.focusKey('region'); } }) },
        { key: 'currency', kind: 'action', chev: true, desc: s.currency ? t('set.shop.currencyHint') : '', value: s.currency ? currencyName(s.currency) : t('set.shop.curAuto', { cur: REGION_CURRENCY[s.region] || '—' }),
          run: async () => {
            const rates = await loadRates();
            if (!rates || !rates.perRub) { toast(t('set.shop.curOffline')); return; }
            const all = ['RUB', ...Object.keys(rates.perRub)];
            pickSearch(rl.el('currency'), { title: t('set.shop.currency'), first: ['', ...CURRENCIES.filter((c) => all.includes(c))], all, name: (c) => (c ? currencyName(c) : t('set.shop.curAuto', { cur: REGION_CURRENCY[s.region] || '—' })),
              current: s.currency || '', pick: (c) => saveShopSettings({ currency: c }) });
          } },
        ...(act.plati ? [{ key: 'risky', kind: 'toggle', desc: t('set.shop.riskyHint'), on: s.hideRiskySellers !== false, run: () => saveShopSettings({ hideRiskySellers: s.hideRiskySellers === false }) }] : []),
        // where prices come from: each source on / off (untouched ones follow the region: plati.ru only in the CIS)
        { key: 'h-src', kind: 'head', label: t('set.shop.hSources') },
        ...['steam', 'gog', 'epic', 'plati'].map((k) => ({ key: 'src-' + k, kind: 'toggle', label: t('set.shop.src.' + k), desc: t('set.shop.src.' + k + 'Hint'), on: !!act[k],
          // plati.ru adds / removes the sellers row above: focus stays on the toggle that was pressed, not on its old index
          run: async () => { await saveShopSettings({ sources: { ...(s.sources || {}), [k]: !act[k] } }); rl.focusKey('src-' + k); } })),
        // catalogue rows are their own opt-in; a store switched off by hand offers none (it would not load)
        ...(catOk('gog') || catOk('epic') ? [{ key: 'h-cat', kind: 'head', label: t('set.shop.hCatalog') }] : []),
        ...(catOk('gog') ? [{ key: 'gog', kind: 'toggle', desc: t('set.shop.gogHint'), on: s.gogCatalog !== false, run: () => saveShopSettings({ gogCatalog: s.gogCatalog === false }) }] : []),
        ...(catOk('epic') ? [{ key: 'epic', kind: 'toggle', desc: t('set.shop.epicHint'), on: !!s.epicCatalog, run: () => saveShopSettings({ epicCatalog: !s.epicCatalog }) }] : []),
        { key: 'note', kind: 'info', quiet: true, label: t('set.shop.note') },
      ];
    },

    language: () => [
      ...['auto', ...LANGS.map((l) => l.id)].map((l) => ({ key: 'lang-' + l, kind: 'radio', label: langName(l), lang: l === 'auto' ? null : l, on: (state.settings.language || 'auto') === l,
        run: () => { if ((state.settings.language || 'auto') !== l) patchSettings({ language: l }).then(() => location.reload()); } })),
      { key: 'note', kind: 'info', quiet: true, label: t('set.lang.note') },
    ],

    screen: () => [
      fullScreenRow(),
      { key: 'size', kind: 'action', chev: true, desc: t('set.w.sizeHint'), value: sizeWord(),
        run: () => openMenu(rl.el('size'), Object.keys(SIZES).map((x) => ({ check: sizeNow() === x, label: sizeName(x), run: () => patchSettings(SIZES[x]) })), { title: t('set.w.size') }) },
      { key: 'contrast', kind: 'action', chev: true, value: wordOf('set.w.contrast.', state.settings.contrast || 'auto'),
        run: () => openMenu(rl.el('contrast'), CONTRASTS.map((x) => ({ check: (state.settings.contrast || 'auto') === x, label: wordOf('set.w.contrast.', x), run: () => patchSettings({ contrast: x }) })), { title: t('set.w.contrast') }) },
      { key: 'motion', kind: 'toggle', on: !!state.settings.reduceMotion, run: () => patchSettings({ reduceMotion: !state.settings.reduceMotion }) },
      { key: 'read', kind: 'toggle', desc: t('set.w.readHint'), on: !!state.settings.readAloud, run: () => patchSettings({ readAloud: !state.settings.readAloud }) },
      { key: 'edges', kind: 'nav', desc: t('set.w.edgesHint'), value: edgeText(state.settings.screenEdges), run: () => openEdges({ page: 'screen', key: 'edges' }) },
    ],

    window: () => [
      { key: 'auto', kind: 'toggle', on: !!state.settings.autostart, run: () => setAutostart(!state.settings.autostart) },
      // the two ways to come up exclude each other, so they are one choice
      { key: 'start', kind: 'action', chev: true, desc: t('set.w.startHint'), value: t('set.w.start.' + startMode()),
        run: () => openMenu(rl.el('start'), [...['same', 'big', ...(isChild() ? [] : ['mini'])].map((x) => ({ label: t('set.w.start.' + x), check: startMode() === x, run: () => patchSettings({ bigScreen: x === 'big', ...(isChild() ? {} : { startMinimized: x === 'mini' }) }) })),
          ...(feature('padWatch') && !isChild() ? [{ label: t('set.w.bigPad'), sep: true, check: !!state.settings.bigScreenOnPad, run: () => patchSettings({ bigScreenOnPad: !state.settings.bigScreenOnPad }) }] : [])], { title: t('set.w.start') }) },
      { key: 'tray', kind: 'toggle', desc: t('set.w.trayHint'), on: !!state.settings.tray, run: () => patchSettings({ tray: !state.settings.tray }) },
    ],

    gamepad: () => {
      const s = state.settings, v = s.vibration || 'soft', lb = s.lightBar || 'keep', yes = s.padConfirm || 'auto';
      const choice = (key, label, desc, now, list, name, save) => ({ key, kind: 'action', chev: true, label: t(label), desc: desc && t(desc), value: name(now),
        run: () => openMenu(rl.el(key), list.map((x) => ({ check: now === x, label: name(x), run: () => save(x) })), { title: t(label) }) });
      const here = anyPad(data.pads);
      // the page of the system leads to all its other settings: not for a child
      const rows = [{ key: 'pair', kind: 'action', chev: true, desc: t('pp.rowHint'), run: () => import('../parts/padpair.js').then((m) => m.choosePad(rl.el('pair'))) }];
      if (data.pads && !here) rows.push({ key: 'pads', kind: 'info', quiet: true, label: t('set.g.none') });
      if (!here) return rows;
      rows.push({ key: 'try', kind: 'nav', desc: t('ctl.tryHint'), value: (data.pads ? data.pads.list : []).map((p) => [p.name, p.charge].filter(Boolean).join('  ·  ')).join(',   '), run: () => openPadTest('settings') });
      rows.push(choice('confirm', 'ctl.confirm', 'ctl.c.autoWhat', yes, ['auto', 'bottom', 'right'], (x) => t('ctl.c.' + x), (x) => patchSettings({ padConfirm: x })));
      const pm = data.padMouse;
      if (pm && pm.usable) {
        // macOS: on only with the system's permission; the row asks for it
        rows.push(choice('mouse', 'ctl.mouse', pm.allowed ? 'ctl.mouseHint' : 'ctl.mouseAsk', s.padMouse && pm.allowed ? s.padMouseSpeed || 'standard' : 'off', ['off', 'slow', 'standard', 'fast'], (x) => t('ctl.m.' + x),
          async (x) => { await patchSettings(x === 'off' ? { padMouse: false } : { padMouse: true, padMouseSpeed: x }); if (x !== 'off' && !pm.allowed) await api.padMouseAsk(); data.padMouse = await askPadMouse(); render(); }));
      }
      rows.push(choice('vib', 'set.g.vib', 'set.g.vibHint', v, ['off', 'soft', 'normal', 'strong'], (x) => t('set.g.v.' + x), (x) => { patchSettings({ vibration: x }).then(() => { if (x !== 'off') buzz('preview', true); }); }));
      rows.push(choice('light', 'set.g.light', '', lb, ['keep', 'dim', 'off'], (x) => t('set.g.l.' + x), (x) => patchSettings({ lightBar: x })));
      return rows;
    },

    // the messages first, the newest in focus; what the page can be told to do stands behind them
    notifications: () => {
      const n = state.notes, toastOn = !!(state.shopSettings && state.shopSettings.notifyToast);
      // the choice itself is on the page about the start of Hex, with the other things Hex does while nobody looks
      const tell = pages.start ? (isChild() || !feature('notifications') ? [] : [{ key: 'nav-notices', kind: 'nav', label: t('set.n.toast'), run: () => jump('start', 'notices') }]) : [
        { key: 'toast', kind: 'toggle', desc: t('set.n.toastHint'), on: toastOn, run: () => saveShopSettings({ notifyToast: !toastOn }) },
        { key: 'updates', kind: 'toggle', desc: t('set.n.updatesHint'), on: !!state.settings.notifyUpdates, run: () => patchSettings({ notifyUpdates: !state.settings.notifyUpdates }) },
      ];
      if (!n.items.length) return [...tell, ...(lost.has('notifications') ? pageLost('notifications', t('set.n.fail')) : [{ key: 'none', kind: 'info', label: t('set.n.none') }]), { key: 'about', kind: 'info', quiet: true, label: t('set.n.about') }];
      seen(n.items);
      return [
        ...n.items.slice(0, 30).map((x) => ({ key: 'note-' + x.id, ...(x.kind === 'time' ? { kind: 'item' } : { kind: 'nav' }), label: noteText(x), desc: noteAge(x), value: x.read && !fresh.has(x.id) ? '' : t('set.n.new'), run: () => openNote(x) })),
        ...(tell.length ? [{ key: 'h-tell', kind: 'head', label: t('set.title') }, ...tell] : []),
        ...awayRows([{ key: 'clear', label: t('set.n.clearIt'), run: () => confirm(rl.el('clear'), t('set.n.clearAsk'), t('set.n.clearDo'), () => clearNotes()) }]),
      ];
    },

    ...fp.pages,

    data: () => {
      const c = data.cache;
      return [
        ...bk.dataRows(),
        ...(data.saves && !parts.has('saves') ? [{ key: 'saves', kind: 'toggle', desc: t('set.d.savesHint'), on: data.saves.autoAll, run: () => { data.saves.autoAll = !data.saves.autoAll; render(); api.savesSet({ autoAll: data.saves.autoAll }).catch((e) => { console.error(e); data.saves.autoAll = !data.saves.autoAll; toast(t('toast.saveFail')); render(); }); } }] : []),
        ...partRow('data', 'saves', t('set.d.saves')),
        { key: 'h-pc', kind: 'head', label: t('bk.headOther') },
        { key: 'cache', kind: 'action', chev: true, desc: t('set.d.clearHint'), value: c ? sizeText(c.storeBytes + c.artBytes) : '', run: cacheMenu },
        ...partRow('data', 'cache', t('set.d.cacheSize')),
        { key: 'bug', kind: 'action', chev: true, desc: t('bug.rowHint'), value: data.busy === 'diag' ? t('set.d.working') : '',
          run: () => openMenu(rl.el('bug'), [{ label: t('bug.write'), run: () => reportBug() }, { label: t('bug.file'), run: () => exportDiag() }], { title: t('bug.report') }) },
        bk.folderNote(),
      ];
    },
    ...bk.pages,
    sync: () => sync.page(),
    stream: () => away.page(),
    streamgames: () => away.gamesPage(),
    signins: () => signins.page(),
    phone: () => phone.page(),

    addons: () => {
      const more = [nav('mcp', 'set.cat.mcp', 'set.cat.mcpHint'), ...steamRow.rows()];   // the other programs Hex is open to
      return ap.list(more, lost.has('addons') && !state.addons.length ? pageLost('addons', t('set.loadFail')) : null);
    },
    addon: () => ap.detail(),
    ...ap.pages,
    ...dev.pages,
    // AI assistants (MCP): one switch, one copy-able setup, the log, and a way to cut everyone off. Details: docs/mcp.md
    mcp: () => {
      const m = data.mcp;
      const rows = [{ key: 'intro', kind: 'info', label: t('set.mcp.intro') }];
      rows.push({ key: 'master', kind: 'toggle', label: t('set.mcp.master'), desc: m.error ? t('set.mcp.err', { e: m.error }) : m.enabled ? t('set.mcp.on') : t('set.mcp.off'), on: m.enabled, run: () => mcpSet({ enable: !m.enabled }) });
      if (m.enabled) {
        rows.push({ key: 'copy', kind: 'action', chev: true, label: t('set.mcp.copy'), desc: t('set.mcp.copyHint'), run: () => mcpCopyMenu(m) });
        rows.push({ key: 'log', kind: 'nav', label: t('set.mcp.log'), desc: t('set.mcp.logHint'), run: () => open('mcplog') });
        if (m.trusted.length) rows.push({ key: 'forget', kind: 'action', label: t('set.mcp.forget'), desc: t('set.mcp.trusted', { names: m.trusted.join(', ') }), run: () => mcpSet({ forget: true }) });
      }
      rows.push({ key: 'note', kind: 'info', quiet: true, label: t('set.mcp.note', { v: m.protocol }) });
      if (m.enabled) rows.push(...awayRows([{ key: 'revoke', label: t('set.mcp.revokeAll'), desc: t('set.mcp.revokeHint'), run: () => confirm(rl.el('revoke'), t('set.mcp.revokeAsk'), t('set.mcp.revokeDo'), () => mcpSet({ revoke: true })) }], t('set.mcp.off2')));
      return rows;
    },

    mcplog: () => {
      const rows = [];
      if (!data.mcpLog.length) rows.push({ key: 'none', kind: 'info', label: t('set.mcp.logEmpty') });
      data.mcpLog.forEach((e, i) => rows.push({ key: 'e-' + i, kind: 'info', label: t('mcp.t.' + e.tool) === 'mcp.t.' + e.tool ? e.tool : t('mcp.t.' + e.tool), desc: noteAge({ at: e.at }) + ' · ' + e.client + (e.note ? ' · ' + e.note : ''), value: e.tool.startsWith('mcp_') || e.tool === 'revoke' ? '' : t('mcp.o.' + e.outcome) }));
      if (data.mcpLog.length) rows.push(...awayRows([{ key: 'clear', label: t('set.mcp.logClear'), run: () => confirm(rl.el('clear'), t('set.mcp.logClearAsk'), t('set.mcp.logClear'), async () => { try { await api.mcpAuditClear(); data.mcpLog = []; } catch (e) { console.error(e); } render(); }) }]));
      return rows;
    },

    // the pages that have a file of their own; they go before an old page of the same name
    ...modules[0].pages,
    ...modules[1].pages,
  };
  function nav(p, label, hintKey, more) { return { key: 'nav-' + p, kind: 'nav', label: t(label), desc: hintKey ? t(hintKey) : '', run: () => open(p), ...more }; }

  // ---- optional data: the achievements of the Steam account (Accounts) and the time to beat (Launchers and library)
  const loadExtras = async () => { data.extras = await api.getExtrasSettings(); set({ steamKeySet: !!data.extras.hasKey }); };
  function achievementRows() {
    const x = data.extras, key = state.steamKeySet;
    const steam = !x || isChild() ? [] : [
      { key: 'ach', kind: 'toggle', desc: t('set.x.achHint'), on: !!x.enabled, run: () => saveExtras({ enabled: !x.enabled }) },
      { key: 'profile', kind: 'action', chev: true, desc: t('set.x.profileHint'), value: x.profile || t('set.x.profileAuto'), run: () => profileFlow(x) },
      { key: 'steam-key', kind: 'action', chev: true, desc: t(key ? 'wz.f.keySet' : 'wz.f.keyHint'), value: t(key ? 'set.x.keySet' : 'set.x.keyNone'),
        run: () => openMenu(rl.el('steam-key'), [{ label: t(key ? 'ra.change' : 'ra.enter'), run: askSteamKey }, { label: t('wz.f.keyHow'), run: openSteamKeyHelp }, ...(key ? [{ label: t('set.x.keyClear'), sep: true, run: clearSteamKey }] : [])], { title: t('wz.f.key') }) },
    ];
    const rows = [...steam, ...partRow('accounts', 'extras', t('set.x.ach')), ...retro.rows()];
    return rows.length ? [{ key: 'h-ach', kind: 'head', label: t('acc.hAch') }, ...rows] : [];
  }
  /** Friends of Steam come from the sign-in or, for a hidden profile, from the user's own key. */
  const steamFriends = (signIn) => openMenu(rl.el('p-steam'), [{ label: t('acc.signIn'), run: signIn }, { label: t('wz.f.key') + '…', run: askSteamKey }, { label: t('wz.f.keyHow'), run: openSteamKeyHelp }], { title: t('set.f.steamNeed') });
  async function saveExtras(patch) {
    try { data.extras = await api.setExtrasSettings(patch); forgetOptional(); }
    catch (e) { console.error('extras settings rejected'); toast(t('toast.saveFail')); }
    render();
  }
  async function askProfile(x) {
    const v = await askText({ title: t('set.x.profileAsk'), hint: t('set.x.profileAskHint'), placeholder: t('set.x.profilePh'), okLabel: t('lo.save'), value: x.profile || '' });
    if (v) saveExtras({ profile: v });
  }
  function profileFlow(x) {
    if (!x.profile) return askProfile(x);
    openMenu(rl.el('profile'), [{ label: t('set.x.profileAsk'), run: () => askProfile(x) }, { label: t('set.x.profileClear'), run: () => saveExtras({ profile: '' }) }], { title: t('set.x.profile') });
  }

  // a built-in theme clears the add-on theme; an add-on theme sets only the colours it names (js/addons.js applyAddonTheme)
  async function pickTheme(x) {
    if (data.activeTheme) { try { await api.addonsSetTheme(null, null); } catch (e) { console.error(e); } data.activeTheme = null; applyAddonTheme(null); }
    patchSettings({ theme: x }); render();
  }
  async function pickAddonTheme(th) {
    try { data.activeTheme = await api.addonsSetTheme(th.addon, th.id); applyAddonTheme(data.activeTheme); } catch (e) { console.error(e); toast(t('toast.saveFail')); }
    render();
  }
  // ---- AI assistants (MCP)
  async function mcpSet({ enable, revoke, forget }) {
    try {
      data.mcp = enable != null ? await api.mcpSetEnabled(enable) : revoke ? await api.mcpRevoke() : await api.mcpForgetClients();
      if (revoke) toast(t('set.mcp.revoked'), 6000);
    } catch (e) { console.error(e); toast(t('toast.saveFail')); }
    render();
  }
  function mcpCopyMenu(m) {
    const copy = async (text) => {
      try { await navigator.clipboard.writeText(text); toast(t('set.mcp.copied')); } catch (e) { console.error(e); toast(t('set.mcp.copyFail')); }
    };
    openMenu(rl.el('copy'), [
      { label: t('set.mcp.cd'), run: () => copy(m.claudeDesktop) },
      { label: t('set.mcp.cc'), run: () => copy(m.claudeCode) },
      { label: t('set.mcp.other'), run: () => copy(m.generic) },
    ], { title: t('set.mcp.copy') });
  }

  // ---- notifications: a list that is on the screen is read. What was new when the page opened keeps its mark until the page is left.
  const fresh = new Set();
  function seen(items) {
    if (document.hidden) return;   // looked at later: see the listener below
    const more = items.filter((x) => !x.read && !fresh.has(x.id));
    if (!more.length) return;
    for (const x of more) fresh.add(x.id);
    markAllRead();
  }
  document.addEventListener('visibilitychange', () => { if (!document.hidden && state.overlay === 'settings' && page === 'notifications') render(); });
  for (const e of ['gamepadconnected', 'gamepaddisconnected']) window.addEventListener(e, () => { if (state.overlay === 'settings' && page === 'gamepad') load.gamepad(); });   // its rows come and go with the pad

  // ---- system helpers
  /** The display for full screen: its name, or its place in the list; the size tells two of them apart. */
  const screenText = (s, i) => (s.name || t('set.w.where.n', { n: i + 1 })) + '  ·  ' + s.w + ' × ' + s.h;
  function whereText() {
    const now = state.settings.fullScreenOn, i = now ? fullScreenChoice().screens.findIndex((s) => s.id === now.id) : -1;
    return !now ? t('set.w.where.here') : i < 0 ? t('set.w.where.away', { name: now.name || t('set.w.where.other') }) : fullScreenChoice().screens[i].name || t('set.w.where.n', { n: i + 1 });
  }
  /** With one display there is only yes and no; with several the choice says on which. */
  function fullScreenRow() {
    const { offered } = fullScreenChoice();
    if (!offered) return { key: 'fs', kind: 'toggle', on: !!state.fullscreen, run: () => toggleFullscreen() };
    return { key: 'fs', kind: 'action', chev: true, desc: state.fullscreen && state.settings.fullScreenOn ? t('set.w.whereHint') : '', value: state.fullscreen ? whereText() : t('set.w.where.none'), run: whereMenu };
  }
  function whereMenu() {
    const full = !!state.fullscreen, now = state.settings.fullScreenOn, { screens } = fullScreenChoice(), away = now && !screens.some((s) => s.id === now.id);
    const go = (on) => async () => { await patchSettings({ fullScreenOn: on }); if (!state.fullscreen) toggleFullscreen(true); };   // a window that is full screen already moves by itself
    openMenu(rl.el('fs'), [{ label: t('set.w.where.none'), check: !full, run: () => { if (full) toggleFullscreen(false); } },
      { label: t('set.w.where.here'), check: full && !now, run: go(null) },
      ...screens.map((s, i) => ({ label: screenText(s, i), check: full && !!now && now.id === s.id, run: go({ id: s.id, name: s.name }) })),
      ...(away && full ? [{ label: whereText(), check: true, run: () => {} }] : [])], { title: t('set.w.fullscreen') });
  }
  /** "Size" stands for two settings. A pair an older Hex left behind is shown as it is and stays until another size is chosen. */
  const SIZES = { auto: { uiScale: 100, textSize: 'auto' }, smaller: { uiScale: 90, textSize: 'standard' }, standard: { uiScale: 100, textSize: 'standard' }, large: { uiScale: 100, textSize: 'large' }, largest: { uiScale: 100, textSize: 'largest' } };
  const sizeName = (x) => (x === 'smaller' ? t('set.w.size.smaller') : ['large', 'largest'].includes(x) ? t('set.w.size.' + x) : wordOf('set.w.text.', x));
  function sizeNow() {
    const scale = state.settings.uiScale || 100, text = state.settings.textSize || 'auto';
    if (scale < 100) return text === 'auto' || text === 'standard' ? 'smaller' : null;
    return SIZES[text] ? text : 'auto';
  }
  const sizeWord = () => (sizeNow() ? sizeName(sizeNow()) : t('set.w.size.smaller') + '  ·  ' + sizeName(state.settings.textSize));
  const startMode = () => (state.settings.bigScreen ? 'big' : state.settings.startMinimized ? 'mini' : 'same');
  const idleText = (n) => (n ? t('set.w.idle.n', { n }) : t('set.w.idle.0'));
  function wallpaperMenu() {
    const cur = state.settings.wallpaper;
    const items = [{ check: !cur, label: t('set.p.wallNone'), run: () => patchSettings({ wallpaper: null }) },
      ...data.walls.map((w) => ({ check: cur === w.path, label: w.name, run: () => patchSettings({ wallpaper: w.path }) })),
      // wallpapers of add-ons: the image is copied into the wallpapers folder, then it is a wallpaper like any other
      ...addonWallpapers().map((w, i) => ({ label: loc(w.addonName) + '  ·  ' + w.name, sep: i === 0, run: async () => { try { await patchSettings({ wallpaper: await applyAddonWallpaper(w.addon, w.id) }); data.walls = await api.listWallpapers(); } catch (e) { console.error(e); toast(t('toast.saveFail')); } } })),
      { label: t('set.p.wallFolder'), run: () => { api.openWallpapersFolder().catch(() => {}); toast(t('set.p.wallFolderHint')); } }];
    openMenu(rl.el('wall'), items, { title: t('set.p.wall') });
  }
  const cacheMenu = () => {
    const c = data.cache, row = (kind, name, bytes) => ({ label: t(name) + (c ? '  ·  ' + sizeText(bytes(c)) : ''), run: () => clearCache(kind) });
    openMenu(rl.el('cache'), [{ label: t('ask.cancel'), run: () => {} }, row('store', 'set.d.cStore', (x) => x.storeBytes), row('art', 'set.d.cArt', (x) => x.artBytes)], { title: t('set.d.clear') });
  };
  async function clearCache(kind) {
    try { data.cache = await api.clearCache(kind); toast(t('set.d.cleared')); } catch (e) { console.error(e); toast(t('toast.saveFail')); }
    render();
  }
  async function exportDiag() {
    if (data.busy) return;
    data.busy = 'diag'; render();
    await saveDiag();
    data.busy = ''; render();
  }
  // ---- rendering
  const titleOf = (p) => { const [id, one] = split(p), m = modules.find((x) => x.pages[id] && x.title); return (m && m.title(id, one)) || nameOf(p); };
  const nameOf = (p) => (p === 'addon' ? ap.title() : ap.pages[p] ? ap.title(p) : DEV_UP[p] ? dev.title(p) : p === 'account' ? platformAccounts(accDetail.p).find((a) => a.id === accDetail.id).name : p === 'restoreone' ? bk.title() : p === 'profile' ? fp.title() : t('set.cat.' + p));
  function render(animate = false) {
    if ((page === 'addon' || page === 'addonmore') && ap.isGone()) { page = 'addons'; rl.fi = addonsFi; }
    const accNow = page === 'account' && accDetail ? platformAccounts(accDetail.p).find((a) => a.id === accDetail.id) : null;
    if (page === 'account' && !accNow) { page = 'accounts'; accDetail = null; rl.fi = 0; wantKey = cameBy.account; }   // the account was removed or signed out
    if (page === 'profile' && fp.loaded() && fp.gone()) page = 'profiles';
    const [id, one] = split(page || top);
    for (const m of modules) if (page && m.pages[id] && m.gone && m.gone(id, one)) { goBack(); return; }
    tabBar.hidden = !!page; title.classList.toggle('sr-only', !page);   // the two sections stand there; who listens still hears where they are
    for (const x of TOPS) { tabs[x].classList.toggle('active', x === top); tabs[x].setAttribute('aria-current', String(x === top)); }
    title.textContent = page ? titleOf(page) : t(top === 'menu' ? 'hint.menu' : 'set.title');
    const up = page && (page === 'addon' ? 'addons' : DEV_UP[page] || parentOf(page));
    over.hidden = !up || TOPS.includes(up);   // a page below a page says whose it is
    over.textContent = over.hidden ? '' : titleOf(up);
    if (!page) offerSeen();
    const rows = blank[id] && blank[id](one) ? blankRows(page) : pages[id](one);
    rl.render(id === 'menu' ? rows : shownRows(rows, id), { scope: page || top, animate });
    if (wantKey && rl.el(wantKey)) { rl.focusKey(wantKey); wantKey = null; }
  }

  subscribe((keys) => {
    if (keys.has('overlay')) {
      const on = state.overlay === 'settings';
      root.hidden = !on;
      if (on) {
        const at = takeOverlayAt();   // back from the screen a row opened: the same page and row
        const { page: want, key: row } = at ? arrive(at.page, at.key) : arrive(state.settingsPage); state.settingsPage = null;
        fresh.clear();
        cameFrom = !at ? null : at.out ? { page: want, ...at.out } : at.from ? { page: want, overlay: 'search', at: at.from } : cameFrom;   // `at` without them: back from a screen of this page
        accOpen = null; tpOpen = false; tpGroup = null; rl.reset(); lost.clear(); parts.clear(); if (!isChild()) loadAccounts(); read('profiles');
        const known = !!pages[split(want)[0]], way = known ? [want] : ['menu'];   // every page on the way there: Back walks the same way out
        while (parentOf(way[0])) way.unshift(parentOf(way[0]));
        page = way[0]; showTop(way[0]);
        for (const p of way.slice(1)) { rl.focusKey('nav-' + p); open(p); }
        if (!known) rl.focusKey('nav-' + want);   // back from a screen of its own: its tile
        if (row) { if (rl.el(row)) rl.focusKey(row); else wantKey = row; }
        requestAnimationFrame(() => root.classList.add('shown'));
      } else { if (!page && root.classList.contains('shown')) keepTop(); root.classList.remove('shown'); }
    } else if (state.overlay === 'settings' && (keys.has('settings') || keys.has('fullscreen') || keys.has('refreshing') || keys.has('components') || keys.has('libVer') || keys.has('accounts') || keys.has('accLost') || keys.has('launcherSetup') || keys.has('launcherOffers') || keys.has('steamAcc') || keys.has('friendsCfg') || keys.has('steamKeySet') || keys.has('shopSettings') || keys.has('notes') || keys.has('updCheck') || keys.has('addonVer') || keys.has('family') || (page === 'addon' && keys.has('addonDownloads')) || keys.has('thirdParty') || keys.has('streaming'))) render();
    if (keys.has('addonVer') && state.overlay === 'settings' && page === 'pictures') load.pictures();   // a theme add-on switched off / removed: refresh the theme list
  });

  return {
    command(cmd) {
      wantKey = null;
      if (rl.command(cmd)) return true;
      if ((cmd === 'prevTab' || cmd === 'nextTab') && !page) { const to = beside(TOPS, top, cmd === 'nextTab' ? 1 : -1); if (to) showTop(to); return true; }
      if (cmd === 'back') goBack();
      else if (cmd === 'settings') set({ overlay: null });
      return true;
    },
  };
}
