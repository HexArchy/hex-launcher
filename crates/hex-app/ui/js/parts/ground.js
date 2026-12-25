// The dark ground of a page goes softly when the page is left. The page itself is gone at once, so without this the bright backdrop
// stood bare for a moment between two dark pages (Menu -> a page -> Back, a store page, the search): a flash at every step.
import { state, subscribe } from '../state.js';

const BRIGHT = ['home', 'page', 'wizard'];   // their ground is the backdrop itself; the setup has a curtain of its own
/** The page in front that brings a ground of its own, or null. */
export const groundOf = ({ overlay, screen }) => { const at = overlay || screen; return BRIGHT.includes(at) ? null : at; };
/** How the ground goes, from `on`, what the eye has of it now: under another dark page it waits until that one stands. */
export function going(on, dark, rises, still) {
  const ms = still ? 120 : dark ? 360 : 220, up = rises ? [{ opacity: 0 }, { opacity: on, offset: 50 / ms }] : [{ opacity: on }];   // a screen fades by itself, an overlay is gone
  return { ms, frames: [...up, ...(dark ? [{ opacity: on, offset: 0.66 }] : []), { opacity: 0 }] };
}

export function mountGround(el) {
  let last = groundOf(state), over = !!state.overlay, run = null;
  subscribe((keys) => {
    if (!keys.has('overlay') && !keys.has('screen')) return;
    const from = last, was = over, next = groundOf(state);
    last = next; over = !!state.overlay;
    if (!from || from === next || !was && !next) return;   // a screen that fades over the bright picture needs no help
    const now = run ? +getComputedStyle(el).opacity : 0, on = Math.max(now, +getComputedStyle(document.getElementById(from)).opacity);
    if (on < 0.05) return;
    if (run) run.cancel();
    const { ms, frames } = going(on, !!next, !was && !now, document.documentElement.classList.contains('reduce-motion'));
    el.className = 'ground g-' + from;
    el.hidden = false;
    const mine = run = el.animate(frames, { duration: ms, easing: 'linear' });
    mine.onfinish = () => { if (run === mine) { run = null; el.hidden = true; } };
  });
}
