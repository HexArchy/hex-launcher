// Two cards in the frame of parts/ask.js: "a store waits for you in its own window", and an itch.io licence, shown whole.
// Neither traps: Back hides the first (the question stays in Downloads and on the game) and declines the second.
import { h } from '../dom.js';
import { t } from '../i18n.js';
import { state, set, subscribe } from '../state.js';
import { unitPx } from '../scale.js';
import { promptTitle, promptHint, showLabel, showPrompt, dropPrompt, padText } from '../prompts.js';
import { isMenuOpen, calm } from './menu.js';
import { isSheetOpen } from './filtersheet.js';
import { isAskOpen, cardShown } from './ask.js';
import { isStageOpen } from './stage.js';

let root = null, now = null, f = 0;   // now: { kind: 'prompt' | 'licence', key, btns, text?, back }
let quiet = () => false;              // these cards come by themselves (menu.js, `calm`); a licence starts on its text and needs none
let early = () => false;              // the first moment of a licence: a second press of Play does not mark "No"
let done = null;                      // resolves the licence
let wait = 0;                         // timer, only while a question cannot be shown yet
const hidden = new Set();             // questions the user has put away

export const isPromptOpen = () => !!now;
export const promptHints = () => [...(now && now.text ? [['move', 'hint.read']] : []), ['accept', 'hint.select'], ['back', now && now.text ? 'pr.lic.no' : 'hint.close']];

const keyOf = (p) => p.source + ':' + p.kind + ':' + (p.id || '');
const paint = () => { now.btns.forEach((b, i) => b.classList.toggle('focus', i === f)); now.text?.classList.toggle('focus', f < 0); };

function open(card, label, body) {
  if (!root) {
    root = h('div', { class: 'ask prompt', hidden: true, role: 'dialog' });
    root.addEventListener('pointerdown', (e) => { if (e.target === root && now && !now.text) now.back(); });
    document.getElementById('app').append(root);
  }
  if (!now || now.what !== card.what) quiet = calm(!card.text);   // the same question drawn again (another pad) goes on
  now = card;
  root.setAttribute('aria-label', label);
  root.classList.toggle('lic', !!card.text);
  root.classList.remove('pair');
  root.replaceChildren(h('div', { class: 'ask-box' }, body, h('div', { class: 'ask-btns' }, card.btns)));
  root.hidden = false;
  cardShown('prompt', true);
  paint();
  requestAnimationFrame(() => { if (now) root.classList.add('shown'); });
  set({ card: card.key });
}
function close() {
  now = null;
  root.classList.remove('shown');
  cardShown('prompt', false);
  setTimeout(() => { if (!now) root.hidden = true; }, 180);
  set({ card: null });
}
const button = (label, run, cls = '') => h('button', { class: 'cbtn ' + cls, type: 'button', tabindex: '-1', onclick: () => { if (!quiet()) run(); } }, label);

function sync() {
  if (now && (now.text || now.held)) return;
  for (const k of hidden) if (!state.prompts.some((p) => keyOf(p) === k)) hidden.delete(k);
  // a dialog, the update or the launch screen has its own say first
  const busy = isStageOpen() || (!now && (isMenuOpen() || isSheetOpen() || isAskOpen() || /^upd/.test(state.card || '')));
  const p = busy ? null : state.prompts.find((x) => !hidden.has(keyOf(x)));
  const key = p ? keyOf(p) + state.input + state.padMouse + state.padKind + state.padSwap : null;
  // the menu or dialog in the way has no event of its own when it closes
  if (busy && !now && !wait && state.prompts.length) wait = setTimeout(() => { wait = 0; if (!now) sync(); }, 700);
  if (!p) { if (now) close(); return; }
  if (now && now.key === key) return;
  if (!now) f = 0;
  const title = promptTitle(p.kind, p.source);
  const btns = [p.canShow === false ? null : button(showLabel(p), () => showPrompt(p)), button(t('pr.stop'), () => dropPrompt(p), 'ghost')].filter(Boolean);
  open({ kind: 'prompt', what: keyOf(p), key, btns, back: () => { hidden.add(keyOf(p)); sync(); } }, title, [
    h('h2', null, title), p.title ? h('p', { class: 'pr-game' }, p.title) : null, h('p', null, promptHint(p.kind, p.source)),
    state.input === 'pad' && p.kind !== 'silent' ? h('p', { class: 'pr-pad' }, padText(p.kind)) : null,
  ]);
}

/** A card another part of Hex holds up until it closes it: `{ title, text, buttons: [label, run][], back, pair, focus }` (`pair`: two equal cards, with Cancel below them, `focus`: the button to start on, `byItself`: false for one that a press opened at once) -> `{ add(node), close() }`. */
export function holdCard({ title, text = '', buttons, back, pair = false, focus = 0, byItself = true }) {
  if (done) done(false);
  f = focus;
  const card = { kind: 'held', held: true, what: 'held-' + title, key: 'held-' + title, btns: buttons.map(([label, run], i) => button(label, run, i || pair || buttons.length < 2 ? 'ghost' : '')), back, pair };
  const body = h('div', null, h('h2', null, title), text ? h('p', null, text) : null);
  open(card, title, [body]);
  if (!byItself) quiet = calm(false);
  root.classList.toggle('pair', pair);
  return { add: (n) => body.append(n), close: () => { if (now === card) { close(); sync(); } } };
}

/** The whole text; the focus starts on it, never on a button, and goes from there to "No": "I accept" is one step further. True only when the user presses "I accept". */
export function askLicence(title, text) {
  if (done) done(false);
  return new Promise((res) => {
    const end = (yes) => { const cb = done; done = null; close(); sync(); if (cb) cb(yes); };
    done = res;
    f = -1;
    const body = h('div', { class: 'pr-text' }, text);
    const head = t('pr.lic.title', { t: title });
    open({ kind: 'licence', key: 'licence', text: body, back: () => end(false), btns: [button(t('pr.lic.yes'), () => end(true)), button(t('pr.lic.no'), () => end(false), 'ghost')] }, head,
      [h('h2', null, head), h('p', null, t('pr.lic.hint')), body]);
    body.scrollTop = 0;
    early = calm();
  });
}

export function promptCommand(cmd) {
  const step = { up: -1, down: 1 }[cmd];
  if (cmd === 'back') { now.back(); return true; }
  if (now.text && step && f < 0) {
    const b = now.text, end = b.scrollTop + b.clientHeight >= b.scrollHeight - 2;
    if (step > 0 && end) f = now.btns.length - 1;
    else b.scrollTop += step * 160 * unitPx();
  } else if (now.text && cmd === 'up') f = -1;
  else if (now.pair && step) { const end = now.btns.length - 1; if (step > 0 && f < end) { now.from = f; f = end; } else if (step < 0 && f === end) f = now.from ?? end - 1; }
  else if (cmd === 'left') f = f < 0 ? now.btns.length - 1 : Math.max(0, f - 1);
  else if (cmd === 'right') f = f < 0 ? now.btns.length - 1 : Math.min(now.btns.length - 1, f + 1);
  else if (cmd === 'accept') { if (f >= 0) { now.btns[f].click(); return true; } if (!early()) f = now.btns.length - 1; }   // from the text it goes to "No", it answers nothing
  paint();
  return true;
}
/** Right stick. */
export function promptScroll(px) { if (now && now.text) now.text.scrollTop += px; }

export function mountPrompts() {
  subscribe((keys) => { if (keys.has('prompts') || keys.has('stage') || ['input', 'padMouse', 'padKind', 'padSwap'].some((k) => keys.has(k)) || (keys.has('overlay') && state.prompts.length)) sync(); });
}
