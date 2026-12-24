// One quiet message at the bottom centre. `action` ({ label, run }, or a list of them) adds a button for the mouse; keys and the pad need their own way. { pop: true } is a celebration (a trophy): a scale-pop instead of a slide.
import { sayAloud } from './a11y.js';

let timer = 0;
export function toast(text, ms = 3200, { pop = false, action = null } = {}) {
  const el = document.getElementById('toast');
  if (!el) return;
  el.textContent = text;
  sayAloud(text);
  el.classList.toggle('act', !!action);
  for (const a of action ? [action].flat() : []) {
    const b = document.createElement('button');
    b.type = 'button'; b.tabIndex = -1; b.className = 'toast-btn'; b.textContent = a.label;
    b.addEventListener('click', a.run);
    el.append(b);
  }
  const restart = !el.classList.contains('show') || el.classList.contains('pop') !== pop;
  if (restart) el.classList.remove('show', 'pop');
  if (restart) void el.offsetWidth;   // restart the animation only when the look changes
  el.classList.toggle('pop', pop);
  el.classList.add('show');
  clearTimeout(timer);
  timer = setTimeout(hideToast, ms);
}
export function hideToast() {
  clearTimeout(timer);
  document.getElementById('toast')?.classList.remove('show', 'act');
}
