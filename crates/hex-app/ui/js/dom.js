// Tiny DOM helper. No framework: views build elements once and patch classes/text afterwards.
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

/** Inline SVG icon element (see icons.js). */
export function ico(name, cls = '') {
  const s = document.createElement('span');
  s.className = 'ico' + (cls ? ' ' + cls : '');
  s.innerHTML = iconHTML(name);
  s.setAttribute('aria-hidden', 'true');
  return s;
}

export const $ = (sel, root = document) => root.querySelector(sel);
export const reducedMotion = () => document.documentElement.classList.contains('reduce-motion');
