// The number pad for a PIN: large keys for a gamepad, digits and Enter from a keyboard, taps with a mouse. Back erases a digit, then leaves.
// `run(pin)` asks the backend; its refusals ("family:wrong:30", "family:wait:12", ...) are said here and the pad stays open.
import { h, ico } from '../dom.js';
import { t } from '../i18n.js';
import { state } from '../state.js';
import { toast } from './toast.js';
import { isMenuOpen } from './menu.js';
import { isUpdateOpen } from './update.js';
import { isCouchOpen } from './couch.js';
import { isIdle } from './idle.js';

const KEYS = ['1', '2', '3', '4', '5', '6', '7', '8', '9', 'erase', '0', 'ok'];
const MIN = 4, MAX = 6;

let el = null, open = false, job = null, value = '', at = 4, buttons = [], links = [], timer = 0, busy = false, typing = false, info = false;
let dots = null, say = null;

export const isPinOpen = () => open;
/** On a keyboard Enter after the digits is "done"; a pad has Start for it, as on the on-screen keyboard. */
export function pinHints() {
  if (info) return [...(buttons.length ? [['accept', 'hint.select']] : []), ['back', job.info ? 'hint.close' : 'hint.back']];
  const full = value.length >= MIN, pad = state.input === 'pad';
  return [['accept', full && typing && !pad ? 'pin.ok' : 'hint.select'], ...(full && pad ? [['settings', 'pin.ok']] : []), ...(value ? [['back', 'pin.erase']] : job.back === false ? [] : [['back', 'hint.cancel']])];
}

