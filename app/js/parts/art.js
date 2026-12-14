// Image helpers: cover faces with a smart crop, hero choice for the window, dominant colour, logo bounds.
// Everything is computed from the pictures themselves (small canvas), cached in memory and localStorage. No per-game tables.
import { h } from '../dom.js';
import { imgUrl } from '../ipc.js';
import { launcherGlyph } from './launchermark.js';
import { unitPx } from '../scale.js';

const CORS = location.protocol !== 'file:';   // design-time file:// previews cannot use CORS

// ---------------------------------------------------------------- analysis cache
const LS_KEY = 'hex.art.v3';
let store = {};
try { store = JSON.parse(localStorage.getItem(LS_KEY) || '{}'); } catch { store = {}; }
let saveT = 0;
function remember(key, v) {
  store[key] = v;
  clearTimeout(saveT);
  saveT = setTimeout(() => {
    const keys = Object.keys(store);
    if (keys.length > 1500) for (const k of keys.slice(0, keys.length - 1200)) delete store[k];
    try { localStorage.setItem(LS_KEY, JSON.stringify(store)); } catch { /* quota */ }
  }, 800);
}

let canvas, ctx;
function draw(img, w, h2) {
  if (!canvas) { canvas = document.createElement('canvas'); }
  canvas.width = w; canvas.height = h2;
  ctx = canvas.getContext('2d', { willReadFrequently: true });
  ctx.clearRect(0, 0, w, h2);
  ctx.drawImage(img, 0, 0, w, h2);
  return ctx.getImageData(0, 0, w, h2).data;
}

const r2 = (v) => Math.round(v * 100) / 100;

/** Dark version of the picture's dominant colour ("r g b" for rgb(var(--tint) / a)), plus column / row detail profiles. */
/** A logo / wordmark instead of key art: mostly transparent, or nearly all pure black/white with next to no colour (same rule as hex-store `logo`). */
export function looksLikeLogo(d, n) {
  let clear = 0, extreme = 0, colour = 0;
  for (let i = 0; i < n; i++) {
    const r = d[i * 4], g = d[i * 4 + 1], b = d[i * 4 + 2], a = d[i * 4 + 3];
    if (a < 32) { clear++; continue; }
    const mx = Math.max(r, g, b), mn = Math.min(r, g, b);
    if (mn >= 235 || mx <= 24) extreme++;
    if (mx - mn >= 40) colour++;
  }
  if (clear / n >= 0.4) return true;
  const opaque = Math.max(1, n - clear);
  // the sample is a smoothed 64 px copy, so thin lettering leaves some mid-greys: a little less strict than on the full picture
  return extreme / opaque >= 0.85 && colour / opaque <= 0.03;
}

export function analyze(img, key) {
  if (store[key] && store[key].p && 'logo' in store[key]) return store[key];   // entries from before the logo guard are judged again
  const nw = img.naturalWidth, nh = img.naturalHeight;
  if (!nw || !nh) return null;
  const sc = 64 / Math.max(nw, nh);
  const w = Math.max(8, Math.round(nw * sc)), hh = Math.max(8, Math.round(nh * sc));
  let d;
  try { d = draw(img, w, hh); } catch { return null; }   // tainted canvas
  const lum = new Float32Array(w * hh);
  let rs = 0, gs = 0, bs = 0, ws = 0;
  for (let i = 0; i < w * hh; i++) {
    const r = d[i * 4], g = d[i * 4 + 1], b = d[i * 4 + 2];
    lum[i] = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    const mx = Math.max(r, g, b), mn = Math.min(r, g, b);
    const sat = mx ? (mx - mn) / mx : 0;
    const wt = 0.1 + sat * sat * 2 + (mx > 40 && mx < 215 ? 0.3 : 0);
    rs += r * wt; gs += g * wt; bs += b * wt; ws += wt;
  }
  const logo = looksLikeLogo(d, w * hh);
  const [hue, sat] = rgb2hs(rs / ws, gs / ws, bs / ws);
  const tint = hsl2rgb(hue, Math.min(0.5, sat * 0.85), 0.07).map(Math.round).join(' ');
  const cols = new Array(w).fill(0), rows = new Array(hh).fill(0);
  for (let y = 1; y < hh; y++) for (let x = 1; x < w; x++) {
    const i = y * w + x;
    const e = Math.abs(lum[i] - lum[i - 1]) + Math.abs(lum[i] - lum[i - w]);
    cols[x] += e; rows[y] += e;
  }
  let mean = 0;
  for (let i = 0; i < lum.length; i++) mean += lum[i];
  mean /= lum.length;
  let vr = 0;
  for (let i = 0; i < lum.length; i++) vr += (lum[i] - mean) ** 2;
  const sd = Math.sqrt(vr / lum.length);
  let strong = 0;
  for (let y = 1; y < hh; y++) for (let x = 1; x < w; x++) { const i = y * w + x; if (Math.abs(lum[i] - lum[i - 1]) + Math.abs(lum[i] - lum[i - w]) > 24) strong++; }
  const detail = strong / (w * hh);
  const norm = (a) => { const m = Math.max(...a) || 1; return a.map((v) => r2(v / m)); };
  const out = { tint, p: [norm(cols), norm(rows)], sd: r2(sd), detail: r2(detail), logo };
  remember(key, out);
  return out;
}

