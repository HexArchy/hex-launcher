// Launch screen: Play makes the game's backdrop the stage while the other screens recede, the logo lifts to the centre,
// and everything fades to black when the game takes the foreground. Back is the mirror of that.
// Meanwhile the window is full screen and topmost (src/stage.rs) so store windows (Steam's launching box, the Epic or Riot
// client) stay under it; on the `stage` event (phase `game`) the backend puts the launcher right below the game (`stage_handoff`).
// Back (B / Esc / the hint) leaves it at any time; the game keeps starting. Reduced motion gets plain crossfades.
import { h } from '../dom.js';
import { api, onStage, imgUrl } from '../ipc.js';
import { state, set, gameById, subscribe } from '../state.js';
import { t } from '../i18n.js';
import { pickHero, fullSrc, frameHero, devW, CORS } from './art.js';
import { hintNode } from './glyphs.js';
import { promptTitle, padText } from '../prompts.js';
import { sourceShort, fmtDur } from '../util.js';
import { toast } from './toast.js';

const EASE = 'cubic-bezier(.2, .8, .2, 1)';
const GLIDE = 'cubic-bezier(.16, 1, .3, 1)';
const RECEDE = 'cubic-bezier(.4, 0, .2, 1)';
const LIFT = 'cubic-bezier(.22, .9, .18, 1)';
const SINK = 'cubic-bezier(.45, 0, .2, 1)';
const T = { swap: 420, recede: 620, push: 1300, logoAt: 140, logo: 1050, sweepAt: 260, sweep: 1700, loadAt: 1150, black: 460,
  unveil: 420, back: 880, hintAfter: 6000 };
const DRIFT = 26000;                                  // the slow camera push after the first move
const reduced = () => document.documentElement.classList.contains('reduce-motion');
/** The next frame. A hidden page (minimised, in the tray) gets none and goes on without it: an unfinished return would keep the next game from its launch screen. */
export const frame = () => new Promise((r) => { requestAnimationFrame(() => r()); setTimeout(r, 250); });
const anim = (el, frames, opts) => el.animate(frames, { fill: 'both', ...opts });

let st = null;

// The cursor stays hidden until the mouse really moves on screen: the window growing to full screen moves the page under a
// still cursor, which must not count.
let cursorWatch = null;
function hideCursor() {
  const root = document.documentElement;
  root.classList.add('nocursor');
  if (cursorWatch) return;
  let x0 = null, y0 = 0;
  cursorWatch = (e) => {
    if (e.pointerType && e.pointerType !== 'mouse' && e.pointerType !== 'pen') return;
    if (x0 === null) { x0 = e.screenX; y0 = e.screenY; return; }
    if (Math.hypot(e.screenX - x0, e.screenY - y0) < 12) return;
    root.classList.remove('nocursor');
    removeEventListener('pointermove', cursorWatch, true);
    cursorWatch = null;
  };
  addEventListener('pointermove', cursorWatch, true);
}

export const isStageOpen = () => !!st;
/** The launch screen is animating (covering a starting game, or coming back), so the page must not idle. */
export const isStageShowing = () => !!st && st.phase !== 'play';

/** The backdrop on screen shows this game, fully loaded. */
function bgShows(id) {
  const showing = (state.screen === 'home' && state.focusId === id) || (state.screen === 'page' && state.pageId === id) || (state.screen === 'library' && state.libFocusId === id);
  const img = [...document.querySelectorAll('#bg .bg-layer img.hero, #bg .bg-layer img.backfill')].pop();
  return showing && !!img && img.complete && img.naturalWidth > 0;
}

/** The parts of the window that recede: everything in #app but the backdrop. */
function chrome() {
  const app = document.getElementById('app');
  return app ? [...app.children].filter((e) => e.id !== 'bg' && !e.hidden && e.getClientRects().length) : [];
}

/** The game's logo (or title) as the current screen shows it. */
function logoSource(id) {
  const cur = state.screen === 'page' ? state.pageId : state.focusId;
  if (cur !== id || (state.screen !== 'home' && state.screen !== 'page') || state.overlay) return null;
  const el = document.querySelector('.screen.active .gart .logo') || document.querySelector('.screen.active .gart .gtitle');
  if (!el) return null;
  const r = el.getBoundingClientRect();
  return r.width > 8 && r.height > 8 ? { el, rect: r } : null;
}

