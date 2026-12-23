// Settings: PS5-style full-screen list. Root = categories, each opens a page of rows (toggle / radio / action / note).
// Rows are keyed and updated in place, so switches animate and focus survives live updates (download progress, scans).
import { h, ico } from '../dom.js';
import { api, onMcpChanged } from '../ipc.js';
import { state, set, subscribe, launcherFound, launcherGameCount, homeRowConfig, homeRowGames, isColRow, onMac } from '../state.js';
import { saveDiag, reportBug, copyDetectionReport, patchSettings, refresh, installComponent, cancelComponent, removeComponent, setLauncherEnabled, setAutostart, loadAccounts, loadThirdParty, openThirdParty } from '../actions.js';
import { accountRows, accountDetailRows, platformAccounts } from '../parts/accplat.js';
import { openMenu } from '../parts/menu.js';
import { toggleFullscreen } from '../parts/topbar.js';
import { createRows } from '../parts/rows.js';
import { saveShopSettings, loadRates, shopSources } from '../shop.js';
import { REGION_CURRENCY } from '../regions.js';
import { sourceName, plainError, fmtSize, LAUNCHER_ORDER, OPTIONAL_LAUNCHERS, NOT_A_STORE, byLauncherOrder, gamesCountText } from '../util.js';
import { askText } from '../parts/ask.js';
import { toast } from '../parts/toast.js';
import { THEMES, ACCENTS } from '../theme.js';
import { openTrophies } from './trophies.js';
import { loadNotes, noteText, noteAge, openNote, markAllRead, clearNotes } from '../system.js';
import { UI_SCALES, unitPx } from '../scale.js';
import { openStats } from './stats.js';
import { loadFriendsCfg, setFriendsCfg, xboxSignOut, loadSteamKey, askSteamKey, clearSteamKey, openSteamKeyHelp } from '../friends.js';
import { friendPlatforms } from '../parts/friendplats.js';
import { forgetOptional } from './details.js';
import { t, plural } from '../i18n.js';
import { loadSteamAccounts } from '../steam.js';
import { buzz } from '../haptics.js';
import { createAddonPages } from '../parts/addonrows.js';
import { loadAddons, applyAddonTheme, loc, addonWallpapers, applyAddonWallpaper } from '../addons.js';


const AI = 'realesrgan';
const KNOWN = LAUNCHER_ORDER;
const LANGS = ['auto', 'ru', 'en'];
// the store's countries: the ones first in the menu, then every country Steam prices in a known currency (hex-shop offers.rs STEAM_REGIONS)
const REGIONS = ['RU', 'KZ', 'UZ', 'BY', 'UA', 'TR', 'AR', 'US', 'DE', 'PL'];
const ALL_REGIONS = Object.keys(REGION_CURRENCY);
const CURRENCIES = ['RUB', 'USD', 'EUR', 'KZT', 'UZS', 'BYN', 'UAH', 'TRY'];   // first in the menu; the rest come from the CBR list
const uiLang = () => document.documentElement.lang || 'ru';
const regionName = (r) => { try { return new Intl.DisplayNames([uiLang()], { type: 'region' }).of(r); } catch { return r; } };
const currencyName = (c) => { let n = c; try { n = new Intl.DisplayNames([uiLang()], { type: 'currency' }).of(c); } catch { /* the code */ } return n === c ? c : `${n[0].toUpperCase()}${n.slice(1)} (${c})`; };
const byName = (name) => (a, b) => name(a).localeCompare(name(b), uiLang());
const langName = (l) => (l === 'auto' ? t('set.lang.auto') : l === 'ru' ? 'Русский' : 'English');   // endonyms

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
    const n = q.toLocaleLowerCase();
    const hits = [...first, ...rest].filter((v) => v && (name(v).toLocaleLowerCase().includes(n) || v.toLowerCase() === n));
    openMenu(anchor, hits.length ? hits.map(item) : [{ label: t('set.shop.findNone'), run: find }], { title: q, align: 'right' });
  };
  openMenu(anchor, [{ label: t('set.shop.find') + '…', run: find }, ...first.map((v, i) => ({ ...item(v), sep: i === 0 })), ...rest.map((v, i) => ({ ...item(v), sep: i === 0 }))], { title, align: 'right' });
}

/** The first page in five groups. A page that is not listed here lands in the "extra" group. */
const SECTIONS = [
  ['games', ['launchers', 'accounts', 'library', 'shop', 'friends']],
  ['look', ['home', 'pictures', 'language', 'window', 'gamepad']],
  ['activity', ['notifications', 'stats', 'trophies']],
  ['extra', []],
  ['app', ['profiles', 'data', 'setup', 'quit', 'sandbox', 'about']],
];
function sectioned(rows) {
  const id = (r) => r.key.replace(/^nav-/, '');
  const known = new Set(SECTIONS.flatMap(([, ids]) => ids));
  return SECTIONS.flatMap(([sec, ids]) => {
    const own = sec === 'extra' ? rows.filter((r) => !known.has(id(r))) : ids.map((k) => rows.find((r) => id(r) === k)).filter(Boolean);
    return own.length ? [{ key: 'sec-' + sec, kind: 'head', label: t('set.sec.' + sec) }, ...own] : [];
  });
}

