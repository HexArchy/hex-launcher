// PS5 "Game Library": text tabs, plain dropdowns, grid of square tiles (virtualised: only the rows in view are in the DOM).
import { h, ico } from '../dom.js';
import { flyToPage } from '../parts/fly.js';
import { state, set, subscribe, libraryGames, gameById, persistView, hiddenCount, filterNeedsData, smartById, isChild, cmpTitles, titlesLang, backToOverlay } from '../state.js';
import { hiddenWaiting, openHidden, childHasNone } from '../family.js';
import { play, refresh } from '../actions.js';
import { emptyState } from '../parts/empty.js';
import { noGames } from '../parts/nogames.js';
import { t } from '../i18n.js';
import { beside } from '../sections.js';
import { letterOf, jump, SIGNS, IDEOGRAPHS } from '../letters.js';
import { sortTitle } from '../titlekey.js';
import { say } from '../parts/a11y.js';
import { openMenu, gameMenuItems } from '../parts/menu.js';
import { COLS, repeated } from './grid.js';
import { createVGrid } from './vgrid.js';
import { addGameFlow } from '../custom.js';
import { openLibraryFilters, resetLibraryFilters, libraryFiltersActive, filterSummary, filterCount, openedCollection } from '../libfilter.js';
import { loadGenres } from '../libdata.js';
import { selecting, canSelect, startSelect, stopSelect, toggleSelect, addToSelection, setSelection, selectMenu, countText } from '../select.js';
import { undoLast, canUndo } from '../undo.js';
import { saveSmart, smartMenu, collectionsMenu } from '../smart.js';

const SEGMENTS = [['installed', 'lib.installed'], ['all', 'lib.all'], ['favorites', 'lib.favorites'], ['hidden', 'lib.hidden']];
/** "All owned" only exists once there is something besides the installed games (a signed-in store, an import); before that it would be a copy of the first tab. */
const hasAll = () => state.games.some((g) => !g.installed);
/** "Скрытые" only exists while there are hidden games. */
const segOn = (k) => (k === 'all' ? hasAll() : k === 'hidden' ? hiddenCount() > 0 || hiddenWaiting() : true);
const places = {};   // section -> the game one was on
/** Opens a tab, where one was in it; the hidden games may ask for the PIN first. */
async function openSegment(k) {
  try { if (k === 'hidden' && !(await openHidden())) return; } catch (e) { console.error(e); return; }
  if (k === state.segment) return;
  places[state.segment] = state.libFocusId;
  set({ segment: k, libFocusId: places[k] || null }); persistView();
}
const visibleSegments = () => SEGMENTS.filter(([k]) => segOn(k));

