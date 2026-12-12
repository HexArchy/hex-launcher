// Full-bleed hero art of the focused game, crossfaded (450 ms) with a very slow 1.06 -> 1.0 settle.
// Each layer carries its own scrims tinted with a very dark version of the art's dominant colour.
import { h } from '../dom.js';
import { imgUrl } from '../ipc.js';
import { state, gameById, subscribe, SPECIAL_LIB, homeGames } from '../state.js';
import { storeBackdrop } from '../shop.js';
import { debounce } from '../util.js';
import { pickHero, loadImg, analyze, focusPos } from '../parts/art.js';
import { defaultTint } from '../theme.js';


export function mountBackground(root) {
  let key = null, gen = 0;
  const app = document.getElementById('app');
  // custom wallpaper: a layer under the art; with one set, only the game page shows art (everything else keeps the wallpaper)
  const wall = h('div', { class: 'bg-wall' });
  root.prepend(wall);
  const wallpaper = () => state.settings.wallpaper || null;
  function syncWall() {
    const w = wallpaper();
    wall.style.backgroundImage = w ? `url("${imgUrl(w)}")` : '';
    document.documentElement.toggleAttribute('data-wall', !!w);
  }

  function target() {
    let id = null;
    if (wallpaper() && state.screen !== 'page') return null;
    if (state.screen === 'store' || state.screen === 'storepage') return storeBackdrop();
    if (state.screen === 'page') id = state.pageId;
    else if (state.screen === 'library') id = state.libFocusId || state.lastGameId;
    else id = state.focusId === SPECIAL_LIB ? (state.lastGameId || (homeGames()[0] || {}).id) : state.focusId;
    return id ? gameById(id) : null;
  }

  const scrims = () => [h('i', { class: 'scrim s-left' }), h('i', { class: 'scrim s-top' }), h('i', { class: 'scrim s-bottom' })];

  async function show(game) {
    const path = game ? pickHero(game) : null;
    const heroSrc = imgUrl(path);
    const coverSrc = game ? imgUrl(game.cover) : null;
    const k = game ? `${game.id}|${heroSrc}|${coverSrc}|${innerWidth}` : '';
    if (k === key) return;
    key = k;
    const my = ++gen;
    const layer = h('div', { class: 'bg-layer' });
    const finish = (tint) => {
      if (my !== gen) return;
      layer.style.setProperty('--tint', tint);
      layer.append(...scrims());
      root.append(layer);
      app.style.setProperty('--tint', tint);
      void layer.offsetWidth;   // commit opacity 0 so the fade-in transition runs
      layer.classList.add('in');
      setTimeout(() => { for (const c of [...root.children]) if (c !== layer && c !== wall) c.remove(); }, 520);
    };
    const fallback = () => {
      layer.classList.add('plain');
      if (coverSrc && state.screen !== 'store' && state.screen !== 'storepage') {   // store art has no portrait cover: no floating tile on the store screens
        const c = h('img', { class: 'cover-only', alt: '', draggable: 'false' });
        c.onerror = () => c.remove();
        c.src = coverSrc;
        layer.append(c);
      }
      finish(defaultTint());
    };
    if (!heroSrc) return fallback();
    let img;
    try { img = await loadImg(heroSrc); } catch { if (my === gen) fallback(); return; }
    if (my !== gen) return;
    img.className = 'hero';
    img.alt = ''; img.draggable = false;
    const a = analyze(img, 'h:' + heroSrc);
    // horizontal crop of a wide hero: keep the most detailed part of the visible window, never zoom beyond cover
    const ia = img.naturalWidth / img.naturalHeight, va = innerWidth / innerHeight;
    const px = ia > va && a ? focusPos(a.p[0], va / ia, 50, 35, 65) : 50;
    // a tall picture in a wide window: keep the top (heads) in view, the cut falls on the lower part
    const py = ia < va && a ? focusPos(a.p[1], ia / va, 30, 0, 22) : 40;
    img.style.objectPosition = `${px}% ${py}%`;
    img.style.transformOrigin = `${Math.max(30, Math.min(70, px))}% 45%`;
    layer.append(img);
    if (img.decode) await img.decode().catch(() => {});
    finish(a ? a.tint : defaultTint());
  }

  // nothing is shown until start(): boot sets the library, the route and the focus first, so the first layer is the real hero (not an empty one that a later update races with)
  let started = false;
  const update = debounce(() => { if (started) show(target()); }, 80);
  subscribe((keys) => {
    if (keys.has('settings')) { syncWall(); update(); }
    if (keys.has('focusId') || keys.has('backdrop') || keys.has('screen') || keys.has('pageId') || keys.has('libFocusId') || keys.has('libVer') || keys.has('lastGameId')) update();
  });
  window.addEventListener('resize', debounce(() => { if (started) show(target()); }, 300));
  syncWall();
  return { start() { started = true; syncWall(); show(target()); } };
}
