// "Anna plays Deep Rock Galactic on Steam. You can join": one card in the corner with Join and Later (to hear no more of a friend: "..." on their page). It takes no focus by itself:
// the mouse clicks it, L3 or Ctrl J goes to it. Never over a game, the launch screen, the first start or the friends list (it says the same).
import { h } from '../dom.js';
import { t } from '../i18n.js';
import { state, subscribe } from '../state.js';
import { say, markedNow } from './a11y.js';
import { isStageOpen } from './stage.js';
import { hintNode } from './glyphs.js';
import { joinFriend } from '../social.js';

const STAYS = 25000;
let el = null, timer = 0, f = -1, btns = [];

export const isJoinCard = () => !!el;
export const isJoinFocused = () => !!el && f >= 0;

/** While the card is answered the screen behind it shows no mark of its own (css/home.css, as for the top bar). */
function paint() {
  btns.forEach((b, i) => b.classList.toggle('focus', i === f));
  document.documentElement.classList.toggle('in-card', f >= 0);
}

export function closeJoinCard() {
  clearTimeout(timer);
  if (!el) return;
  const old = el;
  el = null; f = -1; btns = []; paint();
  old.classList.remove('shown');
  setTimeout(() => old.remove(), 220);
}

export function focusJoinCard() {
  if (!el) return false;
  clearTimeout(timer);   // somebody is choosing: it waits
  f = 0; paint();
  return true;
}

const over = (a, b) => a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
/** The card never hides what is marked: it goes to the lower corner when the ring comes under it, and back when it comes there. After every command (input.js). */
export function stepAside() {
  if (!el || f >= 0) return;
  requestAnimationFrame(() => {
    const m = el && f < 0 && state.input !== 'mouse' && markedNow();
    const hides = () => over(el.getBoundingClientRect(), m.getBoundingClientRect());
    if (m && hides()) { el.classList.toggle('low'); if (hides()) el.classList.toggle('low'); }   // something as high as the screen: it stays
  });
}
subscribe((keys) => { if (el && (keys.has('overlay') && ['wizard', 'friends'].includes(state.overlay) || keys.has('stage') && state.stage)) closeJoinCard(); });

export function joinCardCommand(cmd) {
  if (cmd === 'left' || cmd === 'up') f = Math.max(0, f - 1);
  else if (cmd === 'right' || cmd === 'down') f = Math.min(btns.length - 1, f + 1);
  else if (cmd === 'accept') { btns[f].click(); return true; }
  else if (cmd === 'back') { closeJoinCard(); return true; }
  paint();
  return true;
}

export function showJoinCard(j) {
  if (isStageOpen() || state.overlay === 'wizard' || state.overlay === 'friends' || Object.keys(state.running).length || document.hidden) return;
  closeJoinCard();
  const btn = (label, run) => h('button', { class: 'cbtn jc-b', type: 'button', tabindex: '-1', onclick: () => { closeJoinCard(); run(); } }, label);
  btns = [
    btn(t('soc.join'), () => joinFriend(j.key, j.gameId)),
    btn(t('soc.j.later'), () => {}),
  ];
  const line = t('soc.j.now', { g: j.title });
  el = h('div', { class: 'joincard', role: 'group', 'aria-label': t('soc.join') },
    h('p', { class: 'jc-t' }, j.name), h('p', { class: 'jc-s' }, line),
    h('div', { class: 'jc-btns' }, btns),
    state.input === 'mouse' ? null : h('div', { class: 'jc-hint' }, hintNode('card', 'soc.j.focus', state.input === 'pad' ? 'pad' : 'kbd', state.padKind)));
  document.getElementById('app').append(el);
  say(t('a11y.join', { t: j.name + '. ' + line, k: state.input === 'pad' ? 'L3' : state.platform && state.platform.os === 'macos' ? 'Cmd J' : 'Ctrl J' }));
  const mine = el;
  stepAside();
  requestAnimationFrame(() => mine.classList.add('shown'));
  timer = setTimeout(closeJoinCard, STAYS);
}
