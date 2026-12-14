// On-screen keyboard for gamepad text input (search, profile link, custom price). It edits a real <input>: every key writes to its value and
// fires `input`, so the owner (live search, the ask dialog) needs no special code. Mouse: click keys. Gamepad: d-pad moves, A types,
// X = backspace, Y = space, Select/View = language / symbols, Start = done, B closes (the text stays). It never traps: B always leaves.
import { h, ico } from '../dom.js';
import { t, lang } from '../i18n.js';
import { hintNodes } from './glyphs.js';
import { state } from '../state.js';

const ROWS = {
  ru: ['йцукенгшщзхъ', 'фывапролджэ', '^ячсмитьбю<'],
  en: ['qwertyuiop', 'asdfghjkl', '^zxcvbnm<'],
  sym: ['1234567890', '-_.,:/@#&+', '?!%=()~*"\''],
  num: ['123', '456', '789', '.0<'],
};
// special key ids inside a row string: ^ shift, < backspace
const BOTTOM = ['mode', 'lang', 'space', 'done'];

let el = null, open = false, target = null, onDone = null, onClose = null;
let layout = 'en', letters = 'en', shift = false, kind = 'text';
let pressHeld = false;  // opened by an A / Enter press that is still down: it must be let go before the keyboard types
let openedAt = 0;      // the press that opened the keyboard (A / Enter) must not also type the focused key
let grid = [], r = 0, c = 0;      // grid[row][col] = { id, label, node }

export const isOskOpen = () => open;
/** True when the keyboard should come up by itself (the last input was the gamepad). */
export const oskTarget = () => (open ? target : null);

function keysOf(name) {
  const rows = ROWS[name].map((s) => [...s].map((ch) => (ch === '^' ? { id: 'shift' } : ch === '<' ? { id: 'bksp' } : { id: 'ch', ch })));
  const bottom = kind === 'number' ? [{ id: 'done' }] : BOTTOM.map((id) => ({ id }));
  return [...rows, bottom];
}

function labelOf(k) {
  switch (k.id) {
    case 'ch': return shift ? k.ch.toUpperCase() : k.ch;
    case 'shift': return ico('shiftkey');
    case 'bksp': return ico('backspace');
    case 'mode': return layout === 'sym' ? t(letters === 'ru' ? 'osk.abcRu' : 'osk.abcEn') : '123';
    case 'lang': return letters === 'ru' ? 'RU' : 'EN';
    case 'space': return t('osk.space');
    case 'done': return t('osk.done');
    default: return '';
  }
}

function draw() {
  const name = kind === 'number' ? 'num' : layout;
  const rows = keysOf(name);
  grid = rows.map((row) => row.map((k) => ({ ...k })));
  const box = h('div', { class: 'osk-box osk-' + name });
  grid.forEach((row, ri) => {
    const line = h('div', { class: 'osk-row' });
    row.forEach((k, ci) => {
      k.node = h('button', { class: 'osk-key k-' + k.id, type: 'button', tabindex: '-1', 'aria-label': k.id === 'bksp' ? t('osk.bksp') : k.id === 'shift' ? t('osk.shift') : null,
        onclick: () => { r = ri; c = ci; press(k); paint(); } }, labelOf(k));
      k.node.addEventListener('pointerenter', () => { r = ri; c = ci; paint(); });
      if (k.id === 'shift') k.node.classList.toggle('is-on', shift);
      line.append(k.node);
    });
    box.append(line);
  });
  const tips = [['accept', 'osk.hType'], ['menu', 'osk.hDel'], ...(kind === 'number' ? [] : [['search', 'osk.hSpace'], ['filters', 'osk.hMode']]), ['settings', 'osk.hDone'], ['back', 'osk.hClose']];
  el.replaceChildren(box, h('div', { class: 'osk-hint' }, hintNodes(tips, 'pad', state.padKind)));
  r = Math.min(r, grid.length - 1); c = Math.min(c, grid[r].length - 1);
  paint();
}

function paint() {
  grid.forEach((row, ri) => row.forEach((k, ci) => k.node.classList.toggle('focus', ri === r && ci === c)));
}

function write(fn) {
  if (!target) return;
  const v = fn(target.value);
  if (v === target.value) return;
  target.value = v;
  target.dispatchEvent(new Event('input', { bubbles: true }));
}

