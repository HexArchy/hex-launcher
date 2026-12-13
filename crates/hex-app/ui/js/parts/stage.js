// Console-style launch screen (the launcher's signature moment).
//
// Play: the focused tile lifts and grows from its exact place into the game's full-screen key art (FLIP) while the screen
// behind dims and softens; the art then drifts slowly (Ken Burns), the logo settles in with a soft breathing glow and a quiet
// shimmer runs under it. Meanwhile the window is full screen and topmost (src/stage.rs), so the store windows that open
// (Steam's "launching" box, the Epic or Riot client) stay under the art. When a window of the game takes the foreground
// (`stage` event, phase `game`) the art fades to black, the last frame before the game, and the backend puts the launcher right
// below the game (`stage_handoff`).
//
// Back: when the game closes Windows activates the launcher (phase `back`, or the window's own focus event); the black fades up
// onto the art, the art shrinks back into its tile while the screen around it eases in, the tile keeps the focus ring, and a
// short "welcome back" names the time played. Back (B / Esc / the hint) leaves the launch screen at any time; the game keeps starting.
//
// Only transform and opacity are animated (filters are static); with reduced motion everything is a calm crossfade.
import { h } from '../dom.js';
import { api, onStage, imgUrl } from '../ipc.js';
import { state, set, gameById, subscribe } from '../state.js';
import { t } from '../i18n.js';
import { pickHero, devW } from './art.js';
import { hintNode } from './glyphs.js';
import { sourceShort, fmtDur } from '../util.js';
import { toast } from './toast.js';

const EASE = 'cubic-bezier(.2, .8, .2, 1)';          // decelerate
const GLIDE = 'cubic-bezier(.16, 1, .3, 1)';          // long, soft landing (expo out)
const SINK = 'cubic-bezier(.45, 0, .2, 1)';           // ease in-out for the fade to black
const T = { lift: 150, grow: 720, dim: 420, logoAt: 620, logo: 760, black: 460, unveil: 420, shrink: 680, hintAfter: 6000 };
const reduced = () => document.documentElement.classList.contains('reduce-motion');
const frame = () => new Promise((r) => requestAnimationFrame(() => r()));

let st = null;

export const isStageOpen = () => !!st;
/** The launch screen is on screen and animating (covering a starting game, or coming back): the page must not idle. */
export const isStageShowing = () => !!st && st.phase !== 'play';

/** The element that shows the game on the current screen (focused tile, library cell), for the flight. */
function originOf(id) {
  const sel = `[data-id="${CSS.escape(id)}"]`;
  const scope = state.overlay ? document.getElementById(state.overlay) : document.querySelector('.screen.active');
  const cands = scope ? [...scope.querySelectorAll(sel)] : [];
  const el = cands.find((e) => e.classList.contains('focus')) || cands[0] || null;
  if (!el) return null;
  const img = el.querySelector('img');
  const src = img && img.complete && img.naturalWidth ? img : null;
  const r = (src || el).getBoundingClientRect();
  if (r.width < 8 || r.height < 8 || r.bottom < 0 || r.right < 0 || r.top > innerHeight || r.left > innerWidth) return null;
  return { el: src || el, rect: r };
}

/** cubic-bezier(x1, y1, x2, y2) as a function of time (bisection on x; plenty for 60 samples). */
function bezier(x1, y1, x2, y2) {
  const b = (a, c, s) => 3 * a * s * (1 - s) ** 2 + 3 * c * s * s * (1 - s) + s ** 3;
  return (x) => {
    if (x <= 0) return 0;
    if (x >= 1) return 1;
    let lo = 0, hi = 1, s = x;
    for (let i = 0; i < 22; i++) { s = (lo + hi) / 2; if (b(x1, x2, s) < x) lo = s; else hi = s; }
    return b(y1, y2, s);
  };
}
const easeGlide = bezier(0.16, 1, 0.3, 1);
const easeLift = bezier(0.3, 1.35, 0.5, 1);
const easeLand = bezier(0.22, 0.9, 0.24, 1);
const lerp = (a, b, p) => a + (b - a) * p;
const box = (r) => ({ x: r.left, y: r.top, w: r.width, h: r.height });
const full = () => ({ x: 0, y: 0, w: innerWidth, h: innerHeight });
const grown = (r, k) => ({ x: r.x - (r.w * (k - 1)) / 2, y: r.y - (r.h * (k - 1)) / 2, w: r.w * k, h: r.h * k });

