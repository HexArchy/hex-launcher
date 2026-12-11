// PS5 "Game Library": text tabs, plain dropdowns, grid of square tiles.
import { h, ico } from '../dom.js';
import { state, set, subscribe, libraryGames, gameById, persistView, tabLaunchers } from '../state.js';
import { play, openLauncher } from '../actions.js';
import { sourceShort, sourceApp } from '../util.js';
import { t } from '../i18n.js';
import { openMenu, gameMenuItems } from '../parts/menu.js';
import { renderGrid, setFocusCell, COLS } from './grid.js';

const SEGMENTS = [['installed', 'lib.installed'], ['all', 'lib.all'], ['favorites', 'lib.favorites']];
const SORTS = ['recent', 'name', 'time', 'size'];
/** "All owned" only exists once there is something besides the installed games (a signed-in store, an import); before that it would be a copy of the first tab. */
const hasAll = () => state.games.some((g) => !g.installed);
const visibleSegments = () => SEGMENTS.filter(([k]) => k !== 'all' || hasAll());
const EMPTY = { installed: 'lib.emptyInstalled', all: 'lib.emptyAll', favorites: 'lib.emptyFav' };

export function mountLibrary(root) {
  const segBtns = SEGMENTS.map(([k, key]) => h('button', { class: 'lseg', type: 'button', dataset: { k },
    onclick: () => { set({ segment: k, libFocusId: null }); persistView(); } }, t(key)));
  const sortV = h('b'), launV = h('b');
  const dropSort = h('button', { class: 'drop', type: 'button', onclick: (e) => openSort(e.currentTarget) }, h('span', null, t('lib.sort')), sortV, ico('chevron'));
  const dropLaun = h('button', { class: 'drop', type: 'button', onclick: (e) => openLaunchers(e.currentTarget) }, h('span', null, t('lib.source')), launV, ico('chevron'));
  const head = h('div', { class: 'lib-head', id: 'lib-head' }, h('nav', { class: 'lsegs' }, segBtns), h('div', { class: 'ldrops' }, dropSort, dropLaun));
  const grid = h('div', { class: 'lib-grid' });
  const empty = h('div', { class: 'lib-empty' });
  const scroll = h('div', { class: 'lib-scroll' }, grid, empty);
  root.append(head, scroll);

  let list = [];

  function openSort(anchor) {
    openMenu(anchor, SORTS.map((k) => ({ label: t('sort.' + k), run: () => { set({ sort: k }); persistView(); } })));
  }
  function openLaunchers(anchor) {
    openMenu(anchor, [{ label: t('lib.allLaunchers'), run: () => { set({ launcher: null }); persistView(); } },
      ...tabLaunchers().map((l) => ({ label: sourceShort(l.source), run: () => { set({ launcher: l.source }); persistView(); } })),
      ...(state.launcher ? [{ label: t('menu.openApp', { app: sourceApp(state.launcher) }), run: () => openLauncher(state.launcher) }] : [])]);
  }

  const idx = () => list.findIndex((g) => g.id === state.libFocusId);

  function rebuild() {
    list = libraryGames();
    renderGrid(grid, list, { showSource: true });
    empty.textContent = list.length ? '' : (state.loading ? '' : t(EMPTY[state.segment]));
    if (list.length && idx() < 0) set({ libFocusId: list[0].id });
    paintFocus(false);
  }
  function paintFocus(scroll) { setFocusCell(grid, state.libFocusId, scroll); }
  function paintHead() {
    if (state.segment === 'all' && !hasAll() && !state.loading) { set({ segment: 'installed', libFocusId: null }); return; }
    segBtns.forEach((b) => { b.hidden = b.dataset.k === 'all' && !hasAll(); });
    segBtns.forEach((b) => b.classList.toggle('active', b.dataset.k === state.segment));
    sortV.textContent = t('sort.' + state.sort);
    launV.textContent = state.launcher ? sourceShort(state.launcher) : t('lib.allLaunchers');
  }

  function focusIndex(i, scroll = true) {
    if (!list.length) return;
    i = Math.max(0, Math.min(list.length - 1, i));
    set({ libFocusId: list[i].id });
    paintFocus(scroll);
  }

  // pointer: hover = focus, double click = play, right click = menu
  grid.addEventListener('pointerover', (e) => {
    const c = e.target.closest('.lcell');
    if (c && c.dataset.id !== state.libFocusId) { set({ libFocusId: c.dataset.id }); paintFocus(false); }
  });
  grid.addEventListener('click', (e) => { const c = e.target.closest('.lcell'); if (c) { set({ libFocusId: c.dataset.id }); paintFocus(false); } });
  grid.addEventListener('dblclick', (e) => { const c = e.target.closest('.lcell'); if (c) play(c.dataset.id); });
  grid.addEventListener('contextmenu', (e) => {
    const c = e.target.closest('.lcell');
    if (!c) return;
    e.preventDefault();
    const g = gameById(c.dataset.id);
    g && openMenu(null, gameMenuItems(g, { page: () => openPage(g.id) }), { at: { x: e.clientX, y: e.clientY } });
  });

  function openPage(id) { set({ pageId: id, pageFrom: 'library', screen: 'page' }); }

  subscribe((keys) => {
    if (keys.has("libVer") || keys.has("segment") || keys.has("sort") || keys.has("launcher")) { paintHead(); rebuild(); }
    if (keys.has("screen") && state.screen === "library") paintFocus(true);
  });
  paintHead(); rebuild();

  return {
    command(cmd) {
      const i = idx();
      switch (cmd) {
        case 'left': focusIndex(i - 1); return true;
        case 'right': focusIndex(i + 1); return true;
        case 'down': focusIndex(i + COLS); return true;
        case 'up': if (i >= COLS) { focusIndex(i - COLS); return true; } return false;
        case 'first': focusIndex(0); return true;
        case 'last': focusIndex(list.length - 1); return true;
        case 'pageLeft': focusIndex(i - COLS * 3); return true;
        case 'pageRight': focusIndex(i + COLS * 3); return true;
        case 'accept': if (list[i]) openPage(list[i].id); return true;
        case 'menu': { const g = list[i]; const c = g && grid.querySelector('.lcell.focus'); if (g && c) openMenu(c, gameMenuItems(g, { page: () => openPage(g.id) })); return true; }
        case 'back': set({ screen: 'home' }); return true;
        default: return false;
      }
    },
    cycleSegment(d) {
      const keys = visibleSegments().map((s) => s[0]);
      const k = keys[(keys.indexOf(state.segment) + d + keys.length) % keys.length];
      set({ segment: k, libFocusId: null }); persistView();
    },
  };
}
