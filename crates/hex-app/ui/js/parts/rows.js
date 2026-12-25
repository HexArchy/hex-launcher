// The PS5-style row list shared by Settings and the game "Управление игрой" screen: keyed rows that are patched in place
// (switches animate, focus survives live updates). Row: { key, kind, label, desc, value, thumb (picture; `letter` stands in until there is one, the mark of a `lead` for one that does not load) | lead (launcher id) | avatar (Steam account), on, chev, sub, bar, run }.
// kinds: tile (a small tile with an `icon`; only at the start of a list, COLS in a row, the list is a grid then) | nav | action | item (focusable text, does nothing) | toggle | radio | account | info (not focusable) | card (what the page is about: picture, label, desc; not focusable) | head (section title, not focusable) | block (an element of the page's own, `node`, always the same one; not focusable).
// An action says more with `chev` (it lets choose: a menu, a field), `danger` (it takes something away, after a question) or `locked` (it asks for the PIN first).
import { h, ico, enter, softTop, reducedMotion } from '../dom.js';
import { t } from '../i18n.js';
import { launcherMark } from './launchermark.js';
import { avatarEl } from '../steam.js';
import { reveal } from '../nav.js';
import { backFromMenu } from '../state.js';
import { unitPx } from '../scale.js';

/** What the right edge of a row says it does. One look each, everywhere: ui-rules.md "The grid". */
const endOf = (r) => (r.locked ? 'lock' : r.danger ? 'bin' : r.kind === 'nav' || r.open != null ? 'page' : r.chev || (r.kind === 'account' && r.menu) ? 'choice' : '');
const MARK = { lock: 'lock', bin: 'bin', page: 'chevron', choice: 'chevron' };

const COLS = 4;   // tiles in a row (css/settings.css .st-list.tiled)
const focusable = (r) => r.kind !== 'block' && r.kind !== 'info' && r.kind !== 'card' && r.kind !== 'status' && r.kind !== 'head';

/** What takes something away for good stands last, under its own heading, and names what goes. The question behind it has "Cancel" first. */
export const awayRows = (rows, label = t('mg.remove')) => [{ key: 'h-away', kind: 'head', label }, ...rows.map((r) => ({ kind: 'action', danger: true, ...r }))];

let filter = null;
/** Rows left out everywhere. The public demo uses it for what a web page cannot do (site/demo/demo/pc.js). */
export const filterRows = (fn) => { filter = fn; };
export const leftRows = (rows) => (filter ? filter(rows) : rows);

const noPic = new Set();   // pictures that did not load