function rgb2hs(r, g, b) {
  r /= 255; g /= 255; b /= 255;
  const mx = Math.max(r, g, b), mn = Math.min(r, g, b), l = (mx + mn) / 2, d = mx - mn;
  if (!d) return [0, 0];
  const s = d / (1 - Math.abs(2 * l - 1));
  let hh = mx === r ? ((g - b) / d) % 6 : mx === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return [(hh * 60 + 360) % 360, s];
}
function hsl2rgb(hh, s, l) {
  const c = (1 - Math.abs(2 * l - 1)) * s, x = c * (1 - Math.abs(((hh / 60) % 2) - 1)), m = l - c / 2;
  const [r, g, b] = hh < 60 ? [c, x, 0] : hh < 120 ? [x, c, 0] : hh < 180 ? [0, c, x] : hh < 240 ? [0, x, c] : hh < 300 ? [x, 0, c] : [c, 0, x];
  return [(r + m) * 255, (g + m) * 255, (b + m) * 255];
}

/** Position (0..100) of a window covering `frac` of the axis, over the most detailed part, biased to the centre. */
export function focusPos(profile, frac, dflt = 50, lo = 0, hi = 100) {
  if (!profile || frac >= 0.98) return dflt;
  const n = profile.length, win = Math.max(1, Math.round(n * frac));
  let best = -1, bestS = -1;
  for (let s = 0; s + win <= n; s++) {
    let sum = 0;
    for (let i = s; i < s + win; i++) sum += profile[i];
    const centre = s + win / 2, off = Math.abs(centre - n / 2) / (n / 2);
    sum *= 1 - 0.45 * off;
    if (sum > bestS) { bestS = sum; best = s; }
  }
  const room = n - win;
  return room > 0 ? Math.max(lo, Math.min(hi, Math.round((best / room) * 100))) : dflt;
}

// ---------------------------------------------------------------- hero choice
/** Pick the art that needs the least enlargement for this window (device px). Key art beats screenshots while <= 2.5x. */
export function pickHero(game, vw = innerWidth * devicePixelRatio, vh = innerHeight * devicePixelRatio) {
  const list = (game.heroes && game.heroes.length ? game.heroes : (game.hero ? [{ path: game.hero, width: 0, height: 0, kind: 'hero' }] : []));
  if (!list.length) return null;
  const up = (c) => (c.width && c.height ? Math.max(vw / c.width, vh / c.height) : 1);
  let scored = list.map((c, i) => ({ c, i, up: up(c), shot: c.kind === 'screenshot', made: c.kind === 'upscaled' || c.kind === 'lanczos' }));
  // an upscaled copy (AI or Lanczos) looks smeared, painterly on photo-like art: the original wins while it needs
  // at most 2.5x (a 1920x620 Steam hero on a 1440p screen); the copy is only for art stretched further
  const orig = scored.filter((s) => !s.shot && !s.made);
  if (orig.length && Math.min(...orig.map((s) => s.up)) <= 2.5) scored = scored.filter((s) => !s.made);
  const good = scored.filter((s) => !s.shot && s.up <= 2.5);
  const pool = good.length ? good : scored;
  // below 1.3x the difference is not visible: then the original order (quality ranking of the backend) decides
  pool.sort((a, b) => (Math.max(1.3, a.up) - Math.max(1.3, b.up)) || (a.i - b.i));
  return pool[0].c.path;
}

