// A small "type one line" dialog (or a few lines: `lines`). It never traps: Esc / B always cancels.
// Keyboard: type, Enter = OK. Gamepad: the d-pad moves between the field and the buttons, A on the field opens the on-screen keyboard.
import { h } from '../dom.js';
import { t } from '../i18n.js';
import { openOsk, closeOsk } from './osk.js';
import { state } from '../state.js';
import { say } from './a11y.js';
import { calmAfter } from './menu.js';

let el = null, open = false, done = null;
let input = null, items = [], f = 0;   // items: the field (or the text to read), then the buttons; f = the focused one
let reading = false, choosing = false;
let quiet = () => false;
let sayLater = 0;
let kindNow = 'text', emptyOk = false, quick = false, secretNow = false;

/** The on-screen keyboard types into the field; its Done key moves to OK, or is OK already (`quick`). */
function openKeys(press = true) {
  openOsk(input, { kind: kindNow, press, ondone: () => { if (quick) { submit(); return; } f = 1; if (document.activeElement === input) input.blur(); paint(); } });
}

const cards = new Set();
/** The cards of ask.js, pinpad.js, prompt.js and update.js share one mark on the page. It goes with the last of them: one may close while another stands. */
export function cardShown(card, on) {
  if (on) cards.add(card); else cards.delete(card);
  document.documentElement.classList.toggle('ask-open', cards.size > 0);
}

export const isAskOpen = () => open;
/** A text to read before saying yes, not a line to type. */
export const isReviewOpen = () => open && reading;
/** Only buttons: nothing to type, nothing to read. */
export const isChoiceOpen = () => open && choosing;

function paint() {
  items.forEach((e, i) => e.classList.toggle('focus', i === f));
}

function finish(value) {
  if (!open) return;
  open = false;
  clearTimeout(sayLater);
  el.classList.remove('shown');
  cardShown('ask', false);
  closeOsk();
  const cb = done; done = null;
  if (input && document.activeElement === input) input.blur();
  setTimeout(() => { if (!open) el.hidden = true; }, 180);
  cb && cb(value);
}

/** OK with nothing typed is no answer: the field has the focus again, and nothing looks as if it had been done. */
function submit() {
  const v = secretNow ? input.value : input.value.trim();
  if (!v && !emptyOk) { f = 0; paint(); input.focus(); return; }
  finish(v);
}

function prepare() {
  if (open) finish(null);
  choosing = false;
  if (el) return;
  el = h('div', { class: 'ask', hidden: true, role: 'dialog' });
  el.addEventListener('pointerdown', (e) => { if (e.target === el) finish(null); });
  document.getElementById('app').append(el);
}

function show(title, box, first) {
  el.setAttribute('aria-label', title);
  el.replaceChildren(box);
  el.hidden = false;
  cardShown('ask', true);
  open = true; f = 0; paint();
  requestAnimationFrame(() => { el.classList.add('shown'); first(); });
  return new Promise((res) => { done = res; });
}

const button = (label, cls, run) => h('button', { class: 'cbtn ' + cls, type: 'button', tabindex: '-1', onclick: run }, label);

/** A longer text to read before saying yes. `buttons`: [label, answer], the main one first; resolves with the answer, or null for the last button, Esc and B.
 *  `ready`: a text that fits needs no reading first, the mark starts on the main button. Only for what can be taken back. */
export function askReview({ title, hint = '', text, buttons, backLabel = t('ask.cancel'), ready = false }) {
  prepare();
  reading = true;
  input = h('div', { class: 'ask-text', tabindex: '0', role: 'document', 'aria-label': title }, text);
  const btns = [...buttons.map(([label, answer], i) => button(label, i ? '' : 'ask-ok', () => finish(answer))), button(backLabel, 'ghost', () => finish(null))];
  items = [input, ...btns];
  return show(title, h('div', { class: 'ask-box wide' }, h('h2', null, title), hint ? h('p', null, hint) : null, input, h('div', { class: 'ask-btns' }, btns)), () => {
    if (ready && input.scrollHeight <= input.clientHeight + 1) { f = 1; paint(); } else input.focus({ preventScroll: true });
  });
}

