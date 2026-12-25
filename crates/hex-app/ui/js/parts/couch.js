// The system menu: a panel over any screen with sound, batteries, network, clock and sleep / restart / shut down / exit.
// Opens with F10, a click of the right stick, or the clock. What the system does not support is not in the list.
// It never touches state.screen / state.overlay, so closing it leaves the screen below exactly as it was.
import { h, ico } from '../dom.js';
import { api } from '../ipc.js';
import { t, locale } from '../i18n.js';
import { state, set, subscribe, gameById, isChild, placeNow } from '../state.js';
import { clockText, fmtDur, percent } from '../util.js';
import { closeMenu } from './menu.js';
import { isStageOpen } from './stage.js';
import { toast } from './toast.js';
import { everySeen } from './quiet.js';
import { gameNow, canReturn, returnToGame, lookForWindows } from '../gamereturn.js';
import { isOutside } from '../copies.js';
import { isQuitting } from '../actions.js';
import { openGameHelp } from '../open.js';
import { unhide } from './a11y.js';
import { leftText, readLeft } from './timeleft.js';

const STEP = 5;
const ARM_MS = 700;      // the question takes no "yes" for this long: a double press or double click never answers it
const REFRESH_MS = 15000;
const TIMER = [30, 60, 120];   // minutes
const ICON = { sleep: 'moon', restart: 'restart', shutdown: 'power', exit: 'exit' };

let rows = [];
let el = null, box = null, open = false, view = 'main', idx = 0, armedAt = 0;
let status = null, returnTo = null, endClock = null, endStatus = null;
const root = document.documentElement;

export const isCouchOpen = () => open;
/** What the main button does right now, for the hint bar. */
export function couchHints() {
  const r = rows[idx] || {};
  return [...(r.key === 'timer' || r.key === 'volume' ? [['move', 'hint.change']] : []), ['accept', r.key === 'volume' ? 'hint.mute' : r.key === 'game' && canReturn(gameId) ? 'play.back' : 'hint.select'], ...(r.more ? [['menu', 'hint.actions']] : []), ['back', view === 'main' ? 'hint.close' : 'hint.back']];
}

const games = () => Object.keys(state.running || {});
const gameNames = () => games().map((id) => (gameById(id) || {}).title).filter(Boolean).join(', ');

// ---- sound: the slider moves at once, the backend gets the latest value only

let sending = false, wanted = null;
async function sendVolume() {
  if (sending) return;
  sending = true;
  try { while (wanted) { const w = wanted; wanted = null; await api.couchVolume(w); } } catch (e) { console.error(e); toast(t('couch.soundFail')); refresh(); }
  sending = false;
}
function setVolume(v) {
  const a = status && status.audio;
  if (!a) return;
  a.volume = Math.max(0, Math.min(100, Math.round(v)));
  const unmute = a.muted && a.volume > 0;
  if (unmute) a.muted = false;
  wanted = { ...(wanted || {}), volume: a.volume, ...(unmute ? { muted: false } : {}) };
  paintVolume();
  sendVolume();
}
function toggleMute() {
  const a = status && status.audio;
  if (!a) return;
  a.muted = !a.muted;
  wanted = { ...(wanted || {}), muted: a.muted };
  paintVolume();
  sendVolume();
}
function paintVolume() {
  const row = box && box.querySelector('.cm-vol'), a = status && status.audio;
  if (!row || !a) return;
  row.querySelector('.cm-fill').style.transform = `scaleX(${a.muted ? 0 : a.volume / 100})`;
  row.querySelector('.cm-v').textContent = a.muted ? t('couch.muted') : percent(a.volume);
  row.querySelector('.ico').innerHTML = ico(a.muted || !a.volume ? 'mute' : 'volume').innerHTML;
  row.setAttribute('aria-valuenow', a.volume);
  row.setAttribute('aria-valuetext', a.muted ? t('couch.muted') : percent(a.volume));
}
/** What the outputs are called here: Windows says "device (driver)", the driver goes unless two would then read the same. */
export function outputNames(names) {
  const short = names.map((n) => (n.endsWith(')') && n.split(' (')[0].trim()) || n);
  return names.map((n, i) => (short.filter((s) => s === short[i]).length > 1 ? n : short[i]));
}
async function pickOutput(id) {
  show('main', 'output');
  try { const a = await api.couchOutput(id); if (status) status.audio = a; if (view === 'main') paint('output'); } catch (e) { console.error(e); toast(t('couch.outputFail')); }
}

