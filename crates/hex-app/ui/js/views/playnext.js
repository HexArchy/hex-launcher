// "Play next": the first page of "What to play?" (whatplay.js mounts it). One row of big tiles in the user's order; under it the game in focus
// with two buttons, Play (or Install) and Remove. Moving: the menu button (X) picks a tile up and the arrows carry it, or a mouse drags it.
import { h } from '../dom.js';
import { state, gameById, isAway } from '../state.js';
import { midSentence, t } from '../i18n.js';
import { fillFace } from '../parts/art.js';
import { playLabel } from '../parts/gameblock.js';
import { fmtLastPlayed } from '../util.js';
import { unitPx, columns } from '../scale.js';
import { moved } from '../homeprefs.js';
import { nextGames, placeNext, removeNext } from '../playnext.js';

const STEP = 354, GAP = 24;   // tile with its gap in design units (css/whatplay.css)
const fits = () => columns(STEP, GAP);   // tiles between the margins: six on a 16:9 screen

/** `start(id)` plays or installs; `changed()` runs after the focus or the list changed; `on()` tells whether the page is the one shown. */
export function createNextPage({ start, changed, on }) {
  const strip = h('div', { class: 'nx-strip', role: 'list' });
  const at = h('div', { class: 'nx-at' }), name = h('div', { class: 'nx-t' }), line = h('div', { class: 'nx-w' });
  const go = h('button', { class: 'play ringable', type: 'button', onclick: () => ids[k] && start(ids[k]) });
  const no = h('button', { class: 'wp-no ringable', type: 'button', onclick: () => ids[k] && removeNext(ids[k]) }, t('nx.remove'));
  const el = h('div', { class: 'nx', hidden: true }, strip, h('div', { class: 'nx-info' }, at, name, line, h('div', { class: 'wp-btns' }, go, no)));

  const tiles = new Map();   // id -> { el, art }
  let ids = [], k = 0, zone = '', b = 0, scroll = 0;   // zone: tile | btn | '' (the focus is on the tabs)
  let moving = false, drag = null, waiting = null;     // waiting: the new order while the backend writes it

  function tile(id) {
    let x = tiles.get(id);
    if (x) return x;
    const g = gameById(id), face = h('span', { class: 'face' });
    fillFace(face, g, { lazy: false, square: true });
    const art = h('button', { class: 'nx-art', type: 'button', dataset: { id }, 'aria-label': g.title, onclick: () => click(id) }, face, h('span', { class: 'wp-ring' }));
    x = { el: h('div', { class: 'nx-tile', role: 'listitem' }, art), art };
    x.el.addEventListener('pointerenter', () => { if (state.input === 'mouse' && !drag && !moving) { k = ids.indexOf(id); zone = 'tile'; paint(false); } });
    x.el.addEventListener('pointerdown', (e) => { if (e.button === 0 && ids.length > 1) drag = { id, x: e.clientX, on: false }; });
    tiles.set(id, x);
    strip.append(x.el);
    return x;
  }
  function click(id) {
    if (moving) { drop(); return; }
    k = ids.indexOf(id); zone = 'tile'; paint();
    start(id);
  }

  function render() {
    const games = nextGames(), have = games.map((g) => g.id), cur = ids[k];
    const keep = waiting && waiting.length === have.length && waiting.every((id) => have.includes(id));
    if (!moving && !(drag && drag.on)) {
      ids = keep ? waiting : have;
      const i = ids.indexOf(cur);
      k = i >= 0 ? i : Math.max(0, Math.min(k, ids.length - 1));
    } else {   // carried while the library changed: only what is gone leaves
      ids = ids.filter((id) => have.includes(id));
      k = Math.max(0, Math.min(k, ids.length - 1));
      if (ids[k] !== cur) { moving = false; drag = null; ids = have; }
    }
    for (const [id, x] of [...tiles]) if (!ids.includes(id)) { x.el.remove(); tiles.delete(id); }
    paint();
  }

  function paint(follow = true) {
    const n = ids.length, carried = moving || (drag && drag.on);
    const fit = fits();
    if (follow) scroll = Math.max(0, Math.min(n - fit, k < scroll ? k : k > scroll + fit - 1 ? k - fit + 1 : scroll));
    strip.style.transform = `translate3d(calc(var(--u) * ${-scroll * STEP}), 0, 0)`;
    ids.forEach((id, i) => {
      const x = tile(id);
      x.el.style.transform = `translate3d(calc(var(--u) * ${i * STEP}), 0, 0)`;
      x.el.classList.toggle('cur', i === k);
      x.el.classList.toggle('out', i < scroll);
      x.art.classList.toggle('focus', i === k && zone === 'tile');
      x.art.tabIndex = -1;
    });
    el.classList.toggle('carry', !!carried);
    const g = gameById(ids[k]);
    if (g) {
      at.textContent = t('nx.at', { n: k + 1, m: n });
      name.textContent = g.title;
      line.textContent = carried ? t('nx.moving') : isAway(g) ? t('emu.away') : !g.installed ? t('info.notInstalled') : g.lastPlayed ? t('wp.why.last', { when: midSentence(fmtLastPlayed(g.lastPlayed)) }) : t('nx.never');
      go.dataset.id = g.id;
      go.replaceChildren(h('span', { class: 'plbl' }, playLabel(g)));
    }
    [go, no].forEach((x, i) => x.classList.toggle('is-focus', zone === 'btn' && b === i));
    changed();
  }

  // ---- order
  const carry = (to) => { to = Math.max(0, Math.min(ids.length - 1, to)); if (to !== k) { ids = moved(ids, k, to); k = to; } paint(); };
  async function drop() {
    const id = ids[k], was = nextGames().map((g) => g.id);
    moving = false;
    if (was.join('|') !== ids.join('|')) {
      const mine = waiting = ids;
      paint();
      const ok = await placeNext(id, ids[k + 1] || null);
      if (waiting === mine) waiting = null;
      if (!ok) render();
      return;
    }
    paint();
  }

  // ---- mouse
  window.addEventListener('pointermove', (e) => {
    if (!drag || !on()) return;
    if (!drag.on) {
      if (Math.abs(e.clientX - drag.x) < 14 * unitPx()) return;
      drag.on = true; k = ids.indexOf(drag.id); zone = 'tile';
    }
    const left = strip.parentElement.getBoundingClientRect().left;
    carry(Math.floor((e.clientX - left) / (STEP * unitPx())) + scroll);
  });
  const endDrag = () => {
    const d = drag; drag = null;
    if (!d || !d.on) return;
    const stop = (ev) => { ev.stopPropagation(); ev.preventDefault(); };   // the click that ends a drag must not start the game
    window.addEventListener('click', stop, true);
    setTimeout(() => window.removeEventListener('click', stop, true), 60);
    drop();
  };
  window.addEventListener('pointerup', endDrag);
  window.addEventListener('pointercancel', endDrag);
  strip.addEventListener('wheel', (e) => {
    const to = Math.max(0, Math.min(ids.length - fits(), scroll + Math.sign(e.deltaY || e.deltaX)));
    if (to !== scroll) { scroll = to; paint(false); }
  }, { passive: true });

  window.addEventListener('resize', () => { if (on()) paint(); });

  return {
    el,
    get moving() { return moving; },
    get game() { return gameById(ids[k]); },
    get count() { return ids.length; },
    render,
    /** Focus on the tiles, or nowhere (the tabs have it). */
    focus(yes) { zone = yes ? 'tile' : ''; paint(); },
    reset() { moving = false; drag = waiting = null; k = b = scroll = 0; zone = 'tile'; ids = []; },
    /** Free the pictures of a closed screen. */
    close() { moving = false; drag = waiting = null; tiles.forEach((x) => x.el.remove()); tiles.clear(); },
    /** False: up from the tiles, the caller has the row above. */
    command(cmd) {
      if (moving) {
        const to = { left: k - 1, right: k + 1, first: 0, last: ids.length - 1, pageLeft: k - 5, pageRight: k + 5 }[cmd];
        if (to !== undefined) carry(to);
        else if (['accept', 'back', 'menu'].includes(cmd)) drop();
        return true;
      }
      const go1 = (i) => { k = Math.max(0, Math.min(ids.length - 1, i)); paint(); return true; };
      switch (cmd) {
        case 'left': if (zone === 'btn') { b = 0; paint(); return true; } return go1(k - 1);
        case 'right': if (zone === 'btn') { b = 1; paint(); return true; } return go1(k + 1);
        case 'first': return go1(0);
        case 'last': return go1(ids.length - 1);
        case 'pageLeft': return go1(k - 5);
        case 'pageRight': return go1(k + 5);
        case 'up': if (zone === 'btn') { zone = 'tile'; paint(); return true; } return false;
        case 'down': if (zone === 'tile') { zone = 'btn'; b = 0; paint(); } return true;
        case 'accept': if (zone === 'btn' && b === 1) no.click(); else if (ids[k]) start(ids[k]); return true;
        case 'menu': if (ids.length > 1) { moving = true; zone = 'tile'; paint(); } return true;
        default: return true;
      }
    },
  };
}
