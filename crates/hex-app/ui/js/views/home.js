// Home: tile row, title line, logo + Play, info row (the hero). Down or the chevron opens the game's info (the game page's
// second screen); on the library tile they open the Library.
// The list of rows (homerows.js: collections, add-ons) is there only when the user turned one on in Settings > Home: Down on the
// library tile or the "rows" button open it; View / F2 is "What to play". Its tiles exist only while it is open.
// The hero's focus lives in state.focusId (game id or a special tile); while the rows have it, focusId follows their game.
import { h, ico, enter, emptyState } from '../dom.js';
import { state, set, subscribe, homeGames, homeLeft, libraryCount, callHome, cameAt, homeRows, SPECIAL_LIB, isChild, shown } from '../state.js';
import { isPinned, stepPin, endPinMove } from '../homeprefs.js';
import { play } from '../actions.js';
import { noGames } from '../parts/nogames.js';
import { t, plural } from '../i18n.js';
import { createRow } from './row.js';
import { createHomeRows } from './homerows.js';
import { createGameBlock } from '../parts/gameblock.js';
import { createInfoCard } from '../parts/infocard.js';
import { openMenu, gameMenuItems } from '../parts/menu.js';
import { openWhatPlay } from '../open.js';

export function mountHome(root) {
  let entries = [];
  const row = createRow({
    onPick: (i, click) => { if (state.homeMove) { if (click && i === idx()) endPinMove(); else stepPin(i); } else if (i === idx()) { if (click) activate(i); } else focusIndex(i); },
    onActivate: (i) => { if (!state.homeMove) activate(i); },
    onMenu: (i, e) => { if (state.homeMove) { endPinMove(); return; } focusIndex(i); const g = entries[i].game; openMenu(null, g ? menuOf(g) : libMenu(), { at: { x: e.clientX, y: e.clientY } }); },
  });
  const menuOf = (g) => gameMenuItems(g, { page: () => openPage(g.id) });
  /** The library tile's own menu: what adds to the library is one of the library's own actions, but far away there. */
  const libMenu = () => [{ label: t('hint.open'), run: () => set({ screen: 'library' }) }, ...(state.games.length ? [{ label: t('wp.title'), run: openWhatPlay }] : []), ...(isChild() ? [] : [{ label: t('cg.add'), run: () => import('../custom.js').then((m) => m.addGameFlow()) }, { label: t('fs.menu'), run: () => import('./folderscan.js').then((m) => m.openFolderScan()) }])];
  const badge = h('span', { class: 'badge' });
  const pinMark = h('span', { class: 'pinmark', hidden: true }, ico('pin'));
  const ttext = h('span', { class: 't' });
  const libLine = h('div', { class: 'home-libline', hidden: true });
  const titleline = h('div', { class: 'titleline' }, pinMark, badge, ttext);
  let bigTitle = false;   // the block says the name in large letters (there is no logo): once is enough
  const block = createGameBlock({
    onTitle: (on) => { bigTitle = on; paintName(); },
    onPlay: (id) => play(id),
    onMore: (g, anchor) => openMenu(anchor, menuOf(g)),
  });
  const focusedGame = () => { const e = entries[idx()]; return (e && e.game) || null; };
  function paintName() { ttext.hidden = bigTitle && !state.homeMove && !!focusedGame(); }
  const card = createInfoCard();
  const peek = h('button', { class: 'peek', type: 'button', tabindex: '-1', 'aria-label': t('home.more'), onclick: () => down() }, ico('chevron'));
  const more = h('button', { class: 'hr-open ringable', type: 'button', hidden: true, onclick: () => openRows() }, ico('chevron'), h('span', null, t('hint.rows')));
  const empty = h('div', { class: 'empty-page home-empty', hidden: true });
  // no games yet: what to do about it. The buttons have the focus (Left, Right), Up goes to the top bar
  let emptyBtns = [], emptyAt = 0, emptySig = '';
  function drawEmpty() {
    const s = noGames(), sig = [s.title, s.hint, ...s.acts.map((a) => a.label)].join('|');
    if (sig === emptySig) return;
    emptySig = sig; emptyAt = 0;
    const say = emptyState(s);
    emptyBtns = say.btns;
    empty.replaceChildren(say.el);
  }
  const isEmpty = () => !empty.hidden;
  function paintEmpty() { root.classList.toggle('no-games', isEmpty()); emptyBtns.forEach((b, i) => b.classList.toggle('is-focus', i === emptyAt)); }

  let heroId = null;   // the hero's focus while the rows are open
  const rows = createHomeRows({
    onActivate: (e) => play(e.id),
    onMenu: (g, o) => openMenu(o.anchor || null, gameMenuItems(g, { page: () => openPage(g.id) }), o.at ? { at: o.at } : {}),
    onFocus: (e) => { set({ focusId: e.id, lastGameId: e.id }); },
    onExit: () => showHero(),
  });
  const wp = h('button', { class: 'home-wp', type: 'button', onclick: openWhatPlay }, t('wp.title'));
  root.append(h('h1', { class: 'sr-only' }, t('home.games')), wp);
  const heroEls = [wp, row.el, titleline, libLine, block.el, card.el, peek, more, empty];
  root.append(row.el, titleline, libLine, block.el, card.el, peek, more, empty, rows.el);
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

  function showHero(jump) {
    if (jump === 'recent') { const id = newestId(); if (id) set({ focusId: id, lastGameId: id }); }
    if (!state.homeRows) return;
    const back = entries.some((e) => e.id === heroId) ? { focusId: heroId, ...(heroId !== SPECIAL_LIB ? { lastGameId: heroId } : {}) } : {};
    set({ homeRows: false, ...back });
  }
  /** The list of rows, on row `id` when there is one. */
  function openRows(id) {
    const was = entries[idx()].id;   // before the list takes the focus
    if (state.homeMove || !rows.enter(id)) return false;
    heroId = was;
    set({ homeRows: true });
    return true;
  }
  /** Down from the hero: the focused game's info (PS5-style); from the library tile the list of rows, or the Library when no row is on. */
  function down() {
    const e = entries[idx()];
    if (e && e.game && !e.game.addon) set({ pageId: e.id, pageFrom: 'home', pageInfo: true, screen: 'page' });
    else if (e && e.id === SPECIAL_LIB && !openRows()) set({ screen: 'library' });
    return true;
  }
  /** The game that came last, which Home focuses after a scan finds new games. */
  function newestId() {
    const here = entries.filter((e) => e.game).map((e) => e.game), all = state.games.filter((g) => g.installed && shown(g));   // pinned games may fill the row alone
    let best = null;
    for (const g of all.length ? all : here) if (!best || cameAt(g) > cameAt(best)) best = g;
    return best && cameAt(best) ? best.id : null;
  }
  function paintMode() {
    const on = state.homeRows;
    root.classList.toggle('rows', on);
    for (const e of heroEls) e.inert = on;
    rows.el.inert = !on;
    if (!on) setTimeout(() => { if (!state.homeRows) rows.clear(); }, 500);   // after the fade
  }

  let lastShown = null;
  function fillInfo() {
    const e = entries[idx()];
    const g = e && e.game;
    const animate = (g && g.id) !== lastShown;
    lastShown = g ? g.id : (e && e.id);
    block.el.classList.toggle('off', !g);
    block.el.setAttribute('aria-hidden', String(!g));   // faded out, not gone
    libLine.hidden = !!g || !(e && e.id === SPECIAL_LIB);
    card.el.classList.toggle('off', !g);
    peek.classList.toggle('off', !!(g && g.addon) || (!g && !(e && e.id === SPECIAL_LIB)));
    root.classList.toggle('moving', !!state.homeMove);
    pinMark.hidden = !(g && isPinned(g.id));
    if (state.homeMove) { libLine.hidden = false; libLine.textContent = t('home.moving'); }
    badge.hidden = !(g && g.status);
    if (g && g.status) badge.textContent = t('st.' + g.status);
    if (g) {
      block.update(g, { animate }); card.update(g, { animate });
      ttext.textContent = g.title;
    } else if (e && e.id === SPECIAL_LIB) {
      ttext.textContent = t('home.libraryTitle');
      const n = libraryCount(), m = homeLeft(entries.length - 1);
      libLine.textContent = m ? t('home.libMore', { m }) : t('home.libLine', { n, w: plural('u.game', n) });
    }
    paintName();
    if (animate) enter([titleline], 0);
    empty.hidden = !(state.games.length === 0 && !state.loading);
    if (isEmpty()) drawEmpty();
    wp.hidden = !state.games.length;
    paintEmpty();
  }

  /** Of the row as it was, the game closest to the one that is gone, the later one first. */
  function beside(was, id) {
    const at = was.findIndex((e) => e.id === id), has = new Map(entries.filter((e) => e.game).map((e) => [e.id, e]));
    if (at < 0) return null;
    for (let d = 1; d < was.length; d++) for (const e of [was[at + d], was[at - d]]) if (e && has.has(e.id)) return has.get(e.id);
    return null;
  }

  function rebuild() {
    const was = entries;
    buildEntries();
    // keep focus when still present, else on the tile beside it (it was unpinned, hidden or removed), the first game or the library tile when empty;
    // on first run the library was empty when focus was placed: move to the first game once there is one
    const stale = state.focusId === SPECIAL_LIB && !state.lastGameId && entries.some((e) => e.game);
    const mine = state.homeRows ? heroId : state.focusId;
    if (stale || !entries.some((e) => e.id === mine)) {
      const e = beside(was, stale ? null : mine) || (entries[0].game ? entries[0] : entries[entries.length - 1]);
      if (state.homeRows) heroId = e.id; else set({ focusId: e.id, ...(e.game ? { lastGameId: e.id } : {}) });
    }
    row.setEntries(entries, idx(), { keep: true });
    fillInfo();
  }

  function refreshRows() {
    const n = state.homeRows ? rows.refresh() : homeRows().length;
    if (!n && state.homeRows) showHero();
    more.hidden = !n;
    set({ homeRowsReady: n > 0 });
  }
  let pinSig = '';
  const pinsNow = () => (state.settings.homePins || []).join('|');

  // Off screen Home is not drawn: a change of the library or of what runs only marks it stale, and it is drawn on the way in. Whoever moves its
  // focus from elsewhere needs the tiles of now.
  let stale = false, staleRows = false, staleInfo = false;
  function catchUp() {
    if (staleRows) { staleRows = false; refreshRows(); }
    if (stale) { stale = staleInfo = false; rebuild(); } else if (staleInfo) { staleInfo = false; if (!state.homeRows) fillInfo(); }
  }
  subscribe((keys) => {
    const order = keys.has('libVer') || keys.has('startedAt') || keys.has('homeMove') || (keys.has('settings') && pinsNow() !== pinSig);
    if (order) { pinSig = pinsNow(); stale = true; }
    // somebody asked for a game that has no tile here ("What to play?", a shortcut, back from a game). A step along the row does not ask: sorting 3000 games takes 10 ms
    if (keys.has('focusId') && !state.homeRows && (stale || !entries.some((e) => e.id === state.focusId))) { const p = callHome(state.focusId); if (p) { set(p); stale = true; } }
    if (keys.has('homeJump') && state.homeJump || keys.has('focusId')) catchUp();
    if (keys.has('homeJump') && state.homeJump) {
      const j = state.homeJump;
      set({ homeJump: null });
      if (j.startsWith('rows:')) openRows(j.slice(5)); else if (state.screen === 'home') showHero(j);
      if (state.pageOver && state.pageOver.on === 'home') state.pageOver.focus = state.focusId;
    } else if (keys.has('focusId') && state.pageOver && 'focus' in state.pageOver && state.pageOver.focus !== state.focusId) state.pageOver = null;   // moved on: Back is Home's own again
    if (state.homeMove && ((keys.has('screen') && state.screen !== 'home') || (keys.has('overlay') && state.overlay))) endPinMove();
    if (keys.has('homeRows')) paintMode();
    if (keys.has('libVer') || keys.has('settings') || keys.has('addonSections') || keys.has('homeRows')) staleRows = true;
    if (keys.has('settings') || keys.has('running') || keys.has('downloads') || keys.has('launcherSetup') || (keys.has('accounts') && isEmpty())) staleInfo = true;
    // the rows are open or closed by whoever stands on Home: their state is never left behind
    if (state.screen === 'home' || keys.has('homeRows')) catchUp();
    if (state.homeRows || order) return;
    if (keys.has('focusId') || keys.has('homeRows')) {
      row.layout(idx());
      fillInfo();
    }
  });
  paintMode();
  pinSig = pinsNow();
  rebuild();
  refreshRows();

  return {
    command(cmd) {
      if (state.homeRows) return cmd === 'filters' ? (showHero(), true) : rows.command(cmd);
      if (isEmpty()) {   // the message and its buttons are all there is
        if (cmd === 'accept') emptyBtns[emptyAt].click();
        else if (cmd === 'left' || cmd === 'right') { emptyAt = Math.max(0, Math.min(emptyBtns.length - 1, emptyAt + (cmd === 'left' ? -1 : 1))); paintEmpty(); }
        return ['accept', 'left', 'right', 'down', 'menu', 'filters', 'pageLeft', 'pageRight', 'first', 'last'].includes(cmd);
      }
      const i = idx();
      if (state.homeMove) {
        const to = { left: i - 1, right: i + 1, pageLeft: i - 5, pageRight: i + 5, first: 0, last: entries.length }[cmd];
        if (to !== undefined) stepPin(to); else if (cmd === 'accept' || cmd === 'back' || cmd === 'menu') endPinMove();
        return true;
      }
      switch (cmd) {
        case 'left': focusIndex(i - 1); return true;
        case 'right': focusIndex(i + 1); return true;
        case 'pageLeft': focusIndex(i - 5); return true;
        case 'pageRight': focusIndex(i + 5); return true;
        case 'first': focusIndex(0); return true;
        case 'last': focusIndex(entries.length - 1); return true;
        case 'accept': activate(i); return true;
        case 'down': return down();
        case 'filters': if (state.games.length) openWhatPlay(); return true;
        case 'menu': { const g = entries[i] && entries[i].game; if (g) openMenu(block.more, menuOf(g)); else openMenu(libLine, libMenu()); return true; }
        default: return false;
      }
    },
    wheel(dir, e) { if (state.homeRows) rows.wheel(dir, e); else if (state.homeMove) stepPin(idx() + dir); else focusIndex(idx() + dir); },
    openPage,
    focusedGame: () => (state.homeRows ? rows.focusedGame() : focusedGame()),
  };
}