/** A copy of the logo that looks the same outside its screen: styles that came from its place in the page
 *  (`.gart .gtitle`, `.gart .logo img`) are written onto the copy. */
const LOOK = ['font-family', 'font-size', 'font-weight', 'font-style', 'line-height', 'letter-spacing', 'text-align', 'text-wrap', 'color', 'text-shadow',
  'white-space', 'display', 'flex-direction', 'align-items', 'justify-content', 'position', 'left', 'top', 'right', 'bottom', 'width', 'height',
  'max-width', 'max-height', 'object-fit', 'object-position', 'overflow', 'padding', 'box-sizing'];
function lookAlike(src) {
  const copy = src.cloneNode(true);
  const a = [src, ...src.querySelectorAll('*')], b = [copy, ...copy.querySelectorAll('*')];
  a.forEach((el, i) => {
    const cs = getComputedStyle(el);
    // the stage places the root; its children keep their own place
    for (const p of LOOK) if (i > 0 || !['position', 'left', 'top', 'right', 'bottom', 'width', 'height', 'max-width', 'max-height'].includes(p)) b[i].style.setProperty(p, cs.getPropertyValue(p));
    b[i].style.opacity = i > 0 ? cs.opacity : '';
    b[i].style.transition = 'none';
    b[i].style.animation = 'none';
  });
  return copy;
}

/** The art for a launch whose backdrop is not on screen, decoded before anything moves: { img, place }. `w`, `tall`: the size the page is about to have. */
async function heroArt(game, w = innerWidth, tall = innerHeight) {
  const dpr = window.devicePixelRatio || 1, k = w / innerWidth, path = pickHero(game, w * dpr, tall * dpr);
  const src = (path && fullSrc(path, w, tall)) || imgUrl(game.square, devW(k)) || imgUrl(game.cover, devW(0.5 * k));
  if (!src) return null;
  const img = h('img', { alt: '', draggable: 'false' });
  if (CORS) img.crossOrigin = 'anonymous';   // like the backdrop and the tiles, or the same picture is read twice
  // framed as the backdrop is, for the window as it is by then
  const place = () => { if (path && img.naturalWidth) frameHero(img, src, (game.heroes || []).find((c) => c.path === path)); };
  img.addEventListener('load', place);
  img.src = src;
  try { await Promise.race([img.decode(), new Promise((_, rej) => setTimeout(rej, 450))]); } catch { /* shown when it arrives */ }
  return { img, place };
}

/** What a window above the launch screen waits for: a pre-launcher, Steam's launch-arguments question, a client on the game's page, a store's question. */
export const preText = (pre, source) => (pre === 'steam' ? t('stage.preSteam') : pre === 'game' ? t('stage.preGame') : pre === 'play' ? t('stage.prePlay', { app: sourceShort(source) })
  : promptTitle(pre === 'store' ? 'window' : pre, source));

function statusText(game, phase) {
  if (st && st.id === game.id && st.pre) return preText(st.pre, st.preOf || game.source);
  if (st && st.id === game.id && st.wake) return t('play.waking', { app: sourceShort(st.wake) });
  if (phase === 'stuck') return t('play.stuck');
  if (st && st.id === game.id && st.from) return t('sm.stage', { pc: st.from });
  if (phase === 'wait' && !['custom', 'thirdparty', 'hydra', 'emulators'].includes(game.source)) return t('play.waitFor', { app: sourceShort(game.source) });
  return t('play.launching');
}

/** Where the logo lands: a little above the centre, up to 46 % of the width, never smaller than it was. */
function logoTarget(r) {
  const k = Math.max(1, Math.min(2.6, (innerWidth * 0.46) / r.width, (innerHeight * 0.34) / r.height));
  const cx = innerWidth / 2, cy = innerHeight * 0.44;
  return { k, dx: cx - (r.left + r.width / 2), dy: cy - (r.top + r.height / 2), cy, h: r.height * k, w: r.width * k };
}

/** Reads what an element shows now (animations included), stops its stage animations and returns the values to move from.
 *  It all happens in one task, so no frame shows the element without them. */
