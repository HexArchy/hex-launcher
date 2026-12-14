// Keyboard, mouse wheel and gamepad -> abstract commands (left right up down accept back menu ...).
import { api } from './ipc.js';
import { unitPx } from './scale.js';
import { state, set } from './state.js';
import { isMenuOpen, menuCommand, closeMenu, openMenu } from './parts/menu.js';
import { isSheetOpen, sheetCommand } from './parts/filtersheet.js';
import { isAskOpen, askCommand } from './parts/ask.js';
import { isOskOpen, oskCommand, oskRelease } from './parts/osk.js';
import { isStageOpen, stageCommand } from './parts/stage.js';
import { t } from './i18n.js';
import { toggleFullscreen } from './parts/topbar.js';
import { padCommand } from './haptics.js';
import { snapshot, edgeScroll, scrollersIn, MARK } from './nav.js';
import { padKindOf } from './parts/glyphs.js';

const ZONES = { home: ['#topbar'], library: ['#topbar', '#lib-head'], store: ['#topbar', '#store-hero', '#store-tabs'], storepage: [], page: [] };
const FOCUSABLE = 'button:not([disabled])';

// ---- input mode (mouse | kbd | pad): only deliberate input switches it. Analog noise and a mouse that merely sits under changing content do not.
const COOLDOWN = 350;        // ms: a second automatic switch right after one is ignored (no flapping between two devices)
const MOUSE_PX = 10;         // pointer travel (within MOUSE_WINDOW ms) that counts as "the mouse moved"
const MOUSE_WINDOW = 250;
const PAD_ENGAGED = 700;     // ms after pad input during which plain mouse movement cannot take the mode away
let lastSwitch = -1e9, lastPadAt = -1e9;
/** deliberate = a key / button press / click (always wins); otherwise movement-like input, subject to the cooldown. */
function setMode(m, deliberate) {
  if (state.input === m) return true;
  const now = performance.now();
  if (!deliberate && now - lastSwitch < COOLDOWN) return false;
  lastSwitch = now;
  set({ input: m });
  return true;
}

