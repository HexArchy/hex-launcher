// "Место на дисках": what fills each drive and which games can go. Reached from Settings and from the library's "…" menu.
// Hex deletes nothing: a removal is confirmed here for one game and handed to that game's launcher (src/storage.rs).
import { h, ico, enter, softTop } from '../dom.js';
import { api, onStorageChanged } from '../ipc.js';
import { state, set, subscribe, gameById, pageFromOverlay, takeOverlayAt } from '../state.js';
import { t, cap, plural, midSentence } from '../i18n.js';
import { fmtSize, fmtLast, neverKnown, originName, sourceApp } from '../util.js';
import { gameIcon } from '../parts/art.js';
import { openMenu } from '../parts/menu.js';
import { emptyPage, emptyState } from '../parts/empty.js';
import { keeper, same } from '../parts/kept.js';
import { askUninstall } from '../parts/uninstallask.js';
import { toast } from '../parts/toast.js';
import { refresh, openLauncher, hasLauncherApp, loadComponents, removeComponent } from '../actions.js';
import { canMove, moveMenu, moveOf, allDownloads, describe, openDownloads } from '../downloads.js';
import { reveal } from '../nav.js';

let from = null, back = null;     // the screen Back returns to, and its row
let want = null, preset = null;   // the drive asked for by name, then its id: the list began with it
/** The row of the temporary files. */
export const openTemp = () => { from = back = want = preset = null; set({ overlay: 'storage', overlayAt: { temp: true } }); };
/** `id`: the game to stand on. `drive`: the name of the drive whose games are shown. `at`: the row of `origin` to return to. */
export const openStorage = (origin = null, id = null, { drive = null, at = null } = {}) => {
  // Downloads was opened from here: it goes back to where this screen came from, or the two would lead to each other for ever
  if (origin === 'downloads' && state.downloadsFrom?.overlay === 'storage') { origin = from; at = back; }
  from = origin; back = at; want = drive; preset = null;
  set({ overlay: 'storage', overlayAt: id ? { id, only: null } : null });
};

const DAY = 86400, GB = 1024 ** 3;
const STALE_AFTER = 180 * DAY, STALE_FROM = 10 * GB;
const isStale = (g) => (g.sizeBytes || 0) >= STALE_FROM && !neverKnown(g) && (g.lastPlayed ? Date.now() / 1000 - g.lastPlayed > STALE_AFTER : g.playtimeSecs < 60);
const playedText = (g) => (neverKnown(g) ? t('dsk.noDate') : g.lastPlayed ? t('dsk.played', { w: midSentence(fmtLast(g)) }) : fmtLast(g));
const sizeText = (g) => (g.sizeBytes == null ? '' : (g.partial ? '> ' : '') + fmtSize(g.sizeBytes));
const isTight = (d) => d.ready && d.free < d.total * 0.1;
const short = (s, n = 40) => (s.length > n ? s.slice(0, n) + '…' : s);

