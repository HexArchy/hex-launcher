// The navigation engine every screen shares, so that no screen needs its own tricks:
//  * "did the arrow do anything?" (focus moved or content scrolled) and, when it did not, the arrow scrolls the content under the focus
//    (the nearest scroll container that can still move that way, nested ones first) instead of doing nothing;
//  * scrolling a focused element into view with margins (what sticks over the scroll area: the top bar, the hint bar, sticky headers);
//  * a spatial fallback for screens whose own list leaves actionable controls out (nearest control in the pressed direction).
// Screens keep their own commands (rows, grids, carousels); this layer only catches what they leave over.
import { unitPx } from './scale.js';

/** Elements that carry "the focus" in this app: DOM focus, the .focus class of tiles and cards, .on of list rows. */
export const MARK = '.focus, .is-focus, .on, [aria-selected="true"]';
const ACTIONABLE = 'button:not([disabled]), input:not([disabled]):not([type=hidden]), select:not([disabled]), textarea:not([disabled]), a[href], [role=button], [role=switch], [role=tab]';

const visible = (el) => el.isConnected && !el.closest('[inert],[hidden]') && el.getClientRects().length > 0;

/** Visible scroll containers inside `layer` (also the ones the app scrolls by script: overflow hidden with more content). */
export function scrollersIn(layer) {
  const out = [];
  if (!layer) return out;
  for (const e of [layer, ...layer.querySelectorAll('*')]) {
    if (e.id === 'app' || e === document.body) continue;
    const cs = getComputedStyle(e);
    if (cs.overflowY === 'visible' && cs.overflowX === 'visible') continue;
    if (e.scrollHeight <= e.clientHeight + 4 && e.scrollWidth <= e.clientWidth + 4) continue;
    if (e.clientHeight < 20 || !visible(e)) continue;
    if (cs.webkitLineClamp && cs.webkitLineClamp !== 'none') continue;   // clamped text is not a scroll area
    out.push(e);
  }
  return out;
}

// the scan of a layer for scroll areas walks every element: the arrow path (a held key fires 30 times a second) reuses it for a moment
let scanLayer = null, scanAt = 0, scanned = [];
function cachedScrollers(layer) {
  const now = performance.now();
  if (layer !== scanLayer || now - scanAt > 700 || scanned.some((e) => !e.isConnected)) { scanLayer = layer; scanAt = now; scanned = scrollersIn(layer); }
  return scanned;
}

/** What the user sees of the focus and the scroll positions: equal before / after an arrow = the arrow did nothing. */
export function snapshot(layer) {
  if (!layer) return '';
  const ae = document.activeElement;
  const marks = [...layer.querySelectorAll(MARK)].filter((e) => !e.closest('[inert],[hidden]'));
  const rect = (e) => { const r = e.getBoundingClientRect(); return Math.round(r.left) + ',' + Math.round(r.top); };
  const sc = cachedScrollers(layer).map((e) => Math.round(e.scrollTop) + ':' + Math.round(e.scrollLeft)).join(';');
  return (ae && layer.contains(ae) ? marks.concat(ae) : marks).map((e) => (e.textContent || '').length + '@' + rect(e)).join('|') + '#' + sc + '#' + (ae && ae.tagName) + (ae && ae.className);
}

const FOLLOW = { up: -1, left: -1, down: 1, right: 1 };

/**
 * The arrow found nothing to move to: scroll the content that way. The container around the focus goes first, then the others, the biggest first.
 * Returns true when something scrolled.
 */
export function edgeScroll(layer, dir) {
  const sign = FOLLOW[dir];
  if (!sign || !layer) return false;
  const vertical = dir === 'up' || dir === 'down';
  const all = cachedScrollers(layer);   // the same short-lived scan as the snapshot: no full style walk on every held arrow at an edge
  const mark = layer.querySelector(MARK) || (document.activeElement && layer.contains(document.activeElement) ? document.activeElement : null);
  const around = mark ? all.filter((e) => e.contains(mark)).reverse() : [];   // innermost first
  const rest = all.filter((e) => !around.includes(e)).sort((a, b) => b.clientWidth * b.clientHeight - a.clientWidth * a.clientHeight);
  for (const el of [...around, ...rest]) {
    const cs = getComputedStyle(el);
    if (vertical ? cs.overflowY === 'visible' : cs.overflowX === 'visible') continue;
    const pos = vertical ? el.scrollTop : el.scrollLeft;
    const max = vertical ? el.scrollHeight - el.clientHeight : el.scrollWidth - el.clientWidth;
    if (max <= 4 || (sign > 0 ? pos >= max - 1 : pos <= 1)) continue;
    const view = vertical ? el.clientHeight : el.clientWidth;
    const step = Math.max(view * 0.8, 200 * unitPx());
    const to = Math.max(0, Math.min(max, pos + sign * step));
    // the last bit is not worth another press: land on the end
    const target = Math.abs(max - to) < view * 0.25 && sign > 0 ? max : to < view * 0.25 && sign < 0 ? 0 : to;
    el.scrollTo(vertical ? { top: target } : { left: target });
    return true;
  }
  return false;
}