export function mountInput(v) {   // v = { home, page, library, search, settings }
  const root = document.documentElement;

  const zones = () => ZONES[state.screen] || [];
  const items = (sel) => [...document.querySelector(sel).querySelectorAll(FOCUSABLE)].filter((e) => !e.closest('[inert]') && !e.closest('[hidden]'));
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
  // while a top zone (tabs, section pill, hero button) holds the DOM focus, the content ring is switched off (one ring at a time)
  const syncZone = () => root.classList.toggle('in-zone', zoneIndex() >= 0);
  document.addEventListener('focusin', syncZone);
  document.addEventListener('focusout', () => setTimeout(syncZone, 0));
  const leaveZone = () => { const ae = document.activeElement; if (ae && ae !== document.body) ae.blur(); };

  /** Next enterable zone in direction `step` (an empty zone, like a missing hero, is skipped). */
  function enterFrom(zi, step) {
    for (let i = zi + step; i >= 0 && i < zones().length; i += step) { if (enterZone(i)) return true; }
    return false;
  }

  /** LB / RB (Ctrl+Left / Right): the top tabs, Games <-> Store, from any list screen. Sub-tabs and segments are reached with up + left/right. */
  const TOP = ['home', 'store'];
  function cycleTab(d) {
    const cur = state.screen === 'library' ? 'home' : state.screen;
    const i = TOP.indexOf(cur);
    if (i < 0) return false;                             // game pages: Back first
    const next = TOP[(i + d + TOP.length) % TOP.length];
    if (next !== state.screen) set({ screen: next });
    return true;
  }

  /** B / Esc on Home: a small menu instead of quitting by accident. It hangs under the right end of the top bar (where a window's
   *  own minimize / close live), not as a plate in the middle of the background. */
  function exitDialog() {
    const bar = document.getElementById('topbar');
    const last = bar && [...bar.querySelectorAll('button, .clock, time, span')].filter((e) => e.offsetParent && e.getBoundingClientRect().width).pop();
    const r = last ? last.getBoundingClientRect() : null;
    const at = r ? { x: r.right, y: r.bottom + 14 * unitPx(), right: true } : { x: innerWidth - 40 * unitPx(), y: 120 * unitPx(), right: true };
    if (state.launchBig) {   // started by Vibepollo / --big-screen: there is no window to fall back to, Back offers to leave the mode
      openMenu(null, [
        { label: t('exit.leaveMode'), run: () => api.quitApp().catch(() => {}) },
        { label: t('exit.stay'), run: () => {} },
      ], { at, title: t('exit.title') });
      return;
    }
    openMenu(null, [
      { label: t('exit.minimize'), run: () => api.windowMinimize().catch(() => {}) },
      { label: state.settings.tray ? t('exit.toTray') : t('exit.close'), run: () => api.windowClose().catch(() => {}) },
      ...(state.settings.tray ? [{ label: t('exit.quit'), run: () => api.quitApp().catch(() => {}) }] : []),
      { label: t('exit.stay'), run: () => {} },
    ], { at, title: t('exit.title') });
  }

  /** One command from the keyboard / gamepad. An arrow that moved nothing (the screen has no further control that way) scrolls the content instead. */
  const ARROWS = new Set(['up', 'down', 'left', 'right']);
  function dispatch(cmd) {
    if (!ARROWS.has(cmd) || isOskOpen() || isAskOpen() || isSheetOpen() || isMenuOpen()) return dispatchInner(cmd);
    const layer = state.overlay ? document.getElementById(state.overlay) : document.querySelector('.screen.active');
    const before = snapshot(layer), screen = state.screen, overlay = state.overlay;
    const handled = dispatchInner(cmd);
    if (!layer || screen !== state.screen || overlay !== state.overlay || isMenuOpen() || isSheetOpen() || isAskOpen()) return handled;
    if (snapshot(layer) !== before) return handled;
    return edgeScroll(layer, cmd) || handled;
  }

  function dispatchInner(cmd) {
    if (isStageOpen()) return stageCommand(cmd);         // the launch screen covers everything while a game starts
    if (isOskOpen()) return oskCommand(cmd);            // the on-screen keyboard sits above everything
    if (isAskOpen()) return askCommand(cmd);             // the one-line text dialog
    if (isSheetOpen()) return sheetCommand(cmd);        // the catalogue filters sheet sits above everything
    if (isMenuOpen()) return menuCommand(cmd);
    if (cmd === 'filters' && !state.overlay) { const view = v[state.screen]; return !!(view && view.command('filters')); }
    if (state.overlay === 'wizard') return v.wizard.command(cmd);
    if (state.overlay === 'settings') return v.settings.command(cmd);
    if (state.overlay === 'stats') return v.stats.command(cmd);
    if (state.overlay === 'trophies') return v.trophies.command(cmd);
    if (state.overlay === 'gametro') return v.gametro.command(cmd);
    if (state.overlay === 'friends') return v.friends.command(cmd);
    if (state.overlay === 'manage') return v.manage.command(cmd);
    if (state.overlay === 'artpick') return v.artpick.command(cmd);
    if (state.overlay === 'search') return v.search.command(cmd);
    if (cmd === 'search') return v.search.open(), true;
    if (cmd === 'settings') return set({ overlay: 'settings' }), true;
    if (cmd === 'prevTab') return cycleTab(-1);
    if (cmd === 'nextTab') return cycleTab(1);

    const zi = zoneIndex();
    if (zi >= 0) {
      const ae = document.activeElement;
      const list = items(zones()[zi]);
      if (cmd === 'left' || cmd === 'right') {
        const n = list[Math.max(0, Math.min(list.length - 1, list.indexOf(ae) + (cmd === 'left' ? -1 : 1)))];
        n && n.focus();
        return true;
      }
      if (cmd === 'up') { enterFrom(zi, -1); return true; }
      if (cmd === 'down') { if (!enterFrom(zi, 1)) leaveZone(); return true; }
      if (cmd === 'accept') { ae.click(); return true; }
      if (cmd === 'back') { leaveZone(); return true; }
      return false;
    }
    const view = v[state.screen];
    if (view.command(cmd)) return true;
    if (cmd === 'up' && zones().length) { enterFrom(zones().length, -1); return true; }
    if (cmd === 'back' && state.screen === 'home') { exitDialog(); return true; }
    return false;
  }

  const KEYS = {
    ArrowLeft: 'left', ArrowRight: 'right', ArrowUp: 'up', ArrowDown: 'down', Home: 'first', End: 'last',
    PageUp: 'pageLeft', PageDown: 'pageRight', Enter: 'accept', Escape: 'back', ContextMenu: 'menu', F2: 'filters',
  };

  window.addEventListener('keydown', (e) => {
    if (e.defaultPrevented) return;
    setMode('kbd', true);
    if (e.key === 'F11') { e.preventDefault(); toggleFullscreen(); return; }
    const inInput = e.target.tagName === 'INPUT';
    if (inInput) return;                                     // the search box handles its own keys
    if ((e.ctrlKey || e.metaKey) && (e.key.toLowerCase() === 'f' || e.key === 'k')) { e.preventDefault(); dispatch('search'); return; }
    if (e.ctrlKey && e.key === ',') { e.preventDefault(); dispatch('settings'); return; }
    if (e.ctrlKey && (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) { e.preventDefault(); dispatch(e.key === 'ArrowLeft' ? 'prevTab' : 'nextTab'); return; }
    if (e.altKey || e.ctrlKey || e.metaKey) return;
    if (e.shiftKey && e.key === 'F10') { e.preventDefault(); dispatch('menu'); return; }
    if (e.key === 'Tab') { root.classList.add('kbd'); return; }
    if (e.key === ' ' && (state.overlay === 'wizard' || state.overlay === 'settings' || state.overlay === 'friends' || state.overlay === 'manage' || state.overlay === 'artpick')) { root.classList.add('kbd'); e.preventDefault(); dispatch('accept'); return; }
    const cmd = KEYS[e.key];
    if (cmd) {
      if (e.repeat && cmd === 'accept' && isOskOpen()) { e.preventDefault(); return; }
      root.classList.add('kbd');
      // Enter on a focused button inside a zone is handled as a click by dispatch(); avoid double activation
      if (dispatch(cmd)) e.preventDefault();
      return;
    }
    if (e.key.length === 1 && e.key !== ' ' && !isMenuOpen() && !isSheetOpen() && !isAskOpen() && !state.overlay) {   // typing anywhere = search
      e.preventDefault();
      v.search.open(e.key);
    }
  });

  const unkbd = (deliberate) => { if (setMode('mouse', deliberate)) root.classList.remove('kbd'); };
  window.addEventListener('pointerdown', () => unkbd(true), true);
  // real movement only: net displacement within a short window; synthetic moves (content scrolled under a still cursor) have none
  let lx = null, ly = 0, ax = 0, ay = 0, anchorAt = 0;   // last point + the anchor the displacement is measured from
  const mouseMoved = (e) => {
    if (e.pointerType && e.pointerType !== 'mouse' && e.pointerType !== 'pen') return false;
    const now = performance.now();
    const first = lx === null, moved = !first && (e.clientX !== lx || e.clientY !== ly);
    lx = e.clientX; ly = e.clientY;
    if (first) { ax = lx; ay = ly; return false; }
    if (!moved) return false;                                    // same spot (a tile slid under a still cursor): not a movement
    if (now - anchorAt > MOUSE_WINDOW) { ax = lx; ay = ly; }   // a new gesture starts after a pause
    anchorAt = now;
    if (Math.hypot(lx - ax, ly - ay) < MOUSE_PX) return false;   // net displacement: a jittering sensor oscillates around its anchor and never gets there
    if (state.input === 'pad' && now - lastPadAt < PAD_ENGAGED) return false;   // the pad is in use right now
    return true;
  };
  window.addEventListener('pointermove', (e) => { if (mouseMoved(e)) unkbd(false); }, { passive: true, capture: true });
  // hover must never move the focus unless the mouse itself moved: a tile sliding under a still cursor fires pointerenter too
  const hoverGate = (e) => {
    if (e.pointerType && e.pointerType !== 'mouse' && e.pointerType !== 'pen') return;
    if (state.input === 'mouse') return;
    if (mouseMoved(e)) { unkbd(false); if (state.input === 'mouse') return; }
    e.stopImmediatePropagation();
  };
  window.addEventListener('pointerenter', hoverGate, true);
  window.addEventListener('pointerover', hoverGate, true);
  // after a mouse click the arrows should drive the content again, not the clicked button
  window.addEventListener('click', (e) => {
    const b = e.target.closest?.('button');
    if (b && e.detail > 0) setTimeout(() => b.blur(), 0);
  }, true);

  // wheel: Home row (upper part) moves focus by one tile; lower part of Home: down opens the list of rows; the page: down opens the details, up goes back
  function wheelNav(dir, e) {
    if (state.screen === 'home') {
      if (state.homeRows) { v.home.wheel(dir, e); return; }   // the list of rows: up / down between rows, sideways along a row
      const rowBand = !e || e.clientY < 470 * unitPx();
      if (rowBand || Math.abs(e.deltaX) > Math.abs(e.deltaY)) v.home.wheel(dir);
      else if (dir > 0) v.home.command('down');
      else v.home.wheel(-1);
    } else if (state.screen === 'page') {
      v.page.wheel(dir);
    } else if (state.screen === 'storepage') {
      if (dir < 0 && v.storepage.atTop()) set({ screen: state.storeFrom || 'store' });
      else if (dir > 0 && v.storepage.atBottom()) v.storepage.wheel(1);
      else if (v.storepage.inDetails()) v.storepage.wheel(dir);
    }
  }
  let wheelAcc = 0, wheelAt = 0;
  window.addEventListener('wheel', (e) => {
    if (!e.ctrlKey && Math.abs(e.deltaX) + Math.abs(e.deltaY) > 0) unkbd(true);
    if (isMenuOpen() || isSheetOpen() || isAskOpen() || isOskOpen()) { return; }
    if (state.overlay) return;
    const now = performance.now();
    if (now - wheelAt > 250) wheelAcc = 0;
    wheelAt = now;
    wheelAcc += Math.abs(e.deltaY) >= Math.abs(e.deltaX) ? e.deltaY : e.deltaX;
    if (Math.abs(wheelAcc) < 40) return;
    const dir = wheelAcc > 0 ? 1 : -1;
    wheelAcc = 0;
    wheelNav(dir, e);
  }, { passive: true });
  window.addEventListener('blur', closeMenu);

  // right stick = scroll. Lists scroll for real (the focus ring stays where it is); the game pages step like the wheel does.
  let scroller = null, scrollerAt = 0, armed = true;
  const findScroller = () => {
    const now = performance.now();
    if (scroller && now - scrollerAt < 400 && scroller.isConnected) return scroller;
    scrollerAt = now;
    const layer = isSheetOpen() ? document.getElementById('fsheet') : state.overlay ? document.getElementById(state.overlay) : document.querySelector('.screen.active');
    // any vertical scroll area of the layer (no list of class names): the one around the focus first, else the tallest
    const all = layer ? scrollersIn(layer).filter((e) => e.scrollHeight > e.clientHeight + 4) : [];
    const mark = layer ? layer.querySelector(MARK) : null;
    scroller = all.filter((e) => mark && e.contains(mark)).pop() || all.sort((a, b) => b.clientHeight - a.clientHeight)[0] || null;
    return scroller;
  };
  function stick(dy, dt) {
    if (isOskOpen() || isAskOpen() || isMenuOpen()) return;
    if (!state.overlay && !isSheetOpen() && (state.screen === 'page' || state.screen === 'storepage')) {
      if (Math.abs(dy) > 0.6 && armed) { armed = false; wheelNav(dy > 0 ? 1 : -1); }
      else if (Math.abs(dy) < 0.3) armed = true;
      return;
    }
    const el = findScroller();
    if (!el) return;
    const mag = (Math.abs(dy) - 0.2) / 0.8;
    el.scrollTop += Math.sign(dy) * mag * mag * 2400 * unitPx() * (dt / 1000);
  }

  mountGamepad(dispatch, root, stick);
}


// ---- Gamepad API (standard mapping): A accept, B back, X menu, Y search, LB/RB top tabs, LT/RT page, View/Select filters, Start settings, right stick scroll
function mountGamepad(dispatch, root, stick) {
  let raf = 0, timer = 0, last = 0, activeUntil = 0, stickOn = false, hidKind = null;
  const held = {};
  const IDLE_MS = 25, ACTIVE_MS = 1500;   // idle: ~40 Hz timer (first press still lands within one tick); active: every frame while buttons / sticks moved lately
  const MAP = { 14: 'left', 15: 'right', 12: 'up', 13: 'down', 0: 'accept', 1: 'back', 2: 'menu', 3: 'search', 8: 'filters', 4: 'prevTab', 5: 'nextTab', 6: 'pageLeft', 7: 'pageRight', 9: 'settings' };
  const REPEAT = ['left', 'right', 'up', 'down', 'pageLeft', 'pageRight'];

  function poll(t) {
    const pads = (navigator.getGamepads && navigator.getGamepads()) || [];
    const pressed = new Set();
    let sy = 0, act = null;
    for (const p of pads) {
      if (!p || !p.connected) continue;
      let any = false;
      p.buttons.forEach((b, i) => { if (b.pressed) { any = true; if (MAP[i]) pressed.add(MAP[i]); } });
      const [ax, ay, , ry] = p.axes;
      if (ax < -0.55) pressed.add('left'); else if (ax > 0.55) pressed.add('right');
      if (ay < -0.55) pressed.add('up'); else if (ay > 0.55) pressed.add('down');
      if (Math.abs(ry || 0) > Math.abs(sy)) sy = ry;
      if (any || Math.abs(ax) > 0.55 || Math.abs(ay) > 0.55 || Math.abs(ry || 0) > 0.5) act = p;   // the pad the player is actually using
    }
    for (const k of Object.keys(held)) if (!pressed.has(k)) { delete held[k]; if (k === 'accept') oskRelease(); }
    for (const k of pressed) {
      if (held[k] === undefined) { held[k] = t + 380; fire(k); }
      else if (t >= held[k] && REPEAT.includes(k)) { held[k] = t + (k.startsWith('page') ? 160 : 95); fire(k); }
    }
    const dt = Math.min(64, last ? t - last : 16);
    last = t;
    // right stick: it takes over (and may switch the mode) only past 0.5; once on it keeps scrolling down to 0.2, so idle drift never counts
    const mag = Math.abs(sy);
    if (stickOn ? mag < 0.2 : mag < (state.input === 'pad' ? 0.3 : 0.5)) stickOn = false; else if (!stickOn) { stickOn = true; setMode('pad', true); }
    if (stickOn && stick && state.input === 'pad') { lastPadAt = t; stick(sy, dt); }
    if (act) noteActive(act);
    if (pressed.size || stickOn) activeUntil = t + ACTIVE_MS;
    schedule(t);
  }
  const parked = () => document.hidden || document.documentElement.classList.contains('quiet');   // nothing is shown or the launcher is idling: no polling
  function schedule(t) {
    raf = timer = 0;
    if (parked()) { last = 0; return; }
    if (t < activeUntil) raf = requestAnimationFrame(poll);
    else timer = setTimeout(() => poll(performance.now()), IDLE_MS);
  }
  /** The controller family follows the pad in use (Gamepad API id, else what the Rust HID scan found); the hint glyphs update live. */
  function noteActive(p) {
    if (hidKind === null) { hidKind = ''; api.hapticStatus().then((l) => { hidKind = (l && l.length === 1 && l[0].kind) || ''; }).catch(() => {}); }
    const k = padKindOf(p.id, hidKind);
    if (state.padKind !== k) set({ padKind: k });
  }
  // a command that throws must not end the polling loop (the pad would go dead until the window is hidden and shown)
  function fire(cmd) { lastPadAt = performance.now(); setMode('pad', true); root.classList.add('kbd'); try { padCommand(cmd, dispatch); } catch (e) { console.error(e); } }
  const stop = () => { cancelAnimationFrame(raf); clearTimeout(timer); raf = timer = 0; };
  const connected = () => [...(navigator.getGamepads?.() || [])].some((p) => p && p.connected);
  const start = () => { if (!raf && !timer && !parked()) timer = setTimeout(() => poll(performance.now()), 0); };
  document.addEventListener('visibilitychange', () => { if (document.hidden) stop(); else if (connected()) start(); });
  new MutationObserver(() => { if (parked()) stop(); else if (connected()) start(); }).observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });
  window.addEventListener('gamepadconnected', start);
  window.addEventListener('gamepaddisconnected', () => {
    if (!connected()) stop();
  });
  if (connected()) start();
}
