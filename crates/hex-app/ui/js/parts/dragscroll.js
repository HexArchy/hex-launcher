// Click-and-drag for horizontal carousels (mouse / pen / touch), one helper for every row of the app.
//  * dragScroll(el):  a row that scrolls natively (overflow hidden, scrollLeft): drag moves it, letting go keeps it gliding (inertia).
//  * dragSteps(el, ...): a row that is moved by script (focus-driven tracks on Home): the drag turns into whole-tile steps, a fling adds a few more.
// A drag past a small threshold swallows the click that follows it, so letting go over a tile never opens it. Wheel, shift-wheel, keys and
// gamepad are untouched (this only adds pointer handlers). Vertical movement wins when it comes first, so the page still scrolls.
const THRESHOLD = 6;        // px of travel before a press becomes a drag
const FRICTION = 0.0042;    // per ms, exponential decay of the glide
const MIN_V = 0.03;         // px/ms: the glide stops below this
const reduced = () => document.documentElement.classList.contains('reduce-motion');

/** Swallow the click that ends a drag (capture phase, so no tile handler sees it). */
function guardClick(el, wasDrag) {
  el.addEventListener('click', (e) => {
    if (!wasDrag()) return;
    e.stopPropagation(); e.preventDefault();
  }, true);
}

function track(el, { onStart, onMove, onEnd }) {
  let id = null, x0 = 0, y0 = 0, lastX = 0, dragging = false, dead = false, samples = [], justDragged = false, clearT = 0;
  const wasDrag = () => justDragged;
  guardClick(el, wasDrag);
  el.addEventListener('pointerdown', (e) => {
    if (e.button !== 0 || (e.pointerType === 'mouse' && e.buttons !== 1) || e.target.closest('input, textarea, select')) return;
    id = e.pointerId; x0 = lastX = e.clientX; y0 = e.clientY; dragging = false; dead = false; samples = [{ t: e.timeStamp, x: e.clientX }];
    justDragged = false; clearTimeout(clearT);
    onStart && onStart();
  });
  el.addEventListener('pointermove', (e) => {
    if (e.pointerId !== id || dead) return;
    const dx = e.clientX - x0, dy = e.clientY - y0;
    if (!dragging) {
      if (Math.abs(dy) > THRESHOLD && Math.abs(dy) > Math.abs(dx)) { dead = true; return; }   // a vertical gesture: leave it to the page
      if (Math.abs(dx) < THRESHOLD) return;
      dragging = true;
      try { el.setPointerCapture(id); } catch (err) { /* pointer gone */ }
      el.classList.add('dragging');
    }
    e.preventDefault();
    samples.push({ t: e.timeStamp, x: e.clientX });
    while (samples.length > 2 && e.timeStamp - samples[0].t > 120) samples.shift();
    onMove(e.clientX - lastX, e.clientX - x0);
    lastX = e.clientX;
  });
  const finish = (e) => {
    if (e.pointerId !== id) return;
    id = null;
    if (!dragging) return;
    dragging = false;
    el.classList.remove('dragging');
    try { el.releasePointerCapture(e.pointerId); } catch (err) { /* released */ }
    justDragged = true; clearT = setTimeout(() => { justDragged = false; }, 60);   // the click event comes right after pointerup
    const a = samples[0], b = samples[samples.length - 1];
    const v = a && b && b.t > a.t ? (b.x - a.x) / (b.t - a.t) : 0;   // px/ms, signed like the pointer
    onEnd(v);
  };
  el.addEventListener('pointerup', finish);
  el.addEventListener('pointercancel', finish);
  el.addEventListener('lostpointercapture', finish);
  el.addEventListener('dragstart', (e) => e.preventDefault());   // no ghost image of a picture / link
}

/** A natively scrolled row; returns `el`. `onStart` / `onEnd` (optional) run when a drag begins / when it and its glide are over (e.g. to move the focus to what is in view). */
export function dragScroll(el, { onStart, onEnd } = {}) {
  if (!el || el._drag) return el;
  el._drag = true;
  let raf = 0;
  const stop = () => { cancelAnimationFrame(raf); raf = 0; };
  const set = (x) => el.scrollTo({ left: x, behavior: 'instant' });
  track(el, {
    onStart: () => { stop(); onStart && onStart(); },
    onMove: (d) => set(el.scrollLeft - d),
    onEnd: (v) => {
      if (reduced() || Math.abs(v) < MIN_V * 4) { onEnd && onEnd(); return; }
      let vel = -v, last = performance.now();
      const tick = (now) => {
        const dt = Math.min(48, now - last); last = now;
        const before = el.scrollLeft;
        set(before + vel * dt);
        vel *= Math.exp(-FRICTION * dt);
        if (Math.abs(vel) < MIN_V || el.scrollLeft === before) { raf = 0; onEnd && onEnd(); return; }
        raf = requestAnimationFrame(tick);
      };
      raf = requestAnimationFrame(tick);
    },
  });
  // the wheel / keys / a new press stop a running glide at once
  el.addEventListener('wheel', stop, { passive: true });
  return el;
}

/**
 * A row moved by script. `pitch()` is the width of one tile in px; `step(d)` moves the row by d tiles (+1 = the next ones come in from the right,
 * like a press of the right arrow). Drag left = +1 per pitch travelled; a fling adds up to `maxFling` more.
 */
export function dragSteps(el, { pitch, step, maxFling = 6 }) {
  if (!el || el._drag) return;
  el._drag = true;
  let acc = 0;
  track(el, {
    onStart: () => { acc = 0; },
    onMove: (d) => {
      acc -= d;
      const p = Math.max(20, pitch());
      while (Math.abs(acc) >= p) { const s = acc > 0 ? 1 : -1; acc -= s * p; step(s); }
    },
    onEnd: (v) => {
      acc = 0;
      if (reduced()) return;
      const n = Math.min(maxFling, Math.round(Math.abs(v) * 260 / Math.max(20, pitch())));
      const s = v < 0 ? 1 : -1;
      for (let i = 1; i <= n; i++) setTimeout(() => step(s), i * 90);
    },
  });
}
