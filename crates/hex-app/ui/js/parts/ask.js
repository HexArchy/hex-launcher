// A small "type one line" dialog (or a few lines: `lines`). It never traps: Esc / B always cancels.
// Keyboard: type, Enter = OK. Gamepad: the d-pad moves between the field and the buttons, A on the field opens the on-screen keyboard.
import { h } from '../dom.js';
import { t } from '../i18n.js';
import { openOsk, closeOsk } from './osk.js';
import { state } from '../state.js';

let el = null, open = false, done = null;
let input = null, ok = null, cancel = null, f = 0;   // focused item: 0 field, 1 OK, 2 Cancel
let kindNow = 'text', emptyOk = false;

/** The on-screen keyboard types into the field; its Done key moves to OK. */
function openKeys(press = true) {
  openOsk(input, { kind: kindNow, press, ondone: () => { f = 1; if (document.activeElement === input) input.blur(); paint(); } });
}

export const isAskOpen = () => open;

function paint() {
  [input, ok, cancel].forEach((e, i) => e.classList.toggle('focus', i === f));
}

function finish(value) {
  if (!open) return;
  open = false;
  el.classList.remove('shown');
  document.documentElement.classList.remove('ask-open');
  closeOsk();
  const cb = done; done = null;
  if (document.activeElement === input) input.blur();
  setTimeout(() => { if (!open) el.hidden = true; }, 180);
  cb && cb(value);
}

const submit = () => { const v = input.value.trim(); finish(v || (emptyOk ? '' : null)); };

/** Resolves with the trimmed text, or null when cancelled / left empty. `lines`: a field that tall, Shift+Enter starts a new line. `empty`: an emptied field answers '' (the text was removed). */
export function askText({ title, hint = '', placeholder = '', okLabel = t('ask.ok'), kind = 'text', maxLength = 200, value = '', lines = 1, empty = false } = {}) {
  if (open) finish(null);
  if (!el) {
    el = h('div', { class: 'ask', hidden: true, role: 'dialog' });
    el.addEventListener('pointerdown', (e) => { if (e.target === el) finish(null); });
    document.getElementById('app').append(el);
  }
  emptyOk = empty;
  input = lines > 1 ? h('textarea', { class: 'ask-input area', rows: String(lines), spellcheck: 'false', autocomplete: 'off', maxlength: String(maxLength), placeholder })
    : h('input', { class: 'ask-input', type: 'text', spellcheck: 'false', autocomplete: 'off', maxlength: String(maxLength), placeholder, inputmode: kind === 'number' ? 'decimal' : null });
  input.value = value;
  input.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && e.shiftKey && lines > 1) return;
    if (e.key === 'Enter') { e.preventDefault(); e.stopPropagation(); submit(); }
    else if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); finish(null); }
    else if (e.key === 'ArrowDown' && (lines < 2 || input.selectionStart === input.value.length)) { e.preventDefault(); e.stopPropagation(); askCommand('down'); }   // the field keeps the other arrows for the caret
  });
  input.addEventListener('focus', () => { f = 0; paint(); });
  ok = h('button', { class: 'cbtn ask-ok', type: 'button', tabindex: '-1', onclick: submit }, okLabel);
  cancel = h('button', { class: 'cbtn ghost', type: 'button', tabindex: '-1', onclick: () => finish(null) }, t('ask.cancel'));
  el.setAttribute('aria-label', title);
  el.replaceChildren(h('div', { class: 'ask-box' }, h('h2', null, title), hint ? h('p', null, hint) : null, input, h('div', { class: 'ask-btns' }, ok, cancel)));
  el.hidden = false;
  document.documentElement.classList.add('ask-open');
  open = true; f = 0; paint();
  kindNow = kind;
  requestAnimationFrame(() => { el.classList.add('shown'); input.focus(); if (lines > 1) input.setSelectionRange(input.value.length, input.value.length); if (state.input === 'pad') openKeys(false); });
  return new Promise((res) => { done = res; });
}

export function askCommand(cmd) {
  if (!open) return false;
  if (cmd === 'back') { finish(null); return true; }
  if (cmd === 'left' || cmd === 'up') { f = Math.max(0, f - 1); }
  else if (cmd === 'right' || cmd === 'down') { f = Math.min(2, f + 1); }
  else if (cmd === 'accept') {
    if (f === 0) { if (state.input === 'pad') openKeys(); else input.focus(); return true; }
    (f === 1 ? ok : cancel).click(); return true;
  }
  if (f !== 0 && document.activeElement === input) input.blur();
  paint();
  return true;
}
