// Settings: PS5-style full-screen list. Root = categories, each opens a page of rows (toggle / radio / action / note).
// Rows are keyed and updated in place, so switches animate and focus survives live updates (download progress, scans).
import { h, ico } from '../dom.js';
import { api, onMcpChanged } from '../ipc.js';
import { state, set, subscribe, feature, takeOverlayAt, returnTo, isChild, gameById } from '../state.js';
import { patchSettings, installComponent, cancelComponent, loadAccounts, loadComponents } from '../actions.js';
import { openMenu } from '../parts/menu.js';
import { toggleFullscreen } from '../parts/topbar.js';
import { lostRows } from '../parts/lost.js';
import { awayRows, createRows } from '../parts/rows.js';
import { plainError } from '../util.js';
import { toast } from '../parts/toast.js';
import { framesRow } from '../parts/framesrow.js';
import { ingamePage, askIngame } from '../parts/ingamerow.js';
import { THEMES, ACCENTS, CONTRASTS } from '../theme.js';
import { placeTiles, offerRows, offerSeen } from '../parts/places.js';
import { loadNotes, noteText, noteAge, openNote, markAllRead, clearNotes } from '../system.js';
import { loadMedia, openMedia } from '../media.js';
import { openPadTest } from '../open.js';
import { openEdges, edgeText } from './edges.js';
import { readPads, askPadMouse, anyPad } from '../pads.js';
import { openArrange } from './arrange.js';
import { t } from '../i18n.js';
import { createSteamRow } from '../parts/steamrow.js';
import { buzz, sound, syncSounds } from '../haptics.js';
import { createAddonPages } from '../parts/addonrows.js';
import { createFamilyPages } from '../parts/familyrows.js';
import { createSyncPage } from '../parts/syncrows.js';
import { createStreamPages } from '../parts/streamrows.js';
import { createSigninPage } from '../parts/signinrows.js';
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
/** A value of the text size or the contrast; what follows the system has one name everywhere. */
const wordOf = (key, x) => t(x === 'auto' ? 'set.lang.auto' : key + x);
/** The rows of a page: named from the index, without those this system or a child profile does not have, and no title over nothing. */
const shownRows = (rows, page) => {
  const left = named(page, rows).map((r) => (isChild() && ['nav-home', 'nav-pictures', 'nav-system'].includes(r.key) ? { ...r, desc: '' } : r));
  return isChild() ? left.filter((r, i) => r.kind !== 'head' || (left[i + 1] && left[i + 1].kind !== 'head')) : left;
};

/** What an assistant asked about, for people: the game or the words it looked for. The log keeps the arguments as they came (JSON, cut when long). */
function askedFor(note) {
  try { const a = JSON.parse(note), g = a.id && gameById(a.id); return g ? g.title : [a.text, a.term].find((x) => typeof x === 'string') || ''; } catch { return ''; }
}

