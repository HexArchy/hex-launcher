// Popup menu: a glass list with a white focused row.
import { h, reducedMotion } from '../dom.js';
import { unitPx, edgePx } from '../scale.js';
import { state, STATUSES, isChild } from '../state.js';
import { sourceApp } from '../util.js';
import { openManage, openGameHelp } from '../open.js';
import { t } from '../i18n.js';
import { toggleFavorite, setHidden, openLauncher, install, quitGame, isQuitting, stopWaiting, isStarting, setStatus, toggleCollection, newCollection, removeCollection, pickThirdParty } from '../actions.js';
import { reveal } from '../nav.js';
import { isPinned, togglePin } from '../homeprefs.js';
import { isNext, addNext, removeNext } from '../playnext.js';
import { streamItem } from '../stream.js';
import { isOutside } from '../copies.js';
import { overlayItem } from './overlayrow.js';
import { ingameItem } from './ingamerow.js';

/** The first moment of what comes by itself: a press meant for what was there before chooses nothing in it. Back always works. The one rule for menus, for the
 *  cards of parts/prompt.js and for the question of an update (docs/ui-rules.md, "Input"). */
export const CALM = 600;
/** After a longer wait the press that asked is forgotten, and the answer comes by itself too. */
export const LATE = 1000;
/** Starts such a moment: a function that says whether it still lasts. */
export const calm = (on = true) => { const end = on ? performance.now() + CALM : 0; return () => performance.now() < end; };
/** The moment of a menu or a question that came by itself, or long after the press that asked for it. */
export const calmAfter = (byItself, pressedAt) => calm(byItself || (pressedAt != null && performance.now() - pressedAt > LATE));

let quiet = calm(false);
let items = [], idx = 0, open = false, asks = false, onClose = null, lastAt = null;
let again = null, parent = null, from = null;   // how this menu is opened again; the menu it came out of (Back leads there); the menu whose item runs right now
const root = () => document.getElementById('menu');

export const isMenuOpen = () => open;
/** A menu that came out of another one: Back goes one step back, to that one. */
export const isSubMenu = () => open && !!parent;
/** The menu is a question: nothing may take its place before it is answered. */
export const isQuestionOpen = () => open && asks && !!onClose;

/** The menu of a game from an add-on's store. Set by addonstores.js: there is no such game before the add-ons are loaded. */
let storeMenu = () => [];
export const setStoreMenu = (fn) => { storeMenu = fn; };

/** An item: `label`, `run`, and maybe `check`, `sep` (a line above it), `desc` (a quiet second line). `full`: the title is something the user approves (a command), so all of it is shown and a very long one scrolls. Without an anchor or a point the menu is centred; under a row it hangs at the right, by the value it changes. `byItself`: no press asked for it (an event of the backend): it takes no choice at first. `pressedAt` (performance.now()): the press that asked for it, when something was waited for in between; after `LATE` it is the same. */
/** A choice of one of several starts on the one that stands; switches and actions start at the top. */
function tickedOne(list) {
  const ticks = list.filter((it) => it.check !== undefined);
  return ticks.length > 1 && ticks.filter((it) => it.check).length === 1 ? list.findIndex((it) => it.check) : 0;
}

