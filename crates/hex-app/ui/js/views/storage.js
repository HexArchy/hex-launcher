// "Место на дисках": what fills each drive and which games can go. Reached from Settings and from the library's "…" menu.
// Hex deletes nothing: a removal is confirmed here for one game and handed to that game's launcher (src/storage.rs).
import { h, ico, enter } from '../dom.js';
import { api, onStorageChanged } from '../ipc.js';
import { state, set, subscribe, gameById, pageFromOverlay, takeOverlayAt } from '../state.js';
import { t, plural, midSentence } from '../i18n.js';
import { fmtSize, fmtLast, neverKnown, originName, sourceApp } from '../util.js';
import { gameIcon } from '../parts/art.js';
import { openMenu } from '../parts/menu.js';
import { emptyPage, emptyState } from '../parts/empty.js';
import { askUninstall } from '../parts/uninstallask.js';
import { toast } from '../parts/toast.js';
import { refresh, openFolder, loadComponents, removeComponent } from '../actions.js';
import { reveal } from '../nav.js';

let from = null;
/** The button of the temporary files. */
export const openTemp = () => { from = null; set({ overlay: 'storage', overlayAt: { temp: true } }); };
/** `id`: the game to stand on. */
export const openStorage = (origin = null, id = null) => { from = origin; set({ overlay: 'storage', ...(id ? { overlayAt: { id, only: null } } : {}) }); };

const DAY = 86400, GB = 1024 ** 3;
const STALE_AFTER = 180 * DAY, STALE_FROM = 10 * GB;
const isStale = (g) => (g.sizeBytes || 0) >= STALE_FROM && !neverKnown(g) && (g.lastPlayed ? Date.now() / 1000 - g.lastPlayed > STALE_AFTER : g.playtimeSecs < 60);
const playedText = (g) => (neverKnown(g) ? t('dsk.noDate') : g.lastPlayed ? t('dsk.played', { w: midSentence(fmtLast(g)) }) : fmtLast(g));
const sizeText = (g) => (g.sizeBytes == null ? '' : (g.partial ? '> ' : '') + fmtSize(g.sizeBytes));
const short = (s, n = 40) => (s.length > n ? s.slice(0, n) + '…' : s);