export function mountSettings(root) {
  const back = h('button', { class: 'st-back ringable', type: 'button', 'aria-label': t('set.back'), onclick: () => goBack() }, ico('back'));
  const title = h('h1', { class: 'st-title' }, t('set.title'));
  const over = h('p', { class: 'st-over', hidden: true });
  const list = h('div', { class: 'st-list', role: 'group' });
  const tabBtn = (id, label) => h('button', { class: 'st-tab', type: 'button', onclick: () => showTop(id) }, label);
  const tabs = { menu: tabBtn('menu', t('hint.menu')), root: tabBtn('root', t('set.title')) };
  const tabBar = h('nav', { class: 'st-tabs', 'aria-label': t('hint.tabs') }, tabs.menu, tabs.root);
  root.append(back, tabBar, over, title, list);

  let page = null, top = 'menu';   // page: null on the first screen, `top` is its section
  const rl = createRows(list);
  let addonsFi = 0;
  const cameBy = {};   // page -> the row that opened it: Back returns there
  const topKey = {};   // section of the first screen -> the entry used last, as long as Hex runs
  const below = { rl, show: (p) => open(p), isPage: (p) => page === p, rerender: () => { if (page === 'devices' || (page && !TOPS.includes(parentOf(page)))) render(); } };
  const sync = createSyncPage(below), signins = createSigninPage(below);
  const away = createStreamPages({ rl, show: (p) => open(p), jump: (p) => jump(p), back: () => goBack(), rerender: () => { if (page === 'stream' || page === 'streamgames') render(); } });
  const phone = createPhonePage({ rl, isPage: (p) => page === p, rerender: () => { if (page === 'phone') render(); } });
  let wantKey = null;   // the row a link points at; its page may still be loading
  let cameFrom = null;   // { page, overlay, at }: this page was opened from there (the results of the search, the bell), and Back returns there
  const ap = createAddonPages({ rl, current: () => page, show: (p) => (DEV_UP[p] ? below2(p) : open(p)), openHere: (id) => { page = 'addons'; ap.openDetail(id); }, back: () => goBack(), isDetail: () => page === 'addon', rerender: () => render(), devEntry: () => dev.entry() });
  const DEV_UP = { addonupd: 'addons', addoncat: 'addons', addonnew: 'addoncat', addonmore: 'addon', addondev: 'addons', addonlog: 'addondev', addoncheck: 'addondev' };   // where Back goes from the developer pages
  const devFi = {};   // page -> the row to come back to
  const dev = createDevPages({ rl, current: () => page, rerender: () => render(), details: (id) => { page = 'addons'; ap.openDetail(id); },
    show: (p) => below2(p) });
  function below2(p) { devFi[page] = rl.fi; page = p; rl.fi = 0; render(true); }
  // data of the pages that ask the backend when opened (re-rendered when the answer comes)
  const data = { themes: [], activeTheme: null, walls: [], pads: null, padMouse: null, mcp: null, mcpLog: null };
  // A page of several parts: each is read on its own, and one that failed has a row in its place.
  const parts = new Set();
  const part = async (k, fn) => {
    let ok = false;
    try { ok = (await fn()) !== false; } catch (e) { console.error(e); }
    if (ok) parts.delete(k); else parts.add(k);
    render();
  };
  const partRow = (p, k, label) => (parts.has(k) ? [{ key: 'part-' + k, kind: 'action', label, desc: t('set.partFail'), value: t(reading.has(p) ? 'store.loading' : 'cat.retry'), run: () => read(p) }] : []);
  const loadFrames = () => (feature('frames') && !isChild() ? [part('frames', frames.load)] : []);
  // A loader answers false when the read failed. `lost` keeps those pages, `reading` the ones whose answer is still on its way.
  const load = {
    gamepad: async () => {
      const each = (k, fn) => fn().then((v) => { data[k] = v; render(); }).catch((e) => console.error(e));
      await Promise.all([each('pads', readPads), each('padMouse', askPadMouse)]);
    },
    stream: () => away.load(),
    devices: async () => { if (!isChild()) await Promise.all([sync.load(), signins.load()]); },
    screen: async () => { await Promise.all([askDisplays(), ...(feature('ingame') ? [] : loadFrames())]); render(); },
    ingame: () => Promise.all([ingame.load(), ...loadFrames()]).catch((e) => { console.error(e); return false; }),
    shots: async () => { try { const l = (await loadMedia()).items.filter((x) => !x.clip); data.hasShots = !isChild() && l.length > 0; data.hasFavs = l.some((x) => x.fav && x.game); render(); } catch (e) { console.warn('shots', e); } },   // no screenshots: no switch for them
    profiles: () => fp.load(),
    notifications: () => loadNotes(),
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
  const blank = { mcp: () => !data.mcp, mcplog: () => !data.mcpLog, phone: () => !phone.ready(), profiles: () => !fp.loaded(), ingame: () => !ingame.ready() };
  const pageLost = (p, text) => lostRows(text, () => read(p), reading.has(p));
  const blankRows = (p) => (reading.has(p) && !lost.has(p) ? [{ key: 'wait', kind: 'info', quiet: true, label: t('store.loading') }] : pageLost(p, t('set.loadFail')));
  // the assistant side changed something (a call was logged, "always allow" was stored): refresh the page that shows it
  onMcpChanged(() => { if (state.overlay === 'settings' && (page === 'mcp' || page === 'mcplog')) load[page](); });
  const confirm = (anchor, title, doLabel, run) => openMenu(anchor, [{ label: t('ask.cancel'), run: () => {} }, { label: doLabel, run }], { title });
  const fp = createFamilyPages({ rl, show: (p) => open(p), back: () => goBack(), rerender: () => { if (state.overlay === 'settings') render(); }, confirm });
  const steamRow = createSteamRow({ rl, rerender: () => { if (page === 'addons') render(); }, confirm });
  const onComp = () => state.components[AI] || null;
  /** The first screen, on the section and the entry used last. */
  function showTop(id, animate = true) {
    if (!page) keepTop();
    top = id; page = null; rl.fi = 0; render(animate);
    if (topKey[top]) rl.focusKey(topKey[top]);
  }
  const keepTop = () => { const r = rl.current(); if (r) topKey[top] = r.key; };
  /** What page `p` was opened over from outside of Settings. */
  const outside = (p) => (cameFrom && cameFrom.page === p && !cameFrom.below ? { overlay: cameFrom.overlay, at: cameFrom.at, under: cameFrom.under || null } : null);
  let led = null;        // the screen a page of here led to, until there is none over Home
  const outAgain = () => { const out = cameFrom; cameFrom = out.under || null; returnTo(out); };
  const goBack = () => {
    if (page === 'streamgames' && away.leave()) return;
    if (cameFrom && page === cameFrom.page && cameFrom.below) {
      const { below, before } = cameFrom;
      cameFrom = before; page = below.page; rl.fi = 0; render(true); rl.focusKey(below.key);
      if (page === 'stream') away.load();   // sync may have been switched on there
      return;
    }
    if (cameFrom && (page ? page === cameFrom.page : TOPS.includes(cameFrom.page))) { outAgain(); return; }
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
    open(p, key);
  };
  /** `key`: the row the focus goes to, when it is not the first one. */
  const open = (p, key = null) => {
    if (p === 'addon') { addonsFi = rl.fi; page = p; rl.fi = 0; render(true); return; }
    const up = parentOf(p), r = rl.current();
    if (!page && up === top) keepTop();
    else if (page === up && r) cameBy[p] = r.key;
    page = p; rl.fi = 0; lost.delete(p); read(p); render(true);
    if (key) { if (rl.el(key)) rl.focusKey(key); else wantKey = key; }
    if (p === 'sync') sync.load(); if (p === 'signins') signins.load();
  };

  /** What the pages in files of their own work with: parts/storepages.js says what it is. */
  const shared = { rl, nav, show: (p, key) => open(p, key), back: () => goBack(), rerender: () => { if (state.overlay === 'settings') render(); }, current: () => page, read: (p) => read(p), confirm, data, part, partRow };
  // the counter over a game comes and goes with this switch
  const frames = framesRow(rl, () => { shared.rerender(); askIngame().then(shared.rerender, (e) => console.error(e)); });
  const ingame = ingamePage((k) => rl.el(k), shared.rerender, () => [...frames.rows(), ...partRow('ingame', 'frames', t('ran.row'))]);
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
      nav('screen', 'set.cat.screen', feature('windowed') ? 'set.cat.screenHint' : 'set.w.sizeHint', { icon: 'fullscreen' }),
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

    pictures: () => {
      const c = onComp(), s = state.settings;
      const busy = c && c.state === 'downloading', ready = c && c.state === 'ready', failed = c && c.state === 'failed';
      const mb = c && c.sizeBytes ? Math.round(c.sizeBytes / 1048576) : 45;
      const aiOn = !!(s.aiUpscale && ready) || !!busy;
      const noVulkan = !!(state.env && state.env.vulkan === false);
      const wp = s.wallpaper ? (isShot(s.wallpaper) ? { name: t('set.p.wallShot') } : data.walls.find((w) => w.path === s.wallpaper) || { name: s.wallpaper.split(/[\\/]/).pop().replace(/\.[^.]+$/, '') }).name : t('set.p.wallNone');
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
        // one switch: it downloads the network by itself and stops the download when it is turned off again. Its state unknown: only the row that asks again
        ...(parts.has('comp') ? partRow('pictures', 'comp', t('set.p.ai')) : [{ key: 'ai', kind: 'toggle', on: aiOn && !noVulkan, bar: busy ? c.progress : null,
          desc: noVulkan ? t('set.p.noVulkan') : busy ? t('set.p.busy', { p: Math.round(c.progress * 100) }) : failed ? plainError(c.error) : t(ready ? 'set.p.aiHint' : 'set.p.aiGet', { mb }),
          run: () => {
            if (noVulkan) return;
            if (busy) cancelComponent(AI);
            else if (aiOn) patchSettings({ aiUpscale: false });
            else if (ready) patchSettings({ aiUpscale: true });
            else installComponent(AI);
          } }]),
        { key: 'sounds', kind: 'toggle', on: !!s.uiSounds, run: async () => { const on = !s.uiSounds; await patchSettings({ uiSounds: on }); if (on && await syncSounds()) sound('select'); } },
      ];
      return rows;
    },

    screen: () => [
      fullScreenRow(),
      ...(fullScreenChoice().together ? [{ key: 'same', kind: 'toggle', desc: t('set.w.sameHint'), on: state.settings.sameScreen !== false, run: () => patchSettings({ sameScreen: state.settings.sameScreen === false }) }] : []),
      { key: 'size', kind: 'action', chev: true, desc: t('set.w.sizeHint'), value: sizeWord(),
        run: () => openMenu(rl.el('size'), Object.keys(SIZES).map((x) => ({ check: sizeNow() === x, label: sizeName(x), run: () => patchSettings(SIZES[x]) })), { title: t('set.w.size') }) },
      { key: 'contrast', kind: 'action', chev: true, value: wordOf('set.w.contrast.', state.settings.contrast || 'auto'),
        run: () => openMenu(rl.el('contrast'), CONTRASTS.map((x) => ({ check: (state.settings.contrast || 'auto') === x, label: wordOf('set.w.contrast.', x), run: () => patchSettings({ contrast: x }) })), { title: t('set.w.contrast') }) },
      { key: 'motion', kind: 'toggle', on: !!state.settings.reduceMotion, run: () => patchSettings({ reduceMotion: !state.settings.reduceMotion }) },
      { key: 'read', kind: 'toggle', desc: t(state.settings.readAloud && state.noVoice ? 'set.w.readNone' : 'set.w.readHint'), on: !!state.settings.readAloud, run: () => patchSettings({ readAloud: !state.settings.readAloud }) },
      { key: 'edges', kind: 'nav', desc: t('set.w.edgesHint'), value: edgeText(state.settings.screenEdges), run: () => openEdges({ page: 'screen', key: 'edges' }) },
      ...(!feature('ingame') ? [...frames.rows(), ...partRow('screen', 'frames', t('ran.row'))] : !isChild() ? [nav('ingame', 'set.cat.ingame', 'ing.pageHint')] : []),
    ],
    ingame: () => ingame.rows(),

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
      const n = state.notes;
      // the choice itself is on the page about the start of Hex, with the other things Hex does while nobody looks
      const tell = isChild() || !feature('notifications') ? [] : [{ key: 'nav-notices', kind: 'nav', label: t('set.n.toast'), run: () => jump('start', 'notices') }];
      const last = tell.length ? [{ key: 'h-tell', kind: 'head', label: t('set.title') }, ...tell] : [];
      if (!n.items.length) return [...(lost.has('notifications') ? pageLost('notifications', t('set.n.fail')) : [{ key: 'none', kind: 'info', label: t('set.n.none') }]), { key: 'about', kind: 'info', quiet: true, label: t('set.n.about') }, ...last];
      seen(n.items);
      return [
        ...n.items.slice(0, 30).map((x) => ({ key: 'note-' + x.id, ...(x.kind === 'time' ? { kind: 'item' } : { kind: 'nav' }), label: noteText(x), desc: noteAge(x), value: x.read && !fresh.has(x.id) ? '' : t('set.n.new'), run: () => openNote(x, jump, outside('notifications')) })),
        ...last,
        ...awayRows([{ key: 'clear', label: t('set.n.clearIt'), run: () => confirm(rl.el('clear'), t('set.n.clearAsk'), t('set.n.clearDo'), () => clearNotes()) }]),
      ];
    },

    ...fp.pages,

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
      if (m.enabled) rows.push({ key: 'note', kind: 'info', quiet: true, label: t('set.mcp.note', { v: m.protocol }) }, ...awayRows([{ key: 'revoke', label: t('set.mcp.revokeAll'), desc: t('set.mcp.revokeHint'), run: () => confirm(rl.el('revoke'), t('set.mcp.revokeAsk'), t('set.mcp.revokeDo'), () => mcpSet({ revoke: true })) }], t('set.mcp.off2')));
      return rows;
    },

    mcplog: () => {
      const rows = [];
      if (!data.mcpLog.length) rows.push({ key: 'none', kind: 'info', label: t('set.mcp.logEmpty') });
      data.mcpLog.forEach((e, i) => rows.push({ key: 'e-' + i, kind: 'item', label: t('mcp.t.' + e.tool) === 'mcp.t.' + e.tool ? e.tool : t('mcp.t.' + e.tool), desc: [noteAge({ at: e.at }), e.client === 'settings' ? '' : e.client, askedFor(e.note)].filter(Boolean).join('  ·  '), value: e.tool.startsWith('mcp_') || e.tool === 'revoke' ? '' : t('mcp.o.' + e.outcome) }));
      if (data.mcpLog.length) rows.push(...awayRows([{ key: 'clear', label: t('set.mcp.logClear'), run: () => confirm(rl.el('clear'), t('set.mcp.logClearAsk'), t('set.mcp.logClear'), async () => { try { await api.mcpAuditClear(); data.mcpLog = []; } catch (e) { console.error(e); } render(); }) }]));
      return rows;
    },

    // the pages that have a file of their own; they go before an old page of the same name
    ...modules[0].pages,
    ...modules[1].pages,
  };
  function nav(p, label, hintKey, more) { return { key: 'nav-' + p, kind: 'nav', label: t(label), desc: hintKey ? t(hintKey) : '', run: () => open(p), ...more }; }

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
  const idleText = (n) => (n ? t('set.w.idle.n', { n }) : t('set.w.idle.0'));
  const isShot = (path) => /[\\/]hex-shot-[^\\/]*$/.test(path);   // WALL in src/media/mod.rs
  /** A picture taken in a game: the gallery, which here only chooses. */
  const wallFromShots = () => openMedia({ back: { page: 'pictures', key: 'wall' }, pick: async (it) => {
    try { await patchSettings({ wallpaper: await api.mediaSetWallpaper(it.path) }); return true; } catch (e) { console.error(e); toast(t('toast.saveFail')); return false; }
  } });
  function wallpaperMenu() {
    const cur = state.settings.wallpaper;
    const items = [{ check: !cur, label: t('set.p.wallNone'), run: () => patchSettings({ wallpaper: null }) },
      ...(data.hasShots ? [{ label: t('set.p.wallShots'), run: wallFromShots }] : []),
      ...data.walls.map((w) => ({ check: cur === w.path, label: isShot(w.path) ? t('set.p.wallShot') : w.name, run: () => patchSettings({ wallpaper: w.path }) })),
      // wallpapers of add-ons: the image is copied into the wallpapers folder, then it is a wallpaper like any other
      ...addonWallpapers().map((w, i) => ({ label: loc(w.addonName) + '  ·  ' + w.name, sep: i === 0, run: async () => { try { await patchSettings({ wallpaper: await applyAddonWallpaper(w.addon, w.id) }); data.walls = await api.listWallpapers(); } catch (e) { console.error(e); toast(t('toast.saveFail')); } } })),
      { label: t('set.p.wallFolder'), run: () => { api.openWallpapersFolder().catch(() => {}); toast(t('set.p.wallFolderHint')); } }];
    openMenu(rl.el('wall'), items, { title: t('set.p.wall') });
  }
  // ---- rendering
  const titleOf = (p) => { const [id, one] = split(p), m = modules.find((x) => x.pages[id] && x.title); return (m && m.title(id, one)) || nameOf(p); };
  const nameOf = (p) => (p === 'addon' ? ap.title() : ap.pages[p] ? ap.title(p) : DEV_UP[p] ? dev.title(p) : p === 'profile' ? fp.title() : t('set.cat.' + p));
  function render(animate = false) {
    if ((page === 'addon' || page === 'addonmore') && ap.isGone()) { page = 'addons'; rl.fi = addonsFi; }
    if (page === 'profile' && fp.loaded() && fp.gone()) page = 'profiles';
    const [id, one] = split(page || top);
    for (const m of modules) if (page && m.pages[id] && m.gone && m.gone(id, one)) { goBack(); return; }
    tabBar.hidden = !!page; title.classList.toggle('sr-only', !page);   // the two sections stand there; who listens still hears where they are
    for (const x of TOPS) { tabs[x].classList.toggle('active', x === top); tabs[x].setAttribute('aria-current', String(x === top)); }
    title.textContent = page ? titleOf(page) : t(top === 'menu' ? 'hint.menu' : 'set.title');
    const up = page && (page === 'addon' ? 'addons' : DEV_UP[page] || parentOf(page));
    over.hidden = !up || TOPS.includes(up);   // a page below a page says whose it is
    over.textContent = over.hidden ? '' : titleOf(up);
    if (!page && top === 'menu') offerSeen();   // the row stands there
    const rows = blank[id] && blank[id](one) ? blankRows(page) : pages[id](one);
    rl.render(id === 'menu' ? rows : shownRows(rows, id), { scope: page || top, animate });
    if (wantKey && rl.el(wantKey)) { rl.focusKey(wantKey); wantKey = null; }
  }

  let before = null;   // the overlay that was open last
  subscribe((keys) => {
    if (keys.has('overlay')) {
      const on = state.overlay === 'settings', last = before;
      before = state.overlay;
      root.hidden = !on;
      if (last === 'settings' || !state.overlay) led = state.overlay;
      if (on) {
        const at = takeOverlayAt();   // back from the screen a row opened: the same page and row
        const { page: want, key: row } = at ? arrive(at.page, at.key) : arrive(state.settingsPage); state.settingsPage = null;
        fresh.clear();
        // a tile of the menu leads back here without `at`; Start on its screen opens the menu once more, and the way out of the first one waits under it
        cameFrom = !at ? (last && cameFrom && TOPS.includes(cameFrom.page) && cameFrom.overlay !== last ? cameFrom : null)
          : at.out ? { page: want, under: led && led === last ? cameFrom : null, ...at.out } : at.from ? { page: want, overlay: 'search', at: at.from } : cameFrom && cameFrom.overlay === last ? null : cameFrom;   // `at` without them: back from a screen of this page. Left by its own Back it is no way to go again: the two would lead to each other for ever
        rl.reset(); lost.clear(); parts.clear(); if (!isChild()) loadAccounts(); read('profiles');
        const known = !!pages[split(want)[0]], way = known ? [want] : ['menu'];   // every page on the way there: Back walks the same way out
        while (parentOf(way[0])) way.unshift(parentOf(way[0]));
        page = way[0]; showTop(way[0]);
        for (const p of way.slice(1)) { rl.focusKey('nav-' + p); open(p); }
        if (!known) rl.focusKey('nav-' + want);   // back from a screen of its own: its tile
        if (row) { if (rl.el(row)) rl.focusKey(row); else wantKey = row; }
        requestAnimationFrame(() => root.classList.add('shown'));
      } else { if (!page && root.classList.contains('shown')) keepTop(); root.classList.remove('shown'); }
    } else if (state.overlay === 'settings' && (keys.has('settings') || keys.has('fullscreen') || keys.has('refreshing') || keys.has('components') || keys.has('libVer') || keys.has('accounts') || keys.has('accLost') || keys.has('noVoice') || keys.has('launcherSetup') || keys.has('launcherOffers') || keys.has('steamAcc') || keys.has('friendsCfg') || keys.has('steamKeySet') || keys.has('shopSettings') || keys.has('notes') || keys.has('updCheck') || keys.has('addonVer') || keys.has('family') || (page === 'addon' && keys.has('addonDownloads')) || (page === 'ingame' && keys.has('padKind')) || keys.has('thirdParty') || keys.has('streaming'))) render();
    if (keys.has('addonVer') && state.overlay === 'settings' && page === 'pictures') load.pictures();   // a theme add-on switched off / removed: refresh the theme list
  });

  return {
    /** For the search over this page (false: a page of one add-on, or a page behind it, has no address). */
    here: () => { const out = outside(page || top); return page !== 'addon' && !DEV_UP[page] && { page: page || top, key: (rl.current() || {}).key, ...(out ? { out } : {}) }; },
    command(cmd) {
      wantKey = null;
      if (rl.command(cmd)) return true;
      if ((cmd === 'prevTab' || cmd === 'nextTab') && !page) { const to = beside(TOPS, top, cmd === 'nextTab' ? 1 : -1); if (to) showTop(to); return true; }
      if (cmd === 'back') goBack();
      else if (cmd === 'settings') { if (!page && cameFrom) outAgain(); else set({ overlay: null }); }   // Start again: where it was pressed first
      return true;
    },
  };
}