/** Other key art of a game good enough to rotate as its backdrop (original pictures, at most 1.6x enlarged for this window),
 *  excluding the one `pickHero` shows. Derived copies (AI / smooth enlargements) and screenshots are not part of it. */
export function rotationArt(game, vw = innerWidth * devicePixelRatio, vh = innerHeight * devicePixelRatio) {
  const first = pickHero(game, vw, vh);
  return (game.heroes || [])
    .filter((c) => c.path !== first && c.width && c.height && !['screenshot', 'upscaled', 'lanczos'].includes(c.kind))
    .filter((c) => Math.max(vw / c.width, vh / c.height) <= 1.6 && c.width / c.height >= 1.3)
    .map((c) => c.path);
}

/** Device pixels for the heximg width hint (the backend serves a copy that size, not the 3-5 megapixel original): `frac` of the window width. */
export const devW = (frac = 1) => Math.round(innerWidth * (window.devicePixelRatio || 1) * frac);
/** Device pixels of a library / home tile face (241u wide) with headroom for the focus zoom; `k` times that for art that is cropped to fit. */
export const tileW = (k = 1) => Math.round(241 * unitPx() * (window.devicePixelRatio || 1) * 1.25 * k);

// ---------------------------------------------------------------- loading
export function loadImg(src) {
  return new Promise((res, rej) => {
    const img = new Image();
    if (CORS) img.crossOrigin = 'anonymous';
    img.decoding = 'async';
    img.onload = () => res(img);
    img.onerror = () => rej(new Error('image'));
    img.src = src;
  });
}

// ---------------------------------------------------------------- logo bounds (Steam logos are 1280x720 canvases with transparent margins)
const logoCache = new Map();
export async function logoInfo(path) {
  const src = imgUrl(path);
  if (!src) return null;
  if (logoCache.has(src)) return logoCache.get(src);
  const p = (async () => {
    const img = await loadImg(src);
    const key = 'logo:' + src;
    let box = store[key];
    if (!box) {
      box = { x: 0, y: 0, w: img.naturalWidth, h: img.naturalHeight };
      try {
        const w = img.naturalWidth, hh = img.naturalHeight;
        const d = draw(img, w, hh);
        let x0 = w, y0 = hh, x1 = -1, y1 = -1;
        for (let y = 0; y < hh; y++) for (let x = 0; x < w; x++) {
          if (d[(y * w + x) * 4 + 3] > 24) { if (x < x0) x0 = x; if (x > x1) x1 = x; if (y < y0) y0 = y; if (y > y1) y1 = y; }
        }
        if (x1 >= x0 && y1 >= y0) box = { x: x0, y: y0, w: x1 - x0 + 1, h: y1 - y0 + 1 };
      } catch { /* tainted: show the whole picture */ }
      box.nw = img.naturalWidth; box.nh = img.naturalHeight;
      remember(key, box);
    }
    return { src, nw: img.naturalWidth, nh: img.naturalHeight, box };
  })().catch(() => { if (logoCache.get(src) === p) logoCache.delete(src); return null; });   // a passing failure is tried again later
  logoCache.set(src, p);
  return p;
}

// ---------------------------------------------------------------- tiles
/** A tile without a picture: the title; a group tile (Minecraft) also carries the logo of its family. */
function placeholder(title, game) {
  const glyph = game && game.source === 'thirdparty' ? launcherGlyph(game.id.slice('thirdparty:'.length), 'ph-glyph') : null;
  return h('span', { class: 'ph' + (glyph ? ' has-glyph' : '') }, glyph, h('span', null, title));
}

