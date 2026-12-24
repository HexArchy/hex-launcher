// Light parallax of the background: the art drifts a little against the mouse, or against the focused Home tile with
// keyboard / gamepad. It uses the CSS `translate` property, so it adds to the layers' own transform. Off with reduced
// motion, under overlays and on the game page.
import { state, subscribe } from '../state.js';
import { debounce } from '../util.js';

const reduced = () => document.documentElement.classList.contains('reduce-motion');

export function mountParallax(bg) {
  if (!bg) return;
  let raf = 0, tx = 0, ty = 0;
  const apply = () => { raf = 0; bg.style.setProperty('--bgpx', `${tx.toFixed(1)}px`); bg.style.setProperty('--bgpy', `${ty.toFixed(1)}px`); };
  const queue = () => { if (!raf) raf = requestAnimationFrame(apply); };
  /** Point of interest in window coordinates: the art moves the other way, a touch. */
  function aim(x, y) {
    if (reduced() || state.overlay || state.screen === 'page') { tx = 0; ty = 0; } else {
      tx = -(x / innerWidth - 0.5) * innerWidth * 0.008;   // at most 0.4% / 0.25% of the window, inside the art's spare edge
      ty = -(y / innerHeight - 0.5) * innerHeight * 0.005;
    }
    queue();
  }
  // once the arrow rests: under a held one the tile stands still and the row passes, and a picture that moves is drawn anew for every frame
  const toTile = debounce(() => {
    if (state.screen !== 'home' || state.overlay) return;
    const t = document.querySelector('#home .tile.focus');
    if (t) { const r = t.getBoundingClientRect(); aim(r.left + r.width / 2, innerHeight / 2); }
  }, 170);
  window.addEventListener('pointermove', (e) => { if (e.pointerType === 'mouse' && state.screen === 'home') aim(e.clientX, e.clientY); }, { passive: true });
  subscribe((keys) => {
    // back to rest under an overlay, on the game page or with reduced motion
    if ((keys.has('settings') && reduced()) || ((keys.has('overlay') || keys.has('screen')) && (state.overlay || state.screen === 'page'))) aim(innerWidth / 2, innerHeight / 2);
    if (!keys.has('focusId') || state.screen !== 'home' || state.input === 'mouse') return;
    toTile();
  });
}
