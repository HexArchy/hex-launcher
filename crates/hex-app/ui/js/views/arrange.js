// "Arrange Home" (Settings > Home): the pinned games and the rows of Home, switched and reordered next to a small live picture of the result.
// Moving: the menu button (X) and the arrows, or a mouse drag.
import { h, ico } from '../dom.js';
import { state, set, subscribe, homeGames, homeRowConfig, homeRowGames, pinnedGames, isColRow, isAddonRow, extraRow } from '../state.js';
import { saveRows, savePinOrder, toggleRow, togglePin, moved } from '../homeprefs.js';
import { patchSettings } from '../actions.js';
import { createRows } from '../parts/rows.js';
import { openMenu } from '../parts/menu.js';
import { fillFace, rowPicture, onLostPicture } from '../parts/art.js';
import { rowLabel } from './homerows.js';
import { unitPx } from '../scale.js';
import { originName } from '../util.js';
import { t, numbered } from '../i18n.js';

let from = null;
export const openArrange = (origin = null) => { from = origin; set({ overlay: 'arrange' }); };

const TOP_FIT = 9, PITCH = 96, GROWN = 74, ROW_TILES = 5, ROW_H = 214, SHOWN = 4;   // the picture: tiles of Home that fit, their pitch, what the large one takes more; tiles of a row, row pitch in design units, rows that fit

