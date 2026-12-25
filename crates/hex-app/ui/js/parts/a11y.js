// What a screen reader gets. The screens draw their own focus (a class on a tile or a row); the browser's focus follows it here after every
// command and whenever the page changes, so a reader hears the marked thing with its name, role, state and position. This file also makes the
// open layer the only part a reader can reach, keeps Tab inside it, and owns the one live region for messages (`say`).
// The built-in speech (parts/speak.js) listens to the same two places and is loaded only when it is switched on.
import { h } from '../dom.js';
import { t } from '../i18n.js';
import { state, set, subscribe, gameById } from '../state.js';

const MARKED = ':is(.is-focus, .focus, .on):not(.sw, i, svg *)';
const ZONES = '#topbar, #lib-head, #store-tabs';   // they take the browser's focus by themselves (input.js)
/** What can lie over a screen, in the order the keys ask them (input.js). The keyboard on the screen is no layer: it types into a field of the one below. */
const LAYERS = ['goodnight', 'stage', 'couch', 'update', 'ask', 'menu', 'fsheet', 'pin', 'prompt'];
const FIND = { update: '.upd-full.shown, .upd.ask.shown', prompt: '.ask.prompt.shown', ask: '.ask.shown:not(.prompt, .upd, .pin)', pin: '.ask.pin.shown' };
const NESTED = '.mv:not([hidden]), .pview:not([hidden]), .yr.shown';   // the picture and video viewers and the year in games live inside their screen

const isField = (e) => e.tagName === 'INPUT' || e.tagName === 'TEXTAREA';
const reachable = (e) => e.isConnected && !e.closest('[inert], [hidden]') && e.getClientRects().length > 0;
const root = document.documentElement;

/** The layer the keys act on. */
export function top() {
  if (root.classList.contains('staging')) { const s = document.getElementById('stage'); if (s) return s; }
  for (const id of LAYERS) {
    if (id === 'couch' && !root.classList.contains('couch-open') || FIND[id] && !root.classList.contains('ask-open') && id !== 'update') continue;
    const e = FIND[id] ? document.querySelector(FIND[id]) : document.getElementById(id);
    if (e && !e.hidden && (id !== 'fsheet' || e.classList.contains('shown'))) return e;
  }
  const card = document.querySelector('.joincard .focus');
  if (card) return card.closest('.joincard');
  return page();
}
/** The open screen or overlay, or the viewer that lies over it inside of it. */
export function page() {
  const base = state.overlay ? document.getElementById(state.overlay) : document.querySelector('.screen.active');
  return base && base.querySelector(NESTED) || base;
}

/** The keyboard on the screen is open, and nothing lies over it that asks first. */
export const oskHasKeys = (layer) => root.classList.contains('osk-open') && !layer.matches('#goodnight, #couch, #stage, .upd, .upd-full');

/** The element that carries the visible focus in a layer. */
function marked(layer) {
  const head = layer.querySelector(':is(.st-back, .st-tab).is-focus');   // the arrow (js/backarrow.js): the row it was reached from keeps its mark
  if (head) return head;
  for (const e of layer.querySelectorAll(MARKED)) {
    if (e.closest('[inert], [hidden], .no-games .row') || !(e instanceof HTMLElement)) continue;
    return e.matches('button, input') ? e : e.querySelector(':scope > .sel') || e;   // a row of two buttons marks the chosen one inside
  }
  return null;
}

/** What is marked right now, or null. */
export const markedNow = () => { const l = top(); return l ? marked(l) : null; };

// ---- the open layer is all there is

