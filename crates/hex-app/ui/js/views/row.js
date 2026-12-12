// The PS5 tile row. The focused tile is parked at the left margin and grows to FOCUS px; the row slides under it (transform only).
import { h, ico } from '../dom.js';
import { SPECIAL_LIB } from '../state.js';
import { fillFace } from '../parts/art.js';
import { t } from '../i18n.js';

export const MARGIN = 230, FOCUS = 240, SMALL_PX = 152, PITCH = 170;
const FIRST_AFTER = MARGIN + FOCUS + 30;           // left edge of the first neighbour
const BEFORE_X = MARGIN - 30 - SMALL_PX;           // left edge of the tile just before the focused one
const SMALL = SMALL_PX / FOCUS;
const BEFORE = 9, AFTER = 28;

export function createRow({ onPick, onActivate, onMenu }) {
  const el = h('div', { class: 'row', role: 'listbox', 'aria-label': t('home.games') });
  el.style.setProperty('--small', SMALL);
  const nodes = new Map();   // index -> tile element
  let entries = [], _focus = 0;

  const tr = (i, f) => {
    // position only: the size (small / focused) is the .in layer's scale in CSS, so the row glides while the focus scale springs
    if (i === f) return `translate3d(calc(var(--u) * ${MARGIN}), 0, 0)`;
    const x = i < f ? BEFORE_X - (f - i - 1) * PITCH : FIRST_AFTER + (i - f - 1) * PITCH;
    return `translate3d(calc(var(--u) * ${x}), 0, 0)`;
  };

  function make(i) {
    const e = entries[i];
    const glass = e.id === SPECIAL_LIB;
    const label = glass ? t('tile.library') : e.game.title;
    const face = h('span', { class: 'face' });
    if (glass) face.append(ico('grid'));
    else fillFace(face, e.game, { square: true });
    return h('button', { class: 'tile' + (glass ? ' glass' : ''), type: 'button', role: 'option', 'aria-label': label, tabindex: '-1', dataset: { i , sq: glass ? '' : (e.game.square || '') } },
      h('span', { class: 'in' }, face, h('span', { class: 'ring' }, h('span', { class: 'ring-in' }, h('i')))));
  }

  /** Replace the entries (after a tab change or a library update). */
  function setEntries(list, f, { keep = false } = {}) {
    entries = list;
    if (!keep) { for (const n of nodes.values()) n.remove(); nodes.clear(); }
    else { for (const [i, n] of [...nodes]) { if (!entries[i] || n.dataset.id !== entries[i].id || (n.dataset.sq || '') !== ((entries[i].game && entries[i].game.square) || '')) { n.remove(); nodes.delete(i); } } }
    layout(f);
  }

  function layout(f) {
    _focus = f;
    const lo = Math.max(0, f - BEFORE), hi = Math.min(entries.length - 1, f + AFTER);
    for (const [i, n] of [...nodes]) if (i < lo || i > hi) { n.remove(); nodes.delete(i); }
    for (let i = lo; i <= hi; i++) {
      let n = nodes.get(i);
      if (!n) {
        n = make(i);
        n.dataset.id = entries[i].id;
        n.style.transform = tr(i, f);
        nodes.set(i, n);
        el.append(n);
      } else n.style.transform = tr(i, f);
      n.classList.toggle('focus', i === f);
      n.setAttribute('aria-selected', i === f ? 'true' : 'false');
      n.style.zIndex = i === f ? 2 : 1;
    }
  }

  const idxOf = (tg) => { const b = tg.closest('.tile'); return b ? +b.dataset.i : -1; };
  el.addEventListener('click', (e) => { const i = idxOf(e.target); if (i >= 0) onPick(i, true); });
  el.addEventListener('dblclick', (e) => { const i = idxOf(e.target); if (i >= 0) onActivate(i); });
  el.addEventListener('contextmenu', (e) => { const i = idxOf(e.target); if (i >= 0) { e.preventDefault(); onMenu(i, e); } });

  return { el, setEntries, layout, count: () => entries.length };
}