export function mountArrange(root) {
  const back = h('button', { class: 'st-back ringable', type: 'button', 'aria-label': t('set.back'), onclick: () => leave() }, ico('back'));
  const list = h('div', { class: 'st-list', role: 'list' });
  const top = h('div', { class: 'ar-top' }), rowsBox = h('div', { class: 'ar-rows' });
  root.append(back, h('h1', { class: 'st-title' }, t('set.cat.home')), list,
    h('div', { class: 'ar-prev', 'aria-hidden': 'true' }, h('p', { class: 'ar-cap' }, t('set.h.preview')), h('div', { class: 'ar-screen' }, top, h('div', { class: 'ar-view' }, rowsBox))));
  const rl = createRows(list);
  onLostPicture(list, () => render());

  let moving = null;   // key of the row being moved with the arrows
  let follow = null;   // key the focus stays on while the list is rebuilt (a save renders twice)

  const leave = () => { moving = null; set({ overlay: from ? 'settings' : null, ...(from ? { settingsPage: 'home' } : {}) }); };

  // ---- order: pins and rows are two groups, a row never leaves its own
  const groupOf = (key) => {
    if (!key) return null;
    if (key.startsWith('pin-')) return { pre: 'pin-', ids: pinnedGames().map((g) => g.id), save: savePinOrder };
    if (key.startsWith('hr-')) { const cfg = homeRowConfig(); return { pre: 'hr-', ids: cfg.map((r) => r.id), save: (ids) => saveRows(ids.map((id) => cfg.find((r) => r.id === id))) }; }
    return null;
  };
  function move(key, to) {
    const g = groupOf(key), i = g ? g.ids.indexOf(key.slice(g.pre.length)) : -1;
    to = g ? Math.max(0, Math.min(g.ids.length - 1, to(i))) : -1;
    if (i < 0 || to === i) return;
    follow = key;
    g.save(moved(g.ids, i, to));
  }
  function startMove(key) {
    const g = groupOf(key);
    if (!g || g.ids.length < 2) return false;
    moving = follow = key; render();
    return true;
  }

  function pinMenu(g) {
    const key = 'pin-' + g.id;
    openMenu(rl.el(key), [...(pinnedGames().length > 1 ? [{ label: t('set.h.move'), run: () => startMove(key) }] : []), { label: t('menu.unpin'), run: () => togglePin(g.id) }], { title: g.title, align: 'right' });
  }
  function resetMenu() {
    openMenu(rl.el('reset'), [
      { label: t('ask.cancel'), run: () => {} },
      { label: t('set.h.resetRows'), run: () => patchSettings({ homeRows: [] }) },
      ...(pinnedGames().length ? [{ label: t('set.h.resetAll'), run: () => patchSettings({ homeRows: [], homePins: [] }) }] : []),
    ], { title: t('set.h.reset') + '?', align: 'right' });
  }

  function describe(id, n) {
    const x = extraRow(id);
    if (x && x.hint) return x.hint;
    const kind = isColRow(id) ? t('set.h.col') + '  ·  ' : isAddonRow(id) ? t('set.h.fromAddon') + '  ·  ' : '';
    return kind + (n ? numbered('u.game', n) : t('set.h.empty'));
  }

  const rowRows = (mark, done) => {
    const cfg = homeRowConfig();
    if (!cfg.length) return [{ key: 'norows', kind: 'info', quiet: true, label: t('set.h.noRows') }];
    return [{ key: 'intro', kind: 'info', quiet: true, label: t('set.h.intro', { l: t('home.libraryTitle'), b: t('set.h.move') }) },
      ...cfg.map((c) => mark({ key: 'hr-' + c.id, kind: 'toggle', on: c.on, label: rowLabel(c.id), desc: describe(c.id, homeRowGames(c.id).length), run: done(() => toggleRow(c.id)) }))];
  };
  function rows() {
    const mark = (r) => (moving === r.key ? { ...r, value: t('set.h.move') } : r);   // the hint bar says how
    const done = (fn) => () => { if (moving) { moving = null; render(); } else fn(); };
    const pins = pinnedGames();
    return [
      { key: 'h-pins', kind: 'head', label: t('set.h.pins') },
      ...(pins.length ? pins.map((g) => mark({ key: 'pin-' + g.id, kind: 'action', chev: true, lead: g.source, ...rowPicture(g), label: g.title, desc: originName(g), run: done(() => pinMenu(g)) }))
        : [{ key: 'nopins', kind: 'info', quiet: true, label: t('set.h.noPins') }]),
      { key: 'h-rows', kind: 'head', label: t('set.h.rows') },
      ...rowRows(mark, done),
      ...(pins.length || (state.settings.homeRows || []).length ? [{ key: 'reset', kind: 'action', danger: true, label: t('set.h.reset'), run: done(resetMenu) }] : []),
    ];
  }

  // ---- the picture: tiles and rows keep their element, so a new order slides (transform only)
  const tiles = new Map(), strips = new Map();
  const lib = h('span', { class: 'ar-tile sq lib' }, h('span', { class: 'face' }, ico('grid')));
  top.append(lib);
  function tile(cls, g) {
    const face = h('span', { class: 'face' });
    fillFace(face, g, { square: cls === 'sq' });
    return h('span', { class: 'ar-tile ' + cls }, face);
  }
  function prune(map, live) { for (const [k, x] of [...map]) if (!live.has(k)) { x.el.remove(); map.delete(k); } }

  /** The tiles of Home as they are there: all of them, the library right behind the last one, and the row slides to the large tile. That is the first
   *  one; the library while the rows are chosen and at least one is on, for they open from there; a pinned game that would be out of the picture. */
  function paintPreview() {
    const games = homeGames(), pins = new Set(pinnedGames().map((g) => g.id));
    const cur = (rl.current() || {}).key || '', pin = cur.startsWith('pin-') ? games.findIndex((g) => 'pin-' + g.id === cur) : 0;
    const on = homeRowConfig().filter((r) => r.on).map((r) => ({ id: r.id, games: homeRowGames(r.id).slice(0, ROW_TILES) })).filter((r) => r.games.length);
    const large = cur.startsWith('hr-') && on.length ? games.length : pin >= TOP_FIT ? pin : 0;
    const place = (el, i) => { el.classList.toggle('first', i === large); el.style.transform = `translate3d(calc(var(--u) * ${(i - large) * PITCH + (i > large ? GROWN : 0)}), 0, 0)`; };
    prune(tiles, new Set(games.map((g) => g.id)));
    place(lib, games.length);
    games.forEach((g, i) => {
      let x = tiles.get(g.id);
      if (!x) { x = { el: tile('sq', g) }; tiles.set(g.id, x); top.append(x.el); }
      x.el.classList.toggle('pin', pins.has(g.id));
      place(x.el, i);
    });

    prune(strips, new Set(on.map((r) => r.id)));
    const at = on.findIndex((r) => 'hr-' + r.id === cur);
    on.forEach((r, i) => {
      const sig = r.games.map((g) => g.id).join('|');
      let x = strips.get(r.id);
      if (x && x.sig !== sig) { x.el.remove(); x = null; }
      if (!x) { x = { sig, el: h('div', { class: 'ar-row' }, h('b', null, rowLabel(r.id)), h('div', { class: 'ar-strip' }, r.games.map((g) => tile('wide', g)))) }; strips.set(r.id, x); rowsBox.append(x.el); }
      x.el.style.transform = `translate3d(0, calc(var(--u) * ${i * ROW_H}), 0)`;
      x.el.classList.toggle('cur', i === at);
    });
    const first = Math.max(0, Math.min(on.length - SHOWN, at - SHOWN + 1));
    rowsBox.style.transform = `translate3d(0, calc(var(--u) * ${-first * ROW_H}), 0)`;
  }

  function render(animate = false) {
    root.classList.toggle('moving', !!moving);
    rl.render(rows(), { scope: 'arrange', animate });
    if (follow) rl.focusKey(follow);
    paintPreview();
  }

  // ---- mouse drag inside a group
  let drag = null;
  const mates = (pre) => [...list.querySelectorAll('.st-row')].filter((e) => e.dataset.key.startsWith(pre));
  list.addEventListener('pointerdown', (e) => {
    const el = e.button === 0 && e.target.closest('.st-row'), g = el && groupOf(el.dataset.key);
    if (g && g.ids.length > 1) drag = { key: el.dataset.key, g, x: e.clientX, y: e.clientY, on: false, el, to: null };
  });
  window.addEventListener('pointermove', (e) => {
    if (!drag) return;
    if (!drag.on) { if (Math.hypot(e.clientX - drag.x, e.clientY - drag.y) < 14 * unitPx()) return; drag.on = true; drag.el.classList.add('dragging'); }
    const els = mates(drag.g.pre), boxes = els.map((x) => x.getBoundingClientRect());
    const k = boxes.findIndex((b) => e.clientY < b.top + b.height / 2);
    els.forEach((x, i) => { x.classList.toggle('drop-before', i === k); x.classList.toggle('drop-after', k < 0 && i === els.length - 1); });
    drag.to = k < 0 ? els.length : k;
  });
  const endDrag = (e) => {
    const d = drag; drag = null;
    if (!d) return;
    mates(d.g.pre).forEach((x) => x.classList.remove('dragging', 'drop-before', 'drop-after'));
    if (!d.on || d.to == null || e.type === 'pointercancel') return;
    const stop = (ev) => { ev.stopPropagation(); ev.preventDefault(); };   // the click that ends a drag must not flip the switch
    window.addEventListener('click', stop, true);
    setTimeout(() => window.removeEventListener('click', stop, true), 60);
    moving = null;
    move(d.key, (i) => (d.to > i ? d.to - 1 : d.to));
  };
  window.addEventListener('pointerup', endDrag);
  window.addEventListener('pointercancel', endDrag);

  subscribe((keys) => {
    if (keys.has('overlay')) {
      const on = state.overlay === 'arrange';
      root.hidden = !on;
      if (on) {
        moving = follow = drag = null; rl.fi = 0; rl.reset(); render(true);
        requestAnimationFrame(() => root.classList.add('shown'));
      } else {
        root.classList.remove('shown');
        prune(tiles, new Set()); prune(strips, new Set());   // no pictures kept for a closed screen
      }
    } else if (state.overlay === 'arrange' && ['settings', 'libVer', 'addonSections'].some((k) => keys.has(k))) render();
  });

  return {
    here: () => !moving && {},
    command(cmd) {
      if (moving) {
        const step = { up: (i) => i - 1, down: (i) => i + 1, first: () => 0, last: () => 1e3, pageLeft: (i) => i - 5, pageRight: (i) => i + 5 }[cmd];
        if (step) move(moving, step);
        else if (cmd === 'accept' || cmd === 'back' || cmd === 'menu') { moving = null; render(); }
        return true;
      }
      follow = null;
      if (cmd === 'menu') { startMove((rl.current() || {}).key); return true; }
      if (rl.current() && rl.command(cmd)) { paintPreview(); return true; }   // with no pins and no rows there is nothing to focus
      if (cmd === 'back') leave();
      return true;
    },
  };
}
