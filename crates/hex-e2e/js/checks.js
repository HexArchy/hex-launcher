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
    const ov = [...document.querySelectorAll('.overlay')].find((o) => !o.hidden);
    const menu = document.getElementById('menu');
    const sheet = document.getElementById('fsheet');
    return { screen: document.getElementById('app')?.dataset.screen || '', overlay: ov ? ov.id : '', menu: !!(menu && !menu.hidden), sheet: !!(sheet && !sheet.hidden && sheet.isConnected) };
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
  const cfg = { focus: '.focus, .is-focus, button.on, .menu-item.on, .st-row.on, .tr-row.on' };
  const LAYERS = ['#menu', '.osk', '.ask', '#fsheet', '.overlay'];
  /** The topmost thing the user can interact with: an open menu, keyboard, dialog, sheet or overlay; else the whole page. */
  const layer = () => { for (const s of LAYERS) { const el = [...document.querySelectorAll(s)].find((e) => !e.hidden && e.isConnected && shown(e) && e.children.length); if (el) return el; } return document.body; };
  function focusItems() {
    const cands = new Set();
    const top = layer();
    const ae = document.activeElement;
    if (ae && ae !== document.body && ae !== document.documentElement && shown(ae) && top.contains(ae)) cands.add(ae);
    const inZone = document.documentElement.classList.contains('in-zone');
    for (const el of top.querySelectorAll(cfg.focus)) {
      if (!shown(el) || el.closest('[inert]')) continue;
      // while a top zone holds the focus the content ring is switched off on purpose (css/home.css)
      if (inZone && el.matches('.tile.focus, .lcell.focus, .scard.focus, .sempty-btn.focus')) continue;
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
})();
