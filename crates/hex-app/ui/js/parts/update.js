// The program's own update (src/updater.rs): the question and the news as a card in the frame of parts/ask.js, the download and
// "Updating Hex" as one calm full-window picture. The Windows installer goes on with the same picture (crates/hex-setup), so the two meet
// without a jump. Nothing here waits for an animation, and Back always leaves: an update goes on without its picture until the installer starts.
import { h } from '../dom.js';
import { api, onBackendEvent } from '../ipc.js';
import { state, set, subscribe, gameById, isChild } from '../state.js';
import { t, lang } from '../i18n.js';
import { unitPx } from '../scale.js';
import { shortNotes } from '../notes.js';
import { isMenuOpen, calm } from './menu.js';
import { isSheetOpen } from './filtersheet.js';
import { isAskOpen } from './ask.js';
import { isPromptOpen } from './prompt.js';
import { isStageOpen } from './stage.js';
import { isOskOpen } from './osk.js';
import { isPinOpen } from './pinpad.js';
import { isCouchOpen } from './couch.js';
import { toast } from './toast.js';

let upd = null, news = null;   // the backend's State; the Outcome of the last update until it was read
let root = null, card = null, f = 0;   // card: { key, btns, back, list? }
let quiet = calm(false), asked = false, field = null;   // asked: a press opens the card right now.   // field: what was typed into before the card came
let full = null, bar = null, line = null, pieces = [], away = false, retry = 0, fresh = calm(false);
/** "Try again" is a yes to the next question, but not to one that comes hours later because this check found no network. */
const AGAIN = 120000;

export const isUpdateOpen = () => !!card || !!(full && !full.hidden && !away);
/** The picture can be put away while there is still something to wait for; once the installer runs Hex is about to close. */
const canHide = () => !!upd && (upd.phase === 'download' || upd.phase === 'wait');
export const updateHints = () => (card ? [['accept', 'hint.select'], ['back', 'hint.close']] : canHide() ? [['back', 'upd.hide']] : []);

let waits = false;   // somebody pressed for a check and sees no row that would say how it ended
const answer = (a, place) => api.updateAnswer(a, place).catch(() => false);
/** Where the user is, to come back to after the restart. */
const place = () => ({ screen: state.screen === 'storepage' ? 'store' : state.screen, pageId: state.pageId, pageFrom: state.pageFrom, focusId: state.focusId, fullscreen: !!state.fullscreen });

const paint = () => card.btns.forEach((b, i) => b.classList.toggle('focus', i === f));
const button = (label, run, cls = '') => h('button', { class: 'cbtn ' + cls, type: 'button', tabindex: '-1', onclick: run }, label);

function openCard(key, title, body, btns, back) {
  if (card && card.key === key) return;
  if (!root) {
    root = h('div', { class: 'ask upd', hidden: true, role: 'dialog' });
    root.addEventListener('pointerdown', (e) => { if (e.target === root && card) card.back(); });
    document.getElementById('app').append(root);
  }
  if (!card) field = document.activeElement && document.activeElement.matches('input, textarea') ? document.activeElement : null;
  card = { key, btns, back, list: body.find((x) => x && x.classList.contains('upd-news')) || null };
  f = 0;
  quiet = calm(!asked);
  root.setAttribute('aria-label', title);
  root.replaceChildren(h('div', { class: 'ask-box' }, h('h2', null, title), ...body.filter(Boolean), h('div', { class: 'ask-btns' }, btns)));
  root.hidden = false;
  document.documentElement.classList.add('ask-open');
  paint();
  requestAnimationFrame(() => { if (card) root.classList.add('shown'); });
  set({ card: key });
}
function closeCard() {
  if (!card) return;
  card = null;
  root.classList.remove('shown');
  document.documentElement.classList.remove('ask-open');
  setTimeout(() => { if (!card) root.hidden = true; }, 180);
  set({ card: null });
  if (field && field.isConnected && field.offsetParent) field.focus({ preventScroll: true });
  field = null;
}

const MOST = 6;
/** The news in the user's language, or null: foreign words are not shown (`changes` offers the page of the release). */
function newsList(text) {
  const { intro, items } = shortNotes(text, lang());
  if (!intro && !items.length) return null;
  const rest = items.length - MOST;
  return h('div', { class: 'upd-news' }, intro ? h('p', null, intro) : null,
    items.length ? h('ul', null, items.slice(0, MOST).map((s) => h('li', null, s)), rest > 0 ? h('li', { class: 'more' }, t('upd.more', { n: rest })) : null) : null);
}

const changes = (list) => (list ? [list, []] : [h('p', null, t('upd.elsewhere')), [button(t('upd.page'), () => answer('page'), 'ghost')]]);

