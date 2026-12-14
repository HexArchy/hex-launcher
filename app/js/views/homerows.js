// Home rows: the PS5-style vertical list under the hero. Each row is a labelled line of wide tiles (Продолжить, Избранное, ...).
// The list slides as one piece (transform only); only the rows around the focused one and the tiles around the focused tile exist in the DOM.
// Focus lives here (row + tile per row, remembered), not in state.focusId; onFocus tells Home which game the backdrop should show.
import { h, ico } from '../dom.js';
import { state, homeRows } from '../state.js';
import { recsItems } from '../recs.js';
import { fillFace } from '../parts/art.js';
import { fillStoreFace, itemArt } from '../parts/storecard.js';
import { t, plural } from '../i18n.js';
import { fmtLastPlayed, fmtPlaytime, playtimeInfo, sourceName } from '../util.js';
import { dragSteps } from '../parts/dragscroll.js';
import { unitPx } from '../scale.js';

export const ROW_H = 480, PITCH = 472, VIS = 4;   // design units (2560x1440); VIS = tiles that fit fully next to the left margin
const BEHIND = 2, AHEAD = 4;                      // rows kept around the focused one
const T_BEHIND = 3, T_AHEAD = 4;                  // tiles kept around the visible ones

const rowLabel = (id) => (id.startsWith('col:') ? id.slice(4) : id.startsWith('addon:') ? (state.addonSections[id] || {}).title || '' : t('hr.' + id));

function hintOf(id, e) {
  const g = e.game;
  if (!g) return '';
  if (id === 'continue') return fmtLastPlayed(g.lastPlayed);
  if (!g.installed) return sourceName(g.source);
  // a time only Hex Launcher saw would read as the whole time played: the launcher's name instead
  return g.playtimeSecs >= 60 && !playtimeInfo(g).own ? fmtPlaytime(g.playtimeSecs) : sourceName(g.source);
}

