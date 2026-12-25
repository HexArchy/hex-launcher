// On-screen keyboard for gamepad text input. It edits a real <input>: every key writes to its value and fires `input`, so the owner
// needs no special code. Gamepad: d-pad moves, A types, X backspace, Y space, View letters / symbols, LB/RB language, Start done, B closes.
import { h, ico } from '../dom.js';
import { t, lang, otherLang } from '../i18n.js';
import { hintNodes } from './glyphs.js';
import { state, subscribe } from '../state.js';
import { capital, isCjk } from '../langs.js';

const ROWS = {
  ru: ['йцукенгшщзхъ', 'фывапролджэ', '^ячсмитьбю<'],
  en: ['qwertyuiop', 'asdfghjkl', '^zxcvbnm<'],
  // the national layout; letters with accents have keys of their own at the end of the rows, a pad has no dead keys
  de: ['qwertzuiopü', 'asdfghjklöä', '^yxcvbnmß<'],
  fr: ['azertyuiopéèëï', 'qsdfghjklmùàç\'', '^wxcvbnêâîôû<'],
  es: ['qwertyuiopáéí', 'asdfghjklñóúü', '^zxcvbnm¿¡<'],
  'pt-BR': ['qwertyuiopáâãà', 'asdfghjklçéêí', '^zxcvbnmóôõú<'],
  pl: ['qwertyuiopęó', 'asdfghjklłąś', '^zxcvbnmżźćń<'],
  tr: ['qwertyuıopğü', 'asdfghjklşi', '^zxcvbnmöç<'],
  uk: ['йцукенгшщзхї', "фівапролджє'", '^ячсмитьбюґ<'],
  // Chinese, Japanese and Korean have no row: their letters come from an input method, and that is the system's (or the phone's) work
  sym: ['1234567890', '-_.,:/@#&+', '?!%=()~*"\''],
  num: ['123', '456', '789', '.0<'],
};
// in a row string, ^ is shift and < is backspace
const BOTTOM = ['mode', 'lang', 'space', 'done'], BOTTOM_ONE = ['mode', 'space', 'done'];

let el = null, open = false, target = null, onDone = null, onClose = null;
let layout = 'en', letters = 'en', pair = ['en', 'ru'], shift = false, kind = 'text';
let pressHeld = false;  // opened by an A / Enter press that is still down: it must be released before the keyboard types
let openedAt = 0;       // the press that opened the keyboard must not also type the focused key
let grid = [], r = 0, c = 0;   // grid[row][col] = { id, node, ... }

export const isOskOpen = () => open;
/** The field the keyboard types into, or null when it is closed. */
export const oskTarget = () => (open ? target : null);

function keysOf(name) {
  const rows = ROWS[name].map((s) => [...s].map((ch) => (ch === '^' ? { id: 'shift' } : ch === '<' ? { id: 'bksp' } : { id: 'ch', ch })));
  const bottom = kind === 'number' ? [{ id: 'done' }] : (pair.length > 1 ? BOTTOM : BOTTOM_ONE).map((id) => ({ id }));
  return [...rows, bottom];
}

function labelOf(k) {
  switch (k.id) {
    case 'ch': return shift ? capital(k.ch, letters) : k.ch;
    case 'shift': return ico('shiftkey');
    case 'bksp': return ico('backspace');
    case 'mode': return layout === 'sym' ? t(letters === 'ru' || letters === 'uk' ? 'osk.abcRu' : 'osk.abcEn') : '123';
    case 'lang': return letters.slice(0, 2).toUpperCase();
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
  // symbols are a key right above the line; Done is far from the letters, so its button is told; Back closes the keyboard and leaves the text
  const tips = [['accept', 'osk.hType'], ['menu', 'osk.hDel'], ...(kind === 'number' ? [] : [['search', 'osk.hSpace']]), ['settings', 'osk.done'], ['back', 'hint.close']];
  const how = kind === 'text' && isCjk(lang()) ? h('p', { class: 'osk-how' }, t('osk.ime')) : null;
  el.replaceChildren(...[how, box, h('div', { class: 'osk-hint' }, hintNodes(tips, 'pad', state.padKind))].filter(Boolean));
  r = Math.min(r, grid.length - 1); c = Math.min(c, grid[r].length - 1);
  paint();
}

// another pad was picked up: its own marks
subscribe((keys) => { if (open && (keys.has('padKind') || keys.has('padSwap'))) draw(); });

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

function otherLetters() { if (pair.length < 2) return; letters = pair[pair[0] === letters ? 1 : 0]; layout = letters; shift = false; draw(); }

function press(k) {
  if (k.id === 'ch') {
    const ch = shift ? capital(k.ch, letters) : k.ch;
    write((v) => (target.maxLength > 0 && v.length >= target.maxLength ? v : v + ch));
    if (shift) { shift = false; draw(); }
  } else if (k.id === 'shift') { shift = !shift; draw(); }
  else if (k.id === 'bksp') backspace();
  else if (k.id === 'space') space();
  else if (k.id === 'mode') { layout = layout === 'sym' ? letters : 'sym'; shift = false; draw(); }
  else if (k.id === 'lang') otherLetters();
  else if (k.id === 'done') done();
}

const backspace = () => write((v) => [...v].slice(0, -1).join(''));
const space = () => write((v) => (kind === 'number' || !v || v.endsWith(' ') || (target.maxLength > 0 && v.length >= target.maxLength) ? v : v + ' '));

function done() { const cb = onDone; close(); cb && cb(); }

/** Opens the keyboard for `input`. opts: { kind: 'text' | 'number' | 'url', ondone (Done key), onclose (any close), press }. */
export function openOsk(input, opts = {}) {
  if (open) close(true);
  if (!el) {
    el = h('div', { class: 'osk', role: 'group', 'aria-label': t('osk.title') });
    el.addEventListener('pointerdown', (e) => e.preventDefault());   // a key click must not take the focus from the field
    document.getElementById('app').append(el);
  }
  target = input; kind = opts.kind || 'text'; onDone = opts.ondone || null; onClose = opts.onclose || null;
  pair = [lang(), otherLang()].filter((l) => ROWS[l]);
  if (!pair.length) pair = ['en'];
  letters = kind === 'url' ? 'en' : pair[0];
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

/** The A button / Enter key was released: the press that opened the keyboard is over. */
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
    case 'menu': backspace(); return true;
    case 'search': space(); return true;
    case 'filters': case 'pageLeft': case 'pageRight': {   // letters <-> symbols
      if (kind === 'number') return true;
      layout = layout === 'sym' ? letters : 'sym'; shift = false; draw(); return true;
    }
    case 'prevTab': case 'nextTab': {   // language
      if (kind === 'number') return true;
      otherLetters(); return true;
    }
    case 'settings': done(); return true;
    case 'back': close(false); return true;
    default: return true;
  }
  paint();
  return true;
}

/** The field lost focus: the on-screen keyboard has nothing to type into. */
document.addEventListener('focusout', (e) => { if (open && e.target === target) setTimeout(() => { if (open && document.activeElement !== target) close(false); }, 0); }, true);
