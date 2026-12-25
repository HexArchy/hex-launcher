// Virtualised tile grid for the Library: only the rows in (and just around) the viewport exist in the DOM, however long the list is.
// Tiles are keyed by game id and reused while they stay in range, so scrolling and focus moves create at most a row of nodes.
import { cellFor, COLS, trimEditionCut, placed, quickTo, markCell } from './grid.js';
import { unitPx, textScale } from '../scale.js';

/** Pitch of one tile row in design units: the cell (425 + 75 for its two title lines, which follow the text size) - 2 * 12 (negative margins), see css/library.css. */
export const tileRowU = () => 401 + 75 * textScale();
const PAD_U = 34;      // .lib-scroll top padding
const HINTS_U = 112;   // --hints-h, the strip of the hint bar
const BUFFER = 2;      // extra rows above and below the viewport

// Everything a tile shows must be in the signature: add status / favourite here if tiles ever show them, or reused tiles go stale.
const sig = (g) => [g.title, g.installed, g.away, g.cover || g.square, g.source].join('|');

/** `offset`: px from the start of the scroll content to the grid, when something sits above it (Search); the Library's is its padding. */
export function createVGrid({ scroll, grid, showSource = true, focusId = () => null, offset = null, decorate = null }) {
  let list = [];
  let marked = null;           // ids that show the launcher mark although the grid does not (same title twice)
  let nodes = new Map();       // id -> { el, sig }
  let cols = COLS;             // tiles in a row; a window of another shape has another number
  let lo = -1, hi = -1, raf = 0, own = false;   // own: the scroll event on its way comes from reveal, which has drawn already
  const rowPx = () => tileRowU() * unitPx();
  const padPx = () => (offset ? offset() : PAD_U * unitPx());

  /** `top`, `height`: the scroll position and the height of the view when the caller knows them; asking again after a change makes the browser lay everything out at once. */
  function render(force = false, top = scroll.scrollTop, height = scroll.clientHeight) {
    const rp = rowPx(), pad = padPx();
    const total = Math.ceil(list.length / cols);
    // the list may have become shorter than the scroll position: the browser moves that back after this layout
    const see = Math.max(0, Math.min(total - 1, Math.floor((top - pad) / rp))), end = Math.max(see, Math.min(total - 1, Math.floor((top + height - pad) / rp)));
    // a jump, or a new list: what is in view comes with this frame, the rows around it with the next
    const far = !!list.length && (lo < 0 || see * cols >= hi || (end + 1) * cols <= lo || (force && !nodes.has(list[see * cols].id)));
    const first = Math.max(0, see - (far ? 0 : BUFFER)), last = Math.min(total - 1, end + (far ? 0 : BUFFER));
    const a = first * cols, b = Math.min(list.length, (last + 1) * cols);
    cancelAnimationFrame(raf); raf = 0;
    if (far) raf = requestAnimationFrame(() => render());
    if (!force && a === lo && b === hi) return;
    lo = a; hi = b;
    grid.style.paddingTop = first > 0 ? first * rp + 'px' : '';
    grid.style.paddingBottom = last < total - 1 ? (total - 1 - last) * rp + 'px' : '';
    const old = nodes;
    const keep = new Map();
    const fid = focusId(), quick = quickTo(fid);
    for (let i = a; i < b; i++) {
      const g = list[i];
      let n = nodes.get(g.id);
      const s = n && !force ? n.sig : sig(g) + (marked && marked.has(g.id) ? '|m' : '');   // while the list is the same, so are its tiles
      const made = !n || n.sig !== s;
      if (made) {
        n = { el: cellFor(g, { showSource, sourceFor: marked }), sig: s };
        if (quick) n.el.classList.add('quick');
      }
      markCell(n.el, g.id === fid);
      placed(n.el, i, list.length);
      if (decorate && (made || force)) decorate(n.el, g);
      keep.set(g.id, n);
    }
    nodes = keep;
    // reconcile in place: replaceChildren re-inserted every tile on each row step and invalidated the whole grid's layout
    for (const [id, n] of old) if (keep.get(id) !== n) n.el.remove();
    let cur = grid.firstChild;
    for (const n of keep.values()) {
      if (n.el === cur) cur = cur.nextSibling;
      else grid.insertBefore(n.el, cur);
    }
    trimEditionCut(grid);
  }

  const onScroll = () => { if (own) own = false; else if (!raf) raf = requestAnimationFrame(() => render()); };
  scroll.addEventListener('scroll', onScroll, { passive: true });
  const api = {
    /** Replace the list (filters, sort, library update). Keeps the scroll position unless `top` is set. */
    setList(next, { top = false, marked: m = null } = {}) {
      list = next;
      marked = m;
      if (top) scroll.scrollTop = 0;
      if (offset) { render(true); return; }   // other content below the grid: only the browser knows the scroll range
      const rows = Math.ceil(list.length / cols);
      const max = Math.max(0, rows * rowPx() + 2 * PAD_U * unitPx() - scroll.clientHeight);
      if (scroll.scrollTop > max) scroll.scrollTop = max;
      render(true);
    },
    /** Scroll so the tile at `index` is fully visible, with room for its focus ring and above the hint bar, then draw. `atTop`: a row that has to be scrolled to comes first. */
    reveal(index, atTop = false) {
      if (index < 0 || index >= list.length) return;
      const rp = rowPx(), pad = padPx(), room = 24 * unitPx();
      const row = Math.floor(index / cols);
      const top = pad + row * rp - room, bottom = pad + (row + 1) * rp + room;
      const from = scroll.scrollTop, height = scroll.clientHeight, end = bottom + HINTS_U * unitPx() - height;
      if (top < from) scroll.scrollTop = Math.max(0, top);
      else if (end > from) scroll.scrollTop = atTop ? top : end;
      const now = scroll.scrollTop;
      if (now !== from) own = true;
      render(false, now, height);
    },
    /** The tile to mark when nothing of the one at `index` is in view (a wheel or a stick scrolled it away): the nearest whole one of its column. Else `index` itself. */
    seen(index) {
      const rp = rowPx(), from = scroll.scrollTop - padPx(), to = from + scroll.clientHeight - HINTS_U * unitPx(), row = Math.floor(index / cols);
      if (index < 0 || index >= list.length || scroll.clientHeight < rp || ((row + 1) * rp > from && row * rp < to)) return index;
      const first = Math.ceil(from / rp), near = Math.max(first, Math.min(Math.floor(to / rp) - 1, row));
      return Math.min(list.length - 1, near * cols + index % cols);
    },
    /** Move the focus ring to `id` (a tile that is not drawn simply gets it when it scrolls in). */
    paintFocus(id) {
      quickTo(id);
      for (const [gid, n] of nodes) markCell(n.el, gid === id);
    },
    /** Runs `decorate` on the tiles that are drawn (the rest get it when they scroll in). */
    redecorate() { for (let i = lo; i < hi; i++) { const n = list[i] && nodes.get(list[i].id); if (n && decorate) decorate(n.el, list[i]); } },
    has: (id) => nodes.has(id),
    rendered: () => nodes.size,
    count: () => list.length,
  };
  window.addEventListener('resize', () => {
    const id = focusId(), near = nodes.has(id);
    cols = COLS;
    render(true);
    if (near && scroll.clientHeight) api.reveal(list.findIndex((g) => g.id === id));   // rows are of another height and length: the marked tile stays in view
  });
  return api;
}
