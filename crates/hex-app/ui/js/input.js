// Keyboard, mouse wheel and gamepad -> abstract commands (left right up down accept back menu ...).
import { api } from './ipc.js';
import { state, set } from './state.js';
import { isMenuOpen, menuCommand, closeMenu } from './parts/menu.js';
import { isSheetOpen, sheetCommand } from './parts/filtersheet.js';
import { isAskOpen, askCommand } from './parts/ask.js';
import { toggleFullscreen } from './parts/topbar.js';

const ZONES = { home: ['#topbar'], library: ['#topbar', '#lib-head'], store: ['#topbar', '#store-hero', '#store-tabs'], storepage: [], page: [] };
const FOCUSABLE = 'button:not([disabled])';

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
  const leaveZone = () => { const ae = document.activeElement; if (ae && ae !== document.body) ae.blur(); };

  /** Next enterable zone in direction `step` (an empty zone, like a missing hero, is skipped). */
  function enterFrom(zi, step) {
    for (let i = zi + step; i >= 0 && i < zones().length; i += step) if (enterZone(i)) return true;
    return false;
  }

  function cycleTab(d) {
    if (state.screen === 'library') return v.library.cycleSegment(d), true;
    if (state.screen === 'store') {
      if (zoneIndex() === 0) set({ screen: 'home' });   // focus on the top bar: LB/RB switch Games <-> Store
      else v.store.cycleSub(d);                          // focus below it: the Store sub-tabs
      return true;
    }
    if (state.screen === 'home') { set({ screen: 'store' }); return true; }
    return false;
  }

  function dispatch(cmd) {
    if (isAskOpen()) return askCommand(cmd);             // the one-line text dialog
    if (isSheetOpen()) return sheetCommand(cmd);        // the catalogue filters sheet sits above everything
    if (isMenuOpen()) return menuCommand(cmd);
    if (cmd === 'filters' && !state.overlay) { const view = v[state.screen]; return !!(view && view.command('filters')); }
    if (state.overlay === 'wizard') return v.wizard.command(cmd);
    if (state.overlay === 'settings') return v.settings.command(cmd);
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
    return false;
  }

  const KEYS = {
    ArrowLeft: 'left', ArrowRight: 'right', ArrowUp: 'up', ArrowDown: 'down', Home: 'first', End: 'last',
    PageUp: 'pageLeft', PageDown: 'pageRight', Enter: 'accept', Escape: 'back', ContextMenu: 'menu', F2: 'filters',
  };

  window.addEventListener('keydown', (e) => {
    if (e.defaultPrevented) return;
    if (e.key === 'F11') { e.preventDefault(); toggleFullscreen(); return; }
    const inInput = e.target.tagName === 'INPUT';
    if (inInput) return;                                     // the search box handles its own keys
    if ((e.ctrlKey || e.metaKey) && (e.key.toLowerCase() === 'f' || e.key === 'k')) { e.preventDefault(); dispatch('search'); return; }
    if (e.ctrlKey && e.key === ',') { e.preventDefault(); dispatch('settings'); return; }
    if (e.ctrlKey && (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) { e.preventDefault(); dispatch(e.key === 'ArrowLeft' ? 'prevTab' : 'nextTab'); return; }
    if (e.altKey || e.ctrlKey || e.metaKey) return;
    if (e.shiftKey && e.key === 'F10') { e.preventDefault(); dispatch('menu'); return; }
    if (e.key === 'Tab') { root.classList.add('kbd'); return; }
    if (e.key === ' ' && (state.overlay === 'wizard' || state.overlay === 'settings')) { root.classList.add('kbd'); e.preventDefault(); dispatch('accept'); return; }
    const cmd = KEYS[e.key];
    if (cmd) {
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

  const unkbd = () => root.classList.remove('kbd');
  window.addEventListener('pointerdown', unkbd, true);
  window.addEventListener('pointermove', (() => { let x = 0, y = 0; return (e) => { if (Math.abs(e.clientX - x) + Math.abs(e.clientY - y) > 6) unkbd(); x = e.clientX; y = e.clientY; }; })(), { passive: true });
  // after a mouse click the arrows should drive the content again, not the clicked button
  window.addEventListener('click', (e) => {
    const b = e.target.closest?.('button');
    if (b && e.detail > 0) setTimeout(() => b.blur(), 0);
  }, true);

  // wheel: Home row (upper part) moves focus by one tile; lower part of Home: down opens the game page; the page: down opens the details, up goes back
  let wheelAcc = 0, wheelAt = 0;
  window.addEventListener('wheel', (e) => {
    if (isMenuOpen() || isSheetOpen() || isAskOpen()) { return; }
    if (state.overlay) return;
    const now = performance.now();
    if (now - wheelAt > 250) wheelAcc = 0;
    wheelAt = now;
    wheelAcc += Math.abs(e.deltaY) >= Math.abs(e.deltaX) ? e.deltaY : e.deltaX;
    if (Math.abs(wheelAcc) < 40) return;
    const dir = wheelAcc > 0 ? 1 : -1;
    wheelAcc = 0;
    if (state.screen === 'home') {
      const rowBand = e.clientY < 470 * Math.min(innerWidth / 2560, innerHeight / 1440);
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
  }, { passive: true });
  window.addEventListener('blur', closeMenu);

  mountGamepad(dispatch, root);
}

// ---- Gamepad API (standard mapping): A accept, B back, X menu, Y search, LB/RB tabs, Options settings
function mountGamepad(dispatch, root) {
  let raf = 0;
  const held = {};
  const MAP = { 14: 'left', 15: 'right', 12: 'up', 13: 'down', 0: 'accept', 1: 'back', 2: 'menu', 3: 'search', 8: 'filters', 4: 'prevTab', 5: 'nextTab', 9: 'settings' };

  function poll(t) {
    const pads = (navigator.getGamepads && navigator.getGamepads()) || [];
    const pressed = new Set();
    for (const p of pads) {
      if (!p || !p.connected) continue;
      p.buttons.forEach((b, i) => { if (b.pressed && MAP[i]) pressed.add(MAP[i]); });
      const [ax, ay] = p.axes;
      if (ax < -0.55) pressed.add('left'); else if (ax > 0.55) pressed.add('right');
      if (ay < -0.55) pressed.add('up'); else if (ay > 0.55) pressed.add('down');
    }
    for (const k of Object.keys(held)) if (!pressed.has(k)) delete held[k];
    for (const k of pressed) {
      if (held[k] === undefined) { held[k] = t + 380; fire(k); }
      else if (t >= held[k] && ['left', 'right', 'up', 'down'].includes(k)) { held[k] = t + 95; fire(k); }
    }
    raf = requestAnimationFrame(poll);
  }
  function fire(cmd) { root.classList.add('kbd'); dispatch(cmd); }
  const start = () => { if (!raf) raf = requestAnimationFrame(poll); };
  window.addEventListener('gamepadconnected', start);
  window.addEventListener('gamepaddisconnected', () => {
    if (![...(navigator.getGamepads?.() || [])].some((p) => p && p.connected)) { cancelAnimationFrame(raf); raf = 0; }
  });
  if ([...(navigator.getGamepads?.() || [])].some((p) => p && p.connected)) start();
}
