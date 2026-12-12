// Home: tile row, title line, logo + Play, info row. Focus lives in state.focusId (game id or a special tile).
import { h, ico, enter } from '../dom.js';
import { state, set, subscribe, homeGames, homeSections, activeSection, SPECIAL_LIB } from '../state.js';
import { recommendedTags, openRecommendations } from '../recs.js';
import { play } from '../actions.js';
import { t, plural } from '../i18n.js';
import { createRow } from './row.js';
import { createGameBlock } from '../parts/gameblock.js';
import { createInfoCard } from '../parts/infocard.js';
import { openMenu, gameMenuItems } from '../parts/menu.js';

const secName = (s) => (s.startsWith('addon:') ? (state.addonSections[s] || {}).title || '' : t('home.sec.' + s));   // an addon's row has the title its manifest gave

export function mountHome(root) {
  let entries = [];
  const row = createRow({
    onPick: (i, click) => { if (i === idx()) { if (click) activate(i); } else focusIndex(i); },
    onActivate: (i) => activate(i, true),
    onMenu: (i, e) => { focusIndex(i); const g = entries[i].game; g && openMenu(null, gameMenuItems(g, { page: () => openPage(g.id) }), { at: { x: e.clientX, y: e.clientY } }); },
  });
  const badge = h('span', { class: 'badge' });
  const ttext = h('span', { class: 't' });
  const libLine = h('div', { class: 'home-libline', hidden: true });
  const titleline = h('div', { class: 'titleline' }, badge, ttext);
  const block = createGameBlock({
    onPlay: (id) => play(id),
    onMore: (g, anchor) => openMenu(anchor, gameMenuItems(g, { page: () => openPage(g.id) })),
  });
  const card = createInfoCard();
  const peek = h('button', { class: 'peek', type: 'button', 'aria-label': t('home.more'), onclick: () => { const g = entries[idx()]?.game; g && openPage(g.id); } }, ico('chevron'));
  const empty = h('div', { class: 'home-empty', hidden: true }, h('b', null, t('home.empty')), h('span', null, t('home.emptyHint')));
  const secLabel = h('b');
  const secBtn = h('button', { class: 'drop home-sec', type: 'button', onclick: (e) => openSections(e.currentTarget) }, secLabel, ico('chevron'));
  const secWrap = h('div', { class: 'home-secwrap', id: 'home-sec', hidden: true }, secBtn);
  root.append(secWrap, row.el, titleline, libLine, block.el, card.el, peek, empty);

  /** Sections the row can show (only the ones with games), plus the shortcut to the store's recommendations. */
  function sectionItems() {
    const items = homeSections().map((s) => ({ label: (s === activeSection() ? '\u2713  ' : '\u2003  ') + secName(s), run: () => set({ homeSection: s, focusId: null }) }));
    if (recommendedTags().length) items.push({ label: '\u2003  ' + t('home.sec.recs'), run: openRecommendations });
    return items;
  }
  function openSections(anchor) { const l = sectionItems(); if (l.length > 1) openMenu(anchor, l, { title: t('home.sec.title') }); }
  function paintSection() {
    secLabel.textContent = secName(activeSection());
    secWrap.hidden = sectionItems().length < 2;
  }

  const idx = () => Math.max(0, entries.findIndex((e) => e.id === state.focusId));

  function buildEntries() {
    const games = homeGames();
    entries = [...games.map((g) => ({ id: g.id, game: g })), { id: SPECIAL_LIB }];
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
    else play(e.id);
  }

  function openPage(id) { if (String(id).startsWith('addon:')) return;   // an addon's tile has no game page
  set({ pageId: id, pageFrom: 'home', screen: 'page' }); }
  /** The section pill sits under the row on the right: Right from the last tile (or Down from the library tile) reaches it, Up goes straight to the tabs. */
  function toPill() { if (secWrap.hidden) return false; secBtn.focus(); return true; }

  let lastShown = null;
  function fillInfo() {
    const e = entries[idx()];
    const g = e && e.game;
    const animate = (g && g.id) !== lastShown;
    lastShown = g ? g.id : (e && e.id);
    block.el.classList.toggle('off', !g);
    libLine.hidden = !!g || !(e && e.id === SPECIAL_LIB);
    card.el.classList.toggle('off', !g);
    peek.classList.toggle('off', !g || !!g.addon);
    badge.hidden = !(g && g.status);   // where a game comes from does not matter on Home; its play status does
    if (g && g.status) badge.textContent = t('st.' + g.status);
    if (g) {
      block.update(g, { animate }); card.update(g, { animate });
      ttext.textContent = g.title;
    } else if (e && e.id === SPECIAL_LIB) {
      ttext.textContent = t('home.libraryTitle');
      const n = state.games.length;
      libLine.textContent = t('home.libLine', { n, w: plural('u.game', n) });
    }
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
      const e = entries[0] && entries[0].game ? entries[0] : entries[entries.length - 1];
      set({ focusId: e.id, ...(e.game ? { lastGameId: e.id } : {}) });
    }
    const apply = () => { row.setEntries(entries, idx(), { keep: !animated }); fillInfo(); };
    if (!animated) return apply();
    row.el.classList.add('swap');
    clearTimeout(swapTimer);
    swapTimer = setTimeout(() => { apply(); requestAnimationFrame(() => row.el.classList.remove('swap')); }, 140);
  }

  subscribe((keys) => {
    if (keys.has('libVer') || keys.has('homeSection')) paintSection();
    if (keys.has('homeSection')) rebuild(true);
    else if (keys.has('libVer') || keys.has('overlay')) {
      if (keys.has('libVer')) rebuild(false);
    } else if (keys.has('focusId')) {
      row.layout(idx());
      fillInfo();
    }
    if (keys.has('running')) fillInfo();
  });
  paintSection();
  rebuild(false);

  return {
    command(cmd) {
      const i = idx();
      switch (cmd) {
        case 'left': focusIndex(i - 1); return true;
        case 'right': if (i >= entries.length - 1 && toPill()) return true; focusIndex(i + 1); return true;
        case 'pageLeft': focusIndex(i - 5); return true;
        case 'pageRight': focusIndex(i + 5); return true;
        case 'first': focusIndex(0); return true;
        case 'last': focusIndex(entries.length - 1); return true;
        case 'accept': activate(i); return true;
        case 'down': { const e = entries[i]; if (e && e.game) openPage(e.id); else toPill(); return true; }
        case 'filters': openSections(secBtn); return true;
        case 'menu': { const g = entries[i] && entries[i].game; if (g) openMenu(block.more, gameMenuItems(g, { page: () => openPage(g.id) })); return true; }
        default: return false;
      }
    },
    wheel(dir) { const i = idx(); focusIndex(i + dir); },
    openPage,
    focusedGame: () => entries[idx()] && entries[idx()].game || null,
  };
}
