// Portrait (2:3, like store covers) tile grid shared by Library and Search: hovered / focused tile scales 1.08 with the white ring and shows its name.
import { h, ico } from '../dom.js';
import { fillFace } from '../parts/art.js';
import { t } from '../i18n.js';
import { launcherMark } from '../parts/launchermark.js';
import { reveal } from '../nav.js';

export const COLS = 8;
export const STORE_COLS = 4;   // store tiles: wide Steam-banner cells

export function cellFor(game, { showSource = false } = {}) {
  const face = h('span', { class: 'lface' });
  fillFace(face, game);
  face.append(h('span', { class: 'lring' }));
  if (showSource) face.append(launcherMark(game.source, 'src'));   // small source mark: Library only
  if (!game.installed) face.append(h('span', { class: 'dl', title: t('lib.notInstalled') }, ico('download')));
  return h('button', { class: 'lcell' + (game.installed ? '' : ' ni'), type: 'button', tabindex: '-1', dataset: { id: game.id }, 'aria-label': game.title },
    face, h('span', { class: 'lname' }, game.title));
}

/** Render `games` into `grid`, reusing nothing (lists are small enough; images are lazy). */
export function renderGrid(grid, games, opts) {
  const frag = document.createDocumentFragment();
  for (const g of games) frag.append(cellFor(g, opts));
  grid.replaceChildren(frag);
  trimEditionCut(grid);
}

export function setFocusCell(grid, id, scroll) {
  let target = null;
  for (const c of grid.children) {
    const on = c.dataset.id === id;
    c.classList.toggle('focus', on);
    if (on) target = c;
  }
  if (target && scroll) reveal(target);
  return target;
}

/** A clamped title that would be cut right after the edition dash ("Name —…") shows "Name…" instead. Covers library (.lname) and store (.sname) titles. */
function trimEl(el) {
  if (!el.isConnected || !el.clientHeight) return;   // not attached / not laid out yet
  const full = el.dataset.full || el.textContent;
  if (el.scrollHeight <= el.clientHeight + 1) return;
  const m = /^(.+?)\s+[—–-]\s+/.exec(full);
  if (!m) return;
  el.dataset.full = full;
  el.textContent = m[1] + '…';
  el.title = full;
}

export function trimEditionCut(root) {
  // two frames: the nodes are attached and laid out by then
  requestAnimationFrame(() => requestAnimationFrame(() => {
    for (const el of root.querySelectorAll('.lname, .sname')) trimEl(el);
  }));
}

/** Trim one freshly built tile (store card) once it is in the page. */
export function trimTile(tile) {
  requestAnimationFrame(() => requestAnimationFrame(() => { const el = tile.querySelector('.sname'); if (el) trimEl(el); }));
}

// Window / UI scale change: restore full titles and measure again.
let rt = 0;
window.addEventListener('resize', () => {
  clearTimeout(rt);
  rt = setTimeout(() => {
    for (const el of document.querySelectorAll('[data-full]')) { el.textContent = el.dataset.full; delete el.dataset.full; el.removeAttribute('title'); }
    trimEditionCut(document);
  }, 150);
});
