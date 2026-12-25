// DOM helpers. No framework: views build elements once and patch classes and text afterwards.
import { iconHTML } from './icons.js';

/** h('div', {class:'a', onclick: fn, dataset:{id:1}}, child, 'text') */
export function h(tag, attrs, ...children) {
  const el = document.createElement(tag);
  if (attrs) {
    for (const [k, v] of Object.entries(attrs)) {
      if (v == null || v === false) continue;
      if (k === 'class') el.className = v;
      else if (k === 'dataset') Object.assign(el.dataset, v);
      else if (k.startsWith('on')) el.addEventListener(k.slice(2), v);
      else if (v === true) el.setAttribute(k, '');
      else el.setAttribute(k, v);
    }
  }
  append(el, children);
  return el;
}

function append(el, children) {
  for (const c of children) {
    if (c == null || c === false) continue;
    if (Array.isArray(c)) append(el, c);
    else el.append(c.nodeType ? c : document.createTextNode(String(c)));
  }
}

/** An inline SVG icon element (see icons.js). */
export function ico(name, cls = '') {
  const s = document.createElement('span');
  s.className = 'ico' + (cls ? ' ' + cls : '');
  s.innerHTML = iconHTML(name);
  s.setAttribute('aria-hidden', 'true');
  return s;
}

/** The button that has the focus, to hang a menu on; null when a whole screen or a layer holds it (parts/a11y.js). */
export const focusedButton = () => { const e = document.activeElement; return e && e.matches('button') && e.offsetParent ? e : null; };
export const $ = (sel, root = document) => root.querySelector(sel);
/** A list that scrolls: marked `scrolled` once something has gone under its top edge, which is soft from then on. */
export const softTop = (el) => { el.addEventListener('scroll', () => el.classList.toggle('scrolled', el.scrollTop > 2), { passive: true }); return el; };
export const reducedMotion = () => document.documentElement.classList.contains('reduce-motion');

// the running entrance of an element; asking getAnimations() instead forced a style pass per element on every Home move
const entering = new WeakMap();

/** Fade + 12 px rise with a small stagger (WAAPI, transform/opacity only). `order` shifts the stagger. */
// the wave stops growing after eight elements: a long list is complete after 0.6 s, also when it opens at its end
export function enter(els, order = 0) {
  if (reducedMotion()) return;
  els.forEach((e, i) => {
    if (!e || e.closest('.screen.first')) return;   // the first screen of a start stands still
    entering.get(e)?.cancel();
    entering.set(e, e.animate(
      [{ opacity: 0, transform: 'translate3d(0, calc(12 * var(--u)), 0)' }, { opacity: 1, transform: 'translate3d(0, 0, 0)' }],
      { duration: 420, delay: Math.min(order + i, 7) * 30, easing: 'cubic-bezier(.2,.8,.2,1)', fill: 'backwards' },
    ));
  });
}

/** The one look of a page with nothing on it, not read or still loading (parts/empty.js). `acts`: [{ label, run }], the first is the white button. `wait`: the word for waiting, it comes only when it takes long. The view keeps the
 *  focus and marks a button with is-focus, on or focus, as it marks the rest of its page. */
export function emptyState({ title, hint = '', acts = [], wait = false }) {
  const said = [title, hint].filter(Boolean).join('. ');
  const btns = acts.map((a, i) => h('button', { class: 'play empty-btn ringable' + (i ? ' alt' : ''), type: 'button', tabindex: '-1', 'aria-description': said, onclick: () => a.run() }, a.label));
  const el = h('div', { class: 'empty' + (wait ? ' wait' : ''), role: wait ? 'status' : null }, h('b', wait ? null : { role: 'heading', 'aria-level': '2' }, title),
    hint ? h('span', null, hint) : null, btns.length ? h('div', { class: 'empty-act' }, btns) : null);
  return { el, btns };
}
