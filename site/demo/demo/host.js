// Runs a demo game inside the launcher page, standing in for the game's own window.
//
// Play: the game loads in a hidden frame under the launcher's launch screen. Once it is ready (and the launch screen has had
// its moment) `stage: game` arrives, the launch screen fades to black and hands over (`stage_handoff`), and the game fades
// up full size with the focus.
// On a touch screen the games that need keys get a stick and buttons drawn over them (`touch` in demo/games.js).
// Quit: hold Esc or View, press Guide on a gamepad, or use the close button. The game fades to black, the frame is removed
// (sound, timers and memory go with it) and `stage: back` plays the launcher's return.
import { h, ico } from '../js/dom.js';
import { lang } from '../js/i18n.js';
import { padKindOf } from '../js/parts/glyphs.js';

const MIN_STAGE = 2100;     // ms: the launch screen's first move (recede, push-in, logo lift, loading light) plays out
const LOAD_LIMIT = 120000;  // ms: a game that is not ready by then failed to start
const HOLD = 650;           // ms: hold Esc / View this long to quit
const FADE_IN = 420, FADE_OUT = 340;
const coarse = () => matchMedia('(pointer: coarse)').matches;
const reduced = () => document.documentElement.classList.contains('reduce-motion');

const TEXT = {
  en: { hold: 'Hold to return to Hex Launcher', close: 'Back to Hex Launcher', failed: 'The game could not start', net: 'The game did not load. Check the connection and press Play again',
    ok: 'OK', fire: 'Fire', open: 'Open', jump: 'Jump', roll: 'Roll', bomb: 'Grenade', flip: 'Switch', move: 'Move', aim: 'Aim and fire' },
  ru: { hold: 'Удерживайте, чтобы вернуться в Hex Launcher', close: 'Назад в Hex Launcher', failed: 'Игра не запустилась', net: 'Игра не загрузилась. Проверьте соединение и нажмите «Играть» ещё раз',
    ok: 'OK', fire: 'Огонь', open: 'Открыть', jump: 'Прыжок', roll: 'Кувырок', bomb: 'Граната', flip: 'Смена', move: 'Движение', aim: 'Прицел и огонь' },
};
const tx = (k) => (TEXT[lang()] || TEXT.en)[k];

// key codes for the synthetic key presses a gamepad sends into games without gamepad support
const CODES = { ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40, Enter: 13, ' ': 32, Escape: 27, Control: 17 };
const CODE_NAMES = { ' ': 'Space', Control: 'ControlLeft' };
const letter = (key) => /^[a-z]$/.test(key);
const codeOf = (key) => CODES[key] || (letter(key) ? key.toUpperCase().charCodeAt(0) : 0);
const codeName = (key) => CODE_NAMES[key] || (letter(key) ? 'Key' + key.toUpperCase() : key);
const DEAD = 0.28;          // of a stick's travel