/** "Try again": the card is gone, so messages say that Hex looks and, when no update comes of it, why. */
function tryAgain() {
  retry = Date.now() + AGAIN;
  waits = true;
  toast(t('note.updateHint'));
  answer('again');
}
function checked(c) {
  set({ updCheck: c });
  if (!waits || c.phase === 'checking') return;
  waits = false;
  const text = { offline: () => t('upd.failed') + ': ' + t('upd.is.offline'), failed: () => t('upd.failed'), later: () => t('upd.afterGame'),
    newest: () => t('set.about', { v: state.env ? state.env.version : '' }) + ': ' + t('upd.is.newest') }[c.phase];
  if (text) toast(text());
}

function askCard() {
  const [body, link] = changes(newsList(upd.notes));
  const later = () => { answer('no'); upd = null; sync(); toast(t('upd.later')); };
  // the installer is for the whole computer, so Windows asks: known before the yes
  const asks = state.platform && state.platform.os === 'windows' ? ' ' + t('upd.admin') : '';
  openCard('upd-ask', t('upd.title', { v: upd.version }), [h('p', null, t('upd.sub', { v: upd.current }) + asks), body],
    [button(t('upd.yes'), () => { away = false; answer('yes', place()); }), button(t('upd.no'), later, 'ghost'), ...link], later);
}
function badCard() {
  const close = () => { answer('seen'); upd = null; sync(); };
  const refused = upd.phase === 'refused';
  openCard('upd-' + upd.phase, t(refused ? 'upd.refused' : 'upd.failed'),
    [h('p', null, t(refused ? 'upd.refusedText' : 'upd.failedText', { v: upd.version, c: upd.current }))],   // the reason is English and stands in the log
    [button(t('upd.again'), () => { close(); tryAgain(); }), button(t('upd.close'), close, 'ghost')], close);
}
function newsCard() {
  const n = news;
  const close = () => { news = null; sync(); };
  const title = n.ok ? t('upd.done', { v: n.version }) : t('upd.failed');
  const [body, link] = n.ok ? changes(newsList(n.notes)) : [h('p', null, t('upd.undone')), []];
  // from a Hex with another menu: where its keys lead now
  openCard('upd-news', title, [n.moved ? h('p', null, t('upd.moved')) : null, body],
    n.ok ? [button(t('upd.close'), close), ...link] : [button(t('upd.again'), () => { close(); tryAgain(); }), button(t('upd.close'), close, 'ghost')], close);
}

/** The download is the first three of the five pieces, the installer goes on with the other two (DOWNLOAD in crates/hex-setup/src/show.rs). */
const LIT = 3, SHARE = LIT / 5;

/** The picture of the update that runs. The bar and the pieces show bytes that arrived, never a guess. Four stills of the installer's own
 *  picture lie on each other (tools/installer-art.mjs), each with one more piece lit: the same glass, light and room before and after. */
function picture() {
  if (!full) {
    bar = h('i');
    line = h('p', { class: 'upd-line', role: 'status' });
    pieces = Array.from({ length: LIT + 1 }, (_, i) => h('img', { src: `media/update-${i}.webp`, alt: '', draggable: 'false' }));
    full = h('div', { class: 'upd-full', role: 'dialog', 'aria-label': t('upd.now'), hidden: true }, h('div', { class: 'upd-room', 'aria-hidden': 'true' }, pieces), h('h1', null, t('upd.now')), line, h('div', { class: 'upd-bar', 'aria-hidden': 'true' }, bar));
    full.addEventListener('click', () => { if (!fresh()) hide(); });   // not the second click of a double click on "Update"
    document.getElementById('app').append(full);
  }
  const { phase, version: v, progress } = upd;
  full.querySelector('h1').textContent = t('upd.now');
  const text = t({ download: 'upd.download', wait: 'upd.wait', install: 'upd.install' }[phase], { v });
  if (line.textContent !== text) line.textContent = text;   // a screen reader hears it once, not with every step of the bar
  const got = phase === 'download' ? progress : 1;
  bar.parentElement.classList.toggle('off', got == null);
  bar.style.transform = `scaleX(${(got ?? 0) * SHARE})`;
  pieces.forEach((p, i) => { if (i) p.style.opacity = Math.min(1, Math.max(0, (got ?? 0) * LIT - i + 1)); });
  full.classList.toggle('last', phase === 'install');
  if (phase === 'install') away = false;   // the program is about to close: say why
  if (away || full.classList.contains('shown')) return;
  full.hidden = false;
  fresh = calm();
  void full.offsetWidth;
  full.classList.add('shown');
  set({ card: 'upd-run' });
}
/** Back, a click or a tap: the update goes on without its picture. */
function hide() {
  if (!canHide()) return;
  away = true;
  closePicture();
  toast(t(upd.phase === 'wait' ? 'upd.wait' : 'upd.away', { v: upd.version }));
}
function closePicture() {
  if (!full || full.hidden) return;
  full.classList.remove('shown');
  setTimeout(() => { if (!full.classList.contains('shown')) full.hidden = true; }, 260);
  set({ card: null });
}

