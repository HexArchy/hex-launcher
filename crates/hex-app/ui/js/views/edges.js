// "Screen edges" (Settings, "Screen and text"): a television that cuts off the border of the picture. Four corners show where the interface
// ends; the arrows, the stick or the two buttons move them together, everything follows at once. "Yes" and "back" both keep what is seen.
import { h } from '../dom.js';
import { state, set, subscribe } from '../state.js';
import { patchSettings } from '../actions.js';
import { EDGE_MAX, setScreenEdges } from '../scale.js';
import { percentText } from '../trophies.js';
import { t } from '../i18n.js';

const STEP = 5;   // half a percent
export const edgeText = (v) => (v ? percentText(v / 10) + '%' : t('set.w.edges.off'));

let from = null;   // the row Back returns to
export const openEdges = (origin = null) => { from = origin; set({ overlay: 'edges' }); };

export function mountEdges(root) {
  let v = 0;
  const value = h('span', { class: 'ed-value', role: 'status' });
  const step = (dir) => { v = Math.max(0, Math.min(EDGE_MAX, v + dir * STEP)); setScreenEdges(v); paint(); };
  const less = h('button', { class: 'ed-step ringable', type: 'button', 'aria-label': t('ed.out'), onclick: () => step(-1) }, h('span', { 'aria-hidden': 'true' }, '−'));
  const more = h('button', { class: 'ed-step ringable', type: 'button', 'aria-label': t('ed.in'), onclick: () => step(1) }, h('span', { 'aria-hidden': 'true' }, '+'));
  const done = h('button', { class: 'cbtn on ed-done', type: 'button', onclick: () => leave() }, t('hint.done'));
  root.append(...['tl', 'tr', 'bl', 'br'].map((c) => h('i', { class: 'ed-corner ed-' + c, 'aria-hidden': 'true' })),
    h('div', { class: 'ed-box' }, h('h1', { class: 'ed-title' }, t('set.w.edges')), h('p', { class: 'ed-text' }, t('ed.text')), h('div', { class: 'ed-row' }, less, value, more), done));

  function paint() { value.textContent = edgeText(v); more.disabled = v >= EDGE_MAX; less.disabled = v <= 0; }
  function leave() {
    if (v !== (state.settings.screenEdges || 0)) patchSettings({ screenEdges: v });
    set({ overlay: from ? 'settings' : null, ...(from ? { overlayAt: from } : {}) });
  }

  subscribe((keys) => {
    if (!keys.has('overlay')) return;
    const on = state.overlay === 'edges';
    root.hidden = !on;
    if (!on) { root.classList.remove('shown'); return; }
    v = state.settings.screenEdges || 0;
    paint();
    requestAnimationFrame(() => root.classList.add('shown'));
  });

  return {
    command(cmd) {
      if (cmd === 'up' || cmd === 'right') step(1);   // the number between the buttons grows
      else if (cmd === 'down' || cmd === 'left') step(-1);
      else if (cmd === 'accept' || cmd === 'back') leave();
      return true;
    },
  };
}