function press(k) {
  if (k.id === 'ch') {
    const ch = shift ? k.ch.toUpperCase() : k.ch;
    write((v) => (target.maxLength > 0 && v.length >= target.maxLength ? v : v + ch));
    if (shift) { shift = false; draw(); }
  } else if (k.id === 'shift') { shift = !shift; draw(); }
  else if (k.id === 'bksp') backspace();
  else if (k.id === 'space') space();
  else if (k.id === 'mode') { layout = layout === 'sym' ? letters : 'sym'; shift = false; draw(); }
  else if (k.id === 'lang') { letters = letters === 'ru' ? 'en' : 'ru'; layout = letters; shift = false; draw(); }
  else if (k.id === 'done') done();
}

const backspace = () => write((v) => [...v].slice(0, -1).join(''));
const space = () => write((v) => (kind === 'number' || !v || v.endsWith(' ') || (target.maxLength > 0 && v.length >= target.maxLength) ? v : v + ' '));

function done() { const cb = onDone; close(); cb && cb(); }

/** Open the keyboard for `input`. opts: { kind: 'text' | 'number' | 'url', ondone, onclose } (ondone = the Done key, onclose = any close). */
export function openOsk(input, opts = {}) {
  if (open) close(true);
  if (!el) {
    el = h('div', { class: 'osk', role: 'group', 'aria-label': t('osk.title') });
    el.addEventListener('pointerdown', (e) => e.preventDefault());   // clicking a key must not steal the focus from the field
    document.getElementById('app').append(el);
  }
  target = input; kind = opts.kind || 'text'; onDone = opts.ondone || null; onClose = opts.onclose || null;
  letters = kind === 'url' ? 'en' : lang() === 'ru' ? 'ru' : 'en';
  layout = letters; shift = false; r = 0; c = 0;
  open = true;
  openedAt = performance.now();
  pressHeld = !!opts.press;
  draw();
  el.hidden = false;
  document.documentElement.classList.add('osk-open');
  requestAnimationFrame(() => el.classList.add('shown'));
  if (document.activeElement !== input) input.focus();
}

/** The A button / Enter key was let go: the press that opened the keyboard is over. */
export const oskRelease = () => { pressHeld = false; };
window.addEventListener('keyup', (e) => { if (e.key === 'Enter') pressHeld = false; }, true);

export function closeOsk() { close(false); }

function close(quiet) {
  if (!open) return;
  open = false;
  el.classList.remove('shown');
  document.documentElement.classList.remove('osk-open');
  const cb = onClose; onClose = null; onDone = null; target = null;
  setTimeout(() => { if (!open) el.hidden = true; }, 180);
  if (!quiet && cb) cb();
}

export function oskCommand(cmd) {
  if (!open) return false;
  const row = grid[r];
  switch (cmd) {
    case 'left': c = Math.max(0, c - 1); break;
    case 'right': c = Math.min(row.length - 1, c + 1); break;
    case 'up': case 'down': {
      const nr = r + (cmd === 'up' ? -1 : 1);
      if (nr < 0 || nr >= grid.length) break;
      c = Math.round(row.length > 1 ? (c / (row.length - 1)) * (grid[nr].length - 1) : 0);
      r = nr;
      break;
    }
    case 'accept': if (pressHeld || performance.now() - openedAt < 150) return true; press(grid[r][c]); if (open) paint(); return true;
    case 'menu': backspace(); return true;                           // X
    case 'search': space(); return true;                             // Y
    case 'filters': case 'pageLeft': case 'pageRight': {             // Select/View, LT/RT: letters <-> symbols
      if (kind === 'number') return true;
      layout = layout === 'sym' ? letters : 'sym'; shift = false; draw(); return true;
    }
    case 'prevTab': case 'nextTab': {                                // LB/RB: language
      if (kind === 'number') return true;
      letters = letters === 'ru' ? 'en' : 'ru'; layout = letters; shift = false; draw(); return true;
    }
    case 'settings': done(); return true;                            // Start
    case 'back': close(false); return true;
    default: return true;
  }
  paint();
  return true;
}

/** Physical keyboard focus left the field: the on-screen one has nothing to type into. */
document.addEventListener('focusout', (e) => { if (open && e.target === target) setTimeout(() => { if (open && document.activeElement !== target) close(false); }, 0); }, true);
