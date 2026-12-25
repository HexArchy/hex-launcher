// Keyboard, mouse wheel and gamepad turned into abstract commands (left, right, up, down, accept, back, menu, ...).
import { api, onBackendEvent } from './ipc.js';
import { unitPx } from './scale.js';
import { onBattery } from './power.js';
import { state, set, subscribe, settingsFrom, placeNow, knowsPlace, leavePage, backToOverlay, inTray, feature, isChild } from './state.js';
import { isJoinCard, isJoinFocused, focusJoinCard, joinCardCommand, stepAside } from './parts/joincard.js';
import { isMenuOpen, menuCommand, blurMenu, openMenu, closeMenu } from './parts/menu.js';
import { isSheetOpen, sheetCommand } from './parts/filtersheet.js';
import { isAskOpen, askCommand } from './parts/ask.js';
import { isPinOpen, pinCommand } from './parts/pinpad.js';
import { isPromptOpen, promptCommand, promptScroll } from './parts/prompt.js';
import { isUpdateOpen, updateCommand, updateScroll } from './parts/update.js';
import { isOskOpen, oskCommand, oskRelease } from './parts/osk.js';
import { isStageOpen, stageCommand, endReturn } from './parts/stage.js';
import { isCouchOpen, couchCommand, toggleCouch } from './parts/couch.js';
import { t, IS_MAC } from './i18n.js';
import { wheelSteps } from './wheel.js';
import { toggleFullscreen } from './parts/topbar.js';
import { padCommand, heard } from './haptics.js';
import { snapshot, changedSince, edgeScroll, cachedScrollers, MARK } from './nav.js';
import { isInHead, enterHead, headCommand } from './backarrow.js';
import { mountTouch } from './touch.js';
import { followSoon, offMark, strayFocus, tabInside, page as layerNow } from './parts/a11y.js';
import { padKindOf, confirmsRight, createPads, pacer, repeatGap, BIT, FIRST_REPEAT } from './padlogic.js';
import { idleInput } from './parts/idle.js';
import { goToNext, canGoNext } from './undo.js';
import { letterOf } from './keyname.js';

const ZONES = { home: ['#topbar'], library: ['#topbar', '#lib-head'], store: ['#topbar', '#store-tabs'], storepage: [], page: [] };
const FOCUSABLE = 'button:not([disabled])';
/** Steps of their own, which Start does not leave for the menu. */
const NO_MENU = ['settings', 'wizard', 'edges', 'padtest', 'kidgames'];
/** The menu and the screens it leads to: the search opens over them, and Back from it is there again. */
const SEARCHED = ['settings', 'downloads', 'storage', 'trophies', 'stats', 'friends', 'media', 'whatplay'];
/** Something lies over the screen or the overlay and has the keys. */
const layerOpen = () => isCouchOpen() || isMenuOpen() || isSheetOpen() || isAskOpen() || isPinOpen() || isOskOpen() || isPromptOpen() || isUpdateOpen() || isStageOpen();

// ---- input mode (mouse | kbd | pad): only deliberate input switches it, not stick noise or a mouse sitting under changing content.
const COOLDOWN = 350;        // ms: no second automatic switch right after one (no flapping between two devices)
const MOUSE_PX = 10;         // pointer travel within MOUSE_WINDOW ms that counts as "the mouse moved"
const MOUSE_WINDOW = 250;
const PAD_ENGAGED = 700;     // ms after pad input during which mouse movement cannot take the mode away
let lastSwitch = -1e9, lastPadAt = -1e9;
/** deliberate = a key press, button press or click: always wins. Movement-like input is subject to the cooldown. */
function setMode(m, deliberate) {
  if (state.input === m) return true;
  const now = performance.now();
  if (!deliberate && now - lastSwitch < COOLDOWN) return false;
  lastSwitch = now;
  set({ input: m });
  return true;
}

let remote = () => false;
/** A step from the phone (js/phone.js): the same as a key or a button. */
export const remoteCommand = (cmd) => remote(cmd);

/** In full screen a pad has no pointer: it goes with the first press and is back with the mouse, a touch, or when the window loses the focus
 *  (in a store's window the pad steers it). In a window it stays, somebody may look for it there. */
export function mountPadCursor(root) {
  let away = false;
  const apply = () => root.classList.toggle('padcursor', !away && state.input === 'pad' && !!state.fullscreen);
  subscribe((keys) => { if (keys.has('input') || keys.has('fullscreen')) apply(); });
  window.addEventListener('blur', () => { away = true; apply(); });
  window.addEventListener('focus', () => { away = false; apply(); });
  apply();
}