export function mountSettings(root) {
  const back = h('button', { class: 'st-back ringable', type: 'button', 'aria-label': t('set.back'), onclick: () => goBack() }, ico('back'));
  const title = h('h1', { class: 'st-title' }, t('set.title'));
  const list = h('div', { class: 'st-list', role: 'group' });
  root.append(back, title, list);

  let page = null, rootFi = 0, scanning = false, accOpen = null, tpOpen = false, tpGroup = null, homeMove = null, accDetail = null, accFi = 0;   // accDetail = { p, id }: the screen of one account
  const rl = createRows(list);
  let addonsFi = 0;
  const ap = createAddonPages({ rl, show: (p) => open(p), back: () => goBack(), isDetail: () => page === 'addon', rerender: () => render() });
  const rescan = async () => { if (scanning) return; scanning = true; render(); try { await api.detectLaunchers(); await loadThirdParty(); } catch (e) { console.error(e); } scanning = false; render(); };
  // data of the pages that ask the backend when opened (re-rendered when the answer comes)
  const data = { themes: [], activeTheme: null, cache: null, backups: [], profiles: [], walls: [], busy: '', extras: null, vp: null, vpNote: '', pads: null, macPads: null, mcp: null, mcpLog: [] };
  const load = {
    gamepad: async () => {
      try { data.pads = await api.hapticStatus(); } catch (e) { data.pads = []; }
      // macOS: every controller the system sees, with its charge (GameController.framework)
      if (onMac()) { try { data.macPads = await api.macPads(); } catch (e) { data.macPads = []; } }
      render();
    },
    window: async () => { try { data.vp = await api.vibepolloStatus(); } catch (e) { data.vp = null; } render(); },
    data: async () => { try { data.cache = await api.cacheInfo(); data.backups = await api.listBackups(); } catch (e) { console.error(e); } render(); },
    profiles: async () => { try { data.profiles = await api.profilesList(); } catch (e) { console.error(e); } render(); },
    launchers: () => loadThirdParty(),
    notifications: () => loadNotes(),
    friends: () => { loadFriendsCfg(); loadSteamKey(); },
    accounts: () => { loadSteamAccounts(true); loadFriendsCfg(); },
    extras: async () => { try { data.extras = await api.getExtrasSettings(); } catch (e) { console.error(e); } render(); },
    addons: () => loadAddons(),
    pictures: async () => { try { data.themes = await api.addonsThemes(); data.activeTheme = await api.addonsActiveTheme(); } catch (e) { console.error(e); } try { data.walls = await api.listWallpapers(); } catch (e) { console.error(e); } render(); },
    mcp: async () => { try { data.mcp = await api.mcpGet(); } catch (e) { console.error(e); } render(); },
    mcplog: async () => { try { data.mcpLog = await api.mcpAudit(60); } catch (e) { console.error(e); } render(); },
  };
  // the assistant side changed something (a call was logged, "always allow" was stored): refresh the page that shows it
  onMcpChanged(() => { if (state.overlay === 'settings' && (page === 'mcp' || page === 'mcplog')) load[page](); });
  const confirm = (anchor, title, doLabel, run) => openMenu(anchor, [{ label: doLabel, run }, { label: t('ask.cancel'), run: () => {} }], { title });
  const sizeText = (b) => (b == null ? '' : b <= 0 ? t('set.d.empty') : fmtSize(b));

  const onComp = () => state.components[AI] || null;
  const goBack = () => { homeMove = null; if (page === 'account') { page = 'accounts'; accDetail = null; rl.fi = accFi; render(true); } else if (page === 'addon') { page = 'addons'; rl.fi = addonsFi; render(true); } else if (page) { page = null; rl.fi = rootFi; render(true); } else set({ overlay: null }); };
  const open = (p) => { if (p === 'addon') { addonsFi = rl.fi; page = p; rl.fi = 0; render(true); return; } rootFi = rl.fi; page = p; rl.fi = 0; render(true); if (load[p]) load[p](); };

  // a feature this OS lacks is hidden; until the platform answer arrives (or when it fails) everything shows
  const feature = (k) => !state.platform || state.platform.features[k] !== false;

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

  // ---- page definitions
  const pages = {
    root: () => sectioned([
      nav('launchers', 'set.cat.launchers', 'set.cat.launchersHint'),
      nav('accounts', 'set.cat.accounts', 'set.cat.accountsHint'),
      nav('friends', 'set.cat.friends', 'set.cat.friendsHint'),
      nav('shop', 'set.cat.shop', 'set.cat.shopHint'),
      nav('extras', 'set.cat.extras', 'set.cat.extrasHint'),
      nav('addons', 'set.cat.addons', 'set.cat.addonsHint', state.addons.some((a) => a.enabled) ? String(state.addons.filter((a) => a.enabled).length) : ''),
      ...(feature('mcp') ? [nav('mcp', 'set.cat.mcp', 'set.cat.mcpHint')] : []),
      nav('notifications', 'set.cat.notifications', 'set.cat.notificationsHint', state.notes.unread ? t('set.n.unread', { n: state.notes.unread }) : ''),
      { key: 'nav-stats', kind: 'nav', label: t('set.cat.stats'), desc: t('set.cat.statsHint'), run: () => openStats('settings') },
      { key: 'nav-trophies', kind: 'nav', label: t('set.cat.trophies'), desc: t('set.cat.trophiesHint'), run: () => openTrophies() },
      nav('pictures', 'set.cat.pictures', 'set.cat.picturesHint'),
      nav('language', 'set.cat.language', 'set.cat.languageHint', langName(state.settings.language || 'auto')),
      nav('window', 'set.cat.window', 'set.cat.windowHint'),
      ...(feature('haptics') ? [nav('gamepad', 'set.cat.gamepad', 'set.cat.gamepadHint', t('set.g.v.' + (state.settings.vibration || 'soft')))] : []),
      nav('library', 'set.cat.library', 'set.cat.libraryHint'),
      nav('profiles', 'set.cat.profiles', 'set.cat.profilesHint', activeProfileName()),
      nav('data', 'set.cat.data', 'set.cat.dataHint'),
      nav('setup', 'set.cat.setup', 'set.cat.setupHint'),
      { key: 'quit', kind: 'action', label: t('set.cat.quit'), run: () => api.quitApp().catch(() => {}) },
      ...(state.env && state.env.sandboxOff ? [{ key: 'sandbox', kind: 'info', label: t('set.sandboxOff') }] : []),
      ...(state.env ? [{ key: 'about', kind: 'info', quiet: true, label: t('set.about', { v: state.env.version }) + (state.env.dataDir ? '  ·  ' + t('set.dataDir', { dir: state.env.dataDir }) : '') }] : []),
    ]),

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
          on: !off.has(s), run: () => setLauncherEnabled(s, off.has(s)) });
      }
      rows.push(...thirdPartyRows());
      if (missing.length) rows.push({ key: 'missing', kind: 'info', quiet: true, label: t('set.l.missing') + ': ' + missing.join(', ') });
      rows.push({ key: 'rescan', kind: 'action', label: t('set.l.rescan'), value: scanning ? t('set.lib.scanning') : '', run: rescan });
      rows.push({ key: 'report', kind: 'action', label: t('set.l.report'), desc: t('set.l.reportHint'), run: copyDetectionReport });
      return rows;
    },

    accounts: () => accountRows(accOpen, {
      toggle: (p) => { accOpen = accOpen === p ? null : p; render(); rl.focusKey('plat-' + p); },
      anchor: (k) => rl.el(k),
      account: (p, acc) => { accFi = rl.fi; accDetail = { p, id: acc.id }; page = 'account'; rl.fi = 0; render(true); },
    }),

    account: () => {
      const acc = accDetail && platformAccounts(accDetail.p).find((a) => a.id === accDetail.id);
      if (!acc) return [{ key: 'gone', kind: 'info', label: t('addon.removed') }];
      return accountDetailRows(accDetail.p, acc, { anchor: (k) => rl.el(k), done: () => { if (page === 'account') goBack(); } });
    },

    friends: () => {
      const c = state.friendsCfg;
      const rows = [{ key: 'intro', kind: 'info', label: t('wz.f.local') }];
      if (!c) return [...rows, { key: 'wait', kind: 'info', quiet: true, label: t('fr.loading') }];
      rows.push({ key: 'master', kind: 'toggle', label: t('wz.f.master'), desc: t('wz.f.masterHint'), on: c.enabled, run: () => setFriendsCfg({ enabled: !c.enabled }) });
      for (const m of friendPlatforms(c)) {
        // not connected: the row signs in (the platform's normal flow); a switch appears only once the account is connected
        if (!m.connected) rows.push({ key: 'p-' + m.platform, kind: 'action', lead: m.platform, label: m.name, desc: m.status, value: m.actionLabel, run: m.act });
        else rows.push({ key: 'p-' + m.platform, kind: 'toggle', lead: m.platform, label: m.name, desc: m.status, on: m.on, run: () => setFriendsCfg({ platform: m.platform, on: !m.on }) });
      }
      rows.push({ key: 'steam-key', kind: 'action', chev: true, lead: 'steam', label: t('wz.f.key'), desc: state.steamKeySet ? t('wz.f.keySet') : t('wz.f.keyHint'), value: state.steamKeySet ? t('set.x.keySet') : t('set.x.keyNone'),
        run: () => (state.steamKeySet ? openMenu(rl.el('steam-key'), [{ label: t('wz.f.keyChange'), run: askSteamKey }, { label: t('set.x.keyClear'), run: clearSteamKey }, { label: t('wz.f.keyHow'), run: openSteamKeyHelp }], { title: t('wz.f.key') }) : askSteamKey()) });
      if (!state.steamKeySet) rows.push({ key: 'steam-key-how', kind: 'action', label: t('wz.f.keyHow'), run: openSteamKeyHelp });
      if (c.platforms.some((p) => p.platform === 'xbox' && p.connected)) rows.push({ key: 'xbox-out', kind: 'action', label: t('set.f.xboxOut'), run: () => confirm(rl.el('xbox-out'), t('set.f.xboxOutAsk'), t('set.f.xboxOut'), xboxSignOut) });
      rows.push({ key: 'xbox-note', kind: 'info', quiet: true, label: t('set.f.xboxNote') });
      if (c.linked) rows.push({ key: 'linked', kind: 'info', quiet: true, label: t('set.f.linked', { n: c.linked }) });
      if (c.enabled) rows.push({ key: 'open', kind: 'action', label: t('set.f.open'), run: () => set({ overlay: 'friends' }) });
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
        { key: 'theme', kind: 'action', chev: true, label: t('set.p.theme'), desc: t('set.p.themeHint'), value: data.activeTheme ? loc(data.activeTheme.name) : t('theme.' + (s.theme || 'dark')),
          run: () => openMenu(rl.el('theme'), [...THEMES.map((x) => ({ label: mark(!data.activeTheme && (s.theme || 'dark') === x, t('theme.' + x)), run: () => pickTheme(x) })),
            ...data.themes.map((th) => ({ label: mark(!!data.activeTheme && data.activeTheme.addon === th.addon && data.activeTheme.id === th.id, loc(th.addonName) + '  ·  ' + loc(th.name)), run: () => pickAddonTheme(th) }))], { title: t('set.p.theme') }) },
        { key: 'accent', kind: 'action', chev: true, label: t('set.p.accent'), desc: t('set.p.accentHint'), value: t('accent.' + (s.accent || 'white')),
          run: () => openMenu(rl.el('accent'), ACCENTS.map((x) => ({ label: mark((s.accent || 'white') === x, t('accent.' + x)), run: () => patchSettings({ accent: x }) })), { title: t('set.p.accent') }) },
        { key: 'wall', kind: 'action', chev: true, label: t('set.p.wall'), desc: t('set.p.wallHint'), value: wp, run: () => wallpaperMenu() },
        { key: 'steam', kind: 'toggle', label: t('set.p.steam'), desc: t('set.p.steamHint'), on: s.downloadArt !== false, run: () => patchSettings({ downloadArt: !(s.downloadArt !== false) }) },
        { key: 'ai', kind: 'toggle', label: t('set.p.ai'), desc: noVulkan ? t('set.p.noVulkan') : t('set.p.aiHint'), on: aiOn && !noVulkan,
          run: () => {
            if (noVulkan) return;
            if (busy) cancelComponent(AI);
            else if (aiOn) patchSettings({ aiUpscale: false });
            else if (ready) patchSettings({ aiUpscale: true });
            else installComponent(AI);
          } },
      ];
      const status = busy ? t('set.p.busy', { p: Math.round(c.progress * 100) }) : ready ? t('set.p.ready') : failed ? t('set.p.retry') : t('set.p.netGet', { mb });
      rows.push({ key: 'comp', kind: 'action', label: t('set.p.net'), value: status, bar: busy ? c.progress : null,
        desc: failed ? plainError(c.error) : ready ? t('set.p.removeHint') : busy ? t('set.p.cancelHint') : t('set.p.compFacts', { mb }),
        run: () => (busy ? cancelComponent(AI) : failed ? installComponent(AI) : ready ? removeComponent(AI) : installComponent(AI)) });
      return rows;
    },

    shop: () => {
      const s = state.shopSettings || { region: 'RU', hideRiskySellers: true };
      const act = shopSources(s), catOk = (k) => (s.sources || {})[k] !== false;
      return [
        { key: 'intro', kind: 'info', label: t('set.shop.regionHint') },
        { key: 'h-prices', kind: 'head', label: t('set.shop.hPrices') },
        { key: 'region', kind: 'action', chev: true, label: t('set.shop.region'), value: regionName(s.region),
          run: () => pickSearch(rl.el('region'), { title: t('set.shop.region'), first: REGIONS, all: ALL_REGIONS, name: regionName, current: s.region, pick: async (r) => { await saveShopSettings({ region: r }); rl.focusKey('region'); } }) },
        { key: 'currency', kind: 'action', chev: true, label: t('set.shop.currency'), desc: s.currency ? t('set.shop.currencyHint') : '', value: s.currency ? currencyName(s.currency) : t('set.shop.curAuto', { cur: REGION_CURRENCY[s.region] || '—' }),
          run: async () => {
            const rates = await loadRates();
            if (!rates || !rates.perRub) { toast(t('set.shop.curOffline')); return; }
            const all = ['RUB', ...Object.keys(rates.perRub)];
            pickSearch(rl.el('currency'), { title: t('set.shop.currency'), first: ['', ...CURRENCIES.filter((c) => all.includes(c))], all, name: (c) => (c ? currencyName(c) : t('set.shop.curAuto', { cur: REGION_CURRENCY[s.region] || '—' })),
              current: s.currency || '', pick: (c) => saveShopSettings({ currency: c }) });
          } },
        ...(act.plati ? [{ key: 'risky', kind: 'toggle', label: t('set.shop.risky'), desc: t('set.shop.riskyHint'), on: s.hideRiskySellers !== false, run: () => saveShopSettings({ hideRiskySellers: s.hideRiskySellers === false }) }] : []),
        // where prices come from: each source on / off (untouched ones follow the region: plati.ru only in the CIS)
        { key: 'h-src', kind: 'head', label: t('set.shop.hSources') },
        ...['steam', 'gog', 'epic', 'plati'].map((k) => ({ key: 'src-' + k, kind: 'toggle', label: t('set.shop.src.' + k), desc: t('set.shop.src.' + k + 'Hint'), on: !!act[k],
          // plati.ru adds / removes the sellers row above: focus stays on the toggle that was pressed, not on its old index
          run: async () => { await saveShopSettings({ sources: { ...(s.sources || {}), [k]: !act[k] } }); rl.focusKey('src-' + k); } })),
        // catalogue rows are their own opt-in; a store switched off by hand offers none (it would not load)
        ...(catOk('gog') || catOk('epic') ? [{ key: 'h-cat', kind: 'head', label: t('set.shop.hCatalog') }] : []),
        ...(catOk('gog') ? [{ key: 'gog', kind: 'toggle', label: t('set.shop.gog'), desc: t('set.shop.gogHint'), on: s.gogCatalog !== false, run: () => saveShopSettings({ gogCatalog: s.gogCatalog === false }) }] : []),
        ...(catOk('epic') ? [{ key: 'epic', kind: 'toggle', label: t('set.shop.epic'), desc: t('set.shop.epicHint'), on: !!s.epicCatalog, run: () => saveShopSettings({ epicCatalog: !s.epicCatalog }) }] : []),
        { key: 'note', kind: 'info', quiet: true, label: t('set.shop.note') },
      ];
    },

    language: () => [
      ...LANGS.map((l) => ({ key: 'lang-' + l, kind: 'radio', label: langName(l), on: (state.settings.language || 'auto') === l,
        run: () => { if ((state.settings.language || 'auto') !== l) patchSettings({ language: l }).then(() => location.reload()); } })),
      { key: 'note', kind: 'info', quiet: true, label: t('set.lang.note') },
    ],

    window: () => [
      { key: 'fs', kind: 'toggle', label: t('set.w.fullscreen'), desc: t('set.w.fullscreenHint'), on: !!state.fullscreen, run: () => toggleFullscreen() },
      { key: 'auto', kind: 'toggle', label: t('set.w.autostart'), desc: t('set.w.autostartHint'), on: !!state.settings.autostart, run: () => setAutostart(!state.settings.autostart) },
      { key: 'scale', kind: 'action', chev: true, label: t('set.w.scale'), desc: t('set.w.scaleHint'), value: (state.settings.uiScale || 100) + '%',
        run: () => openMenu(rl.el('scale'), UI_SCALES.map((p) => ({ label: p + '%' + (p === 100 ? '  ·  ' + t('set.w.scaleStd') : ''), run: () => patchSettings({ uiScale: p }) })), { title: t('set.w.scale') }) },
      { key: 'tray', kind: 'toggle', label: t('set.w.tray'), desc: t('set.w.trayHint'), on: !!state.settings.tray, run: () => patchSettings({ tray: !state.settings.tray }) },
      { key: 'mini', kind: 'toggle', label: t('set.w.mini'), desc: t('set.w.miniHint'), on: !!state.settings.startMinimized, run: () => patchSettings({ startMinimized: !state.settings.startMinimized }) },
      { key: 'big', kind: 'toggle', label: t('set.w.big'), desc: t('set.w.bigHint'), on: !!state.settings.bigScreen, run: () => patchSettings({ bigScreen: !state.settings.bigScreen }) },
      { key: 'bigpad', kind: 'toggle', label: t('set.w.bigPad'), desc: t('set.w.bigPadHint'), on: !!state.settings.bigScreenOnPad, run: () => patchSettings({ bigScreenOnPad: !state.settings.bigScreenOnPad }) },
      { key: 'motion', kind: 'toggle', label: t('set.w.motion'), desc: t('set.w.motionHint'), on: !!state.settings.reduceMotion, run: () => patchSettings({ reduceMotion: !state.settings.reduceMotion }) },
      ...vpRows(),
    ],

    home: () => {
      const cfg = homeRowConfig();
      const rows = [{ key: 'intro', kind: 'info', label: t('set.h.intro') }];
      for (const c of cfg) {
        const moving = homeMove === c.id;
        const n = homeRowGames(c.id).length;
        const what = c.id === 'recs' ? t('set.h.recsHint') : (isColRow(c.id) ? t('set.h.col') + '  ·  ' : '') + (n ? `${n} ${plural('u.game', n)}` : t('set.h.empty'));
        rows.push({ key: 'hr-' + c.id, kind: 'toggle', label: homeRowTitle(c.id), desc: moving ? t('set.h.moving') : what, value: moving ? t('set.h.move') : '', on: c.on,
          run: () => { if (homeMove) { homeMove = null; render(); } else saveHomeRows(cfg.map((x) => (x.id === c.id ? { ...x, on: !x.on } : x))); } });
      }
      rows.push({ key: 'hr-reset', kind: 'action', label: t('set.h.reset'), run: () => { homeMove = null; patchSettings({ homeRows: [] }); } });
      return rows;
    },

    gamepad: () => {
      const v = state.settings.vibration || 'soft', lb = state.settings.lightBar || 'keep';
      const pads = data.pads || [];
      const sony = pads.some((p) => p.kind === 'dualsense' || p.kind === 'dualshock4');
      const NAMES = { dualsense: 'DualSense', dualshock4: 'DualShock 4', xbox: 'Xbox', switch: 'Switch' }, CONN = { usb: 'USB', bluetooth: 'Bluetooth' };
      const basic = !pads.length && [...(navigator.getGamepads?.() || [])].some((p) => p && p.connected);
      const rows = [{ key: 'intro', kind: 'info', label: t('set.g.intro') }];
      const mac = data.macPads || [];
      const macLine = mac.map((p) => p.name + (p.battery != null ? ' · ' + p.battery + '%' + (p.charging ? ' ' + t('set.g.charging') : '') : '')).join(',  ');
      if (mac.length) rows.push({ key: 'pads', kind: 'info', quiet: true, label: macLine });
      else if (data.pads) rows.push({ key: 'pads', kind: 'info', quiet: true, label: pads.length ? pads.map((p) => NAMES[p.kind] + (CONN[p.conn] ? ' · ' + CONN[p.conn] : '')).join(',  ') : basic ? t('set.g.basic') : t('set.g.none') });
      rows.push({ key: 'h-vib', kind: 'head', label: t('set.g.vib') });
      for (const l of ['off', 'soft', 'normal', 'strong']) {
        rows.push({ key: 'vib-' + l, kind: 'radio', label: t('set.g.v.' + l), on: v === l, run: () => { patchSettings({ vibration: l }).then(() => { if (l !== 'off') buzz('preview', true); }); } });
      }
      if (v !== 'off') rows.push({ key: 'test', kind: 'action', label: t('set.g.test'), run: () => buzz('preview', true) });
      if (sony || lb !== 'keep') {
        rows.push({ key: 'light', kind: 'action', chev: true, label: t('set.g.light'), desc: t('set.g.lightHint'), value: t('set.g.l.' + lb),
          run: () => openMenu(rl.el('light'), ['keep', 'dim', 'off'].map((x) => ({ label: mark(lb === x, t('set.g.l.' + x)), run: () => patchSettings({ lightBar: x }) })), { title: t('set.g.light') }) });
      }
      return rows;
    },

    library: () => [
      { key: 'rescan', kind: 'toggle', label: t('set.lib.rescan'), on: !!state.settings.rescanOnStart, run: () => patchSettings({ rescanOnStart: !state.settings.rescanOnStart }) },
      { key: 'hidden', kind: 'toggle', label: t('set.lib.hidden'), on: !!state.settings.showHidden, run: () => patchSettings({ showHidden: !state.settings.showHidden }) },
      { key: 'refresh', kind: 'action', label: t('set.lib.refresh'), value: state.refreshing ? t('set.lib.scanning') : '', run: () => refresh() },
    ],

    notifications: () => {
      const n = state.notes, toastOn = !!(state.shopSettings && state.shopSettings.notifyToast);
      const rows = [
        { key: 'toast', kind: 'toggle', label: t('set.n.toast'), desc: t('set.n.toastHint'), on: toastOn, run: () => saveShopSettings({ notifyToast: !toastOn }) },
      ];
      if (n.unread) rows.push({ key: 'readall', kind: 'action', label: t('set.n.readAll'), run: () => markAllRead() });
      if (n.items.length) rows.push({ key: 'clear', kind: 'action', label: t('set.n.clear'), run: () => confirm(rl.el('clear'), t('set.n.clearAsk'), t('set.n.clearDo'), () => clearNotes()) });
      if (!n.items.length) rows.push({ key: 'none', kind: 'info', label: t('set.n.none') });
      for (const x of n.items.slice(0, 30)) rows.push({ key: 'note-' + x.id, kind: 'action', chev: true, label: noteText(x), desc: noteAge(x), value: x.read ? '' : t('set.n.new'), run: () => openNote(x) });
      rows.push({ key: 'about', kind: 'info', quiet: true, label: t('set.n.about') });
      return rows;
    },

    profiles: () => {
      const rows = [{ key: 'intro', kind: 'info', label: t('prof.intro') }];
      for (const p of data.profiles) rows.push({ key: 'pf-' + p.id, kind: 'radio', label: profileName(p), desc: p.active ? t('prof.current') : '', on: p.active, run: () => profileMenu(p) });
      if (data.profiles.length < 8) rows.push({ key: 'add', kind: 'action', label: t('prof.add'), run: () => addProfile() });
      return rows;
    },

    data: () => {
      const c = data.cache, b = data.backups;
      return [
        { key: 'c-store', kind: 'action', label: t('set.d.clearStore'), desc: t('set.d.clearStoreHint'), value: c ? sizeText(c.storeBytes) : '', run: () => confirm(rl.el('c-store'), t('set.d.clearAsk', { what: t('set.d.storeWhat') }), t('set.d.clearDo'), () => clearCache('store')) },
        { key: 'c-art', kind: 'action', label: t('set.d.clearArt'), desc: t('set.d.clearArtHint'), value: c ? sizeText(c.artBytes) : '', run: () => confirm(rl.el('c-art'), t('set.d.clearAsk', { what: t('set.d.artWhat') }), t('set.d.clearDo'), () => clearCache('art')) },
        { key: 'export', kind: 'action', label: t('set.d.export'), desc: t('set.d.exportHint'), value: data.busy === 'export' ? t('set.d.working') : '', run: () => exportSettings() },
        { key: 'import', kind: 'action', chev: true, label: t('set.d.import'), desc: t('set.d.importHint'), value: b.length ? String(b.length) : '', run: () => importMenu() },
        { key: 'bug', kind: 'action', label: t('bug.report'), desc: t('bug.rowHint'), run: () => reportBug() },
        { key: 'diag', kind: 'action', label: t('set.d.diag'), desc: t('set.d.diagHint'), value: data.busy === 'diag' ? t('set.d.working') : '', run: () => exportDiag() },
        { key: 'note', kind: 'info', quiet: true, label: t('set.d.note', { dir: ((state.env && state.env.dataDir) || '') + '\\backups' }) },
      ];
    },

    extras: () => {
      const x = data.extras || { enabled: false, hasKey: false, profile: '', hltb: false };
      return [
        { key: 'intro', kind: 'info', label: t('set.x.intro') },
        { key: 'ach', kind: 'toggle', label: t('set.x.ach'), desc: t('set.x.achHint'), on: !!x.enabled, run: () => saveExtras({ enabled: !x.enabled }) },
        { key: 'profile', kind: 'action', chev: true, label: t('set.x.profile'), desc: t('set.x.profileHint'), value: x.profile || t('set.x.profileAuto'), run: () => profileFlow(x) },
        { key: 'key', kind: 'action', chev: true, label: t('set.x.key'), desc: t('set.x.keyHint'), value: x.hasKey ? t('set.x.keySet') : t('set.x.keyNone'), run: () => keyFlow(x) },
        { key: 'hltb', kind: 'toggle', label: t('set.x.hltb'), desc: t('set.x.hltbHint'), on: !!x.hltb, run: () => saveExtras({ hltb: !x.hltb }) },
      ];
    },

    addons: () => ap.list(),
    addon: () => ap.detail(),
    // AI assistants (MCP): one switch, one copy-able setup, the log, and a way to cut everyone off. Details: docs/mcp.md
    mcp: () => {
      const m = data.mcp;
      const rows = [{ key: 'intro', kind: 'info', label: t('set.mcp.intro') }];
      if (!m) return [...rows, { key: 'wait', kind: 'info', quiet: true, label: t('fr.loading') }];
      rows.push({ key: 'master', kind: 'toggle', label: t('set.mcp.master'), desc: m.error ? t('set.mcp.err', { e: m.error }) : m.enabled ? t('set.mcp.on') : t('set.mcp.off'), on: m.enabled, run: () => mcpSet({ enable: !m.enabled }) });
      if (m.enabled) {
        rows.push({ key: 'copy', kind: 'action', chev: true, label: t('set.mcp.copy'), desc: t('set.mcp.copyHint'), run: () => mcpCopyMenu(m) });
        rows.push({ key: 'log', kind: 'nav', label: t('set.mcp.log'), desc: t('set.mcp.logHint'), run: () => open('mcplog') });
        if (m.trusted.length) rows.push({ key: 'forget', kind: 'action', label: t('set.mcp.forget'), desc: t('set.mcp.trusted', { names: m.trusted.join(', ') }), run: () => mcpSet({ forget: true }) });
        rows.push({ key: 'revoke', kind: 'action', label: t('set.mcp.revoke'), desc: t('set.mcp.revokeHint'), run: () => confirm(rl.el('revoke'), t('set.mcp.revokeAsk'), t('set.mcp.revokeDo'), () => mcpSet({ revoke: true })) });
      }
      rows.push({ key: 'note', kind: 'info', quiet: true, label: t('set.mcp.note', { v: m.protocol }) });
      return rows;
    },

    mcplog: () => {
      const rows = [];
      if (!data.mcpLog.length) rows.push({ key: 'none', kind: 'info', label: t('set.mcp.logEmpty') });
      data.mcpLog.forEach((e, i) => rows.push({ key: 'e-' + i, kind: 'info', label: t('mcp.t.' + e.tool) === 'mcp.t.' + e.tool ? e.tool : t('mcp.t.' + e.tool), desc: noteAge({ at: e.at }) + ' · ' + e.client + (e.note ? ' · ' + e.note : ''), value: e.tool.startsWith('mcp_') || e.tool === 'revoke' ? '' : t('mcp.o.' + e.outcome) }));
      if (data.mcpLog.length) rows.push({ key: 'clear', kind: 'action', label: t('set.mcp.logClear'), run: () => confirm(rl.el('clear'), t('set.mcp.logClearAsk'), t('set.mcp.logClear'), async () => { try { await api.mcpAuditClear(); data.mcpLog = []; } catch (e) { console.error(e); } render(); }) });
      return rows;
    },

    setup: () => [
      { key: 'run', kind: 'action', label: t('set.setup.run'), desc: t('set.setup.hint'), run: () => set({ overlay: 'wizard' }) },
    ],
  };
  function nav(p, label, hintKey, value) { return { key: 'nav-' + p, kind: 'nav', label: t(label), desc: t(hintKey), value, run: () => open(p) }; }

  // ---- Home rows page: switches, move mode (menu button + arrows) and mouse drag
  const homeRowTitle = (id) => (isColRow(id) ? id.slice(4) : t('hr.' + id));
  const isHomeKey = (k) => !!k && k.startsWith('hr-') && k !== 'hr-reset';
  async function saveHomeRows(next, focusId) {
    await patchSettings({ homeRows: next });
    if (focusId) rl.focusKey('hr-' + focusId);
  }
  /** Put row `id` before row `before` (null = at the end). */
  function moveHomeRow(id, before) {
    const cfg = homeRowConfig(), me = cfg.find((x) => x.id === id);
    if (!me || before === id) return;
    const rest = cfg.filter((x) => x.id !== id);
    const at = before == null ? rest.length : rest.findIndex((x) => x.id === before);
    rest.splice(at < 0 ? rest.length : at, 0, me);
    saveHomeRows(rest, id);
  }
  function homeCommand(cmd) {
    const cur = rl.current(), id = cur && isHomeKey(cur.key) ? cur.key.slice(3) : null;
    if (homeMove) {
      if (cmd === 'up' || cmd === 'down') {
        const cfg = homeRowConfig(), i = cfg.findIndex((x) => x.id === homeMove), j = i + (cmd === 'up' ? -1 : 1);
        if (i >= 0 && j >= 0 && j < cfg.length) { const n = cfg.slice(); [n[i], n[j]] = [n[j], n[i]]; saveHomeRows(n, homeMove); }
        return true;
      }
      if (cmd === 'accept' || cmd === 'back' || cmd === 'menu') { homeMove = null; render(); return true; }
      return true;
    }
    if (cmd === 'menu' && id) { homeMove = id; render(); return true; }
    return false;
  }
  let drag = null;
  const homeRowEls = () => [...list.querySelectorAll('.st-row')].filter((e) => isHomeKey(e.dataset.key));
  list.addEventListener('pointerdown', (e) => {
    const el = page === 'home' && e.button === 0 && e.target.closest('.st-row');
    if (el && isHomeKey(el.dataset.key)) drag = { id: el.dataset.key.slice(3), x: e.clientX, y: e.clientY, on: false, el, before: null };
  });
  window.addEventListener('pointermove', (e) => {
    if (!drag) return;
    if (!drag.on) { if (Math.hypot(e.clientX - drag.x, e.clientY - drag.y) < 14 * unitPx()) return; drag.on = true; drag.el.classList.add('dragging'); }
    const els = homeRowEls();
    const over = els.find((x) => e.clientY < x.getBoundingClientRect().top + x.getBoundingClientRect().height / 2) || null;
    els.forEach((x) => x.classList.remove('drop-before', 'drop-after'));
    if (over) over.classList.add('drop-before'); else if (els.length) els[els.length - 1].classList.add('drop-after');
    drag.before = over ? over.dataset.key.slice(3) : null;
  });
  const endDrag = (e) => {
    const d = drag; drag = null;
    if (!d) return;
    homeRowEls().forEach((x) => x.classList.remove('dragging', 'drop-before', 'drop-after'));
    if (!d.on || e.type === 'pointercancel') return;
    const stop = (ev) => { ev.stopPropagation(); ev.preventDefault(); };   // the click that ends a drag must not flip the switch
    window.addEventListener('click', stop, true);
    setTimeout(() => window.removeEventListener('click', stop, true), 60);
    moveHomeRow(d.id, d.before);
  };
  window.addEventListener('pointerup', endDrag);
  window.addEventListener('pointercancel', endDrag);

  // ---- Vibepollo (Sunshine / Apollo): one "Hex Launcher" app entry; the rows exist only when the streaming host is installed
  function vpRows() {
    const vp = data.vp;
    if (!vp || !vp.found) return [];
    const rows = [{ key: 'vp-add', kind: 'action', label: t('set.vp.add'), desc: t('set.vp.addHint', { name: vp.name }),
      value: data.busy === 'vp' ? t('set.d.working') : vp.installed ? t('set.vp.added') : '', run: () => vpRun(true) }];
    if (vp.installed) rows.push({ key: 'vp-del', kind: 'action', label: t('set.vp.del'), desc: t('set.vp.delHint'), run: () => vpRun(false) });
    if (data.vpNote) rows.push({ key: 'vp-note', kind: 'info', quiet: true, label: data.vpNote });
    return rows;
  }
  async function vpRun(add) {
    if (data.busy === 'vp') return;
    data.busy = 'vp'; render();
    try {
      const r = await (add ? api.vibepolloAdd() : api.vibepolloRemove());
      data.vp = r.status;
      data.vpNote = t(add ? 'set.vp.doneAdd' : 'set.vp.doneDel', { name: r.status.name });
      toast(data.vpNote, 8000);
    } catch (e) {
      console.error('vibepollo', e);
      toast(String(e) === 'declined' ? t('set.vp.declined') : t('set.vp.fail'), 6000);
    }
    data.busy = '';
    render();
  }

  // ---- optional data (Steam profile / key, HowLongToBeat): the key goes to the backend and never comes back
  async function saveExtras(patch) {
    try { data.extras = await api.setExtrasSettings(patch); forgetOptional(); }
    catch (e) { console.error('extras settings rejected'); toast(patch.key != null ? t('set.x.keyBad') : t('toast.saveFail')); }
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
  async function askKey() {
    const v = await askText({ title: t('set.x.keyAsk'), hint: t('set.x.keyAskHint'), okLabel: t('lo.save'), maxLength: 32 });
    if (v) saveExtras({ key: v });
  }
  function keyFlow(x) {
    if (!x.hasKey) return askKey();
    openMenu(rl.el('key'), [{ label: t('set.x.keyAdd'), run: () => askKey() }, { label: t('set.x.keyClear'), run: () => saveExtras({ key: '' }) }], { title: t('set.x.key') });
  }

  // a built-in theme clears the add-on theme; an add-on theme sets only the colours it names (js/addons.js applyAddonTheme)
  async function pickTheme(x) {
    if (data.activeTheme) { try { await api.addonsSetTheme(null, null); } catch (e) { console.error(e); } data.activeTheme = null; applyAddonTheme(null); }
    patchSettings({ theme: x }); render();
  }
  async function pickAddonTheme(th) {
    try { data.activeTheme = await api.addonsSetTheme(th.addon, th.id); applyAddonTheme(data.activeTheme); } catch (e) { console.error(e); toast(t('addon.saveFail')); }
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

  // ---- system helpers
  const mark = (on, label) => (on ? '✓  ' : '   ') + label;
  const profileName = (p) => p.name || t('prof.main');
  function activeProfileName() { const a = data.profiles.find((p) => p.active); return a && data.profiles.length > 1 ? profileName(a) : ''; }
  function wallpaperMenu() {
    const cur = state.settings.wallpaper;
    const items = [{ label: mark(!cur, t('set.p.wallNone')), run: () => patchSettings({ wallpaper: null }) },
      ...data.walls.map((w) => ({ label: mark(cur === w.path, w.name), run: () => patchSettings({ wallpaper: w.path }) })),
      // wallpapers of add-ons: the image is copied into the wallpapers folder, then it is a wallpaper like any other
      ...addonWallpapers().map((w, i) => ({ label: loc(w.addonName) + '  ·  ' + w.name, sep: i === 0, run: async () => { try { await patchSettings({ wallpaper: await applyAddonWallpaper(w.addon, w.id) }); data.walls = await api.listWallpapers(); } catch (e) { console.error(e); toast(t('toast.saveFail')); } } })),
      { label: t('set.p.wallFolder'), run: () => { api.openWallpapersFolder().catch(() => {}); toast(t('set.p.wallFolderHint')); } }];
    openMenu(rl.el('wall'), items, { title: t('set.p.wall') });
  }
  async function clearCache(kind) {
    try { data.cache = await api.clearCache(kind); toast(t('set.d.cleared')); } catch (e) { console.error(e); toast(t('toast.saveFail')); }
    render();
  }
  async function exportSettings() {
    if (data.busy) return;
    data.busy = 'export'; render();
    try { await api.exportSettings(); toast(t('set.d.exported')); data.backups = await api.listBackups(); } catch (e) { console.error(e); toast(t('toast.saveFail')); }
    data.busy = ''; render();
  }
  async function exportDiag() {
    if (data.busy) return;
    data.busy = 'diag'; render();
    await saveDiag(rl.el('diag'));
    data.busy = ''; render();
  }
  function importMenu() {
    if (!data.backups.length) { api.openBackupsFolder().catch(() => {}); toast(t('set.d.noBackups')); return; }
    const when = (b) => new Date(b.at * 1000).toLocaleString(document.documentElement.lang === 'ru' ? 'ru-RU' : 'en-US', { dateStyle: 'medium', timeStyle: 'medium' });
    openMenu(rl.el('import'), [...data.backups.map((b) => ({ label: when(b) + ' · ' + Math.max(1, Math.round(b.size / 1024)) + ' KB', run: () => confirm(rl.el('import'), t('set.d.importAsk', { when: when(b) }), t('set.d.importDo'), () => importBackup(b)) })),
      { label: t('set.d.folder'), run: () => api.openBackupsFolder().catch(() => {}) }], { title: t('set.d.import') });
  }
  async function importBackup(b) {
    try {
      const r = await api.importSettings(b.name);
      toast(t('set.d.imported', { n: r.wishlistAdded + r.wishlistUpdated }));
      set({ settings: { ...r.settings } });
      setTimeout(() => location.reload(), 900);   // language and size are applied once, at start
    } catch (e) { console.error(e); toast(t('set.d.importFail')); }
  }
  function profileMenu(p) {
    if (p.active) { toast(t('prof.already')); return; }
    const el = rl.el('pf-' + p.id);
    const items = [{ label: t('prof.switch'), run: () => confirm(el, t('prof.switchAsk', { name: profileName(p) }), t('prof.switchDo'), () => api.profileSwitch(p.id).catch((e) => { console.error(e); toast(t('toast.saveFail')); })) }];
    if (p.id !== 'default') items.push({ label: t('prof.delete'), run: () => confirm(el, t('prof.deleteAsk', { name: profileName(p) }), t('prof.deleteDo'), async () => { try { data.profiles = await api.profileDelete(p.id); } catch (e) { console.error(e); toast(t('toast.saveFail')); } render(); }) });
    items.push({ label: t('ask.cancel'), run: () => {} });
    openMenu(el, items, { title: profileName(p) });
  }
  async function addProfile() {
    const name = await askText({ title: t('prof.addTitle'), hint: t('prof.addHint'), placeholder: t('prof.placeholder'), okLabel: t('prof.create'), maxLength: 30 });
    if (!name) return;
    try { data.profiles = await api.profileCreate(name); toast(t('prof.created')); } catch (e) { console.error(e); toast(/exists/.test(String(e)) ? t('prof.exists') : t('toast.saveFail')); }
    render();
  }

  // ---- rendering
  function render(animate = false) {
    if (page === 'addon' && ap.isGone()) { page = 'addons'; rl.fi = addonsFi; }
    const accNow = page === 'account' && accDetail ? platformAccounts(accDetail.p).find((a) => a.id === accDetail.id) : null;
    if (page === 'account' && !accNow) { page = 'accounts'; accDetail = null; rl.fi = accFi; }   // the account was removed or signed out
    const key = page || 'root';
    title.textContent = page === 'addon' ? ap.title() : page === 'account' ? accNow.name : page ? t('set.cat.' + page) : t('set.title');
    rl.render(pages[key](), { scope: key, animate });
  }

  subscribe((keys) => {
    if (keys.has('overlay')) {
      const on = state.overlay === 'settings';
      root.hidden = !on;
      if (on) {
        const want = state.settingsPage; state.settingsPage = null;
        page = null; accOpen = null; tpOpen = false; tpGroup = null; rl.fi = 0; rl.reset(); loadAccounts(); load.profiles(); render(true);
        if (want && pages[want]) open(want);
        requestAnimationFrame(() => root.classList.add('shown'));
      } else root.classList.remove('shown');
    } else if (state.overlay === 'settings' && (keys.has('settings') || keys.has('fullscreen') || keys.has('refreshing') || keys.has('components') || keys.has('libVer') || keys.has('accounts') || keys.has('steamAcc') || keys.has('friendsCfg') || keys.has('steamKeySet') || keys.has('shopSettings') || keys.has('notes') || keys.has('addonVer') || keys.has('thirdParty'))) render();
    if (keys.has('addonVer') && state.overlay === 'settings' && page === 'pictures') load.pictures();   // a theme add-on switched off / removed: refresh the theme list
  });

  return {
    command(cmd) {
      if (page === 'home' && homeCommand(cmd)) return true;
      if (rl.command(cmd)) return true;
      if (cmd === 'back') goBack();
      else if (cmd === 'settings') set({ overlay: null });
      return true;
    },
  };
}
