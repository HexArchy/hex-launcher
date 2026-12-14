// Tiles of a screen that just opened come in one after another (a short rise and fade), only those on screen, at most 24.
// The animations add to the tile's own transform and end on its own opacity, so focus scale and dimming stay intact.
import { unitPx } from '../scale.js';

const SEL = '.lcell, .tile, .scard';
const EASE = 'cubic-bezier(.2, .8, .2, 1)';   // same as --ease

export function staggerIn(root) {
  const cl = document.documentElement.classList;
  if (!root || cl.contains('reduce-motion') || cl.contains('quiet') || cl.contains('lite')) return;
  // library and store already rise as a whole: their tiles only fade in
  const lift = !root.classList.contains('library') && !root.classList.contains('store');
  const rise = Math.round(18 * unitPx());
  const items = [...root.querySelectorAll(SEL)].filter((el) => {
    const r = el.getBoundingClientRect();
    return r.width > 0 && r.bottom > 0 && r.top < innerHeight && r.right > 0 && r.left < innerWidth;
  }).slice(0, 24);
  items.forEach((el, i) => {
    if (typeof el.animate !== 'function') return;
    const timing = { duration: 380, delay: Math.min(i, 16) * 30, easing: EASE, fill: 'backwards' };
    if (lift) el.animate([{ transform: `translate3d(0, ${rise}px, 0)`, composite: 'add' }, {}], timing);
    el.animate([{ opacity: 0 }, {}], timing);
  });
}