/** Keyframes that morph the card (a full-window box, origin top left) from rect to rect along `path` (a list of
 *  [from, to, share of the time, ease]), and keep every layer inside it cover-fitted and undistorted: each layer has its own
 *  natural box and gets the inverse of the card's non-uniform scale, sampled densely (linear between samples). */
function morph(path, layers, n = 56) {
  const W = innerWidth, H = innerHeight;
  const card = [], inner = layers.map(() => []);
  let t0 = 0;
  path.forEach(([a, b, share, ease], si) => {
    const steps = Math.max(4, Math.round(n * share));
    for (let i = si === 0 ? 0 : 1; i <= steps; i++) {
      const p = ease(i / steps), offset = Math.min(1, t0 + (share * i) / steps);
      const r = { x: lerp(a.x, b.x, p), y: lerp(a.y, b.y, p), w: lerp(a.w, b.w, p), h: lerp(a.h, b.h, p) };
      const sx = r.w / W, sy = r.h / H;
      card.push({ offset, transform: `translate3d(${r.x}px, ${r.y}px, 0) scale(${sx}, ${sy})` });
      layers.forEach((l, k) => {
        const c = Math.max(r.w / l.w, r.h / l.h);
        const tx = (r.w - l.w * c) / 2 / sx, ty = (r.h - l.h * c) / 2 / sy;
        inner[k].push({ offset, transform: `translate3d(${tx}px, ${ty}px, 0) scale(${c / sx}, ${c / sy})`, opacity: l.opacity ? l.opacity(offset) : 1 });
      });
    }
    t0 += share;
  });
  return { card, inner };
}

/** The background picture on screen right now (an img of the newest #bg layer), when it shows this game. */
function bgImgOf(id) {
  const showing = (state.screen === 'home' && state.focusId === id) || (state.screen === 'page' && state.pageId === id) || (state.screen === 'library' && state.libFocusId === id);
  const img = [...document.querySelectorAll('#bg .bg-layer img.hero, #bg .bg-layer img.backfill')].pop();
  return showing && img && img.complete && img.naturalWidth ? img : null;
}

/** A blurred, dimmed copy of whatever the background shows (the screen behind "softens" under the flight). */
function dimLayer() {
  const img = [...document.querySelectorAll('#bg .bg-layer img')].pop();
  const d = h('div', { class: 'stage-dim' });
  if (img && img.complete && img.naturalWidth) {
    const c = img.cloneNode(false);
    c.removeAttribute('class');
    c.style.cssText = `object-position:${img.style.objectPosition || '50% 40%'}`;
    d.append(c);
  }
  return d;
}

/** The art for the launch screen, decoded before anything moves: the backdrop on screen (seamless), else the game's hero. */
async function heroImg(game) {
  const bg = bgImgOf(game.id);
  if (bg) {
    const c = bg.cloneNode(false);
    c.className = 'stage-hero';
    c.style.transform = '';
    return c;
  }
  const src = imgUrl(pickHero(game), devW()) || imgUrl(game.square, devW()) || imgUrl(game.cover, devW(0.5));
  if (!src) return null;
  const img = h('img', { class: 'stage-hero', alt: '', draggable: 'false' });
  img.src = src;
  try { await Promise.race([img.decode(), new Promise((_, rej) => setTimeout(rej, 350))]); } catch { /* shown when it arrives */ }
  return img;
}

/** The game's logo as Home / the game page shows it (cropped, sized), else the title. */
function logoNode(game) {
  const shown = document.querySelector('.screen.active .gart .logo');
  const cur = state.screen === 'page' ? state.pageId : state.focusId;
  if (shown && cur === game.id) {
    const c = shown.cloneNode(true);
    c.className = 'stage-logo';
    return c;
  }
  return h('h1', { class: 'stage-title' }, game.title);
}

function statusText(game, phase) {
  if (phase === 'stuck') return t('play.stuck');
  if (phase === 'wait' && !['custom', 'thirdparty', 'hydra'].includes(game.source)) return t('play.waitFor', { app: sourceShort(game.source) });
  return t('play.launching');
}


const anim = (el, frames, opts) => el.animate(frames, { fill: 'both', ...opts });