export function mountStorage(root) {
  const back = h('button', { class: 'st-back ringable', type: 'button', 'aria-label': t('set.back'), onclick: () => leave() }, ico('back'));
  const title = h('h1', { class: 'st-title' }, t('dsk.title'));
  const note = h('span', { class: 'tro-scan' });
  const temp = h('button', { class: 'cbtn ringable stt-retry dsk-tool', type: 'button', 'aria-haspopup': 'menu', onclick: () => tempMenu(), onpointerenter: () => focus('tool', 1, false) });
  const tool = h('button', { class: 'cbtn ringable stt-retry dsk-tool', type: 'button', onclick: () => runTool(), onpointerenter: () => focus('tool', 0, false) });
  const tools = h('div', { class: 'stt-tabs tro-tools' }, tool, temp, note);
  const driveList = h('div', { class: 'dsk-drives' });
  const head = h('h2', { class: 'dsk-h' });
  const gameList = h('div', { class: 'dsk-games' });
  const body = h('div', { class: 'dsk-body' }, driveList, h('div', { class: 'dsk-right' }, head, gameList));
  root.append(back, title, tools, body);
  const empty = emptyPage(root, body);

  let data = null, failed = false, ticket = 0, timer = 0;
  let again = null;                       // { id, only }: where the user was before a game's page
  let only = null;                        // drive id: the list shows its games
  let zone = 'games', at = { tool: 0, drives: 0, games: 0 };
  let cache = null;                       // how much the temporary files of Hex take
  let wantTemp = false;                   // the search asked for them
  let els = { tool: [tool, temp], drives: [], games: [] };
  let shown = [];                         // games of the list, as drawn
  const waiting = new Map();              // id -> { title, drive } handed to a launcher from this screen

  const leave = () => set(from === 'settings' ? { overlay: 'settings', settingsPage: 'storage' } : { overlay: from });
  const visible = () => state.overlay === 'storage';
  const driveOf = (g) => (data && data.drives.find((d) => d.id === g.drive)) || null;
  const busy = () => !!data && data.measure.state !== 'idle';

  async function load({ measure = false, animate = false } = {}) {
    const my = ++ticket;
    let next = null;
    try { next = await api.storageOverview(); } catch (e) { console.error(e); }
    if (my !== ticket || !visible()) return;
    failed = !next && !data;
    if (next) { data = next; noticeRemoved(); }
    render(animate);
    if (next && measure && next.games.some((g) => g.pending)) api.storageMeasure(false).catch((e) => console.error(e));
  }
  // sizes come in one by one: one repaint for a burst of them
  const later = () => { if (!timer) timer = setTimeout(() => { timer = 0; if (visible()) load(); }, 500); };

  function noticeRemoved() {
    for (const [id, w] of waiting) {
      const g = data.games.find((x) => x.id === id);
      if (g) {
        // the backend saw the launcher at it and no longer does: the user said no there
        if (g.removing) w.seen = true; else if (w.seen) waiting.delete(id);
        continue;
      }
      waiting.delete(id);
      const d = data.drives.find((x) => x.id === w.drive);
      toast(d && d.ready ? t('dsk.removedFree', { t: w.title, d: d.name, s: fmtSize(d.free) }) : t('dsk.removed', { t: w.title }), 5000);
    }
  }

  async function runTool() {
    if (!data) { failed = false; render(); load({ measure: true }); return; }
    if (busy()) { await api.storageCancel().catch((e) => console.error(e)); return; }
    await refresh({ silent: true });
    await load();
    api.storageMeasure(true).catch((e) => console.error(e));
  }

  // ---- the temporary files of Hex: pages of the store and covers, fetched again when they are needed
  const tempSize = (b) => (b > 0 ? fmtSize(b) : t('set.d.empty'));
  const loadCache = async () => { try { cache = await api.cacheInfo(); } catch (e) { console.error(e); cache = null; } if (visible()) renderTools(); };
  /** The neural network for the pictures, once nobody uses it any more. */
  const network = () => { const c = state.components.realesrgan; return c && c.state === 'ready' && !state.settings.aiUpscale ? c : null; };
  function tempMenu() {
    const row = (kind, name, key) => ({ label: t(name) + (cache ? '  ·  ' + tempSize(cache[key]) : ''), run: async () => {
      try { cache = await api.clearCache(kind); toast(t('set.d.cleared')); } catch (e) { console.error(e); toast(t('toast.saveFail')); }
      renderTools();
    } });
    openMenu(temp, [{ label: t('ask.cancel'), run: () => {} }, row('store', 'set.d.cStore', 'storeBytes'), row('art', 'set.d.cArt', 'artBytes'),
      ...(network() ? [{ label: t('set.p.net') + (network().sizeBytes ? '  ·  ' + fmtSize(network().sizeBytes) : ''), run: async () => { await removeComponent('realesrgan'); toast(t(network() ? 'toast.saveFail' : 'set.d.cleared')); } }] : [])], { title: t('set.d.clear'), note: t('set.d.clearHint') });
  }

  // ---- one game

  function gameMenu(g, el) {
    const d = driveOf(g), tile = gameById(g.id), list = [];
    if (g.remove !== 'none') list.push({ label: t('uninstall.do'), run: () => confirmRemove(g, el) });
    if (tile) list.push({ label: t('menu.page'), run: () => pageFromOverlay(tile.id, { id: g.id, only }) });
    if (d && d.ready) list.push({ label: t('menu.folder'), run: () => openFolder(g.id) });
    if (!list.length) { toast(t('dsk.offlineHint', { t: g.title })); return; }
    openMenu(el, list, { title: short(g.title) + (g.sizeBytes == null ? '' : '  ·  ' + sizeText(g)), align: 'right' });
  }

  function confirmRemove(g, el) {
    const d = driveOf(g), how = { hex: 'hex', setup: 'setup', direct: 'client' }[g.remove] || (g.source === 'xbox' ? 'windows' : 'page');
    askUninstall(g.id, { anchor: el.isConnected ? el : root, how, align: 'right', run: () => remove(g),
      disk: { title: g.title, source: g.source, drive: d && d.name !== '/' ? d.name : '', bytes: g.sizeBytes == null ? null : g.sizeBytes - (g.modsBytes || 0), shared: g.sharedWith } });
  }

  async function remove(g) {
    try {
      const how = await api.storageRemove(g.id);
      waiting.set(g.id, { title: g.title, drive: g.drive });
      const app = sourceApp(g.source);
      toast(how === 'hex' ? t('dsk.removed', { t: g.title }) : how === 'direct' ? t('uninstall.client', { t: g.title, app }) : how === 'setup' ? t('uninstall.setup', { t: g.title }) : how === 'page' && g.source === 'xbox' ? t('uninstall.win', { t: g.title }) : how === 'page' ? t('uninstall.page', { t: g.title, app }) : t('dsk.openedApp', { t: g.title, app }), 5000);
      load();
    } catch (e) { console.error(e); toast(t(state.running[g.id] ? 'dsk.isRunning' : 'uninstall.fail', { t: g.title })); }
  }

  // ---- drawing

  const bar = (parts) => h('span', { class: 'dsk-bar', 'aria-hidden': 'true' }, parts.map(([cls, v]) => h('i', { class: cls, style: `width:${Math.max(v > 0 ? 0.6 : 0, v * 100).toFixed(2)}%` })));

  function driveCard(d, i) {
    const used = d.total - d.free, tight = d.ready && d.free < d.total * 0.1;
    const name = [h('b', null, d.name === '/' ? t('dsk.system') : d.name), d.label && d.label !== d.name ? h('span', null, d.label) : null];
    const el = h('button', { class: 'dsk-drive ringable' + (only === d.id ? ' active' : ''), type: 'button', 'aria-pressed': String(only === d.id), onclick: () => pickDrive(d.id), onpointerenter: () => focus('drives', i, false) },
      h('span', { class: 'dsk-top' }, h('span', { class: 'dsk-name' }, name), h('span', { class: 'dsk-free' + (tight ? ' tight' : '') }, d.ready ? t('dsk.free', { s: fmtSize(d.free) }) : t(d.kind === 'network' ? 'dsk.noAnswer' : 'dsk.offline'))),
      d.ready ? bar([['g', d.games / d.total], ['o', (used - d.games) / d.total]]) : null,
      h('span', { class: 'dsk-sub' }, d.ready
        ? [h('span', { class: 'g' }, t('dsk.games', { s: d.games ? fmtSize(d.games) : '0' })), h('span', { class: 'o' }, t('dsk.other', { s: fmtSize(used - d.games) })), h('span', null, t('dsk.total', { s: fmtSize(d.total) }))]
        : t('set.l.games', { n: d.count, w: plural('u.game', d.count) })));
    return el;
  }

  function pickDrive(id) { only = only === id ? null : id; at.games = 0; render(); gameList.scrollTop = 0; }

  function gameRow(g, i, max) {
    const d = driveOf(g);
    const tile = g.source === 'emulators' ? gameById(g.id) : null;
    const facts = [(tile && tile.system) || originName(g), d && !only ? (d.name === '/' ? t('dsk.system') : d.name) : null].filter(Boolean).join('  ·  ');
    const extra = g.removing ? t('dsk.waiting', { app: sourceApp(g.source) }) : d && !d.ready ? t('dsk.offline') : g.sharedWith ? t('dsk.shared', { t: short(g.sharedWith, 30) }) : g.modsBytes ? t('mods.sizeIn', { s: fmtSize(g.modsBytes) }) : '';
    const el = h('button', { class: 'dsk-game ringable' + (isStale(g) ? ' dsk-old' : ''), type: 'button', 'aria-label': [g.title, sizeText(g), facts, playedText(g), extra].filter(Boolean).join('  ·  '), onclick: () => { focus('games', i, false); gameMenu(g, el); }, onpointerenter: () => focus('games', i, false) },
      h('span', { class: 'dsk-gn' }, gameIcon(gameById(g.id)), g.title),
      h('span', { class: 'dsk-gs' }, sizeText(g) || (g.pending && busy() ? t('dsk.counting') : '—')),
      h('span', { class: 'dsk-gi' }, facts, '  ·  ', h('em', null, playedText(g)), extra ? '  ·  ' + extra : ''),
      bar([['g', g.sizeBytes && max ? g.sizeBytes / max : 0]]));
    return el;
  }

  function renderTools() {
    const m = data ? data.measure : { state: 'idle' };
    tool.textContent = busy() ? t('dsk.stop') : t('dsk.refresh');
    tools.hidden = !data;
    temp.textContent = t('dsk.temp') + (cache ? '  ·  ' + tempSize(cache.storeBytes + cache.artBytes) : '');
    note.textContent = state.refreshing ? t('store.retrying') : m.state === 'running' ? t('dsk.measuring', { d: Math.min(m.done + 1, m.total), n: m.total }) : m.state === 'paused' ? t('dsk.paused') : '';
  }

  function render(animate = false) {
    title.textContent = t('dsk.title');
    renderTools();
    const keepId = shown[at.games] && shown[at.games].id, top = gameList.scrollTop;
    if (!data) {
      empty.show(failed ? { title: t('dsk.fail'), acts: [{ label: t('cat.retry'), run: runTool }] } : { title: t('store.loading'), wait: true });
      els = { tool: [], drives: [], games: [] }; shown = []; zone = 'tool';
      return;
    }
    empty.show(null);
    if (only && !data.drives.some((d) => d.id === only)) only = null;
    const fresh = !els.drives.length && !els.games.length;
    shown = data.games.filter((g) => !only || g.drive === only);
    const max = shown.reduce((m, g) => Math.max(m, g.sizeBytes || 0), 0);
    els.tool = [tool, temp];
    els.drives = data.drives.map(driveCard);
    els.games = shown.map((g, i) => gameRow(g, i, max));
    const od = only && data.drives.find((d) => d.id === only);
    head.textContent = od ? t('dsk.gamesOn', { d: od.name === '/' ? t('dsk.system') : od.name }) : t('dsk.allGames');
    driveList.replaceChildren(...els.drives);
    const small = (data.small || []).filter((s) => !only || s.drive === only), n = small.reduce((a, s) => a + s.count, 0);
    const rest = n ? [h('p', { class: 'stt-none' }, t('emu.small', { n, w: plural('u.game', n), s: fmtSize(small.reduce((a, s) => a + s.bytes, 0)) }))] : [];
    if (els.games.length || n) gameList.replaceChildren(...els.games, ...rest);
    else {
      const e = emptyState(only ? { title: t('dsk.noneHere'), acts: [{ label: t('lib.showAll'), run: () => { only = null; render(); } }] } : { title: t('dsk.none'), hint: t('lib.emptyScanHint'), acts: [{ label: t('lib.rescan'), run: () => refresh() }] });
      els.games = e.btns;
      e.btns[0].addEventListener('pointerenter', () => focus('games', 0, false));
      gameList.replaceChildren(e.el);
    }
    gameList.scrollTop = top;
    const k = keepId ? shown.findIndex((g) => g.id === keepId) : -1;
    if (k >= 0) at.games = k;
    if (again && fresh) { at.games = Math.max(0, shown.findIndex((g) => g.id === again.id)); again = null; }
    if (wantTemp) { wantTemp = false; at.tool = 1; zone = 'tool'; } else if (fresh) zone = els.games.length ? 'games' : els.drives.length ? 'drives' : 'tool';
    paint(fresh && at.games > 0);
    if (animate) enter([driveList, gameList.parentElement], 0);
  }

  function paint(nav) {
    if (!els[zone].length) zone = ['games', 'drives', 'tool'].find((z) => els[z].length) || 'tool';
    for (const z of ['tool', 'drives', 'games']) {
      at[z] = Math.max(0, Math.min(at[z], els[z].length - 1));
      els[z].forEach((e, i) => e.classList.toggle('on', z === zone && i === at[z]));
    }
    if (nav && els[zone][at[zone]]) reveal(els[zone][at[zone]]);
    if (nav && zone === 'games' && at.games === els.games.length - 1) gameList.scrollTop = gameList.scrollHeight;   // the line below the last game
  }
  function focus(z, i, nav = true) { if (!els[z].length) return false; zone = z; at[z] = i; paint(nav); return true; }
  const move = (d) => focus(zone, Math.max(0, Math.min(els[zone].length - 1, at[zone] + d)));

  onStorageChanged((p) => {
    if (!visible() || !data) return;
    data.measure = p;
    renderTools();
    later();
  });
  // coming back from the launcher: some leave files behind, so the backend's watch may not notice; look at the library again
  window.addEventListener('focus', () => { if (visible() && waiting.size) refresh({ silent: true }); });

  subscribe((keys) => {
    if (keys.has('overlay')) {
      const on = visible();
      if (on && root.hidden) {
        root.hidden = false;
        data = null; failed = false; only = null; els = { tool: [], drives: [], games: [] }; at = { tool: 0, drives: 0, games: 0 }; shown = [];
        again = takeOverlayAt();   // back from a game's page
        if (again && again.temp) { wantTemp = true; again = null; }
        if (again) only = again.only;
        render();
        load({ measure: true, animate: true });
        loadCache(); loadComponents();
        requestAnimationFrame(() => root.classList.add('shown'));
      } else if (!on && !root.hidden) {
        root.hidden = true;
        root.classList.remove('shown');
        ticket++;
        api.storageCancel().catch((e) => console.error(e));   // nobody looks at the sizes any more
      }
    } else if (visible() && keys.has('libVer')) later();
    if (visible() && keys.has('refreshing')) renderTools();
  });

  return {
    command(cmd) {
      if (empty.command(cmd)) return true;
      switch (cmd) {
        case 'up':
          if (zone === 'tool') return true;
          if (at[zone] === 0) focus('tool', 0); else move(-1);
          return true;
        case 'down':
          if (zone === 'tool') focus('drives', at.drives) || focus('games', at.games); else move(1);
          return true;
        case 'left': if (zone === 'tool') move(-1); else if (zone === 'games') focus('drives', at.drives); return true;
        case 'right': if (zone === 'tool') move(1); else if (zone !== 'games') focus('games', at.games); return true;
        case 'pageLeft': move(-6); return true;
        case 'pageRight': move(6); return true;
        case 'first': focus(zone, 0); return true;
        case 'last': focus(zone, els[zone].length - 1); return true;
        case 'accept': case 'menu': { const e = els[zone][at[zone]]; if (e && (cmd === 'accept' || zone === 'games' && shown.length)) e.click(); return true; }
        case 'back': case 'settings': leave(); return true;
        default: return true;
      }
    },
  };
}
