// Injected into every page load by hex-e2e (Page.addScriptToEvaluateOnNewDocument). Defines window.__e2e.
// Everything the harness reads from the page comes from here: clipping, text, i18n, focus, layout snapshot.
(() => {
  if (window.__e2e) return;
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

  // ---- fixed clock: relative dates ("yesterday", "5 min ago") must not change between runs. Ticks from 2026-12-12 12:00 UTC.
  {
    const R = Date, off = Date.UTC(2026, 11, 12, 12, 0, 0) - R.now();
    class Base extends R {
      constructor(...a) { if (a.length === 0) super(R.now() + off); else super(...a); }
      static now() { return R.now() + off; }
    }
    window.Date = new Proxy(Base, { apply: () => new Base().toString() });   // plain Date() keeps working
  }

  // ---- fake gamepad: the real polling code in input.js reads navigator.getGamepads()
  const pad = { id: 'hex-e2e pad', index: 0, connected: true, mapping: 'standard', timestamp: 0, axes: [0, 0, 0, 0], buttons: Array.from({ length: 17 }, () => ({ pressed: false, touched: false, value: 0 })) };
  let padOn = false;
  const enablePad = () => { if (padOn) return; padOn = true; navigator.getGamepads = () => [pad]; window.dispatchEvent(new Event('gamepadconnected')); };
  const padPress = async (i) => { pad.buttons[i].pressed = true; await sleep(90); pad.buttons[i].pressed = false; await sleep(90); };

  // ---- helpers
  const shown = (el) => {
    if (!el.isConnected || el.closest('[inert],[hidden]')) return false;
    try { return el.checkVisibility({ checkOpacity: true, checkVisibilityCSS: true, opacityProperty: true, visibilityProperty: true }); } catch (_) { return true; }
  };
  const describe = (el, text = true) => {
    const parts = [];
    let e = el;
    for (let i = 0; i < 3 && e && e !== document.body && e !== document.documentElement; i++, e = e.parentElement) {
      let s = e.tagName.toLowerCase();
      if (e.id) s += '#' + e.id;
      const c = [...e.classList].slice(0, 3);
      if (c.length) s += '.' + c.join('.');
      parts.unshift(s);
    }
    const txt = text ? (el.textContent || el.getAttribute?.('aria-label') || '').trim().replace(/\s+/g, ' ').slice(0, 28) : '';
    return parts.join(' > ') + (txt ? ` "${txt}"` : '');
  };
  const keyOf = (el) => {
    const parts = [];
    let e = el;
    for (let i = 0; i < 4 && e && e !== document.body; i++, e = e.parentElement) {
      let n = 1;
      for (let s = e.previousElementSibling; s; s = s.previousElementSibling) if (s.tagName === e.tagName) n++;
      parts.unshift(e.tagName.toLowerCase() + (e.id ? '#' + e.id : '') + (e.classList[0] ? '.' + e.classList[0] : '') + ':' + n);
    }
    return parts.join('>');
  };
  const rectOf = (r) => ({ l: r.left, t: r.top, r: r.right, b: r.bottom });
  const ownText = (el) => [...el.childNodes].filter((n) => n.nodeType === 3 && n.textContent.trim());
  const ctx = () => {
    // a panel that slides out stays in the page for a moment, inert: it is closed (views/friends.js)
    const ov = [...document.querySelectorAll('.overlay')].find((o) => !o.hidden && !(o.inert && !o.classList.contains('shown')));
    const menu = document.getElementById('menu');
    const sheet = document.getElementById('fsheet');   // closed once it starts to slide away, like the panel above
    return { screen: document.getElementById('app')?.dataset.screen || '', overlay: ov ? ov.id : '', menu: !!(menu && !menu.hidden), sheet: !!(sheet && !sheet.hidden && sheet.classList.contains('shown')), ask: !!document.querySelector(".ask.shown") };
  };

  /** Rects that clip `el`: viewport + every overflow!=visible ancestor (and the element itself when `self`). */
  function clipChain(el, { self = false, scrollClips = false } = {}) {
    const out = [{ el: null, l: 0, t: 0, r: innerWidth, b: innerHeight, sx: false, sy: false }];
    for (let p = self ? el : el.parentElement; p && p !== document.documentElement; p = p.parentElement) {
      const cs = getComputedStyle(p);
      const ox = cs.overflowX, oy = cs.overflowY;
      if (ox === 'visible' && oy === 'visible') continue;
      const r = p.getBoundingClientRect();
      const s = p.offsetWidth ? r.width / p.offsetWidth : 1;
      const l = r.left + p.clientLeft * s, t = r.top + p.clientTop * s;
      const scrolls = (o, sc, cl) => o !== 'visible' && o !== 'clip' && sc > cl + 1;   // auto, scroll, and hidden lists that the app scrolls by script
      out.push({ el: p, l, t, r: l + p.clientWidth * s, b: t + p.clientHeight * s, cx: ox !== 'visible', cy: oy !== 'visible', sx: !scrollClips && scrolls(ox, p.scrollWidth, p.clientWidth), sy: !scrollClips && scrolls(oy, p.scrollHeight, p.clientHeight) });
    }
    return out;
  }
  /** Amount (px) by which box r sticks out of the clip rect c on each side; null when it is completely outside (not on screen). */
  function cutOf(r, c) {
    if (r.r <= c.l || r.l >= c.r || r.b <= c.t || r.t >= c.b) return null;
    const x = (c.cx === false) ? 0 : 1, y = (c.cy === false) ? 0 : 1;
    return { l: c.sx || !x ? 0 : c.l - r.l, r: c.sx || !x ? 0 : r.r - c.r, t: c.sy || !y ? 0 : c.t - r.t, b: c.sy || !y ? 0 : r.b - c.b };
  }
  const worst = (c) => Math.max(c.l, c.r, c.t, c.b);
  const sides = (c, tol) => ['l', 'r', 't', 'b'].filter((k) => c[k] > tol).map((k) => ({ l: 'left', r: 'right', t: 'top', b: 'bottom' }[k] + ' ' + c[k].toFixed(1) + 'px')).join(', ');

  /** The painted box of a ::after focus ring (absolute, inset by its own offsets), in viewport coordinates. */
  function ringBox(el) {
    const cs = getComputedStyle(el, '::after');
    if (cs.content === 'none' || cs.display === 'none' || cs.position !== 'absolute' || parseFloat(cs.opacity) < 0.05) return null;
    if (getComputedStyle(el).position === 'static') return null;
    const [l, t, w, h] = [cs.left, cs.top, cs.width, cs.height].map(parseFloat);
    if ([l, t, w, h].some(Number.isNaN)) return null;
    const px = (k) => parseFloat(cs[k]) || 0;
    const bw = cs.boxSizing === 'border-box' ? w : w + px('paddingLeft') + px('paddingRight') + px('borderLeftWidth') + px('borderRightWidth');
    const bh = cs.boxSizing === 'border-box' ? h : h + px('paddingTop') + px('paddingBottom') + px('borderTopWidth') + px('borderBottomWidth');
    const r = el.getBoundingClientRect();
    const s = el.offsetWidth ? r.width / el.offsetWidth : 1;
    const x0 = r.left + el.clientLeft * s, y0 = r.top + el.clientTop * s;
    return { l: x0 + l * s, t: y0 + t * s, r: x0 + (l + bw) * s, b: y0 + (t + bh) * s };
  }

  // ---- focus
  // The app marks "focused" in several ways (DOM focus, .focus on tiles, .is-focus on buttons, .on on list rows): flows.toml may extend this.
  const cfg = { focus: '.focus, .is-focus, button.on, [role=button].on, .menu-item.on, .st-row.on, .tr-row.on, .fs-btn.sel' };
  const LAYERS = ['.couch', '#menu', '.osk', '.ask', '#fsheet', '.mv', '.overlay'];
  /** The topmost thing the user can interact with: an open menu, keyboard, dialog, sheet or overlay; else the whole page. */
  const layer = () => { for (const s of LAYERS) { const el = [...document.querySelectorAll(s)].find((e) => !e.hidden && !(e.inert && !e.classList.contains('shown')) && e.isConnected && shown(e) && e.children.length); if (el) return el; } return document.body; };
  function focusItems() {
    const cands = new Set();
    const top = layer();
    const ae = document.activeElement;
    if (ae && ae !== document.body && ae !== document.documentElement && shown(ae) && top.contains(ae)) cands.add(ae);
    const inZone = document.documentElement.classList.contains('in-zone');
    for (const el of top.querySelectorAll(cfg.focus)) {
      if (!shown(el) || el.closest('[inert]')) continue;
      // while a top zone holds the focus the content ring is switched off on purpose (css/home.css)
      if (inZone && (el.classList.contains('focus') || el.classList.contains('is-focus')) && el !== ae) continue;
      // a row or tab keeps its fill while the arrow at the top has the focus, and gives its ring away (css/settings.css)
      if (inZone && el !== ae && el.matches('.ringable.on, .stt-tab.on') && getComputedStyle(el, '::after').opacity === '0') continue;
      // the chips of "What to play?" have no ring: their mark is the white fill, which they give away the same way (css/whatplay.css)
      if (inZone && el !== ae && el.matches('.wp-ask.on') && getComputedStyle(el).backgroundColor !== 'rgb(255, 255, 255)') continue;
      cands.add(el);
    }
    // an element and its descendant are one focus (a focused tile and the button inside it)
    const list = [...cands];
    return list.filter((a) => !list.some((b) => b !== a && a.contains(b)));
  }
  const focusables = () => [...layer().querySelectorAll('button:not([disabled]), input:not([disabled]), [role=button]')].filter((e) => shown(e)).filter((e) => { const r = e.getBoundingClientRect(); return r.width > 0 && r.right > 0 && r.left < innerWidth && r.bottom > 0 && r.top < innerHeight; });
  function focusState() {
    const items = focusItems();
    return { count: items.length, items: items.map((e) => describe(e)), sig: items.map((e) => { const r = e.getBoundingClientRect(); return describe(e, true) + '@' + Math.round(r.left) + ',' + Math.round(r.top); }).join('|'), focusables: focusables().length, ctx: ctx() };
  }

  // ---- the checks
  async function run(opts) {
    const o = Object.assign({ checks: ['clip', 'text', 'ellipsis', 'textsize', 'i18n', 'focus'], allow: [], focusOnly: false, lang: 'ru', focusRequired: true }, opts || {});
    const on = (c) => o.checks.includes(c);
    const out = [];
    let suppressed = 0;
    const allowed = (el, check) => o.allow.some((a) => (a.check === check || a.check === '*') && el && el.isConnected && (el.matches(a.selector) || el.closest(a.selector)));
    const add = (check, severity, msg, el) => {
      if (el && allowed(el, check)) { suppressed++; return; }
      out.push({ check, severity, msg, sel: el ? describe(el) : '' });
    };
    const TOL = 1;

    // box checks need a size that means something
    const box = (el) => { const r = el.getBoundingClientRect(); return r.width >= 2 && r.height >= 2 ? r : null; };

    if (o.focusOnly) {
      // the focused element, its ring and the rings inside it must be whole (also when the list is scrollable)
      if (on('clip')) for (const el of focusItems()) {
        const targets = [{ what: 'focused element', rect: box(el), chain: clipChain(el, { scrollClips: true }) }];
        const rb = ringBox(el);
        if (rb) targets.push({ what: 'focus ring', rect: rb, chain: clipChain(el, { self: true, scrollClips: true }) });
        for (const d of el.querySelectorAll('[class*="ring"]')) { if (shown(d) && parseFloat(getComputedStyle(d).opacity) > 0.05) { const b = box(d); if (b) targets.push({ what: 'focus ring (' + d.className + ')', rect: b, chain: clipChain(d, { scrollClips: true }) }); } }
        for (const tg of targets) {
          if (!tg.rect) continue;
          const r = tg.rect.l === undefined ? rectOf(tg.rect) : tg.rect;
          if (!tg.chain.every((c) => cutOf(r, c))) continue;   // hidden by a clipping ancestor (scrolled away): nothing to see, nothing cut
          for (const c of tg.chain) { const cut = cutOf(r, c); if (cut && worst(cut) > TOL) add('clip', 'error', `${tg.what} cut by ${c.el ? describe(c.el, false) : 'the window'}: ${sides(cut, TOL)}`, el); }
        }
      }
      if (on('focus')) { const fs = focusState(); if (fs.count !== 1) add('focus', 'error', `${fs.count} focused elements (${fs.items.join(' | ')})`); }
      return { findings: out, suppressed };
    }

    const all = [...layer().querySelectorAll('*')].filter((e) => !['SCRIPT', 'STYLE', 'SVG', 'PATH', 'DEFS'].includes(e.tagName.toUpperCase()) && shown(e));
    const u = (await import('/js/scale.js')).unitPx();

    if (on('clip')) {
      // buttons, inputs, pills and focus rings
      const boxes = all.filter((e) => e.matches('button, input, select, textarea, [role=button], a[href], [class*="pill"], [class*="chip"], [class*="badge"], [class*="capsule"]'));
      for (const el of boxes) {
        const b = box(el); if (!b) continue;
        const r = rectOf(b);
        const chain = clipChain(el);
        if (!chain.every((c) => cutOf(r, c))) continue;
        for (const c of chain) { const cut = cutOf(r, c); if (cut && worst(cut) > TOL) { add('clip', 'error', `${el.tagName.toLowerCase()} cut by ${c.el ? describe(c.el, false) : 'the window'}: ${sides(cut, TOL)}`, el); break; } }
      }
      for (const el of focusItems()) {
        const rb = ringBox(el);
        const rch = clipChain(el, { self: true, scrollClips: true });
        if (rb && rch.every((c) => cutOf(rb, c))) for (const c of rch) { const cut = cutOf(rb, c); if (cut && worst(cut) > TOL) add('clip', 'error', `focus ring cut by ${c.el ? describe(c.el, false) : 'the window'}: ${sides(cut, TOL)}`, el); }
      }
    }

    if (on('text') || on('ellipsis') || on('textsize')) {
      const rng = document.createRange();
      for (const el of all) {
        const nodes = ownText(el);
        if (!nodes.length) continue;
        const cs = getComputedStyle(el);
        const fs = parseFloat(cs.fontSize);
        if (on('textsize') && fs < 28 * u - 0.5) add('textsize', 'warn', `text ${(fs / u).toFixed(1)}u (< 28u): "${nodes[0].textContent.trim().slice(0, 30)}"`, el);
        const ellipsis = cs.textOverflow === 'ellipsis', clamp = cs.webkitLineClamp && cs.webkitLineClamp !== 'none';
        if (on('ellipsis')) {
          if (ellipsis && el.scrollWidth > el.clientWidth + 1) add('ellipsis', 'warn', `text truncated with an ellipsis (${el.scrollWidth}px of ${el.clientWidth}px)`, el);
          else if (clamp && el.scrollHeight > el.clientHeight + 1) add('ellipsis', 'warn', 'text truncated by line-clamp', el);
        }
        if ((ellipsis && el.scrollWidth > el.clientWidth + 1) || (clamp && el.scrollHeight > el.clientHeight + 1)) continue;   // truncated by design: reported above
        if (!on('text')) continue;
        for (const n of nodes) {
          rng.selectNodeContents(n);
          const rr = rng.getBoundingClientRect();
          if (rr.width < 1 || rr.height < 1) continue;
          const r = rectOf(rr);
          let clampEl = null;
          for (let p = el; p && !clampEl; p = p.parentElement) { const v = getComputedStyle(p).webkitLineClamp; if (v && v !== 'none') clampEl = p; }
          const tch = clipChain(el, { self: true });
          if (!tch.every((c) => cutOf(r, c))) continue;
          for (const c of tch) {
            if (c.el === el && (ellipsis || clamp)) continue;   // the cut is the ellipsis itself (reported above)
            const cut = cutOf(r, c);
            if (!cut) continue;
            if (clampEl && c.el && c.el.contains(clampEl)) { cut.t = 0; cut.b = 0; }   // lines hidden by line-clamp are cut on purpose
            const hz = Math.max(cut.l, cut.r), vt = Math.max(cut.t, cut.b);
            if (hz > TOL || vt > 0.1 * fs) {
              const what = vt > 0.1 * fs && cut.b >= cut.t ? 'descenders cut' : vt > 0.1 * fs ? 'ascenders cut' : 'text cut';
              add('text', 'error', `${what} by ${c.el ? describe(c.el, false) : 'the window'}: ${sides(cut, hz > TOL ? TOL : 0.1 * fs)} (font ${fs.toFixed(1)}px, line-height ${cs.lineHeight})`, el);
              break;
            }
          }
        }
      }
    }

    if (on('i18n')) {
      try {
        const i18n = await import('/js/i18n.js');
        const tables = i18n.i18nTables();
        const keys = new Set([...Object.keys(tables.ru), ...Object.keys(tables.en)]);
        const prefixes = new Set([...keys].map((k) => k.split('.')[0]));
        const gaps = i18n.i18nGaps();
        if (gaps.missingInEn.length) add('i18n', 'error', `${gaps.missingInEn.length} keys without an English string: ${gaps.missingInEn.slice(0, 6).join(', ')}`);
        if (gaps.missingInRu.length) add('i18n', 'error', `${gaps.missingInRu.length} keys without a Russian string: ${gaps.missingInRu.slice(0, 6).join(', ')}`);
        const table = tables;
        const enOnly = new Map();   // English text -> key, where the Russian text differs
        for (const k of keys) if (table.en[k] && table.en[k] !== table.ru[k]) enOnly.set(table.en[k], k);
        const ruOnly = new Map();
        for (const k of keys) if (table.ru[k] && table.en[k] !== table.ru[k]) ruOnly.set(table.ru[k], k);
        const tw = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
        const texts = [];
        for (let n = tw.nextNode(); n; n = tw.nextNode()) { const s = n.textContent.trim(); const p = n.parentElement; if (s && p && !['SCRIPT', 'STYLE'].includes(p.tagName) && shown(p)) texts.push([s, p]); }
        for (const el of all) for (const a of ['aria-label', 'title', 'placeholder', 'alt']) { const v = el.getAttribute(a); if (v && v.trim()) texts.push([v.trim(), el]); }
        for (const [s, el] of texts) {
          if (/^[a-z][A-Za-z0-9]*(\.[A-Za-z0-9]+)+$/.test(s) && (keys.has(s) || (prefixes.has(s.split('.')[0]) && i18n.t(s) === s))) add('i18n', 'error', `raw key shown: "${s}"`, el);
          else if (/\{[a-zA-Z]+\}/.test(s)) add('i18n', 'error', `unfilled placeholder: "${s.slice(0, 40)}"`, el);
          else if (/(^|\s)(undefined|NaN|null|\[object Object\])(\s|$)/.test(s)) add('i18n', 'error', `broken value in text: "${s.slice(0, 40)}"`, el);
          else if (o.lang === 'ru' && !/[А-Яа-яЁё]/.test(s) && /[A-Za-z]{3}/.test(s) && enOnly.has(s)) add('i18n', 'error', `English text in the Russian UI where a Russian string exists: "${s}" (${enOnly.get(s)})`, el);
          else if (o.lang === 'en' && /[А-Яа-яЁё]/.test(s) && ruOnly.has(s)) add('i18n', 'error', `Russian text in the English UI where an English string exists: "${s}" (${ruOnly.get(s)})`, el);
          else if (o.lang === 'en' && /[А-Яа-яЁё]{2}/.test(s)) add('i18n', 'warn', `Cyrillic text in the English UI: "${s.slice(0, 40)}"`, el);
        }
      } catch (e) { add('i18n', 'error', 'i18n check failed: ' + (e && e.message || e)); }
    }

    if (on('focus')) {
      const fs = focusState();
      if (fs.count > 1) add('focus', 'error', `${fs.count} focused elements at once (${fs.items.join(' | ')})`);
      else if (fs.count === 0 && o.focusRequired && fs.focusables > 0) add('focus', 'error', `nothing is focused although ${fs.focusables} buttons are on screen`);
    }

    // de-duplicate, cap per check
    const seen = new Set(), res = [], per = {};
    for (const f of out) {
      const k = f.check + '|' + f.sel + '|' + f.msg;
      if (seen.has(k)) continue;
      seen.add(k);
      per[f.check] = (per[f.check] || 0) + 1;
      if (per[f.check] <= 30) res.push(f); else if (per[f.check] === 31) res.push({ check: f.check, severity: 'info', msg: 'more findings of this kind are not listed', sel: '' });
    }
    return { findings: res, suppressed };
  }

  /** Element rects of everything that matters (for the layout diff). */
  function snapshot() {
    const items = [], seen = {};
    for (const el of document.querySelectorAll('body *')) {
      if (!el.matches('button, input, [role=button], h1, h2, h3, [class*="pill"], [class*="tile"], [class*="cell"], [class*="card"]') && !ownText(el).length) continue;
      if (!shown(el)) continue;
      const r = el.getBoundingClientRect();
      if (r.width < 2 || r.height < 2 || r.right <= 0 || r.left >= innerWidth || r.bottom <= 0 || r.top >= innerHeight) continue;
      let k = keyOf(el);
      seen[k] = (seen[k] || 0) + 1;
      if (seen[k] > 1) k += '#' + seen[k];
      items.push({ k, x: Math.round(r.left), y: Math.round(r.top), w: Math.round(r.width), h: Math.round(r.height) });
      if (items.length >= 2500) break;
    }
    return items;
  }

  function key(spec) {
    const parts = spec.endsWith('+') ? [...spec.slice(0, -1).split('+').filter(Boolean), '+'] : spec.split('+');
    const k = parts.pop();
    const init = { key: k, bubbles: true, cancelable: true, ctrlKey: parts.includes('ctrl'), shiftKey: parts.includes('shift'), altKey: parts.includes('alt') };
    const target = document.activeElement && document.activeElement !== document.documentElement ? document.activeElement : document.body;
    target.dispatchEvent(new KeyboardEvent('keydown', init));
    target.dispatchEvent(new KeyboardEvent('keyup', init));
  }
  const click = (sel) => { const el = [...document.querySelectorAll(sel)].find(shown); if (!el) return false; el.click(); return true; };
  const visible = (sel) => !!document.querySelector(sel) && [...document.querySelectorAll(sel)].some((e) => shown(e));
  const matchesFocus = (sel) => focusItems().some((e) => e.matches(sel) || !!e.closest(sel));

  window.__e2e = { config: (c) => Object.assign(cfg, c), layer, run, snapshot, focusState, ctx, key, click, visible, matchesFocus, enablePad, padPress };

  // ======================================================================================================
  // ---- reachability: from the entry focus, explore the screen with the arrows (keyboard or the fake gamepad) as a graph search.
  // Every actionable element must be reached, every focus must be fully on screen (inside all scroll containers, not under the top
  // bar / hint bar), every scroll container must be scrollable to both ends with the arrows, no node may be a trap, Back must work.
  // ======================================================================================================
  const REACH_SEL = 'button:not([disabled]), input:not([disabled]):not([type=hidden]), select:not([disabled]), textarea:not([disabled]), a[href], [role=button], [role=switch], [role=tab], [tabindex]:not([tabindex="-1"])';
  const DIRS = ['Down', 'Right', 'Up', 'Left'];
  const OPP = { Down: 'Up', Up: 'Down', Left: 'Right', Right: 'Left' };
  const PAD = { Left: 14, Right: 15, Up: 12, Down: 13, Accept: 0, Back: 1 };
  const nextFrame = () => new Promise((r) => { let done = false; const f = () => { if (!done) { done = true; r(); } }; requestAnimationFrame(f); setTimeout(f, 60); });
  const textOf = (el) => (el.textContent || el.getAttribute('aria-label') || el.value || '').trim().replace(/\s+/g, ' ').slice(0, 24);
  // identity of a focus target that survives re-rendering and carousels that reorder their tiles: the class path, the text, and the n-th twin with the same text under one parent
  const plainCls = (e) => String(e.className && e.className.baseVal !== undefined ? e.className.baseVal : e.className).replace(/\b(focus|is-focus|on|active|sel|open|shown)\b/g, '').replace(/\s+/g, ' ').trim();
  const pathOf = (el) => { const parts = []; for (let e = el, i = 0; e && e !== document.body && i < 5; e = e.parentElement, i++) parts.unshift(e.tagName.toLowerCase() + (e.id ? '#' + e.id : '') + (plainCls(e).split(' ')[0] ? '.' + plainCls(e).split(' ')[0] : '')); return parts.join('>'); };
  // a row of the filter sheet is known by its name: left and right change the value that stands beside it
  const idText = (el) => el.matches('.clock') ? 'clock' : textOf((el.matches('.fs-row') && el.querySelector('.fs-label')) || el);
  // (a day of the history is its own parent: the same game at the same hour of two days is two rows)
  const nodeId = (el) => { const text = idText(el); let ord = 0; const p = el.parentElement; if (p) for (const s of p.children) { if (s === el) break; if (s.tagName === el.tagName && plainCls(s) === plainCls(el) && idText(s) === text) ord++; } const day = el.closest('[data-date]'); return pathOf(el) + (day ? '@' + day.dataset.date : '') + '|' + text + '#' + ord; };

  /** Everything the user could act on in the top layer. */
  function actionables() {
    const out = [];
    for (const e of layer().querySelectorAll(REACH_SEL)) {
      if (!shown(e) || e.closest('#winctl, #toast, #hints, [aria-hidden="true"]')) continue;
      const r = e.getBoundingClientRect();
      if (r.width < 2 || r.height < 2) continue;
      if (e.tagName === 'INPUT' && e.type === 'hidden') continue;
      if (getComputedStyle(e).pointerEvents === 'none') continue;   // behind a faded-out layer or switched off: not a control right now
      out.push(e);
    }
    return out;
  }
  /** Scroll containers in the top layer (also those the app scrolls by script: overflow hidden with more content). */
  function scrollers() {
    const out = [];
    const top = layer();
    for (const e of [top, ...top.querySelectorAll('*')]) {
      if (e === document.body || e.id === "app" || !shown(e)) continue;
      const cs = getComputedStyle(e);
      const oy = cs.overflowY, ox = cs.overflowX;
      const sy = oy !== 'visible' && e.scrollHeight > e.clientHeight + 4 && e.clientHeight > 20;
      const sx = ox !== 'visible' && e.scrollWidth > e.clientWidth + 4 && e.clientWidth > 20;
      if ((sy || sx) && (cs.webkitLineClamp === 'none' || !cs.webkitLineClamp) && e.querySelector(REACH_SEL)) out.push({ el: e, y: sy, x: sx, oy, ox });
    }
    return out;
  }
  const scrollSig = (list) => list.map((s) => Math.round(s.el.scrollTop) + ',' + Math.round(s.el.scrollLeft)).join(';');

  let R = null;   // the running exploration

  function obstacles() {
    const out = [];
    for (const sel of ['#topbar', '#hints']) {
      const e = document.querySelector(sel);
      if (!e || e.hidden || !shown(e)) continue;
      if (sel === '#hints' && (getComputedStyle(e).opacity === '0' || !document.documentElement.classList.contains('kbd'))) continue;
      const r = e.getBoundingClientRect();
      if (r.width > 4 && r.height > 4) out.push({ name: sel, r });
    }
    return out;
  }

  /** Problems with how a focused element sits on screen. */
  function viewProblems(el) {
    const out = [];
    const r = el.getBoundingClientRect();
    if (r.width < 2 || r.height < 2) return ['has no size'];
    const chain = clipChain(el, { scrollClips: true });
    for (const c of chain) {
      const cut = cutOf(r, c);
      const name = c.el ? describe(c.el, false) : 'the window';
      if (!cut) { out.push(`is outside ${name} (not on screen)`); continue; }
      const tall = r.bottom - r.top > c.b - c.t + 1, wide = r.right - r.left > c.r - c.l + 1;
      const k = { l: wide ? 0 : cut.l, r: wide ? 0 : cut.r, t: tall ? 0 : cut.t, b: tall ? 0 : cut.b };
      if (worst(k) > 2) out.push(`cut by ${name}: ${sides(k, 2)}`);
    }
    const inTop = el.closest('#topbar, #hints');
    for (const o of obstacles()) {
      if (inTop && o.name === inTop.id ? true : el.contains(document.querySelector(o.name))) continue;
      if (inTop) continue;
      if (el.matches('.screen, .overlay') || o.name === '#topbar' && el.closest('.fsheet')) continue;   // a page that holds the focus itself has no ring; the sheet lies over the bar
      const ox = Math.min(r.right, o.r.right) - Math.max(r.left, o.r.left), oy = Math.min(r.bottom, o.r.bottom) - Math.max(r.top, o.r.top);
      if (ox > 2 && oy > 2) out.push(`covered by ${o.name} (${Math.round(oy)}px)`);
    }
    if (!out.length) {   // something else on top of it (a sticky header, a scrim) that is not part of it
      // hit testing passes through `pointer-events: none` (the days over the chart of the statistics): switched on to ask what is painted on top
      const through = getComputedStyle(el).pointerEvents === 'none', was = el.style.pointerEvents;
      if (through) el.style.pointerEvents = 'auto';
      const pts = [[0.5, 0.5], [0.15, 0.2], [0.85, 0.2], [0.15, 0.8], [0.85, 0.8]];
      for (const [fx, fy] of pts) {
        const x = r.left + r.width * fx, y = r.top + r.height * fy;
        if (x < 0 || y < 0 || x >= innerWidth || y >= innerHeight) continue;
        const top = document.elementsFromPoint(x, y)[0];
        if (top && top !== el && !el.contains(top) && !top.contains(el) && !top.closest('.toast, #toast')) { { const tr = top.getBoundingClientRect(); out.push('covered by ' + describe(top, false) + ' (element y ' + Math.round(r.top) + '..' + Math.round(r.bottom) + ', cover y ' + Math.round(tr.top) + '..' + Math.round(tr.bottom) + ')'); } break; }
      }
      if (through) el.style.pointerEvents = was;
    }
    return out;
  }

  function press(dir, via) {
    if (via === 'pad') {
      const b = pad.buttons[PAD[dir]];
      b.pressed = true;
      return sleep(48).then(() => { b.pressed = false; return sleep(34); });
    }
    key(dir === 'Accept' ? 'Enter' : dir === 'Back' ? 'Escape' : 'Arrow' + dir);
    return Promise.resolve();
  }
  async function settle() {
    await nextFrame(); await nextFrame();
    let last = '';
    for (let i = 0; i < 14; i++) {
      // two marks may be the browser's focus still on its way to the ring (parts/a11y.js, up to 100 ms): that is not settled yet
      const marks = focusItems(), f = marks[0];
      const sig = (f ? (() => { const r = f.getBoundingClientRect(); return Math.round(r.left) + ',' + Math.round(r.top); })() : '') + '|' + Math.round(window.scrollY);
      const ss = R ? scrollSig(R.sc) : '';
      if (sig + ss === last && marks.length < 2) return;
      last = sig + ss;
      await sleep(40);
    }
  }
  function observe() {
    const items = focusItems();
    const el = items[0] || null;
    return { el, id: el ? nodeId(el) : '(nothing focused)', multi: items.length > 1 ? items.map((e) => describe(e)).join(' | ') : '' };
  }
  function recordNode(o, via, noView) {
    let n = R.nodes.get(o.id);
    if (!n) {
      n = { id: o.id, el: o.el, desc: o.el ? describe(o.el) : o.id, edges: {}, bad: new Set() };
      R.nodes.set(o.id, n);
    }
    if (o.el) {
      n.el = o.el;
      if (!noView) for (const p of viewProblems(o.el)) { const k = p.replace(/[0-9.]+px/g, 'Npx'); if (!n.bad.has(k)) { n.bad.add(k); R.issues.push({ kind: 'view', node: n, msg: p, via }); } }
      for (const s of R.sc) { s.min = Math.min(s.min, s.el.scrollTop); s.max = Math.max(s.max, s.el.scrollTop); s.minX = Math.min(s.minX, s.el.scrollLeft); s.maxX = Math.max(s.maxX, s.el.scrollLeft); }
      for (let p = o.el.parentElement; p && p.id !== "app" && p !== document.body; p = p.parentElement) {   // a container that appeared later (virtual lists) is tracked from then on
        if (R.sc.some((s) => s.el === p)) continue;
        const cs = getComputedStyle(p);
        if ((cs.overflowY !== 'visible' && p.scrollHeight > p.clientHeight + 4) || (cs.overflowX !== 'visible' && p.scrollWidth > p.clientWidth + 4)) R.sc.push({ el: p, min: p.scrollTop, max: p.scrollTop, minX: p.scrollLeft, maxX: p.scrollLeft, y: true, x: true });
      }
    }
    return n;
  }
  /** One key press; returns the node we are on afterwards (the same one when nothing moved). */
  async function go(from, dir) {
    const ctx0 = JSON.stringify(R.ctx0);
    const before = scrollSig(R.sc), top0 = window.scrollY;
    if (dir === "Back") R.usedBack = true;
    await press(dir, R.via);
    await settle();
    R.steps++;
    const o = observe();
    if (JSON.stringify(ctx()) !== ctx0) {   // the key left the screen (Up on a game page goes back): try the opposite key once to come back
      for (const k of [OPP[dir], "Back"].filter(Boolean)) { if (JSON.stringify(ctx()) === ctx0) break; await press(k, R.via); await settle(); await sleep(300); }
      if (JSON.stringify(ctx()) !== ctx0) { R.exits.push(from.id + "|" + dir); R.done = true; return null; }   // leaves for good (Up on a game page is Back): the next run avoids this key
      const o2 = observe(); const n2 = recordNode(o2, 'return');
      return { n: n2, moved: false, scrolled: false, exited: true, back: n2 };
    }
    const moved = o.id !== from.id || (o.el && from.el && o.el !== from.el && nodeId(o.el) !== from.id);
    const scrolled = (before !== scrollSig(R.sc) || top0 !== window.scrollY);
    const n = recordNode(o, dir, !moved && scrolled);   // the arrow only scrolled the content past the focus: browsing, the focus may leave the view
    if (!moved && o.multi && !from.multiSeen) { from.multiSeen = true; R.issues.push({ kind: 'multi', node: from, msg: `${o.multi.split(' | ').length} focus marks at once: ${o.multi}` }); }
    return { n, moved, scrolled };
  }
  function pathTo(from, targetPred) {   // BFS over the observed edges
    const prev = new Map([[from.id, null]]);
    const q = [from];
    while (q.length) {
      const c = q.shift();
      if (targetPred(c) && c !== from) { const out = []; for (let x = c; prev.get(x.id); x = prev.get(x.id).n) out.unshift(prev.get(x.id).d); return out; }
      for (const d of DIRS) { const id = c.edges[d] ?? c.before?.[d]; if (id && id !== c.id && !prev.has(id)) { prev.set(id, { n: c, d }); q.push(R.nodes.get(id)); } }
    }
    return null;
  }
  const untried = (n) => DIRS.filter((d) => !(d in n.edges) && !R.avoid.has(n.id + "|" + d));

  async function reachStart(opts) {
    const o = Object.assign({ via: 'kbd', maxSteps: 900, budgetMs: 100000 }, opts || {});
    if (o.via === 'pad') enablePad();
    document.documentElement.classList.add('kbd');
    R = { o, via: o.via, nodes: new Map(), issues: [], steps: 0, t0: performance.now(), ctx0: ctx(), entry: null, cur: null, aborted: '', done: false, sc: [], acts: actionables(), idle: 0, avoid: new Set(o.avoid || []), exits: [] };
    R.sc = scrollers().map((s) => ({ ...s, min: s.el.scrollTop, max: s.el.scrollTop, minX: s.el.scrollLeft, maxX: s.el.scrollLeft }));
    R.scAll = R.sc.map((s) => ({ el: s.el, y: s.y, x: s.x, oy: s.oy, ox: s.ox, topY: s.el.scrollHeight - s.el.clientHeight, topX: s.el.scrollWidth - s.el.clientWidth }));
    await settle();
    let ob = observe();
    for (let i = 0; !ob.el && i < 20; i++) {   // no focus yet (the first press only wakes the keyboard mode, a slow screen is still loading): try the arrows until something is focused
      await press(['Down', 'Right', 'Down', 'Up'][i % 4], R.via); await settle(); await sleep(i > 3 ? 700 : 150); ob = observe();
    }
    if (!ob.el) { R.issues.push({ kind: 'entry', msg: 'no element can be focused with the arrows (no entry focus)' }); R.done = true; return; }
    R.entry = recordNode(ob, 'entry');
    R.cur = R.entry;
  }
  /** The walk gives up deep in a long list: up out of it and along the bar at the top, as a person would, before anything there counts as unreachable. */
  async function toTheTop() {
    for (const [d, most] of [['Up', 80], ['Right', 14], ['Left', 28]]) {
      for (let i = 0, still = 0; i < most && still < 2; i++) {
        const from = R.cur;
        if (R.avoid.has(from.id + '|' + d)) break;
        const r = await go(from, d);
        if (!r || r.exited) return;
        if (!(d in from.edges)) from.edges[d] = r.n.id;
        still = r.moved || r.scrolled ? 0 : still + 1;
        R.cur = r.n;
      }
    }
  }
  /** Runs up to `ms` of the exploration; true when it is finished. */
  async function reachStep(ms) {
    const t0 = performance.now();
    while (!R.done && performance.now() - t0 < ms) {
      if (R.steps > R.o.maxSteps || performance.now() - R.t0 > R.o.budgetMs) { R.done = R.cut = true; R.issues.push({ kind: 'limit', msg: `exploration stopped after ${R.steps} steps (${R.nodes.size} nodes): the graph is too big or keeps changing` }); break; }
      const cur = R.cur;
      let d = untried(cur)[0], rand = false;
      if (!d && R.idle >= 6) { d = R.steps % 5 === 4 && !R.avoid.has(cur.id + "|Back") ? "Back" : DIRS[R.steps % 4]; rand = true;  /* Back too: a page of a list is left that way */ if (++R.idle > 160) { await toTheTop(); R.done = R.cut = true; R.issues.push({ kind: "limit", msg: "the exploration cannot get back to the places it still wants to try (navigation depends on history): stopped with " + R.nodes.size + " nodes" }); break; } }   // the way back is not repeatable: wander until a node with something to try turns up
      if (!d) {   // all four tried here: walk to the nearest node that still has something to try
        const path = pathTo(cur, (n) => untried(n).length > 0);
        if (!path) {
          // no key did anything here: a slow machine may still have been drawing. Pressed once more after a pause, and only then it is a trap
          if (!cur.again && DIRS.every((x) => cur.edges[x] == null || cur.edges[x] === cur.id)) { cur.again = true; cur.edges = {}; await sleep(1500); continue; }
          // what came while it walked (a later month, once an earlier one is open): the keys beside it were tried before it was there, so once more
          const late = R.late ? [] : actionables().filter((e) => !R.acts.includes(e) && !R.nodes.has(nodeId(e)));
          const beside = late.flatMap((e) => [...e.parentElement.children]).map((e) => R.nodes.get(nodeId(e))).filter(Boolean);
          if (beside.length) { R.late = true; for (const n of beside) { n.before = n.edges; n.edges = {}; } continue; }
          R.done = true; break;
        }
        let at = cur, _ok = true;
        for (const step of path) {
          const r = await go(at, step);
          if (!r) { R.done = true; _ok = false; break; }
          const expect = at.edges[step];
          if (r.n.id !== expect) { at = r.n; _ok = false; break; }   // the focus landed elsewhere (a list remembers its column, a carousel moved): replan from where we are
          at = r.n;
        }
        R.cur = at;
        R.idle++;
        continue;
      }
      if (!rand) R.idle = 0;
      // press this direction; while it only scrolls (focus stays, content moves) press again
      let r = await go(cur, d);
      if (!r) { R.done = true; break; }
      if (r.exited) { cur.edges[d] = cur.id; cur.exitEdge = true; R.cur = r.n; continue; }
      cur.edges[d] = r.moved ? r.n.id : cur.id;
      if (r.moved) { R.cur = r.n; if (!(OPP[d] in r.n.edges) && cur.id !== r.n.id) { /* the way back is explored when we get there */ } }
      else {
        cur.scrollEdge = cur.scrollEdge || {};
        let guard = 0;
        while (r && !r.moved && r.scrolled && guard++ < 40) { cur.scrollEdge[d] = true; r = await go(cur, d); if (r && r.moved) { cur.edges[d] = r.n.id; R.cur = r.n; } }
        if (!r) { R.done = true; break; }
        R.cur = r.moved ? r.n : cur;
      }
    }
    return R.done;
  }

  function reachReport() {
    const found = [];   // { sev, msg, el }
    const add = (sev, msg, el) => found.push({ sev, msg, el, exact: msg.startsWith("scroll container") });
    if (R.aborted) add('error', 'exploration aborted: ' + R.aborted);
    for (const i of R.issues) {
      if (i.kind === 'view') add('error', `focus on "${i.node.desc}" (${i.via}): the element ${i.msg}`, i.node.el);
      else if (i.kind === 'multi') add('error', `${i.node.desc}: ${i.msg}`, i.node.el);
      else add(i.kind === 'limit' ? 'warn' : 'error', i.msg);
    }
    const nodes = [...R.nodes.values()];
    // unreached actionable elements (the DOM may have been rebuilt meanwhile: compare by element, then by id)
    const reached = nodes.map((n) => n.el).filter(Boolean);
    const ids = new Set(nodes.map((n) => n.id));
    const sameCtx = JSON.stringify(ctx()) === JSON.stringify(R.ctx0);
    // a walk that was cut short judges only what was there from the start: what came while it walked, it may never have had the time for
    const now = sameCtx && !R.usedBack && !R.cut ? actionables() : [];   // after a Back the screen may show another mode (list instead of grid): only what was there at the start counts   // left on another layer (a menu the exploration opened): no verdict on what is there
    for (const e of sameCtx ? [...new Set([...R.acts, ...now])] : []) {
      if (!e.isConnected && !now.includes(e)) { if (ids.has(nodeId(e))) continue; }
      const hit = reached.some((f) => f === e || e.contains(f) || (f.contains(e) && f.querySelectorAll(REACH_SEL).length <= 1)) || ids.has(nodeId(e));
      if (!hit && e.isConnected && shown(e)) add('error', `not reachable with ${R.via === 'pad' ? 'the gamepad' : 'the keyboard'}: ${describe(e)}`, e);
    }
    // scroll containers: both ends must be shown
    for (const s of R.sc) {
      if (!s.el.isConnected) continue;
      const maxTop = s.el.scrollHeight - s.el.clientHeight, maxLeft = s.el.scrollWidth - s.el.clientWidth;
      if (s.y !== false && maxTop > 8 && s.max < maxTop - 8) add('error', `scroll container ${describe(s.el, false)}: the bottom is never shown (${Math.round(maxTop - s.max)}px of ${Math.round(maxTop)}px stay hidden; the arrows cannot scroll there)`, s.el);
      if (s.y !== false && maxTop > 8 && s.min > 8 && s.min > 0) add('warn', `scroll container ${describe(s.el, false)}: the top is never shown again (${Math.round(s.min)}px hidden)`, s.el);
      if (s.x !== false && maxLeft > 8 && s.maxX < maxLeft - 8 && s.el.querySelector(REACH_SEL)) add('error', `scroll container ${describe(s.el, false)}: the right end is never shown (${Math.round(maxLeft - s.maxX)}px hidden)`, s.el);
    }
    // traps: nodes from which the main strongly connected part of the graph cannot be reached again (the entry itself may be a one-way start)
    if (R.entry) {
      const fwd = new Map();
      for (const n of nodes) {
        const seen = new Set([n.id]), q = [n.id];
        while (q.length) { const c = R.nodes.get(q.shift()); for (const d of DIRS) { const t = c.edges[d]; if (t && !seen.has(t) && R.nodes.has(t)) { seen.add(t); q.push(t); } } }
        fwd.set(n.id, seen);
      }
      let main = new Set();
      for (const n of nodes) { const scc = new Set([...fwd.get(n.id)].filter((j) => fwd.get(j).has(n.id))); if (scc.size > main.size) main = scc; }
      const tried = (n) => DIRS.every((d) => n.edges[d] != null || R.avoid.has(n.id + '|' + d));
      const trapped = nodes.filter((n) => tried(n) && ![...fwd.get(n.id)].some((j) => main.has(j)));
      // what each arrow did there, and what a key may have slid out of view: a run on another system cannot be replayed by hand
      const keys = (n) => DIRS.map((d) => `${d} ${n.edges[d] == null ? (R.avoid.has(n.id + '|' + d) ? 'left the screen' : 'not tried') : n.edges[d] === n.id ? 'stayed' : 'to "' + R.nodes.get(n.edges[d])?.desc.slice(-30) + '"'}`).join(', ');
      const slid = [...layer().querySelectorAll('*')].filter((e) => e.scrollLeft > 0 || e.scrollTop > 0).slice(0, 4).map((e) => `${describe(e, false)} ${Math.round(e.scrollLeft)},${Math.round(e.scrollTop)}`);
      for (const n of trapped.slice(0, 6)) add('error', `focus trap: from "${n.desc}" no key leads back to the rest of the screen (${keys(n)}${slid.length ? '; scrolled: ' + slid.join(' | ') : ''})`, n.el);
      if (trapped.length > 6) add('error', `... and ${trapped.length - 6} more nodes without a way back`);
      for (const n of nodes) if (nodes.length > 1 && tried(n) && DIRS.every((d) => n.edges[d] === n.id || n.edges[d] == null) && !n.scrollEdge && !n.exitEdge) add('error', `dead end: no arrow leaves "${n.desc}"`, n.el);
    }
    return { found, nodes: nodes.length, steps: R.steps, ms: Math.round(performance.now() - R.t0) };
  }

  /** Called after the exploration: findings, JSON-safe. */
  function reachFinish(allow) {
    const rep = reachReport();
    const isAllowed = (el, exact) => el && el.isConnected && (allow || []).some((a) => (a.check === 'reach' || a.check === '*') && (el.matches(a.selector) || (!exact && el.closest(a.selector))));
    let suppressed = 0;
    const findings = [];
    for (const f of rep.found) {
      if (isAllowed(f.el, f.exact)) { suppressed++; continue; }
      findings.push({ check: 'reach', severity: f.sev, msg: f.msg, sel: f.el && f.el.isConnected ? describe(f.el) : '' });
    }
    return { exits: R.exits, findings: findings.slice(0, 60), suppressed, nodes: rep.nodes, steps: rep.steps, ms: rep.ms };
  }

  /** Back must leave an overlay / menu / sheet; returns what is still open after up to four presses. */
  async function reachBack(via) {
    const c0 = ctx();
    if (!c0.overlay && !c0.menu && !c0.sheet) return { applicable: false };
    for (let i = 0; i < 5; i++) {
      await press('Back', via); await settle(); await sleep(250);
      const c = ctx();
      if (!c.overlay && !c.menu && !c.sheet) return { applicable: true, presses: i + 1, left: '' };
    }
    return { applicable: true, presses: 5, left: JSON.stringify(ctx()) };
  }

  /** Gamepad right stick over scrollable lists: does it scroll anything (or move the focus)? */
  async function stickProbe() {
    enablePad();
    const sc = scrollers().filter((s) => s.y && s.oy !== 'visible');
    if (!sc.length) return { applicable: false };
    for (const s of sc) s.el.scrollTop = 0;
    await settle();
    const sig0 = scrollSig(sc) + '|' + observe().id + '|' + JSON.stringify(ctx());
    pad.axes[3] = 1;
    await sleep(420);
    pad.axes[3] = 0;
    await settle();
    const sig1 = scrollSig(sc) + '|' + observe().id + '|' + JSON.stringify(ctx());
    return { applicable: true, changed: sig0 !== sig1, list: sc.map((s) => describe(s.el, false)) };
  }
  /** Where the mouse wheel should be tried: the middle of every scroll container (topmost point that belongs to it). */
  function wheelTargets() {
    const out = [];
    for (const s of scrollers()) {
      if (!s.y) continue;
      s.el.scrollTop = 0;
      const r = s.el.getBoundingClientRect();
      const x = Math.max(r.left, 0) + (Math.min(r.right, innerWidth) - Math.max(r.left, 0)) / 2, y = Math.max(r.top, 0) + (Math.min(r.bottom, innerHeight) - Math.max(r.top, 0)) / 2;
      const hit = document.elementsFromPoint(x, y)[0];
      if (!hit || !(s.el === hit || s.el.contains(hit))) continue;
      const k = 'w' + out.length;
      s.el.dataset.e2eWheel = k;
      out.push({ k, x: Math.round(x), y: Math.round(y), desc: describe(s.el, false), oy: s.oy, ctx: JSON.stringify(ctx()), foc: observe().id });
    }
    return out;
  }
  function wheelCheck(k) {
    const el = document.querySelector(`[data-e2e-wheel="${k}"]`);
    if (!el) return { ok: true };
    const changed = el.scrollTop > 2;
    delete el.dataset.e2eWheel;
    return { ok: changed, ctx: JSON.stringify(ctx()), foc: observe().id };
  }

  Object.assign(window.__e2e, { reachStart, reachStep, reachFinish, reachBack, stickProbe, wheelTargets, wheelCheck, actionables, scrollers });
})();
