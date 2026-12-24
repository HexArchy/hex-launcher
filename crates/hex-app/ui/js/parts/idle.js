// Idle screen, the watching half: after `settings.idleScreen` minutes without input the interface goes away and leaves the user's own
// pictures (parts/idlescreen.js, loaded the first time). Off = no timer at all. Any input brings the place back and does nothing else; it is
// taken before input.js sees it. The page keeps nothing awake, so the system's own screen-off still comes.
import { api } from '../ipc.js';
import { state, set, subscribe } from '../state.js';
import { isStageOpen } from './stage.js';
import { isAskOpen } from './ask.js';
import { isPromptOpen } from './prompt.js';
import { isPinOpen } from './pinpad.js';
import { isUpdateOpen } from './update.js';
import { isMenuOpen } from './menu.js';
import { isSheetOpen } from './filtersheet.js';
import { isCouchOpen } from './couch.js';
import { isOskOpen } from './osk.js';

const LOW_BATTERY = 30, BATTERY_MS = 5 * 60000;
const MOVE_PX = 8;   // a jittering sensor stays around its anchor and never gets there

let last = 0, timer = 0, batteryTimer = 0, scene = null, starting = false, anyFocus = false;
let ax = 0, ay = 0, wokeKey = null, wokePointer = false;

/** Something that every input ends and that must get it alone (goodnight.js); null = nothing. */
let guard = null;
export const guardInput = (fn) => { guard = fn; };

export const isIdle = () => !!scene;

/** Something is going on that the pictures must not cover. */
function busy() {
  const ae = document.activeElement;
  return !!guard || document.hidden || (!anyFocus && !document.hasFocus()) || Object.keys(state.running || {}).length > 0 || isStageOpen() || !!state.opening
    || state.overlay === 'downloads' || state.overlay === 'wizard' || isAskOpen() || isPinOpen() || isPromptOpen() || isUpdateOpen() || isOskOpen()
    || !!(ae && ae.matches('input:not([type=checkbox]), textarea, iframe'))
    || [...document.querySelectorAll('video')].some((v) => !v.paused) || !!document.querySelector('.pview:not([hidden]) iframe');
}
const batteryLow = async () => { try { const b = (await api.couchStatus()).battery; return !!b && !b.charging && b.percent < LOW_BATTERY; } catch { return false; } };

const wait = () => (state.settings.idleScreen || 0) * 60000;
function arm(ms = wait()) {
  clearTimeout(timer);
  timer = wait() && !document.hidden ? setTimeout(due, Math.max(1000, ms)) : 0;
}
/** One timer that looks at the time of the last input, instead of a new timer per input. */
function due() {
  if (!wait() || scene || starting) return;
  const left = last + wait() - performance.now();
  if (left > 0) { arm(left); return; }
  if (busy()) { last = performance.now(); arm(); return; }   // the minutes count from the end of it
  start();
}

/** Shows the pictures now. `force`: design-time, without a focused window. */
export async function start(force = false) {
  if (scene || starting) return;
  anyFocus = force; starting = true;
  const at = last, still = () => at === last && !busy();
  let next = null;
  try {
    if (!(await batteryLow()) && still()) {
      const m = await import('./idlescreen.js');
      next = await m.createIdleScreen({ shots: !!state.settings.idleShots, favs: !!state.settings.idleFavs, still });
    }
  } catch (e) { console.error(e); }
  starting = false;
  if (!next || !still()) { next?.leave(); last = performance.now(); arm(); return; }
  scene = next;
  scene.show();
  batteryTimer = setInterval(async () => { if (await batteryLow()) leave(); }, BATTERY_MS);
}

function leave() {
  last = performance.now();
  if (!scene) return;
  clearInterval(batteryTimer);
  const s = scene;
  scene = null; anyFocus = false;
  s.leave();
  arm();
}
/** Something comes that must be seen. */
export const stopIdle = () => leave();

/** Every input passes here. True when it only woke the interface and must do nothing else; `accept` opens the page of the game in the picture. */
export function idleInput(accept = false) {
  if (guard) { last = performance.now(); guard(); return true; }
  if (!scene) { last = performance.now(); return false; }
  const id = accept && !state.overlay && !isMenuOpen() && !isSheetOpen() && !isCouchOpen() ? scene.game() : null;
  leave();
  if (id && !(state.screen === 'page' && state.pageId === id)) set({ pageId: id, pageOver: null, pageFrom: state.screen === 'page' ? state.pageFrom : state.screen, screen: 'page' });
  return true;
}

const eat = (e) => { e.preventDefault(); e.stopImmediatePropagation(); };

/** Before mountInput: its listeners sit on the same window, and the first one decides. */
export function mountIdle() {
  const on = (type, fn) => window.addEventListener(type, fn, { capture: true, passive: false });
  on('keydown', (e) => {
    if (idleInput(e.key === 'Enter')) { wokeKey = e.code; eat(e); } else if (wokeKey === e.code && e.repeat) eat(e); else wokeKey = null;   // still held down
  });
  on('keyup', (e) => { if (wokeKey === e.code) { wokeKey = null; eat(e); } });
  on('pointerdown', (e) => { wokePointer = idleInput(); if (wokePointer) eat(e); });
  // the click follows its pointerup at once; later ones (Enter on a button makes one too) are meant. Before the line below, which stops the event
  for (const type of ['pointerup', 'pointercancel']) window.addEventListener(type, () => setTimeout(() => { wokePointer = false; }, 50), { capture: true });
  for (const type of ['mousedown', 'mouseup', 'pointerup', 'click', 'contextmenu', 'dblclick']) on(type, (e) => { if (wokePointer) eat(e); });
  window.addEventListener('wheel', (e) => { if (idleInput()) e.stopImmediatePropagation(); }, { capture: true, passive: true });
  window.addEventListener('pointermove', (e) => {
    if (Math.hypot(e.screenX - ax, e.screenY - ay) < MOVE_PX) return;
    ax = e.screenX; ay = e.screenY;
    if (idleInput()) e.stopImmediatePropagation();
  }, { capture: true, passive: true });
  window.addEventListener('focus', () => { if (!scene) last = performance.now(); });
  window.addEventListener('blur', () => { if (!anyFocus) leave(); });
  document.addEventListener('visibilitychange', () => { leave(); arm(); });
  let was = wait();
  subscribe((keys) => {
    if (scene && busy()) leave();
    if (keys.has('settings') && wait() !== was) { was = wait(); last = performance.now(); arm(); }
  });
  last = performance.now();
  arm();
}