/** Show the launch screen for `game`. `phase()` tells the Play button's phase ('start' | 'wait' | 'stuck'). */
export async function openStage(game, { phase = () => 'start' } = {}) {
  if (st || !game) return;
  const id = game.id;
  const root = h('div', { id: 'stage', class: 'stage', role: 'status', 'aria-label': t('stage.label', { t: game.title }) });
  const s = st = { id, root, phase: 'cover', anims: [], hintTimer: 0, unsub: null, playedAt: 0 };
  document.documentElement.classList.add('staging');
  set({ stage: 'cover' });
  const begin = api.stageBegin(id).catch((e) => console.error(e));
  // a window that is not full screen yet grows first: the flight starts from where the tile is after that
  if (!state.fullscreen) { await begin; await new Promise((r) => { addEventListener('resize', r, { once: true }); setTimeout(r, 400); }); await frame(); }
  const o = originOf(id);
  const hero = await heroImg(game);
  if (st !== s) return;
  // the card: a full-window box that the flight scales from the tile's rect; its layers stay cover-fitted inside it
  const push = h('div', { class: 'stage-push' }, ...(hero ? [hero] : []));
  const heroFit = h('div', { class: 'stage-fit' }, push);
  const art = h('div', { class: 'stage-art' }, heroFit);
  let coverFit = null;
  if (o) {
    const c = o.el.cloneNode(false);
    c.removeAttribute('id');
    c.removeAttribute('style');
    c.className = 'stage-cover-img';
    if (c.tagName === 'IMG') c.alt = '';
    coverFit = h('div', { class: 'stage-fit stage-cover' }, c);
    Object.assign(coverFit.style, { width: `${o.rect.width}px`, height: `${o.rect.height}px` });
    art.append(coverFit);
  }
  const dim = dimLayer();
  const glow = h('i', { class: 'stage-glow' });
  const name = h('div', { class: 'stage-name' }, glow, logoNode(game));
  const status = h('span', { class: 'stage-status' }, statusText(game, phase()));
  const line = h('div', { class: 'stage-line' }, status);
  const bar = h('div', { class: 'stage-bar' }, h('i'));
  const info = h('div', { class: 'stage-info' }, name, line, bar);
  const scrim = h('i', { class: 'stage-scrim' });
  const hint = h('button', { class: 'stage-hint', type: 'button', onclick: () => leave() });
  const veil = h('i', { class: 'stage-veil' });
  root.append(dim, art, scrim, info, hint, veil);
  Object.assign(s, { dim, art, heroFit, coverFit, push, info, scrim, hint, veil, glow, name, coverBox: o && { w: o.rect.width, h: o.rect.height } });
  document.body.append(root);

  const paintHint = () => hint.replaceChildren(hintNode('back', 'stage.back', state.input === 'pad' ? 'pad' : 'kbd', state.padKind));
  paintHint();
  let lastText = '';
  s.unsub = subscribe(() => {
    if (st !== s) return;
    const txt = statusText(game, phase());
    if (txt !== lastText) { lastText = txt; status.textContent = txt; }
    paintHint();
  });
  s.hintTimer = setTimeout(() => hint.classList.add('on'), T.hintAfter);

  if (reduced() || typeof root.animate !== 'function') {
    if (coverFit) coverFit.remove();
    root.classList.add('calm');
    void root.offsetWidth;
    root.classList.add('in');
    return;
  }
  // 1. the screen behind dims and softens
  anim(dim, [{ opacity: 0 }, { opacity: 1 }], { duration: T.dim, easing: EASE });
  // 2. the tile lifts, then grows into the full-screen art (the cover hands over to the key art on the way)
  const dur = T.lift + T.grow, liftShare = T.lift / dur;
  if (o) {
    const from = box(o.rect), lifted = grown(from, 1.06);
    const m = morph([[from, lifted, liftShare, easeLift], [lifted, full(), 1 - liftShare, easeGlide]], [
      { w: innerWidth, h: innerHeight },
      { ...s.coverBox, opacity: (x) => (x < liftShare + 0.12 ? 1 : x > liftShare + 0.42 ? 0 : 1 - (x - liftShare - 0.12) / 0.3) },
    ]);
    anim(art, m.card, { duration: dur, easing: 'linear' });
    anim(heroFit, m.inner[0], { duration: dur, easing: 'linear' });
    anim(coverFit, m.inner[1], { duration: dur, easing: 'linear' });
  } else {
    anim(art, [{ transform: 'scale(1.04)', opacity: 0 }, { transform: 'scale(1)', opacity: 1 }], { duration: T.grow, easing: GLIDE });
  }
  // 3. the art drifts slowly; 4. the logo settles in with a soft glow; 5. the shimmer starts
  s.anims.push(anim(push, [{ transform: 'scale(1) translate3d(0, 0, 0)' }, { transform: 'scale(1.08) translate3d(-1.2%, -0.8%, 0)' }], { duration: 24000, delay: dur * 0.8, easing: 'cubic-bezier(.3, 0, .6, 1)' }));
  anim(scrim, [{ opacity: 0 }, { opacity: 1 }], { duration: 600, delay: T.logoAt - 200, easing: EASE });
  anim(name, [{ opacity: 0, transform: 'translate3d(0, calc(22 * var(--u)), 0) scale(1.04)' }, { opacity: 1, transform: 'translate3d(0, 0, 0) scale(1)' }], { duration: T.logo, delay: T.logoAt, easing: GLIDE });
  anim(line, [{ opacity: 0 }, { opacity: 1 }], { duration: 500, delay: T.logoAt + 260, easing: EASE });
  anim(bar, [{ opacity: 0 }, { opacity: 1 }], { duration: 500, delay: T.logoAt + 360, easing: EASE });
  s.anims.push(anim(glow, [{ opacity: 0.18 }, { opacity: 0.5 }], { duration: 2600, delay: T.logoAt + 200, iterations: Infinity, direction: 'alternate', easing: 'ease-in-out' }));
  root.classList.add('in');
  // the dimmed copy is not needed once the art covers the screen (it comes back for the return)
  setTimeout(() => { if (st === s && s.phase === 'cover') s.dim.replaceChildren(); }, dur + 200);
}