/** The part of the top / bottom edge of the viewport that is covered by fixed chrome (top bar, hint bar) at this horizontal position. */
function chromeInsets() {
  let top = 0, bottom = 0;
  const bar = document.getElementById('topbar');
  if (bar && !bar.hidden && bar.getClientRects().length) top = Math.max(top, bar.getBoundingClientRect().bottom);
  const hints = document.getElementById('hints');
  if (hints && !hints.hidden && document.documentElement.classList.contains('kbd') && hints.getClientRects().length) bottom = Math.max(bottom, innerHeight - hints.getBoundingClientRect().top);
  return { top, bottom };
}

/**
 * Scroll `el` into view in every scroll container around it (nested ones included), keeping a margin to the container edge and out from under the
 * top bar and the hint bar (`margin` in px, default 24u; sticky headers inside a container belong to its `scroll-padding`).
 * The first / last control of a container also brings the container's own start / end into view (a heading above, a note or a list of sales below):
 * what has no control of its own can still be reached by walking to the first / last control.
 */
export function reveal(el, margin = 24 * unitPx()) {
  if (!el || !el.isConnected) return;
  const insets = chromeInsets();
  for (let p = el.parentElement; p && p !== document.documentElement; p = p.parentElement) {
    if (p === document.body || p.id === "app") continue;   // the window itself never scrolls: its overflow is clipped content, not a scroll area
    const cs = getComputedStyle(p);
    const sy = cs.overflowY !== 'visible' && p.scrollHeight > p.clientHeight + 1;
    const sx = cs.overflowX !== 'visible' && p.scrollWidth > p.clientWidth + 1;
    if (!sy && !sx) continue;
    const r = el.getBoundingClientRect(), c = p.getBoundingClientRect();
    const pad = (k) => parseFloat(cs.getPropertyValue('scroll-padding-' + k)) || 0;
    if (sy) {
      const top = Math.max(c.top + pad('top'), insets.top) + margin, bottom = Math.min(c.bottom - pad('bottom'), innerHeight - insets.bottom) - margin;
      if (r.height > bottom - top) p.scrollTop += r.top - top;                    // taller than the window: show its top
      else if (r.top < top) p.scrollTop -= top - r.top;
      else if (r.bottom > bottom) p.scrollTop += r.bottom - bottom;
    }
    if (sx) {
      const left = c.left + pad('left') + margin, right = c.right - pad('right') - margin;
      if (r.width > right - left) p.scrollLeft += r.left - left;
      else if (r.left < left) p.scrollLeft -= left - r.left;
      else if (r.right > right) p.scrollLeft += r.right - right;
    }
    const acts = controls(p).filter((a) => a !== el);
    const after = acts.some((a) => !el.contains(a) && !a.contains(el) && (el.compareDocumentPosition(a) & Node.DOCUMENT_POSITION_FOLLOWING));
    const before = acts.some((a) => !el.contains(a) && !a.contains(el) && (el.compareDocumentPosition(a) & Node.DOCUMENT_POSITION_PRECEDING));
    // the end of the container comes into view only as far as the focused element stays fully visible
    if (sy) {
      const now = el.getBoundingClientRect();
      const top = Math.max(c.top + pad('top'), insets.top) + margin, bottom = Math.min(c.bottom - pad('bottom'), innerHeight - insets.bottom) - margin;
      if (!after) p.scrollTop += Math.max(0, Math.min(p.scrollHeight - p.clientHeight - p.scrollTop, now.top - top));
      else if (!before) p.scrollTop -= Math.max(0, Math.min(p.scrollTop, bottom - now.bottom));
    }
    if (sx) {
      const now = el.getBoundingClientRect();
      const left = c.left + pad('left') + margin, right = c.right - pad('right') - margin;
      if (!after) p.scrollLeft += Math.max(0, Math.min(p.scrollWidth - p.clientWidth - p.scrollLeft, now.left - left));
      else if (!before) p.scrollLeft -= Math.max(0, Math.min(p.scrollLeft, right - now.right));
    }
  }
}

/** The actionable controls of `layer` that are on screen (or below the fold of a scroll container), in no particular order. */
export function controls(layer) {
  return [...layer.querySelectorAll(ACTIONABLE)].filter((e) => visible(e) && !e.closest('#winctl,#toast,#hints,[aria-hidden="true"]'));
}