// ---- power

/** Leaves Hex only: a running game goes on. */
function exit() {
  if (performance.now() < armedAt) return;
  closeCouch();
  api.quitApp().catch(() => {});
}

async function power(action) {
  if (performance.now() < armedAt) return;
  const withGame = games().length > 0;
  closeCouch();   // after sleep the PC wakes on the screen the user left
  try { await api.couchPower(action, withGame); } catch (e) { console.error(e); toast(t('couch.powerFail')); }
}

/** When the downloads are done instead of now; null: not at all. The menu shows it at Sleep or Shut down. */
async function later(action) {
  if (performance.now() < armedAt) return;
  const from = view;
  try { await api.couchLater(action); set({ dlAfter: action }); if (status) status.later = { ...status.later, action, at: null }; show('main', from); } catch (e) { console.error(e); toast(t('couch.powerFail')); }
}

// ---- the running game: its name on top leads back to it, what else can be done with it is behind that row

let gameId = null, minutes = TIMER[0];

const leaveTo = (run) => () => { const id = gameId; closeCouch(); run(id); };
function gameRows() {
  return [
    ...(canReturn(gameId) ? [row('back', 'play', t('play.back'), leaveTo(returnToGame))] : []),
    ...(isChild() ? [] : [row('help', 'search', t('help.title'), () => { const from = placeNow(); leaveTo((id) => openGameHelp(id, from))(); })]),   // it leads to the open web
    ...(isOutside(gameId) ? [] : [row('quit', 'close', t('play.quit'), leaveTo((id) => import('../actions.js').then((m) => m.quitGame(id))))]),
  ];
}
function gameRow() {
  gameId = gameNow();
  if (!gameId || isQuitting(gameId)) return [];   // it is being closed: nothing leads back into it
  const there = canReturn(gameId), behind = gameRows().filter((r) => r.key !== 'back').length > 0, title = gameById(gameId).title;
  if (!there && !behind) return [];
  const more = () => show('game');
  // the arrow opens a page; a row that acts at once has its other actions behind the dots, as everywhere
  const go = behind ? h('span', { class: 'cm-go' + (there ? ' cm-more' : ''), onclick: (e) => { e.stopPropagation(); more(); } }, ico(there ? 'dots' : 'chevron')) : null;
  // the picture of a pad stands above for the battery of the controller, so the way back says what it does
  const r = there ? row('game', 'play', t('play.back'), leaveTo(returnToGame), go) : row('game', 'pad', title, more, go);
  if (there) { r.el.setAttribute('aria-label', t('play.back') + ': ' + title); r.el.querySelector('.cm-l').append(h('span', { class: 'cm-n' }, title)); }
  return [{ ...r, ...(behind ? { more, side: (d) => { if (d > 0) more(); } } : {}) }];
}

