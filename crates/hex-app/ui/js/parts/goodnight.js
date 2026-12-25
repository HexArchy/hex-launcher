// "Downloads are done, the computer sleeps in 60 s": the minute before a planned sleep or shutdown (crates/hex-app/src/awake.rs counts and
// acts; this only shows it). Whatever is pressed, moved or touched stops it and does nothing else.
import { h } from '../dom.js';
import { api } from '../ipc.js';
import { set } from '../state.js';
import { t } from '../i18n.js';
import { guardInput, stopIdle } from './idle.js';
import { toast } from './toast.js';
import { unitPx } from '../scale.js';
import { openMenu, closeMenu, isQuestionOpen } from './menu.js';
import { closeCouch } from './couch.js';
import { isStageOpen } from './stage.js';
import { isAskOpen } from './ask.js';
import { isSheetOpen } from './filtersheet.js';
import { isOskOpen } from './osk.js';
import { isPinOpen } from './pinpad.js';
import { isPromptOpen } from './prompt.js';
import { isUpdateOpen } from './update.js';

let el = null, line = null, timer = 0, ends = 0, action = null, under = [], back = null, asking = null;   // asking: the question that is open now

const paint = () => { line.textContent = t('night.' + action, { n: Math.max(0, Math.ceil((ends - performance.now()) / 1000)) }); };

/** The time has come over a game: nothing happens without a yes. Hex may be behind the game now; the question waits there. */
function askNight(what) {
  const title = t(what === 'sleep' ? 'night.game' : 'night.gameOff');
  if (isStageOpen() || isAskOpen() || isSheetOpen() || isOskOpen() || isPinOpen() || isPromptOpen() || isUpdateOpen() || isQuestionOpen()) { toast(title, 8000); return; }
  closeCouch();
  let yes = false;
  const mine = {};
  openMenu(null, [
    { label: t('ask.cancel'), run: () => {} },
    { label: t(what === 'sleep' ? 'dl.after.sleep' : 'couch.shutdown'), run: () => { yes = true; api.couchLater(null).then(() => api.couchPower(what, true)).catch((e) => { console.error(e); toast(t('couch.powerFail')); }); } },
  ], { byItself: true, title, full: true, at: { x: innerWidth / 2 - 260 * unitPx(), y: innerHeight * 0.4 },
    onclose: () => setTimeout(() => { if (asking !== mine) return; asking = null; if (!yes) off(what); }) });
  asking = mine;
}

export function showNight(p) {
  if (asking) { asking = null; closeMenu(); }
  if (!p || !p.action) return hideNight();
  hideNight();
  if (p.ask) return askNight(p.action);
  action = p.action; ends = performance.now() + p.left * 1000;
  line = h('p', { class: 'gn-line', 'aria-live': 'off' });
  paint();
  el = h('div', { class: 'goodnight', id: 'goodnight', role: 'alertdialog', 'aria-modal': 'true', 'aria-labelledby': 'gn-title' },
    h('h1', { id: 'gn-title', class: 'gn-title' }, t(p.timer ? 'night.timer' : 'night.title')), line,
    h('button', { class: 'gn-stop on', type: 'button', onclick: stop }, t('night.no')), h('p', { class: 'gn-any' }, t('night.any')));
  const app = document.getElementById('app');
  back = document.activeElement;
  under = [...app.children].filter((e) => !e.inert && e.id !== 'toast');
  under.forEach((e) => { e.inert = true; });
  app.append(el);
  stopIdle();
  guardInput(stop);
  timer = setInterval(paint, 1000);
  el.querySelector('button').focus({ preventScroll: true });
  requestAnimationFrame(() => el && el.classList.add('shown'));
}

function hideNight() {
  if (!el) return;
  const old = el;
  el = null;
  clearInterval(timer);
  guardInput(null);
  if (old.contains(document.activeElement)) document.activeElement.blur();
  old.remove();
  under.forEach((e) => { e.inert = false; });
  if (back && back !== document.body && back.isConnected) back.focus({ preventScroll: true });
  under = []; back = null;
}

function stop() {
  if (!el) return;
  const was = action;
  hideNight();
  off(was);
}
const off = (what) => api.couchLater(null).then(() => { set({ dlAfter: null }); toast(t('night.off.' + what)); }).catch((e) => { console.error(e); toast(t('couch.powerFail')); });