export function mountLibrary(root) {
  const segBtns = SEGMENTS.map(([k, key]) => h('button', { class: 'lseg', type: 'button', dataset: { k },
    onclick: () => openSegment(k) }, t(key)));
  // the same pill controls as the store catalogue toolbar: Фильтры (the order too), the active-filters chip with ×
  const dropFilt = h('button', { class: 'cbtn', type: 'button', onclick: () => openLibraryFilters() }, t('cat.filters'));
  const chipT = h('span', { class: 'cchip-t' });
  const dropReset = h('button', { class: 'cbtn ghost cchip', type: 'button', 'aria-label': t('lib.reset'), title: t('lib.reset'), onclick: () => resetAll() }, chipT, h('b', null, '×'));
  const dropMore = h('button', { class: 'cbtn cbtn-more', type: 'button', 'aria-label': t('hint.actions'), title: t('hint.actions'), onclick: (e) => openMore(e.currentTarget) }, ico('dots'));
  const normal = [h('nav', { class: 'lsegs', 'aria-label': t('lib.title') }, segBtns), h('div', { class: 'ldrops' }, dropFilt, dropReset, dropMore)];
  // while several games are being chosen the header shows only that: how many, what to do with them, the way out
  const selN = h('div', { class: 'lsel-n', role: 'status' });
  const selAct = h('button', { class: 'cbtn', type: 'button', onclick: (e) => selectMenu(e.currentTarget) }, t('hint.actions'), ico('chevron', 'down'));
  const selAll = h('button', { class: 'cbtn ghost', type: 'button', onclick: () => markAll() });
  const selDone = h('button', { class: 'cbtn ghost', type: 'button', onclick: () => stopSelect() }, t('hint.cancel'));   // the ticks go, nothing was done with them
  const picking = [selN, h('div', { class: 'ldrops' }, selAct, selAll, selDone)];
  const head = h('div', { class: 'lib-head', id: 'lib-head' }, normal, picking);
  const grid = h('div', { class: 'lib-grid', role: 'listbox', 'aria-label': t('lib.title') });
  const empty = h('div', { class: 'empty-page lib-empty', hidden: true });
  const scroll = h('div', { class: 'lib-scroll' }, grid);
  const back = h('button', { class: 'st-back ringable', type: 'button', tabindex: '-1', 'aria-label': t('set.back'), onclick: () => goBack() }, ico('back'));
  const plate = h('div', { class: 'lib-letter', 'aria-hidden': 'true' });
  root.append(back, head, scroll, empty, plate);

  const vg = createVGrid({ scroll, grid, showSource: true, focusId: () => state.libFocusId, decorate: drawMark });
  let list = [];
  let emptyBtns = [], emptyAt = 0;
  let lastIdx = 0;   // where the focus was, for when its game disappears
  let marked = null;   // the game drawn with the focus: another one in the state was asked for from elsewhere

  /** The check mark of a tile; it exists only while games are being chosen. */
  function drawMark(el, g) {
    const on = selecting() && canSelect(g);
    let m = el.querySelector('.lsel');
    if (on && !m) { m = h('span', { class: 'lsel', 'aria-hidden': 'true' }, ico('check')); el.querySelector('.lface').append(m); } else if (!on && m) m.remove();
    el.classList.toggle('sel', on && state.sel.has(g.id));
    if (on) el.setAttribute('aria-checked', String(state.sel.has(g.id))); else el.removeAttribute('aria-checked');
  }
  const choosable = () => list.filter(canSelect);
  let anchorId = null;   // where Shift + click counts from
  function mark(id) { anchorId = id; toggleSelect(id); }
  function markAll() { const all = choosable(); setSelection(state.sel && state.sel.size === all.length ? [] : all.map((g) => g.id)); }
  function markRange(id) {
    const a = list.findIndex((g) => g.id === anchorId), b = list.findIndex((g) => g.id === id);
    if (a < 0) { mark(id); return; }
    addToSelection(list.slice(Math.min(a, b), Math.max(a, b) + 1));
  }
  function paintSelect() {
    const on = selecting(), n = on ? state.sel.size : 0;
    root.classList.toggle('chosen', n > 0);
    normal.forEach((e, i) => { e.hidden = on || (!i && nothing()); });
    picking.forEach((e) => { e.hidden = !on; });
    if (on) {
      selN.textContent = n ? t('sel.n', { n: countText(n) }) : t('sel.pick');
      selAll.textContent = t(n && n === choosable().length ? 'sel.clear' : 'sel.all');
    }
    fitChip();
    vg.redecorate();
  }

  function resetAll() { resetLibraryFilters(); persistView(); }

  /** One step: out of choosing, out of the opened collection, then Home. */
  function goBack() { if (selecting()) stopSelect(); else if (openedCollection()) resetAll(); else if (!backToOverlay()) set({ screen: 'home' }); }

  // the "…" of the library: things that are not about the list itself
  function openMore(anchor) {
    const s = smartById(state.libFilter.smart), own = filterCount();
    openMenu(anchor, [
      ...(canUndo() ? [{ label: t('a11y.undo'), run: () => undoLast(true) }] : []),
      ...(list.some(canSelect) ? [{ label: t('sel.start'), run: () => startSelect() }] : []),
      ...(state.collections.length || state.smart.length ? [{ label: t('sc.all'), run: () => collectionsMenu() }] : []),
      ...(own ? [{ label: t('sc.save'), run: () => saveSmart() }] : s ? [{ label: t('sc.edit', { c: s.name }), run: () => smartMenu(s) }] : []),
      ...(isChild() ? [] : [{ label: t('cg.add'), run: () => addGameFlow() }, { label: t('fs.menu'), run: () => import('./folderscan.js').then((m) => m.openFolderScan()) }]), { label: t('set.lib.now'), run: () => refresh() }], { title: t('hint.actions') });
  }

  let idxAt = 0;   // asked several times per step: usually the same place as before
  const idx = () => { const id = state.libFocusId; if (!list[idxAt] || list[idxAt].id !== id) idxAt = list.findIndex((g) => g.id === id); return idxAt; };

  /** What an empty list says and what to do about it. */
  function whyEmpty() {
    if (childHasNone() || !state.games.length) return noGames();
    if (libraryFiltersActive()) return { text: t('lib.emptyFiltered'), hint: t('lib.emptyFilteredHint'), act: { label: t('lib.reset'), run: resetAll } };
    if (state.segment === 'hidden') return { text: t('lib.emptyHidden'), hint: t('lib.emptyHiddenHint'), act: { label: t('lib.showAll'), run: () => { set({ segment: hasAll() ? 'all' : 'installed' }); persistView(); } } };
    if (state.segment === 'favorites') return { text: t('lib.emptyFav'), hint: t('lib.emptyFavHint'), act: { label: t('lib.showAll'), run: () => { set({ segment: hasAll() ? 'all' : 'installed' }); persistView(); } } };
    if (state.segment === 'installed' && hasAll()) return { text: t('lib.emptyInstalled'), hint: t('lib.emptyInstalledHint'), act: { label: t('lib.showAll'), run: () => { set({ segment: 'all' }); persistView(); } } };
    return { text: t(state.segment === 'installed' ? 'lib.emptyInstalled' : 'lib.emptyAll'), hint: t('lib.emptyScanHint'), act: { label: t('set.lib.now'), run: () => refresh() } };
  }

  function drawEmpty() {
    if (list.length || state.loading) { empty.hidden = true; emptyBtns = []; empty.textContent = ''; return; }
    const e = whyEmpty();
    const acts = e.acts || [e.act];
    if (acts.length !== emptyBtns.length) emptyAt = 0;
    const say = emptyState({ title: e.title || e.text, hint: e.hint, acts });
    emptyBtns = say.btns;
    empty.replaceChildren(say.el);
    moveEmpty(0);
    empty.hidden = false;
  }
  function moveEmpty(d) {
    emptyAt = Math.max(0, Math.min(emptyBtns.length - 1, emptyAt + d));
    emptyBtns.forEach((b, i) => b.classList.toggle('is-focus', i === emptyAt));
  }

  function rebuild(top) {
    const near = state.input !== 'mouse' && !!state.libFocusId && vg.has(state.libFocusId);
    list = libraryGames();
    vg.setList(list, { top, marked: repeated(list) });
    drawEmpty();
    // only what is on the screen can be chosen: nothing unseen is changed
    if (state.sel && state.sel.size) { const ids = new Set(list.map((g) => g.id)), kept = [...state.sel].filter((id) => ids.has(id)); if (kept.length < state.sel.size) setSelection(kept); }
    // the focused game left the list (hidden, removed): its place goes to the next one; a new list (no id) starts at the top
    if (list.length && idx() < 0) set({ libFocusId: list[state.libFocusId && !top ? Math.min(lastIdx, list.length - 1) : 0].id });
    if (near && state.screen === 'library') vg.reveal(idx());   // games came in before it: the marked tile stays in view
    lastIdx = Math.max(0, idx());
    vg.paintFocus(marked = state.libFocusId);
  }
  function paintFocus(scrollTo) {
    if (scrollTo) vg.reveal(idx());
    lastIdx = Math.max(0, idx());
    vg.paintFocus(marked = state.libFocusId);
  }
  function paintHead() {
    if ((!segOn(state.segment) || (state.segment === 'hidden' && hiddenWaiting())) && !state.loading) { set({ segment: 'installed', libFocusId: null }); return; }
    segBtns.forEach((b) => { b.hidden = !segOn(b.dataset.k); });
    segBtns.forEach((b) => { const on = b.dataset.k === state.segment; b.classList.toggle('active', on); b.setAttribute('aria-current', String(on)); });
    const h1 = document.querySelector('#topbar .heading');
    if (h1) h1.textContent = openedCollection() || t('lib.title');   // an open collection names the screen; Back leaves it
    dropReset.hidden = !filterCount();
    normal[0].hidden = selecting() || nothing();
    dropFilt.hidden = nothing();
    fitChip();
  }
  /** Not a single game: there is nothing to sort into tabs or to filter. */
  const nothing = () => !state.games.length && !state.loading;
  const cut = () => chipT.scrollWidth > chipT.clientWidth + 1 || normal[1].scrollWidth > normal[1].clientWidth + 1;
  /** The chip names as many whole filters as fit into the line; when not even one does, only how many there are. */
  function fitChip() {
    if (dropReset.hidden || normal[1].hidden) return;
    dropReset.setAttribute('aria-description', filterSummary(99));
    for (let most = 3; most; most--) { chipT.textContent = filterSummary(most); if (!cut()) return; }
    chipT.textContent = String(filterCount());
  }

  function focusIndex(i, scrollTo = true) {
    if (!list.length) return;
    i = Math.max(0, Math.min(list.length - 1, i));
    set({ libFocusId: list[i].id });
    paintFocus(scrollTo);
  }

  // The order by name goes from letter to letter where the others go three rows; the letter shows itself for a moment.
  let away = 0, spoken = 0;
  const letterAt = (i) => letterOf(sortTitle(list[i].title), cmpTitles, titlesLang());
  function page(i, d) {
    if (state.sort !== 'name') { focusIndex(i + d * COLS * 3); return; }
    const to = jump(list.length, Math.max(0, i), d, (k) => letterAt(k).key), { show } = letterAt(to);
    set({ libFocusId: list[to].id });
    vg.reveal(to, true);
    paintFocus(false);
    plate.textContent = show;
    plate.classList.add('on');
    clearTimeout(away); clearTimeout(spoken);
    away = setTimeout(() => plate.classList.remove('on'), 700);
    spoken = setTimeout(() => say(show === SIGNS ? t('lib.signs') : show === IDEOGRAPHS ? t('lib.ideographs') : show), 250);   // a held key passes many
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
    if (e.shiftKey && selecting()) { markRange(c.dataset.id); return; }
    if (selecting() || e.ctrlKey || e.metaKey) { mark(c.dataset.id); return; }
    const g = gameById(c.dataset.id);
    if (g) { if (g.addon) play(g.id); else openPage(g.id); }
  });
  grid.addEventListener('contextmenu', (e) => {
    const c = e.target.closest('.lcell');
    if (!c) return;
    e.preventDefault();
    const g = gameById(c.dataset.id);
    if (!g) return;
    const at = { x: e.clientX, y: e.clientY };
    if (selecting()) { if (canSelect(g) && !state.sel.has(g.id)) mark(g.id); selectMenu(null, { at }); return; }
    openMenu(null, menuOf(g), { at });
  });

  // the page is what a click or A opens, so the menu offers choosing several instead
  const menuOf = (g) => gameMenuItems(g, { select: () => { startSelect(g.id); anchorId = g.id; } });

  // the tile's cover flies to the page's logo (parts/fly.js)
  function openPage(id) { flyToPage(grid.querySelector(`.lcell[data-id="${CSS.escape(id)}"]`), () => set({ pageId: id, pageFrom: 'library', screen: 'page' })); }

  // The mark does not stay behind when the list is scrolled by itself: an arrow, Enter or a new window size would act on a tile out of sight, and lose the place.
  let resting = 0;
  scroll.addEventListener('scroll', () => { clearTimeout(resting); resting = setTimeout(markSeen, 140); }, { passive: true });
  function markSeen() {
    const i = idx(), near = state.screen === 'library' ? vg.seen(i) : i;
    if (near === i) return;
    const under = state.input === 'mouse' ? list.findIndex((g) => g.id === grid.querySelector('.lcell:hover')?.dataset.id) : -1;
    set({ libFocusId: list[under >= 0 ? under : near].id });
    paintFocus(false);
  }

  let warmed = false;
  // Off screen the list is not rebuilt: a scan or a settings write only marks it stale, and it is rebuilt on the way in (or by `prepare`).
  let stale = false, staleTop = false;
  function catchUp() { if (stale) { const top = staleTop; stale = staleTop = false; rebuild(top); } }
  subscribe((keys) => {
    const asked = keys.has('libFocusId') && state.libFocusId !== marked && state.screen === 'library';
    const view = keys.has('segment') || keys.has('sort') || keys.has('launcher') || keys.has('libFilter');
    if (keys.has('libVer') || view || ((keys.has('genres') || keys.has('hours') || keys.has('goodFor')) && filterNeedsData())) {
      paintHead(); stale = true; staleTop ||= view;
      if (state.screen === 'library') { catchUp(); if (keys.has('segment')) vg.reveal(idx()); }
    }
    else if (keys.has('loading') || keys.has('family') || keys.has('collections') || keys.has('smart') || keys.has('genres')) paintHead();
    if (asked && idx() >= 0) paintFocus(true);
    if (keys.has('accounts') && !state.games.length && state.screen === 'library') drawEmpty();
    if (keys.has('sel')) paintSelect();
    if (keys.has('screen') && state.screen !== 'library') stopSelect();
    if (keys.has('screen') && state.screen === 'library') {
      catchUp();
      if (list.length && idx() < 0) rebuild(true);   // opened anew by the search, with a list that was ready
      paintFocus(true);
      if (!warmed) { warmed = true; loadGenres({ warm: true }); }
    }
  });
  paintHead(); paintSelect();
  new ResizeObserver(fitChip).observe(normal[0]);   // the tabs grow with the text size and the window
  if (state.screen === 'library') rebuild(false); else stale = true;

  return {
    /** Draws the hidden list while the app is idle, so that the first opening finds it ready. */
    prepare: catchUp,
    command(cmd) {
      const i = idx();
      if (cmd === 'undo') { undoLast(); return true; }
      if (selecting()) {
        if (cmd === 'accept' || cmd === 'mark') { if (list[i]) mark(list[i].id); return true; }
        if (cmd === 'menu') { selectMenu(grid.querySelector('.lcell.focus') || selAct); return true; }
        if (cmd === 'back') { stopSelect(); return true; }
      }
      if (!list.length) {
        if (cmd === 'accept' && emptyBtns.length) { emptyBtns[emptyAt].click(); return true; }
        if ((cmd === 'left' || cmd === 'right') && emptyBtns.length > 1) { moveEmpty(cmd === 'left' ? -1 : 1); return true; }
        if (cmd === 'filters') { if (!nothing()) openLibraryFilters(); return true; }
        if (cmd === 'menu') { openMore(dropMore); return true; }
        if (cmd === 'back') { goBack(); return true; }
        return false;
      }
      switch (cmd) {
        case 'left': focusIndex(i - 1); return true;
        case 'right': focusIndex(i + 1); return true;
        case 'down': focusIndex(i + COLS); return true;
        case 'up': if (i >= COLS) { focusIndex(i - COLS); return true; } return false;
        case 'first': focusIndex(0); return true;
        case 'last': focusIndex(list.length - 1); return true;
        case 'pageLeft': page(i, -1); return true;
        case 'pageRight': page(i, 1); return true;
        case 'mark': if (list[i] && canSelect(list[i])) { startSelect(); mark(list[i].id); } return true;
        case 'markAll': if (!selecting()) startSelect(); markAll(); return true;
        case 'accept': if (list[i]) { if (list[i].addon) play(list[i].id); else openPage(list[i].id); } return true;
        case 'filters': openLibraryFilters(); return true;
        case 'menu': { const g = list[i]; const c = g && grid.querySelector('.lcell.focus'); if (g && c) openMenu(c, menuOf(g)); return true; }
        case 'back': goBack(); return true;
        default: return false;
      }
    },
    /** LB / RB. While games are being chosen the sections are not shown. */
    cycle(d) {
      const k = selecting() || nothing() ? null : beside(visibleSegments().map((s) => s[0]), state.segment, d);
      if (k) openSegment(k);
      return !!k;
    },
    /** Number of tiles in the DOM (design-time check of the virtualisation). */
    rendered: () => vg.rendered(),
  };
}