/** Sleep after a time: left and right choose it, pressing sets it. */
function timerRow() {
  const val = h('span', { class: 'cm-v' }), step = (d) => () => { minutes = TIMER[Math.max(0, Math.min(TIMER.length - 1, TIMER.indexOf(minutes) + d))]; paint(); };
  const arrow = (d) => h('span', { class: 'cm-step', dataset: { d }, 'aria-hidden': 'true', onclick: (e) => { e.stopPropagation(); step(d)(); } }, ico('chevron'));
  const paint = () => {
    val.textContent = fmtDur(minutes * 60);
    r.el.setAttribute('aria-label', t('couch.timer') + ' ' + val.textContent);
    r.el.querySelectorAll('.cm-step').forEach((a, i) => a.classList.toggle('end', minutes === TIMER[i ? TIMER.length - 1 : 0]));
  };
  const r = row('timer', 'clock', t('couch.timer'), setTimer, h('span', { class: 'cm-pick' }, arrow(-1), val, arrow(1)));
  paint();
  return { ...r, side: (d) => step(d)() };
}
async function setTimer() {
  if (performance.now() < armedAt) return;
  try { await api.couchTimer(minutes); set({ dlAfter: null }); if (status) status.later = { ...status.later, action: 'sleep', at: Date.now() / 1000 + minutes * 60 }; show('main', 'sleep'); } catch (e) { console.error(e); toast(t('couch.powerFail')); }
}

// ---- rows

const row = (key, icon, label, run, extra) => ({ key, run, el: h('button', { class: 'cm-row', type: 'button', tabindex: '-1', dataset: { key } }, icon ? ico(icon) : h('span', { class: 'ico' }), h('span', { class: 'cm-l' }, label), extra || null) });

function mainRows() {
  const s = status, rows = [];
  if (!s) return rows;   // the answer is on its way: a hurried press must not land on Exit
  rows.push(...gameRow());
  if (s.audio) {
    const track = h('span', { class: 'cm-track' }, h('i', { class: 'cm-fill' }));
    const v = h('button', { class: 'cm-row cm-vol', type: 'button', tabindex: '-1', role: 'slider', 'aria-label': t('couch.volume'), 'aria-valuemin': '0', 'aria-valuemax': '100', dataset: { key: 'volume' } }, ico('volume'), track, h('span', { class: 'cm-v' }));
    const drag = (e) => { const r = track.getBoundingClientRect(); setVolume(((e.clientX - r.left) / r.width) * 100); };
    track.addEventListener('pointerdown', (e) => { drag(e); track.setPointerCapture(e.pointerId); });
    track.addEventListener('pointermove', (e) => { if (track.hasPointerCapture(e.pointerId)) drag(e); });
    track.addEventListener('click', (e) => e.stopPropagation());
    v.addEventListener('wheel', (e) => setVolume(s.audio.volume + (e.deltaY < 0 ? STEP : -STEP)), { passive: true });
    rows.push({ key: 'volume', el: v, run: toggleMute, side: (d) => setVolume(status.audio.volume + d * STEP) });
    const outs = s.audio.outputs, now = outs.findIndex((o) => o.current);
    if (outs.length > 1) {
      rows.push(row('output', 'speaker', now >= 0 ? outputNames(outs.map((o) => o.name))[now] : t('couch.output'), () => show('output'), h('span', { class: 'cm-go' }, ico('chevron'))));
      if (now >= 0) rows.at(-1).el.setAttribute('aria-description', t('couch.output'));   // the row shows only the name of a device
    }
  }
  const p = s.power || {};
  // Sleep keeps its distance from what ends the session
  const plan = (a) => (s.later && s.later.action === a ? h('span', { class: 'cm-when' }, s.later.at ? t('couch.timer.at', { t: clockText(new Date(s.later.at * 1000)) }) : t('couch.later.on')) : null);
  if (p.sleep) rows.push(row('sleep', 'moon', t('couch.sleep'), () => show('sleep'), plan('sleep')));
  rows.push(row('exit', 'exit', t('couch.exit'), () => show('exit')));
  if (p.restart) rows.push(row('restart', 'restart', t('couch.restart'), () => show('restart')));
  if (p.shutdown) rows.push(row('shutdown', 'power', t('couch.shutdown'), () => show('shutdown'), plan('shutdown')));
  return rows;
}
function outputRows() {
  const outs = status.audio.outputs, names = outputNames(outs.map((o) => o.name));
  return outs.map((o, i) => row(o.id, o.current ? 'check' : null, names[i], () => pickOutput(o.id)));
}
function askRows() {
  if (view === 'exit') return [row('cancel', null, t('ask.cancel'), () => show('main', 'exit')), row('yes', ICON.exit, t('couch.exit'), exit)];
  const l = (view !== 'restart' && status && status.later) || {}, a = view;
  const out = [row('cancel', null, t('ask.cancel'), () => show('main', a)), row('yes', ICON[a], t('couch.' + a), () => power(a))];
  if (l.action === a) out.push(row('later', l.at ? 'clock' : null, t(l.at ? 'couch.timer.off' : 'couch.later.off.' + a), () => later(null)));
  else if (l.available) out.push(row('later', 'download', t('couch.later.' + a), () => later(a)));   // only while something downloads
  if (a === 'sleep' && !l.action) out.push(timerRow());
  return out;
}