export function openMenu(anchor, list, { at, onclose, title, note, align = anchor && anchor.classList.contains('st-row') ? 'right' : undefined, full, index = tickedOne(list), byItself = false, pressedAt = null } = {}) {
  closeMenu();
  quiet = calmAfter(byItself, pressedAt);
  items = list;
  idx = 0;
  open = true;
  onClose = onclose || null;
  asks = !!(title || onclose);
  // a question that waits for its answer has it by now: nothing leads back into it
  again = onclose ? null : (i) => openMenu(anchor && anchor.isConnected === false ? null : anchor, list, { at: anchor && anchor.isConnected === false ? spot : at, title, note, align, full, index: i });
  const el = root();
  el.textContent = '';
  const box = h('div', { class: 'menu-list', role: 'menu', 'aria-label': title ? [title, note].filter(Boolean).join('. ') : null }, title ? h('div', { class: 'menu-title' + (full ? ' full' : '') }, title) : null, note ? h('div', { class: 'menu-note' }, note) : null);
  // check marks (check: true / false) get their own column, so every label starts at the same x
  const hasCheck = list.some((it) => it.check !== undefined);
  list.forEach((it, i) => {
    if (it.sep && i > 0) box.append(h('div', { class: 'menu-sep', role: 'separator' }));
    box.append(h('button', {
      class: 'menu-item' + (i === 0 ? ' on' : '') + (it.desc ? ' two' : ''), type: 'button', role: it.check === undefined ? 'menuitem' : 'menuitemcheckbox', 'aria-checked': it.check === undefined ? null : String(!!it.check),
      onpointerenter: () => focus(i), onclick: () => { activate(i); },
    }, hasCheck ? h('i', { class: 'menu-chk', 'aria-hidden': 'true' }, it.check ? '✓' : '') : null, h('span', { class: 'menu-lbl' }, it.label, it.desc ? h('small', {}, it.desc) : null)));
  });
  el.append(box);
  el.hidden = false;
  // Position next to the anchor (or at a point), clamped into the window. The bottom strip belongs to the hint bar:
  // the menu ends at least 48u above it, a taller menu scrolls.
  const e = edgePx(), W = innerWidth - e.x, m = 12, left = e.x + m, top = e.y + m;
  let H = innerHeight - e.y - Math.round(150 * unitPx());
  const info = state.screen === "page" && !state.overlay ? document.querySelector(".page:not(.det)") : null;
  const sec = info ? info.querySelector(".psec") : null;
  if (sec) H = Math.min(H, Math.max(Math.round(200 * unitPx()), Math.round(atRest(sec).top - 24 * unitPx())));   // never over the info row (viewport coords)
  box.style.maxHeight = Math.max(Math.round(120 * unitPx()), Math.min(900 * unitPx(), H - e.y - 2 * m)) + 'px';
  const bw = box.offsetWidth, bh = box.offsetHeight;
  let x, y;
  if (at) {
    // `right`: the point is the menu's top-right corner
    x = at.right ? at.x - bw : at.x; y = at.y;   // too long for below the point: it moves up (the clamp further down), it is not cut
  } else if (!anchor) {
    x = (innerWidth - bw) / 2; y = (H - bh) / 2;
  } else {
    const r = atRest(anchor.classList.contains('lcell') && anchor.querySelector('.lface') || anchor);
    x = align === 'right' ? r.right - bw : r.left; y = r.bottom + 14;
    if (y + bh > H - m) y = r.top - bh - 14;
    // a long list fits neither under nor over its row: centre it on the row
    if (y < top && align === 'right') y = r.top + r.height / 2 - bh / 2;
    // The "..." button sits under the big title: open the menu to its right, never above the title block's bottom edge.
    // If that does not fit, go below or above the button, whichever clears the title.
    const art = anchor.classList.contains('more') && anchor.closest('.gblock') ? anchor.closest('.gblock').querySelector('.gart') : null;
    if (anchor.classList.contains('more') && r.right + 18 + bw <= W - m) {
      const floor = art ? atRest(art).bottom + m : top;
      const ry = Math.max(r.bottom - bh, floor);
      if (ry + bh <= H - m) { x = r.right + 18; y = ry; }
      else if (r.bottom + 14 + bh <= H - m) { x = r.left; y = r.bottom + 14; }
      else if (r.top - bh - 14 >= floor) { x = r.left; y = r.top - bh - 14; }
      else { x = r.right + 18; y = ry; }
    }
  }
  // a tile stays visible: its menu opens beside it, on the side with room
  const tile = !at && anchor && ['lcell', 'mcell'].some((c) => anchor.classList.contains(c)) ? atRest(anchor.querySelector('.lface') || anchor) : null;
  if (tile) { const gap = Math.round(24 * unitPx()); x = tile.right + gap + bw <= W - m ? tile.right + gap : tile.left - gap - bw; y = tile.top; }
  // a menu hanging off a control stays inside the content edge (220u from the right)
  const edge = at || !anchor || tile ? W - m : W - Math.round(220 * unitPx());
  x = Math.max(left, Math.min(edge - bw, x));
  y = Math.max(top, Math.min(H - bh - m, y));
  // the big name over the buttons is what the menu is about: a tall menu stands beside it or over it, never on a part of it
  const name = !at && anchor ? nameRect(anchor) : null;
  if (name && x < name.right && x + bw > name.left && y < name.bottom && y + bh > name.top) {
    const gap = Math.round(24 * unitPx()), side = name.right + gap;
    if (side + bw <= edge && side - x <= 640 * unitPx()) x = side;
    else if (name.top - gap - bh >= top) { x = Math.max(left, name.left); y = name.top - gap - bh; }
    else if (side + bw <= edge) x = side;
  }
  box.style.transform = at && at.right ? `translate(calc(${x + bw}px - 100%), ${y}px)` : `translate(${x}px, ${y}px)`;   // hung by its right corner, it grows to the left with larger text
  // the menu grows out of what it hangs on, not out of its own corner
  const ar = !at && anchor ? atRest(anchor) : null;
  const ax = at ? at.x : ar ? ar.left + ar.width / 2 : x, ay = at ? at.y : ar ? ar.top + ar.height / 2 : y;
  // the box is laid out at 0,0 and moved by its translate, so the origin is in page coordinates, kept inside the menu
  box.style.transformOrigin = `${Math.max(x, Math.min(x + bw, ax))}px ${Math.max(y, Math.min(y + bh, ay))}px`;
  const spot = lastAt = at && !at.right ? at : { x, y };   // the point asked for, so a short menu after a long one stands there again
  if (index) focus(index);
  requestAnimationFrame(() => box.classList.add('shown'));
}

