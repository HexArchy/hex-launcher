// Full-bleed hero art of the focused game, crossfaded between layers; each layer has its own scrims tinted from the art.
// Staying on one game rotates the backdrop through its other good pictures (key art, full-size Steam screenshots), one every
// ROTATE_MS; never with reduced motion, a running game or a hidden window. Weak pictures are skipped after loading.
import { h } from '../dom.js';
import { imgUrl } from '../ipc.js';
import { state, gameById, subscribe, SPECIAL_LIB, homeGames } from '../state.js';
import { storeBackdrop } from '../shop.js';
import { debounce } from '../util.js';
import { pickHero, heroSrc, loadImg, takeHero, analyze, brightness, devW, fullSrc, heroEntry, frameHero, rotationArt, CORS } from '../parts/art.js';
import { isEdited } from '../edits.js';
import { defaultTint } from '../theme.js';
import { onBattery } from '../power.js';
import { isStageOpen } from '../parts/stage.js';

// the first change comes after a while on the game, then a slow dissolve every ROTATE_MS
const ROTATE_FIRST_MS = 12000, ROTATE_MS = 15000, DISSOLVE_MS = 2000;
const rotateMs = () => (onBattery() ? 2 * ROTATE_MS : ROTATE_MS);
/** Good enough for a full-window backdrop: wide (not a portrait or a strip), big enough not to look soft. */
export const goodBackdrop = (img) => {
  const w = img.naturalWidth, hh = img.naturalHeight, r = w / hh;
  return w >= Math.min(1600, devW() * 0.7) && r >= 1.3 && r <= 2.8;
};

