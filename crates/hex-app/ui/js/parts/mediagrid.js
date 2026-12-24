// Virtualised gallery grid: 16:9 tiles under section titles. Only the rows in and just around the view are in the DOM, so
// 10,000 files cost as much as 50. (views/vgrid.js does the same for the Library's portrait tiles of one fixed row height.)
import { h, ico } from '../dom.js';
import { columns, unitPx, widthU } from '../scale.js';
import { showThumb } from '../media.js';
import { t, locale } from '../i18n.js';

export const TILE_W = 506;
const TILE_H = 285, BETWEEN = 25;   // design units; the tiles of a row share the width between the margins (css/media.css)
const HEAD = 104, GAP = 36, PAD = 20;
const BUFFER = 500;

export function createMediaGrid({ scroll, space, caption }) {
  space.setAttribute('role', 'listbox'); space.setAttribute('aria-label', t('md.title'));
  let cols = 4, tileW = TILE_W, tileH = TILE_H, all = [];   // measured for every list and every size of the window
  function measure() {
    const was = cols + ' ' + tileH;
    cols = columns(TILE_W + BETWEEN, BETWEEN, 0.1);
    tileW = Math.min(TILE_W, (widthU() - (cols - 1) * BETWEEN) / cols);
    tileH = tileW * TILE_H / TILE_W;
    space.style.setProperty('--mw', String(tileW));
    space.style.setProperty('--mg', String(cols > 1 ? (widthU() - cols * tileW) / (cols - 1) : 0));
    return was !== cols + ' ' + tileH;
  }
  let items = [], rows = [], heads = [], total = 0;
  let live = new Map();   // row number -> { el, cells: [{ el, img, i }] }
  let focus = -1, raf = 0, timer = 0, lastTop = 0, lastAt = 0;

  /** groups: [{ title, items }]; without a title the tiles start at once. `keep`: stay at the scroll position. */
  function setGroups(groups, { keep = false } = {}) {
    all = groups; measure();
    const row = tileH + BETWEEN;
    items = []; rows = []; heads = [];
    let y = PAD;
    for (const g of groups) {
      if (heads.length) y += GAP;
      heads.push(items.length);
      if (g.title) { rows.push({ y, h: HEAD, title: g.title, n: g.items.length }); y += HEAD; }
      for (let i = 0; i < g.items.length; i += cols) {
        rows.push({ y, h: row, from: items.length + i, to: items.length + Math.min(g.items.length, i + cols), head: g.title && i === 0 ? HEAD : 0 });
        y += row;
      }
      for (const it of g.items) items.push(it);
    }
    total = y + PAD;
    for (const r of live.values()) drop(r);
    live.clear();
    size();
    if (!keep) scroll.scrollTop = 0;
    render(true);
  }
  const size = () => { space.style.height = `calc(${total} * var(--u) + var(--strip))`; };   // the last row can stand above the hint bar

  /** Index of the first row whose lower edge is below `y` (design units). */
  function rowAt(y) {
    let a = 0, b = rows.length;
    while (a < b) { const m = (a + b) >> 1; if (rows[m].y + rows[m].h > y) b = m; else a = m + 1; }
    return a;
  }

  /** What lies over the picture: name and number of an album, or the marks of a file and, on the focused one, what it is. */
  function face(it, text) {
    if (it.album) return [h('span', { class: 'mcap name' }, h('b', null, it.title), h('i', null, it.n.toLocaleString(locale())))];
    return [it.clip ? h('span', { class: 'mclip' }, ico('play')) : null, it.fav ? h('span', { class: 'mfav' }, ico('hearton')) : null, h('span', { class: 'mcap' }, text.map((s) => h('span', null, s)))];
  }

  function build(r) {
    if (r.title != null) return { el: h('h2', { class: 'mg-head', style: `transform: translateY(calc(${r.y} * var(--u)))` }, r.title, h('span', null, r.n.toLocaleString(locale()))), cells: [] };
    const cells = [];
    for (let i = r.from; i < r.to; i++) {
      const it = items[i], img = h('img', { alt: '', draggable: 'false', decoding: 'async' });
      const text = it.album ? [it.title, it.n] : caption(it);
      cells.push({ i, img, el: h('button', { class: 'mcell ringable' + (i === focus ? ' is-focus' : ''), type: 'button', tabindex: '-1', role: 'option', 'aria-posinset': i + 1, 'aria-setsize': items.length, dataset: { i }, 'aria-label': text.join(', ') },
        h('span', { class: 'mface' }, img, face(it, text))) });
    }
    return { el: h('div', { class: 'mg-row', role: 'presentation', style: `transform: translateY(calc(${r.y} * var(--u)))` }, cells.map((c) => c.el)), cells };
  }
  // An address taken away cancels a picture that is still loading. Before the row leaves the page: Chromium keeps a picture whose address
  // changes outside of it, and with it the whole row, for good.
  const drop = (r) => { for (const c of r.cells) { c.img.onerror = null; if (c.img.onload) c.img.onload(); c.img.removeAttribute('src'); } r.el.remove(); };

  function fill() {
    const w = Math.round(tileW * unitPx() * (window.devicePixelRatio || 1));
    for (const r of live.values()) for (const c of r.cells) if (!c.shown) { c.shown = true; showThumb(c.img, items[c.i].cover || items[c.i], w); }
  }

  function render(now = false) {
    raf = 0;
    const u = unitPx(), top = scroll.scrollTop / u, bottom = top + scroll.clientHeight / u;
    const a = rowAt(top - BUFFER), next = new Map();
    for (let n = a; n < rows.length && rows[n].y < bottom + BUFFER; n++) {
      let r = live.get(n);
      if (!r) { r = build(rows[n]); space.append(r.el); }
      next.set(n, r);
    }
    for (const [n, r] of live) if (!next.has(n)) drop(r);
    live = next;
    // while the list flies by nothing is loaded: the pictures come once it slows down
    const t = performance.now(), speed = Math.abs(top - lastTop) / Math.max(1, t - lastAt);
    lastTop = top; lastAt = t;
    clearTimeout(timer);
    if (now || speed < 4) fill(); else timer = setTimeout(fill, 90);
  }
  scroll.addEventListener('scroll', () => { if (!raf) raf = requestAnimationFrame(() => render()); }, { passive: true });
  window.addEventListener('resize', () => {
    const top = lastTop;   // in units: the pixels of the old window mean another place now
    if (measure()) { setGroups(all, { keep: true }); if (focus >= 0 && scroll.clientHeight) reveal(focus); return; }
    if (!scroll.clientHeight) return;
    scroll.scrollTop = top * unitPx();
    if (focus >= 0 && document.documentElement.classList.contains('kbd')) reveal(focus); else render(true);
  });

  const rowOf = (i) => { let a = 0, b = rows.length - 1; while (a < b) { const m = (a + b + 1) >> 1; const r = rows[m]; if ((r.title != null ? firstUnder(m) : r.from) <= i) a = m; else b = m - 1; } return a; };
  const firstUnder = (m) => (rows[m + 1] ? rows[m + 1].from : items.length);

  /** `head`: the heading of its row goes to the top, wherever the list stands now. */
  function reveal(i, head = false) {
    const r = rows[rowOf(i)];
    if (!r) return;
    const u = unitPx(), view = scroll.clientHeight / u, top = r.y - r.head - 24, bottom = r.y + r.h + 24 + parseFloat(getComputedStyle(scroll).scrollPaddingBottom || 0) / u;
    const at = scroll.scrollTop / u;
    if (head || top < at) scroll.scrollTop = Math.max(0, top * u);
    else if (bottom > at + view) scroll.scrollTop = (bottom - view) * u;
    render(true);
  }

  return {
    setGroups, reveal,
    get items() { return items; },
    get focus() { return focus; },
    /** `scrollTo`: true = just into view, false = the list stays, 'top' = its heading at the top. */
    setFocus(i, scrollTo = true) {
      focus = items.length ? Math.max(0, Math.min(items.length - 1, i)) : -1;
      if (scrollTo && focus >= 0) reveal(focus, scrollTo === 'top');
      for (const r of live.values()) for (const c of r.cells) c.el.classList.toggle('is-focus', c.i === focus);
    },
    /** The ring off (another control has the focus) without forgetting the place. */
    blur() { for (const r of live.values()) for (const c of r.cells) c.el.classList.remove('is-focus'); },
    /** The tile above (-1) or below (1); -1 when there is none. */
    vertical(i, d) {
      const n = rowOf(i), col = i - rows[n].from;
      let m = n + d;
      while (rows[m] && rows[m].title != null) m += d;
      return rows[m] ? Math.min(rows[m].to - 1, rows[m].from + col) : -1;
    },
    /** How many sections there are. */
    sections: () => heads.length,
    /** First tile of the next (1) or the previous (-1) section; `i` itself where there is none. */
    section(i, d) {
      let g = 0;
      while (g + 1 < heads.length && heads[g + 1] <= i) g++;
      return heads[g + d] ?? i;
    },
    cell(i) { for (const r of live.values()) for (const c of r.cells) if (c.i === i) return c.el; return null; },
    refill() { fill(); },
    /** Number of tiles in the DOM (check of the virtualisation). */
    rendered: () => space.querySelectorAll('.mcell').length,
    clear() { for (const r of live.values()) drop(r); live.clear(); clearTimeout(timer); },
  };
}
