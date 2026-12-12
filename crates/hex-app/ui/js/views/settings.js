// Settings: PS5-style full-screen list. Root = categories, each opens a page of rows (toggle / radio / action / note).
// Rows are keyed and updated in place, so switches animate and focus survives live updates (download progress, scans).
import { h, ico, enter } from '../dom.js';
import { api } from '../ipc.js';
import { state, set, subscribe, launcherFound, launcherGameCount } from '../state.js';
import { patchSettings, refresh, installComponent, cancelComponent, removeComponent, setLauncherEnabled, setAutostart, loadAccounts } from '../actions.js';
import { accountModel, runAccountAction, sortAccounts } from '../parts/accounts.js';
import { openMenu } from '../parts/menu.js';
import { toggleFullscreen } from '../parts/topbar.js';
import { launcherMark } from '../parts/launchermark.js';
import { saveShopSettings } from '../shop.js';
import { sourceName, plainError, fmtSize, LAUNCHER_ORDER, byLauncherOrder, gamesCountText } from '../util.js';
import { askText } from '../parts/ask.js';
import { toast } from '../parts/toast.js';
import { THEMES, ACCENTS } from '../theme.js';
import { loadNotes, noteText, noteAge, openNote, markAllRead, clearNotes } from '../system.js';
import { UI_SCALES } from '../scale.js';
import { openStats } from './stats.js';
import { loadFriendsCfg, setFriendsCfg, xboxSignIn, xboxCancel, xboxSignOut, platformName } from '../friends.js';
import { forgetOptional } from './details.js';
import { t, plural } from '../i18n.js';
import { loadSteamAccounts, steamList, steamActive, avatarEl, openSteamAccountMenu } from '../steam.js';

const AI = 'realesrgan';
const KNOWN = LAUNCHER_ORDER;
const LANGS = ['auto', 'ru', 'en'];
const REGIONS = ['RU', 'KZ', 'BY', 'UA', 'TR', 'AR', 'US', 'DE', 'PL'];   // DE stands for the euro zone
const regionName = (r) => { try { return new Intl.DisplayNames([document.documentElement.lang || 'ru'], { type: 'region' }).of(r) + (r === 'DE' ? ' (EUR)' : ''); } catch { return r; } };
const langName = (l) => (l === 'auto' ? t('set.lang.auto') : l === 'ru' ? 'Русский' : 'English');   // endonyms stay as they are

