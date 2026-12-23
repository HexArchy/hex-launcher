// The gallery (overlay): the user's own screenshots and clips from all games, newest first, by month or by game.
// Reached from Settings, and from "My screenshots" of a game (then only that game's files). One file: js/media.js.
import { h, ico } from '../dom.js';
import { onMediaChanged } from '../ipc.js';
import { state, set, subscribe, gameById } from '../state.js';
import { toast } from '../parts/toast.js';
import { t, locale } from '../i18n.js';
import { setMediaHints, loadMedia, mediaMenu, whenText, gameTitle } from '../media.js';
import { createMediaGrid } from '../parts/mediagrid.js';
import { createMediaViewer } from '../parts/mediaviewer.js';
import { openMenu } from '../parts/menu.js';

const KEY = 'hex.mediaGroup';
const saved = () => { try { return localStorage.getItem(KEY) === 'game' ? 'game' : 'month'; } catch { return 'month'; } };

export function mountMedia(root) {
  const back = h('button', { class: 'st-back ringable', type: 'button', 'aria-label': t('set.back'), onclick: () => leave() }, ico('back'));
  const title = h('h1', { class: 'st-title' }, t('md.title')), sub = h('p', { class: 'mg-sub' });
  const bGroup = h('button', { class: 'cbtn mg-group', type: 'button', tabindex: '-1', hidden: true, onclick: () => groupMenu() });
  const space = h('div', { class: 'mg-space' });
  const scroll = h('div', { class: 'mg-scroll' }, space);
  const empty = h('div', { class: 'lib-empty mg-empty', hidden: true });
  const viewer = createMediaViewer({ onClose: (it) => afterViewer(it) });
  root.append(back, title, sub, bGroup, scroll, empty, viewer.el);

  let data = null, failed = false, ticket = 0;
  let group = saved(), only = null, from = null;
  let direct = null, viewerOnly = false;   // direct: the file to open at once; closing that viewer closes the whole overlay
  let onTop = false;     // the grouping button has the focus, not the tiles
  let emptyRun = null;
  const grid = createMediaGrid({ scroll, space, caption: (it) => [only || group === 'game' ? '' : gameTitle(it), whenText(it.at)].filter(Boolean).join('  ·  ') });

  const mine = () => (!data ? [] : only ? data.items.filter((i) => i.game === only) : data.items);

  async function load(rescan = false) {
    const my = ++ticket;
    failed = false;
    if (!data) render();
    let d = null;
    try { d = await loadMedia(rescan); } catch (e) { console.error(e); }
    if (my !== ticket || state.overlay !== 'media') return;
    failed = !d && !data;
    if (rescan && d && !d.scanning) toast(t('toast.upToDate'));
    const same = d && data && d.items.length === data.items.length && d.items.every((x, i) => { const o = data.items[i]; return x.path === o.path && x.game === o.game && x.at === o.at; });
    if (d) data = same ? { ...d, items: data.items } : d;
    if (direct && data) {
      const items = mine(), i = items.findIndex((x) => x.path === direct);
      direct = null;
      if (i >= 0) { viewerOnly = true; openViewer(items, i); return; }
      root.classList.remove('direct');
    }
    if (viewerOnly) return;
    if (same) { paintHead(); paintEmpty(); } else render(true);
  }

  function groups() {
    const by = new Map();
    const month = new Intl.DateTimeFormat(locale(), { month: 'long', year: 'numeric' });
    for (const it of mine()) {
      const d = new Date(it.at * 1000);
      const k = group === 'game' && !only ? (it.game && gameById(it.game) ? it.game : '') : d.getFullYear() * 12 + d.getMonth();
      let g = by.get(k);
      if (!g) {
        let name = t('md.other');
        if (typeof k === 'number') { name = month.format(d).replace(/\s*г\.$/, ''); name = name[0].toUpperCase() + name.slice(1); } else if (k) name = gameById(k).title;
        by.set(k, g = { title: name, items: [] });
      }
      g.items.push(it);
    }
    const other = by.get('');
    if (other) { by.delete(''); by.set('', other); }   // files of no known game come last
    return [...by.values()];
  }

  function paintHead() {
    const g = only && gameById(only), n = mine().length;
    sub.textContent = [g && g.title, n ? t('md.count', { n: n.toLocaleString(locale()) }) : '', data && data.truncated ? t('md.truncated') : '', data && data.scanning && n ? t('md.scanning') : ''].filter(Boolean).join('  ·  ');
    bGroup.hidden = !!only || !n;
    if (bGroup.hidden) onTop = false;
    bGroup.replaceChildren(t(group === 'game' ? 'md.byGame' : 'md.byMonth'), ico('chevron', 'down'));
    bGroup.classList.toggle('focus', onTop);
    paintHints();
  }
  function paintHints() {
    if (viewer.isOpen()) setMediaHints([['move', 'hint.flip'], ['accept', viewer.isClip() ? 'hint.playPause' : 'hint.zoom'], ['menu', 'hint.menu'], ['back', 'hint.back']]);
    else if (grid.items.length && !onTop) setMediaHints([['accept', 'hint.open'], ['menu', 'hint.actions'], ['tabs', 'hint.group'], ['back', 'hint.back']]);
    else setMediaHints([['accept', 'hint.select'], ['back', 'hint.back']]);
  }

  function paintEmpty() {
    const none = !mine().length;
    empty.hidden = !none;
    scroll.hidden = none;
    emptyRun = null;
    if (!none) return;
    const say = (text, hint, act, run) => {
      emptyRun = run || null;
      empty.replaceChildren(h('b', null, text), hint ? h('span', null, hint) : '', act ? h('button', { class: 'play sempty-btn ringable is-focus', type: 'button', tabindex: '-1', onclick: run }, act) : '');
    };
    if (failed) say(t('md.fail'), '', t('cat.retry'), () => load(true));
    else if (!data || (data.scanning && !data.items.length)) say(t('md.first'));
    else if (only) say(t('md.emptyGame'), '', t('md.all'), () => { only = null; render(); });
    else say(t('md.empty'), t('md.emptyHint'), t('md.rescan'), () => load(true));
  }

  /** Draws the tiles again; `keep` = same place and the same focused file. */
  function render(keep = false) {
    const cur = grid.items[grid.focus];
    paintEmpty();   // first: the grid measures the scroll area
    grid.setGroups(groups(), { keep });
    const i = keep && cur ? grid.items.findIndex((x) => x.path === cur.path) : -1;
    grid.setFocus(i >= 0 ? i : keep ? Math.max(0, grid.focus) : 0, i < 0 && keep && !!cur);
    if (onTop) grid.blur();
    paintHead();
  }

  // ---- viewer
  function openViewer(items, i) {
    viewer.open(items, i);
    scroll.inert = bGroup.inert = back.inert = true;   // the tiles behind take no focus and no stray scrolling
    paintHints();
  }
  function afterViewer(it) {
    scroll.inert = bGroup.inert = back.inert = false;
    if (viewerOnly) { leave(); return; }
    const i = it ? grid.items.findIndex((x) => x.path === it.path) : -1;
    if (i >= 0) grid.setFocus(i);
    paintHead();
  }

  function groupMenu() {
    if (bGroup.hidden) return;
    const pick = (g) => ({ label: t(g === 'game' ? 'md.byGame' : 'md.byMonth'), check: group === g, run: () => { group = g; try { localStorage.setItem(KEY, g); } catch { /* quota */ } onTop = false; render(); } });
    openMenu(bGroup, [pick('month'), pick('game')], { align: 'right' });
  }
  function leave() { set({ overlay: from, ...(from === 'settings' ? { settingsPage: 'media' } : {}) }); }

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
  scroll.addEventListener('click', (e) => { const i = at(e); if (i >= 0) { grid.setFocus(i, false); openViewer(grid.items, i); } });
  scroll.addEventListener('contextmenu', (e) => { e.preventDefault(); const i = at(e); if (i >= 0) { grid.setFocus(i, false); itemMenu(i, { x: e.clientX, y: e.clientY }); } });
  const itemMenu = (i, where) => mediaMenu(grid.cell(i), grid.items[i], { at: where, open: () => openViewer(grid.items, i) });

  let timer = 0;
  onMediaChanged(() => { if (state.overlay !== 'media' || timer) return; timer = setTimeout(() => { timer = 0; if (state.overlay === 'media') load(); }, 200); });

  subscribe((keys) => {
    if (keys.has('overlay')) {
      const on = state.overlay === 'media';
      root.hidden = !on;
      if (on) {
        const o = state.mediaOpen || {};
        state.mediaOpen = null;
        only = o.game || null; from = o.from || null; direct = o.path || null;
        onTop = viewerOnly = false; data = null;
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
    command(cmd) {
      if (viewer.isOpen()) { viewer.command(cmd); if (viewer.isOpen()) paintHints(); return true; }
      if (cmd === 'back') { leave(); return true; }
      if (cmd === 'settings') { set({ overlay: 'settings' }); return true; }
      const n = grid.items.length, i = grid.focus;
      if (!n) { if (cmd === 'accept' && emptyRun) emptyRun(); return true; }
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
        case 'prevTab': grid.setFocus(grid.section(i, -1)); break;
        case 'nextTab': grid.setFocus(grid.section(i, 1)); break;
        case 'accept': openViewer(grid.items, i); return true;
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