function freeze(el, props = ['transform', 'opacity', 'filter']) {
  if (!el) return null;
  const cs = getComputedStyle(el);
  const now = Object.fromEntries(props.map((p) => [p, cs[p]]));
  el.getAnimations().forEach((a) => { if (a.id === 'stage') a.cancel(); });
  const base = Object.fromEntries(props.map((p) => [p, getComputedStyle(el)[p]]));
  return { now, base };
}
const sanim = (el, frames, opts) => { const a = anim(el, frames, opts); a.id = 'stage'; return a; };

const covers = () => innerWidth >= screen.width - 2 && innerHeight >= screen.height - 2;
/** The window grows to the whole screen: until it covers it, or does not grow any more. To be called before it is asked to (`asked`: the
 *  answer), as the page may hear of its new size first. */
export function grown(asked) {
  if (covers()) return Promise.resolve();
  return new Promise((done) => {
    let timer = 0;
    const end = () => { clearTimeout(timer); removeEventListener('resize', look); done(); };
    const wait = (ms) => { clearTimeout(timer); timer = setTimeout(end, ms); };
    let moved = false, answered = false;
    // a screen with a notch or a bar is never covered: a size that came and stays is the one
    const look = () => { moved = true; if (covers()) end(); else if (answered) wait(100); };
    addEventListener('resize', look);
    asked.then(() => { answered = true; if (covers()) end(); else wait(moved ? 100 : 400); });
  });
}