const clock = (s) => `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;

/** The answer of the backend as [words, seconds to wait]; null: not about the PIN. */
function refusal(e) {
  const m = /family:(\w+)(?::(\d+))?/.exec(String((e && e.message) || e));
  if (!m) return null;
  const s = +m[2] || 0;
  if (m[1] === 'wrong') return [t('pin.wrong'), s];
  if (m[1] === 'wait') return [null, Math.max(1, s)];
  if (m[1] === 'broken') return [t('pin.broken'), 0];
  if (m[1] === 'none') return [t('pin.none'), 0];
  return m[1] === 'last' ? [t('fam.last'), 0] : null;
}

function paint() {
  buttons.forEach((b, i) => b.classList.toggle('focus', i === at));
  if (!dots) return;
  dots.replaceChildren(h('span', { class: 'sr-only' }, t('pin.dots', { n: value.length })), ...Array.from({ length: Math.max(MIN, value.length) }, (_, i) => h('i', { class: i < value.length ? 'on' : '' })));
}

function wait(secs, words) {
  clearInterval(timer); timer = 0;
  el.classList.toggle('waiting', secs > 0);
  say.setAttribute('aria-live', 'polite');
  if (!secs) { say.textContent = words || ''; return; }
  const end = Date.now() + secs * 1000;
  const tick = () => {
    const left = Math.ceil((end - Date.now()) / 1000);
    if (left <= 0) { wait(0); return; }
    say.textContent = t('pin.wait', { t: clock(left) });
  };
  tick();
  say.setAttribute('aria-live', 'off');   // read once, not every second
  timer = setInterval(tick, 500);
}

function finish(result) {
  if (!open) return;
  open = false; clearInterval(timer); timer = 0; value = '';
  el.classList.remove('shown');
  document.documentElement.classList.remove('ask-open');
  const { done } = job; job = null;
  setTimeout(() => { if (!open) { el.hidden = true; el.replaceChildren(); } }, 180);
  done(result);
}

async function submit() {
  if (value.length < MIN || busy || timer) return;
  const pin = value, mine = job;
  busy = true;
  let ok = false, result = null, why = null;
  try { result = await mine.run(pin); ok = true; } catch (e) { why = refusal(e); if (!why) { console.error(e); toast(t('toast.saveFail')); } }
  busy = false;
  if (job !== mine) return;
  if (ok) { finish(result === undefined ? pin : result); return; }
  value = ''; paint();
  if (!why) return;
  wait(why[1], why[0]);
  dots.classList.remove('no'); void dots.offsetWidth; dots.classList.add('no');
}

function key(k) {
  if (busy || timer) return;
  if (k === 'ok') { submit(); return; }
  if (k === 'erase') value = value.slice(0, -1);
  else if (value.length < MAX) { value += k; say.textContent = ''; }
  paint();
  if (k !== 'erase' && value.length === MAX) submit();
}

const link = (l, i) => h('button', { class: 'cbtn ghost', type: 'button', tabindex: '-1', onclick: () => { typing = false; l.run(); }, onpointerenter: () => { at = KEYS.length + i; paint(); } }, l.label);

function drawPad() {
  info = false;
  dots = h('div', { class: 'pin-dots', role: 'status' });
  const word = say ? say.textContent : job.note || '';
  say = h('p', { class: 'pin-say', 'aria-live': 'polite' }, word);
  const pad = KEYS.map((k, i) => h('button', { class: 'pin-key', type: 'button', tabindex: '-1', 'aria-label': k === 'erase' ? t('pin.erase') : k === 'ok' ? t('pin.ok') : k,
    onclick: () => { typing = false; at = i; key(k); }, onpointerenter: () => { at = i; paint(); } }, k === 'erase' ? ico('backspace') : k === 'ok' ? ico('check') : k));
  const row = links.map(link);
  buttons = [...pad, ...row];
  if (at >= buttons.length) at = 4;
  el.replaceChildren(h('div', { class: 'ask-box pin-box' }, h('h2', null, job.title), job.hint ? h('p', null, job.hint) : null, dots, say, h('div', { class: 'pin-pad' }, pad), row.length ? h('div', { class: 'ask-btns' }, row) : null));
  paint();
}

/** A text in the place of the keys. `btn`: { label, run }, null for none; without it a button that returns to the keys, as Back does. */
export function pinInfo(title, text, btn) {
  if (!open) return;
  info = true; at = 0; dots = null;
  const b = btn === undefined ? { label: t('hint.back'), run: () => { at = 4; drawPad(); } } : btn;
  buttons = b ? [h('button', { class: 'cbtn ask-ok', type: 'button', tabindex: '-1', onclick: b.run }, b.label)] : [];
  el.replaceChildren(h('div', { class: 'ask-box' }, h('h2', null, title), h('p', { class: 'pin-info' }, text), buttons.length ? h('div', { class: 'ask-btns' }, buttons) : null));
  paint();
}

/** A menu is open over the lock screen: the keys give way to it. */
export const pinBehind = (on) => { if (el) el.classList.toggle('behind', on); };

/** Resolves with what `run` answered, or null when the user left. `lock`: it covers everything and Back does not close it (`back`: what Back does instead). `info` ({ text, btn }): no PIN can be right, a text stands in place of the keys. */
export function askPin({ title, hint = '', note = '', run, wait: secs = 0, lock = false, back = null, links: more = [], info: only = null }) {
  if (open) finish(null);
  if (!el) {
    el = h('div', { class: 'ask pin', hidden: true, role: 'dialog' });
    el.addEventListener('pointerdown', (e) => { if (e.target === el && job && job.back !== false) finish(null); });
    document.getElementById('app').append(el);
  }
  open = true; value = ''; at = 4; busy = false; typing = false; say = null; links = more;
  el.classList.toggle('lock', lock);
  pinBehind(false);
  el.setAttribute('aria-label', title);
  return new Promise((done) => {
    job = { title, hint, note, run, done, back: lock ? false : null, onback: back, info: only };
    if (only) pinInfo(title, only.text, only.btn || null);
    else { drawPad(); wait(secs, note); }
    el.hidden = false;
    document.documentElement.classList.add('ask-open');
    requestAnimationFrame(() => el.classList.add('shown'));
  });
}

/** A new PIN, typed twice. Resolves with it, or null. */
export async function askNewPin({ title = t('pin.new'), hint = t('pin.newHint') } = {}) {
  for (let note = ''; ;) {
    const a = await askPin({ title, hint, note, run: async (p) => p });
    if (a == null) return null;
    const b = await askPin({ title: t('pin.again'), hint: t('pin.againHint'), run: async (p) => p });
    if (b == null) return null;
    if (a === b) return a;
    note = t('pin.mismatch');
  }
}

export function pinCommand(cmd) {
  const n = KEYS.length;
  typing = false;
  if (cmd === 'back') {
    if (info && !job.info) { at = 4; drawPad(); }
    else if (value) key('erase');
    else if (job.back === false) job.onback && job.onback();
    else finish(null);
    return true;
  }
  if (cmd === 'accept') { buttons[at] && buttons[at].click(); return true; }
  if (info) return true;
  if (cmd === 'settings') { submit(); return true; }   // the same two buttons as in parts/osk.js
  if (cmd === 'menu') { key('erase'); return true; }
  if (at >= n) {
    if (cmd === 'up') at = n - 2;
    else if (cmd === 'left') at = Math.max(n, at - 1);
    else if (cmd === 'right') at = Math.min(buttons.length - 1, at + 1);
  } else if (cmd === 'left') at -= at % 3 ? 1 : 0;
  else if (cmd === 'right') at += at % 3 < 2 ? 1 : 0;
  else if (cmd === 'up') at -= at > 2 ? 3 : 0;
  else if (cmd === 'down') at = at < n - 3 ? at + 3 : buttons.length > n ? n : at;
  paint();
  return true;
}

// a keyboard types the digits themselves; Enter right after them means "done", not the key under the ring
window.addEventListener('keydown', (e) => {
  if (!open || info || e.ctrlKey || e.altKey || e.metaKey || isMenuOpen() || isUpdateOpen() || isCouchOpen() || isIdle()) return;   // over the idle screen a key only wakes
  const digit = /^[0-9]$/.test(e.key);
  if (!digit && e.key !== 'Backspace' && !(e.key === 'Enter' && typing)) return;
  e.preventDefault(); e.stopPropagation();
  document.documentElement.classList.add('kbd');
  if (e.key === 'Enter') { if (!e.repeat) submit(); return; }
  if (e.repeat && digit) return;
  typing = true;
  key(digit ? e.key : 'erase');
}, true);

