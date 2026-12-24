// Hex on the phone, the side of the launcher's page: while a phone is connected it says what is on screen, and does the steps the phone
// sends. What a phone may do is decided in Rust (crates/hex-phone/src/policy.rs); here a step is only checked against the screen it was meant for.
import { api, onPhone } from './ipc.js';
import { state, set, feature, gameById, isChild } from './state.js';
import { isPinOpen } from './parts/pinpad.js';
import { t, lang } from './i18n.js';
import { play } from './actions.js';
import { remoteCommand } from './input.js';
import { toast } from './parts/toast.js';
import { isAskOpen, isReviewOpen } from './parts/ask.js';
import { isCouchOpen } from './parts/couch.js';
import { idleInput } from './parts/idle.js';
import { isSheetOpen } from './parts/filtersheet.js';
import { isJoinFocused } from './parts/joincard.js';
import { isMenuOpen } from './parts/menu.js';
import { isOskOpen, oskTarget, closeOsk } from './parts/osk.js';
import { isPromptOpen } from './parts/prompt.js';
import { isStageOpen } from './parts/stage.js';
import { isUpdateOpen } from './parts/update.js';
import { holdsKey } from './keyshape.js';

const LOOK_MS = 150;
const COMMANDS = { up: 'up', down: 'down', left: 'left', right: 'right', ok: 'accept', back: 'back' };
const TYPES = new Set(['text', 'search', 'url', 'email', 'number', 'tel', 'password']);

let active = false, timer = 0, sent = '';
let fieldEl = null, fieldId = 0;

/** The same order as in input.js: what would get a key press. */
function layer() {
  if (state.opening) return 'opening';
  if (isCouchOpen()) return 'couch';
  if (isStageOpen()) return 'stage';
  if (isUpdateOpen()) return 'update';
  if (isOskOpen()) return 'keys';
  if (isPinOpen()) return 'pin';   // closed to the phone: a PIN is typed at the screen it guards
  if (isReviewOpen()) return 'review';   // its yes sends something away: that is for the PC only
  if (isAskOpen()) return 'ask';
  if (isSheetOpen()) return 'filters';
  if (isMenuOpen()) return 'menu';
  if (isJoinFocused()) return 'join';
  if (isPromptOpen()) return 'prompt';
  return '';
}

/** A hidden game, or the list of them, must not be steered to or seen from a phone. */
function onHidden() {
  if (state.screen === 'library' && state.segment === 'hidden') return true;
  const id = state.screen === 'page' ? state.pageId : state.screen === 'library' ? state.libFocusId : state.screen === 'home' ? state.focusId : null;
  const g = id && gameById(id);
  return !!(g && g.hidden);
}

function field() {
  const el = isOskOpen() ? oskTarget() : document.activeElement;
  const ok = el && !el.readOnly && !el.disabled && (el.tagName === 'TEXTAREA' || (el.tagName === 'INPUT' && TYPES.has(el.type)));
  if (!ok) { fieldEl = null; return null; }
  // another number each time a field gets the focus: a late letter never lands in the next one
  if (el !== fieldEl) { fieldEl = el; fieldId++; }
  const title = isAskOpen() && document.querySelector('.ask h2');
  return {
    id: fieldId, label: (title && title.textContent) || el.getAttribute('aria-label') || el.placeholder || '',
    value: el.type === 'password' || holdsKey(el.value) ? '' : el.value.slice(0, 2000), max: el.maxLength > 0 ? el.maxLength : 0, lines: el.tagName === 'TEXTAREA',
  };
}

export function look() {
  return { front: !document.hidden && document.hasFocus(), screen: state.screen, overlay: state.overlay || '', layer: layer(), hidden: onHidden(), field: field() };
}

function report() {
  if (!active) return;
  const now = look(), text = JSON.stringify(now) + lang();
  if (text === sent) return;
  sent = text;
  api.phoneReport(now, lang()).catch((e) => { console.error(e); sent = ''; });
}

function setActive(on) {
  if (on === active) return;
  active = on;
  set({ phoneHere: on });
  sent = '';
  clearInterval(timer);
  if (on) { timer = setInterval(report, LOOK_MS); report(); }
}

export function onStep({ step, screen, overlay, layer: at }) {
  const now = look();
  if (!COMMANDS[step] || !now.front || now.screen !== screen || now.overlay !== overlay || now.layer !== at) return false;
  // the steps before this one may have led to a hidden game, and the report about that is still on its way
  if (now.hidden && step !== 'back') return false;
  // under the idle pictures nobody sees what a step does: the first one only wakes the screen, as with a gamepad
  if (!idleInput(step === 'ok')) remoteCommand(COMMANDS[step]);
  report();
  return true;
}

export function onText({ field: id, text, done }) {
  const f = field();
  if (!f || f.id !== id || !document.hasFocus()) return false;
  idleInput();
  const el = fieldEl;
  if (el.value !== text) {
    el.value = text;
    el.dispatchEvent(new Event('input', { bubbles: true }));
  }
  if (done) {
    if (isOskOpen()) closeOsk();
    for (const type of ['keydown', 'keyup']) el.dispatchEvent(new KeyboardEvent(type, { key: 'Enter', code: 'Enter', bubbles: true, cancelable: true }));
  }
  report();
  return true;
}

export function bindPhone() {
  onPhone('changed', ({ active: on, paired }) => {
    setActive(!!on);
    if (paired != null) toast(t('phone.paired', { name: paired || t('phone.unnamed') }), 5000);
  });
  onPhone('step', onStep);
  onPhone('text', onText);
  document.addEventListener('visibilitychange', report);   // a hidden page looks once a second at best
  onPhone('play', (id) => { if (gameById(id)) play(id); });
  // a phone may have come back before this page was ready
  setTimeout(() => { if (feature('phone') && !isChild()) api.phoneStatus().then((s) => setActive(s.active)).catch(() => {}); }, 3000);
}
