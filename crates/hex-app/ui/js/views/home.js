// Home: tile row, title line, logo + Play, info row. Focus lives in state.focusId (game id or a special tile).
import { h, ico, enter } from '../dom.js';
import { state, set, subscribe, homeGames, SPECIAL_STORE, SPECIAL_LIB } from '../state.js';
import { play, openLauncher } from '../actions.js';
import { sourceShort, sourceApp } from '../util.js';
import { t } from '../i18n.js';
import { createRow } from './row.js';
import { createGameBlock } from '../parts/gameblock.js';
import { createInfoCard } from '../parts/infocard.js';
import { openMenu, gameMenuItems, launcherMenuItems } from '../parts/menu.js';

export function mountHome(root) {
  let entries = [];
  const row = createRow({
    onPick: (i, click) => { if (i === idx()) { if (click) activate(i); } else focusIndex(i); },
    onActivate: (i) => activate(i, true),
    onMenu: (i, e) => { focusIndex(i); const g = entries[i].game; g && openMenu(null, gameMenuItems(g, { page: () => openPage(g.id) }), { at: { x: e.clientX, y: e.clientY } }); },
  });
  const badge = h('span', { class: 'badge' });
  const ttext = h('span', { class: 't' });
  const titleline = h('div', { class: 'titleline' }, badge, ttext);
  const block = createGameBlock({
    onPlay: (id) => play(id),
    onMore: (g, anchor) => openMenu(anchor, gameMenuItems(g, { page: () => openPage(g.id) })),
  });
  const card = createInfoCard();
  const peek = h('button', { class: 'peek', type: 'button', 'aria-label': t('home.more'), onclick: () => { const g = entries[idx()]?.game; g && openPage(g.id); } }, ico('chevron'));
  const empty = h('div', { class: 'home-empty', hidden: true }, h('b', null, t('home.empty')), h('span', null, t('home.emptyHint')));
  root.append(row.el, titleline, block.el, card.el, peek, empty);

  const idx = () => Math.max(0, entries.findIndex((e) => e.id === state.focusId));

  function buildEntries() {
    const games = homeGames();
    entries = [{ id: SPECIAL_STORE }, ...games.map((g) => ({ id: g.id, game: g })), { id: SPECIAL_LIB }];
  }

  function focusIndex(i) {
    i = Math.max(0, Math.min(entries.length - 1, i));
    const e = entries[i];
    const patch = { focusId: e.id };
    if (e.game) patch.lastGameId = e.id;
    set(patch);
  }

  function activate(i) {
    const e = entries[i];
    if (!e) return;
    if (e.id === SPECIAL_LIB) set({ screen: 'library' });
    else if (e.id === SPECIAL_STORE) {
      if (state.tab) openLauncher(state.tab);
      else { const el = row.el.querySelector('.tile.focus'); el && openMenu(el, launcherMenuItems()); }
    } else play(e.id);
  }

  function openPage(id) { set({ pageId: id, pageFrom: 'home', screen: 'page' }); }

  let lastShown = null;
  function fillInfo() {
    const e = entries[idx()];
    const g = e && e.game;
    const animate = (g && g.id) !== lastShown;
    lastShown = g ? g.id : (e && e.id);
    block.el.classList.toggle('off', !g);
    card.el.classList.toggle('off', !g);
    peek.classList.toggle('off', !g);
    badge.hidden = !g;
    if (g) {
      block.update(g, { animate }); card.update(g, { animate });
      badge.textContent = sourceShort(g.source);
      ttext.textContent = g.title;
    } else if (e && e.id === SPECIAL_LIB) {
      ttext.textContent = t('home.libraryTitle');
    } else ttext.textContent = state.tab ? t('home.openApp', { app: sourceApp(state.tab) }) : t('home.launchers');
    if (animate) enter([titleline], 0);
    empty.hidden = !(state.games.length === 0 && !state.loading);
  }

  let swapTimer = 0;
  function rebuild(animated) {
    buildEntries();
    // keep focus when still present, else the first game (or the library tile when the tab is empty)
    // the library was still empty when focus was first placed (first run): move to the first game once there is one
    const stale = state.focusId === SPECIAL_LIB && !state.lastGameId && entries.some((e) => e.game);
    if (stale || !entries.some((e) => e.id === state.focusId)) {
      const e = entries[1] && entries[1].game ? entries[1] : entries[entries.length - 1];
      set({ focusId: e.id, ...(e.game ? { lastGameId: e.id } : {}) });
    }
    const apply = () => { row.setEntries(entries, idx(), { keep: !animated }); fillInfo(); };
    if (!animated) return apply();
    row.el.classList.add('swap');
    clearTimeout(swapTimer);
    swapTimer = setTimeout(() => { apply(); requestAnimationFrame(() => row.el.classList.remove('swap')); }, 140);
  }

  subscribe((keys) => {
    if (keys.has('tab')) {
      const g = homeGames()[0];
      set({ focusId: g ? g.id : SPECIAL_LIB, ...(g ? { lastGameId: g.id } : {}) });
      rebuild(true);
    } else if (keys.has('libVer') || keys.has('overlay')) {
      if (keys.has('libVer')) rebuild(false);
    } else if (keys.has('focusId')) {
      row.layout(idx());
      fillInfo();
    }
    if (keys.has('running')) fillInfo();
  });
  rebuild(false);

  return {
    command(cmd) {
      const i = idx();
      switch (cmd) {
        case 'left': focusIndex(i - 1); return true;
        case 'right': focusIndex(i + 1); return true;
        case 'pageLeft': focusIndex(i - 5); return true;
        case 'pageRight': focusIndex(i + 5); return true;
        case 'first': focusIndex(0); return true;
        case 'last': focusIndex(entries.length - 1); return true;
        case 'accept': activate(i); return true;
        case 'down': { const e = entries[i]; if (e && e.game) openPage(e.id); return true; }
        case 'menu': { const g = entries[i] && entries[i].game; if (g) openMenu(block.more, gameMenuItems(g, { page: () => openPage(g.id) })); return true; }
        default: return false;
      }
    },
    wheel(dir) { const i = idx(); focusIndex(i + dir); },
    openPage,
    focusedGame: () => entries[idx()] && entries[idx()].game || null,
  };
}