function facts() {
  const s = status, out = [];
  if (!s) return out;
  const add = (icon, text) => out.push(h('span', { class: 'cm-fact' }, ico(icon), text));

  if (s.network) {
    const n = s.network;
    add(n.kind === 'offline' ? 'netoff' : n.kind === 'wifi' ? 'wifi' : 'wired', n.kind === 'offline' ? t('couch.net.offline') : !n.internet ? t('couch.net.local') : t('couch.net.' + n.kind));
  }
  if (s.battery) add('battery', percent(s.battery.percent) + (s.battery.charging ? ' · ' + t('couch.charging') : ''));
  for (const p of s.pads || []) add('pad', p.name + '  ' + (p.percent != null ? percent(p.percent) : t('couch.level.' + p.level)) + (p.charging ? ' · ' + t('couch.charging') : ''));
  if (leftText()) add('clock', leftText());
  return out;
}

// ---- drawing

function paint(focusKey) {
  if (!open) return;
  const asking = view in ICON;
  rows = view === 'main' ? mainRows() : view === 'output' ? outputRows() : view === 'game' ? gameRows() : askRows();
  const now = new Date(), title = view === 'main' ? t('couch.title') : view === 'output' ? t('couch.output') : view === 'game' ? (gameById(gameId) || {}).title : t('couch.ask.' + view);
  let warn = '';
  const head = view === 'main'
    ? [h('div', { class: 'cm-clock' }, clockText(now)), h('div', { class: 'cm-date' }, now.toLocaleDateString(locale(), { weekday: 'long', day: 'numeric', month: 'long' })), h('div', { class: 'cm-facts' }, facts())]
    : [h('h2', { class: 'cm-title' }, title)];
  if (asking && view !== 'exit' && games().length) {
    const g = gameNames();
    warn = (g ? t('couch.game', { g }) : t('couch.gameUnknown')) + ' ' + t(view === 'sleep' ? 'couch.gameSleep' : 'couch.gameLost');
    head.push(h('p', { class: 'cm-warn' }, warn));
  }
  const plan = view === 'exit' && status && status.later && status.later.action;
  if (plan) head.push(h('p', { class: 'cm-warn' }, t('night.off.' + plan) + '.'));   // Hex is the one that does it
  rows.forEach((r, i) => {
    r.el.addEventListener('pointerenter', () => { if (state.input === 'mouse') focusRow(i); });
    r.el.addEventListener('click', () => { focusRow(i); r.run(); });
  });
  const keep = rows.findIndex((r) => r.key === focusKey);
  box.replaceChildren(h('div', { class: 'cm-head' }, head), h('div', { class: 'cm-rows' }, rows.map((r) => r.el)));
  box.setAttribute('aria-label', [title, warn].filter(Boolean).join(' '));
  paintVolume();
  focusRow(keep >= 0 ? keep : view === 'output' ? Math.max(0, status.audio.outputs.findIndex((o) => o.current)) : 0);
}
function focusRow(i) {
  idx = Math.max(0, Math.min(rows.length - 1, i));
  rows.forEach((r, j) => r.el.classList.toggle('on', j === idx));
  if (rows[idx]) { rows[idx].el.focus({ preventScroll: true }); rows[idx].el.scrollIntoView({ block: 'nearest' }); }
}
function show(v, focusKey) {
  view = v;
  if (v in ICON) armedAt = performance.now() + ARM_MS;
  paint(focusKey);
}