/** One sentence and what can be done about it. `buttons`: [label, answer], the best way first; the last one, Esc and B answer null; `backLabel: null` when one of them is a way out already. `byItself`, `pressedAt`: as in openMenu(). */
export function askChoice({ title, hint = '', buttons, backLabel = t('launch.close'), byItself = false, pressedAt = null }) {
  prepare();
  reading = false; choosing = true; input = null;
  quiet = calmAfter(byItself, pressedAt);
  items = [...buttons, ...(backLabel ? [[backLabel, null]] : [])].map(([label, answer], i) => button(label, i ? 'ghost' : 'ask-ok', () => { if (!quiet()) finish(answer); }));
  // the mouse takes the mark along, as in a menu: never two white buttons
  items.forEach((b, i) => b.addEventListener('pointerenter', () => { if (state.input === 'mouse') { f = i; paint(); } }));
  return show(title, h('div', { class: 'ask-box' }, h('h2', null, title), hint ? h('p', null, hint) : null, h('div', { class: 'ask-btns' }, items)), () => {});
}

/** Scrolls the text to read; false at its end. */
function scrollText(dir) {
  const max = input.scrollHeight - input.clientHeight, at = input.scrollTop;
  if (dir > 0 ? at >= max - 1 : at <= 0) return false;
  input.scrollTop = Math.max(0, Math.min(max, at + dir * input.clientHeight * .4));
  return true;
}

/** One quiet word about what is typed. A reader hears it when the typing rests, and only when it is another word than before. */
function wordLine(word) {
  const line = h('p', { class: 'ask-word' });
  let told = '';
  input.addEventListener('input', () => {
    const w = word(input.value);
    line.textContent = w;
    clearTimeout(sayLater);
    sayLater = setTimeout(() => { if (w && w !== told) say(`${input.getAttribute('aria-label')}: ${w}`); told = w; }, 900);
  });
  return line;
}

/** Resolves with the trimmed text, or null when cancelled; OK does nothing while the field is empty. `lines`: a field that tall, Shift+Enter starts a new line. `empty`: an emptied field answers '' (the text was removed). `oneStep`: Done on the on-screen keyboard is OK. `secret`: a password, shown as dots and taken letter for letter. `word(value)`: a word about it, under the field. */
export function askText({ title, hint = '', placeholder = '', okLabel = t('ask.ok'), kind = 'text', maxLength = 200, value = '', lines = 1, empty = false, oneStep = false, secret = false, word = null } = {}) {
  prepare();
  emptyOk = empty; reading = false; quick = oneStep; secretNow = secret;
  input = lines > 1 ? h('textarea', { class: 'ask-input area', rows: String(lines), spellcheck: 'false', autocomplete: 'off', maxlength: String(maxLength), placeholder, 'aria-label': title })
    : h('input', { class: 'ask-input', type: secret ? 'password' : 'text', 'aria-label': title, spellcheck: 'false', autocomplete: 'off', maxlength: String(maxLength), placeholder, inputmode: kind === 'number' ? 'decimal' : null });
  input.value = value;
  input.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && e.shiftKey && lines > 1) return;
    if (e.key === 'Enter') { e.preventDefault(); e.stopPropagation(); submit(); }
    else if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); finish(null); }
    else if (e.key === 'ArrowDown' && (lines < 2 || input.selectionStart === input.value.length)) { e.preventDefault(); e.stopPropagation(); askCommand('down'); }   // the field keeps the other arrows for the caret
  });
  input.addEventListener('focus', () => { f = 0; paint(); });
  const btns = [button(okLabel, 'ask-ok', submit), button(t('ask.cancel'), 'ghost', () => finish(null))];
  items = [input, ...btns];
  kindNow = kind;
  return show(title, h('div', { class: 'ask-box' }, h('h2', null, title), hint ? h('p', null, hint) : null, input, word ? wordLine(word) : null, h('div', { class: 'ask-btns' }, btns)), () => { input.focus(); if (lines > 1) input.setSelectionRange(input.value.length, input.value.length); if (state.input === 'pad') openKeys(false); });
}

export function askCommand(cmd) {
  if (!open) return false;
  if (cmd === 'back') { finish(null); return true; }
  if (reading && (cmd === 'pageLeft' || cmd === 'pageRight')) { scrollText(cmd === 'pageRight' ? 2 : -2); return true; }
  if (reading && f === 0 && (cmd === 'up' || cmd === 'down')) { if (!scrollText(cmd === 'down' ? 1 : -1) && cmd === 'down') f = 1; }
  else if (reading && cmd === 'up') f = 0;
  else if (cmd === 'left' || cmd === 'up') { f = Math.max(0, f - 1); }
  else if (cmd === 'right' || cmd === 'down') { f = Math.min(items.length - 1, f + 1); }
  else if (cmd === 'accept') {
    if (f === 0 && reading) { f = 1; paint(); return true; }
    if (f === 0 && !choosing) { if (state.input === 'pad') openKeys(); else input.focus(); return true; }
    items[f].click(); return true;
  }
  if (f !== 0 && input && document.activeElement === input) input.blur();
  paint();
  return true;
}