export function mountSettings(root) {
  const back = h('button', { class: 'st-back ringable', type: 'button', 'aria-label': t('set.back'), onclick: () => goBack() }, ico('back'));
  const title = h('h1', { class: 'st-title' }, t('set.title'));
  const list = h('div', { class: 'st-list', role: 'list' });
  root.append(back, title, list);

  let page = null, fi = 0, rootFi = 0, sig = '', scanning = false;
  const rescan = async () => { if (scanning) return; scanning = true; render(); try { await api.detectLaunchers(); } catch (e) { console.error(e); } scanning = false; render(); };
  const els = new Map();   // key -> element of the current page
  // data of the pages that ask the backend when opened (re-rendered when the answer comes)
  const data = { cache: null, backups: [], profiles: [], walls: [], busy: '', extras: null, vp: null, vpNote: '' };
  const load = {
    window: async () => { try { data.vp = await api.vibepolloStatus(); } catch (e) { data.vp = null; } render(); },
    data: async () => { try { data.cache = await api.cacheInfo(); data.backups = await api.listBackups(); } catch (e) { console.error(e); } render(); },
    profiles: async () => { try { data.profiles = await api.profilesList(); } catch (e) { console.error(e); } render(); },
    notifications: () => loadNotes(),
    friends: () => loadFriendsCfg(),
    accounts: () => loadSteamAccounts(true),
    extras: async () => { try { data.extras = await api.getExtrasSettings(); } catch (e) { console.error(e); } render(); },
    pictures: async () => { try { data.walls = await api.listWallpapers(); } catch (e) { console.error(e); } render(); },
  };
  const confirm = (anchor, title, doLabel, run) => openMenu(anchor, [{ label: doLabel, run }, { label: t('ask.cancel'), run: () => {} }], { title });
  const sizeText = (b) => (b == null ? '' : b <= 0 ? t('set.d.empty') : fmtSize(b));

  const onComp = () => state.components[AI] || null;
  const goBack = () => { if (page) { page = null; fi = rootFi; render(true); } else set({ overlay: null }); };
  const open = (p) => { rootFi = fi; page = p; fi = 0; render(true); if (load[p]) load[p](); };

  // ---- page definitions
  const pages = {
    root: () => [
      nav('launchers', 'set.cat.launchers', 'set.cat.launchersHint'),
      nav('accounts', 'set.cat.accounts', 'set.cat.accountsHint'),
      nav('friends', 'set.cat.friends', 'set.cat.friendsHint'),
      nav('shop', 'set.cat.shop', 'set.cat.shopHint'),
      nav('extras', 'set.cat.extras', 'set.cat.extrasHint'),
      nav('notifications', 'set.cat.notifications', 'set.cat.notificationsHint', state.notes.unread ? t('set.n.unread', { n: state.notes.unread }) : ''),
      { key: 'nav-stats', kind: 'nav', label: t('set.cat.stats'), desc: t('set.cat.statsHint'), run: () => openStats('settings') },
      { key: 'nav-trophies', kind: 'nav', label: t('set.cat.trophies'), desc: t('set.cat.trophiesHint'), run: () => openTrophies() },
      nav('pictures', 'set.cat.pictures', 'set.cat.picturesHint'),
      nav('language', 'set.cat.language', 'set.cat.languageHint', langName(state.settings.language || 'auto')),
      nav('window', 'set.cat.window', 'set.cat.windowHint'),
      nav('library', 'set.cat.library', 'set.cat.libraryHint'),
      nav('profiles', 'set.cat.profiles', 'set.cat.profilesHint', activeProfileName()),
      nav('data', 'set.cat.data', 'set.cat.dataHint'),
      nav('setup', 'set.cat.setup', 'set.cat.setupHint'),
      { key: 'quit', kind: 'action', label: t('set.cat.quit'), run: () => api.quitApp().catch(() => {}) },
      ...(state.env ? [{ key: 'about', kind: 'info', quiet: true, label: t('set.about', { v: state.env.version }) + (state.env.dataDir ? '  ·  ' + t('set.dataDir', { dir: state.env.dataDir }) : '') }] : []),
    ],

    launchers: () => {
      const map = new Map(state.launchers.map((l) => [l.source, l]));
      const all = byLauncherOrder([...KNOWN, ...state.launchers.map((l) => l.source).filter((s) => !KNOWN.includes(s))], (s) => s);
      const found = all.filter((s) => s !== 'custom' && launcherFound(map.get(s)));
      const missing = KNOWN.filter((s) => !found.includes(s)).map(sourceName);
      const off = new Set(state.settings.disabledSources || []);
      const rows = [{ key: 'intro', kind: 'info', label: t('set.l.intro') }];
      if (!found.length) rows.push({ key: 'none', kind: 'info', label: t('set.l.none') });
      for (const s of found) {
        const n = launcherGameCount(s, map.get(s).gameCount);
        rows.push({ key: 'l-' + s, kind: 'toggle', lead: s, label: sourceName(s), desc: off.has(s) ? t('wz.l.off') : gamesCountText(n),
          on: !off.has(s), run: () => setLauncherEnabled(s, off.has(s)) });
      }
      if (missing.length) rows.push({ key: 'missing', kind: 'info', quiet: true, label: t('set.l.missing') + ': ' + missing.join(', ') });
      rows.push({ key: 'rescan', kind: 'action', label: t('set.l.rescan'), value: scanning ? t('set.lib.scanning') : '', run: rescan });
      return rows;
    },

    accounts: () => {
      const rows = [{ key: 'intro', kind: 'info', label: t('acc.privacy') }];
      if (!state.accounts.length) rows.push({ key: 'none', kind: 'info', quiet: true, label: t('acc.none') });
      for (const a of sortAccounts(state.accounts)) {
        const m = accountModel(a);
        rows.push({ key: 'acc-' + a.source, kind: 'account', lead: a.source, label: m.name + (m.beta ? ' (' + t('acc.beta') + ')' : ''),
          desc: m.status + (m.sub ? '  ·  ' + m.sub : ''), run: () => accountMenu(a, m),
          menu: m.actions.length > 1, value: m.actions.length > 1 ? '' : m.actions[0].label });
        if (a.source === 'steam' && steamList().length) {
          const cur = steamActive(), many = steamList().length > 1;
          rows.push({ key: 'steam-sw', kind: 'action', avatar: cur || steamList()[0], label: t('sw.row'), desc: many ? t('sw.rowHint') : t('sw.only'), value: cur ? cur.name : '', chev: many, run: () => openSteamAccountMenu(els.get('steam-sw')) });
        }
      }
      return rows;
    },

    friends: () => {
      const c = state.friendsCfg;
      const rows = [{ key: 'intro', kind: 'info', label: t('wz.f.local') }];
      if (!c) return [...rows, { key: 'wait', kind: 'info', quiet: true, label: t('fr.loading') }];
      rows.push({ key: 'master', kind: 'toggle', label: t('wz.f.master'), desc: t('wz.f.masterHint'), on: c.enabled, run: () => setFriendsCfg({ enabled: !c.enabled }) });
      for (const p of c.platforms) {
        const name = platformName(p.platform);
        if (p.platform === 'xbox' && !p.connected) {
          rows.push({ key: 'xbox-in', kind: 'action', lead: 'xbox', label: name, desc: c.xboxBusy ? t('wz.f.xboxBusy') : t('wz.f.xboxHint'), value: c.xboxBusy ? t('wz.f.xboxCancel') : t('set.f.xboxIn'), run: c.xboxBusy ? xboxCancel : xboxSignIn });
          continue;
        }
        rows.push({ key: 'p-' + p.platform, kind: 'toggle', lead: p.platform, label: name + (p.name ? ` (${p.name})` : ''), desc: p.connected ? t('set.f.conn') : t('set.f.notConn'),
          on: p.on && p.connected, run: () => (p.connected ? setFriendsCfg({ platform: p.platform, on: !p.on }) : open('accounts')) });
      }
      if (c.platforms.some((p) => p.platform === 'xbox' && p.connected)) rows.push({ key: 'xbox-out', kind: 'action', label: t('set.f.xboxOut'), run: () => confirm(els.get('xbox-out'), t('set.f.xboxOutAsk'), t('set.f.xboxOut'), xboxSignOut) });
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
        { key: 'theme', kind: 'action', chev: true, label: t('set.p.theme'), desc: t('set.p.themeHint'), value: t('theme.' + (s.theme || 'dark')),
          run: () => openMenu(els.get('theme'), THEMES.map((x) => ({ label: mark((s.theme || 'dark') === x, t('theme.' + x)), run: () => patchSettings({ theme: x }) })), { title: t('set.p.theme') }) },
        { key: 'accent', kind: 'action', chev: true, label: t('set.p.accent'), desc: t('set.p.accentHint'), value: t('accent.' + (s.accent || 'white')),
          run: () => openMenu(els.get('accent'), ACCENTS.map((x) => ({ label: mark((s.accent || 'white') === x, t('accent.' + x)), run: () => patchSettings({ accent: x }) })), { title: t('set.p.accent') }) },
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
      return [
        { key: 'intro', kind: 'info', label: t('set.shop.regionHint') },
        { key: 'region', kind: 'action', chev: true, label: t('set.shop.region'), value: regionName(s.region), run: () => openMenu(els.get('region'), REGIONS.map((r) => ({ label: regionName(r), run: () => saveShopSettings({ region: r }) }))) },
        { key: 'risky', kind: 'toggle', label: t('set.shop.risky'), desc: t('set.shop.riskyHint'), on: s.hideRiskySellers !== false, run: () => saveShopSettings({ hideRiskySellers: s.hideRiskySellers === false }) },
        { key: 'gog', kind: 'toggle', label: t('set.shop.gog'), desc: t('set.shop.gogHint'), on: s.gogCatalog !== false, run: () => saveShopSettings({ gogCatalog: s.gogCatalog === false }) },
        { key: 'epic', kind: 'toggle', label: t('set.shop.epic'), desc: t('set.shop.epicHint'), on: !!s.epicCatalog, run: () => saveShopSettings({ epicCatalog: !s.epicCatalog }) },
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
        run: () => openMenu(els.get('scale'), UI_SCALES.map((p) => ({ label: p + '%' + (p === 100 ? '  ·  ' + t('set.w.scaleStd') : ''), run: () => patchSettings({ uiScale: p }) })), { title: t('set.w.scale') }) },
      { key: 'tray', kind: 'toggle', label: t('set.w.tray'), desc: t('set.w.trayHint'), on: !!state.settings.tray, run: () => patchSettings({ tray: !state.settings.tray }) },
      { key: 'mini', kind: 'toggle', label: t('set.w.mini'), desc: t('set.w.miniHint'), on: !!state.settings.startMinimized, run: () => patchSettings({ startMinimized: !state.settings.startMinimized }) },
      { key: 'big', kind: 'toggle', label: t('set.w.big'), desc: t('set.w.bigHint'), on: !!state.settings.bigScreen, run: () => patchSettings({ bigScreen: !state.settings.bigScreen }) },
      { key: 'bigpad', kind: 'toggle', label: t('set.w.bigPad'), desc: t('set.w.bigPadHint'), on: !!state.settings.bigScreenOnPad, run: () => patchSettings({ bigScreenOnPad: !state.settings.bigScreenOnPad }) },
      { key: 'motion', kind: 'toggle', label: t('set.w.motion'), desc: t('set.w.motionHint'), on: !!state.settings.reduceMotion, run: () => patchSettings({ reduceMotion: !state.settings.reduceMotion }) },
      ...vpRows(),
    ],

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
      if (n.items.length) rows.push({ key: 'clear', kind: 'action', label: t('set.n.clear'), run: () => confirm(els.get('clear'), t('set.n.clearAsk'), t('set.n.clearDo'), () => clearNotes()) });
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
        { key: 'c-store', kind: 'action', label: t('set.d.clearStore'), desc: t('set.d.clearStoreHint'), value: c ? sizeText(c.storeBytes) : '', run: () => confirm(els.get('c-store'), t('set.d.clearAsk', { what: t('set.d.storeWhat') }), t('set.d.clearDo'), () => clearCache('store')) },
        { key: 'c-art', kind: 'action', label: t('set.d.clearArt'), desc: t('set.d.clearArtHint'), value: c ? sizeText(c.artBytes) : '', run: () => confirm(els.get('c-art'), t('set.d.clearAsk', { what: t('set.d.artWhat') }), t('set.d.clearDo'), () => clearCache('art')) },
        { key: 'export', kind: 'action', label: t('set.d.export'), desc: t('set.d.exportHint'), value: data.busy === 'export' ? t('set.d.working') : '', run: () => exportSettings() },
        { key: 'import', kind: 'action', chev: true, label: t('set.d.import'), desc: t('set.d.importHint'), value: b.length ? String(b.length) : '', run: () => importMenu() },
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

    setup: () => [
      { key: 'run', kind: 'action', label: t('set.setup.run'), desc: t('set.setup.hint'), run: () => set({ overlay: 'wizard' }) },
    ],
  };
  function nav(p, label, hintKey, value) { return { key: 'nav-' + p, kind: 'nav', label: t(label), desc: t(hintKey), value, run: () => open(p) }; }
  /** Enter on an account row: one action runs at once, several open a small menu (sign in / out, refresh, launcher). */
  function accountMenu(a, m) {
    const all = m.actions;
    const el = els.get('acc-' + a.source);
    // a row with one action shows that action as its value instead of a chevron, so Enter never surprises
    if (all.length === 1) { runAccountAction(a, all[0].id, el); return; }
    openMenu(el, all.map((x) => ({ label: x.label, run: () => runAccountAction(a, x.id, el) })));
  }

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
    openMenu(els.get('profile'), [{ label: t('set.x.profileAsk'), run: () => askProfile(x) }, { label: t('set.x.profileClear'), run: () => saveExtras({ profile: '' }) }], { title: t('set.x.profile') });
  }
  async function askKey() {
    const v = await askText({ title: t('set.x.keyAsk'), hint: t('set.x.keyAskHint'), okLabel: t('lo.save'), maxLength: 32 });
    if (v) saveExtras({ key: v });
  }
  function keyFlow(x) {
    if (!x.hasKey) return askKey();
    openMenu(els.get('key'), [{ label: t('set.x.keyAdd'), run: () => askKey() }, { label: t('set.x.keyClear'), run: () => saveExtras({ key: '' }) }], { title: t('set.x.key') });
  }

  // ---- system helpers
  const mark = (on, label) => (on ? '✓  ' : '   ') + label;
  const profileName = (p) => p.name || t('prof.main');
  function activeProfileName() { const a = data.profiles.find((p) => p.active); return a && data.profiles.length > 1 ? profileName(a) : ''; }
  function wallpaperMenu() {
    const cur = state.settings.wallpaper;
    const items = [{ label: mark(!cur, t('set.p.wallNone')), run: () => patchSettings({ wallpaper: null }) },
      ...data.walls.map((w) => ({ label: mark(cur === w.path, w.name), run: () => patchSettings({ wallpaper: w.path }) })),
      { label: t('set.p.wallFolder'), run: () => { api.openWallpapersFolder().catch(() => {}); toast(t('set.p.wallFolderHint')); } }];
    openMenu(els.get('wall'), items, { title: t('set.p.wall') });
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
    try { await api.exportDiagnostics(); toast(t('set.d.diagDone')); } catch (e) { console.error(e); toast(t('toast.saveFail')); }
    data.busy = ''; render();
  }
  function importMenu() {
    if (!data.backups.length) { api.openBackupsFolder().catch(() => {}); toast(t('set.d.noBackups')); return; }
    const when = (b) => new Date(b.at * 1000).toLocaleString(document.documentElement.lang === 'ru' ? 'ru-RU' : 'en-US', { dateStyle: 'medium', timeStyle: 'medium' });
    openMenu(els.get('import'), [...data.backups.map((b) => ({ label: when(b) + ' · ' + Math.max(1, Math.round(b.size / 1024)) + ' KB', run: () => confirm(els.get('import'), t('set.d.importAsk', { when: when(b) }), t('set.d.importDo'), () => importBackup(b)) })),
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
    const el = els.get('pf-' + p.id);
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
  const focusable = (r) => r.kind !== 'info' && r.kind !== 'status';
  let rows = [], fIdx = [];   // rows of the page; indexes of the focusable ones

  function build(r) {
    const el = h('button', { class: 'st-row ringable', type: 'button', role: 'listitem' },
      h('span', { class: 'st-lead' }), h('span', { class: 'st-tx' }, h('span', { class: 'st-l' }), h('span', { class: 'st-d' })),
      h('span', { class: 'st-v' }), h('span', { class: 'sw' }, h('i')), h('span', { class: 'st-ck' }, ico('check')), h('span', { class: 'st-go' }, ico('chevron')),
      h('span', { class: 'st-bar' }, h('i')));
    el.addEventListener('click', () => { const i = fIdx.findIndex((x) => rows[x].key === el.dataset.key); if (i >= 0) { fi = i; paint(); } const rr = rows.find((x) => x.key === el.dataset.key); rr && rr.run && rr.run(); });
    el.addEventListener('pointerenter', () => { const i = fIdx.findIndex((x) => rows[x].key === el.dataset.key); if (i >= 0) { fi = i; paint(); } });
    return el;
  }
  function fill(el, r) {
    el.dataset.key = r.key;
    el.dataset.kind = r.kind;
    el.querySelector('.st-l').textContent = r.label || '';
    const d = el.querySelector('.st-d'); d.textContent = r.desc || ''; d.hidden = !r.desc;
    const lead = el.querySelector('.st-lead');
    const leadKey = r.lead || (r.avatar ? "av:" + r.avatar.steamId + ":" + (r.avatar.avatar ? r.avatar.avatar.length : 0) : "");
    if (leadKey && lead.dataset.src !== leadKey) { lead.replaceChildren(r.avatar ? avatarEl(r.avatar) : launcherMark(r.lead)); lead.dataset.src = leadKey; }
    lead.hidden = !leadKey;
    const v = el.querySelector('.st-v'); v.textContent = r.value || ''; v.hidden = !r.value;
    el.querySelector('.sw').hidden = r.kind !== 'toggle';
    el.querySelector('.sw').classList.toggle('on', !!r.on);
    el.querySelector('.st-ck').hidden = !(r.kind === 'radio' && r.on);
    el.querySelector('.st-go').hidden = r.kind !== 'nav' && !r.chev && !(r.kind === 'account' && r.menu);
    const bar = el.querySelector('.st-bar'); bar.hidden = r.bar == null;
    if (r.bar != null) bar.firstChild.style.transform = `scaleX(${r.bar})`;
    el.setAttribute('aria-checked', r.kind === 'toggle' || r.kind === 'radio' ? String(!!r.on) : '');
    if (r.kind === 'toggle') el.setAttribute('role', 'switch'); else el.setAttribute('role', 'listitem');
  }

  function render(animate = false) {
    const key = page || 'root';
    rows = pages[key]();
    fIdx = rows.map((r, i) => (focusable(r) ? i : -1)).filter((i) => i >= 0);
    fi = Math.max(0, Math.min(fi, fIdx.length - 1));
    const nsig = key + ':' + rows.map((r) => r.key).join(',');
    const same = nsig === sig;
    sig = nsig;
    title.textContent = page ? t('set.cat.' + page) : t('set.title');
    back.setAttribute('aria-label', page ? t('set.back') : t('set.back'));
    const nodes = rows.map((r) => {
      let el = same ? els.get(r.key) : null;
      if (!el) { el = r.kind === 'info' ? h('p', { class: 'st-info' }) : build(r); }
      if (r.kind === 'info') { el.textContent = r.label; el.classList.toggle('quiet', !!r.quiet); el.dataset.key = r.key; } else fill(el, r);
      return [r.key, el];
    });
    if (!same) { els.clear(); nodes.forEach(([k, e]) => els.set(k, e)); list.replaceChildren(...nodes.map(([, e]) => e)); if (animate) enter(nodes.map(([, e]) => e)); }
    paint();
  }
  function paint() {
    const cur = fIdx[fi];
    rows.forEach((r, i) => { const el = els.get(r.key); if (el && focusable(r)) el.classList.toggle('on', i === cur); });
    const sel = rows[cur] && els.get(rows[cur].key);
    if (sel && sel.scrollIntoView) sel.scrollIntoView({ block: 'nearest' });
  }

  subscribe((keys) => {
    if (keys.has('overlay')) {
      const on = state.overlay === 'settings';
      root.hidden = !on;
      if (on) {
        const want = state.settingsPage; state.settingsPage = null;
        page = null; fi = 0; sig = ''; loadAccounts(); load.profiles(); render(true);
        if (want && pages[want]) open(want);
        requestAnimationFrame(() => root.classList.add('shown'));
      } else root.classList.remove('shown');
    } else if (state.overlay === 'settings' && (keys.has('settings') || keys.has('fullscreen') || keys.has('refreshing') || keys.has('components') || keys.has('libVer') || keys.has('accounts') || keys.has('steamAcc') || keys.has('friendsCfg') || keys.has('shopSettings') || keys.has('notes'))) render();
  });

  return {
    command(cmd) {
      if (cmd === 'up') { fi = (fi + fIdx.length - 1) % fIdx.length; paint(); }
      else if (cmd === 'down') { fi = (fi + 1) % fIdx.length; paint(); }
      else if (cmd === 'first') { fi = 0; paint(); }
      else if (cmd === 'last') { fi = fIdx.length - 1; paint(); }
      else if (cmd === 'pageLeft') { fi = Math.max(0, fi - 5); paint(); }
      else if (cmd === 'pageRight') { fi = Math.min(fIdx.length - 1, fi + 5); paint(); }
      else if (cmd === 'accept') { const r = rows[fIdx[fi]]; r && r.run && r.run(); }
      else if (cmd === 'back') goBack();
      else if (cmd === 'settings') set({ overlay: null });
      return true;
    },
  };
}
