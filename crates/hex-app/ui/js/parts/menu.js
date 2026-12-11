// Popup menu (glass list, white focused item). Keyboard: up/down/accept/back via command().
import { h } from '../dom.js';
import { state } from '../state.js';
import { sourceApp } from '../util.js';
import { t } from '../i18n.js';
import { toggleFavorite, openFolder, setHidden, openLauncher, install, quitGame } from '../actions.js';

let items = [], idx = 0, open = false, onClose = null;
const root = () => document.getElementById('menu');

export const isMenuOpen = () => open;

export function openMenu(anchor, list, { at, onclose, title } = {}) {
  closeMenu();
  items = list;
  idx = 0;
  open = true;
  onClose = onclose || null;
  const el = root();
  el.textContent = '';
  const box = h('div', { class: 'menu-list', role: 'menu' }, title ? h('div', { class: 'menu-title' }, title) : null);
  list.forEach((it, i) => box.append(h('button', {
    class: 'menu-item' + (i === 0 ? ' on' : ''), type: 'button', role: 'menuitem',
    onpointerenter: () => focus(i), onclick: () => { activate(i); },
  }, it.label)));
  el.append(box);
  el.hidden = false;
  // position next to the anchor (or at a pointer position), clamped into the window
  const bw = box.offsetWidth, bh = box.offsetHeight, W = innerWidth, H = innerHeight, m = 12;
  let x, y;
  if (at) { x = at.x; y = at.y; } else {
    const r = anchor.getBoundingClientRect();
    x = r.left; y = r.bottom + 14;
    if (y + bh > H - m) y = r.top - bh - 14;
  }
  x = Math.max(m, Math.min(W - bw - m, x));
  y = Math.max(m, Math.min(H - bh - m, y));
  box.style.transform = `translate(${x}px, ${y}px)`;
  requestAnimationFrame(() => box.classList.add('shown'));
}

export function closeMenu() {
  if (!open) return;
  open = false;
  root().hidden = true;
  root().textContent = '';
  const cb = onClose; onClose = null;
  cb && cb();
}

function focus(i) {
  idx = i;
  [...root().querySelectorAll('.menu-item')].forEach((b, j) => b.classList.toggle('on', j === i));
}
function activate(i = idx) {
  const it = items[i];
  closeMenu();
  it && it.run();
}

export function menuCommand(cmd) {
  if (cmd === 'up') focus((idx + items.length - 1) % items.length);
  else if (cmd === 'down') focus((idx + 1) % items.length);
  else if (cmd === 'accept') activate();
  else if (cmd === 'back' || cmd === 'menu') closeMenu();
  return true;
}

/** Items for one game. */
export function gameMenuItems(g, { page, onPage } = {}) {
  const list = [];
  if (page) list.push({ label: t('menu.page'), run: page });
  if (state.running[g.id]) list.push({ label: t('play.quit'), run: () => quitGame(g.id) });
  if (!g.installed && !onPage) list.push({ label: t('play.install'), run: () => install(g.id) });
  list.push({ label: g.favorite ? t('menu.unfav') : t('menu.fav'), run: () => toggleFavorite(g.id) });
  if (g.installDir) list.push({ label: t('menu.folder'), run: () => openFolder(g.id) });
  list.push({ label: g.hidden ? t('menu.show') : t('menu.hide'), run: () => setHidden(g.id, !g.hidden) });
  list.push({ label: t('menu.openApp', { app: sourceApp(g.source) }), run: () => openLauncher(g.source) });
  return list;
}

/** Menu of launchers (the "all" store tile). */
export function launcherMenuItems() {
  return state.launchers.filter((l) => l.installed).map((l) => ({ label: sourceApp(l.source), run: () => openLauncher(l.source) }));
}

document.addEventListener('pointerdown', (e) => { if (open && !e.target.closest('#menu')) closeMenu(); }, true);
