// Injected into every page load by hex-perf (Page.addScriptToEvaluateOnNewDocument). Defines window.__perf.
// Only reads: frame pacing (rAF), long tasks, input-to-next-frame latency, animated properties, timers, DOM / image / layer statistics.
(() => {
  if (window.__perf) return;
  const now = () => performance.now();

  // ---- timers: count what is alive and what fires (the originals are kept; the page cannot tell)
  const T = { intervals: new Map(), timeouts: new Set(), fires: new Map(), rafReq: 0, rafLoopSince: 0 };
  const origin = () => { const s = (new Error().stack || '').split('\n').slice(3, 6).map((l) => l.replace(/^\s*at\s+/, '').replace(/https?:\/\/[^/]+\//, '')).filter((l) => !/perf\.js/.test(l)); return s[0] || '?'; };
  const _si = window.setInterval, _ci = window.clearInterval, _st = window.setTimeout, _ct = window.clearTimeout, _raf = window.requestAnimationFrame;
  const fire = (o) => T.fires.set(o, (T.fires.get(o) || 0) + 1);
  window.setInterval = function (fn, ms, ...a) {
    const o = origin(); let id;
    id = _si.call(window, typeof fn === 'function' ? function () { fire(o); return fn.apply(this, arguments); } : fn, ms, ...a);
    T.intervals.set(id, { ms: ms | 0, o }); return id;
  };
  window.clearInterval = (id) => { T.intervals.delete(id); return _ci.call(window, id); };
  window.setTimeout = function (fn, ms, ...a) {
    const o = origin(); let id;
    id = _st.call(window, typeof fn === 'function' ? function () { T.timeouts.delete(id); fire(o); return fn.apply(this, arguments); } : fn, ms, ...a);
    T.timeouts.add(id); return id;
  };
  window.clearTimeout = (id) => { T.timeouts.delete(id); return _ct.call(window, id); };
  window.requestAnimationFrame = function (cb) { T.rafReq++; return _raf.call(window, cb); };

  // ---- spy on the app's own opener: no trailer may ever leave the app by itself
  const external = [];
  const spy = () => {
    const ti = window.__TAURI_INTERNALS__;
    if (!ti || ti.__perfSpy || typeof ti.invoke !== 'function') return;
    const inv = ti.invoke.bind(ti);
    ti.invoke = (cmd, ...r) => { if (/open_external|shop_open_external|open_url/.test(cmd)) external.push({ cmd, at: now() }); return inv(cmd, ...r); };
    ti.__perfSpy = true;
  };
  _si.call(window, spy, 50);

  // ---- recorders
  let rec = null;
  const lt = [];
  try { new PerformanceObserver((l) => { for (const e of l.getEntries()) lt.push({ s: e.startTime, d: e.duration }); }).observe({ type: 'longtask', buffered: true }); } catch (_) { /* unsupported */ }
  const evt = [];
  try { new PerformanceObserver((l) => { for (const e of l.getEntries()) evt.push({ n: e.name, s: e.startTime, d: e.duration, delay: e.processingStart - e.startTime }); }).observe({ type: 'event', durationThreshold: 16, buffered: true }); } catch (_) { /* unsupported */ }
  const paints = {};
  try { new PerformanceObserver((l) => { for (const e of l.getEntries()) paints[e.name] = e.startTime; }).observe({ type: 'paint', buffered: true }); } catch (_) { /* unsupported */ }
  try { new PerformanceObserver((l) => { for (const e of l.getEntries()) paints.lcp = e.startTime; }).observe({ type: 'largest-contentful-paint', buffered: true }); } catch (_) { /* unsupported */ }

  // input -> first DOM change -> next frame (rAF + a message task after it = after the frame was produced)
  let pending = null;
  const lat = [];
  const mc = new MessageChannel();
  mc.port1.onmessage = (e) => { if (rec) lat.push(now() - e.data); };
  const afterFrame = (t0) => _raf.call(window, () => mc.port2.postMessage(t0));
  const markInput = (t0, kind) => { if (!pending) pending = { t0, at: now(), kind }; };
  for (const ev of ['keydown', 'pointerdown', 'wheel']) window.addEventListener(ev, (e) => { if (rec && !(ev === 'keydown' && e.repeat)) markInput(e.timeStamp || now(), ev); }, { capture: true, passive: true });
  // a wheel turn changes no DOM by itself: its visible answer is the scroll position, so the next scroll event closes it
  document.addEventListener('scroll', () => { if (pending && pending.kind === 'wheel') { const p = pending; pending = null; if (rec && now() - p.at < 600) afterFrame(p.t0); } }, { capture: true, passive: true });
  let mutBatches = 0;
  new MutationObserver(() => {
    mutBatches++;
    if (!pending) return;
    const p = pending; pending = null;
    if (rec && now() - p.at < 600) afterFrame(p.t0);
  }).observe(document, { subtree: true, childList: true, attributes: true });

  // ---- animated properties (compositor-only is the rule: transform, opacity)
  const SAFE = new Set(['transform', 'opacity', 'translate', 'scale', 'rotate', 'offset', 'easing', 'composite', 'computedOffset']);
  const animSeen = new Map();
  const auditAnims = () => {
    for (const a of document.getAnimations()) {
      let props, name;
      try {
        if (a.transitionProperty) { props = [a.transitionProperty]; name = 'transition:' + a.transitionProperty; }
        else { name = 'animation:' + (a.animationName || '?'); props = [...new Set((a.effect?.getKeyframes?.() || []).flatMap((k) => Object.keys(k)))]; }
      } catch (_) { continue; }
      const target = a.effect?.target;
      const sel = target ? (target.tagName.toLowerCase() + (target.className && typeof target.className === 'string' ? '.' + target.className.trim().split(/\s+/).slice(0, 2).join('.') : '')) : '?';
      const bad = props.filter((p) => !SAFE.has(p));
      const k = name + ' @ ' + sel;
      const cur = animSeen.get(k) || { name, sel, props, bad, n: 0, infinite: a.effect?.getComputedTiming?.().iterations === Infinity };
      cur.n++; animSeen.set(k, cur);
    }
  };

  const pct = (arr, p) => { if (!arr.length) return 0; const s = [...arr].sort((a, b) => a - b); return s[Math.min(s.length - 1, Math.floor((s.length - 1) * p))]; };
  const stats = (arr) => ({ n: arr.length, p50: +pct(arr, 0.5).toFixed(2), p95: +pct(arr, 0.95).toFixed(2), p99: +pct(arr, 0.99).toFixed(2), max: +(arr.length ? Math.max(...arr) : 0).toFixed(2) });

  const loop = (t) => {
    if (!rec) return;
    if (rec.last != null) { rec.dt.push(t - rec.last); if (t - rec.last > 25 && t - rec.last < 1000 && rec.slow.length < 12) rec.slow.push({ at: Math.round(now() - rec.t0), ms: Math.round(t - rec.last) }); }
    rec.last = t;
    _raf.call(window, loop);
  };
  let audit = 0;
  const begin = (label) => {
    lt.length = 0; evt.length = 0; lat.length = 0; animSeen.clear(); pending = null; external.length = 0;
    mutBatches = 0;
    rec = { label, t0: now(), dt: [], slow: [], last: null, fires0: new Map(T.fires), raf0: T.rafReq };
    _raf.call(window, loop);
    audit = _si.call(window, auditAnims, 120);
    return true;
  };
  const end = () => {
    if (!rec) return null;
    const r = rec; rec = null; _ci.call(window, audit);
    const dur = now() - r.t0;
    // the first dt after a long pause is not a frame time, drop dt > 1 s (page was idle / hidden)
    const dts = r.dt.filter((d) => d < 1000);
    const refresh = pct(dts, 0.5) || 16.7;
    const fires = []; for (const [o, n] of T.fires) { const d = n - (r.fires0.get(o) || 0); if (d > 0) fires.push({ o, n: d, perSec: +(d / (dur / 1000)).toFixed(2) }); }
    fires.sort((a, b) => b.n - a.n);
    return {
      label: r.label, ms: Math.round(dur),
      frames: { ...stats(dts), refreshMs: +refresh.toFixed(2), hz: +(1000 / refresh).toFixed(1), over16_7: dts.filter((d) => d > 16.7).length, over33: dts.filter((d) => d > 33.4).length, over50: dts.filter((d) => d > 50).length, missed: dts.filter((d) => d > refresh * 1.5).length },
      longTasks: lt.filter((e) => e.s >= r.t0).map((e) => ({ at: Math.round(e.s - r.t0), ms: Math.round(e.d) })).slice(0, 20),
      inputLatency: stats(lat),
      eventTiming: stats(evt.filter((e) => e.s >= r.t0).map((e) => e.d)),
      animations: [...animSeen.values()].map((a) => ({ name: a.name, sel: a.sel, props: a.props.filter((p) => !['offset', 'easing', 'composite', 'computedOffset'].includes(p)), bad: a.bad.filter((p) => !SAFE.has(p)), infinite: a.infinite })).slice(0, 40),
      slowFrames: r.slow, mutBatches, focus: focusText(),
      timerFires: fires.slice(0, 8), rafPerSec: +((T.rafReq - r.raf0) / (dur / 1000)).toFixed(1),
      external: external.slice(),
    };
  };

  // ---- fake gamepad (same idea as hex-e2e): the real polling code of input.js reads navigator.getGamepads()
  const pad = { id: 'hex-perf pad', index: 0, connected: true, mapping: 'standard', timestamp: 0, axes: [0, 0, 0, 0], buttons: Array.from({ length: 17 }, () => ({ pressed: false, touched: false, value: 0 })) };
  let padOn = false;
  const enablePad = () => { if (padOn) return true; padOn = true; navigator.getGamepads = () => [pad]; window.dispatchEvent(new Event('gamepadconnected')); return true; };
  const padSet = (i, down) => { if (down && rec) markInput(now()); pad.buttons[i].pressed = down; pad.buttons[i].value = down ? 1 : 0; return true; };

  // ---- one-shot statistics
  const snapshot = () => {
    const all = document.getElementsByTagName('*');
    const imgs = [...document.images];
    const dpr = window.devicePixelRatio || 1;
    let decoded = 0, over = [];
    for (const im of imgs) {
      if (!im.complete || !im.naturalWidth) continue;
      const r = im.getBoundingClientRect();
      const px = im.naturalWidth * im.naturalHeight;
      decoded += px * 4;
      const shown = Math.max(1, r.width * dpr) * Math.max(1, r.height * dpr);
      if (r.width > 0 && px / shown > 2.5) over.push({ src: decodeURIComponent((im.currentSrc || '').split('/').pop()).slice(-60), nat: `${im.naturalWidth}x${im.naturalHeight}`, box: `${Math.round(r.width * dpr)}x${Math.round(r.height * dpr)}`, ratio: +(px / shown).toFixed(1), mb: +(px * 4 / 1048576).toFixed(1) });
    }
    over.sort((a, b) => b.mb - a.mb);
    let wc = 0; const wcSel = {}; let bg = 0;
    for (const el of all) {
      const cs = getComputedStyle(el);
      if (cs.willChange && cs.willChange !== 'auto') { wc++; const k = el.tagName.toLowerCase() + '.' + (typeof el.className === 'string' ? el.className.trim().split(/\s+/)[0] : ''); wcSel[k] = (wcSel[k] || 0) + 1; }
      if (cs.backgroundImage && cs.backgroundImage !== 'none' && cs.backgroundImage.includes('url(')) bg++;
    }
    const m = performance.memory || {};
    return {
      nodes: all.length, imgs: imgs.length, imgsDecodedMB: +(decoded / 1048576).toFixed(1), oversize: over.length, oversizeMB: +over.reduce((s, o) => s + o.mb, 0).toFixed(1), oversizeTop: over.slice(0, 5), bgImages: bg,
      willChange: wc, willChangeTop: Object.entries(wcSel).sort((a, b) => b[1] - a[1]).slice(0, 6),
      heapMB: +((m.usedJSHeapSize || 0) / 1048576).toFixed(1),
      intervals: [...T.intervals.values()].map((v) => `${v.ms}ms ${v.o}`).slice(0, 20), intervalCount: T.intervals.size, timeoutCount: T.timeouts.size,
      runningAnims: document.getAnimations().filter((a) => a.playState === 'running').length,
      runningInfinite: document.getAnimations().filter((a) => a.playState === 'running' && a.effect?.getComputedTiming?.().iterations === Infinity).map((a) => (a.animationName || a.transitionProperty || '?')).slice(0, 10),
      videos: document.getElementsByTagName('video').length, iframes: document.getElementsByTagName('iframe').length, canvases: document.getElementsByTagName('canvas').length,
      visibility: document.visibilityState,
    };
  };

  const focusText = () => { const e = document.querySelector('.is-focus, .focused') || document.activeElement; return e ? ((e.getAttribute && e.getAttribute('aria-label')) || e.textContent || e.className || e.tagName).toString().trim().replace(/\s+/g, ' ').slice(0, 40) : ''; };
  // refresh rate: median rAF interval over `n` frames with nothing else going on
  const refresh = (n = 90) => new Promise((res) => { const d = []; let last = null; const f = (t) => { if (last != null) d.push(t - last); last = t; if (d.length < n) _raf.call(window, f); else res({ refreshMs: +pct(d, 0.5).toFixed(2), hz: +(1000 / pct(d, 0.5)).toFixed(1), p95: +pct(d, 0.95).toFixed(2) }); }; _raf.call(window, f); });
  const idleProbe = (ms) => new Promise((res) => {
    const f0 = new Map(T.fires), r0 = T.rafReq, t0 = now();
    _st.call(window, () => {
      const dur = now() - t0, fires = [];
      for (const [o, n] of T.fires) { const d = n - (f0.get(o) || 0); if (d > 0) fires.push({ o, perSec: +(d / (dur / 1000)).toFixed(2) }); }
      res({ rafPerSec: +((T.rafReq - r0) / (dur / 1000)).toFixed(2), timerFires: fires.sort((a, b) => b.perSec - a.perSec).slice(0, 8) });
    }, ms);
  });

  /** `prep` returns the step to time: ms from its start to the end of the next frame. */
  const step = async (prep) => {
    const run = await prep(), t0 = now();
    run();
    return new Promise((res) => { const c = new MessageChannel(); c.port1.onmessage = () => res(+(now() - t0).toFixed(1)); _raf.call(window, () => c.port2.postMessage(0)); });
  };

  window.__perf = { step, focusText, begin, end, snapshot, refresh, idleProbe, enablePad, padSet, paints: () => ({ ...paints }), nav: () => { const n = performance.getEntriesByType('navigation')[0]; return n ? { dcl: n.domContentLoadedEventEnd, load: n.loadEventEnd } : {}; }, external: () => external.slice(), now };
})();
