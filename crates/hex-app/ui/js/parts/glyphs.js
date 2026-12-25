// Button glyphs for the hint bar and the on-screen keyboard. Pad glyphs are SVG so the letters sit exactly in the middle; key caps are HTML.
import { h, ico } from '../dom.js';
import { t, IS_MAC } from '../i18n.js';
import { state } from '../state.js';
import { padName } from '../padlogic.js';

const NS = 'http://www.w3.org/2000/svg';

// pad labels per kind; face buttons go by position (standard mapping: 0 bottom, 1 right, 2 left, 3 top)
const FACE = {
  xbox: { accept: 'A', back: 'B', menu: 'X', search: 'Y' },
  generic: { accept: 'A', back: 'B', menu: 'X', search: 'Y' },
  switch: { accept: 'B', back: 'A', menu: 'Y', search: 'X' },   // Nintendo labels the same positions the other way round
  ps: { accept: 'cross', back: 'circle', menu: 'square', search: 'triangle' },
};
const SHOULDER = { ps: { undo: ['L3'], tabs: ['L1', 'R1'], page: ['L2', 'R2'] }, switch: { undo: ['L3'], tabs: ['L', 'R'], page: ['ZL', 'ZR'] }, xbox: { undo: ['L3'], tabs: ['LB', 'RB'], page: ['LT', 'RT'] }, generic: { undo: ['L3'], tabs: ['LB', 'RB'], page: ['LT', 'RT'] } };
const EXTRA = { move: [{ ico: 'dpad' }], filters: [{ ico: 'viewkey' }], settings: [{ ico: 'startkey' }], scroll: [{ txt: 'RS' }], system: [{ txt: 'R3' }], sides: [{ txt: '←→' }], updown: [{ txt: '↑↓' }] };
const KEY = {
  undo: ['Ctrl Z'], card: ['Ctrl J'], accept: ['Enter'], back: ['Esc'], menu: ['Shift F10'], search: ['Ctrl F'], tabs: ['Ctrl ←→'], page: ['PgUp PgDn'], filters: ['F2'], settings: ['Ctrl ,'], system: ['F10'],
  move: ['←↑↓→'], sides: ['←→'], updown: ['↑↓'], scroll: ['Wheel'],
};
if (IS_MAC) Object.assign(KEY, { undo: ['⌘ Z'], card: ['⌘ J'], accept: ['⏎'], back: ['esc'], menu: ['⌘ ⏎'], search: ['⌘ F'], tabs: ['⌘ ←→'], filters: ['⌥ ⌘ F'], settings: ['⌃ ,'], system: ['⇧ ⌘ M'] });

function svg(w, kids, cls) {
  const s = document.createElementNS(NS, 'svg');
  s.setAttribute('viewBox', `0 0 ${w} 40`);
  s.setAttribute('class', 'gl-svg ' + cls);
  s.style.width = `calc(${w} * var(--ut))`;
  s.setAttribute('aria-hidden', 'true');
  for (const k of kids) s.append(k);
  return s;
}
function el(tag, attrs, text) {
  const e = document.createElementNS(NS, tag);
  for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, v);
  if (text != null) e.textContent = text;
  return e;
}
const label = (txt, x) => el('text', { x, y: 20.5, 'text-anchor': 'middle', 'dominant-baseline': 'central', class: 'gl-t' }, txt);

const SHAPES = {   // PlayStation face buttons in a 40x40 box
  cross: () => el('path', { d: 'M12.5 12.5l15 15M27.5 12.5l-15 15', class: 'gl-s' }),
  circle: () => el('circle', { cx: 20, cy: 20, r: 8.5, class: 'gl-s' }),
  square: () => el('rect', { x: 11.5, y: 11.5, width: 17, height: 17, rx: 1.5, class: 'gl-s' }),
  triangle: () => el('path', { d: 'M20 10.5L29.5 27.5H10.5Z', class: 'gl-s', 'stroke-linejoin': 'round' }),
};

function padCap(x) {
  if (x.ico) return h('span', { class: 'gl gl-ico' }, ico(x.ico));
  const txt = x.txt;
  if (SHAPES[txt]) return svg(40, [el('circle', { cx: 20, cy: 20, r: 17.5, class: 'gl-ring' }), SHAPES[txt]()], 'gl-r');
  if (txt.length === 1) return svg(40, [el('circle', { cx: 20, cy: 20, r: 17.5, class: 'gl-ring' }), label(txt, 20)], 'gl-r');
  const w = Math.max(56, 20 * txt.length + 22);
  return svg(w, [el('rect', { x: 1.25, y: 1.25, width: w - 2.5, height: 37.5, rx: 14, class: 'gl-ring' }), label(txt, w / 2)], 'gl-p');
}

/** Buttons to hold together, by what is written on them. */
export const pills = (names) => names.flatMap((txt, i) => {
  const cap = padCap({ txt });
  cap.style.width = '';   // as tall as the place wants, the width follows
  return i ? [h('span', null, '+'), cap] : [cap];
});

/** The mark on the face button that does `id` with "yes" at the bottom, around (x, y): for the drawing of a pad. */
export function faceSign(kind, id, x, y) {
  const txt = FACE[kind][id];
  if (!SHAPES[txt]) return el('text', { x, y: y + 1 }, txt);
  const s = SHAPES[txt]();
  s.setAttribute('class', 'sign');
  s.setAttribute('transform', `translate(${x - 20} ${y - 20})`);
  return s;
}

const IN_TEXT = { cross: '✕', circle: '○', square: '□', triangle: '△' };
/** The same mark inside a sentence, for the pad in use. */
export function faceName(id) {
  if (state.padSwap) id = { accept: 'back', back: 'accept' }[id] || id;
  const txt = FACE[state.padKind][id];
  return IN_TEXT[txt] || txt;
}

const MIDDLE = { ps: ['Create', 'Options'], switch: ['−', '+'] };
/** What is written on the two small buttons beside the middle of the pad in use: { a, b }, left and right. */
export function middleNames() {
  const old = state.padKind === 'ps' && navigator.getGamepads && [...navigator.getGamepads()].some((p) => p && padName(p.id) === 'DualShock 4');
  const [a, b] = old ? ['SHARE', 'OPTIONS'] : MIDDLE[state.padKind] || ['View', 'Menu'];
  return { a, b };
}

function padCaps(id, kind) {
  // "yes" is on the right of this pad: the two buttons trade places, and their marks with them
  if (state.padSwap) id = { accept: 'back', back: 'accept' }[id] || id;
  if (FACE[kind][id]) return [{ txt: FACE[kind][id] }];
  if (id === 'card') id = 'undo';   // L3 goes to the card about a friend (parts/joincard.js) when there is nothing to undo
  if (SHOULDER[kind][id]) return SHOULDER[kind][id].map((txt) => ({ txt }));
  return EXTRA[id] || [{ txt: id }];
}

/** One hint for button `id`. `mode` is 'pad' or 'kbd'; `kind` is the controller family. */
export function hintNode(id, labelKey, mode, kind = 'xbox') {
  const caps = mode === 'pad'
    ? padCaps(id, kind).map(padCap)
    : (KEY[id] || [id]).map((c) => h('span', { class: 'gl gl-key' }, c));
  return h('span', { class: 'hint' }, h('span', { class: 'gls' }, caps), h('span', { class: 'hl' }, t(labelKey)));
}

export const hintNodes = (list, mode, kind) => list.map(([id, key]) => hintNode(id, key, mode, kind));
