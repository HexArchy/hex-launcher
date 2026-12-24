// What is left of a child's play time today: a fact in the system menu, and beside the clock for the last half hour. The backend counts (src/family/clock.rs).
import { h } from '../dom.js';
import { api } from '../ipc.js';
import { state, set, subscribe, isChild } from '../state.js';
import { fmtDur } from '../util.js';
import { t } from '../i18n.js';
import { everySeen } from './quiet.js';

const SOON = 30;   // minutes

const mine = () => { const f = state.family; return isChild() && f && f.children ? f.children[f.profile] : null; };
/** Minutes; null without a limit, and for everybody who is no child. */
export function minutesLeft() {
  const me = mine();
  return me && me.left != null ? me.left : null;
}
export function leftText() {
  const n = minutesLeft();
  return n == null ? '' : n ? t('left.today', { t: fmtDur(n * 60) }) : t(mine().why === 'evening' ? 'fam.no.evening' : 'fam.no.day');
}
export async function readLeft() {
  if (!isChild()) return;
  try { set({ family: await api.familyState() }); } catch (e) { console.error(e); }
}

/** For the top bar; null in a profile without limits of a parent. */
export function leftSign() {
  if (!isChild()) return null;
  const el = h('span', { class: 'tleft', hidden: true });
  const paint = () => { const n = minutesLeft(); el.hidden = n == null || n > SOON; el.textContent = el.hidden ? '' : leftText(); };
  subscribe((keys) => { if (keys.has('family')) paint(); });
  everySeen(readLeft, 60000);
  paint();
  return el;
}
