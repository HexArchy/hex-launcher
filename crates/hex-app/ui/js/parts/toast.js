// One quiet message at the bottom centre. `action` ({ label, run }, or a list of them) adds a button for the mouse; `key` names the button of the pad that does the same (its glyph stands in the button: the hint bar is away while a message shows). { pop: true } is a celebration (a trophy): a scale-pop instead of a slide. `gone` runs when the message leaves or another takes its place.
import { sayAloud } from './a11y.js';
import { hintNode } from './glyphs.js';
import { state } from '../state.js';

let timer = 0, onGone = null;
const ended = () => { const f = onGone; onGone = null; if (f) f(); };
export function toast(text, ms = 3200, { pop = false, action = null, gone = null } = {}) {
  const el = document.getElementById('toast');
  if (!el) return;
  ended();
  onGone = gone;
  el.textContent = text;
  sayAloud(text);
  el.classList.toggle('act', !!action);
  for (const a of action ? [action].flat() : []) {
    const b = document.createElement('button');
    b.type = 'button'; b.tabIndex = -1; b.className = 'toast-btn'; b.textContent = a.label;
    if (a.key) b.prepend(hintNode(a.key, 'hint.undo', state.input === 'pad' ? 'pad' : 'kbd', state.padKind).firstChild);   // only its caps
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
  ended();
  document.getElementById('toast')?.classList.remove('show', 'act');
}