/** Shows the launch screen for `game`. `phase()` is the Play button's phase ('start' | 'wait' | 'stuck'). */
export async function openStage(game, { phase = () => 'start', from = '' } = {}) {
  if (st || !game) return;
  const id = game.id;
  const root = h('div', { id: 'stage', class: 'stage', role: 'dialog', 'aria-label': t('stage.label', { t: game.title }) });
  const s = st = { id, root, phase: 'cover', anims: [], hintTimer: 0, unsub: null, playedAt: 0, logoHome: null, from };
  document.documentElement.classList.add('staging');
  hideCursor();
  set({ stage: 'cover' });
  // a window that is not full screen yet grows first; measure after that. The picture is read meanwhile, for the size to come.
  const grows = !state.fullscreen && !covers();
  let hero = bgShows(id) ? null : grows ? heroArt(game, Math.max(innerWidth, screen.width), Math.max(innerHeight, screen.height)) : heroArt(game);
  const begin = api.stageBegin(id, !!from).catch((e) => console.error(e));
  if (grows) { await grown(begin); await frame(); }
  const own = bgShows(id);
  if (!own && !hero) hero = heroArt(game);
  const art = own ? null : await hero;
  if (st !== s) return;
  if (art) art.place();   // the window has grown since it was read
  const src = logoSource(id);

  const shade = h('i', { class: 'stage-shade' });
  const bloom = h('i', { class: 'stage-bloom' });
  const sweep = h('i', { class: 'stage-sweep' });
  const glow = h('i', { class: 'stage-glow' });
  const status = h('span', { class: 'stage-status', role: 'status' }, statusText(game, phase()));
  const load = h('div', { class: 'stage-load' }, h('div', { class: 'stage-bar' }, h('i')), status);
  const showIt = h('button', { type: 'button', onclick: () => stageCommand('accept') }), padNote = h('span', { class: 'stage-pad' });
  const asks = h('div', { class: 'stage-actions', hidden: true }, showIt, padNote);
  load.append(asks);
  const hint = h('button', { class: 'stage-hint', type: 'button', onclick: () => stageCommand('back') });
  const veil = h('i', { class: 'stage-veil' });
  const artLayer = art ? h('div', { class: 'stage-art' }, art.img) : null;
  // the logo is a copy laid over the original (which hides), or the title at the centre
  let logo, tgt;
  if (src) {
    logo = lookAlike(src.el);
    logo.classList.add('stage-logo');
    Object.assign(logo.style, { left: `${src.rect.left}px`, top: `${src.rect.top}px`, width: `${src.rect.width}px`, height: `${src.rect.height}px` });
    tgt = logoTarget(src.rect);
    s.logoHome = src.el;
  } else {
    logo = h('h1', { class: 'stage-title' }, game.title);
    logo.style.top = `${innerHeight * 0.44}px`;
    logo.style.translate = '0 -50%';
    tgt = { k: 1, dx: 0, dy: 0, cy: innerHeight * 0.44, h: innerHeight * 0.1, w: innerWidth * 0.5 };
  }
  // the glow and the loading light sit where the logo lands
  Object.assign(glow.style, { width: `${tgt.w * 1.7}px`, height: `${tgt.h * 2.6}px`, left: `${innerWidth / 2 - tgt.w * 0.85}px`, top: `${tgt.cy - tgt.h * 1.3}px` });
  load.style.top = `${tgt.cy + tgt.h / 2 + innerHeight * 0.06}px`;
  root.append(...(artLayer ? [artLayer] : []), shade, bloom, sweep, glow, logo, load, hint, veil);
  Object.assign(s, { shade, bloom, sweep, glow, logo, load, hint, veil, artLayer, tgt });
  document.body.append(root);
  if (s.logoHome) s.logoHome.style.opacity = '0';

  const paintHint = () => {
    const mode = state.input === 'pad' ? 'pad' : 'kbd';
    hint.replaceChildren(hintNode('back', 'hint.back', mode, state.padKind));
    asks.hidden = !s.pre;
    padNote.hidden = mode !== 'pad';
    if (s.pre) padNote.textContent = padText(s.pre);
    if (s.pre) { showIt.replaceChildren(hintNode('accept', 'pr.show', mode, state.padKind)); hint.classList.add('on'); }
  };
  paintHint();
  let lastText = '';
  s.paint = () => {
    if (st !== s) return;
    const txt = statusText(game, phase());
    if (txt !== lastText) { lastText = txt; status.textContent = txt; }
    paintHint();
  };
  s.unsub = subscribe(s.paint);
  if (s.phase === 'cover') s.hintTimer = setTimeout(() => hint.classList.add('on'), T.hintAfter);

  const ui = chrome();
  s.ui = ui;
  const bg = document.getElementById('bg');
  s.push = artLayer || bg;
  if (reduced() || typeof root.animate !== 'function') {
    root.classList.add('calm');
    ui.forEach((e) => sanim(e, [{ opacity: 1 }, { opacity: 0 }], { duration: 300, easing: 'ease' }));
    if (artLayer) sanim(artLayer, [{ opacity: 0 }, { opacity: 1 }], { duration: 300, easing: 'ease' });
    sanim(logo, [{ opacity: 0, transform: `translate(${tgt.dx}px, ${tgt.dy}px) scale(${tgt.k})` }, { opacity: 1, transform: `translate(${tgt.dx}px, ${tgt.dy}px) scale(${tgt.k})` }], { duration: 300, easing: 'ease' });
    [shade, load].forEach((e) => sanim(e, [{ opacity: 0 }, { opacity: 1 }], { duration: 300, easing: 'ease' }));
    return;
  }
  const blur = Math.round(innerWidth * 0.005);
  const lead = artLayer ? T.swap * 0.6 : 0;
  // 1. the screens recede together
  ui.forEach((e) => {
    sanim(e, [{ transform: 'scale(1)' }, { transform: 'scale(.955)' }], { duration: T.recede, easing: RECEDE, composite: 'add' });
    sanim(e, [{ opacity: 1, filter: 'blur(0px)' }, { opacity: 0, filter: `blur(${blur}px)` }], { duration: T.recede, easing: RECEDE });
  });
  // 2. the backdrop (or the game's art, crossfaded in first) pushes in, then keeps drifting
  if (artLayer) sanim(artLayer, [{ opacity: 0 }, { opacity: 1 }], { duration: T.swap, easing: EASE });
  const pushFrames = [
    { offset: 0, transform: 'scale(1) translate3d(0, 0, 0)', easing: GLIDE },
    { offset: T.push / DRIFT, transform: 'scale(1.075) translate3d(-.5%, -.6%, 0)', easing: 'cubic-bezier(.3, 0, .6, 1)' },
    { offset: 1, transform: 'scale(1.15) translate3d(-1.6%, -1.2%, 0)' },
  ];
  s.anims.push(sanim(s.push, pushFrames, { duration: DRIFT, delay: lead, composite: artLayer ? 'replace' : 'add' }));
  // 3. light: a bloom, then one band sweeping over the art (and a faint one now and then while waiting)
  sanim(bloom, [{ opacity: 0 }, { opacity: 0.42, offset: 0.32 }, { opacity: 0.1 }], { duration: 1500, delay: lead + 60, easing: 'ease-out' });
  sanim(sweep, [{ opacity: 0, transform: `translate3d(-110%, 0, 0) rotate(14deg)` }, { opacity: 1, offset: 0.25 }, { opacity: 1, offset: 0.7 }, { opacity: 0, transform: `translate3d(${innerWidth * 1.15}px, 0, 0) rotate(14deg)` }],
    { duration: T.sweep, delay: lead + T.sweepAt, easing: SINK });
  s.anims.push(sanim(sweep, [{ opacity: 0, transform: `translate3d(-110%, 0, 0) rotate(14deg)` }, { opacity: 0.5, offset: 0.3 }, { opacity: 0.5, offset: 0.7 }, { opacity: 0, transform: `translate3d(${innerWidth * 1.15}px, 0, 0) rotate(14deg)` }],
    { duration: 2600, delay: lead + T.sweepAt + T.sweep + 4200, endDelay: 4800, iterations: Infinity, easing: SINK, fill: 'none' }));
  sanim(shade, [{ opacity: 0 }, { opacity: 1 }], { duration: 800, delay: lead + 120, easing: EASE });
  // 4. the logo lifts to the centre and grows, the glow comes up behind it and breathes
  if (src) {
    sanim(logo, [{ transform: 'translate(0, 0) scale(1)' }, { transform: `translate(${tgt.dx}px, ${tgt.dy}px) scale(${tgt.k})` }], { duration: T.logo, delay: lead + T.logoAt, easing: LIFT });
  } else {
    sanim(logo, [{ opacity: 0, transform: 'translate3d(0, 4%, 0) scale(.96)' }, { opacity: 1, transform: 'translate3d(0, 0, 0) scale(1)' }], { duration: T.logo, delay: lead + T.logoAt + 200, easing: GLIDE });
  }
  sanim(glow, [{ opacity: 0, transform: 'scale(.7)' }, { opacity: 0.55, transform: 'scale(1)' }], { duration: 900, delay: lead + T.logoAt + 450, easing: EASE });
  s.anims.push(sanim(glow, [{ opacity: 0.55 }, { opacity: 0.22 }], { duration: 2600, delay: lead + T.logoAt + 1350, iterations: Infinity, direction: 'alternate', easing: 'ease-in-out', fill: 'none' }));
  // 5. the loading light
  sanim(load, [{ opacity: 0 }, { opacity: 1 }], { duration: 600, delay: lead + T.loadAt, easing: EASE });
  // the game came first: nothing moves behind it (recover() plays them again)
  if (s.phase === 'play') s.anims.forEach((a) => a.pause());
}

