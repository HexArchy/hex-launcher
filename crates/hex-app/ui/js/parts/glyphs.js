// Button glyphs for the hint bar and the on-screen keyboard: pad glyphs (white/grey, Xbox standard-mapping names) or key caps.
import { h, ico } from '../dom.js';
import { t } from '../i18n.js';

const PAD = {
  accept: ['A'], back: ['B'], menu: ['X'], search: ['Y'], tabs: ['LB', 'RB'], page: ['LT', 'RT'], filters: [{ ico: 'viewkey' }], settings: [{ ico: 'startkey' }],
  move: [{ ico: 'dpad' }], scroll: ['RS'],
};
const KEY = {
  accept: ['Enter'], back: ['Esc'], menu: ['Menu'], search: ['Ctrl F'], tabs: ['Ctrl ←→'], page: ['PgUp PgDn'], filters: ['F2'], settings: ['Ctrl ,'],
  move: ['←↑↓→'], scroll: ['Wheel'],
};

function cap(x, mode) {
  if (typeof x === 'object') return h('span', { class: 'gl gl-ico' }, ico(x.ico));
  const round = mode === 'pad' && x.length === 1;
  return h('span', { class: 'gl ' + (round ? 'gl-round' : mode === 'pad' ? 'gl-pill' : 'gl-key') }, x);
}

/** One hint: [button id, ru/en label key]. */
export function hintNode(id, labelKey, mode) {
  const caps = (mode === 'pad' ? PAD : KEY)[id] || [id];
  return h('span', { class: 'hint' }, h('span', { class: 'gls' }, caps.map((c) => cap(c, mode))), h('span', { class: 'hl' }, t(labelKey)));
}

export const hintNodes = (list, mode) => list.map(([id, key]) => hintNode(id, key, mode));