export function mountInput(v) {   // v: the mounted views by name
  const root = document.documentElement;
  mountPadCursor(root);
  knowsPlace(() => {
    const o = state.overlay, at = o && (o === 'settings' || !NO_MENU.includes(o)) && v[o].here(), row = document.querySelector(`#${o} .st-row.on`);
    return at ? { overlay: o, at: { ...at, keep: true, line: row && row.dataset.key } } : null;   // false: a picture is open, something is being moved
  });

  const zones = () => ZONES[state.screen] || [];
  /** Empty while the view it belongs to is still on its way (lazy.js). */
  const items = (sel) => [...(document.querySelector(sel)?.querySelectorAll(FOCUSABLE) || [])].filter((e) => !e.closest('[inert]') && !e.closest('[hidden]'));
  const zoneIndex = () => {
    const ae = document.activeElement;
    if (!ae || ae === document.body) return -1;
    return zones().findIndex((z) => ae.closest(z));
  };
  function enterZone(zi) {
    const list = items(zones()[zi]);
    if (!list.length) return false;
    (list.find((e) => e.classList.contains('active')) || list[0]).focus();
    root.classList.add('kbd');
    return true;
  }
  // while a top zone holds the DOM focus, the content ring is off (one ring at a time)
  const syncZone = () => { const zone = isInHead() || zoneIndex() >= 0; root.classList.toggle('in-zone', zone); root.classList.toggle('off-mark', !zone && !!offMark()); };   // off-mark: Tab has gone on from the marked thing
  document.addEventListener('focusin', syncZone);
  document.addEventListener('focusout', () => setTimeout(syncZone, 0));
  const leaveZone = () => { const ae = document.activeElement; if (ae && ae !== document.body) ae.blur(); };

  /** Next enterable zone in direction `step`; an empty zone is skipped. */
  function enterFrom(zi, step) {
    for (let i = zi + step; i >= 0 && i < zones().length; i += step) { if (enterZone(i)) return true; }
    return false;
  }

  /** LB / RB (Ctrl+Left / Right): the sections of this screen (js/sections.js). Those of Home are the top tabs; Back leads from the Store to Home. */
  function cycleTab(d) {
    if (state.screen === 'home') {
      if (d < 0 || state.homeMove || isChild()) return false;
      set({ screen: 'store' });
      return true;
    }
    if (!['library', 'store'].includes(state.screen) || !v[state.screen].cycle(d)) return false;
    leaveZone();   // the focus goes into the section
    return true;
  }

  let leaving = false;   // the menu below is open
  /** B / Esc on Home: a small menu instead of quitting by accident, hanging under the right end of the top bar. With a controller it is mostly
   *  one Back too many on the way home, and the next press must not send Hex away: it starts on Cancel, and Start leads on to the menu. */
  function exitDialog() {
    const onclose = () => { leaving = false; }, index = state.input === 'pad' ? 0 : 1;
    const bar = document.getElementById('topbar');
    const last = bar && [...bar.querySelectorAll('button, .clock, time, span')].filter((e) => e.offsetParent && e.getBoundingClientRect().width).pop();
    const r = last ? last.getBoundingClientRect() : null;
    const at = r ? { x: r.right, y: r.bottom + 14 * unitPx(), right: true } : { x: innerWidth - 40 * unitPx(), y: 120 * unitPx(), right: true };
    if (state.launchBig) {   // no window to fall back to: Back offers to leave the mode
      openMenu(null, [
        { label: t('ask.cancel'), run: () => {} },
        { label: t('exit.leaveMode'), run: () => api.quitApp().catch(() => {}) },
      ], { at, title: t('exit.title'), index, onclose });
      leaving = true;
      return;
    }
    openMenu(null, [
      { label: t('ask.cancel'), run: () => {} },
      { label: t('exit.minimize'), run: () => api.windowMinimize().catch(() => {}) },
      { label: inTray() ? t('exit.toTray') : t('exit.close'), run: () => api.windowClose().catch(() => {}) },
      ...(inTray() ? [{ label: t('exit.quit'), run: () => api.quitApp().catch(() => {}) }] : []),
    ], { at, title: t('exit.title'), index, onclose });
    leaving = true;
  }

  /** One command from the keyboard / gamepad. An arrow that moved nothing scrolls the content instead. */
  const ARROWS = new Set(['up', 'down', 'left', 'right']);
  function dispatch(cmd, repeat) {
    state.held = !!repeat;
    const handled = run(cmd, repeat);
    followSoon();   // the browser's focus goes where the ring went
    stepAside();
    return handled;
  }
  /** A key or a side button of the mouse: heard when the interface sounds are on (the pad comes through padCommand anyway). */
  const press = (cmd, repeat) => (heard() ? padCommand(cmd, (c) => dispatch(c, repeat)) : dispatch(cmd, repeat));
  function run(cmd, repeat) {
    if (state.opening) { state.opening(); return true; }   // the opening before the first screen: any button ends it
    if (!repeat && endReturn(cmd)) return true;
    if (isCouchOpen()) return couchCommand(cmd, repeat);
    if (cmd === 'system') return repeat || toggleCouch();
    if (!ARROWS.has(cmd) || isOskOpen() || isAskOpen() || isSheetOpen() || isMenuOpen() || isPinOpen() || isPromptOpen() || isUpdateOpen()) return dispatchInner(cmd, repeat);
    const layer = layerNow();
    const before = snapshot(layer), screen = state.screen, overlay = state.overlay, tile = state.focusId;
    const handled = dispatchInner(cmd, repeat);
    if (!layer || screen !== state.screen || overlay !== state.overlay || tile !== state.focusId || isMenuOpen() || isSheetOpen() || isAskOpen()) return handled;
    if (isInHead() || changedSince(before, layer)) return handled;   // on the arrow at the top nothing scrolls away under it
    if (edgeScroll(layer, cmd)) return true;
    if (cmd !== 'left' || repeat) return handled;
    if (overlay === 'friends') return v.friends.command('back');   // a panel at the right edge, without an arrow: Left is out of it
    if (enterHead(layer)) syncZone();
    return handled;
  }

  // no key was pressed here, so the mode stays; only the focus must be seen
  remote = (cmd) => { if (state.input === 'mouse') setMode('kbd', true); root.classList.add('kbd'); return dispatch(cmd); };

  /** Cmd+, of a Mac: the settings themselves, where Start opens the menu beside them. A page of the settings stays. */
  function toSettings() {
    if (state.overlay === 'settings') return v.settings.command('nextTab');
    if (NO_MENU.includes(state.overlay)) return true;
    const at = state.overlay && v[state.overlay].here();
    if (at) settingsFrom('root', null, { ...at, keep: true }); else if (!state.overlay) set({ overlay: 'settings', settingsPage: 'root' });
    return true;
  }

  function dispatchInner(cmd, repeat) {
    if (isStageOpen()) return stageCommand(cmd);
    if (isUpdateOpen()) return updateCommand(cmd);
    if (isOskOpen()) return oskCommand(cmd);
    if (isAskOpen()) return askCommand(cmd);
    if (leaving && cmd === 'settings') { closeMenu(); return set({ overlay: 'settings' }), true; }
    if (isMenuOpen()) return menuCommand(cmd);   // before the sheet: a long choice of the sheet is a menu
    if (isSheetOpen()) return sheetCommand(cmd);
    if (isPinOpen()) return pinCommand(cmd);
    if (isJoinFocused()) return joinCardCommand(cmd);
    if (cmd === 'undo' && !state.undo && isJoinCard()) return focusJoinCard();
    if (isPromptOpen()) return promptCommand(cmd);
    if (isInHead()) { const done = headCommand(cmd, layerNow()); syncZone(); if (done) return true; }
    if (cmd === 'filters' && canGoNext()) return goToNext();
    if (cmd === 'filters' && !state.overlay) { const view = v[state.screen]; return !!(view && view.command('filters')); }
    if (cmd === 'settings' && state.overlay && !NO_MENU.includes(state.overlay)) {   // the menu, and Back from it is here again
      const here = placeNow();
      if (here) { settingsFrom('menu', null, here.at); return true; }
    }
    if (cmd === 'search' && SEARCHED.includes(state.overlay)) {
      const here = placeNow();
      if (here) { set({ overlay: 'search', searchFrom: here }); return true; }
    }
    if (cmd === 'prefs') return toSettings();
    if (state.overlay === 'wizard') return v.wizard.command(cmd);
    if (state.overlay === 'settings') return v.settings.command(cmd);
    if (state.overlay === 'stats') return v.stats.command(cmd);
    if (state.overlay === 'trophies') return v.trophies.command(cmd);
    if (state.overlay === 'downloads') return v.downloads.command(cmd);
    if (state.overlay === 'media') return v.media.command(cmd);
    if (state.overlay === 'gametro') return v.gametro.command(cmd);
    if (state.overlay === 'patchnotes') return v.patchnotes.command(cmd);
    if (state.overlay === 'friends') return v.friends.command(cmd);
    if (state.overlay === 'manage') return v.manage.command(cmd);
    if (state.overlay === 'artpick') return v.artpick.command(cmd);
    if (state.overlay === 'artedit') return v.artedit.command(cmd);
    if (state.overlay === 'copies') return v.copies.command(cmd);
    if (state.overlay === 'whatplay') return v.whatplay.command(cmd);
    if (state.overlay === 'arrange') return v.arrange.command(cmd);
    if (state.overlay === 'padtest') return v.padtest.command(cmd);
    if (state.overlay === 'edges') return v.edges.command(cmd);
    if (state.overlay === 'storage') return v.storage.command(cmd);
    if (state.overlay === 'saves') return v.saves.command(cmd);
    if (state.overlay === 'kidgames') return v.kidgames.command(cmd);
    if (state.overlay === 'mods') return v.mods.command(cmd);
    if (state.overlay === 'gamescreen') return v.gamescreen.command(cmd);
    if (state.overlay === 'gamehelp') return v.gamehelp.command(cmd);
    if (state.overlay === 'folderscan') return v.folderscan.command(cmd);
    if (state.overlay === 'search') return v.search.command(cmd);
    if (cmd === 'search') return v.search.open(), true;
    if (cmd === 'settings') return set({ overlay: 'settings' }), true;
    if (cmd === 'prevTab') return cycleTab(-1);
    if (cmd === 'nextTab') return cycleTab(1);

    if (cmd === 'undo') return v.library.command('undo');

    const zi = zoneIndex();
    if (zi >= 0) {
      const ae = document.activeElement;
      const list = items(zones()[zi]);
      if (cmd === 'left' || cmd === 'right') {
        const n = list[Math.max(0, Math.min(list.length - 1, list.indexOf(ae) + (cmd === 'left' ? -1 : 1)))];
        n && n.focus();
        return true;
      }
      if (cmd === 'up') { if (!repeat) enterFrom(zi, -1); return true; }
      if (cmd === 'down') { if (!enterFrom(zi, 1)) leaveZone(); return true; }
      if (cmd === 'accept') { ae.click(); if (ae.closest('.tabs')) leaveZone(); return true; }   // Games, Store: into the section, as LB / RB do
      if (cmd === 'back') { leaveZone(); return true; }
      if (cmd === 'menu' && ae.closest('#lib-head')) { if (state.sel) v.library.command('menu'); else document.querySelector('#lib-head .cbtn-more').click(); return true; }   // the library's own actions, not those of the marked game
      return false;
    }
    const view = v[state.screen];
    if (view.command(cmd)) return true;
    if (cmd === 'up' && zones().length) { if (!repeat) enterFrom(zones().length, -1); return true; }   // Up held down ends at the first row, the bars above take a press of their own
    if (cmd === 'back' && state.screen === 'home') { if (!backToOverlay()) exitDialog(); return true; }
    return false;
  }

  const HELD = new Set(['left', 'right', 'up', 'down', 'pageLeft', 'pageRight', 'first', 'last']);
  const KEYS = {
    ArrowLeft: 'left', ArrowRight: 'right', ArrowUp: 'up', ArrowDown: 'down', Home: 'first', End: 'last',
    PageUp: 'pageLeft', PageDown: 'pageRight', Enter: 'accept', Escape: 'back', ContextMenu: 'menu', F2: 'filters',
  };

  // The Mac's own way to the keys a Mac keyboard lacks or keeps for itself.
  const macKey = (e) => {
    if (!IS_MAC || !e.metaKey) return null;
    const mods = (e.shiftKey ? 'S' : '') + (e.altKey ? 'A' : '') + (e.ctrlKey ? 'C' : '');
    return { 'S:m': 'system', 'C:f': 'fullscreen', 'A:f': 'filters', ':,': 'prefs', ':ArrowLeft': 'prevTab', ':ArrowRight': 'nextTab', ':Enter': 'menu', ':f': 'search', ':k': 'search' }[mods + ':' + letterOf(e)] || null;
  };
  // the system menu opens from text fields too, which keep their keys to themselves: capture phase
  window.addEventListener('keydown', (e) => {
    if (macKey(e) !== 'system' && (e.key !== 'F10' || e.shiftKey || e.ctrlKey || e.altKey || e.metaKey)) return;
    e.preventDefault(); setMode('kbd', true); root.classList.add('kbd'); press('system', e.repeat);
  }, true);
  window.addEventListener('keydown', (e) => {
    if (e.defaultPrevented) return;
    setMode('kbd', true);
    const mk = macKey(e);
    if (e.key === 'F11' || mk === 'fullscreen') { e.preventDefault(); if (!e.repeat && feature('windowed')) toggleFullscreen(); return; }
    if (e.key === 'Tab' && isCouchOpen()) { e.preventDefault(); press(e.shiftKey ? 'up' : 'down'); return; }
    if (e.target.tagName === 'INPUT' || e.target.tagName === 'TEXTAREA') return;   // text fields handle their own keys
    if (mk) { e.preventDefault(); root.classList.add('kbd'); if (!e.repeat) press(mk); return; }
    const letter = (e.ctrlKey || e.metaKey) && !e.altKey ? letterOf(e) : '';
    if (letter === 'f' || letter === 'k') { e.preventDefault(); press('search'); return; }
    if (e.ctrlKey && letter === ',') { e.preventDefault(); press('settings'); return; }
    if (e.ctrlKey && (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) { e.preventDefault(); press(e.key === 'ArrowLeft' ? 'prevTab' : 'nextTab'); return; }
    if (letter === 'z' && state.undo) { e.preventDefault(); press('undo'); return; }
    if (letter === 'j' && isJoinCard()) { e.preventDefault(); root.classList.add('kbd'); if (!layerOpen()) focusJoinCard(); return; }
    if (letter === 'a' && state.screen === 'library' && !state.overlay) { e.preventDefault(); press('markAll'); return; }
    if (e.altKey || e.ctrlKey || e.metaKey) return;
    // Space marks a library tile (multi-select); on a header button it stays the button's own key
    if (e.key === ' ' && state.screen === 'library' && !state.overlay && zoneIndex() < 0 && !e.repeat) { e.preventDefault(); root.classList.add('kbd'); press('mark'); return; }
    if (e.shiftKey && e.key === 'F10') { e.preventDefault(); press('menu'); return; }
    if (e.key === 'Tab') {
      root.classList.add('kbd');
      // in a menu or a question Tab is the arrows; in an open layer it goes round inside it
      const row = isAskOpen() || isPinOpen() || isPromptOpen() || isUpdateOpen();
      if (row || isMenuOpen() || isSheetOpen()) { e.preventDefault(); press(e.shiftKey ? (row ? 'left' : 'up') : row ? 'right' : 'down'); } else if (tabInside(e.shiftKey)) e.preventDefault();
      return;
    }
    const at = e.key === ' ' || e.key === 'Enter' ? strayFocus() : null;   // Tab or a reader put the focus somewhere else than the ring: the key is for that
    if (at) { root.classList.add('kbd'); e.preventDefault(); if (!e.repeat) { at.click(); followSoon(); } return; }
    if (e.key === ' ') {   // presses what has the focus, except the big tile of Home: a stray Space must not start a game
      root.classList.add('kbd'); e.preventDefault();
      const tile = state.screen === 'home' && !state.overlay && !state.homeRows && zoneIndex() < 0 && !isCouchOpen() && !isMenuOpen() && !isSheetOpen() && !isAskOpen() && !isPinOpen() && !isPromptOpen() && !isUpdateOpen();
      if (!e.repeat && !tile) press('accept');
      return;
    }
    const cmd = KEYS[e.key];
    if (cmd) {
      // a key held down moves, it never presses twice: a slow hand must not open a game and start it with one Enter
      if (e.repeat && !HELD.has(cmd)) { e.preventDefault(); return; }
      root.classList.add('kbd');
      // press() clicks a focused zone button itself: no second activation from the browser
      if (press(cmd, e.repeat)) e.preventDefault();
      return;
    }
    if (e.key.length === 1 && e.key !== ' ' && !isCouchOpen() && !isMenuOpen() && !isSheetOpen() && !isAskOpen() && !isPinOpen() && !isPromptOpen() && !isUpdateOpen() && !state.overlay) {   // typing anywhere starts a search
      e.preventDefault();
      v.search.open(e.key);
    }
  });

  const unkbd = (deliberate) => { if (setMode('mouse', deliberate)) root.classList.remove('kbd'); };
  window.addEventListener('pointerdown', () => unkbd(true), true);
  window.addEventListener('mouseup', (e) => { if (e.button === 3) { e.preventDefault(); press('back'); } });   // the side button of the mouse
  // Real movement only: net displacement within a short window. Content scrolling under a still cursor produces none.
  let lx = null, ly = 0, ax = 0, ay = 0, anchorAt = 0;   // last point, and the anchor the displacement is measured from
  const mouseMoved = (e) => {
    if (e.pointerType && e.pointerType !== 'mouse' && e.pointerType !== 'pen') return false;
    const now = performance.now();
    const first = lx === null, moved = !first && (e.clientX !== lx || e.clientY !== ly);
    lx = e.clientX; ly = e.clientY;
    if (first) { ax = lx; ay = ly; return false; }
    if (!moved) return false;
    if (now - anchorAt > MOUSE_WINDOW) { ax = lx; ay = ly; }   // a pause starts a new gesture
    anchorAt = now;
    if (Math.hypot(lx - ax, ly - ay) < MOUSE_PX) return false;   // a jittering sensor oscillates around its anchor and never gets there
    if (state.input === 'pad' && now - lastPadAt < PAD_ENGAGED) return false;
    return true;
  };
  window.addEventListener('pointermove', (e) => { if (mouseMoved(e)) unkbd(false); }, { passive: true, capture: true });
  // Hover must not move the focus unless the mouse moved: a tile sliding under a still cursor fires pointerenter too.
  const hoverGate = (e) => {
    if (e.pointerType && e.pointerType !== 'mouse' && e.pointerType !== 'pen') return;
    if (state.input === 'mouse') return;
    if (mouseMoved(e)) { unkbd(false); if (state.input === 'mouse') return; }
    e.stopImmediatePropagation();
  };
  window.addEventListener('pointerenter', hoverGate, true);
  window.addEventListener('pointerover', hoverGate, true);
  // after a click the arrows drive the content again, not the clicked button
  window.addEventListener('click', (e) => {
    const b = e.target.closest?.('button');
    if (b && e.detail > 0) setTimeout(() => b.blur(), 0);
  }, true);

  // Home: the upper part moves the focus a tile, the lower part opens the list of rows. Game page: down opens the details, up goes back.
  function wheelNav(dir, e) {
    if (state.screen === 'home') {
      if (state.homeRows) { v.home.wheel(dir, e); return; }
      const rowBand = !e || e.clientY < 470 * unitPx();
      if (rowBand || Math.abs(e.deltaX) > Math.abs(e.deltaY)) v.home.wheel(dir);
      else if (dir > 0) v.home.command('down');
      else v.home.wheel(-1);
    } else if (state.screen === 'page') {
      v.page.wheel(dir);
    } else if (state.screen === 'storepage') {
      if (dir < 0 && v.storepage.atTop()) leavePage(state.storeFrom || 'store');
      else if (dir > 0 && v.storepage.atBottom()) v.storepage.wheel(1);
      else if (v.storepage.inDetails()) v.storepage.wheel(dir);
    }
  }
  const wheelStep = wheelSteps(IS_MAC);
  window.addEventListener('wheel', (e) => {
    if (!e.ctrlKey && Math.abs(e.deltaX) + Math.abs(e.deltaY) > 0) unkbd(true);
    if (isCouchOpen() || isMenuOpen() || isSheetOpen() || isAskOpen() || isPinOpen() || isOskOpen() || isPromptOpen() || isUpdateOpen()) { return; }
    if (state.overlay) return;
    const dir = wheelStep(e, performance.now());
    if (dir) wheelNav(dir, e);
  }, { passive: true });
  window.addEventListener('blur', blurMenu);

  // A swipe where nothing scrolls by itself does what the wheel or the arrow on the screen does.
  const layered = () => layerOpen() || state.opening || state.overlay;
  mountTouch({
    layer: layerOpen,
    back: () => { if (layered() || state.screen !== 'home' || state.homeRows) dispatch('back'); },
    swipe: (dir) => {
      if (layered()) return false;
      if (state.screen === 'home') { if (state.homeRows) { v.home.wheel(dir); return state.homeRows; } if (dir > 0) v.home.command('down'); }
      else if (state.screen === 'page') { if (dir > 0) v.page.wheel(1); else if (!v.page.leaveInfo()) leavePage(); }
      else if (state.screen === 'storepage') { if (dir > 0) v.storepage.wheel(1); else if (!v.storepage.leaveInfo() && v.storepage.atTop()) leavePage(state.storeFrom || 'store'); }
      return false;
    },
  });

  // Right stick: lists scroll for real (the focus ring stays), game pages step like the wheel.
  let scroller = null, scrollerAt = 0, armed = true;
  const findScroller = () => {
    const now = performance.now();
    if (scroller && now - scrollerAt < 400 && scroller.isConnected) return scroller;
    scrollerAt = now;
    const layer = isSheetOpen() ? document.getElementById('fsheet') : state.overlay ? document.getElementById(state.overlay) : document.querySelector('.screen.active');
    // the scroll area around the focus first, else the tallest
    const all = layer ? cachedScrollers(layer).filter((e) => e.scrollHeight > e.clientHeight + 4) : [];
    const mark = layer ? layer.querySelector(MARK) : null;
    scroller = all.filter((e) => mark && e.contains(mark)).pop() || all.sort((a, b) => b.clientHeight - a.clientHeight)[0] || null;
    return scroller;
  };
  function stick(dy, dt) {
    if (isCouchOpen() || isOskOpen() || isAskOpen() || isPinOpen() || isMenuOpen()) return;
    if (isUpdateOpen()) { updateScroll(dy * 2400 * unitPx() * (dt / 1000)); return; }
    if (isPromptOpen()) { promptScroll(dy * 2400 * unitPx() * (dt / 1000)); return; }
    if (!state.overlay && !isSheetOpen() && (state.screen === 'page' || state.screen === 'storepage')) {
      if (Math.abs(dy) > 0.6 && armed) { armed = false; wheelNav(dy > 0 ? 1 : -1); }
      else if (Math.abs(dy) < 0.3) armed = true;
      return;
    }
    const el = findScroller();
    if (!el) return;
    el.scrollTop += Math.sign(dy) * dy * dy * 2400 * unitPx() * (dt / 1000);
  }

  mountGamepad(dispatch, root, stick);
  onBackendEvent('app-command', (what) => (what === 'fullscreen' ? feature('windowed') && toggleFullscreen() : press('prefs')));   // full screen and "Settings…", chosen in the menu bar of macOS
}


// ---- Gamepad API: A accept, B back, X menu, Y search, LB/RB tabs, LT/RT page, View filters, Start settings, right stick scroll.
// What the buttons and sticks of each pad mean is decided in padlogic.js; here is only when they count.
function mountGamepad(dispatch, root, stick) {
  let raf = 0, timer = 0, last = 0, activeUntil = 0, stickOn = false, stickWoke = false, hidKind = null;
  let heldMask = 0;                       // one bit per standard button; the left stick sets the d-pad bits
  const dueAt = new Array(17).fill(0);    // when a held button fires again
  const downAt = new Array(17).fill(0);
  const IDLE_MS = 25, ACTIVE_MS = 1500;   // idle: a 40 Hz timer; active: every frame while buttons or sticks moved lately
  const BETWEEN_MS = 8;   // active: between frames too. While a page is drawn for the first time they come 100 ms apart, and a short press falls in between
  const REST_MS = 50, REST_AFTER = 30000;   // on battery, and nobody has touched the pad for a while (a handheld's pad is always connected)
  let every = IDLE_MS, readAt = 0;
  const MAP = { 14: 'left', 15: 'right', 12: 'up', 13: 'down', 0: 'accept', 1: 'back', 2: 'menu', 3: 'search', 8: 'filters', 4: 'prevTab', 5: 'nextTab', 6: 'pageLeft', 7: 'pageRight', 9: 'settings', 10: 'undo', 11: 'system' };
  const REPEAT = BIT.up | BIT.down | BIT.left | BIT.right | BIT.page;
  const pads = createPads();
  // no system counts a pad as activity: without this the screen goes dark under the hands
  const padUsed = pacer(30000, () => document.hasFocus(), () => { api.padTouched().catch(() => {}); });
  // The charge is looked at after a press, every ten minutes (parts/padlow.js); sooner after coming back, or when the last look asks for it.
  let lookedAt = -Infinity, lookAt = 0, low = null;
  const lookIn = (ms) => { lookAt = Math.min(lookAt, lookedAt + ms); };
  function lookAtCharge(now) {
    if (now < lookAt) return;
    lookedAt = now; lookAt = now + 600000;
    setTimeout(async () => {
      try { low ||= await import('./parts/padlow.js'); const ms = await low.look(); if (ms) lookIn(ms); } catch { /* no charge is known: nothing to say */ }
    }, 1500);
  }
  window.addEventListener('focus', () => lookIn(120000));
  const cfg = { dead: 15, confirm: 'auto', kind: (p) => padKindOf(p.id, hidKind) };

  // The browser hands over the pad while another window has the focus too: a game, or the store's window the pad steers as a mouse
  // (hex-app/src/padmouse). A press then counts only when the backend says that nothing else is really in front.
  let steered = false, ours = 0, theirs = 0, asking = false;
  let waiting = 0, owed = 0;   // presses seen while asked, and those of them the answer allowed: a short one is over before it comes
  onBackendEvent('pad-mouse', (on) => { steered = !!on; waiting = owed = 0; if (!on) pads.block(); });
  const refocus = () => { ours = theirs = waiting = owed = 0; if (!steered) pads.block(); };
  window.addEventListener('focus', refocus);
  window.addEventListener('blur', () => { ours = theirs = waiting = owed = 0; });
  function mine(t) {
    if (steered) return false;
    if (document.hasFocus() || t < ours) return true;
    if (t >= theirs && !asking) {
      asking = true;
      api.padIsOurs().catch(() => true).then((yes) => { asking = false; const now = performance.now(); if (yes === false) theirs = now + 700; else { ours = now + 1500; owed = waiting; } waiting = 0; });
    }
    return false;
  }

  // Runs 40 times a second for as long as a pad is connected: no allocations, and nothing after the reading while the pad rests.
  // `between` two frames only presses and releases count: a held arrow and the right stick go no faster than what is drawn.
  function poll(t, between) {
    readAt = performance.now();
    cfg.dead = state.settings.padDeadZone; cfg.confirm = state.settings.padConfirm;
    const got = pads.read(navigator.getGamepads ? navigator.getGamepads() : [], cfg);
    const act = got.act, sy = got.sy, mag = Math.abs(sy);
    let mask = got.mask | owed;
    owed = 0;
    if (!mask && !heldMask && !act && !stickOn && mag < 0.1) { if (!between) { last = t; schedule(t); } return; }
    if ((mask || mag > 0.1) && !mine(t)) {
      // asked for this very press: it waits for the answer, and what belongs to another window has to be let go first.
      // One that counted before the question is still the same press after it.
      const keep = asking && !steered ? heldMask & mask : 0;
      if (asking && !steered) waiting |= mask & ~keep; else pads.block();
      if (heldMask & ~keep & 1) oskRelease();
      heldMask = keep; stickOn = false;
      if (!between) { last = t; schedule(t); }
      return;
    }
    const gone = heldMask & ~mask;
    heldMask &= mask;
    if (gone & 1) oskRelease();   // button 0: accept
    for (let i = 0; mask >> i; i++) {
      const bit = 1 << i;
      if (!(mask & bit) || !MAP[i]) continue;
      if (!(heldMask & bit)) { heldMask |= bit; downAt[i] = t; if (act) noteActive(act); dueAt[i] = fire(MAP[i]) ? t + FIRST_REPEAT : Infinity; }
      else if (!between && t >= dueAt[i] && REPEAT & bit) { dueAt[i] = t + repeatGap(t - downAt[i], !!(bit & BIT.page)); fire(MAP[i], true); }
    }
    if (between) { if (mask) activeUntil = t + ACTIVE_MS; return; }
    const dt = Math.min(64, last ? t - last : 16);
    last = t;
    // The right stick takes over only when it is really pushed, then keeps scrolling nearly down to the dead zone, so idle drift never counts.
    if (stickOn ? mag < 0.06 : mag < (state.input === 'pad' ? 0.18 : 0.4)) stickOn = false; else if (!stickOn) { stickOn = true; stickWoke = idleInput(); setMode('pad', true); }
    if (stickOn && stick && state.input === 'pad') { lastPadAt = t; padUsed(t); if (!stickWoke) stick(sy, dt); }
    if (act) noteActive(act);
    if (mask || stickOn) activeUntil = t + ACTIVE_MS;
    schedule(t);
  }
  const parked = () => document.hidden || document.documentElement.classList.contains('quiet');   // nothing shown, or idling: no polling
  const idlePoll = () => poll(performance.now());
  const betweenPoll = () => {
    const now = performance.now();
    if (now >= activeUntil) { cancelAnimationFrame(raf); schedule(now); } else if (now - readAt >= 6) poll(now, true);
  };
  /** One standing interval while idle (not a new timeout per tick), frames and a quick interval between them while active. */
  function schedule(t) {
    raf = 0;
    if (parked()) { stop(); last = 0; return; }
    if (t < activeUntil) {
      if (!timer || every !== BETWEEN_MS) { clearInterval(timer); timer = setInterval(betweenPoll, every = BETWEEN_MS); }
      raf = requestAnimationFrame(poll);
    } else {
      const ms = onBattery() && t - activeUntil > REST_AFTER ? REST_MS : IDLE_MS;
      if (timer && ms === every) return;
      clearInterval(timer);
      timer = setInterval(idlePoll, every = ms);
    }
  }
  /** The hint glyphs follow the pad in use (Gamepad API id, else what the Rust HID scan found). */
  function noteActive(p) {
    if (hidKind === null) { hidKind = ''; api.hapticStatus().then((l) => { hidKind = (l && l.length === 1 && l[0].kind) || ''; }).catch(() => {}); }
    const k = padKindOf(p.id, hidKind), swap = confirmsRight(k, state.settings.padConfirm);
    if (state.padKind !== k || state.padSwap !== swap) set({ padKind: k, padSwap: swap });
  }
  // a throwing command must not end the polling loop: the pad would stay dead until the window is hidden and shown
  // false: the press only woke the interface (parts/idle.js), so holding it on does nothing either
  function fire(cmd, repeat) {
    lastPadAt = performance.now();
    padUsed(lastPadAt);
    if (idleInput()) return false;
    if (state.overlay === 'padtest' && !layerOpen() && !['accept', 'back', 'menu'].includes(cmd)) return true;   // there every other button only lights
    setMode('pad', true); root.classList.add('kbd');
    try { padCommand(cmd, (c) => dispatch(c, repeat)); } catch (e) { console.error(e); }
    lookAtCharge(lastPadAt);
    return true;
  }
  const stop = () => { cancelAnimationFrame(raf); clearInterval(timer); raf = timer = waiting = owed = 0; };
  const connected = () => [...(navigator.getGamepads?.() || [])].some((p) => p && p.connected);
  const start = () => { if (!raf && !timer && !parked()) timer = setInterval(idlePoll, every = IDLE_MS); };
  document.addEventListener('visibilitychange', () => { if (document.hidden) stop(); else if (connected()) start(); });
  new MutationObserver(() => { if (parked()) stop(); else if (connected()) start(); }).observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });
  window.addEventListener('gamepadconnected', () => {
    start();
    lookIn(120000);
    if (low) low.padBack();
    // Rust looks for it now, so the first press is felt; not when it has nothing to do with pads, and not beside a game: the pad is the game's
    const playing = Object.values(state.running || {}).some((r) => r !== 'closing');
    if (!playing && ((state.settings.vibration || 'soft') !== 'off' || (state.settings.lightBar || 'keep') !== 'keep')) api.hapticStatus().catch(() => {});
  });
  window.addEventListener('gamepaddisconnected', () => {
    if (connected()) return;
    stop();
    if (low) low.padGone(connected, performance.now() - lastPadAt);
  });
  if (connected()) start();
}
