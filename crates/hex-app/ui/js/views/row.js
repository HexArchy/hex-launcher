// The PS5 tile row. The focused tile is parked at the left margin and grows to FOCUS px; the row slides under it (transform only).
import { h, ico } from '../dom.js';
import { SPECIAL_LIB } from '../state.js';
import { fillFace } from '../parts/art.js';
import { t } from '../i18n.js';
import { dragSteps } from '../parts/dragscroll.js';
import { unitPx } from '../scale.js';
import { placed } from './grid.js';

export const MARGIN = 230, FOCUS = 240, SMALL_PX = 152, PITCH = 170;
const FIRST_AFTER = MARGIN + FOCUS + 30;           // left edge of the first neighbour
const BEFORE_X = MARGIN - 30 - SMALL_PX;           // left edge of the tile just before the focused one
const SMALL = SMALL_PX / FOCUS;
/** What a tile shows: another name or picture draws it again. */
const shows = (e) => (e.game ? [e.game.title, e.game.square || e.game.cover].join('|') : '');

export function createRow({ onPick, onActivate, onMenu }) {
  const el = h('div', { class: 'row', role: 'listbox', 'aria-label': t('home.games') });
  el.style.setProperty('--small', SMALL);
  // The row slides as ONE layer: a tile sits at i * PITCH plus an offset for its role (before / focused / after), the track moves by -focus * PITCH.
  // So a focus move animates the track and two tiles, not all of them.
  // Every tile stays in the page: 12 as a rule (HOME_GAMES and the library), 22 with every pin used. The way back to the first one then shows no tile without its picture.
  let track = null;
  const newTrack = () => { if (track) track.remove(); track = h('div', { class: 'track' }); el.append(track); };
  newTrack();
  const nodes = new Map();   // index -> tile element, one for every entry
  let entries = [], _focus = 0;

  const OFF_BEFORE = BEFORE_X + PITCH, OFF_AFTER = FIRST_AFTER - PITCH;   // role offsets in track space (see above)
  const tr = (i, f) => `translate3d(calc(var(--u) * ${i * PITCH + (i === f ? MARGIN : i < f ? OFF_BEFORE : OFF_AFTER)}), 0, 0)`;

  function make(i) {
    const e = entries[i];
    const glass = e.id === SPECIAL_LIB;
    const label = glass ? t('tile.library') : e.game.title;
    const face = h('span', { class: 'face' });
    if (glass) face.append(ico('grid'));
    else fillFace(face, e.game, { square: true });
    return h('button', { class: 'tile' + (glass ? ' glass' : ''), type: 'button', role: 'option', 'aria-label': label, tabindex: '-1', dataset: { i } },
      h('span', { class: 'in' }, face, h('span', { class: 'ring' }, h('span', { class: 'ring-in' }, h('i')))));
  }

  /** Replace the entries (after a tab change or a library update). */
  function setEntries(list, f, { keep = false } = {}) {
    entries = list;
    if (!keep) { nodes.clear(); newTrack(); }   // a new track: no slide from the old position
    else {
      const byId = new Map([...nodes.values()].map((n) => [n.dataset.id, n]));   // a moved game takes its tile along, so it slides instead of being redrawn
      nodes.clear();
      entries.forEach((e, i) => { const n = byId.get(e.id); if (n) { byId.delete(e.id); n.dataset.i = i; nodes.set(i, n); } });
      for (const n of byId.values()) n.remove();
      for (const [i, n] of [...nodes]) { if (!entries[i] || n.dataset.id !== entries[i].id || n._shows !== shows(entries[i])) { n.remove(); nodes.delete(i); } }
    }
    layout(f);
  }

  function layout(f) {
    _focus = f;
    track.style.transform = `translate3d(calc(var(--u) * ${-f * PITCH}), 0, 0)`;
    for (let i = 0; i < entries.length; i++) {
      let n = nodes.get(i);
      if (!n) {
        n = make(i);
        n.dataset.id = entries[i].id;
        n._shows = shows(entries[i]);
        n._tr = n.style.transform = tr(i, f);
        nodes.set(i, n);
        track.append(n);
      } else { const x = tr(i, f); if (n._tr !== x) { n._tr = x; n.style.transform = x; } }
      n.classList.toggle('focus', i === f);
      n.setAttribute('aria-selected', i === f ? 'true' : 'false');
      placed(n, i, entries.length);
      n.style.zIndex = i === f ? 2 : 1;
    }
  }

  // mouse drag along the row moves the focus tile by tile (the row is moved by script, there is nothing to scroll natively)
  dragSteps(el, { pitch: () => PITCH * unitPx(), step: (d) => { const n = Math.max(0, Math.min(entries.length - 1, _focus + d)); if (n !== _focus) onPick(n, false); } });

  const idxOf = (tg) => { const b = tg.closest('.tile'); return b ? +b.dataset.i : -1; };
  // The first click slides the row: under the second one lies another tile, or none. A double click means the tile it began on.
  let begun = -1;
  el.addEventListener('click', (e) => {
    if (e.detail > 1) return;
    const i = idxOf(e.target);
    begun = i === _focus ? -1 : i;   // the big tile has started with the first click
    if (i >= 0) onPick(i, true);
  });
  el.addEventListener('dblclick', () => { if (begun >= 0) onActivate(begun); begun = -1; });
  el.addEventListener('contextmenu', (e) => { const i = idxOf(e.target); if (i >= 0) { e.preventDefault(); onMenu(i, e); } });

  return { el, setEntries, layout, count: () => entries.length };
}
