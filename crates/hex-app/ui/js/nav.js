// What every screen shares for navigation:
//  * did an arrow do anything (focus moved or content scrolled)? If not, it scrolls the content under the focus instead;
//  * scrolling a focused element into view past the top bar, the hint bar and sticky headers;
//  * the list of actionable controls of a layer, for screens whose own list leaves some out.
// Screens keep their own commands (rows, grids, carousels); this layer only catches what they leave over.
import { unitPx } from './scale.js';

/** Elements that carry "the focus" in this app: DOM focus, the .focus class of tiles and cards, .on of list rows. */
export const MARK = '.focus, .is-focus, .on, [aria-selected="true"]';
const ACTIONABLE = 'button:not([disabled]), input:not([disabled]):not([type=hidden]), select:not([disabled]), textarea:not([disabled]), a[href], [role=button], [role=switch], [role=tab]';

const visible = (el) => el.isConnected && !el.closest('[inert],[hidden]') && el.getClientRects().length > 0;

const CARDS = '.lcell, .scard, .tile, .wtile, .pcard';
/** Visible scroll containers inside `layer` (also the ones the app scrolls by script: overflow hidden with more content). */
export function scrollersIn(layer) {
  const out = [];
  if (!layer) return out;
  for (const e of [layer, ...layer.querySelectorAll(`*:not(${CARDS}, :is(${CARDS}) *, svg *)`)]) {   // a tile never scrolls, and a library or a catalogue has thousands of their elements
    if (e.id === 'app' || e === document.body) continue;
    const cs = getComputedStyle(e);
    if (cs.overflowY === 'visible' && cs.overflowX === 'visible') continue;
    if (e.scrollHeight <= e.clientHeight + 4 && e.scrollWidth <= e.clientWidth + 4) continue;
    if (e.clientHeight < 20 || !visible(e)) continue;
    if (cs.webkitLineClamp && cs.webkitLineClamp !== 'none') continue;   // clamped text is not a scroll area
    // nor is a line of text that is cut off, or a picture the reader is not read: an arrow that slid one of them would seem to do nothing, and the next Left would only slide it back
    if (cs.overflowX === 'hidden' && cs.overflowY === 'hidden' && !e.firstElementChild || e.closest('[aria-hidden="true"]:not([data-behind])')) continue;
    out.push(e);
  }
  return out;
}

// Scanning a layer walks every element, and a held arrow fires 30 times a second: reuse the scan for a moment.
let scanLayer = null, scanAt = 0, scanned = [];
export function cachedScrollers(layer) {
  const now = performance.now();
  if (layer !== scanLayer || now - scanAt > 700 || scanned.some((e) => !e.isConnected)) { scanLayer = layer; scanAt = now; scanned = scrollersIn(layer); }
  return scanned;
}

const marksIn = (layer) => {
  const ae = document.activeElement;
  const marks = [...layer.querySelectorAll(MARK)].filter((e) => !e.closest('[inert],[hidden]'));
  return ae && layer.contains(ae) ? marks.concat(ae) : marks;
};

/** What the user sees of the focus and scroll positions; `changedSince` compares it with the present. */
export function snapshot(layer) { return layer ? { marks: marksIn(layer), key: keyOf(layer) } : null; }

/** Did an arrow do anything since `before`? The usual answer (the focus sits on another element) needs no layout; that comes with the frame. */
export function changedSince(before, layer) {
  if (!before) return false;
  const marks = marksIn(layer);
  // a screen that rebuilt its list has new elements in the same places: only the positions tell
  if (before.marks.every((e) => e.isConnected) && (marks.length !== before.marks.length || marks.some((e, i) => e !== before.marks[i]))) return true;
  return keyOf(layer) !== before.key;
}

function keyOf(layer) {
  const ae = document.activeElement;
  const rect = (e) => { const r = e.getBoundingClientRect(); return Math.round(r.left) + ',' + Math.round(r.top); };
  const sc = cachedScrollers(layer).map((e) => Math.round(e.scrollTop) + ':' + Math.round(e.scrollLeft)).join(';');
  return marksIn(layer).map((e) => (e.textContent || '').length + '@' + rect(e)).join('|') + '#' + sc + '#' + (ae && ae.tagName) + (ae && ae.className);
}

const FOLLOW = { up: -1, left: -1, down: 1, right: 1 };

/** The arrow found nothing to move to: scroll the content that way, the container around the focus first. Returns true when something scrolled.
 *  A list beside others that the focus moves in (`data-own-scroll`) scrolls only itself: what it stands next to does not run away. */
