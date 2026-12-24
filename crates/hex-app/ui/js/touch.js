// A finger on the glass: long press = right click, a swipe up or down where the page itself does not scroll, a swipe from the left edge
// = Back, a tap a little beside a small button, and typing without a keyboard. Works on every screen through the handlers they have.
//  * A touch screen reports a finger as `pointerType: 'touch'`; lists that can scroll do so natively.
//  * Under gamescope (Steam Deck's Game Mode) a finger may arrive as the left mouse button, depending on Steam's touch setting. There
//    the mouse is treated as a finger too, and lists are dragged by script.
import { state, feature } from './state.js';
import { unitPx } from './scale.js';
import { openOsk, isOskOpen } from './parts/osk.js';

const HOLD_MS = 460;      // before the system's own long press (500 ms and later)
const SLACK = 10;         // px a resting finger wanders
const FRICTION = 0.0036;  // per ms, how a flicked list slows down
const reduced = () => document.documentElement.classList.contains('reduce-motion');
const gameMode = () => !feature('windowed');
export const isFinger = (e) => e.pointerType === 'touch' || (e.pointerType === 'mouse' && gameMode());

/** Things that use a drag or a hold themselves. */
const OWN = 'input, textarea, select, .cm-track, .vtrack, .vvol, .mv-stage, .osk, [role=slider]';
const BUTTONS = 'button:not([disabled]), input, textarea, a[href], [role=button], [role=slider], .lcell, .tile, .wtile';

/** The list under the finger. `auto` lists scroll by themselves under a real touch, so they are only wanted for the mouse of gamescope. */
function scrollerOf(target, finger) {
  for (let e = target; e && e.id !== 'app'; e = e.parentElement) {
    if (e.scrollHeight <= e.clientHeight + 4) continue;
    const o = getComputedStyle(e).overflowY;
    if (o === 'auto' || o === 'scroll') return { el: e, native: finger };
    if (e.classList.contains('pscroll')) return { el: e, native: false };   // the details of a game: moved by script only
  }
  return null;
}

/** nav: { back(), swipe(dir), layer() } from input.js; dir is 1 for "further down", like the wheel; the answer: may the same gesture go on?
 *  `layer`: a menu, a question or a PIN pad is open. A press beside it closes it, and that was all this finger had to do. */