/** Where `box` (of `el`) will stand: while its screen still slides in, what is left of the way is taken off. */
function atRest(el, box = el) {
  const r = box.getBoundingClientRect(), screen = el.closest('.screen.active'), way = screen ? getComputedStyle(screen).transform : 'none';
  if (way === 'none') return r;
  const { m41, m42 } = new DOMMatrixReadOnly(way);
  return new DOMRect(r.x - m41, r.y - m42, r.width, r.height);
}

/** What is written or drawn of a game's name over the button `anchor`, in window coordinates; null elsewhere. */
function nameRect(anchor) {
  const el = anchor.closest('.gblock')?.querySelector('.gart .gtitle, .gart .logo');
  if (!el) return null;
  const range = document.createRange();
  range.selectNodeContents(el);
  const r = atRest(el, el.classList.contains('logo') ? el : range);
  return r.width ? r : null;
}

/** The closed menu goes the way it came; it is out of the page's logic at once. */
function fadeAway(box) {
  const left = h('div', { class: 'menu', 'aria-hidden': 'true' }, box);
  left.inert = true;
  root().after(left);
  setTimeout(() => left.remove(), 300);   // a hidden window ends no animation
  box.animate([{ opacity: 1, scale: 1 }, { opacity: 0, scale: .97 }], { duration: 110, easing: 'ease-out', fill: 'forwards' }).onfinish = () => left.remove();
}

export function closeMenu() {
  if (!open) return;
  open = false; again = parent = null;
  const box = root().querySelector('.menu-list');
  root().hidden = true;
  if (box && !reducedMotion()) fadeAway(box);
  root().textContent = '';
  const cb = onClose; onClose = null;
  cb && cb();
}

/** The window lost the focus: the menu of a thing goes, like the system's. A question or a choice stays, for looking away is no answer to it
 *  (a new screen mode or an administrator prompt takes the focus by itself). */
export function blurMenu() { if (!asks) closeMenu(); }

function focus(i) {
  idx = i;
  [...root().querySelectorAll('.menu-item')].forEach((b, j) => { b.classList.toggle('on', j === i); if (j === i) reveal(b); });
}
function activate(i = idx) {
  if (quiet()) return;
  const it = items[i], me = again && { again, idx: i, parent };
  closeMenu();
  from = me;
  try { it && it.run(); } finally { from = null; }
}
function back() {
  const p = parent;
  if (!p) { closeMenu(); return; }
  p.again(p.idx);
  parent = p.parent;
}

/** Up and down read a long approved title first, then move between the items. */
function readTitle(cmd) {
  const el = root().querySelector('.menu-title.full');
  if (!el || idx !== 0 || (cmd !== 'up' && cmd !== 'down')) return false;
  const was = el.scrollTop;
  el.scrollTop += (cmd === 'down' ? 1 : -1) * el.clientHeight * 0.7;
  return Math.abs(el.scrollTop - was) > 1;
}

export function menuCommand(cmd) {
  if (readTitle(cmd)) return true;
  if (cmd === 'up') focus((idx + items.length - 1) % items.length);
  else if (cmd === 'down') focus((idx + 1) % items.length);
  else if (cmd === 'accept') activate();
  else if (cmd === 'back') back();
  else if (cmd === 'menu') closeMenu();
  return true;
}

/** A second menu where the first one was (the first closes when an item runs). Called right from an item, Back leads to the first one again. */
export function openSub(list, title) {
  const up = from;
  let at = lastAt;
  const more = state.screen === 'page' ? document.querySelector('.page .more') : null;
  if (!at && more) { const r = more.getBoundingClientRect(); at = { x: r.right + 18, y: r.bottom }; }
  openMenu(null, list, { at: at || { x: 200, y: 200 }, title });
  parent = up;
}

function statusItems(g) {
  return [...STATUSES.map((s) => ({ label: t('st.' + s), check: g.status === s, run: () => setStatus(g.id, g.status === s ? null : s) })),
    ...(g.status ? [{ label: t('st.none'), check: false, run: () => setStatus(g.id, null) }] : [])];
}