/** Art candidates of a game for a tile, best first. A wide hero (or any art that is not the tile's own shape) is composed by cropping, never shown as a text tile. */
function candidates(game, square) {
  if (!game) return [];
  const sq = game.square ? { src: imgUrl(game.square, tileW()), kind: 'square' } : null;
  const cv = game.cover ? { src: imgUrl(game.cover, tileW()), kind: 'cover' } : null;
  const hp = game.hero || (game.heroes && game.heroes[0] && game.heroes[0].path) || null;
  const hr = hp ? { src: imgUrl(hp, tileW(3)), kind: 'hero' } : null;
  // a home tile (square) uses the square art (key art with the logo); the library keeps the cover, then the square art, then the hero
  return (square ? [sq, cv, hr] : [cv, sq, hr]).filter((c) => c && c.src);
}

/** Fill `face` with the square art (`square`) or the cover of `game` (or the placeholder). The crop keeps the most detailed part (logo) of a tall cover in view. */
export function fillFace(face, game, { lazy = true, square = false } = {}) {
  face.textContent = '';
  const list = candidates(game, square);
  const next = (i) => {
    face.classList.remove('fit');
    for (const el of [...face.children]) if (el.matches('img, .fit-bg, .cap, .ph')) el.remove();   // only the art: the caller's ring, source mark and download icon stay
    if (i >= list.length) { face.prepend(placeholder(game ? game.title : '', game)); return; }
    const { src, kind } = list[i];
    const own = kind === 'square' && square;   // square art in a square tile is final: no crop analysis, no caption, no bars
    const img = h('img', { alt: '', draggable: 'false', decoding: 'async', loading: lazy ? 'lazy' : 'eager', crossorigin: CORS ? 'anonymous' : null });
    img.addEventListener('error', () => next(i + 1), { once: true });
    img.addEventListener('load', () => {
      if (own) { img.classList.add('fade-in'); return; }
      const ar = img.naturalWidth / img.naturalHeight;
      const box = face.getBoundingClientRect();
      const boxAr = box.height > 0 ? box.width / box.height : 1;
      const crop = kind !== 'cover' || ar < 0.95 || boxAr < 0.9;   // composed from other art: always fill the tile
      if (kind === 'cover' && boxAr < 0.9 && ar > boxAr * 1.6) {
        // only a wide Steam header in a portrait library tile is shown whole over its blurred copy; a portrait cover in a
        // square home tile is cropped around its most detailed part (logo) instead: blurred side bars look broken
        face.classList.add('fit');
        const bg = h('img', { class: 'fit-bg', alt: '', draggable: 'false', 'aria-hidden': 'true' });
        bg.src = src;
        face.insertBefore(bg, img);
      } else if (crop && Math.abs(ar - boxAr) > 0.02) {
        // crop around the most detailed part (the logo): the window is the part of the picture the tile really shows
        const a = analyze(img, 'c:' + src);
        if (ar < boxAr) img.style.objectPosition = `50% ${a ? focusPos(a.p[1], ar / boxAr, 30) : 30}%`;
        else img.style.objectPosition = `${a ? focusPos(a.p[0], boxAr / ar, 50) : 50}% ${kind === 'cover' ? 0 : 50}%`;
      }
      // a cover that says nothing (blank, or a lone glyph on flat colour) must not hide which game this is
      const a = img.naturalWidth >= 24 ? analyze(img, 'c:' + src) : null;
      if (img.naturalWidth < 24 || (a && a.sd < 9 && a.detail < 0.02)) { next(i + 1); return; }
      if (a && a.detail < 0.06) face.append(h('span', { class: 'cap' }, game.title));
      img.classList.add('fade-in');
    }, { once: true });
    img.src = src;
    face.prepend(img);   // under the caller's ring and marks
  };
  next(0);
  return face;
}

export const faceEl = (game, cls = 'face') => fillFace(h('span', { class: cls }), game);

/** The first picture a tile of `game` would load (what the warm-up fetches ahead of time): the same candidate list `fillFace` walks. */
export function tileSrc(game, square = false) {
  const c = candidates(game, square)[0];
  return c ? c.src : null;
}
/** The window-sized hero url `background.js` asks for (null when the game has none). */
export function heroSrc(game) {
  const p = game ? pickHero(game) : null;
  return p ? imgUrl(p, devW()) : null;
}