export function edgeScroll(layer, dir) {
  const sign = FOLLOW[dir];
  if (!sign || !layer) return false;
  const vertical = dir === 'up' || dir === 'down';
  const all = cachedScrollers(layer);
  const mark = layer.querySelector(MARK) || (document.activeElement && layer.contains(document.activeElement) ? document.activeElement : null);
  const around = mark ? all.filter((e) => e.contains(mark)).reverse() : [];   // innermost first
  const rest = mark && mark.closest('[data-own-scroll]') ? [] : all.filter((e) => !around.includes(e)).sort((a, b) => b.clientWidth * b.clientHeight - a.clientWidth * a.clientHeight);
  for (const el of [...around, ...rest]) {
    const cs = getComputedStyle(el);
    if (vertical ? cs.overflowY === 'visible' : cs.overflowX === 'visible') continue;
    const pos = vertical ? el.scrollTop : el.scrollLeft;
    const max = vertical ? el.scrollHeight - el.clientHeight : el.scrollWidth - el.clientWidth;
    if (max <= 4 || (sign > 0 ? pos >= max - 1 : pos <= 1)) continue;
    const view = vertical ? el.clientHeight : el.clientWidth;
    const step = Math.max(view * 0.8, 200 * unitPx());
    const to = Math.max(0, Math.min(max, pos + sign * step));
    // land on the end instead of leaving a bit for another press
    const target = Math.abs(max - to) < view * 0.25 && sign > 0 ? max : to < view * 0.25 && sign < 0 ? 0 : to;
    el.scrollTo(vertical ? { top: target } : { left: target });
    return true;
  }
  return false;
}

/** How much of the top and bottom of the viewport the fixed chrome (top bar, hint bar) covers. */
function chromeInsets() {
  let top = 0, bottom = 0;
  const bar = document.getElementById('topbar');
  if (bar && !bar.hidden && bar.getClientRects().length) top = Math.max(top, bar.getBoundingClientRect().bottom);
  const hints = document.getElementById('hints');
  if (hints && !hints.hidden && document.documentElement.classList.contains('kbd') && hints.getClientRects().length) bottom = Math.max(bottom, innerHeight - hints.getBoundingClientRect().top);
  return { top, bottom };
}

/**
 * Scroll `el` into view in every scroll container around it, keeping `margin` px (default 24u) to the container edge and out from under
 * the top bar and the hint bar. Sticky headers inside a container belong to its `scroll-padding`.
 * The first / last control of a container also brings the container's own start / end into view, so a heading above or a note below
 * can be reached by walking to the first / last control (`ends = false` for the shorter of two lists: its last row is not the end of the page).
 */
export function reveal(el, margin = 24 * unitPx(), ends = true) {
  if (!el || !el.isConnected) return;
  const insets = chromeInsets();
  for (let p = el.parentElement; p && p !== document.documentElement; p = p.parentElement) {
    if (p === document.body || p.id === "app") continue;   // the window itself never scrolls
    const cs = getComputedStyle(p);
    const sy = cs.overflowY !== 'visible' && p.scrollHeight > p.clientHeight + 1;
    const sx = cs.overflowX !== 'visible' && p.scrollWidth > p.clientWidth + 1;
    if (!sy && !sx) continue;
    const r = el.getBoundingClientRect(), c = p.getBoundingClientRect();
    const pad = (k) => parseFloat(cs.getPropertyValue('scroll-padding-' + k)) || 0;
    if (sy) {
      const top = Math.max(c.top + pad('top'), insets.top) + margin, bottom = Math.min(c.bottom - pad('bottom'), innerHeight - insets.bottom) - margin;
      if (r.height > bottom - top) p.scrollTop += r.top - top;   // taller than the view: show its top
      else if (r.top < top) p.scrollTop -= top - r.top;
      else if (r.bottom > bottom) p.scrollTop += r.bottom - bottom;
    }
    if (sx) {
      const left = c.left + pad('left') + margin, right = c.right - pad('right') - margin;
      if (r.width > right - left) p.scrollLeft += r.left - left;
      else if (r.left < left) p.scrollLeft -= left - r.left;
      else if (r.right > right) p.scrollLeft += r.right - right;
    }
    if (!ends) continue;
    const acts = controls(p).filter((a) => a !== el);
    const after = acts.some((a) => !el.contains(a) && !a.contains(el) && (el.compareDocumentPosition(a) & Node.DOCUMENT_POSITION_FOLLOWING));
    const before = acts.some((a) => !el.contains(a) && !a.contains(el) && (el.compareDocumentPosition(a) & Node.DOCUMENT_POSITION_PRECEDING));
    // the container's end comes into view only as far as the focused element stays fully visible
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

/** The actionable controls of `layer` that are on screen (or below the fold of a scroll container). */
export function controls(layer) {
  return [...layer.querySelectorAll(ACTIONABLE)].filter((e) => visible(e) && !e.closest('#winctl,#toast,#hints,[aria-hidden="true"]:not([data-behind])'));
}
