// What every part of the page needs: elements, the sheet from below, short messages.
import { settle } from './back.js';
import { t } from './texts.js';

export const $ = (id) => document.getElementById(id);
export const el = (tag, cls, text) => {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
};
export const show = (id, on) => ($(id).hidden = !on);
export const button = (cls, text, run) => {
  const b = el('button', cls, t(text));
  b.type = 'button';
  b.addEventListener('click', run);
  return b;
};

const LINES = { close: 'M6 6l12 12M18 6L6 18', up: 'M6 15l6-6 6 6', down: 'M6 9l6 6 6-6', grip: 'M5 9h14M5 15h14' };
/** A round button with a drawing; `name` is what a screen reader says. */
export function icon(what, name, run) {
  const b = el('button', 'icon');
  b.type = 'button';
  b.innerHTML = `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${LINES[what]}"/></svg>`;
  b.setAttribute('aria-label', name);
  if (run) b.addEventListener('click', run);
  return b;
}

/** As long as it takes to read, 3 to 7 s: the same as on the PC (crates/hex-app/ui/js/parts/toast.js). */
export const readMs = (s) => Math.min(7000, Math.max(3000, 1500 + 55 * s.length + 90 * (s.match(/[\u3040-\u30ff\u3400-\u9fff\uac00-\ud7af]/g) || []).length));
let toastTimer = 0;
export function toast(text) {
  $('toast').textContent = text;
  $('toast').classList.add('on');
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => $('toast').classList.remove('on'), readMs(text));
}

/** A picture that is there once it is loaded, and never as a broken one. */
export function image(url, into) {
  if (!url) return;
  const img = el('img');
  img.alt = '';
  img.onload = () => img.classList.add('on');
  img.onerror = () => img.remove();
  img.src = url;
  into.append(img);
}

// ---------- the sheet ----------

let run = 0;
let before = null;

/** Opens it with these parts. The answer is its number: `isSheet(number)` as long as it is this one. */
export function openSheet(parts, name, cls = '') {
  if ($('sheet').hidden) before = document.activeElement;
  $('sheetBody').className = cls;
  $('sheetBody').replaceChildren(...parts);
  $('sheetBody').setAttribute('aria-label', name);
  $('sheetBody').scrollTop = 0;
  show('sheet', true);
  document.body.style.overflow = 'hidden';
  $('sheetBody').querySelector('textarea, .main, button')?.focus({ preventScroll: true });
  settle();
  return ++run;
}
export const isSheet = (n) => n === run && !$('sheet').hidden;
export function closeSheet() {
  if ($('sheet').hidden) return;
  run++;
  show('sheet', false);
  document.body.style.overflow = '';
  before?.focus?.({ preventScroll: true });
  settle();
}
export const cross = () => icon('close', t('close'), closeSheet);

$('sheetBack').addEventListener('click', closeSheet);
document.addEventListener('keydown', (e) => {
  if ($('sheet').hidden) return;
  if (e.key === 'Escape') closeSheet();
  if (e.key !== 'Tab') return;
  const all = [...$('sheetBody').querySelectorAll('button, a[href], textarea')].filter((x) => !x.hidden);
  const at = all.indexOf(document.activeElement) + (e.shiftKey ? -1 : 1);
  e.preventDefault();
  all[(at + all.length) % all.length]?.focus();
});
