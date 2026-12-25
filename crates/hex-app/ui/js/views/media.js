// The gallery (overlay): the user's own screenshots and clips from all games, newest first, by month, or one album for each game.
// Reached from the menu, and from "My screenshots" of a game (then only that game's files). With `pick` it only chooses the
// background of a game (views/artedit.js). One file: js/media.js.
import { h, ico } from '../dom.js';
import { api, onMediaChanged } from '../ipc.js';
import { state, set, subscribe, gameById, backFromMenu, takeOverlayAt } from '../state.js';
import { toast } from '../parts/toast.js';
import { t, locale, cap } from '../i18n.js';
import { setMediaHints, loadMedia, mediaMenu, onMediaGone, pieceOf, canShow, usable, useBackdrop, madeText, gameTitle } from '../media.js';
import { createMediaGrid } from '../parts/mediagrid.js';
import { createMediaViewer } from '../parts/mediaviewer.js';
import { openMenu } from '../parts/menu.js';
import { emptyPage } from '../parts/empty.js';
const FEW = 24;   // so many of one game or of the favourites need no months: they are seen almost at once
const KEY = 'hex.mediaGroup', NAMES = { month: 'md.byMonth', game: 'md.byGame', fav: 'md.favs' };
const saved = () => { try { return localStorage.getItem(KEY) === 'game' ? 'game' : 'month'; } catch { return 'month'; } };

