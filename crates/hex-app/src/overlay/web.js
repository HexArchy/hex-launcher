// Runs in every page of Hex's browser beside a game (web.rs puts HEX in front of it): one bar with the way back, the search and the way to
// the game, and the pad. It knows nothing of Hex and can ask it for one thing only, to close the window, by an address web.rs never loads.
(() => {
  if (window.top !== window || window.__hexBar) return;
  Object.defineProperty(window, '__hexBar', { value: true });
  const { words, places, google, close, swap, lang } = HEX;
  const go = (url) => { location.href = url; };
  const leave = () => go(close);
  const make = (tag, css, props = {}) => { const e = document.createElement(tag); e.style.cssText = css; return Object.assign(e, props); };

  const host = make('div', 'all:initial;position:fixed;left:0;right:0;bottom:0;z-index:2147483647;pointer-events:none');
  const root = host.attachShadow({ mode: 'closed' });
  const font = "font:500 17px 'Segoe UI Variable Text','Segoe UI',system-ui,sans-serif;color:#fff;";
  const ring = make('div', 'position:fixed;display:none;box-sizing:border-box;border:3px solid #fff;outline:2px solid #000;border-radius:10px;pointer-events:none');
  const bar = make('form', 'pointer-events:auto;margin:0 auto 14px;width:max-content;max-width:calc(100% - 24px);box-sizing:border-box;display:flex;gap:6px;align-items:center;padding:8px;'
    + 'border-radius:30px;background:#1d1e22;box-shadow:0 6px 28px rgba(0,0,0,.5);transition:transform .16s,opacity .16s');
  const button = (label, run, name) => {
    const b = make('button', font + 'display:inline-flex;align-items:center;justify-content:center;gap:8px;flex:none;height:44px;min-width:44px;padding:0 15px;border:0;border-radius:22px;background:#33353b;cursor:pointer;white-space:nowrap', { type: 'button', textContent: label });
    if (name) b.setAttribute('aria-label', name);
    b.addEventListener('click', run);
    return b;
  };
  const field = make('input', font + 'flex:1 1 220px;min-width:110px;height:44px;box-sizing:border-box;padding:0 16px;border:0;border-radius:22px;background:#0f1013;outline:0', { type: 'text', placeholder: words.ask, spellcheck: false, enterKeyHint: 'go' });
  field.setAttribute('aria-label', words.ask);
  const back = () => { if (canBack()) history.back(); else leave(); };
  const first = button('', back, words.back), game = button(words.game, leave);
  bar.append(first, field, ...places.map(([name, url]) => button(name, () => go(url))), game);
  root.append(ring, bar);
  /** What is scrolled to stops above the bar and the keyboard. */
  const room = () => { document.documentElement.style.scrollPaddingBottom = (padded ? 90 : 0) + board.offsetHeight + 'px'; };
  /** With a pad in the hand the bar stays and names its buttons. */
  let padded = false, sony = false;
  // drawn, not typed: a sign of a font stands lower or higher in its ring on every system
  const DRAWN = { menu: 'M8 9h10M8 13h10M8 17h10', cross: 'M9 9l8 8M17 9l-8 8', circle: 'M13 8a5 5 0 1 0 0 10a5 5 0 1 0 0-10z', square: 'M8.5 8.5h9v9h-9z', triangle: 'M13 7.5l5.2 9H7.8z',
    back: 'M15.5 7l-6 6 6 6', erase: 'M9 7h12v12H9l-5-6zM12.5 10.5l5 5M17.5 10.5l-5 5', send: 'M20 7v7H6M10 10l-4 4 4 4', space: 'M5 12v4h16v-4' };
  const NS = 'http://www.w3.org/2000/svg';
  const part = (tag, set) => { const e = document.createElementNS(NS, tag); for (const k in set) e.setAttribute(k, set[k]); return e; };
  const picture = (...parts) => { const e = part('svg', { viewBox: '0 0 26 26', width: 26, height: 26, fill: 'none', stroke: 'currentColor', 'stroke-width': 2, 'stroke-linecap': 'round', 'stroke-linejoin': 'round', 'aria-hidden': 'true' }); e.style.cssText = 'display:inline-block;flex:none;vertical-align:middle;pointer-events:none'; e.append(...parts); return e; };
  const drawn = (name) => picture(part('path', { d: DRAWN[name] }));
  first.append(drawn('back'));
  /** A button of the pad: its letter or its sign in a ring. */
  const sign = (name) => {
    const ring = part('circle', { cx: 13, cy: 13, r: 12, stroke: '#b9bbc0' });
    if (DRAWN[name]) return picture(ring, part('path', { d: DRAWN[name], transform: 'translate(13 13) scale(.86) translate(-13 -13)' }));
    const letter = part('text', { x: 13, y: 18, 'text-anchor': 'middle', 'font-size': 14, 'font-weight': 700, fill: 'currentColor', stroke: 'none' });
    letter.textContent = name;
    return picture(ring, letter);
  };
  function names(id) {
    if (padded) return;
    padded = true;
    sony = /054c|sony|dualsense|dualshock|playstation/i.test(id);
    first.prepend(sign(sony ? (swap ? 'cross' : 'circle') : swap ? 'A' : 'B'));
    game.prepend(sign('menu'));
    // the last line of a page can be read above the bar
    if (document.body) document.body.style.paddingBottom = '90px';
    room();
    field.placeholder = (sony ? '△  ' : 'Y  ') + words.ask;
    show(!full());
  }
  const canBack = () => (window.navigation && 'canGoBack' in window.navigation ? window.navigation.canGoBack : history.length > 1);

  /** An address is one word with a dot in it; all else is asked. */
  const address = (s) => {
    if (/^https:\/\/\S+$/i.test(s)) return s;
    return /^[^\s/@:]+\.[a-z\u0400-\u04ff]{2,}(:\d+)?(\/\S*)?$/i.test(s) ? 'https://' + s : google + encodeURIComponent(s);
  };
  bar.addEventListener('submit', (e) => { e.preventDefault(); const s = field.value.trim(); if (s) go(address(s)); });
  // a page hears nothing of what is typed here
  for (const k of ['keydown', 'keypress', 'keyup', 'input', 'paste']) root.addEventListener(k, (e) => { e.stopPropagation(); if (k === 'keydown' && e.key === 'Escape') field.blur(); });

  const put = () => { if (document.documentElement && host.parentNode !== document.documentElement) document.documentElement.append(host); };
  put();
  // the page may still be nothing, and a slow one must not be without a way out
  new MutationObserver(put).observe(document, { childList: true });
  document.addEventListener('DOMContentLoaded', put);
  window.addEventListener('load', put);
  // the video has the screen for itself, and a page that is read downwards gets the room
  let last = 0;
  const show = (on) => { on = on || padded && !full(); bar.style.transform = on ? '' : 'translateY(80px)'; bar.style.opacity = on ? '1' : '0'; bar.inert = !on; };
  const full = () => !!document.fullscreenElement;
  document.addEventListener('fullscreenchange', () => show(!full()));
  window.addEventListener('scroll', () => {
    const y = window.scrollY;
    if (Math.abs(y - last) < 24) return;
    if (root.activeElement !== field) show(!full() && (y < last || y < 80));
    last = y;
  }, { passive: true });
  window.addEventListener('mousemove', (e) => { if (e.clientY > innerHeight - 90 && !full()) show(true); }, { passive: true });

  const typing = () => { const e = root.activeElement || document.activeElement; return !!e && (e.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(e.tagName)); };
  window.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && !e.defaultPrevented && !typing() && !full()) leave();
    if ((e.ctrlKey || e.metaKey) && (e.key === 'l' || e.key === 'L')) { e.preventDefault(); show(true); field.focus(); field.select(); }
  });

  // ---- the pad
  let at = null;
  const box = (e) => e.getBoundingClientRect();
  const seen = (e) => { const r = box(e); return r.width > 4 && r.height > 4 && r.bottom > 0 && r.top < innerHeight && r.right > 0 && r.left < innerWidth && getComputedStyle(e).visibility !== 'hidden'; };
  /** Not cut off by the box it is in, and nothing lies over it. */
  const free = (e) => { const r = box(e), hit = document.elementFromPoint(Math.min(innerWidth - 1, Math.max(0, (r.left + r.right) / 2)), Math.min(innerHeight - 1, Math.max(0, (r.top + r.bottom) / 2))); return !!hit && (hit === host || e.contains(hit) || hit.contains(e)); };
  const all = () => {
    const page = [...document.querySelectorAll('a[href],button,input:not([type=hidden]),select,textarea,summary,video,[role=button],[role=link],[role=tab]')].slice(0, 3000);
    return [...page, ...(bar.inert ? [] : bar.children)].filter(seen);
  };
  const mark = () => {
    if (!at || !at.isConnected) { ring.style.display = 'none'; return; }
    const r = box(at);
    Object.assign(ring.style, { display: 'block', left: r.left - 5 + 'px', top: r.top - 5 + 'px', width: r.width + 10 + 'px', height: r.height + 10 + 'px' });
  };
  window.addEventListener('scroll', mark, { passive: true, capture: true });
  const STEP = { up: [0, -1], down: [0, 1], left: [-1, 0], right: [1, 0] };
  /** Along the row, or to the key nearest above or below. */
  function step(dir) {
    const rows = [...board.children], [dx, dy] = STEP[dir], y = rows.indexOf(at.parentNode), row = (rows[y + dy] || rows[y]).children;
    if (dx) at = row[([...row].indexOf(at) + dx + row.length) % row.length];
    else if (rows[y + dy]) {
      const c = (e) => (box(e).left + box(e).right) / 2, gap = (e) => Math.max(0, box(e).left - c(at), c(at) - box(e).right);
      at = [...row].reduce((a, b) => (gap(b) < gap(a) ? b : a));
    }
    mark();
  }
  function move(dir) {
    if (keysOf) return step(dir);
    const [dx, dy] = STEP[dir], from = at && at.isConnected && seen(at) ? box(at) : { left: 0, right: innerWidth, top: dy < 0 ? innerHeight : 0, bottom: dy < 0 ? innerHeight : 0 };
    const cx = (from.left + from.right) / 2, cy = (from.top + from.bottom) / 2;
    let best = null, least = Infinity;
    for (const e of all()) {
      if (e === at) continue;
      const r = box(e), x = (r.left + r.right) / 2 - cx, y = (r.top + r.bottom) / 2 - cy;
      // what stands under it counts as straight ahead, however wide it is
      const apart = dx ? Math.max(0, r.top - from.bottom, from.top - r.bottom) : Math.max(0, r.left - from.right, from.left - r.right);
      const along = x * dx + y * dy, aside = Math.abs(dx ? y : x), off = apart ? apart + aside : aside * 0.2;
      if (along <= 4 || off > along * 3 + 60) continue;
      const far = along + off * 2;
      if (far < least && (e.getRootNode() === root || free(e))) { least = far; best = e; }
    }
    if (!best) { if (dy) window.scrollBy({ top: dy * innerHeight * 0.6, behavior: 'smooth' }); if (dy < 0) show(!full()); return; }
    at = best;
    at.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    mark();
  }
  function press() {
    if (!at || !at.isConnected) return move('down');
    if (keysOf) return at.click();
    if (at.tagName === 'VIDEO') { if (at.paused) at.play(); else at.pause(); return; }
    if (writes(at)) { at.focus(); return keyboard(at); }
    at.click();
  }
  // ---- the keyboard on the screen: a pad has no other, and the pages know nothing of Hex's
  const ROWS = { en: ['qwertyuiop', 'asdfghjkl', 'zxcvbnm'], ru: ['йцукенгшщзхъ', 'фывапролджэ', 'ячсмитьбюё'], uk: ['йцукенгшщзхї', 'фівапролджє', 'ячсмитьбюґ'], de: ['qwertzuiopü', 'asdfghjklöä', 'yxcvbnmß'],
    fr: ['azertyuiopé', 'qsdfghjklmè', 'wxcvbnàçê'], es: ['qwertyuiop', 'asdfghjklñ', 'zxcvbnmáéíóú'], 'pt-BR': ['qwertyuiop', 'asdfghjklç', 'zxcvbnmáãéíóõ'], pl: ['qwertyuiopęó', 'asdfghjklłąś', 'zxcvbnmżźćń'],
    tr: ['qwertyuıopğü', 'asdfghjklşi', 'zxcvbnmöç'], sym: ['1234567890', '-_.,:/@#&+', "?!%=()*'"] };
  const board = make('div', 'pointer-events:auto;display:none;margin:0 auto 10px;width:max-content;max-width:calc(100% - 24px);box-sizing:border-box;padding:12px;border-radius:26px;background:#1d1e22;box-shadow:0 6px 28px rgba(0,0,0,.5)');
  root.insertBefore(board, bar);
  let keysOf = null, set = ROWS[lang] ? lang : 'en';
  const writes = (e) => e === field || e.isContentEditable || e.tagName === 'TEXTAREA' || e.tagName === 'INPUT' && /^(text|search|url|email|tel|number|password|)$/.test(e.getAttribute('type') || '');
  function write(text) {
    keysOf.focus();
    if (keysOf === field) { const a = field.selectionStart, b = field.selectionEnd; field.setRangeText(text, text || a !== b ? a : Math.max(0, a - 1), b, 'end'); return; }
    // as if it had been typed: the page hears of it
    document.execCommand(text ? 'insertText' : 'delete', false, text);
  }
  function enter() {
    const to = keysOf;
    shut();
    if (to === field) bar.requestSubmit(); else if (to.form) to.form.requestSubmit();
  }
  function shut() { const to = keysOf; keysOf = null; board.style.display = 'none'; room(); at = to; mark(); }
  function draw(chosen) {
    const row = (list) => { const r = make('div', 'display:flex;gap:6px;justify-content:center;margin:3px 0'); r.append(...list); return r; };
    const key = (label, run) => { const k = button(label, run); k.style.borderRadius = '12px'; return k; };
    const turn = [...new Set([ROWS[lang] ? lang : 'en', 'en', 'sym'])], next = turn[(turn.indexOf(set) + 1) % turn.length];
    const drawnKey = (name, label, run) => { const k = key('', run); k.append(drawn(name)); k.setAttribute('aria-label', label); return k; };
    const by = (k, text) => { k.prepend(sign(text)); return k; };
    const other = key(next === 'sym' ? '123' : next.slice(0, 2).toUpperCase(), () => { set = next; draw(true); }), space = drawnKey('space', ' ', () => write(' '));
    space.style.minWidth = '220px';
    board.replaceChildren(...ROWS[set].map((s) => row([...s].map((c) => key(c, () => write(c))))), row([other, by(space, sony ? 'triangle' : 'Y'), by(drawnKey('erase', 'Backspace', () => write('')), sony ? 'square' : 'X'), by(drawnKey('send', 'Enter', enter), 'menu')]));
    at = chosen ? other : board.firstChild.children[4];
    mark();
  }
  function keyboard(to) { keysOf = to; board.style.display = 'block'; draw(false); room(); to.scrollIntoView({ block: 'nearest' }); mark(); }

  const [yes, no] = swap ? [1, 0] : [0, 1];
  const keys = { [yes]: press, 2: () => { if (keysOf) write(''); }, [no]: () => { if (keysOf) shut(); else if (full()) document.exitFullscreen(); else if (typing()) { field.blur(); document.activeElement.blur(); } else back(); }, 3: () => { if (keysOf) return write(' '); show(true); field.focus(); field.select(); keyboard(field); }, 4: () => page(-1), 5: () => page(1),
    12: () => move('up'), 13: () => move('down'), 14: () => move('left'), 15: () => move('right') };
  const page = (d) => window.scrollBy({ top: d * innerHeight * 0.85, behavior: 'smooth' });
  const HOLD = new Set([2, 4, 5, 12, 13, 14, 15]), since = {};
  let menu = 0;   // 1: Menu is down alone. With View it is the call of the overlay, which leads back to the game itself
  let armed = false;   // what is still held from the overlay is no press here
  function look(now) {
    const p = document.hasFocus() && [...(navigator.getGamepads?.() || [])].find((g) => g && g.connected);
    if (!p) { armed = false; return; }
    const down = Object.keys(keys).filter((k) => p.buttons[k]?.pressed);
    if (!armed && p.buttons[9]?.pressed) return;
    if (!armed) { armed = !down.length; return; }
    if (p.buttons.some((b) => b.pressed)) names(p.id || '');
    if (p.buttons[9]?.pressed) menu = p.buttons[8]?.pressed ? 2 : menu || 1; else { const was = menu; menu = 0; if (was === 1) return keysOf ? enter() : leave(); }
    for (const k of Object.keys(keys)) {
      if (!down.includes(k)) { delete since[k]; continue; }
      if (since[k] === undefined) { since[k] = now + 380; keys[k](); } else if (HOLD.has(+k) && now > since[k]) { since[k] = now + 120; keys[k](); }
    }
    const y = [p.axes[1], p.axes[3]].map((v) => v || 0).sort((a, b) => Math.abs(b) - Math.abs(a))[0];
    if (Math.abs(y) > 0.2) window.scrollBy(0, y * Math.abs(y) * 34);
  }
  // asked only while there is a pad and this window is in front
  let timer = 0;
  const watch = () => {
    const on = document.hasFocus() && [...(navigator.getGamepads?.() || [])].some((g) => g && g.connected);
    if (on && !timer) timer = setInterval(() => look(performance.now()), 16);
    if (!on && timer) { clearInterval(timer); timer = 0; armed = false; }
  };
  for (const k of ['gamepadconnected', 'gamepaddisconnected', 'focus', 'blur']) window.addEventListener(k, watch);
  watch();
})();