/** The game is in front: fade to black (its last frame before the game), then let the game have the screen. */
async function toPlay(id) {
  const s = st;
  if (!s || s.id !== id || s.phase !== 'cover') return;
  s.phase = 'play';
  s.playedAt = Date.now();
  clearTimeout(s.hintTimer);
  s.hint.classList.remove('on');
  if (s.veil) {
    if (!reduced() && typeof s.veil.animate === 'function') {
      const a = anim(s.veil, [{ opacity: 0 }, { opacity: 1 }], { duration: T.black, easing: SINK });
      await Promise.race([a.finished.catch(() => {}), new Promise((r) => setTimeout(r, T.black + 120))]);
    } else { s.veil.style.opacity = '1'; await new Promise((r) => setTimeout(r, 320)); }   // .calm: a 300 ms CSS fade
  }
  await api.stageHandoff().catch(() => {});
  if (st !== s) return;
  // behind the game now: everything stands still, the black stays (the return fades up from it)
  s.anims.forEach((a) => { try { a.pause(); } catch { /* finished */ } });
  set({ stage: 'play' });
}


/** Back from the game (or the launch was left / given up): the art shrinks into the game's tile, which keeps the focus. */
async function back(id, reason) {
  const s = st;
  if (!s || s.id !== id || s.phase === 'return') return;
  const wasPlaying = s.phase === 'play';
  s.phase = 'return';
  s.closed = new Promise((r) => { s.resolve = r; });
  set({ stage: 'return' });
  clearTimeout(s.hintTimer);
  if (s.hint) s.hint.classList.remove('on');
  // the backend has put the window back (not topmost, windowed if it was) for its own 'back'; for ours it is done here first
  if (reason === 'cancel' || reason === 'fail') await api.stageEnd().catch(() => {});
  // the same game keeps the focus on Home (the row may have been rebuilt while the game ran)
  if (state.screen === 'home' && !state.overlay && state.focusId !== id && gameById(id)) set({ focusId: id });
  const played = s.playedAt ? Math.round((Date.now() - s.playedAt) / 1000) : 0;
  // the game has closed (its window and processes are gone): the Play button stops saying "In game" now, not after the
  // tracker's grace period ('closing' until its `stopped` arrives)
  if (reason === 'exit' && state.running[id]) set({ running: { ...state.running, [id]: 'closing' } });
  const finish = () => {
    if (st !== s) return;
    s.root.remove();
    if (s.unsub) s.unsub();
    st = null;
    document.documentElement.classList.remove('staging');
    set({ stage: null });
    api.stageEnd().catch(() => {});
    s.resolve();
    const g = gameById(id);
    if (reason === 'foreign' && g) toast(t('stage.needsYou', { app: sourceShort(g.source) }), 6000);
    else if (reason === 'exit' && played >= 60) toast(t('stage.welcome', { time: fmtDur(played) }), 4200);
    else if (reason === 'focus' && played >= 60) {
      // the launcher got the focus first (a closing game hands it over before its store notices): welcome back once the
      // game is really gone, if that happens soon; a switch with the game still running says nothing
      const until = Date.now() + 15000;
      const off = subscribe(() => {
        if (Date.now() > until) { off(); return; }
        if (!state.running[id] && !st) { off(); toast(t('stage.welcome', { time: fmtDur(played) }), 4200); }
      });
      setTimeout(off, 15500);
    }
  };
  if (!s.art) { finish(); return; }   // left before the art was even up
  // a resize (full screen -> window) lands within a frame or two: measure after it
  await frame(); await frame();
  if (reduced() || typeof s.root.animate !== 'function') {
    s.root.classList.add('calm');
    s.veil.style.opacity = '0';
    s.root.classList.remove('in');
    setTimeout(finish, 320);
    return;
  }
  s.art.getAnimations({ subtree: true }).forEach((a) => a.cancel());   // the card starts again from full screen
  // the screen behind, softened, waits under the art and eases in while the art shrinks away
  const dim = dimLayer();
  s.dim.replaceWith(dim);
  s.dim = dim;
  const unveil = wasPlaying ? T.unveil : 0;
  if (wasPlaying) anim(s.veil, [{ opacity: 1 }, { opacity: 0 }], { duration: T.unveil, easing: EASE });
  else s.veil.getAnimations().forEach((a) => a.cancel());
  [s.info, s.scrim].forEach((e) => anim(e, [{ opacity: wasPlaying ? 0 : 1 }, { opacity: 0 }], { duration: 200, easing: EASE }));
  const o = originOf(id);
  const app = document.getElementById('app');
  let a;
  if (o) {
    // the card lands on the tile; the tile's own cover takes over from the key art just before it lands
    const to = box(o.rect);
    let coverFit = s.coverFit;
    if (!coverFit || Math.abs(s.coverBox.w - to.w) > 1 || Math.abs(s.coverBox.h - to.h) > 1) {
      const c = o.el.cloneNode(false);
      c.removeAttribute('id');
      c.removeAttribute('style');
      c.className = 'stage-cover-img';
      if (c.tagName === 'IMG') c.alt = '';
      const fresh = h('div', { class: 'stage-fit stage-cover' }, c);
      if (coverFit) coverFit.replaceWith(fresh); else s.art.append(fresh);
      coverFit = fresh;
    }
    Object.assign(coverFit.style, { width: `${to.w}px`, height: `${to.h}px` });
    const m = morph([[full(), to, 1, easeLand]], [
      { w: innerWidth, h: innerHeight },
      { w: to.w, h: to.h, opacity: (x) => (x < 0.4 ? 0 : x > 0.78 ? 1 : (x - 0.4) / 0.38) },
    ]);
    a = anim(s.art, m.card, { duration: T.shrink, delay: unveil, easing: 'linear' });
    anim(s.heroFit, m.inner[0], { duration: T.shrink, delay: unveil, easing: 'linear' });
    anim(coverFit, m.inner[1], { duration: T.shrink, delay: unveil, easing: 'linear' });
  } else {
    a = anim(s.art, [{ transform: 'scale(1)', opacity: 1 }, { transform: 'scale(.94)', opacity: 0 }], { duration: T.shrink, delay: unveil, easing: GLIDE });
  }
  anim(dim, [{ opacity: 1 }, { opacity: 0 }], { duration: T.shrink * 0.75, delay: unveil + T.shrink * 0.25, easing: EASE });
  if (app) app.animate([{ transform: 'scale(.985)' }, { transform: 'scale(1)' }], { duration: T.shrink, delay: unveil, easing: GLIDE });
  a.onfinish = finish;
  a.oncancel = finish;
  setTimeout(finish, unveil + T.shrink + 700);   // a hidden page runs no frames: never left behind
}

/** Leave the launch screen now (Back, the hint, a failed start): the game keeps starting, the Play button tells its phase. */
export function leave(reason = 'cancel') {
  if (!st) return Promise.resolve();
  if (st.phase !== 'return') back(st.id, reason);
  return st && st.closed ? st.closed : Promise.resolve();
}

/** Keys and pad buttons while the screen is up: Back leaves, everything else is swallowed (no navigation under it). */
export function stageCommand(cmd) {
  if (cmd === 'back' && st && st.phase === 'cover') leave();
  return true;
}

export function bindStage() {
  onStage(({ id, phase, reason }) => {
    if (phase === 'game') toPlay(id);
    else if (phase === 'back') back(id, reason || 'exit');
  });
  // Windows activated the launcher (the game closed, or the user switched over): come back at once, the event follows
  window.addEventListener('focus', () => { if (st && st.phase === 'play') back(st.id, 'focus'); });
  // keys never reach the screens under it (Enter would press the Play button, letters would open search); Esc leaves
  window.addEventListener('keydown', (e) => {
    if (!st) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    if ((e.key === 'Escape' || e.key === 'Backspace') && !e.repeat) stageCommand('back');
  }, true);
}