export function mountBackground(root) {
  let key = null, gen = 0, latest = null, missed = null;   // missed: the hero of this key could not be read, its stand-in is shown
  let rot = { id: null, list: null, i: 0, timer: 0, src: null };
  const app = document.getElementById('app');
  // a custom wallpaper is a layer under the art; with one set, only the game page shows art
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

  // the info cards are tinted too. The variable goes on them, not on #app: an inherited variable changed there restyled every element of the page.
  // High contrast tints more elements, some of them made later, so there it does go on #app.
  let tintNow = null;
  function paintTint(tint = tintNow) {
    if (!tint) return;
    tintNow = tint;
    const wide = document.documentElement.classList.contains('hc');
    if (wide) app.style.setProperty('--tint', tint); else if (app.style.getPropertyValue('--tint')) app.style.removeProperty('--tint');
    for (const c of document.querySelectorAll('.card')) c.style.setProperty('--tint', tint);
  }

  const scrims = () => [h('i', { class: 'scrim s-left' }), h('i', { class: 'scrim s-top' }), h('i', { class: 'scrim s-bottom' })];

  const keyOf = (game, heroSrc, coverSrc) => (game ? `${game.id}|${heroSrc}|${coverSrc}|${imgUrl(game.square, devW())}|${state.screen === 'store' || state.screen === 'storepage'}|${innerWidth}` : '');
  /** Darkens a bright picture behind the texts. */
  function dim(layer, light) {
    layer.querySelector('.s-bright')?.remove();
    if (!light || !Object.values(light).some(Boolean)) return;
    const more = h('i', { class: 'scrim s-bright' });
    for (const [k, v] of Object.entries(light)) more.style.setProperty('--' + k, v);
    layer.append(more);
  }
  /** Puts a picture where it belongs in the window; what was measured, or null. */
  function place(img, game, src) {
    img.className = 'hero'; img.alt = ''; img.draggable = false;
    const { a, f } = frameHero(img, src, heroEntry(game, src));
    img.style.transformOrigin = f.origin;
    return { a, light: a && brightness(a.g, f.view) };
  }
  /** Another window size: the usual picture is exchanged in its layer, everything else is shown anew. */
  async function resized() {
    if (!started || isStageOpen()) return;   // the launch screen changes the window for as long as it is there
    const game = target(), src = heroSrc(game), layer = latest, old = layer && layer.querySelector('img.hero:not(.backfill)');
    if (!old || !src || rot.i || !key || !key.startsWith(game.id + '|')) { show(game); return; }
    const my = ++gen;
    try {
      const img = await takeHero(src);
      await img.decode?.().catch(() => {});
      if (my !== gen || latest !== layer) return;
      const { light } = place(img, game, src);
      layer.classList.add('refit');
      old.replaceWith(img);
      dim(layer, light);
      key = keyOf(game, src, imgUrl(game.cover, devW(0.35)));
    } catch { if (my === gen) show(game); }
  }

  /** `alt`: another picture than the usual one. */
  async function show(game, alt = null, slow = !!alt) {
    const path = game ? pickHero(game) : null;
    const src = alt || (path && fullSrc(path));
    const coverSrc = game ? imgUrl(game.cover, devW(0.35)) : null;
    const k = keyOf(game, src, coverSrc);
    if (k === key || k === missed) return;
    key = k; missed = null;
    const my = ++gen;
    const calm = state.screen === 'library';   // little of the picture is seen there: a short fade, nothing slides
    const layer = h('div', { class: 'bg-layer' + (!latest ? ' first' : calm ? ' calm' : '') });
    const finish = (tint, light) => {
      if (my !== gen) return;
      layer.style.setProperty('--tint', tint);
      if (slow) layer.classList.add('dissolve');   // rotation: a long dissolve in place, no parallax slide
      layer.append(...scrims());
      dim(layer, light);   // known before the picture is shown, so there is no second state
      root.append(layer);
      latest = layer;
      paintTint(tint);
      void layer.offsetWidth;   // commit opacity 0 so the fade-in runs
      if (!slow && !calm) for (const c of [...root.children]) if (c !== layer && c !== wall) c.classList.add('out');   // the previous art drifts the other way
      layer.classList.add('in');
      setTimeout(() => {   // it covers what lies under it now; a newer layer over it may still be fading in
        if (!layer.isConnected) return;
        for (const c of [...root.children]) { if (c === layer) break; if (c !== wall) c.remove(); }
        layer.classList.add('rest');
      }, slow ? DISSOLVE_MS + 150 : 760);
    };
    const fallback = async () => {
      const onStore = state.screen === 'store' || state.screen === 'storepage';   // store art has no portrait cover, so no floating tile
      const art = game ? (imgUrl(game.square, devW()) || coverSrc) : null;
      const floatSrc = !onStore ? (coverSrc || imgUrl(game && game.square, devW(0.35))) : null;
      let tint = null, light = null;
      if (art) {
        // no hero: a dimmed backdrop from the square or library art, so the screen is never empty
        try {
          const b = await Promise.race([loadImg(art), new Promise((_, rej) => setTimeout(() => rej(new Error("timeout")), 4000))]);
          if (my !== gen) return;
          b.className = 'hero backfill'; b.alt = ''; b.draggable = false;
          const a = analyze(b, 'h:' + art);
          if (a) { tint = a.tint; light = brightness(a.g, undefined, 0.5); }   // .backfill draws it at half its light
          layer.append(b);
        } catch { /* fall through to the plain layer */ }
      }
      if (!layer.firstChild) layer.classList.add('plain');
      if (floatSrc) {
        const c = h('img', { class: 'cover-only', alt: '', draggable: 'false', crossorigin: CORS ? 'anonymous' : null });
        c.onerror = () => c.remove();
        c.src = floatSrc;
        layer.append(c);
      }
      finish(tint || defaultTint(), light);
    };
    if (!src) return fallback();
    // a missing file can leave the request pending: after 4 s the stand-in is shown, and the picture still comes when it arrives
    const pending = takeHero(src);
    let img, late = false;
    try { img = await Promise.race([pending, new Promise((_, rej) => setTimeout(() => { late = true; rej(new Error('timeout')); }, alt ? 8000 : 4000))]); } catch {
      if (alt) return false;
      if (my !== gen) return;
      if (late) pending.then(() => { if (my === gen) { key = null; show(game); } }, () => { if (my === gen) { missed = k; key = null; } });
      else { missed = k; key = null; }
      return fallback();
    }
    if (my !== gen) return;
    // a weak rotation picture (small, a strip, a wordmark) is skipped and the current backdrop stays
    if (alt && !goodBackdrop(img)) return false;
    const { a, light } = place(img, game, src);
    if (a && a.logo && !isEdited(game, 'hero')) { if (alt) return false; return fallback(); }   // a wordmark is no background (the backend may not have judged it yet)
    layer.append(img);
    if (img.decode) await img.decode().catch(() => {});
    finish(a ? a.tint : defaultTint(), light);
    return true;
  }

  /** The picture is covered: by an overlay, or by the ground of the Library. */
  const unseen = () => !!state.overlay || state.screen === 'library';
  const rotationAllowed = () => !document.hidden && !document.documentElement.classList.contains('reduce-motion') && !document.documentElement.classList.contains('idling')
    && !Object.keys(state.running || {}).length && !unseen() && state.screen !== 'store' && state.screen !== 'storepage' && !(state.settings.wallpaper && state.screen !== 'page');
  function stopRotation() { clearTimeout(rot.timer); rot = { id: null, list: null, i: 0, timer: 0, src: null }; }
  /** The pictures to rotate through: the game's other good key art (local), then full-size Steam screenshots (cached store page). */
  async function rotationList(game) {
    if (isEdited(game, 'hero')) return [];   // the user chose this picture: it stays
    const local = rotationArt(game).map(fullSrc);
    let shots = [];
    if (state.settings.downloadArt === false || navigator.connection?.saveData) return local.map((u) => [u]);
    try {
      const d = await import('./details.js').then((m) => m.prefetchDetails(game.id));   // kept for the page: opened from here, it has its words at once
      // Steam's path_full is a 1920x1080 copy (`ss_<hash>.1920x1080.jpg`); the upload without the size suffix is usually 4K.
      // On a big or dense screen the original goes first and the 1080p copy is its fallback (some games only have that).
      const big = Math.max(devW() / 1920, (innerHeight * devicePixelRatio) / 1080) > 1.5;   // up to there the 1080p copy looks the same and takes a quarter of the memory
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
    const id = game.id, chain = ++rotChain;   // re-arming (alt-tab back) retires the running chain
    rot.timer = setTimeout(async function tick() {
      if (rot.id !== id || chain !== rotChain) return;
      if (document.hidden) return;   // armed again when the window is back
      if (!rotationAllowed()) { rot.timer = setTimeout(tick, rotateMs()); return; }
      if (!rot.list) rot.list = await rotationList(game);
      if (rot.id !== id || chain !== rotChain) return;
      const first = pickHero(game), cur = first && fullSrc(first);
      // the cycle starts with the usual hero, which is already on screen;
      // each entry is [preferred, fallback...]: the 4K original of a screenshot, then its 1080p copy
      const cycle = [[cur], ...rot.list.filter((e) => e.length && e[0] !== cur)];
      if (cycle.length < 2) return;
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
      rot.timer = setTimeout(tick, rotateMs());
    }, rot.list ? rotateMs() : ROTATE_FIRST_MS);
  }

  // nothing is shown until start(): boot sets the library, route and focus first, so the first layer is the real hero
  let started = false;
  const sync = () => {
    if (!started) return;
    const g = target();
    // the same game again (a library refresh, a settings write): the rotation keeps its timer and place; the usual hero is
    // refreshed in case a better picture arrived, a rotated picture stays
    if (g && g.id && rot.id === g.id) { if (!rot.i) show(g); return; }
    stopRotation();
    show(g);
    if (g && g.id) armRotation(g);
  };
  // the picture leads: one move or a new screen asks for it at once; a held arrow asks for none until it rests.
  // In the Library, whose ground lets a twelfth of the picture through, every move waits: the change would cost each frame of a move two full windows
  let moved = 0;
  const rest = debounce(sync, 170), restLib = debounce(() => { if (state.screen === 'library') sync(); }, 400);
  const update = (now) => { const t = performance.now(), quick = now || (t - moved > 300 && state.screen !== 'library'); moved = t; if (quick) sync(); if (state.screen === 'library') restLib(); else rest(); };
  subscribe((keys) => {
    if (keys.has('overlay') || keys.has('screen')) root.classList.toggle('unseen', unseen());
    if (keys.has('settings')) { syncWall(); update(); paintTint(); }
    if (keys.has('focusId') || keys.has('backdrop') || keys.has('screen') || keys.has('pageId') || keys.has('libFocusId') || keys.has('libVer') || keys.has('lastGameId')) update(keys.has('screen'));
  });
  window.addEventListener('resize', debounce(resized, 300));
  syncWall();
  document.addEventListener('visibilitychange', () => { if (!document.hidden && rot.id) { const g = target(); if (g && g.id === rot.id) armRotation(g); } });
  return { start() { started = true; syncWall(); const g = target(); show(g); if (g && g.id) armRotation(g); } };
}
