// Between the Library and a game page the tile's picture opens towards the middle of the window and dissolves into the page's art; Back is the
// same move reversed. A copy of the cover does it. Skipped with reduced motion, an unloaded cover or a tile that is off screen.
import { reducedMotion } from '../dom.js';

const EASE = 'cubic-bezier(.2, .8, .2, 1)';   // --ease
const DUR = 420, GROW = 1.7, TOWARDS = 0.35;

const onScreen = (r) => r.width > 8 && r.height > 8 && r.bottom > 0 && r.right > 0 && r.top < innerHeight && r.left < innerWidth;

/** Where the tile sits once its screen has settled: layout boxes only, because the screen is still sliding in. */
function restRect(el) {
  let x = 0, y = 0;
  for (let n = el; n; n = n.offsetParent) { x += n.offsetLeft - (n === el ? 0 : n.scrollLeft); y += n.offsetTop - (n === el ? 0 : n.scrollTop); }
  return { left: x, top: y, width: el.offsetWidth, height: el.offsetHeight, right: x + el.offsetWidth, bottom: y + el.offsetHeight };
}

function fly(tile, back) {
  const img = tile && tile.querySelector('img:not(.fit-bg)');
  if (!img || !img.complete || !img.naturalWidth || reducedMotion() || typeof img.animate !== 'function') return;
  const a = back ? restRect(img) : img.getBoundingClientRect();
  if (!onScreen(a)) return;
  const ghost = img.cloneNode();
  ghost.className = 'fly-ghost'; ghost.alt = '';
  Object.assign(ghost.style, { left: `${a.left}px`, top: `${a.top}px`, width: `${a.width}px`, height: `${a.height}px` });
  document.body.append(ghost);
  const dx = (innerWidth / 2 - a.left - a.width / 2) * TOWARDS, dy = (innerHeight / 2 - a.top - a.height / 2) * TOWARDS;
  const small = { transform: 'translate3d(0, 0, 0) scale(1)', opacity: 1 }, large = { transform: `translate3d(${dx}px, ${dy}px, 0) scale(${GROW})`, opacity: 0 };
  const done = () => ghost.remove();
  setTimeout(done, DUR + 200);   // a hidden window ends no animation
  ghost.animate(back ? [large, small] : [small, large], { duration: DUR, easing: EASE, fill: 'forwards' }).onfinish = done;
}

/** Runs `go` (which opens the game page) while the cover of `tile` opens into it. */
export function flyToPage(tile, go) { fly(tile, false); go(); }
/** Back from the page: the picture returns to its tile. */
export const landOnTile = (tile) => fly(tile, true);
