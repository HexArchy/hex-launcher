// Full-bleed hero art of the focused game, crossfaded (640 ms, with a slight parallax drift) with a very slow 1.06 -> 1.0 settle.
// Each layer carries its own scrims tinted with a very dark version of the art's dominant colour.
// Staying on one game rotates its backdrop through the good pictures it has (its other key art, full-size Steam screenshots),
// one every ROTATE_MS, never with reduced motion, a running game or a hidden window; weak pictures are skipped after loading.
import { h } from '../dom.js';
import { imgUrl } from '../ipc.js';
import { state, gameById, subscribe, SPECIAL_LIB, homeGames } from '../state.js';
import { api } from '../ipc.js';
import { lang } from '../i18n.js';
import { storeBackdrop } from '../shop.js';
import { debounce } from '../util.js';
import { pickHero, loadImg, analyze, focusPos, devW, rotationArt } from '../parts/art.js';
import { defaultTint } from '../theme.js';


// calm, console-like: the first change after a while on the game, then a slow dissolve every ROTATE_MS (2.4 s, no slide)
const ROTATE_FIRST_MS = 12000, ROTATE_MS = 15000, DISSOLVE_MS = 2000;
/** Good enough for a full-window backdrop: wide (not a portrait or a strip), big enough not to look soft. */
const goodBackdrop = (img) => {
  const w = img.naturalWidth, hh = img.naturalHeight, r = w / hh;
  return w >= Math.min(1600, devW() * 0.7) && r >= 1.3 && r <= 2.8;
};