/** The game is in front: fade to black, then let the game have the screen. */
async function toPlay(id) {
  const s = st;
  if (!s || s.id !== id || s.phase !== 'cover') return;
  s.phase = 'play';
  s.playedAt = Date.now();
  clearTimeout(s.hintTimer);
  if (s.hint) s.hint.classList.remove('on');   // a fast game can be here before the screen is built (openStage waits for the art)
  if (s.veil) {
    const d = reduced() ? 300 : T.black;
    const a = sanim(s.veil, [{ opacity: 0 }, { opacity: 1 }], { duration: d, easing: SINK });
    await Promise.race([a.finished.catch(() => {}), new Promise((r) => setTimeout(r, d + 120))]);
  }
  await api.stageHandoff().catch(() => {});
  if (st !== s) return;
  // behind the game now: everything stands still and the black stays; the return fades up from it
  s.anims.forEach((a) => { try { a.pause(); } catch { /* finished */ } });
  set({ stage: 'play' });
}

/** The handed-off window closed while the game still runs (a bootstrap or anti-cheat launcher made way for the game): the
 *  backend is on top again and the black fades back to the launch screen, which waits for the real game window. */
function recover(id) {
  const s = st;
  if (!s || s.id !== id || s.phase !== 'play') return;
  s.phase = 'cover';
  s.playedAt = 0;
  set({ stage: 'cover' });
  hideCursor();
  if (s.veil) sanim(s.veil, [{ opacity: 1 }, { opacity: 0 }], { duration: reduced() ? 300 : T.unveil, easing: EASE });
  s.anims.forEach((a) => { try { a.play(); } catch { /* finished */ } });
  clearTimeout(s.hintTimer);
  if (s.hint) s.hintTimer = setTimeout(() => s.hint.classList.add('on'), T.hintAfter);
}

