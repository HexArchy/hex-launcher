// PS5 "Game Library": text tabs, plain dropdowns, grid of square tiles (virtualised: only the rows in view are in the DOM).
import { h, ico } from '../dom.js';
import { flyToPage } from '../parts/fly.js';
import { state, set, subscribe, libraryGames, gameById, persistView, hiddenCount, filterNeedsData, smartById } from '../state.js';
import { play, refresh } from '../actions.js';
import { t } from '../i18n.js';
import { openMenu, gameMenuItems } from '../parts/menu.js';
import { COLS } from './grid.js';
import { createVGrid } from './vgrid.js';
import { addGameFlow } from '../custom.js';
import { openLibraryFilters, resetLibraryFilters, libraryFiltersActive, filterSummary, filterCount, loadGenres } from '../libfilter.js';
import { saveSmart, smartMenu, collectionsMenu } from '../smart.js';

const SEGMENTS = [['installed', 'lib.installed'], ['all', 'lib.all'], ['favorites', 'lib.favorites'], ['hidden', 'lib.hidden']];
const SORTS = ['recent', 'name', 'time', 'size'];
/** "All owned" only exists once there is something besides the installed games (a signed-in store, an import); before that it would be a copy of the first tab. */
const hasAll = () => state.games.some((g) => !g.installed);
/** "Скрытые" only exists while there are hidden games. */
const segOn = (k) => (k === 'all' ? hasAll() : k === 'hidden' ? hiddenCount() > 0 : true);
const visibleSegments = () => SEGMENTS.filter(([k]) => segOn(k));

