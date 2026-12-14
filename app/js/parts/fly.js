// A tile flies into the game page: a copy of its cover moves from the tile to where the page shows the game's logo and fades
// out there while the page's own entrance fades the logo in (FLIP: first rect, last rect, then one transform + opacity animation). Nothing else moves,
// the screens keep their own transitions. Skipped with reduced motion, an unloaded cover or a tile that is off screen.

const EASE = 'cubic-bezier(.2, .8, .2, 1)';   // --ease
const DUR = 520;
const reduced = () => document.documentElement.classList.contains('reduce-motion');

/** Where an element sits once everything has settled: layout boxes only, no transforms (the page is still sliding in and its
 *  logo still rising while we measure, so the visual rect would be a moving target). */
function restRect(el) {
  let x = 0, y = 0;
  for (let n = el; n; n = n.offsetParent) { x += n.offsetLeft - (n === el ? 0 : n.scrollLeft); y += n.offsetTop - (n === el ? 0 : n.scrollTop); }
  return { left: x, top: y, width: el.offsetWidth, height: el.offsetHeight, right: x + el.offsetWidth, bottom: y + el.offsetHeight };
}

function onScreen(r) {
  return r.width > 8 && r.height > 8 && r.bottom > 0 && r.right > 0 && r.top < innerHeight && r.left < innerWidth;
}

/** Where the page shows the game: its logo, or the typographic title, or (still loading) the logo block. */
function target() {
  const page = document.getElementById('page');
  if (!page || !page.classList.contains('active')) return null;
  const el = page.querySelector('.gart .logo') || page.querySelector('.gart .gtitle');   // the visible (cropped) logo box, not its full image
  return el ? { el, ready: true } : (page.querySelector('.gart') ? { el: page.querySelector('.gart'), ready: false } : null);
}

/** Run `go` (which opens the game page) with the cover of `tile` flying to the page's logo. */
export function flyToPage(tile, go) {
  const img = tile && tile.querySelector('img');
  // the cover when it is loaded, else the tile's face as it is (placeholder, title)
  const src = img && img.complete && img.naturalWidth ? img : tile && (tile.querySelector('.lface') || tile);
  const a = src && src.getBoundingClientRect();
  if (!src || reduced() || !onScreen(a) || typeof src.animate !== 'function') { go(); return; }
  const ghost = src.cloneNode(src !== img);
  ghost.querySelectorAll && ghost.querySelectorAll('[id]').forEach((e) => e.removeAttribute('id'));
  ghost.removeAttribute('id');
  if (src === img) { ghost.className = 'fly-ghost'; ghost.alt = ''; } else ghost.classList.add('fly-ghost');   // a cover drops its fade-in class
  Object.assign(ghost.style, { left: `${a.left}px`, top: `${a.top}px`, width: `${a.width}px`, height: `${a.height}px` });
  document.body.append(ghost);
  // never left behind: a hidden window runs no frames, and the flight may never start
  const done = () => ghost.remove();
  setTimeout(done, DUR + 700);
  go();
  const t0 = performance.now();
  // the logo is painted asynchronously (its bounds are measured first): wait a few frames for it, then fly to what is there
  const step = () => {
    const tg = target();
    if ((!tg || !tg.ready) && performance.now() - t0 < 260) { setTimeout(step, 16); return; }
    const b = tg && restRect(tg.el);
    if (!b || !onScreen(b)) { ghost.remove(); return; }
    // keep the cover's proportions: it lands centred on the logo, as large as the logo's box allows
    const s = Math.max(0.3, Math.min(b.width / a.width, b.height / a.height) || 1);
    const dx = b.left + b.width / 2 - (a.left + a.width / 2);
    const dy = b.top + b.height / 2 - (a.top + a.height / 2);
    const fly = ghost.animate(
      [
        { transform: 'translate3d(0, 0, 0) scale(1)', opacity: 1 },
        { transform: `translate3d(${dx * 0.8}px, ${dy * 0.8}px, 0) scale(${1 + (s - 1) * 0.8})`, opacity: 1, offset: 0.62 },
        { transform: `translate3d(${dx}px, ${dy}px, 0) scale(${s})`, opacity: 0 },
      ],
      { duration: DUR, easing: EASE, fill: 'forwards' },
    );
    fly.onfinish = done;
    fly.oncancel = done;
  };
  setTimeout(step, 16);
}