export function createHomeRows({ onActivate, onMenu, onFocus, onExit }) {
  const list = h('div', { class: 'hr-list' });
  const up = h('button', { class: 'hr-up ringable', type: 'button', onclick: () => onExit() }, ico('chevron'), h('span', null, t('hr.up')));
  const el = h('div', { class: 'hrows', role: 'region', 'aria-label': t('hr.title') }, h('i', { class: 'hr-scrim' }), h('div', { class: 'hr-view' }, list), up);

  let rows = [];                 // [{ id, label, entries: [{ id, game | item }] }]
  let r = 0;                     // focused row
  const foc = new Map();         // row id -> focused tile index (the per-row focus memory)
  const scr = new Map();         // row id -> index of the first visible tile
  const nodes = new Map();       // row id -> { el, track, tiles: Map(i -> el), sig }

  function collect() {
    const next = homeRows(recsItems().length > 0).map((x) => ({
      id: x.id, label: rowLabel(x.id),
      entries: x.id === 'recs' ? recsItems().map((item) => ({ id: item.key, item })) : x.games.map((g) => ({ id: g.id, game: g })),
    })).filter((x) => x.entries.length);
    const keep = rows[r] && rows[r].id;
    rows = next;
    const k = rows.findIndex((x) => x.id === keep);
    r = k >= 0 ? k : Math.max(0, Math.min(r, rows.length - 1));
    for (const x of rows) {   // the remembered tile may have left the row: keep its place by game, else clamp
      const f = foc.get(x.id);
      if (f != null && f >= x.entries.length) foc.set(x.id, x.entries.length - 1);
    }
    return rows.length;
  }

  function makeTile(row, i) {
    const e = row.entries[i];
    const face = h('span', { class: 'face' });
    const title = e.game ? e.game.title : e.item.title;
    if (e.game) fillFace(face, e.game); else fillStoreFace(face, itemArt(e.item), e.item.title);
    const hint = hintOf(row.id, e);
    const b = h('button', { class: 'wtile', type: 'button', role: 'option', 'aria-label': title, tabindex: '-1', dataset: { i, id: e.id } },
      h('span', { class: 'wt-in' }, face, h('span', { class: 'wt-ring' })),
      h('span', { class: 'wt-t' }, title), h('span', { class: 'wt-h' }, hint));
    b.querySelector('.wt-h').hidden = !hint;
    b.style.transform = `translate3d(calc(var(--u) * ${i * PITCH}), 0, 0)`;
    return b;
  }

  function makeRow(row, ri) {
    const track = h('div', { class: 'hr-track', role: 'listbox', 'aria-label': row.label });
    const n = row.entries.length;
    const head = h('div', { class: 'hr-head' }, h('b', null, row.label), h('span', null, row.id === 'recs' ? '' : `${n} ${plural('u.game', n)}`));
    const rowEl = h('section', { class: 'hr-row', dataset: { id: row.id } }, head, h('div', { class: 'hr-wrap' }, track));
    // drag along the row = move its focus tile by tile (the track is moved by script)
    dragSteps(rowEl.querySelector('.hr-wrap'), { pitch: () => PITCH * unitPx(), step: (d) => { const k = rows.findIndex((x) => x.id === row.id); if (k >= 0) focusAt(k, (foc.get(row.id) || 0) + d); } });
    return { el: rowEl, track, tiles: new Map(), sig: '', ri };
  }

  const sigOf = (row) => row.entries.map((e) => e.id).join('|');

  function layout() {
    const lo = Math.max(0, r - BEHIND), hi = Math.min(rows.length - 1, r + AHEAD);
    const live = new Set();
    for (let ri = lo; ri <= hi && rows.length; ri++) live.add(rows[ri].id);
    for (const [id, nd] of [...nodes]) if (!live.has(id) || !rows.some((x) => x.id === id) || nd.sig !== sigOf(rows.find((x) => x.id === id))) { nd.el.remove(); nodes.delete(id); }
    list.style.transform = `translate3d(0, calc(var(--u) * ${-r * ROW_H}), 0)`;
    for (let ri = lo; ri <= hi && rows.length; ri++) {
      const row = rows[ri];
      let nd = nodes.get(row.id);
      if (!nd) { nd = makeRow(row, ri); nd.sig = sigOf(row); nodes.set(row.id, nd); list.append(nd.el); }
      nd.ri = ri;
      nd.el.style.transform = `translate3d(0, calc(var(--u) * ${ri * ROW_H}), 0)`;
      nd.el.classList.toggle('cur', ri === r);
      const f = Math.max(0, Math.min(row.entries.length - 1, foc.get(row.id) || 0));
      let s = scr.get(row.id) || 0;
      if (f < s) s = f; else if (f > s + VIS - 1) s = f - VIS + 1;
      scr.set(row.id, s);
      nd.track.style.transform = `translate3d(calc(var(--u) * ${-s * PITCH}), 0, 0)`;
      const tlo = Math.max(0, s - T_BEHIND), thi = Math.min(row.entries.length - 1, s + VIS + T_AHEAD);
      for (const [i, tl] of [...nd.tiles]) if (i < tlo || i > thi) { tl.remove(); nd.tiles.delete(i); }
      for (let i = tlo; i <= thi; i++) {
        let tl = nd.tiles.get(i);
        if (!tl) { tl = makeTile(row, i); nd.tiles.set(i, tl); nd.track.append(tl); }
        const on = ri === r && i === f;
        tl.classList.toggle('focus', on);
        tl.setAttribute('aria-selected', on ? 'true' : 'false');
      }
    }
  }

  const cur = () => {
    const row = rows[r];
    if (!row) return null;
    const i = Math.max(0, Math.min(row.entries.length - 1, foc.get(row.id) || 0));
    return { row, i, entry: row.entries[i] };
  };

  function announce() { const c = cur(); if (c && onFocus) onFocus(c.entry, c.row); }

  function focusAt(ri, i) {
    if (!rows.length) return;
    r = Math.max(0, Math.min(rows.length - 1, ri));
    const row = rows[r];
    foc.set(row.id, Math.max(0, Math.min(row.entries.length - 1, i)));
    layout(); announce();
  }

  function moveRow(d) {
    const nr = r + d;
    if (nr < 0) { onExit(); return; }
    if (nr >= rows.length) return;
    focusAt(nr, foc.get(rows[nr].id) || 0);
  }
  function moveTile(d) { const c = cur(); if (c) focusAt(r, c.i + d); }

  function activate() { const c = cur(); if (c) onActivate(c.entry, c.row); }
  function menu(at) {
    const c = cur();
    if (!c || !c.entry.game) return;
    const nd = nodes.get(c.row.id), tl = nd && nd.tiles.get(c.i);
    onMenu(c.entry.game, at ? { at } : { anchor: tl ? tl.querySelector('.wt-in') : null });
  }

  // mouse: a click on the focused tile does what Enter does, a click on another one focuses it; right click = the game menu
  const hit = (e) => {
    const b = e.target.closest('.wtile'), rowEl = e.target.closest('.hr-row');
    if (!b || !rowEl) return null;
    const ri = rows.findIndex((x) => x.id === rowEl.dataset.id);
    return ri < 0 ? null : { ri, i: +b.dataset.i };
  };
  el.addEventListener('click', (e) => { const x = hit(e); if (!x) return; if (x.ri === r && x.i === (foc.get(rows[r].id) || 0)) activate(); else focusAt(x.ri, x.i); });
  el.addEventListener('dblclick', (e) => { const x = hit(e); if (x) { focusAt(x.ri, x.i); activate(); } });
  el.addEventListener('contextmenu', (e) => { const x = hit(e); if (!x) return; e.preventDefault(); focusAt(x.ri, x.i); menu({ x: e.clientX, y: e.clientY }); });

  return {
    el,
    /** Rebuild the data (library, settings or recommendations changed). Returns how many rows there are. */
    refresh() { const n = collect(); layout(); return n; },
    /** Take the focus: the row `id` when it exists, else the one used last. Returns false when there is nothing to show. */
    enter(id) {
      if (!collect()) { layout(); return false; }
      const k = id ? rows.findIndex((x) => x.id === id) : -1;
      if (k >= 0) r = k;
      layout(); announce();
      return true;
    },
    count: () => rows.length,
    focusedGame: () => { const c = cur(); return c && c.entry.game || null; },
    command(cmd) {
      switch (cmd) {
        case 'left': moveTile(-1); return true;
        case 'right': moveTile(1); return true;
        case 'up': moveRow(-1); return true;
        case 'down': moveRow(1); return true;
        case 'pageLeft': moveTile(-VIS); return true;
        case 'pageRight': moveTile(VIS); return true;
        case 'first': focusAt(r, 0); return true;
        case 'last': { const c = cur(); if (c) focusAt(r, c.row.entries.length - 1); return true; }
        case 'accept': activate(); return true;
        case 'menu': menu(); return true;
        case 'back': onExit(); return true;
        default: return false;
      }
    },
    /** Mouse wheel: one step. Horizontal wheel moves along the row, the vertical one between rows. */
    wheel(dir, e) { if (e && Math.abs(e.deltaX) > Math.abs(e.deltaY)) moveTile(dir); else moveRow(dir); },
  };
}
