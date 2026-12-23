// Home: tile row, title line, logo + Play, info row (the hero). Down or the chevron opens the game's info (the game page's
// second screen); on the library tile they open the Library.
// The list of rows (homerows.js) is not reachable from here any more, but add-ons can still register rows.
// The hero's focus lives in state.focusId (game id or a special tile); while the rows have it, focusId follows their game.
import { h, ico, enter } from '../dom.js';
import { state, set, subscribe, homeGames, SPECIAL_LIB } from '../state.js';
import { loadRecs, recommendedTags } from '../recs.js';
import { loadGenres } from '../libfilter.js';
import { play } from '../actions.js';
import { t, plural } from '../i18n.js';
import { createRow } from './row.js';
import { createHomeRows } from './homerows.js';
import { createGameBlock } from '../parts/gameblock.js';
import { createInfoCard } from '../parts/infocard.js';
import { openMenu, gameMenuItems } from '../parts/menu.js';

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
  const peek = h('button', { class: 'peek', type: 'button', 'aria-label': t('home.more'), onclick: () => down() }, ico('chevron'));
  const empty = h('div', { class: 'home-empty', hidden: true }, h('b', null, t('home.empty')), h('span', null, t('home.emptyHint')), h('button', { class: 'play ringable is-focus', type: 'button', onclick: () => findGames() }, t('home.emptyAct')));
  const emptyBtn = empty.lastChild;
  let onEmpty = true;   // no games yet: the button has the focus, Up goes to the library tile
  const findGames = () => set({ overlay: 'wizard' });
  const isEmpty = () => !empty.hidden;
  function paintEmpty() { root.classList.toggle('no-games', isEmpty() && onEmpty); emptyBtn.classList.toggle('is-focus', onEmpty); }

  let heroId = null;   // the hero's focus while the rows are open
  const rows = createHomeRows({
    onActivate: (e) => { if (e.game) play(e.id); else openStore(e.item); },
    onMenu: (g, o) => openMenu(o.anchor || null, gameMenuItems(g, { page: () => openPage(g.id) }), o.at ? { at: o.at } : {}),
    onFocus: (e) => { if (e.game) set({ focusId: e.id, lastGameId: e.id }); },
    onExit: () => showHero(),
  });
  const heroEls = [row.el, titleline, libLine, block.el, card.el, peek, empty];
  root.append(row.el, titleline, libLine, block.el, card.el, peek, empty, rows.el);
  rows.el.inert = true;

  const idx = () => Math.max(0, entries.findIndex((e) => e.id === state.focusId));

  function buildEntries() {
    entries = [...homeGames().map((g) => ({ id: g.id, game: g })), { id: SPECIAL_LIB }];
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
  function openStore(item) { set({ overlay: null, storePageKey: item.key, storePageTitle: item.title, storeFrom: 'home', screen: 'storepage' }); }

  function showHero(jump) {
    if (jump === 'recent') { const g = entries.find((x) => x.game && x.id === newestId()); if (g) set({ focusId: g.id, lastGameId: g.id }); }
    if (!state.homeRows) return;
    const back = entries.some((e) => e.id === heroId) ? { focusId: heroId, ...(heroId !== SPECIAL_LIB ? { lastGameId: heroId } : {}) } : {};
    set({ homeRows: false, ...back });
  }
  /** Down from the hero: the focused game's info (PS5-style), or the list of rows from the library tile. */
  function down() {
    const e = entries[idx()];
    if (e && e.game && !e.game.addon) set({ pageId: e.id, pageFrom: 'home', pageInfo: true, screen: 'page' });
    else if (e && e.id === SPECIAL_LIB) set({ screen: 'library' });
    return true;
  }
  /** The game added last, which Home focuses after a scan finds new games. */
  function newestId() {
    let best = null;
    for (const e of entries) if (e.game && (!best || (e.game.addedAt || 0) > (best.addedAt || 0))) best = e.game;
    return best && best.addedAt ? best.id : null;
  }
  function paintMode() {
    const on = state.homeRows;
    root.classList.toggle('rows', on);
    for (const e of heroEls) e.inert = on;
    rows.el.inert = !on;
  }

  let lastShown = null;
  function fillInfo() {
    const e = entries[idx()];
    const g = e && e.game;
    const animate = (g && g.id) !== lastShown;
    lastShown = g ? g.id : (e && e.id);
    block.el.classList.toggle('off', !g);
    libLine.hidden = !!g || !(e && e.id === SPECIAL_LIB);
    card.el.classList.toggle('off', !g);
    peek.classList.toggle('off', !!(g && g.addon) || (!g && !(e && e.id === SPECIAL_LIB)));
    badge.hidden = !(g && g.status);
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
    paintEmpty();
  }

  function rebuild() {
    buildEntries();
    // keep focus when still present, else the first game (or the library tile when empty);
    // on first run the library was empty when focus was placed: move to the first game once there is one
    const stale = state.focusId === SPECIAL_LIB && !state.lastGameId && entries.some((e) => e.game);
    const mine = state.homeRows ? heroId : state.focusId;
    if (stale || !entries.some((e) => e.id === mine)) {
      const e = entries[0] && entries[0].game ? entries[0] : entries[entries.length - 1];
      if (state.homeRows) heroId = e.id; else set({ focusId: e.id, ...(e.game ? { lastGameId: e.id } : {}) });
    }
    row.setEntries(entries, idx(), { keep: true });
    fillInfo();
  }

  /** The recommendations row asks the store only while it is on and there are genres to go on. */
  function wantRecs() {
    const on = (state.settings.homeRows || []).some((r) => r.id === 'recs' && r.on);
    if (!on) return;
    loadGenres().then(() => { if (recommendedTags().length) loadRecs(); });
  }
  function refreshRows() {
    wantRecs();
    const n = rows.refresh();
    if (!n && state.homeRows) showHero();
  }

  subscribe((keys) => {
    if (keys.has('homeJump') && state.homeJump) {
      const j = state.homeJump === 'first' ? null : state.homeJump;
      set({ homeJump: null });
      if (state.screen === 'home') showHero(j);
    }
    if (keys.has('homeRows')) paintMode();
    if (keys.has('libVer') || keys.has('settings') || keys.has('recsVer') || keys.has('addonSections') || keys.has('homeRows')) refreshRows();
    if (state.homeRows) {
      if (keys.has('libVer')) rebuild();
      return;
    }
    if (keys.has('libVer')) rebuild();
    else if (keys.has('focusId') || keys.has('homeRows')) {
      row.layout(idx());
      fillInfo();
    }
    if (keys.has('running')) fillInfo();
  });
  paintMode();
  rebuild();
  refreshRows();

  return {
    command(cmd) {
      if (state.homeRows) return rows.command(cmd);
      if (isEmpty()) {
        if (cmd === 'accept' && onEmpty) { findGames(); return true; }
        if ((cmd === 'up' && onEmpty) || (cmd === 'down' && !onEmpty)) { onEmpty = !onEmpty; paintEmpty(); return true; }
        if (cmd === 'down') return true;
      }
      const i = idx();
      switch (cmd) {
        case 'left': focusIndex(i - 1); return true;
        case 'right': focusIndex(i + 1); return true;
        case 'pageLeft': focusIndex(i - 5); return true;
        case 'pageRight': focusIndex(i + 5); return true;
        case 'first': focusIndex(0); return true;
        case 'last': focusIndex(entries.length - 1); return true;
        case 'accept': activate(i); return true;
        case 'down': return down();
        case 'menu': { const g = entries[i] && entries[i].game; if (g) openMenu(block.more, gameMenuItems(g, { page: () => openPage(g.id) })); return true; }
        default: return false;
      }
    },
    wheel(dir, e) { if (state.homeRows) rows.wheel(dir, e); else focusIndex(idx() + dir); },
    openPage,
    focusedGame: () => (state.homeRows ? rows.focusedGame() : entries[idx()] && entries[idx()].game) || null,
  };
}