export function mountBackground(root) {
  let key = null, gen = 0, latest = null;
  let rot = { id: null, list: null, i: 0, timer: 0, src: null };
  const app = document.getElementById('app');
  // custom wallpaper: a layer under the art; with one set, only the game page shows art (everything else keeps the wallpaper)
  const wall = h('div', { class: 'bg-wall' });
  root.prepend(wall);
  const wallpaper = () => state.settings.wallpaper || null;
  function syncWall() {
    const w = wallpaper();
    wall.style.backgroundImage = w ? `url("${imgUrl(w, devW())}")` : '';
    document.documentElement.toggleAttribute('data-wall', !!w);
  }

  function target() {
    let id;
    if (wallpaper() && state.screen !== 'page') return null;
    if (state.screen === 'store' || state.screen === 'storepage') return storeBackdrop();
    if (state.screen === 'page') id = state.pageId;
    else if (state.screen === 'library') id = state.libFocusId || state.lastGameId;
    else id = state.focusId === SPECIAL_LIB ? (state.lastGameId || (homeGames()[0] || {}).id) : state.focusId;
    return id ? gameById(id) : null;
  }

  const scrims = () => [h('i', { class: 'scrim s-left' }), h('i', { class: 'scrim s-top' }), h('i', { class: 'scrim s-bottom' })];

  async function show(game, alt = null, slow = !!alt) {
    const path = game ? pickHero(game) : null;
    const heroSrc = alt || imgUrl(path, devW());
    const coverSrc = game ? imgUrl(game.cover, devW(0.35)) : null;
    const k = game ? `${game.id}|${heroSrc}|${coverSrc}|${imgUrl(game.square, devW())}|${state.screen === "store" || state.screen === "storepage"}|${innerWidth}` : '';
    if (k === key) return;
    key = k;
    const my = ++gen;
    const layer = h('div', { class: 'bg-layer' });
    const finish = (tint) => {
      if (my !== gen) return;
      layer.style.setProperty('--tint', tint);
      if (slow) layer.classList.add('dissolve');   // rotation: a long dissolve in place with a slow camera push, no parallax slide
      layer.append(...scrims());
      root.append(layer);
      latest = layer;
      app.style.setProperty('--tint', tint);
      void layer.offsetWidth;   // commit opacity 0 so the fade-in transition runs
      if (!slow) for (const c of [...root.children]) if (c !== layer && c !== wall) c.classList.add('out');   // the previous art drifts the other way under the fade (parallax)
      layer.classList.add('in');
      setTimeout(() => { for (const c of [...root.children]) if (c !== latest && c !== wall) c.remove(); layer.classList.add('rest'); }, slow ? DISSOLVE_MS + 150 : 760);   // the newest layer survives an older layer's timer
    };
    const fallback = async () => {
      const onStore = state.screen === 'store' || state.screen === 'storepage';   // store art has no portrait cover: no floating tile on the store screens
      const art = game ? (imgUrl(game.square, devW()) || coverSrc) : null;
      const floatSrc = !onStore ? (coverSrc || imgUrl(game && game.square, devW(0.35))) : null;
      let tint = null;
      if (art) {
        // no hero: a full-screen dimmed backdrop composed from the square or library art, so the screen never looks empty
        try {
          const b = await Promise.race([loadImg(art), new Promise((_, rej) => setTimeout(() => rej(new Error("timeout")), 4000))]);
          if (my !== gen) return;
          b.className = 'hero backfill'; b.alt = ''; b.draggable = false;
          const a = analyze(b, 'h:' + art);
          if (a) tint = a.tint;
          layer.append(b);
        } catch { /* fall through to the plain layer */ }
      }
      if (!layer.firstChild) layer.classList.add('plain');
      if (floatSrc) {
        const c = h('img', { class: 'cover-only', alt: '', draggable: 'false' });
        c.onerror = () => c.remove();
        c.src = floatSrc;
        layer.append(c);
      }
      finish(tint || defaultTint());
    };
    if (!heroSrc) return fallback();
    let img;
    // a missing file can leave the request pending: after 4 s the art is treated as absent
    try { img = await Promise.race([loadImg(heroSrc), new Promise((_, rej) => setTimeout(() => rej(new Error("timeout")), alt ? 8000 : 4000))]); } catch { if (alt) return false; if (my === gen) fallback(); return; }
    if (my !== gen) return;
    // a rotation picture that is weak (small, a strip, a wordmark) is skipped: the current backdrop simply stays
    if (alt && !goodBackdrop(img)) return false;
    img.className = 'hero';
    img.alt = ''; img.draggable = false;
    const a = analyze(img, 'h:' + heroSrc);
    if (a && a.logo) { if (alt) return false; return fallback(); }   // a wordmark is no background: the blurred cover / square backdrop instead (also for pictures the backend has not judged yet)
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
    return true;
  }

  // ---------------------------------------------------------------- rotation
  const rotationAllowed = () => !document.hidden && !document.documentElement.classList.contains('reduce-motion')
    && !Object.keys(state.running || {}).length && state.screen !== 'store' && state.screen !== 'storepage' && !(state.settings.wallpaper && state.screen !== 'page');
  function stopRotation() { clearTimeout(rot.timer); rot = { id: null, list: null, i: 0, timer: 0, src: null }; }
  /** The pictures to rotate through: the game's other good key art (local), then full-size Steam screenshots (cached store page). */
  async function rotationList(game) {
    const local = rotationArt(game).map((p) => imgUrl(p, devW()));
    let shots = [];
    try {
      const d = await api.getGameDetails(game.id, lang() === 'ru' ? 'russian' : 'english');
      // Steam's path_full is a 1920x1080 copy (`ss_<hash>.1920x1080.jpg`); the upload without the size suffix is usually 4K:
      // on a dense or big screen the original goes first, the 1080p copy is its fallback (some games only have that)
      const big = devW() > 2100;
      shots = (d && d.screenshots || []).map((s) => s.full).filter(Boolean).slice(0, 6)
        .map((u) => { const orig = u.replace(/\.\d{3,4}x\d{3,4}\.jpg/i, '.jpg'); return big && orig !== u ? [orig, u] : [u]; });
    } catch { /* offline or no Steam app: local art only */ }
    return [...local.map((u) => [u]), ...shots];
  }
  let rotChain = 0;
  function armRotation(game) {
    clearTimeout(rot.timer);
    if (!game || !game.id) { stopRotation(); return; }
    if (rot.id !== game.id) rot = { id: game.id, list: null, i: 0, timer: 0, src: null };
    const id = game.id, chain = ++rotChain;   // re-arming (alt-tab back) retires the running chain instead of adding a second one
    rot.timer = setTimeout(async function tick() {
      if (rot.id !== id || chain !== rotChain) return;
      if (!rotationAllowed()) { rot.timer = setTimeout(tick, ROTATE_MS); return; }
      if (!rot.list) rot.list = await rotationList(game);
      if (rot.id !== id || chain !== rotChain) return;
      const cur = imgUrl(pickHero(game), devW());
      // the first picture of the cycle is the usual hero: it is already on screen when the cycle starts.
      // Each entry is [preferred, fallback...]: the 4K original of a screenshot, then its 1080p copy.
      const cycle = [[cur], ...rot.list.filter((e) => e.length && e[0] !== cur)];
      if (cycle.length < 2) return;   // nothing to rotate: stay quiet
      let shown = false;
      for (let n = 0; n < cycle.length && !shown; n++) {
        rot.i = (rot.i + 1) % cycle.length;
        const entry = cycle[rot.i];
        for (const src of entry) {
          const ok = await show(game, src === cur ? null : src, true);
          if (rot.id !== id || chain !== rotChain) return;
          if (ok !== false) { shown = true; if (src !== entry[0]) rot.list = rot.list.map((e) => (e === entry ? [src] : e)); break; }
        }
        // weak or broken in every form: never tried again for this game
        if (!shown && entry[0] !== cur) rot.list = rot.list.filter((e) => e !== entry);
      }
      rot.timer = setTimeout(tick, ROTATE_MS);
    }, rot.list ? ROTATE_MS : ROTATE_FIRST_MS);
  }

  // nothing is shown until start(): boot sets the library, the route and the focus first, so the first layer is the real hero (not an empty one that a later update races with)
  let started = false;
  const update = debounce(() => {
    if (!started) return;
    const g = target();
    // the same game again (a library refresh while the art pass runs, a settings write): the rotation keeps its timer and its
    // place; on the usual hero the layer is refreshed (a better picture may have arrived), a rotated picture stays
    if (g && g.id && rot.id === g.id) { if (!rot.i) show(g); return; }
    stopRotation();
    show(g);
    if (g && g.id) armRotation(g);
  }, 80);
  subscribe((keys) => {
    if (keys.has('settings')) { syncWall(); update(); }
    if (keys.has('focusId') || keys.has('backdrop') || keys.has('screen') || keys.has('pageId') || keys.has('libFocusId') || keys.has('libVer') || keys.has('lastGameId')) update();
  });
  window.addEventListener('resize', debounce(() => { if (started) show(target()); }, 300));
  syncWall();
  document.addEventListener('visibilitychange', () => { if (!document.hidden && rot.id) { const g = target(); if (g && g.id === rot.id) armRotation(g); } });
  return { start() { started = true; syncWall(); const g = target(); show(g); if (g && g.id) armRotation(g); } };
}