async function refresh() {
  try {
    const [s] = await Promise.all([api.couchStatus(), lookForWindows(), readLeft()]);
    if (!open) return;
    // a value on its way to the system is newer than this answer
    if (status && status.audio && s.audio && (sending || wanted)) Object.assign(s.audio, { volume: status.audio.volume, muted: status.audio.muted });
    const first = !status;
    status = s;
    // a question or the list of outputs is never redrawn under the user's finger
    if (view === 'main') paint(first ? null : rows[idx] && rows[idx].key);
  } catch (e) { console.error(e); if (open && !status) { status = {}; paint(); } }
}

export function openCouch(v) {
  // a pad press also arrives while a game the user is playing covers the window
  if (open || isStageOpen() || (state.input === 'pad' && !document.hasFocus())) return true;
  closeMenu();
  if (!el) {
    box = h('div', { class: 'cm-box', role: 'dialog', 'aria-modal': 'true' });
    el = h('div', { class: 'couch', id: 'couch', hidden: true }, box);
    el.addEventListener('pointerdown', (e) => { if (e.target === el) closeCouch(); });
    document.getElementById('app').append(el);
  }
  returnTo = document.activeElement;
  open = true; view = 'main'; status = null;
  el.hidden = false;
  root.classList.add('couch-open');
  paint();
  refresh().then(() => { if (open && v) show(v); });
  endClock = everySeen(() => { const c = box.querySelector('.cm-clock'); if (c) c.textContent = clockText(); }, 1000);
  endStatus = everySeen(refresh, REFRESH_MS);
  requestAnimationFrame(() => el.classList.add('shown'));
  return true;
}

export function closeCouch() {
  if (!open) return;
  open = false;
  endClock(); endStatus();
  el.classList.remove('shown');
  root.classList.remove('couch-open');
  const back = returnTo; returnTo = null;
  if (el.contains(document.activeElement)) document.activeElement.blur();
  // the focus in a part that is hidden from screen readers would show it to them for good, also under the next screen
  unhide();
  if (back && back !== document.body && back.isConnected && !back.closest('[aria-hidden]')) back.focus({ preventScroll: true });
  setTimeout(() => { if (!open) { el.hidden = true; box.replaceChildren(); } }, 200);
}

export const toggleCouch = () => { if (open) closeCouch(); else openCouch(); return true; };

/** One command while the menu is open. `repeat`: the key is being held. */
export function couchCommand(cmd, repeat) {
  if (cmd === 'system') { if (!repeat) closeCouch(); return true; }
  const r = rows[idx];
  if (cmd === 'back' || (cmd === 'left' && !repeat && !(view in ICON) && !(r && r.side && !r.more))) {   // only a row with a value (volume, timer) keeps Left: the row of the game has something behind it to the right
    if (view === 'main') closeCouch(); else show('main', view); return true; }
  if (cmd === 'up' || cmd === 'down') {   // round like every menu: the power rows are one Up away; held down it stops at the end
    const to = idx + (cmd === 'up' ? -1 : 1);
    focusRow(repeat ? to : (to + rows.length) % rows.length);
    return true;
  }
  if (!r) return true;
  if (cmd === 'menu') { if (r.more && !repeat) r.more(); return true; }
  if (cmd === 'left' || cmd === 'right') { if (r.side) r.side(cmd === 'left' ? -1 : 1); return true; }
  if (cmd === 'accept' && !repeat && (state.input !== 'pad' || document.hasFocus())) r.run();
  return true;
}

// the game ended while the menu is open: nothing leads back to it any more
subscribe((keys) => {
  if (!open || !keys.has('running')) return;
  if (view === 'game' && !state.running[gameId]) show('main'); else if (view === 'main') paint(rows[idx] && rows[idx].key);
});
// the user went elsewhere: an open question does not wait for them
window.addEventListener('blur', () => { if (open && view in ICON) show('main', view); });