/** A pre-launcher (the game's own Play window, or Steam's launch-arguments question) is above the launch screen
 *  (`kind` 'game' / 'steam') or has closed ('gone'). The screen stays a calm backdrop and says what to do.
 *  `store`: whose window it is when that is not the game's own store (EA's client for a game of Steam). */
function prelaunch(id, kind, store = null) {
  const s = st;
  if (!s || s.id !== id || s.phase !== 'cover') return;
  s.pre = kind === 'gone' ? null : kind;
  s.preOf = store;
  s.root.classList.toggle('pre', !!s.pre);
  if (s.paint) s.paint();
}

/** Back from the game, or the launch was left or given up: the mirror of the opening. */
async function back(id, reason) {
  const s = st;
  if (!s || s.id !== id || s.phase === 'return') return;
  const wasPlaying = s.phase === 'play';
  s.phase = 'return';
  hideCursor();
  s.closed = new Promise((r) => { s.resolve = r; });
  set({ stage: 'return' });
  clearTimeout(s.hintTimer);
  if (s.hint) s.hint.classList.remove('on');
  // the Play button says "Play" from the first frame back, 'closing' until the tracker's `stopped`
  const tile = (gameById(id) || { id }).id;   // the launch screen knows the copy that was started, the rest of the UI its tile
  if (reason === 'exit' && state.running[tile]) set({ running: { ...state.running, [tile]: 'closing' } });
  // the backend restores the window itself on its own 'back'; for ours it is done here first
  if (reason === 'cancel' || reason === 'fail') await api.stageEnd().catch(() => {});
  // the row may have been rebuilt while the game ran
  if (state.screen === 'home' && !state.overlay && state.focusId !== tile && gameById(tile)) set({ focusId: tile });
  const played = s.playedAt ? Math.round((Date.now() - s.playedAt) / 1000) : 0;
  let done = false;
  const finish = () => {
    if (done || st !== s) return;
    done = true;
    (s.ui || []).forEach((e) => e.getAnimations().forEach((a) => { if (a.id === 'stage') a.cancel(); }));
    if (s.push) s.push.getAnimations().forEach((a) => { if (a.id === 'stage') a.cancel(); });
    if (s.logoHome) s.logoHome.style.opacity = '';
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
  };
  s.finish = finish;
  if (!s.logo) { finish(); return; }
  // a resize from full screen to window lands within a frame or two
  await frame(); await frame();
  if (st !== s || done) return;
  // read where everything is now, then set the way home, all in this task so no frame shows a gap
  const ui = s.ui || [];
  const uiNow = ui.map((e) => freeze(e));
  const pushNow = s.push && s.push !== s.artLayer ? freeze(s.push, ['transform']) : null;
  const artNow = s.artLayer ? freeze(s.artLayer, ['transform', 'opacity']) : null;
  const logoNow = freeze(s.logo, ['transform', 'opacity']);
  const home = s.logoHome && s.logoHome.isConnected ? s.logoHome.getBoundingClientRect() : null;
  const calm = reduced() || typeof s.root.animate !== 'function';
  const d0 = wasPlaying ? (calm ? 300 : T.unveil * 0.7) : 0;
  const D = calm ? 300 : T.back;
  if (wasPlaying) sanim(s.veil, [{ opacity: 1 }, { opacity: 0 }], { duration: calm ? 300 : T.unveil, easing: EASE });
  else s.veil.getAnimations().forEach((a) => a.cancel());
  [s.load, s.shade, s.bloom, s.sweep, s.glow].forEach((e) => { const f = freeze(e, ['opacity']); sanim(e, [{ opacity: f.now.opacity }, { opacity: 0 }], { duration: 320, delay: d0, easing: EASE }); });
  // the logo flies home from where it is now, since the original's place may have moved
  const hx = home && s.logoHome ? home : null;
  let logoTo = { transform: 'translate(0, 0) scale(1)', opacity: hx ? 1 : 0 };
  if (calm) {
    // no flight: the copy fades in place
    logoTo = { transform: logoNow.now.transform, opacity: 0 };
    if (s.logoHome) s.logoHome.style.opacity = '';
  } else if (hx) {
    const L = parseFloat(s.logo.style.left), Tp = parseFloat(s.logo.style.top);
    const sw = parseFloat(s.logo.style.width) || hx.width, sh = parseFloat(s.logo.style.height) || hx.height;
    logoTo = { transform: `translate(${hx.left - L + (hx.width - sw) / 2}px, ${hx.top - Tp + (hx.height - sh) / 2}px) scale(${hx.width / sw})`, opacity: 1 };
  }
  sanim(s.logo, [{ transform: logoNow.now.transform, opacity: logoNow.now.opacity }, logoTo], { duration: calm ? 300 : D - 60, delay: d0 + (calm ? 0 : 80), easing: calm ? 'ease' : GLIDE });
  if (pushNow) sanim(s.push, [{ transform: pushNow.now.transform }, { transform: pushNow.base.transform }], { duration: calm ? 1 : D + 120, delay: d0, easing: GLIDE });
  if (artNow) sanim(s.artLayer, [{ transform: artNow.now.transform, opacity: artNow.now.opacity }, { transform: 'scale(1)', opacity: 0 }], { duration: calm ? 300 : D, delay: d0 + (calm ? 0 : D * 0.35), easing: EASE });
  let last = null;
  ui.forEach((e, i) => {
    const f = uiNow[i];
    last = sanim(e, [{ opacity: f.now.opacity, filter: f.now.filter === 'none' ? 'blur(0px)' : f.now.filter, transform: f.now.transform }, { opacity: f.base.opacity, filter: f.base.filter === 'none' ? 'blur(0px)' : f.base.filter, transform: f.base.transform }],
      { duration: calm ? 300 : D, delay: d0 + (calm ? 0 : 160), easing: calm ? 'ease' : GLIDE });
  });
  const total = d0 + (calm ? 300 : D + 180);
  if (last) { last.onfinish = finish; last.oncancel = finish; }
  setTimeout(finish, total + 120);   // a hidden page runs no frames
}

