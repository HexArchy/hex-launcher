// "Downloads are done, the computer sleeps in 60 s": the minute before a planned sleep or shutdown (crates/hex-app/src/awake.rs counts and
// acts; this only shows it). Whatever is pressed, moved or touched stops it and does nothing else.
import { h } from '../dom.js';
import { api } from '../ipc.js';
import { t } from '../i18n.js';
import { guardInput, stopIdle } from './idle.js';
import { toast } from './toast.js';

let el = null, line = null, timer = 0, ends = 0, action = null, under = [], back = null;

const paint = () => { line.textContent = t('night.' + action, { n: Math.max(0, Math.ceil((ends - performance.now()) / 1000)) }); };

export function showNight(p) {
  if (!p || !p.action) return hideNight();
  hideNight();
  action = p.action; ends = performance.now() + p.left * 1000;
  line = h('p', { class: 'gn-line', 'aria-live': 'off' });
  paint();
  el = h('div', { class: 'goodnight', id: 'goodnight', role: 'alertdialog', 'aria-modal': 'true', 'aria-labelledby': 'gn-title' },
    h('h1', { id: 'gn-title', class: 'gn-title' }, t('night.title')), line,
    h('button', { class: 'gn-stop on', type: 'button', onclick: stop }, t('night.stop')), h('p', { class: 'gn-any' }, t('night.any')));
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
  api.couchLater(null).then(() => toast(t('night.off.' + was))).catch((e) => { console.error(e); toast(t('couch.powerFail')); });
}
