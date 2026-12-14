// A small "type one line" dialog (profile link, ...). Same input rules as the filters sheet: it never traps.
// Mouse: click the field / buttons. Keyboard: type, Enter = OK, Esc = cancel. Gamepad: left/right/up/down move between the field and the
// buttons, A on the field focuses it (for a hardware / system keyboard), B closes.
import { h } from '../dom.js';
import { t } from '../i18n.js';
import { openOsk, closeOsk } from './osk.js';
import { state } from '../state.js';

let el = null, open = false, done = null;
let input = null, ok = null, cancel = null, f = 0;   // f: 0 field, 1 OK, 2 Cancel
let kindNow = 'text';

/** Gamepad: the on-screen keyboard types into the field; its Done key moves to the OK button. */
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

const submit = () => { const v = input.value.trim(); finish(v || null); };

/** Resolves with the trimmed text, or null when cancelled / left empty. */
export function askText({ title, hint = '', placeholder = '', okLabel = t('ask.ok'), kind = 'text', maxLength = 200, value = '' } = {}) {
  if (open) finish(null);
  if (!el) {
    el = h('div', { class: 'ask', hidden: true, role: 'dialog' });
    el.addEventListener('pointerdown', (e) => { if (e.target === el) finish(null); });
    document.getElementById('app').append(el);
  }
  input = h('input', { class: 'ask-input', type: 'text', spellcheck: 'false', autocomplete: 'off', maxlength: String(maxLength), placeholder, inputmode: kind === 'number' ? 'decimal' : null });
  input.value = value;
  input.addEventListener('keydown', (e) => {
    if (e.key === 'Enter') { e.preventDefault(); e.stopPropagation(); submit(); }
    else if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); finish(null); }
    else if (e.key === 'ArrowDown') { e.preventDefault(); e.stopPropagation(); askCommand('down'); }   // on to the OK / Cancel buttons (the field takes the other arrows for the caret)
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
  requestAnimationFrame(() => { el.classList.add('shown'); input.focus(); if (state.input === 'pad') openKeys(false); });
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
