// One quiet message at the bottom centre. `action` ({ label, run }, or a list of them) adds a button for the mouse; `key` names the button of the pad that does the same (its glyph stands in the button: the hint bar is away while a message shows). { pop: true } is a celebration (a trophy): a scale-pop instead of a slide. `gone` runs when the message leaves or another takes its place.
import { sayAloud } from './a11y.js';
import { hintNode } from './glyphs.js';
import { state } from '../state.js';

/** Long enough to read: 3 to 7 s after the length, a character of Chinese, Japanese or Korean counts for more. */
export const readMs = (s) => Math.min(7000, Math.max(3000, 1500 + 55 * s.length + 90 * (s.match(/[\u3040-\u30ff\u3400-\u9fff\uac00-\ud7af]/g) || []).length));

let timer = 0, onGone = null;
const ended = () => { const f = onGone; onGone = null; if (f) f(); };
export function toast(text, ms = readMs(String(text)), { pop = false, action = null, gone = null } = {}) {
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