export function createHost({ find, onRunning, onExit, onFail }) {
  let cur = null;

  function teardown(c) {
    if (!c) return;
    c.dead = true;
    clearTimeout(c.limit); clearTimeout(c.idle); clearTimeout(c.hintT);
    cancelAnimationFrame(c.raf);
    window.__hexDemoPlaying = null;
    if (c.onMsg) window.removeEventListener('message', c.onMsg);
    document.removeEventListener('pointerlockchange', c.onLock);
    try { c.frame.src = 'about:blank'; } catch { /* gone */ }
    c.wrap.remove();
    if (cur === c) cur = null;
  }

  function hold(c, on, via) {
    if (!c.revealed || c.leaving) return;
    if (on) {
      if (c.holding) return;
      c.holding = via;
      c.wrap.classList.add('holding', 'hinted');
      c.ring.getAnimations().forEach((a) => a.cancel());
      const a = c.ring.animate([{ transform: 'scale(0)' }, { transform: 'scale(1)' }], { duration: HOLD, easing: 'linear', fill: 'forwards' });
      a.onfinish = () => { if (c.holding) quit(); };
      showHint(c, via, 2600);
    } else if (c.holding === via) {
      c.holding = null;
      c.wrap.classList.remove('holding');
      c.ring.getAnimations().forEach((a) => a.cancel());
      return true;   // let go before the disc filled: a plain press
    }
    return false;
  }

  // Esc is the game's key too (Freedoom's menu): a short press goes to the game when it is let go, a long one returns
  function escKey(c, e) {
    if (c.synth) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    // a repeat starts the hold too: under pointer lock the browser keeps the first press to release the mouse
    if (e.type === 'keydown') { hold(c, true, 'kbd'); return; }
    if (hold(c, false, 'kbd')) { keyInto(c, 'Escape', 'keydown'); keyInto(c, 'Escape', 'keyup'); }
  }

  function showHint(c, via, ms) {
    c.glyph.replaceChildren(via === 'pad' ? ico('viewkey') : 'Esc');
    c.wrap.classList.add('hinted');
    clearTimeout(c.hintT);
    c.hintT = setTimeout(() => { if (!c.holding) c.wrap.classList.remove('hinted'); }, ms);
  }

  function poke(c) {   // the mouse moved over the game: the close button comes up for a moment
    if (!c.revealed || c.leaving || document.pointerLockElement) return;
    c.wrap.classList.add('pointer');
    clearTimeout(c.idle);
    c.idle = setTimeout(() => c.wrap.classList.remove('pointer'), 2200);
  }

  function keyInto(c, key, type, from) {
    const win = c.frame.contentWindow, doc = win && win.document;
    if (!doc) return;
    const ev = new win.KeyboardEvent(type, { key, code: from ? from.code : codeName(key), shiftKey: !!(from && from.shiftKey), repeat: !!(from && from.repeat), bubbles: true, cancelable: true, view: win });
    const code = from ? from.keyCode : codeOf(key);
    for (const p of ['keyCode', 'which']) Object.defineProperty(ev, p, { get: () => code });
    c.synth = true;
    try { (doc.activeElement || doc.body || doc).dispatchEvent(ev); } finally { c.synth = false; }
  }

  // one button may stand for several keys (Enter in a menu, Up in the game)
  const press = (c, keys, down) => { for (const k of [].concat(keys)) keyInto(c, k, down ? 'keydown' : 'keyup'); };
  /** A stick aims and, away from its centre, fires. */
  function aim(c, x, y) {
    const on = Math.hypot(x, y) > DEAD;
    if (!on && !c.aiming) return;
    c.aiming = on;
    const l = Math.hypot(x, y) || 1;
    try { c.frame.contentWindow.hexAim(on ? x / l : 0, on ? y / l : 0, on); } catch { /* the game is not up yet */ }
  }

  // ---- the controls drawn over a game on a touch screen
  function touchPad(c) {
    const m = c.game.meta.touch;
    if (!m) return null;
    const box = h('div', { class: 'demo-touch' });
    const stick = (name, on) => {
      const knob = h('i'), el = h('div', { class: 'demo-stick ' + name, role: 'img', 'aria-label': tx(name) }, knob);
      let id = null;
      const at = (e) => {
        const r = el.getBoundingClientRect(), R = r.width / 2;
        let x = (e.clientX - r.left - R) / R, y = (e.clientY - r.top - R) / R;
        const l = Math.hypot(x, y); if (l > 1) { x /= l; y /= l; }
        knob.style.transform = `translate(${x * R * 0.6}px, ${y * R * 0.6}px)`;
        on(x, y);
      };
      const end = (e) => { if (e.pointerId !== id) return; id = null; knob.style.transform = ''; on(0, 0); };
      el.addEventListener('pointerdown', (e) => { e.preventDefault(); if (id != null) return; id = e.pointerId; el.setPointerCapture(id); wake(c); at(e); });
      el.addEventListener('pointermove', (e) => { if (e.pointerId === id) at(e); });
      el.addEventListener('pointerup', end); el.addEventListener('pointercancel', end);
      return el;
    };
    if (m.move) {
      const held = new Set();
      box.append(stick('move', (x, y) => {
        const want = new Set();
        if (x < -DEAD) want.add('ArrowLeft'); if (x > DEAD) want.add('ArrowRight'); if (y < -DEAD * 1.5) want.add('ArrowUp'); if (y > DEAD * 1.5) want.add('ArrowDown');
        for (const k of held) if (!want.has(k)) { held.delete(k); press(c, k, false); }
        for (const k of want) if (!held.has(k)) { held.add(k); press(c, k, true); }
      }));
    }
    const right = h('div', { class: 'demo-btns' });
    for (const [name, keys] of m.buttons) {
      const b = h('div', { class: 'demo-btn', role: 'button', 'aria-label': tx(name) }, tx(name));
      const up = () => { if (!b.classList.contains('on')) return; b.classList.remove('on'); press(c, keys, false); };
      b.addEventListener('pointerdown', (e) => { e.preventDefault(); b.setPointerCapture(e.pointerId); wake(c); b.classList.add('on'); press(c, keys, true); });
      b.addEventListener('pointerup', up); b.addEventListener('pointercancel', up);
      right.append(b);
    }
    if (m.buttons.length) box.append(right);
    if (m.aim) box.append(stick('aim', (x, y) => aim(c, x, y)));
    box.addEventListener('contextmenu', (e) => e.preventDefault());
    return box;
  }
  /** Some games drop their keys while the page has no focus. */
  const wake = (c) => { try { if (document.activeElement !== c.frame) c.frame.focus(); } catch { /* gone */ } };

  // Guide or holding View quits; for games without gamepad support the d-pad, stick and buttons become keys
  function padLoop(c) {
    const map = c.game.meta.pad && c.game.meta.pad !== 'native' ? c.game.meta.pad : null;
    const down = new Set();
    // buttons held as the game comes up (the A that pressed Play) are not presses until let go
    const stale = new Set();
    let first = true;
    const tick = () => {
      if (c.dead) return;
      c.raf = requestAnimationFrame(tick);
      const pads = (window.__hexPads ? [...window.__hexPads()] : []).filter(Boolean);
      const now = new Set();
      for (const p of pads) {
        p.buttons.forEach((b, i) => { if (b.pressed) now.add(i); });
        const [x = 0, y = 0] = p.axes;
        if (x < -0.55) now.add(14); if (x > 0.55) now.add(15); if (y < -0.55) now.add(12); if (y > 0.55) now.add(13);
        c.padKind = padKindOf(p.id);
        if (c.game.meta.aim && p.mapping === 'standard') aim(c, p.axes[2] || 0, p.axes[3] || 0);
      }
      if (first) { first = false; now.forEach((i) => stale.add(i)); }
      for (const i of [...stale]) if (!now.has(i)) stale.delete(i);
      stale.forEach((i) => now.delete(i));
      if (now.has(16) && !down.has(16)) { quit(); return; }
      if (now.has(8) && !down.has(8)) hold(c, true, 'pad');
      if (!now.has(8) && down.has(8)) hold(c, false, 'pad');
      if (map) {
        for (const i of now) if (!down.has(i) && map[i]) press(c, map[i], true);
        for (const i of down) if (!now.has(i) && map[i]) press(c, map[i], false);
      }
      down.clear(); now.forEach((i) => down.add(i));
    };
    c.raf = requestAnimationFrame(tick);
  }

  // keys inside the game's page (same origin): Esc held returns to the launcher, a short press reaches the game
  function hookFrame(c) {
    let win;
    try { win = c.frame.contentWindow; void win.document; } catch { return; }
    win.addEventListener('keydown', (e) => { if (e.key === 'Escape') escKey(c, e); }, true);
    win.addEventListener('keyup', (e) => { if (e.key === 'Escape') escKey(c, e); }, true);
    const names = c.game.meta.keys;   // a second name for a key: Ctrl next to W would close the tab
    if (names) for (const type of ['keydown', 'keyup']) win.addEventListener(type, (e) => { const to = !c.synth && !e.ctrlKey && !e.metaKey && names[e.key.toLowerCase()]; if (!to) return; e.preventDefault(); e.stopImmediatePropagation(); if (!e.repeat) keyInto(c, to, type); }, true);
    win.addEventListener('blur', () => hold(c, false, 'kbd'));
    win.addEventListener('pointermove', () => poke(c), { passive: true, capture: true });
    win.addEventListener('pointerdown', () => poke(c), { passive: true, capture: true });
    // links out of the game and its window.open (share buttons) open in a new tab with noopener, so the game stays
    // and the new page cannot reach this one
    win.open = (u) => { try { const to = new URL(String(u), win.location.href); if (/^https?:$/.test(to.protocol)) window.open(to.href, '_blank', 'noopener'); } catch { /* not an address */ } return null; };
    win.addEventListener('click', (e) => {
      const a = e.target && e.target.closest ? e.target.closest('a[href]') : null;
      if (!a) return;
      let to;
      try { to = new URL(a.getAttribute('href'), win.location.href); } catch { return; }
      if (to.origin === win.location.origin || !/^https?:$/.test(to.protocol)) return;
      e.preventDefault();
      window.open(to.href, '_blank', 'noopener');
    }, true);
  }

  function launch(game) {
    if (cur && cur.done) cur.done();   // still fading out: finish it first so its time counts
    else if (cur) { const old = cur; teardown(old); onFail(old.id); }   // still loading: drop it silently
    const t0 = performance.now();
    const m = game.meta;
    const url = new URL(`../../games/${m.url}`, import.meta.url);
    if (m.lang) url.searchParams.set(m.lang, lang() === 'ru' ? 'ru' : 'en');   // the game remembers its last language otherwise
    const frame = h('iframe', { class: 'demo-frame', title: game.title, allow: 'autoplay; fullscreen; gamepad', allowfullscreen: true, tabindex: '0' });
    const ring = document.createElementNS('http://www.w3.org/2000/svg', 'circle');
    for (const [k, v] of Object.entries({ cx: 20, cy: 20, r: 15.9, class: 'demo-ring' })) ring.setAttribute(k, v);
    const ringSvg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    ringSvg.setAttribute('viewBox', '0 0 40 40'); ringSvg.setAttribute('class', 'demo-ringsvg'); ringSvg.setAttribute('aria-hidden', 'true');
    ringSvg.append(ring);
    const glyph = h('span', { class: 'demo-glyph' }, 'Esc');
    const hint = h('div', { class: 'demo-hint', role: 'status' }, h('span', { class: 'demo-key' }, ringSvg, glyph), h('span', null, tx('hold')));
    const close = h('button', { class: 'demo-close', type: 'button', 'aria-label': tx('close'), title: tx('close') }, ico('close'));
    const wrap = h('div', { class: 'demo-game', 'aria-hidden': 'true' }, frame, hint, close);
    const c = cur = { id: game.id, game, wrap, frame, close, ring, glyph, t0, revealed: false, ready: false, leaving: false, holding: null, dead: false };
    if (coarse()) { wrap.classList.add('touch'); const pad = touchPad(c); if (pad) wrap.insertBefore(pad, close); }
    close.addEventListener('click', () => quit());
    wrap.addEventListener('pointermove', () => poke(c), { passive: true });
    c.onLock = () => { if (document.pointerLockElement) c.wrap.classList.remove('pointer'); };
    document.addEventListener('pointerlockchange', c.onLock);
    // ready comes from the page's own message (games that keep loading after the page) or from its load event
    const ready = () => {
      if (c.dead || c.ready) return;
      c.ready = true;
      setTimeout(() => { if (!c.dead) onRunning(game.id); }, Math.max(0, MIN_STAGE - (performance.now() - t0)));
    };
    c.onMsg = (e) => { if (e.source === frame.contentWindow && e.data && e.data.hex === 'ready') ready(); if (e.source === frame.contentWindow && e.data && e.data.hex === 'failed') fail(c); if (e.source === frame.contentWindow && e.data && e.data.hex === 'exit') quit(); };
    window.addEventListener('message', c.onMsg);
    frame.addEventListener('load', () => {
      // the initial about:blank and the teardown blank page fire load too; only the game's counts
      let path = '';
      try { path = frame.contentWindow.location.pathname; } catch { /* never cross-origin here */ }
      if (c.dead || path !== url.pathname) return;
      hookFrame(c);
      if (m.ready === 'load') ready();
    });
    c.limit = setTimeout(() => fail(c), LOAD_LIMIT);
    document.body.append(wrap);
    // asked for first: a page that is not there, or no connection, is told at once instead of after LOAD_LIMIT
    fetch(url, { credentials: 'same-origin' }).then((r) => { if (!r.ok) throw new Error('HTTP ' + r.status); if (!c.dead) frame.src = url.href; }).catch((e) => { console.error(e); fail(c, 'net'); });
  }

  function fail(c, why = 'failed') {
    if (c.dead || c.revealed) return;
    window.removeEventListener('message', c.onMsg);
    teardown(c);
    onFail(c.id, tx(why));
  }

  /** The launch screen has gone to black: the game comes up from it. */
  function reveal() {
    const c = cur;
    if (!c || c.revealed || c.dead) return;
    c.revealed = true;
    c.playFrom = performance.now();
    window.__hexDemoPlaying = {
      // a key that landed on the launcher goes on to the game (and the focus back into it)
      key: (e) => { const to = c.game.meta.keys && !e.ctrlKey && c.game.meta.keys[e.key.toLowerCase()]; if (e.key === 'Escape') escKey(c, e); else if (to) keyInto(c, to, e.type); else keyInto(c, e.key, e.type, e); try { c.frame.focus(); } catch { /* gone */ } },
      // Tab moves between the game and the close button (the launcher under it takes no focus)
      tab: (fromClose) => { poke(c); (fromClose ? c.frame : c.close).focus(); },
    };
    c.wrap.classList.add('on');
    c.wrap.removeAttribute('aria-hidden');
    c.wrap.animate([{ opacity: 0 }, { opacity: 1 }], { duration: reduced() ? 200 : FADE_IN, easing: 'cubic-bezier(.2, .8, .2, 1)', fill: 'both' });
    try { c.frame.focus(); c.frame.contentWindow.focus(); } catch { /* cross-origin never happens here */ }
    padLoop(c);
    if (!c.wrap.classList.contains('touch')) showHint(c, 'kbd', 3800);   // a finger has the close button
  }

  /** Leave the game: fade to black, drop the frame, let the launcher come back. */
  function quit() {
    const c = cur;
    if (!c || c.leaving || c.dead) return;
    if (!c.revealed) { window.removeEventListener('message', c.onMsg); teardown(c); onFail(c.id); return; }   // still loading: dropped quietly
    c.leaving = true;
    c.holding = null;
    window.__hexDemoPlaying = null;
    try { if (document.pointerLockElement) document.exitPointerLock(); } catch { /* none */ }
    try { const d = c.frame.contentDocument; if (d && d.pointerLockElement) d.exitPointerLock(); } catch { /* none */ }
    if (document.fullscreenElement && document.fullscreenElement !== document.documentElement) document.exitFullscreen().catch(() => {});
    const secs = (performance.now() - c.playFrom) / 1000;
    c.wrap.classList.remove('hinted', 'pointer', 'holding');
    const a = c.wrap.animate([{ opacity: 1 }, { opacity: 0 }], { duration: reduced() ? 200 : FADE_OUT, easing: 'cubic-bezier(.45, 0, .2, 1)', fill: 'both' });
    const done = () => {
      if (c.dead) return;
      window.removeEventListener('message', c.onMsg);
      teardown(c);
      document.getElementById('app')?.focus?.();
      onExit(c.id, secs);
    };
    c.done = done;
    a.onfinish = done;
    setTimeout(done, FADE_OUT + 200);
  }

  /** The launch screen was left before the game came up (Back while loading), or the stage closed: drop it. */
  function cancel() {
    const c = cur;
    if (!c || c.leaving) return;
    if (c.revealed) { quit(); return; }
    window.removeEventListener('message', c.onMsg);
    teardown(c);
    onFail(c.id, null);
  }

  return { launch, reveal, quit, cancel, isRunning: (id) => !!cur && cur.id === id && !cur.dead, find };
}
