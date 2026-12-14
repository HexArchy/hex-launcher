// A light parallax of the background: the art drifts a little against the mouse, or against the focused tile of the Home
// row with keyboard / gamepad (well under 1% of the window, slow ease). Uses the CSS `translate` property on the layers, so it
// adds to their own transform (fade-in drift, slow camera push). Off with reduced motion, under overlays and on the game page.
import { state, subscribe } from '../state.js';

const reduced = () => document.documentElement.classList.contains('reduce-motion');

export function mountParallax(bg) {
  if (!bg) return;
  let raf = 0, tx = 0, ty = 0;
  const apply = () => { raf = 0; bg.style.setProperty('--bgpx', `${tx.toFixed(1)}px`); bg.style.setProperty('--bgpy', `${ty.toFixed(1)}px`); };
  const queue = () => { if (!raf) raf = requestAnimationFrame(apply); };
  /** Point of interest in window coordinates: the art moves the other way, a touch. */
  function aim(x, y) {
    if (reduced() || state.overlay || state.screen === 'page') { tx = 0; ty = 0; } else {
      tx = -(x / innerWidth - 0.5) * innerWidth * 0.008;   // at most 0.4% / 0.25% of the window: inside the art's spare edge
      ty = -(y / innerHeight - 0.5) * innerHeight * 0.005;
    }
    queue();
  }
  window.addEventListener('pointermove', (e) => { if (e.pointerType === 'mouse') aim(e.clientX, e.clientY); }, { passive: true });
  subscribe((keys) => {
    // an overlay, the game page or reduced motion: the art goes back to rest
    if ((keys.has('settings') && reduced()) || ((keys.has('overlay') || keys.has('screen')) && (state.overlay || state.screen === 'page'))) aim(innerWidth / 2, innerHeight / 2);
    if (!keys.has('focusId') || state.screen !== 'home' || state.input === 'mouse') return;
    const t = document.querySelector('#home .tile.focus');
    if (t) { const r = t.getBoundingClientRect(); aim(r.left + r.width / 2, innerHeight / 2); }
  });
}
