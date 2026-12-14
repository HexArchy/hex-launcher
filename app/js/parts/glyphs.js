// Button glyphs for the hint bar and the on-screen keyboard. Pad glyphs are drawn as SVG (circle / pill + centred text, or plain shapes
// for the PlayStation face buttons) so the letters sit exactly in the middle; key caps stay HTML. No console logos, just geometry.
import { h, ico } from '../dom.js';
import { t } from '../i18n.js';

const NS = 'http://www.w3.org/2000/svg';

/** 'ps' | 'xbox' | 'switch' | 'generic' from a Gamepad API id ("054c-0ce6-..." in Firefox, "... Vendor: 054c Product: 0ce6)" in Chromium) and a Rust HID kind hint. */
export function padKindOf(id, hid) {
  const s = String(id || '').toLowerCase();
  const vid = (/vendor:\s*([0-9a-f]{4})/.exec(s) || /^([0-9a-f]{4})-[0-9a-f]{4}/.exec(s) || [])[1];
  if (vid === '054c' || /dualsense|dualshock|playstation|ps[345] controller|sony/.test(s)) return 'ps';
  if (vid === '045e' || /xbox|xinput|microsoft/.test(s)) return 'xbox';
  if (vid === '057e' || /nintendo|switch|joy-?con|pro controller/.test(s)) return 'switch';
  if (/^dual/.test(hid || '')) return 'ps';
  if (hid === 'xbox') return 'xbox';
  return 'generic';
}

// the pad labels per kind: face letters are by position (standard mapping: 0 bottom, 1 right, 2 left, 3 top)
const FACE = {
  xbox: { accept: 'A', back: 'B', menu: 'X', search: 'Y' },
  generic: { accept: 'A', back: 'B', menu: 'X', search: 'Y' },
  switch: { accept: 'B', back: 'A', menu: 'Y', search: 'X' },   // Nintendo labels the same positions the other way round
  ps: { accept: 'cross', back: 'circle', menu: 'square', search: 'triangle' },
};
const SHOULDER = { ps: { tabs: ['L1', 'R1'], page: ['L2', 'R2'] }, switch: { tabs: ['L', 'R'], page: ['ZL', 'ZR'] }, xbox: { tabs: ['LB', 'RB'], page: ['LT', 'RT'] }, generic: { tabs: ['LB', 'RB'], page: ['LT', 'RT'] } };
const EXTRA = { move: [{ ico: 'dpad' }], filters: [{ ico: 'viewkey' }], settings: [{ ico: 'startkey' }], scroll: [{ txt: 'RS' }] };
const KEY = {
  accept: ['Enter'], back: ['Esc'], menu: ['Menu'], search: ['Ctrl F'], tabs: ['Ctrl ←→'], page: ['PgUp PgDn'], filters: ['F2'], settings: ['Ctrl ,'],
  move: ['←↑↓→'], scroll: ['Wheel'],
};

function svg(w, kids, cls) {
  const s = document.createElementNS(NS, 'svg');
  s.setAttribute('viewBox', `0 0 ${w} 40`);
  s.setAttribute('class', 'gl-svg ' + cls);
  s.style.width = `calc(${w} * var(--u))`;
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

const SHAPES = {   // PlayStation face buttons, outlined in the glyph colour, drawn in a 40x40 box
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
  const w = Math.max(48, 17 * txt.length + 22);
  return svg(w, [el('rect', { x: 1.25, y: 1.25, width: w - 2.5, height: 37.5, rx: 14, class: 'gl-ring' }), label(txt, w / 2)], 'gl-p');
}

function padCaps(id, kind) {
  if (FACE[kind][id]) return [{ txt: FACE[kind][id] }];
  if (SHOULDER[kind][id]) return SHOULDER[kind][id].map((txt) => ({ txt }));
  return EXTRA[id] || [{ txt: id }];
}

/** One hint: [button id, label key]. `mode` is 'pad' or 'kbd'; `kind` the controller family for pad glyphs. */
export function hintNode(id, labelKey, mode, kind = 'xbox') {
  const caps = mode === 'pad'
    ? padCaps(id, kind).map(padCap)
    : (KEY[id] || [id]).map((c) => h('span', { class: 'gl gl-key' }, c));
  return h('span', { class: 'hint' }, h('span', { class: 'gls' }, caps), h('span', { class: 'hl' }, t(labelKey)));
}

export const hintNodes = (list, mode, kind) => list.map(([id, key]) => hintNode(id, key, mode, kind));
