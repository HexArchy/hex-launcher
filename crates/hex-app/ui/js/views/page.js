// Game page: small tile + title on top, logo, Play, details. Slides up from Home / Library.
import { h, enter } from '../dom.js';
import { state, set, subscribe, gameById } from '../state.js';
import { play } from '../actions.js';
import { sourceName, fmtPlaytime, fmtLastPlayed, fmtSize } from '../util.js';
import { t } from '../i18n.js';
import { faceEl } from '../parts/art.js';
import { createGameBlock } from '../parts/gameblock.js';
import { openMenu, gameMenuItems } from '../parts/menu.js';

export function mountPage(root) {
  const tile = h('div', { class: 'ptile' });
  const title = h('h1', { class: 'ptitle' });
  const block = createGameBlock({
    onPlay: (id) => play(id),
    onMore: (g, anchor) => openMenu(anchor, gameMenuItems(g)),
  });
  const v = { time: h('b'), last: h('b'), size: h('b'), launcher: h('b'), folder: h('b') };
  const col = (label, b, cls = '') => h('div', { class: 'k ' + cls }, h('span', null, label), b);
  const sec = h('div', { class: 'psec' }, h('h2', null, t('info.details')),
    h('div', { class: 'cols' },
      col(t('info.time'), v.time), col(t('info.last'), v.last), col(t('info.size'), v.size),
      col(t('info.launcher'), v.launcher), col(t('info.folder'), v.folder, 'wide')));
  const ptop = h('div', { class: 'ptop' }, tile, title);
  root.append(ptop, block.el, sec);

  let fi = 0;   // 0 play, 1 more
  const setFocus = (i) => { fi = i; block.buttons.forEach((b, j) => b.classList.toggle('is-focus', j === i)); };
  block.buttons.forEach((b, j) => b.addEventListener('pointerenter', () => setFocus(j)));

  let shown = null;
  function fill() {
    const g = gameById(state.pageId);
    if (!g) return;
    const animate = g.id !== shown && state.screen === 'page';
    shown = g.id;
    title.textContent = g.title;
    tile.textContent = '';
    tile.append(faceEl(g, 'pface'));
    block.update(g, { animate });
    v.time.textContent = fmtPlaytime(g.playtimeSecs);
    v.last.textContent = fmtLastPlayed(g.lastPlayed);
    v.size.textContent = fmtSize(g.sizeBytes) || (g.installed ? '—' : t('info.notInstalled'));
    v.launcher.textContent = sourceName(g.source);
    v.folder.textContent = g.installDir || t('info.notInstalled');
    if (animate) enter([ptop, sec], 0);
  }
  subscribe((keys) => {
    if (keys.has('pageId') || keys.has('libVer') || keys.has('running')) fill();
    if (keys.has('screen') && state.screen === 'page') { setFocus(0); fill(); }
  });
  fill();
  setFocus(0);

  return {
    command(cmd) {
      switch (cmd) {
        case 'left': setFocus(0); return true;
        case 'right': setFocus(1); return true;
        case 'accept': block.buttons[fi].click(); return true;
        case 'menu': block.more.click(); return true;
        case 'up': case 'back': set({ screen: state.pageFrom }); return true;
        case 'down': return true;
        default: return false;
      }
    },
  };
}