function collectionItems(g) {
  const mine = g.collections || [];
  return [...state.collections.map((c) => ({ label: c, check: mine.includes(c), run: () => toggleCollection(g.id, c, !mine.includes(c)) })),
    { label: t('coll.new'), run: () => newCollection(g.id) },
    ...(state.collections.length ? [{ label: t('coll.delete'), run: () => openSub(state.collections.map((c) => ({ label: c, run: () => confirmRemove(c) })), t('coll.deleteTitle')) }] : [])];
}

const confirmRemove = (name) => openSub([{ label: t('ask.cancel'), run: () => {} }, { label: t('coll.deleteDo'), run: () => removeCollection(name) }], t('coll.deleteAsk', { c: name }));

/** Status first, then the list of what to play next, then the collections: one list, one picker. */
function statusAndCollections(g) {
  const st = statusItems(g), co = collectionItems(g);
  if (!g.hidden) st.push({ label: t('nx.mark'), sep: true, check: isNext(g), run: () => (isNext(g) ? removeNext(g.id) : addNext(g.id)) });
  if (co.length) co[0] = { ...co[0], sep: true };
  return [...st, ...co];
}

/** The short "…" menu of one game: six rows at most, in every state. Hiding, the place on Home, the rating, launch options, the folder, file checks, uninstall and the rest live on the manage screen (views/manage.js), which the last row opens. */
export function gameMenuItems(g, { page, onPage, select } = {}) {
  if (g.addon && g.addon.kind === 'store') return storeMenu(g);
  if (g.addon) return [{ label: t('play.play'), run: () => import('../addons.js').then((m) => m.activateAddonGame(g)) }];   // nothing else applies to an addon tile
  const list = [];
  if (page) list.push({ label: t('menu.page'), run: page });
  const starts = isStarting(g.id), running = starts || (state.running[g.id] && state.running[g.id] !== 'closing');
  // one row for what the game is doing: give up its start, choose its launcher or install it. The game's own page has the button for the first
  if (running) { if (starts && !onPage) list.push({ label: t('launch.stopWaiting'), run: () => stopWaiting(g.id) }); }
  else if (g.source === 'thirdparty' && state.thirdParty.some((x) => 'thirdparty:' + x.id === g.id && x.launchers.filter((l) => !l.needsJava).length > 1)) list.push({ label: t('tp.change'), run: () => pickThirdParty(g) });
  else if (!g.installed && !g.system && !onPage && !isChild()) list.push({ label: t('play.install'), run: () => install(g.id) });
  const other = running ? null : streamItem(g, openSub);
  if (other) list.push(other);
  // on the game's own page only: this is where a player who is stuck comes back to, and the menus of tiles are full. Not for a child: it
  // leads to the open web
  if (onPage && !isChild()) list.push({ label: t('help.title'), run: () => openGameHelp(g.id) });
  list.push({ label: g.favorite ? t('menu.unfav') : t('menu.fav'), run: () => toggleFavorite(g.id) });
  // a hidden game is not on Home, so there is nothing to pin: the way back into the library stands here instead
  if (g.hidden) list.push({ label: t('menu.show'), run: () => setHidden(g.id, false) });
  // with a second way to play or the guides the list could have a seventh row: pinning is on the manage screen too
  else if (!((other || onPage) && list.length + (select ? 1 : 0) > 3)) list.push({ label: isPinned(g.id) ? t('menu.unpin') : t('menu.pin'), run: () => togglePin(g.id) });
  list.push({ label: t('menu.statusColl'), run: () => openSub(statusAndCollections(g), t('menu.statusColl')) });
  if (select) list.push({ label: t('sel.start'), run: select });
  const over = onPage && !running ? overlayItem(g.id) : null;
  if (over) list.push(over);
  const own = onPage ? ingameItem(g.id) : null;
  if (own) list.push(own);
  if (!isChild()) list.push({ label: t('menu.manage'), run: () => openManage(g.id) });
  // ends the game at once: last and apart, never under a thumb that only opened the menu. The page has a button for it
  if (running && !starts && !onPage && !isOutside(g.id) && !isQuitting(g.id)) list.push({ label: t('play.quit'), sep: true, run: () => quitGame(g.id) });
  return list;
}

/** Menu of the installed launchers. */
export function launcherMenuItems() {
  const list = state.launchers.filter((l) => l.installed && l.source !== 'thirdparty').map((l) => ({ label: sourceApp(l.source), run: () => openLauncher(l.source) }));
  return list.filter((x, i) => list.findIndex((y) => y.label === x.label) === i);   // Linux: Heroic stands for several stores
}

document.addEventListener('pointerdown', (e) => { if (open && !e.target.closest('#menu')) closeMenu(); }, true);