export function mountTouch({ back, swipe, layer }) {
  let g = null, glide = 0, eatClick = 0, heldAt = -1e9;

  // The strip a swipe back starts in. An element of its own: the lists below would take the gesture for scrolling.
  const edge = document.createElement('i');
  edge.className = 'touch-edge';
  let ready = false;
  function arm() { if (!ready) { ready = true; document.getElementById('app').append(edge); document.documentElement.classList.add('touch'); } }
  if (gameMode()) arm();
  else if (navigator.maxTouchPoints > 0) document.getElementById('app').append(edge);   // the first touch of all may be a swipe back

  const stopGlide = () => { cancelAnimationFrame(glide); glide = 0; };
  const drop = () => { if (g) clearTimeout(g.timer); g = null; };

  function hold() {
    const s = g;
    if (!s || s.moved || !s.target.isConnected) return;
    s.held = true; heldAt = performance.now();
    eatClick = Infinity;   // until this finger has left the glass
    const ev = new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: s.x0, clientY: s.y0, button: 2 });
    if (s.target.dispatchEvent(ev)) s.target.closest('.st-row')?.querySelector('.st-more:not([hidden])')?.click();
  }

  window.addEventListener('pointerdown', (e) => {
    stopGlide();
    if (!isFinger(e) || e.button !== 0) return;
    if (e.pointerType === 'touch') arm();
    if (!e.isPrimary) { drop(); return; }   // a second finger: a pinch, not ours
    drop();
    eatClick = 0;
    if (e.target.closest(OWN)) return;
    const finger = e.pointerType === 'touch', s = scrollerOf(e.target, finger);
    g = { id: e.pointerId, target: e.target, x0: e.clientX, y0: e.clientY, y: e.clientY, edge: e.target === edge, over: layer(), scroll: s, moved: false, axis: '', steps: 0, held: false, track: [], timer: 0 };
    if (!g.edge) g.timer = setTimeout(hold, HOLD_MS);
  }, true);

  window.addEventListener('pointermove', (e) => {
    if (!g || e.pointerId !== g.id) return;
    const dx = e.clientX - g.x0, dy = e.clientY - g.y0;
    if (!g.moved) {
      if (Math.hypot(dx, dy) < SLACK) return;
      g.moved = true; clearTimeout(g.timer);
      g.axis = Math.abs(dy) > Math.abs(dx) ? 'y' : 'x';
    }
    if (g.held || g.edge || g.axis !== 'y') return;
    const s = g.scroll, d = e.clientY - g.y;
    g.y = e.clientY;
    if (s && !s.native) {
      const was = s.el.scrollTop;
      s.el.scrollTo({ top: was - d, behavior: 'instant' });
      if (s.el.scrollTop !== was) g.rolled = true;
      g.track.push([e.timeStamp, e.clientY]);
      while (g.track.length > 2 && e.timeStamp - g.track[0][0] > 110) g.track.shift();
    } else if (!s && !g.over) {
      // one step per thumb's breadth of travel: a long swipe goes over several rows, but only through one door
      const step = Math.trunc(dy / Math.max(90, innerHeight * .2));
      while (!g.done && g.steps !== step) { const dir = step < g.steps ? 1 : -1; g.steps -= dir; g.done = !swipe(dir); }
    }
  }, { capture: true, passive: true });

  function flick(s, v) {
    let last = performance.now();
    const tick = (now) => {
      const dt = Math.min(48, now - last), was = s.scrollTop;
      last = now;
      s.scrollTo({ top: was - v * dt, behavior: 'instant' });
      v *= Math.exp(-FRICTION * dt);
      glide = Math.abs(v) < .03 || s.scrollTop === was ? 0 : requestAnimationFrame(tick);
    };
    glide = requestAnimationFrame(tick);
  }

  window.addEventListener('pointerup', (e) => {
    if (!g || e.pointerId !== g.id) return;
    const s = g, dx = e.clientX - s.x0, dy = e.clientY - s.y0;
    drop();
    const closed = s.over && !layer();
    if (s.held) { eatClick = performance.now() + 400; return; }
    if (!s.moved) return;
    if (s.edge) { if (!closed && dx > innerWidth * .08 && dx > Math.abs(dy) * 1.5) back(); eatClick = performance.now() + 80; return; }
    if (s.axis !== 'y') return;
    eatClick = performance.now() + 80;   // a drag over a tile does not open it
    if (s.scroll && !s.scroll.native) {
      const a = s.track[0], b = s.track[s.track.length - 1], v = a && b[0] > a[0] ? (b[1] - a[1]) / (b[0] - a[0]) : 0;
      if (s.rolled) { if (!reduced() && Math.abs(v) > .2) flick(s.scroll.el, v); } else if (!s.over && Math.abs(dy) > 60) swipe(dy < 0 ? 1 : -1);   // already at its end
    } else if (!s.scroll && !s.over && !s.steps && Math.abs(dy) > Math.min(60, innerHeight * .08)) swipe(dy < 0 ? 1 : -1);
  }, true);
  window.addEventListener('pointercancel', (e) => { if (g && e.pointerId === g.id) { if (g.held) eatClick = performance.now() + 400; drop(); } }, true);
  // the browser's own long press would open the menu a second time
  window.addEventListener('contextmenu', (e) => {
    if (!e.isTrusted || !(e.pointerType === 'touch' || performance.now() - heldAt < 1500)) return;
    e.preventDefault(); e.stopImmediatePropagation();
  }, true);

  window.addEventListener('click', (e) => {
    if (!e.isTrusted) return;
    if (performance.now() < eatClick) { eatClick = 0; e.preventDefault(); e.stopImmediatePropagation(); return; }
    if (!isFinger(e) || e.detail === 0 || e.target.closest(BUTTONS)) return;
    const b = near(e.clientX, e.clientY);
    if (b) { e.preventDefault(); e.stopImmediatePropagation(); b.click(); }
  }, true);

  /** Small buttons keep their looks: a tap up to 1.6 mm beside one (7 inch screen) means it. */
  function near(x, y) {
    const r = 28 * unitPx();
    for (const f of [.55, 1]) for (const [a, c] of [[0, -1], [0, 1], [-1, 0], [1, 0], [-.7, -.7], [.7, -.7], [-.7, .7], [.7, .7]]) {
      const b = document.elementFromPoint(x + a * r * f, y + c * r * f)?.closest('button:not([disabled])');
      if (b && !b.matches('.osk-key')) return b;
    }
    return null;
  }

  // Game Mode has no keyboard that comes up for a text field by itself; with a real one connected the first key press ends this.
  const type = (e) => {
    const f = e.target;
    if (!gameMode() || state.input !== 'mouse' || isOskOpen() || !(f instanceof HTMLElement) || !f.matches('input:not([type]), input[type=text], input[type=search], input[type=url], textarea')) return;
    openOsk(f, { kind: f.inputMode === 'decimal' ? 'number' : f.inputMode === 'url' ? 'url' : 'text' });
  };
  document.addEventListener('focusin', type);
  document.addEventListener('click', type);
}