let shown = null, behind = new Set(), nr = 0;
let left = null;   // the field somebody was typing in when a card came over it: it has the focus again afterwards
const SCREEN_NAMES = { home: () => t('home.games'), library: () => t('lib.title'), store: () => t('tab.store'), storepage: () => (document.querySelector('#storepage h1') || {}).textContent || state.storePageTitle, page: () => (gameById(state.pageId) || {}).title };
const put = (e, k, v) => { if (e.getAttribute(k) !== v) e.setAttribute(k, v); };
/** Names the layer and hides the rest. Run again at any time: parts that came later are hidden too, and nothing is written twice. */
function enterLayer(layer) {
  shown = layer;
  const now = new Set(), screen = layer.matches('.screen');
  if (!screen) for (let e = layer; e && e !== document.body; e = e.parentElement) {
    for (const s of e.parentElement.children) {
      if (s === e || s.hasAttribute('aria-hidden') && !behind.has(s) || s.matches('script, .sr-only, #toast, #winctl, .osk, .joincard')) continue;
      now.add(s);
    }
  }
  for (const e of behind) if (!now.has(e)) { e.removeAttribute('aria-hidden'); delete e.dataset.behind; }
  const at = document.activeElement;
  if (at && !screen && !layer.contains(at) && at !== document.body) { if (isField(at)) left = at; at.blur(); }   // the browser refuses to hide a part that has the focus
  for (const e of now) if (!behind.has(e)) { e.setAttribute('aria-hidden', 'true'); e.dataset.behind = ''; }
  behind = now;
  if (screen) {
    const name = SCREEN_NAMES[layer.id] && SCREEN_NAMES[layer.id]();
    if (name) { put(layer, 'role', 'region'); put(layer, 'aria-label', name); }
    return;
  }
  const box = layer.matches('.overlay, [role]') ? layer : layer.querySelector('[role=dialog], [role=menu]') || layer;
  if (box.getAttribute('role') === 'menu') return;
  if (!box.hasAttribute('role')) box.setAttribute('role', 'dialog');
  put(box, 'aria-modal', 'true');
  named(box, layer);
  const under = layer.parentElement.closest('.overlay');   // a viewer inside it opened at once
  if (under) named(under, under);
}
/** After a layer closed, before the focus goes back under it: what it hid is there again. */
export const unhide = () => { const l = top(); if (l) enterLayer(l); };
function named(box, layer) {
  const head = !box.hasAttribute('aria-label') && layer.querySelector('h1, h2');
  if (head) { head.id ||= 'a11y-h' + ++nr; put(box, 'aria-labelledby', head.id); }
}

// ---- the focus follows the mark

let seen = null;   // watches the page for changes that no key made
let tries = 0;
let placed = null;   // where `follow` put the browser's focus last
let heard = null, saidOf = '', onFocus = null;
/** Moves the browser's focus to what is marked. Cheap when it is there already. */
function follow() {
  const layer = top();
  if (!layer) return;
  if (seen) seen.takeRecords();   // what the key changed is seen now, not once more in a moment
  enterLayer(layer);
  const ae = document.activeElement, own = ae && ae !== document.body ? ae : null;
  if (oskHasKeys(layer)) {   // the field keeps the focus, the key under the ring is its active descendant
    const key = own && isField(own) && document.querySelector('.osk .on, .osk .focus');
    if (key) { key.id ||= 'a11y-k' + ++nr; if (own.getAttribute('aria-activedescendant') !== key.id) { own.setAttribute('aria-activedescendant', key.id); tell(key); } }
    return;
  }
  if (own && isField(own)) own.removeAttribute('aria-activedescendant');
  const mine = own && layer.contains(own);
  if (own && (own.closest(ZONES) && layer.matches('.screen') || mine && isField(own)) && reachable(own)) { tell(own); return; }
  const back = left && layer.contains(left) && reachable(left) ? left : null;
  if (back || layer.matches('.screen')) left = null;
  const m = back || marked(layer) || (mine && own !== layer && reachable(own) && own.checkVisibility({ checkOpacity: true, checkVisibilityCSS: true }) ? own : layer);
  if (m !== own) {
    if (m.tabIndex < 0 && !m.hasAttribute('tabindex')) m.tabIndex = -1;
    m.focus({ preventScroll: true });
    placed = m;
    // a layer that is just coming in is still invisible to the browser and takes no focus: a few more tries
    if (document.activeElement === m) tries = 0; else if (tries < 8) { tries++; setTimeout(followSoon, 60); }
  }
  tell(m, layer);
}
/** The built-in speech hears a thing once, and again when its state or its text changed. */
function tell(el, layer = shown) {
  if (!onFocus) return;
  const now = ['aria-checked', 'aria-pressed', 'aria-expanded', 'aria-valuenow', 'aria-label'].map((k) => el.getAttribute(k)).join('|') + (el.matches('.st-row, .fs-row') ? el.textContent : '');
  if (heard === el && saidOf === now) return;
  heard = el; saidOf = now;
  onFocus(el, layer);
}

// Moving the browser's focus asks for a finished layout. Right after a key that would be a second one in the same frame, so it waits for the
// picture of the key. A held arrow moves it ten times a second: a reader breaks off its sentence each time anyway, and hears the last one whole.
const HELD_MS = 100;
let due = false, movedAt = 0;
let tabbed = null;   // where Tab was last on a screen: the focus stays with Tab until an arrow is pressed, or it would never get past the marked tile
const now = () => { if (!due) return; due = false; movedAt = performance.now(); follow(); };
export function followSoon() {
  tabbed = null;
  if (due) return;
  due = true;
  const wait = movedAt + HELD_MS - performance.now();
  if (wait > 17) setTimeout(now, wait); else requestAnimationFrame(() => setTimeout(now, 0));
}

