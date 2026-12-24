// "Anna plays Deep Rock Galactic on Steam. You can join": one card in the corner with Join, Later and Mute. It takes no focus by itself:
// the mouse clicks it, L3 or Ctrl J goes to it. Never over a game, the launch screen, the first start or the friends list (it says the same).
import { h } from '../dom.js';
import { t } from '../i18n.js';
import { state } from '../state.js';
import { api } from '../ipc.js';
import { toast } from './toast.js';
import { say } from './a11y.js';
import { isStageOpen } from './stage.js';
import { hintNode } from './glyphs.js';
import { joinFriend, storeName } from '../social.js';

const STAYS = 25000;
let el = null, timer = 0, f = -1, btns = [];

export const isJoinCard = () => !!el;
export const isJoinFocused = () => !!el && f >= 0;

function paint() { btns.forEach((b, i) => b.classList.toggle('focus', i === f)); }

export function closeJoinCard() {
  clearTimeout(timer);
  if (!el) return;
  const old = el;
  el = null; f = -1; btns = [];
  old.classList.remove('shown');
  setTimeout(() => old.remove(), 220);
}

export function focusJoinCard() {
  if (!el) return false;
  clearTimeout(timer);   // somebody is choosing: it waits
  f = 0; paint();
  return true;
}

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
    btn(t('soc.j.mute'), async () => { try { await api.socialMute(j.key, true); toast(t('soc.muted')); } catch (e) { console.error(e); toast(t('toast.saveFail')); } }),
  ];
  el = h('div', { class: 'joincard', role: 'group', 'aria-label': t('soc.join') },
    h('p', { class: 'jc-t' }, t('soc.j.text', { n: j.name, g: j.title, p: storeName(j.platform) })),
    h('div', { class: 'jc-btns' }, btns),
    state.input === 'mouse' ? null : h('div', { class: 'jc-hint' }, hintNode('card', 'soc.j.focus', state.input === 'pad' ? 'pad' : 'kbd', state.padKind)));
  document.getElementById('app').append(el);
  say(t('a11y.join', { t: t('soc.j.text', { n: j.name, g: j.title, p: storeName(j.platform) }), k: state.input === 'pad' ? 'L3' : state.platform && state.platform.os === 'macos' ? 'Cmd J' : 'Ctrl J' }));
  const mine = el;
  requestAnimationFrame(() => mine.classList.add('shown'));
  timer = setTimeout(closeJoinCard, STAYS);
}