export function mountMedia(root) {
  const back = h('button', { class: 'st-back ringable', type: 'button', 'aria-label': t('set.back'), onclick: () => (album ? closeAlbum() : leave()) }, ico('back'));
  const title = h('h1', { class: 'st-title' }, t('md.title')), sub = h('p', { class: 'st-sub' });
  const bGroup = h('button', { class: 'cbtn mg-group', type: 'button', tabindex: '-1', hidden: true, onclick: () => groupMenu() });
  const space = h('div', { class: 'mg-space' });
  const scroll = h('div', { class: 'mg-scroll' }, space);
  const viewer = createMediaViewer({ onClose: (it) => afterViewer(it), onEdit: () => { stale = true; }, onHints: () => { if (viewer.isOpen()) paintHints(); }, onAdd: (made, of) => {
    const n = pieceOf(of, made), i = data.items.indexOf(of);
    if (!data.items.some((x) => x.path === n.path)) data.items = [...data.items.slice(0, i), n, ...data.items.slice(i)];
    stale = true;
    return n;
  } });
  root.append(back, title, sub, bGroup, scroll);
  const empty = emptyPage(root, scroll);
  root.append(viewer.el);

  let data = null, failed = false, ticket = 0;
  let group = saved(), only = null, from = null;   // group: 'month', 'game' (albums) or 'fav'; only: opened for this one game
  let album = null;   // the open album: { id ('' = of no known game), title }
  let stale = false;     // the viewer changed something the tiles behind it show
  let direct = null, viewerOnly = false;   // direct: the file to open at once; closing that viewer closes the whole overlay
  let pick = false, busy = false;   // pick: only to choose the background of `only`, or a picture for the function it is; busy: it is being set
  let backTo = null;     // where in Settings a choice was asked for
  let opened = {}, spot = -1;   // how it was opened, and the tile to stand on when it is back from the menu
  let onTop = false;     // the grouping button has the focus, not the tiles
  const grid = createMediaGrid({ scroll, space, caption: (it) => [only || album ? '' : gameTitle(it), madeText(it)].filter(Boolean) });

  const owner = (it) => (it.game && gameById(it.game) ? it.game : '');
  const albums = () => group === 'game' && !only && !album && !pick;
  const mine = () => {
    if (!data) return [];
    if (only) return data.items.filter((i) => i.game === only && (!pick || usable(i)));
    if (pick) return data.items.filter(usable);
    if (album) return data.items.filter((i) => owner(i) === album.id);
    return group === 'fav' ? data.items.filter((i) => i.fav) : data.items;
  };

  async function load(rescan = false) {
    const my = ++ticket;
    failed = false;
    if (!data) render();
    let d = null;
    try { d = await loadMedia(rescan, only); } catch (e) { console.error(e); }
    if (my !== ticket || state.overlay !== 'media') return;
    failed = !d && !data;
    if (d && d.items.length) api.mediaSeen(only).catch((e) => console.warn('seen', e));
    if (rescan && d && !d.scanning) toast(t('toast.upToDate'));
    const same = d && data && d.items.length === data.items.length && d.items.every((x, i) => { const o = data.items[i]; return x.path === o.path && x.game === o.game && x.at === o.at && x.fav === o.fav; });
    if (d) data = same ? { ...d, items: data.items } : d;
    if (direct && data) {
      const items = mine(), i = items.findIndex((x) => x.path === direct);
      direct = null;
      if (i >= 0) { viewerOnly = true; openViewer(items, i); return; }
      root.classList.remove('direct');
    }
    if (viewerOnly) return;
    if (spot >= 0 && data) { const i = spot; spot = -1; render(true); if (i < grid.items.length) grid.setFocus(i); paintHead(); return; }
    if (same) { paintHead(); paintEmpty(); } else render(true);
  }

  /** One tile for each game, the one with the newest file first; the files of no known game come last. */
  function albumTiles() {
    const by = new Map();
    for (const it of mine()) {
      const id = owner(it);
      let a = by.get(id);
      if (!a) by.set(id, a = { album: true, id, path: 'album:' + id, title: id ? gameById(id).title : t('md.other'), n: 0, cover: it });
      a.n++;
      if (canShow(it) && !a.cover.fav && (it.fav || !canShow(a.cover) || (a.cover.clip && !it.clip))) a.cover = it;   // its face: a favourite, else the newest picture
    }
    const other = by.get('');
    if (other) { by.delete(''); by.set('', other); }
    return [...by.values()];
  }

  function groups() {
    if (albums()) return [{ title: '', items: albumTiles() }];
    const list = mine();
    if (list.length && ((pick && only) || (list.length <= FEW && (only || album || pick || group === 'fav')))) return [{ title: '', items: list }];
    const by = new Map();
    const month = new Intl.DateTimeFormat(locale(), { month: 'long', year: 'numeric' });
    for (const it of list) {
      const d = new Date(it.at * 1000);
      const k = d.getFullYear() * 12 + d.getMonth();
      let g = by.get(k);
      if (!g) {
        const name = month.format(d).replace(/\s*г\.$/, '');
        by.set(k, g = { title: cap(name), items: [] });
      }
      g.items.push(it);
    }
    return [...by.values()];
  }

  function paintHead() {
    const g = only && gameById(only), n = mine().length;
    title.textContent = pick ? t('md.pick') : album ? album.title : t('md.title');
    sub.textContent = pick ? (g ? g.title : '') : [g ? g.title : '', n ? t('md.count', { n: n.toLocaleString(locale()) }) : '', data && data.truncated ? t('md.truncated') : '', data && data.scanning && n ? t('md.scanning') : ''].filter(Boolean).join('  ·  ');
    bGroup.hidden = !!only || !!album || !!pick || !n;
    if (bGroup.hidden) onTop = false;
    bGroup.replaceChildren(t(NAMES[group]), ico('chevron', 'down'));
    bGroup.classList.toggle('focus', onTop);
    paintHints();
  }
  /** Nothing to show and nothing to press yet. */
  const waiting = () => !failed && (!data || (data.scanning && !data.items.length));
  function paintHints() {
    const view = bGroup.hidden ? [] : [['filters', 'md.h.view']];
    if (viewer.isOpen()) setMediaHints(viewer.hints());
    else if (grid.items.length && !onTop && !pick) setMediaHints(albums() ? [['accept', 'hint.open'], ...view, ['back', 'hint.back']] : [['accept', 'hint.open'], ['menu', 'hint.actions'], ...(grid.sections() > 1 ? [['tabs', 'hint.month']] : []), ...view, ['back', 'hint.back']]);
    else setMediaHints([...(waiting() ? [] : [['accept', 'hint.select']]), ['back', 'hint.back']]);
  }

  function paintEmpty() {
    if (mine().length) { empty.show(null); return; }
    const say = (title, hint, label, run) => empty.show({ title, hint, acts: [{ label, run }] });
    if (failed) say(t('md.fail'), '', t('cat.retry'), () => load(true));
    else if (waiting()) empty.show({ title: t('md.first'), wait: true });
    else if (pick) say(t(only ? 'md.emptyGame' : 'md.empty'), '', t('hint.back'), leave);
    else if (only) say(t('md.emptyGame'), t('md.emptyHint'), t('md.all'), () => { only = null; data = null; load(); });
    else say(t('md.empty'), t('md.emptyHint'), t('md.rescan'), () => load(true));
  }

  /** Draws the tiles again; `keep` = same place and the same focused file. */
  function render(keep = false) {
    const cur = grid.items[grid.focus];
    stale = false;
    if (group === 'fav' && !only && data && !mine().length) group = saved();   // the last favourite is gone
    if (album && data && !mine().length) album = null;
    paintEmpty();   // first: the grid measures the scroll area
    grid.setGroups(groups(), { keep });
    const i = keep && cur ? grid.items.findIndex((x) => x.path === cur.path) : -1;
    grid.setFocus(i >= 0 ? i : keep ? Math.max(0, grid.focus) : 0, i < 0 && keep && !!cur);
    if (onTop) grid.blur();
    paintHead();
  }

  // ---- viewer
  /** `info`: straight to the page that cuts this clip. */
  function openViewer(items, i, info = null) {
    viewer.open(items, i, info);
    scroll.inert = bGroup.inert = back.inert = true;   // the tiles behind take no focus and no stray scrolling
    paintHints();
  }
  function afterViewer(it) {
    scroll.inert = bGroup.inert = back.inert = false;
    if (viewerOnly) { leave(); return; }
    if (stale) render(true);
    const i = it ? grid.items.findIndex((x) => x.path === it.path) : -1;
    if (i >= 0) grid.setFocus(i);
    paintHead();
  }

  function groupMenu() {
    if (bGroup.hidden) return;
    const pick = (g) => ({ label: t(NAMES[g]), check: group === g, run: () => { group = g; if (g !== 'fav') try { localStorage.setItem(KEY, g); } catch { /* quota */ } onTop = false; render(); } });
    openMenu(bGroup, ['month', 'game', ...(data.items.some((i) => i.fav) ? ['fav'] : [])].map(pick), { align: 'right' });
  }
  function openItem(i) {
    const it = grid.items[i];
    if (pick) { choose(it); return; }
    if (!it.album) { openViewer(grid.items, i); return; }
    album = { id: it.id, title: it.title };
    render();
  }
  async function choose(it) {
    if (busy) return;
    busy = true;
    const done = await (only ? useBackdrop(it, only) : pick(it));
    busy = false;
    if (done && pick && state.overlay === 'media') leave();
  }
  function closeAlbum() {
    const was = 'album:' + album.id;
    album = null;
    render();
    const i = grid.items.findIndex((x) => x.path === was);
    if (i >= 0) grid.setFocus(i);
    paintHead();
  }
  onMediaGone((it) => {
    if (!data) return;
    data.items = data.items.filter((x) => x !== it && x.path !== it.path);
    if (viewer.isOpen()) { stale = true; viewer.removed(it); if (viewer.isOpen()) paintHints(); } else render(true);
  });
  function leave() { set({ overlay: from, ...(backTo ? { overlayAt: backTo } : {}), ...(from === 'settings' ? { settingsPage: 'media' } : {}) }); }

  // ---- mouse: hover = focus (only a pointer that really moved), click = open, right click = menu
  const at = (e) => { const c = e.target.closest('.mcell'); return c ? +c.dataset.i : -1; };
  let px = null, py = 0;
  scroll.addEventListener('pointermove', (e) => {
    if (px === null) { px = e.clientX; py = e.clientY; return; }
    if (Math.abs(e.clientX - px) + Math.abs(e.clientY - py) < 6) return;
    px = e.clientX; py = e.clientY;
    const i = at(e);
    if (i >= 0 && (i !== grid.focus || onTop)) { onTop = false; grid.setFocus(i, false); paintHead(); }
  });
  scroll.addEventListener('pointerleave', () => { px = null; });
  scroll.addEventListener('click', (e) => { const i = at(e); if (i >= 0) { grid.setFocus(i, false); openItem(i); } });
  scroll.addEventListener('contextmenu', (e) => { e.preventDefault(); const i = at(e); if (i >= 0) { grid.setFocus(i, false); itemMenu(i, { x: e.clientX, y: e.clientY }); } });
  function itemMenu(i, where) {
    const it = grid.items[i], cell = grid.cell(i);
    if (pick || it.album || !cell) return;
    mediaMenu(cell, it, { at: where, onfav: () => render(true), trim: (info) => openViewer(grid.items, i, info), still: () => !viewer.isOpen() && grid.items[grid.focus] === it });
  }

  let timer = 0;
  onMediaChanged(() => { if (state.overlay !== 'media' || timer) return; timer = setTimeout(() => { timer = 0; if (state.overlay === 'media') load(); }, 200); });

  subscribe((keys) => {
    if (keys.has('overlay')) {
      const on = state.overlay === 'media';
      root.hidden = !on;
      if (on) {
        const was = backFromMenu(), o = opened = state.mediaOpen || (was && takeOverlayAt().opened) || {};
        state.mediaOpen = null; spot = was ? was.i : -1;
        only = o.game || null; from = o.from || null; direct = o.path || null; pick = (only || typeof o.pick === 'function') && o.pick; backTo = o.back || null;
        onTop = viewerOnly = stale = false; data = null; album = was ? was.album : null; group = was ? was.group : saved();
        root.classList.toggle('direct', !!direct);   // only the viewer: no gallery flashes behind it
        load();
        requestAnimationFrame(() => root.classList.add('shown'));
      } else {
        root.classList.remove('shown');
        ticket++;
        viewerOnly = false; from = null;
        if (viewer.isOpen()) viewer.close();
        data = null;
        grid.setGroups([]);
      }
    } else if (state.overlay === 'media' && keys.has('libVer') && data && !viewer.isOpen()) render(true);
  });
  window.addEventListener('focus', () => { if (state.overlay === 'media' && data && !viewer.isOpen()) grid.refill(); });   // stills put off while a game ran

  function vertical(i, d, times = 1) {
    for (let to; times-- > 0 && (to = grid.vertical(i, d)) >= 0;) i = to;
    return i;
  }
  return {
    here: () => !viewer.isOpen() && { opened, album, group, i: grid.focus },
    command(cmd) {
      if (viewer.isOpen()) { viewer.command(cmd); if (viewer.isOpen()) paintHints(); return true; }
      if (cmd === 'back') { if (album) closeAlbum(); else leave(); return true; }
      const n = grid.items.length, i = grid.focus;
      if (!n) { empty.command(cmd); return true; }
      if (cmd === 'filters') { groupMenu(); return true; }
      if (onTop) {
        if (cmd === 'accept') groupMenu();
        else if (cmd === 'down') { onTop = false; grid.setFocus(i); }
        paintHead();
        return true;
      }
      switch (cmd) {
        case 'left': grid.setFocus(i - 1); break;
        case 'right': grid.setFocus(i + 1); break;
        case 'down': grid.setFocus(vertical(i, 1)); break;
        case 'up': { const to = vertical(i, -1); if (to !== i) grid.setFocus(to); else if (!bGroup.hidden) { onTop = true; grid.blur(); scroll.scrollTop = 0; } break; }
        case 'first': grid.setFocus(0); break;
        case 'last': grid.setFocus(n - 1); break;
        case 'pageLeft': grid.setFocus(vertical(i, -1, 4)); break;
        case 'pageRight': grid.setFocus(vertical(i, 1, 4)); break;
        case 'prevTab': case 'nextTab': { const to = grid.section(i, cmd === 'nextTab' ? 1 : -1); if (to !== i) grid.setFocus(to, 'top'); break; }
        case 'accept': openItem(i); return true;
        case 'menu': itemMenu(i); return true;
        default: return true;
      }
      paintHead();
      return true;
    },
    /** Number of tiles in the DOM (check of the virtualisation). */
    rendered: () => grid.rendered(),
  };
}