/** Is the browser's focus on something the arrows did not put it on (Tab, a reader's own command)? Then Enter belongs to that. */
export function strayFocus() {
  now();   // the last arrow comes first
  return offMark();
}
/** The same without waiting for the last arrow: for the picture (input.js) and the hint bar. */
export function offMark() {
  const ae = document.activeElement;
  if (ae === placed && ae !== tabbed) return null;   // nobody moved it there: the ring went on a moment ago and the focus is still on its way
  if (!ae || ae === document.body || isField(ae) || !ae.matches('button, a[href]') || !shown || !shown.contains(ae)) return null;
  const m = marked(shown);
  return m && m !== ae && !m.contains(ae) && !ae.contains(m) ? ae : null;
}

/** Tab inside an open layer: the next control of it, round and round. False on a screen: the browser does it. */
export function tabInside(back) {
  now();
  const layer = top();
  if (!layer || layer.matches('.screen')) { tabbed = document.activeElement; return false; }
  const all = [...layer.querySelectorAll('button:not([disabled]), input:not([disabled]), textarea:not([disabled]), a[href], [tabindex="0"]')].filter((e) => e.tabIndex >= 0 && reachable(e));
  if (!all.length) return false;
  const i = all.indexOf(document.activeElement);
  all[i < 0 ? (back ? all.length - 1 : 0) : (i + (back ? -1 : 1) + all.length) % all.length].focus();
  return true;
}

// ---- messages

let live = null, lastSaid = '', lastAt = 0, onSay = null;
/** A message that has its own live region (the toast): only the built-in speech still has to hear it. */
export const sayAloud = (text) => { if (onSay && text) onSay(text); };
/** One polite message for readers and the built-in speech; the same words again within two seconds are dropped. */
export function say(text) {
  const now = performance.now();
  if (!live || !text || (text === lastSaid && now - lastAt < 2000)) return;
  lastSaid = text; lastAt = now;
  live.replaceChildren(h('p', null, text));   // a new node: the same message later is a message again
  if (onSay) onSay(text);
}

// ---- the built-in speech

let speech = null;
async function syncSpeech() {
  const on = !!state.settings.readAloud;
  if (on === !!speech) return;
  if (!on) { speech.then((m) => m.stopSpeech()).catch(() => {}); speech = null; onFocus = onSay = null; return; }
  speech = import('./speak.js');
  try {
    const m = await speech;
    if (!state.settings.readAloud) return;
    const voice = await m.startSpeech();
    if (!state.settings.readAloud) { m.stopSpeech(); return; }
    set({ noVoice: !voice });   // the row of the switch says so for as long as it is true (views/settings.js)
    if (!voice) return;
    onFocus = m.speakFocus; onSay = m.speakMessage; heard = null;
    follow();
  } catch (e) { console.error(e); speech = null; }
}

export function mountA11y(app) {
  live = h('div', { class: 'sr-only', role: 'status', 'aria-live': 'polite' });
  document.body.append(live);   // outside of #app: the launch screen lies over all of that
  app.setAttribute('role', 'application');   // the arrows belong to Hex, not to a reader's own cursor
  app.setAttribute('aria-label', t('a11y.app'));
  // Lists that arrive late, rows that are drawn anew, a dialog that opens by itself: the mark appears without a key.
  let timer = 0, pointed = false;
  window.addEventListener('pointermove', () => { pointed = true; }, { once: true, passive: true });   // until then nobody uses a mouse, whatever the input is called
  const check = () => {
    timer = 0;
    if (document.hidden || due) return;   // due: a key is on its way to do the same
    if (window.parent !== window && !document.hasFocus()) return;   // the demo on the site: the focus went on to the page around it
    const was = shown, layer = top();
    if (!layer) return;
    if (layer !== was) tabbed = null;   // another screen or a dialog came by itself: it starts at its own mark
    if (layer !== was || state.input === 'mouse') enterLayer(layer);
    if (state.input === 'mouse' && pointed && layer === was && !root.classList.contains('kbd') && document.activeElement !== layer) {   // hovering is not moving the focus; the built-in speech names what is under the mouse
      const m = onFocus && marked(layer);
      if (m) tell(m, layer);
      return;
    }
    const own = document.activeElement;
    if (tabbed && own === document.body && reachable(tabbed)) return;   // past the last control: the next Tab begins at the first one
    if (tabbed && own && (layer.contains(own) || own.closest(ZONES)) && reachable(own)) { tabbed = own; tell(own); return; }
    follow();
  };
  const later = () => { if (!timer) timer = setTimeout(check, 60); };
  seen = new MutationObserver(later);
  seen.observe(app, { subtree: true, childList: true, attributes: true, attributeFilter: ['class', 'hidden'] });
  seen.observe(root, { attributes: true, attributeFilter: ['class'] });   // the launch screen is not in #app: it only marks <html>
  seen.observe(document.body, { childList: true });
  subscribe((keys) => { if (keys.has('settings')) syncSpeech(); });
  syncSpeech();
  later();
}