export function mountLibrary(root) {
  const segBtns = SEGMENTS.map(([k, key]) => h('button', { class: 'lseg', type: 'button', dataset: { k },
    onclick: () => { set({ segment: k, libFocusId: null }); persistView(); } }, t(key)));
  // the same pill controls as the store catalogue toolbar: Фильтры (count), the active-filters chip with ×, Сортировка
  const filtN = h('i', { class: 'cbtn-n' });
  const dropFilt = h('button', { class: 'cbtn', type: 'button', onclick: () => openLibraryFilters() }, t('cat.filters'), filtN);
  const chipT = h('span', { class: 'cchip-t' });
  const dropReset = h('button', { class: 'cbtn ghost cchip', type: 'button', 'aria-label': t('lib.reset'), title: t('lib.reset'), onclick: () => resetAll() }, chipT, h('b', null, '×'));
  const sortLbl = h('span');
  const dropSort = h('button', { class: 'cbtn', type: 'button', onclick: (e) => openSort(e.currentTarget) }, sortLbl, ico('chevron', 'down'));
  const dropMore = h('button', { class: 'cbtn cbtn-more', type: 'button', 'aria-label': t('lib.more'), title: t('lib.more'), onclick: (e) => openMore(e.currentTarget) }, ico('dots'));
  const head = h('div', { class: 'lib-head', id: 'lib-head' }, h('nav', { class: 'lsegs' }, segBtns), h('div', { class: 'ldrops' }, dropFilt, dropReset, dropSort, dropMore));
  const grid = h('div', { class: 'lib-grid' });
  const empty = h('div', { class: 'lib-empty', hidden: true });
  const scroll = h('div', { class: 'lib-scroll' }, grid, empty);
  root.append(head, scroll);

  const vg = createVGrid({ scroll, grid, showSource: true, focusId: () => state.libFocusId });
  let list = [];
  let emptyAct = null;

  function resetAll() { resetLibraryFilters(); persistView(); }

  function openSort(anchor) {
    openMenu(anchor, SORTS.map((k) => ({ label: t('sort.' + k), run: () => { set({ sort: k }); persistView(); } })));
  }

  // the "…" of the library: things that are not about the list itself
  function openMore(anchor) {
    const s = smartById(state.libFilter.smart), own = filterCount() - (s ? 1 : 0);
    openMenu(anchor, [
      ...(state.collections.length || state.smart.length ? [{ label: t('sc.all'), run: () => collectionsMenu() }] : []),
      ...(own ? [{ label: t('sc.save'), run: () => saveSmart() }] : s ? [{ label: t('sc.edit', { c: s.name }), run: () => smartMenu(s) }] : []),
      { label: t('cg.add'), run: () => addGameFlow() }, { label: t('lib.rescan'), run: () => refresh() }], { title: t('lib.more') });
  }

  const idx = () => list.findIndex((g) => g.id === state.libFocusId);

  /** What an empty list says and the one thing to do about it. */
  function emptyState() {
    if (libraryFiltersActive()) return { text: t('lib.emptyFiltered'), hint: t('lib.emptyFilteredHint'), act: { label: t('lib.reset'), run: resetAll } };
    if (state.segment === 'hidden') return { text: t('lib.emptyHidden'), hint: t('lib.emptyHiddenHint'), act: { label: t('lib.showAll'), run: () => { set({ segment: hasAll() ? 'all' : 'installed' }); persistView(); } } };
    if (state.segment === 'favorites') return { text: t('lib.emptyFav'), hint: t('lib.emptyFavHint'), act: { label: t('lib.showAll'), run: () => { set({ segment: hasAll() ? 'all' : 'installed' }); persistView(); } } };
    if (state.segment === 'installed' && hasAll()) return { text: t('lib.emptyInstalled'), hint: t('lib.emptyInstalledHint'), act: { label: t('lib.showAll'), run: () => { set({ segment: 'all' }); persistView(); } } };
    return { text: t(state.segment === 'installed' ? 'lib.emptyInstalled' : 'lib.emptyAll'), hint: t('lib.emptyScanHint'), act: { label: t('lib.rescan'), run: () => refresh() } };
  }

  function drawEmpty() {
    if (list.length || state.loading) { empty.hidden = true; emptyAct = null; empty.textContent = ''; return; }
    const e = emptyState();
    emptyAct = e.act;
    const b = h('button', { class: 'play sempty-btn ringable is-focus', type: 'button', tabindex: '-1', onclick: () => e.act.run() }, e.act.label);
    empty.replaceChildren(h('b', null, e.text), h('span', null, e.hint), b);
    empty.hidden = false;
  }

  function rebuild(top) {
    list = libraryGames();
    vg.setList(list, { top });
    drawEmpty();
    if (list.length && idx() < 0) set({ libFocusId: list[0].id });
    vg.paintFocus(state.libFocusId);
  }
  function paintFocus(scrollTo) {
    if (scrollTo) vg.reveal(idx());
    vg.paintFocus(state.libFocusId);
  }
  function paintHead() {
    if (!segOn(state.segment) && !state.loading) { set({ segment: 'installed', libFocusId: null }); return; }
    segBtns.forEach((b) => { b.hidden = !segOn(b.dataset.k); });
    segBtns.forEach((b) => b.classList.toggle('active', b.dataset.k === state.segment));
    sortLbl.textContent = t('sort.' + state.sort);   // never the "Сортировка:" prefix here: the pill keeps one width whether or not a filter chip is shown
    const f = state.libFilter, open = f.smart ? (smartById(f.smart) || {}).name : f.collection;
    const h1 = document.querySelector('#topbar .heading');
    if (h1) h1.textContent = open || t('lib.title');   // an open collection names the screen: the chip is too narrow for it
    const sum = filterSummary(), n = filterCount();
    chipT.textContent = sum;
    filtN.textContent = String(n);
    filtN.hidden = !n;
    dropReset.hidden = !n;
  }

  function focusIndex(i, scrollTo = true) {
    if (!list.length) return;
    i = Math.max(0, Math.min(list.length - 1, i));
    set({ libFocusId: list[i].id });
    paintFocus(scrollTo);
  }

  // pointer: hover = focus, click = open (the game page; an addon's tile starts it), right click = menu
  // only a pointer that really moved takes the focus: tiles appearing or scrolling under a resting cursor must not (the library used to open on whatever lay under it)
  let px = null, py = 0;
  grid.addEventListener('pointermove', (e) => {
    if (px === null) { px = e.clientX; py = e.clientY; return; }
    if (Math.abs(e.clientX - px) + Math.abs(e.clientY - py) < 6) return;
    px = e.clientX; py = e.clientY;
    const c = e.target.closest('.lcell');
    if (c && c.dataset.id !== state.libFocusId) { set({ libFocusId: c.dataset.id }); paintFocus(false); }
  });
  grid.addEventListener('pointerleave', () => { px = null; });
  grid.addEventListener('click', (e) => {
    const c = e.target.closest('.lcell');
    if (!c) return;
    set({ libFocusId: c.dataset.id }); paintFocus(false);
    const g = gameById(c.dataset.id);
    if (g) { if (g.addon) play(g.id); else openPage(g.id); }
  });
  grid.addEventListener('contextmenu', (e) => {
    const c = e.target.closest('.lcell');
    if (!c) return;
    e.preventDefault();
    const g = gameById(c.dataset.id);
    g && openMenu(null, gameMenuItems(g, { page: () => openPage(g.id) }), { at: { x: e.clientX, y: e.clientY } });
  });

  // the tile's cover flies to the page's logo (parts/fly.js)
  function openPage(id) { flyToPage(grid.querySelector(`.lcell[data-id="${CSS.escape(id)}"]`), () => set({ pageId: id, pageFrom: 'library', screen: 'page' })); }

  let warmed = false;
  subscribe((keys) => {
    const view = keys.has('segment') || keys.has('sort') || keys.has('launcher') || keys.has('libFilter');
    if (keys.has('libVer') || view || ((keys.has('genres') || keys.has('hours')) && filterNeedsData())) { paintHead(); rebuild(view); }
    else if (keys.has('collections') || keys.has('smart') || keys.has('genres')) paintHead();
    if (keys.has('screen') && state.screen === 'library') {
      paintFocus(true);
      if (!warmed) { warmed = true; loadGenres({ warm: true }); }
    }
  });
  paintHead(); rebuild(false);

  return {
    command(cmd) {
      const i = idx();
      if (!list.length) {
        if (cmd === 'accept' && emptyAct) { emptyAct.run(); return true; }
        if (cmd === 'filters') { openLibraryFilters(); return true; }
        if (cmd === 'back') { set({ screen: 'home' }); return true; }
        return false;
      }
      switch (cmd) {
        case 'left': focusIndex(i - 1); return true;
        case 'right': focusIndex(i + 1); return true;
        case 'down': focusIndex(i + COLS); return true;
        case 'up': if (i >= COLS) { focusIndex(i - COLS); return true; } return false;
        case 'first': focusIndex(0); return true;
        case 'last': focusIndex(list.length - 1); return true;
        case 'pageLeft': focusIndex(i - COLS * 3); return true;
        case 'pageRight': focusIndex(i + COLS * 3); return true;
        case 'accept': if (list[i]) { if (list[i].addon) play(list[i].id); else openPage(list[i].id); } return true;
        case 'filters': openLibraryFilters(); return true;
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
    /** Number of tiles in the DOM (design-time check of the virtualisation). */
    rendered: () => vg.rendered(),
  };
}