/** Leaves the launch screen now (Back, the hint, a failed start); the game keeps starting. */
export function leave(reason = 'cancel') {
  if (!st) return Promise.resolve();
  if (st.phase !== 'return') back(st.id, reason);
  return st && st.closed ? st.closed : Promise.resolve();
}

/** The way back after the user's own Back is only a picture: the next button ends it at once and does its work on the screen under it, a second
 *  Back only ends it. True: `cmd` is used up. After a game nothing is passed on, a last press meant for the game would start it again. */
export function endReturn(cmd) {
  if (!st || st.phase !== 'return' || !st.asked || !st.finish) return false;
  st.finish();
  return cmd === 'back';
}

/** Back leaves; every other key or pad button is swallowed so nothing navigates under the screen. */
export function stageCommand(cmd) {
  if (cmd === 'back' && st && st.phase === 'cover') { st.asked = true; leave(); }
  if (cmd === 'accept' && st && st.pre) api.stageShow().catch((e) => console.error(e));
  return true;
}

export function bindStage() {
  let focusTimer = 0;
  onStage(({ id, phase, reason, store }) => {
    if (phase === 'game') { prelaunch(id, 'gone'); toPlay(id); }
    else if (phase === 'launcher') prelaunch(id, reason, store);
    else if (phase === 'wake') { if (st && st.id === id) { st.wake = reason; if (st.paint) st.paint(); } }
    // the game's minimised window is being restored: no return over it
    else if (phase === 'front') clearTimeout(focusTimer);
    else if (phase === 'cover') { clearTimeout(focusTimer); recover(id); }
    else if (phase === 'back') { clearTimeout(focusTimer); back(id, reason || 'exit'); }
  });
  // The launcher was activated (the game closed, the user switched over, or a launcher window made way for the game).
  // The backend says which (`back` or `cover`); without its word the return starts anyway, unless the focus has gone again
  // (the launcher handed the foreground on to the game, see stage.rs `Front`).
  window.addEventListener('focus', () => {
    if (!st || st.phase !== 'play') return;
    const id = st.id;
    clearTimeout(focusTimer);
    focusTimer = setTimeout(() => { if (st && st.id === id && st.phase === 'play' && document.hasFocus()) back(id, 'focus'); }, 600);
  });
  // keys must not reach the screens under it (Enter would press Play, letters would open search)
  window.addEventListener('keydown', (e) => {
    const back = e.key === 'Escape' || e.key === 'Backspace';
    if (!st || (!back && !e.repeat && (endReturn(e.key), !st))) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    if (back && !e.repeat && !endReturn('back')) stageCommand('back');
    if ((e.key === 'Enter' || e.key === ' ') && !e.repeat) stageCommand('accept');
  }, true);
}