export function createRows(list) {
  let rows = [], fIdx = [], fi = 0, sig = '', tiles = 0, col = 0;   // tiles: how many the list starts with; col: the column to return to
  const els = new Map();   // key -> element
  let want = null;   // the row to stand on when it comes: the screen is back from the menu
  let held = null, place = null;   // the key in focus and the page it is on: rows that arrive later above it do not move the focus. The first row of a page nobody has moved on is not held: what comes above it is the new first one

  const rowOf = (el) => rows.find((x) => x.key === el.dataset.key);
  const focusKeyIdx = (key) => fIdx.findIndex((x) => rows[x].key === key);

  function build() {
    const el = h('button', { class: 'st-row ringable', type: 'button' },
      h('span', { class: 'st-lead' }), h('span', { class: 'st-tx' }, h('span', { class: 'st-l' }), h('span', { class: 'st-d' })),
      h('span', { class: 'st-more', 'aria-hidden': 'true' }, ico('dots')), h('span', { class: 'st-mk', 'aria-hidden': 'true' }), h('span', { class: 'st-v' }), h('span', { class: 'sw' }, h('i')), h('span', { class: 'st-ck' }, ico('check')), h('span', { class: 'st-go' }),
      h('span', { class: 'st-bar' }, h('i')));
    el.addEventListener('click', () => { const i = focusKeyIdx(el.dataset.key); if (i >= 0) { fi = i; paint(); } const rr = rowOf(el); rr && rr.run && rr.run(); });
    el.querySelector('.st-more').addEventListener('click', (e) => { e.stopPropagation(); const i = focusKeyIdx(el.dataset.key); if (i >= 0) { fi = i; paint(); } const rr = rowOf(el); rr && rr.more && rr.more(); });
    const take = () => { const i = focusKeyIdx(el.dataset.key); if (i >= 0 && i !== fi) { fi = i; paint(); } };
    el.addEventListener('pointerenter', take);
    el.addEventListener('focus', take);   // Tab moves the same mark as the arrows
    return el;
  }

  /** A picture; with a `lead` its mark takes the place when it does not load. */
  function thumbOf(el, r) {
    const img = h('img', { class: 'st-thumb', src: r.thumb, alt: '', draggable: 'false', loading: 'lazy', decoding: 'async', dataset: { shape: r.shape || '' } });
    if (r.lead) img.addEventListener('error', () => { noPic.add(r.thumb); const now = rowOf(el); if (now) fill(el, now); });
    return img;
  }
  function fill(el, r) {
    if (r.lead && noPic.has(r.thumb)) r = { ...r, thumb: null };
    el.dataset.key = r.key;
    el.dataset.kind = r.kind;
    el.classList.toggle('sub', !!r.sub);
    el.classList.toggle('sub2', r.sub === 2);   // a second level (Settings > Launchers > Third-party > Minecraft > ...)
    el.classList.toggle('open', !!r.open);
    const label = el.querySelector('.st-l');
    label.textContent = r.label || '';
    if (r.lang) label.lang = r.lang; else label.removeAttribute('lang');   // the label is in another language than the page
    const d = el.querySelector('.st-d'); d.textContent = r.desc || ''; d.hidden = !r.desc;
    const lead = el.querySelector('.st-lead');
    const leadKey = r.thumb ? 'img:' + r.thumb : r.letter ? 'ph:' + r.letter : r.icon ? 'ic:' + r.icon : r.lead || (r.avatar ? 'av:' + r.avatar.steamId + ':' + (r.avatar.avatar ? r.avatar.avatar.length : 0) : '');
    if (leadKey && lead.dataset.src !== leadKey) { lead.replaceChildren(r.thumb ? r.thumb === 'none' ? h('span', { class: 'st-thumb', dataset: { shape: r.shape || '' } }) : thumbOf(el, r) : r.letter ? h('span', { class: 'st-thumb ph', 'aria-hidden': 'true', dataset: { shape: r.shape || '' } }, r.letter) : r.icon ? ico(r.icon) : r.avatar ? avatarEl(r.avatar) : launcherMark(r.lead)); lead.dataset.src = leadKey; }
    lead.hidden = !leadKey;
    const mk = el.querySelector('.st-mk'), mkKey = r.mark ? r.mark.steamId || r.mark : '';   // whose value it is: a launcher id or an account
    if (mkKey !== (mk.dataset.src || '')) { mk.dataset.src = mkKey; mk.replaceChildren(...(mkKey ? [r.mark.steamId ? avatarEl(r.mark) : launcherMark(r.mark)] : [])); }
    mk.hidden = !mkKey;
    const v = el.querySelector('.st-v'); v.textContent = r.value || ''; v.hidden = !r.value;
    el.querySelector('.st-more').hidden = !r.more;   // a "…" at the right edge: the row's own menu (also X / the menu key)
    el.querySelector('.sw').hidden = r.kind !== 'toggle';
    el.querySelector('.sw').classList.toggle('on', !!r.on);
    el.querySelector('.st-ck').hidden = !(r.kind === 'radio' && r.on);
    const go = el.querySelector('.st-go'), end = endOf(r);
    if (el.dataset.end !== end) { el.dataset.end = end; go.replaceChildren(...(end ? [ico(MARK[end])] : [])); }
    go.hidden = !end;
    const bar = el.querySelector('.st-bar'); bar.hidden = r.bar == null;
    if (r.bar != null) bar.firstChild.style.transform = `scaleX(${r.bar})`;
    // a plain row is a button; only a switch and a choice carry a state
    if (r.kind === 'toggle' || r.kind === 'radio') { el.setAttribute('role', r.kind === 'toggle' ? 'switch' : 'radio'); el.setAttribute('aria-checked', String(!!r.on)); }
    else { el.removeAttribute('role'); el.removeAttribute('aria-checked'); }
    if (r.open != null) el.setAttribute('aria-expanded', String(!!r.open)); else el.removeAttribute('aria-expanded');
  }

  function paint() {
    const cur = fIdx[fi];
    rows.forEach((r, i) => { const el = els.get(r.key); if (el && focusable(r)) el.classList.toggle('on', i === cur); });
    const sel = rows[cur] && els.get(rows[cur].key);
    held = rows[cur] ? rows[cur].key : null;
    if (sel) reveal(sel);
  }

  softTop(list);
  // Rows below the edge with none lying across it look like the end of the page: the small arrow of Home says that it goes on. It stands beside the list, not in it.
  const below = h('button', { class: 'peek st-below off', type: 'button', tabindex: '-1', 'aria-hidden': 'true', onclick: () => list.scrollBy({ top: list.clientHeight * .8, behavior: reducedMotion() ? 'auto' : 'smooth' }) }, ico('chevron'));
  let looks = 0;
  const lookBelow = () => {
    looks ||= requestAnimationFrame(() => {
      looks = 0;
      const last = list.lastElementChild, edge = list.scrollTop + list.clientHeight, u = unitPx();
      const seen = (e) => e.offsetTop < edge - (e.classList.contains('st-row') ? 55 : 25) * u, on = (e) => e.offsetTop + e.offsetHeight > edge - 20 * u;   // some of its words are in sight; it reaches over the edge
      const more = !!last && !!list.clientHeight && on(last) && ![...list.children].some((e) => seen(e) && on(e));
      if (more && !below.isConnected) list.after(below);
      below.classList.toggle('off', !more);
    });
  };
  list.addEventListener('scroll', lookBelow, { passive: true });
  addEventListener('resize', lookBelow);
  // a window that became smaller must not leave the row in focus under its edge
  addEventListener('resize', () => requestAnimationFrame(() => { const el = list.querySelector('.st-row.on'); if (el && el.getClientRects().length) reveal(el); }));

  return {
    el: (key) => els.get(key),
    get fi() { return fi; },
    set fi(v) { fi = v; held = null; },
    reset() { sig = ''; held = null; const back = backFromMenu(); want = back && back.line; },
    get rows() { return rows; },
    /** Back from the menu, the row to stand on has not come yet. */
    get waiting() { return !!want; },
    /** The focused row. */
    current: () => rows[fIdx[fi]] || null,
    /** Put the focus on a row by key (if it exists). */
    focusKey(key) { const i = focusKeyIdx(key); if (i >= 0) { fi = i; paint(); } },
    /** `scope` names the page: another scope or another set of keys rebuilds the list, otherwise rows are patched in place. */
    render(next, { scope = '', animate = false } = {}) {
      rows = leftRows(next);
      fIdx = rows.map((r, i) => (focusable(r) ? i : -1)).filter((i) => i >= 0);
      const at = scope === place && held && fi > 0 ? focusKeyIdx(held) : -1;
      place = scope;
      fi = at >= 0 ? at : Math.max(0, Math.min(fi, fIdx.length - 1));
      tiles = rows.filter((r) => r.kind === 'tile').length;
      list.classList.toggle('tiled', tiles > 0);
      const nsig = scope + ':' + rows.map((r) => r.key).join(',');
      const same = nsig === sig;
      sig = nsig;
      const nodes = rows.map((r) => {
        let el = same ? els.get(r.key) : null;
        if (r.kind === 'block') { r.node.dataset.key = r.key; return [r.key, r.node]; }
        if (!el) el = r.kind === 'info' ? h('p', { class: 'st-info' }) : r.kind === 'head' ? h('h2', { class: 'st-head' }) : build();
        if (r.kind === 'info' || r.kind === 'head') { el.textContent = r.label; el.classList.toggle('quiet', !!r.quiet); el.classList.toggle('sub', !!r.sub); el.dataset.key = r.key; } else fill(el, r);
        return [r.key, el];
      });
      if (!same) { els.clear(); nodes.forEach(([k, e]) => els.set(k, e)); list.replaceChildren(...nodes.map(([, e]) => e)); if (animate) enter(nodes.map(([k, e]) => (k === 'wait' ? null : e))); }   // the word for waiting comes later, by css
      paint();
      lookBelow();
      if (want && focusKeyIdx(want) >= 0) { fi = focusKeyIdx(want); want = null; paint(); }
    },
    /** Move / accept; false for anything else. */
    command(cmd) {
      want = null;
      if (!fIdx.length) return ['up', 'down', 'first', 'last', 'pageLeft', 'pageRight', 'accept'].includes(cmd);   // a page that is still loading
      if (tiles && (cmd === 'up' || cmd === 'down' || cmd === 'left' || cmd === 'right' || cmd === 'pageRight')) {
        const last = Math.floor((tiles - 1) / COLS) * COLS;   // where the last row of tiles starts
        if (fi < tiles) {
          col = fi % COLS;
          if (cmd === 'left') fi -= col ? 1 : 0;
          else if (cmd === 'right') fi += col < COLS - 1 && fi < tiles - 1 ? 1 : 0;
          else if (cmd === 'pageRight') fi = Math.min(tiles, fIdx.length - 1);
          else if (cmd === 'up') fi = fi >= COLS ? fi - COLS : tiles < fIdx.length ? fIdx.length - 1 : fi;   // round only to rows below the tiles
          else fi = fi < last ? Math.min(fi + COLS, tiles - 1) : tiles < fIdx.length ? tiles : fi;
          paint(); return true;
        }
        if (cmd === 'up' && fi === tiles) { fi = Math.min(last + col, tiles - 1); paint(); return true; }
        if (cmd === 'down' && fi === fIdx.length - 1) { fi = col; paint(); return true; }
      }
      if (cmd === 'up') { fi = (fi + fIdx.length - 1) % fIdx.length; paint(); }
      else if (cmd === 'down') { fi = (fi + 1) % fIdx.length; paint(); }
      else if (cmd === 'first') { fi = 0; paint(); }
      else if (cmd === 'last') { fi = fIdx.length - 1; paint(); }
      else if (cmd === 'pageLeft') { fi = Math.max(0, fi - 5); paint(); }
      else if (cmd === 'pageRight') { fi = Math.min(fIdx.length - 1, fi + 5); paint(); }
      else if (cmd === 'accept') { const r = rows[fIdx[fi]]; r && r.run && r.run(); }
      else if (cmd === 'menu') { const r = rows[fIdx[fi]]; if (!r || !r.more) return false; r.more(); }
      else return false;
      return true;
    },
  };
}
