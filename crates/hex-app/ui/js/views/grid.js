// Portrait (2:3, like store covers) tile grid shared by Library and Search: hovered / focused tile scales 1.08 with the white ring and shows its name.
import { h, ico } from '../dom.js';
import { fillFace } from '../parts/art.js';
import { t } from '../i18n.js';
import { launcherMark } from '../parts/launchermark.js';
import { reveal } from '../nav.js';
import { columns } from '../scale.js';
import { sourceName } from '../util.js';
import { state, isAway, isReady } from '../state.js';

// Tiles in a row: as many as fit between the margins, 8 and 4 on a 16:9 screen, more on a wider one. Importers see the new number (live bindings);
// this listener comes before theirs, and the CSS reads the same numbers (.lib-grid, the grids of the store).
export let COLS = 8;
export let STORE_COLS = 4;   // store tiles: wide Steam-banner cells
export let GENRE_COLS = 6;   // the genre buttons of the catalogue
function count() {
  const was = [COLS, STORE_COLS].join();
  COLS = columns(265, 24); STORE_COLS = columns(530, 40, 0.1); GENRE_COLS = Math.max(1, Math.floor(COLS * 0.75));
  const s = document.documentElement.style;
  if (was !== [COLS, STORE_COLS].join()) for (const [k, n] of [['--lib-cols', COLS], ['--store-cols', STORE_COLS], ['--genre-cols', GENRE_COLS]]) s.setProperty(k, String(n));   // the css starts from 8, 4 and 6 as well
}
window.addEventListener('resize', count);
count();

/** Ids of the games whose title is there more than once: they need the launcher mark to be told apart. */
export function repeated(games) {
  const n = new Map(), key = (g) => g.title.trim().toLowerCase();
  for (const g of games) n.set(key(g), (n.get(key(g)) || 0) + 1);
  return new Set(games.filter((g) => n.get(key(g)) > 1).map((g) => g.id));
}

/** "3 of 214" for a screen reader: only a part of a long list is in the page, so the browser cannot count it. Written only when it changed. */
export function placed(el, i, n) {
  if (el._at === i && el._of === n) return;
  el._at = i; el._of = n;
  el.setAttribute('aria-posinset', String(i + 1)); el.setAttribute('aria-setsize', String(n));
}

const QUICK_MS = 125, HELD_MS = 600;   // a held button counts also where a step takes long: a slow PC gains the most
let movedAt = -1e9, was = null, quick = false;
/** Is the mark being held through the tiles? Asked with the tile it goes to. Then nothing fades: a ring that takes 160 ms to appear is never seen
 *  on a tile that has the focus for 33, and every fade is a layer of its own for that long. The mouse always gets the soft change. */
export function quickTo(id) {
  const now = performance.now();
  if (id === was) return quick && now - movedAt < QUICK_MS;
  quick = state.input !== 'mouse' && now - movedAt < (state.held ? HELD_MS : QUICK_MS);
  was = id; movedAt = now;
  return quick;
}
/** Gives a tile the mark or takes it away. */
export function markCell(el, on) {
  if (el.classList.contains('focus') === on) return;
  el.classList.toggle('quick', quick);
  el.classList.toggle('focus', on);
}

export function cellFor(game, { showSource = false, sourceFor = null } = {}) {
  const face = h('span', { class: 'lface' });
  fillFace(face, game, { ratio: 241 / 362 });   // .lface in css/library.css
  face.append(h('span', { class: 'lring' }));
  const twin = !!sourceFor && sourceFor.has(game.id);
  if (!game.installed && !game.system) face.append(h('span', { class: 'dl', title: t('lib.notInstalled') }, ico('download')));
  return h('button', { class: 'lcell' + (isReady(game) ? '' : ' ni') + (twin ? ' twin' : ''), type: 'button', tabindex: '-1', role: 'option', dataset: { id: game.id }, 'aria-label': game.title,
    'aria-description': [game.addon ? '' : sourceName(game.source), isAway(game) ? t('emu.away') : game.installed ? '' : t('a11y.notInstalled')].filter(Boolean).join(', ') || null },
    face, h('span', { class: 'lname' },
      (showSource || twin) && (game.addon || game.source !== 'custom') ? launcherMark(game.addon ? 'addon' : game.source, 'src') : null,   // where it is from: the library, and search results with the same title. A game added by hand is from nowhere
      h('span', { class: 'ltext' }, game.title)));
}

export function setFocusCell(grid, id, scroll) {
  let target = null;
  quickTo(id);
  for (const c of grid.children) {
    const on = c.dataset.id === id;
    markCell(c, on);
    if (on) target = c;
  }
  if (target && scroll) reveal(target);
  return target;
}

/** A clamped title cut right after the edition dash ("Name —…") shows "Name…" instead (library .ltext and store .sname).
 *  Reads first, writes after, so the batch costs one layout. Titles that fit are remembered until the next resize. */
const EDITION = /^(.+?)\s+[—–-]\s+/;
let fits = new WeakSet();
function trimMany(els) {
  const todo = [];
  for (const el of els) {
    if (fits.has(el) || !el.isConnected) continue;   // measured already / not attached
    // most titles have no edition part: they are never measured (that forced the layout of every new row of the grid)
    if (!EDITION.test(el.dataset.full || el.textContent)) { fits.add(el); continue; }
    if (!el.clientHeight) continue;   // not laid out yet
    const full = el.dataset.full || el.textContent;
    if (el.scrollHeight <= el.clientHeight + 1) { fits.add(el); continue; }
    const m = EDITION.exec(full);
    if (m) todo.push([el, full, m[1]]); else fits.add(el);
  }
  for (const [el, full, short] of todo) {
    el.dataset.full = full;
    el.textContent = short + '…';
    el.title = full;
    fits.add(el);
  }
}
const trimEl = (el) => trimMany([el]);

export function trimEditionCut(root) {
  // two frames: the nodes are attached and laid out by then
  requestAnimationFrame(() => requestAnimationFrame(() => trimMany(root.querySelectorAll('.ltext, .sname'))));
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
    for (const el of document.querySelectorAll("[data-full]")) { el.textContent = el.dataset.full; delete el.dataset.full; el.removeAttribute("title"); }
    fits = new WeakSet();
    trimEditionCut(document);
  }, 150);
});
