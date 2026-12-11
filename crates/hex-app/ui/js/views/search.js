// Search: full-screen dimmed overlay, big input line, results as square tiles.
import { h, ico } from '../dom.js';
import { state, set, subscribe, searchGames, gameById } from '../state.js';
import { play } from '../actions.js';
import { t } from '../i18n.js';
import { renderGrid, setFocusCell, COLS } from './grid.js';

export function mountSearch(root) {
  const input = h('input', { class: 's-input', type: 'text', placeholder: t('search.placeholder'), autocomplete: 'off', spellcheck: 'false', 'aria-label': t('search.placeholder') });
  const bar = h('div', { class: 's-bar' }, ico('search'), input);
  const grid = h('div', { class: 'lib-grid' });
  const note = h('div', { class: 'lib-empty' });
  const scroll = h('div', { class: 'lib-scroll s-scroll' }, grid, note);
  root.append(bar, scroll);

  let list = [], fi = -1;   // fi = -1: input has the focus

  function paint(scrollIt) { setFocusCell(grid, fi >= 0 && list[fi] ? list[fi].id : null, scrollIt); }
  function run() {
    const q = input.value;
    list = searchGames(q);
    renderGrid(grid, list);
    note.textContent = !q.trim() ? '' : list.length ? '' : t('search.none');
    fi = -1; paint(false);
  }
  function focusResult(i) {
    if (!list.length) return;
    fi = Math.max(0, Math.min(list.length - 1, i));
    input.blur();
    paint(true);
  }
  function focusInput() { fi = -1; paint(false); input.focus(); }
  function openGame(id) { set({ overlay: null, pageId: id, pageFrom: state.screen === 'page' ? 'home' : state.screen, screen: 'page' }); }

  input.addEventListener('input', run);
  input.addEventListener('keydown', (e) => {
    if (e.key === 'ArrowDown' || e.key === 'Enter') { e.preventDefault(); focusResult(0); }
    else if (e.key === 'Escape') { e.preventDefault(); set({ overlay: null }); }
    e.stopPropagation();
  });
  grid.addEventListener('pointerover', (e) => { const c = e.target.closest('.lcell'); if (c) { fi = list.findIndex((g) => g.id === c.dataset.id); paint(false); } });
  grid.addEventListener('click', (e) => { const c = e.target.closest('.lcell'); if (c) openGame(c.dataset.id); });
  grid.addEventListener('dblclick', (e) => { const c = e.target.closest('.lcell'); if (c) { set({ overlay: null }); play(c.dataset.id); } });

  subscribe((keys) => {
    if (!keys.has('overlay')) return;
    const on = state.overlay === 'search';
    root.hidden = !on;
    if (on) { requestAnimationFrame(() => root.classList.add('shown')); if (!input.value) run(); input.focus(); }
    else { root.classList.remove('shown'); input.value = ''; input.blur(); list = []; renderGrid(grid, []); }
  });

  return {
    /** Open with an initial character (typing anywhere). */
    open(text = '') { set({ overlay: 'search' }); if (text) { input.value = text; run(); } },
    command(cmd) {
      if (document.activeElement === input && cmd !== 'back') return false;
      switch (cmd) {
        case 'left': focusResult(fi - 1); return true;
        case 'right': focusResult(fi + 1); return true;
        case 'down': focusResult(fi + COLS); return true;
        case 'up': if (fi >= COLS) focusResult(fi - COLS); else focusInput(); return true;
        case 'accept': if (list[fi]) openGame(list[fi].id); return true;
        case 'back': set({ overlay: null }); return true;
        default: return true;
      }
    },
  };
}