const RUNNING = ['download', 'wait', 'install'];
let blocked = 0;   // timer, only while a card cannot be shown yet
function sync() {
  const running = upd && RUNNING.includes(upd.phase);
  if (running && !isStageOpen()) picture(); else closePicture();
  const want = running ? null : upd || news;
  if (!want) { closeCard(); return; }
  // a dialog, the first setup or the launch screen has its own say first
  if (isStageOpen() || state.overlay === 'wizard' || (!card && (isMenuOpen() || isSheetOpen() || isAskOpen() || isPromptOpen() || isOskOpen() || isPinOpen() || isCouchOpen()))) {
    if (isStageOpen()) closeCard();
    // the menu or dialog in the way has no event of its own when it closes
    if (!card && !blocked) blocked = setTimeout(() => { blocked = 0; if (!card) sync(); }, 700);
    return;
  }
  if (!upd) newsCard(); else if (upd.phase === 'ask') askCard(); else badCard();
}

export function updateCommand(cmd) {
  if (!card) {
    if (cmd === 'back') hide();
    return true;
  }
  if (cmd === 'back') { card.back(); return true; }
  if (cmd === 'left') f = Math.max(0, f - 1);
  else if (cmd === 'right') f = Math.min(card.btns.length - 1, f + 1);
  else if (cmd === 'up' || cmd === 'down') updateScroll((cmd === 'up' ? -90 : 90) * unitPx());
  else if (cmd === 'accept') { if (!quiet()) card.btns[f].click(); return true; }
  paint();
  return true;
}
/** Right stick and the arrows: the list, when it is longer than the card. */
export function updateScroll(px) { if (card && card.list) card.list.scrollTop += px; }

function showNow() { away = false; asked = true; sync(); asked = false; }
/** The notification of an update that was put off. */
export async function askAgain() {
  if (upd) { showNow(); return; }
  waits = true;
  if (!await answer('again')) waits = false;
  else if (waits) toast(t('note.updateHint'));   // else the answer was quicker
}

const FOUND = ['found', 'later'];
/** The last row of the menu: which Hex this is, and whether there is a newer one. The answer stands in the row. */
export function updateRows() {
  const { phase, version: v } = state.updCheck, me = t('set.about', { v: state.env ? state.env.version : '' });
  if (phase === 'none' || isChild()) return [{ key: 'about', kind: 'info', quiet: true, label: isChild() ? me : me + '  ·  ' + t('upd.none') }];
  const look = () => { if (upd) showNow(); else if (state.updCheck.phase !== 'checking') answer('again'); };
  const found = FOUND.includes(phase);
  return [{ key: 'update', kind: 'action', run: look, value: phase === 'checking' ? t('upd.checking') : '',
    label: found ? t('upd.to', { v }) : t('upd.check'),
    desc: phase === 'later' ? t('upd.afterGame') : me + (['newest', 'offline', 'failed'].includes(phase) ? '  ·  ' + t('upd.is.' + phase) : '') }];
}

function take(s) {
  upd = s;
  if (s && s.phase === 'ask') {
    answer('taken');   // seen, even if a dialog has to be closed first: the backend must not open its own box
    const again = Date.now() < retry;
    retry = 0;
    if (again) { away = false; answer('yes', place()); return; }
  }
  if (s && s.phase === 'wait' && !away) { away = true; closePicture(); toast(t('upd.wait', { v: s.version }), 6000); }   // it can take hours: out of the way
  sync();
}

/** Back to where the update was started from. Called before the first screen is drawn. */
export function restorePlace(p) {
  if (!p || typeof p !== 'object') return;
  if (p.fullscreen && !state.fullscreen) { set({ fullscreen: true }); api.windowSetFullscreen(true).catch(() => {}); }
  if (gameById(p.focusId)) set({ focusId: p.focusId, lastGameId: p.focusId });
  if (p.screen === 'page' && gameById(p.pageId)) set({ pageId: p.pageId, pageFrom: p.pageFrom === 'library' ? 'library' : 'home', screen: 'page' });
  else if (p.screen === 'library' || p.screen === 'store') set({ screen: p.screen });
}

/** What the page needs before it draws: how the last update ended. `asked`: the answer of `updateView`, on its way. */
export async function loadUpdate(asked) {
  const v = await asked.catch(() => null);
  if (v && v.outcome) { news = v.outcome; restorePlace(v.outcome.place); }
  if (v && v.state) upd = v.state;
  if (v && v.check) set({ updCheck: v.check });
  return !!(v && v.outcome);
}

export function mountUpdate() {
  onBackendEvent('update-changed', take);
  onBackendEvent('update-checked', checked);
  let moved = 0;
  subscribe((keys) => {
    if (upd && RUNNING.includes(upd.phase) && (keys.has('screen') || keys.has('pageId') || keys.has('focusId'))) { clearTimeout(moved); moved = setTimeout(() => answer('place', place()), 300); }
    if ((upd || news) && (keys.has('stage') || keys.has('overlay'))) sync();
  });
  if (upd) take(upd); else sync();
}