export function mountStorage(root) {
  const backBtn = h('button', { class: 'st-back ringable', type: 'button', 'aria-label': t('set.back'), onclick: () => goBack() }, ico('back'));
  const title = h('h1', { class: 'st-title' }, t('dsk.title'));
  // the last row under the drives: what Hex itself keeps and can fetch again
  const temp = h('button', { class: 'dsk-drive dsk-temp ringable', type: 'button', 'aria-haspopup': 'menu', onclick: () => tempMenu(), onpointerenter: () => focus('drives', els.drives.length - 1, false) });
  const driveList = h('div', { class: 'dsk-drives', 'data-own-scroll': '' });
  const head = h('h2', { class: 'dsk-h' });
  const gameList = h('div', { class: 'dsk-games', 'data-own-scroll': '' });
  const body = h('div', { class: 'dsk-body' }, driveList, h('div', { class: 'dsk-right' }, head, gameList));
  root.append(backBtn, title, body);
  softTop(driveList); softTop(gameList);
  const empty = emptyPage(root, body);

  const kept = keeper();
  let old = false;                        // what is shown is the answer of the last visit
  let data = null, failed = false, ticket = 0, timer = 0;
  let again = null;                       // { id, only }: where the user was before a game's page
  let only = null;                        // drive id: the list shows its games
  let zone = 'games', at = { drives: 0, games: 0 };
  let cache = null;                       // how much the temporary files of Hex take
  let wantTemp = false;                   // the search asked for them
  let els = { drives: [], games: [] };
  let driveKeys = [];                     // the ids behind els.drives
  let shown = [];                         // games of the list, as drawn
  const waiting = new Map();              // id -> { title, drive } handed to a launcher from this screen

  const leave = () => set(from === 'settings' ? { overlay: 'settings', settingsPage: 'storage' } : { overlay: from, overlayAt: back });
  /** A drive chosen here is a step of its own: Back shows all games again first. */
  function goBack() {
    if (!data || !only || only === preset) { leave(); return; }
    only = null; render(); paint(true);
  }
  const visible = () => state.overlay === 'storage';
  const driveOf = (g) => (data && data.drives.find((d) => d.id === g.drive)) || null;
  const busy = () => !!data && data.measure.state !== 'idle';

  /** What of an answer is on the screen: the free space moves by a few bytes all the time, its text does not. */
  const drawn = (o) => ({ ...o, measure: null, drives: o.drives.map((d) => ({ ...d, free: [fmtSize(d.free), isTight(d)] })) });
  async function load({ measure = false, animate = false } = {}) {
    const my = ++ticket, asked = kept.mark();
    let next = null;
    try { next = await api.storageOverview(); } catch (e) { console.error(e); }
    if (my !== ticket || !visible()) return;
    failed = !next && !data;
    const had = old, was = data;
    if (next) { data = next; old = false; kept.put(asked, next); noticeRemoved(); takeWanted(); }
    // the lists of the last visit stand already: only what differs is drawn, without an entrance
    if (!had || !next || !same(drawn(next), drawn(was)) || busy()) render(animate && !had);
    if (next && measure && next.games.some((g) => g.pending)) api.storageMeasure(false).catch((e) => console.error(e));
  }
  /** The drive asked for by name; one that is not known yet is looked for again in the fresh answer. */
  function takeWanted() { const d = want && data.drives.find((x) => x.name === want); if (d) only = preset = d.id; if (d || !old) want = null; }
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

  const retry = () => { failed = false; render(); load({ measure: true, animate: true }); };

  // ---- the temporary files of Hex: pages of the store and covers, fetched again when they are needed
  const tempSize = (b) => (b > 0 ? fmtSize(b) : t('set.d.empty'));
  const loadCache = async () => { try { cache = await api.cacheInfo(); } catch (e) { console.error(e); cache = null; } if (visible()) renderTemp(); };
  /** The neural network for the pictures, once nobody uses it any more. */
  const network = () => { const c = state.components.realesrgan; return c && c.state === 'ready' && !state.settings.aiUpscale ? c : null; };
  function tempMenu() {
    const row = (kind, name, key) => ({ label: t(name) + (cache ? '  ·  ' + tempSize(cache[key]) : ''), run: async () => {
      try { cache = await api.clearCache(kind); toast(t('set.d.cleared')); } catch (e) { console.error(e); toast(t('toast.saveFail')); }
      renderTemp();
    } });
    openMenu(temp, [{ label: t('ask.cancel'), run: () => {} }, row('store', 'set.d.cStore', 'storeBytes'), row('art', 'set.d.cArt', 'artBytes'),
      ...(network() ? [{ label: t('set.p.net') + (network().sizeBytes ? '  ·  ' + fmtSize(network().sizeBytes) : ''), run: async () => { await removeComponent('realesrgan'); toast(t(network() ? 'toast.saveFail' : 'set.d.cleared')); } }] : [])], { title: t('set.d.clear'), note: t('set.d.clearHint') });
  }

  // ---- one game

  function gameMenu(g, el) {
    const tile = gameById(g.id), going = moveOf(g.id), here = { id: g.id, only }, list = [];
    // what is under way is not offered again: there is the way to it instead
    if (going) list.push({ label: t('dl.show'), run: () => openDownloads(going.id, here) });
    else if (g.removing) { if (tile && hasLauncherApp(tile)) list.push({ label: t('dl.a.openClient', { app: sourceApp(g.source) }), run: () => openLauncher(g.source) }); }
    else if (tile && canMove(tile)) list.push({ label: t('dl.move'), run: () => moveMenu(g.id, el.isConnected ? el : root, showDrive) });
    if (tile) list.push({ label: t('menu.page'), run: () => pageFromOverlay(tile.id, here) });
    if (g.remove !== 'none' && !going && !g.removing) list.push({ label: t('uninstall.do'), run: () => confirmRemove(g, el) });
    if (!list.length) { toast(t('dsk.offlineHint', { t: g.title })); return; }
    openMenu(el, list, { title: short(g.title) + (g.sizeBytes == null ? '' : '  ·  ' + sizeText(g)), align: 'right' });
  }

  function confirmRemove(g, el) {
    const d = driveOf(g), how = { hex: 'hex', setup: 'setup', direct: 'client' }[g.remove] || (g.source === 'xbox' ? 'windows' : 'page');
    askUninstall(g.id, { anchor: el.isConnected ? el : root, how, align: 'right', run: () => remove(g),
      disk: { title: g.title, source: g.source, drive: d && d.name !== '/' ? d.name : '', bytes: g.sizeBytes == null ? null : g.sizeBytes - (g.modsBytes || 0), shared: g.sharedWith } });
  }

  async function remove(g) {
    if (g.remove === 'hex') toast(t('dsk.removing', { t: g.title }), 15000);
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

  /** The sign of a row that opens a menu. */
  const choice = () => h('span', { class: 'dsk-go', 'aria-hidden': 'true' }, ico('chevron'));

  function driveCard(d, i) {
    const used = d.total - d.free, tight = isTight(d), other = used - d.games;
    // what is not a game has its number once every game here is measured: until then it would shrink with each of them
    const rest = data.games.some((g) => g.drive === d.id && g.pending) ? h('span', null, t('dsk.total', { s: fmtSize(d.total) })) : h('span', { class: 'o' }, t('dsk.other', { s: other > 0 ? fmtSize(other) : '0' }));
    const name = [h('b', null, d.name === '/' ? t('dsk.system') : d.name), d.label && d.label !== d.name ? h('span', null, d.label) : null];
    const el = h('button', { class: 'dsk-drive ringable' + (only === d.id ? ' active' : ''), type: 'button', 'aria-pressed': String(only === d.id), onclick: () => pickDrive(d.id), onpointerenter: () => focus('drives', i, false) },
      h('span', { class: 'dsk-top' }, h('span', { class: 'dsk-name' }, name), h('span', { class: 'dsk-free' + (tight ? ' tight' : '') }, d.ready ? t('dsk.free', { s: fmtSize(d.free) }) : t(d.kind === 'network' ? 'dsk.noAnswer' : 'dsk.offline'))),
      d.ready ? bar([['g', d.games / d.total], ['o', other / d.total]]) : null,
      h('span', { class: 'dsk-sub' }, d.ready
        ? [h('span', { class: 'g' }, t('dsk.games', { s: d.games ? fmtSize(d.games) : '0' })), rest]
        : t('set.l.games', { n: d.count, w: plural('u.game', d.count) })));
    return el;
  }

  /** The drive a game does not fit on: what is on it. */
  const showDrive = (name) => { const d = data && data.drives.find((x) => x.name === name); if (d && only !== d.id) pickDrive(d.id); focus('games', 0); };
  function pickDrive(id) { only = only === id ? null : id; at.games = 0; render(); gameList.scrollTop = 0; }

  /** The second line: where the game is and when it was played, or only what is happening to it. */
  function factsOf(g) {
    const d = driveOf(g), going = moveOf(g.id);
    if (going) return [describe(going)];
    if (g.removing) return [cap(t('dsk.waiting', { app: sourceApp(g.source) }))];
    const tile = g.source === 'emulators' ? gameById(g.id) : null;
    const facts = [(tile && tile.system) || originName(g), d && !only ? (d.name === '/' ? t('dsk.system') : d.name) : null].filter(Boolean).join('  ·  ');
    const extra = d && !d.ready ? t('dsk.offline') : g.sharedWith ? t('dsk.shared', { t: short(g.sharedWith, 30) }) : g.modsBytes ? t('mods.sizeIn', { s: fmtSize(g.modsBytes) }) : '';
    return [facts, playedText(g), extra].filter(Boolean);
  }
  const lineOf = (g) => { const f = factsOf(g), date = playedText(g); return f.flatMap((x, i) => [i ? '  ·  ' : '', x === date ? h('em', null, x) : x]); };
  const nameOf = (g) => [g.title, sizeText(g), ...factsOf(g)].filter(Boolean).join('  ·  ');
  function gameRow(g, i) {
    return h('button', { class: 'dsk-game ringable' + (isStale(g) ? ' dsk-old' : ''), type: 'button', 'aria-label': nameOf(g), onclick: (e) => { focus('games', i, false); gameMenu(g, e.currentTarget); }, onpointerenter: () => focus('games', i, false) },
      gameIcon(gameById(g.id), g.id), h('span', { class: 'dsk-gn' }, g.title),
      h('span', { class: 'dsk-gs' }, sizeText(g) || (g.pending && busy() ? t('dsk.counting') : '—')),
      h('span', { class: 'dsk-gi' }, lineOf(g)), choice());
  }
  /** A move goes on: only the lines of the games it is about change. */
  let moving = '';
  function renderMoves() {
    const now = allDownloads().active.filter((d) => d.kind === 'move').map((d) => d.id + describe(d)).join('|');
    if (now === moving) return;
    moving = now;
    shown.forEach((g, i) => { const el = els.games[i], line = el && el.querySelector('.dsk-gi'); if (line) { line.replaceChildren(...lineOf(g)); el.setAttribute('aria-label', nameOf(g)); } });
  }

  const renderTemp = () => temp.replaceChildren(h('span', { class: 'dsk-top' }, h('span', { class: 'dsk-name' }, h('span', null, t('dsk.temp'))), h('span', { class: 'dsk-free' }, cache ? tempSize(cache.storeBytes + cache.artBytes) : ''), choice()));

  function render(animate = false) {
    title.textContent = t('dsk.title');
    const drive = zone === 'drives' ? driveKeys[at.drives] : null;
    const keepId = shown[at.games] && shown[at.games].id, top = gameList.scrollTop;
    if (!data) {
      empty.show(failed ? { title: t('dsk.fail'), acts: [{ label: t('cat.retry'), run: retry }] } : { title: t('store.loading'), wait: true });
      els = { drives: [], games: [] }; shown = []; zone = 'games';
      return;
    }
    empty.show(null);
    if (only && !data.drives.some((d) => d.id === only)) only = null;
    const fresh = !els.drives.length && !els.games.length;
    shown = data.games.filter((g) => !only || g.drive === only);
    renderTemp();
    els.drives = [...data.drives.map(driveCard), temp];
    driveKeys = [...data.drives.map((d) => d.id), '#temp'];
    if (drive && !fresh && driveKeys.includes(drive)) at.drives = driveKeys.indexOf(drive);
    els.games = shown.map(gameRow);
    const od = only && data.drives.find((d) => d.id === only);
    head.textContent = od ? t('dsk.gamesOn', { d: od.name === '/' ? t('dsk.system') : od.name }) : t('dsk.allGames');
    driveList.replaceChildren(...els.drives);
    const small = (data.small || []).filter((s) => !only || s.drive === only), n = small.reduce((a, s) => a + s.count, 0);
    const rest = n ? [h('p', { class: 'stt-none' }, t('emu.small', { n, w: plural('u.game', n), s: fmtSize(small.reduce((a, s) => a + s.bytes, 0)) }))] : [];
    head.hidden = !els.games.length && !n;   // the empty list says it itself
    if (els.games.length || n) gameList.replaceChildren(...els.games, ...rest);
    else {
      const e = emptyState(only ? { title: t('dsk.noneHere'), acts: [{ label: t('lib.showAll'), run: () => { only = null; render(); } }] } : { title: t('dsk.none'), hint: t('lib.emptyScanHint'), acts: [{ label: t('set.lib.now'), run: () => refresh() }] });
      els.games = e.btns;
      e.btns[0].addEventListener('pointerenter', () => focus('games', 0, false));
      gameList.replaceChildren(e.el);
    }
    gameList.scrollTop = top;
    const k = keepId ? shown.findIndex((g) => g.id === keepId) : -1;
    if (k >= 0) at.games = k;
    const spot = again ? shown.findIndex((g) => g.id === again.id) : -1;
    if (again) { at.games = Math.max(0, spot); if (spot >= 0 || !old) again = null; }
    if (fresh) zone = wantTemp || !els.games.length ? 'drives' : 'games';
    if (fresh && wantTemp) { wantTemp = false; at.drives = els.drives.length - 1; }
    paint((fresh || spot >= 0) && (at.games > 0 || zone === 'drives'));
    if (animate) enter([driveList, gameList.parentElement], 0);
  }

  function paint(nav) {
    if (!els[zone].length) zone = els.games.length ? 'games' : 'drives';
    for (const z of ['drives', 'games']) {
      at[z] = Math.max(0, Math.min(at[z], els[z].length - 1));
      els[z].forEach((e, i) => e.classList.toggle('on', z === zone && i === at[z]));
    }
    if (nav && els[zone][at[zone]]) reveal(els[zone][at[zone]]);
    if (nav && zone === 'games' && at.games === els.games.length - 1) gameList.scrollTop = gameList.scrollHeight;   // the line below the last game
  }
  function focus(z, i, nav = true) { if (!els[z].length) return false; again = null; zone = z; at[z] = i; paint(nav); return true; }
  const move = (d) => focus(zone, Math.max(0, Math.min(els[zone].length - 1, at[zone] + d)));

  onStorageChanged((p) => {
    if (!visible() || !data) return;
    data.measure = p;
    later();
  });
  // coming back from the launcher: some leave files behind, so the backend's watch may not notice; look at the library again
  window.addEventListener('focus', () => { if (visible() && waiting.size) refresh({ silent: true }); });

  subscribe((keys) => {
    if (keys.has('overlay')) {
      const on = visible();
      if (on && root.hidden) {
        root.hidden = false;
        data = kept.take(); old = !!data; if (old) data = { ...data, measure: { ...data.measure, state: 'idle' } };
        failed = false; only = null; els = { drives: [], games: [] }; at = { drives: 0, games: 0 }; shown = [];
        again = takeOverlayAt();   // back from a game's page
        if (again && again.temp) { wantTemp = true; again = null; }
        if (again) only = again.only;
        if (old) takeWanted();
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
    if (visible() && data && keys.has('downloads')) renderMoves();
  });

  return {
    here: () => ({ id: (shown[at.games] || {}).id, only }),
    command(cmd) {
      if (empty.command(cmd)) return true;
      switch (cmd) {
        case 'up': move(-1); return true;
        case 'down': move(1); return true;
        case 'left': focus('drives', at.drives); return true;
        case 'right': focus('games', at.games); return true;
        case 'pageLeft': move(-6); return true;
        case 'pageRight': move(6); return true;
        case 'first': focus(zone, 0); return true;
        case 'last': focus(zone, els[zone].length - 1); return true;
        case 'accept': case 'menu': { const e = els[zone][at[zone]]; if (e && (cmd === 'accept' || zone === 'games' && shown.length)) e.click(); return true; }
        case 'back': goBack(); return true;
        default: return true;
      }
    },
  };
}
