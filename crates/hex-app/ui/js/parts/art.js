// Image helpers: cover faces with a smart crop, hero choice, dominant colour, logo bounds.
// All computed from the pictures on a small canvas and cached in memory and localStorage.
import { h } from '../dom.js';
import { imgUrl } from '../ipc.js';
import { launcherGlyph, launcherMark } from './launchermark.js';
import { unitPx } from '../scale.js';
import { isEdited } from '../edits.js';

/** Pictures that are measured are asked for with this. */
export const CORS = location.protocol !== 'file:';   // file:// design previews cannot use CORS

const LS_KEY = 'hex.art.v4';
let store = {};
try { store = JSON.parse(localStorage.getItem(LS_KEY) || '{}'); localStorage.removeItem('hex.art.v3'); } catch { store = {}; }
/** What is known under `key`; the entries used last are kept longest. */
function known(key) {
  const v = store[key];
  if (v) { delete store[key]; store[key] = v; }
  return v;
}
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

/** A logo or wordmark instead of key art: mostly transparent, or nearly all pure black/white with next to no colour (same rule as hex-store `logo`). */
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
  // the sample is a smoothed 64 px copy, so thin lettering leaves mid-greys: slightly less strict than on the full picture
  return extreme / opaque >= 0.85 && colour / opaque <= 0.03;
}

/** One entry per picture and shape: the copies of other sizes say the same, one that was cut to the window does not. */
const artKey = (key, w, hh) => key.replace(/\?w=\d+(&h=\d+)?$/, '') + '@' + (w / hh).toFixed(1);

/** Dark version of the picture's dominant colour ("r g b" for rgb(var(--tint) / a)), plus column / row detail profiles. */
export function analyze(img, key) {
  const back = key.startsWith('h:');   // a background: also how bright it is where the texts stand
  const nw = img.naturalWidth, nh = img.naturalHeight;
  if (!nw || !nh) return null;
  key = artKey(key, nw, nh);
  const had = known(key);
  if (had) return had;
  const sc = 64 / Math.max(nw, nh);
  const w = Math.max(8, Math.round(nw * sc)), hh = Math.max(8, Math.round(nh * sc));
  let d;
  try { d = draw(img, w, hh); } catch { return null; }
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
  const norm = (a) => { const m = Math.max(...a) || 1; return a.map((v) => Math.round((v / m) * 35).toString(36)).join(''); };   // a character per value, 0 to z
  const out = { tint, p: [norm(cols), norm(rows)], sd: r2(sd), detail: r2(detail), logo, ...(back && { g: lightGrid(lum, w, hh) }) };
  remember(key, out);
  return out;
}

const GX = 12, GY = 8;
/** How light the picture is in 12 x 8 cells, one character (base 36) each: the lightest tenth of a cell counts, a text has to be read there too. */
export function lightGrid(lum, w, hh) {
  let out = '';
  for (let y = 0; y < GY; y++) for (let x = 0; x < GX; x++) {
    const v = [];
    const x0 = Math.min(w - 1, Math.floor((x * w) / GX)), y0 = Math.min(hh - 1, Math.floor((y * hh) / GY));
    for (let j = y0; j < Math.max(y0 + 1, Math.floor(((y + 1) * hh) / GY)); j++) for (let i = x0; i < Math.max(x0 + 1, Math.floor(((x + 1) * w) / GX)); i++) v.push(lum[j * w + i]);
    v.sort((a, b) => a - b);
    out += Math.min(35, Math.round((v[Math.floor(v.length * 0.9)] / 255) * 35)).toString(36);
  }
  return out;
}

/** The same cells of a picture or of the frame a clip shows, not kept: a gallery has thousands. null when it cannot be read. */
export function lightOf(pic) {
  const w = 48, hh = 32;
  try {
    const d = draw(pic, w, hh), lum = new Float32Array(w * hh);
    for (let i = 0; i < lum.length; i++) lum[i] = 0.2126 * d[i * 4] + 0.7152 * d[i * 4 + 1] + 0.0722 * d[i * 4 + 2];
    return lightGrid(lum, w, hh);
  } catch { return null; }
}

// Where Home and the game page write over the picture, in parts of the window, and how light (of 255) it may be there for 4.5:1: the grey labels at
// the bottom need it darker than the white titles on the left and at the top.
const TEXTS = { left: [0, 0.35, 0.5, 0.75, 100], bottom: [0, 0.68, 0.62, 1, 86], top: [0, 0, 1, 0.24, 112] };
const BRIGHT = 130;   // up to here the usual scrims do
/** How much more a bright picture is darkened behind the texts: { left, bottom, top }, 0 for any other. `view`: the part of it in the window, [x0, y0, x1, y1] from 0 to 1; `dim`: the picture is drawn that much darker; `texts`: the places of another screen. */
export function brightness(grid, view = [0, 0, 1, 1], dim = 1, texts = TEXTS) {
  const of = ([x0, y0, x1, y1, most]) => {
    const [a, b, c, d] = [view[0] + x0 * (view[2] - view[0]), view[1] + y0 * (view[3] - view[1]), view[0] + x1 * (view[2] - view[0]), view[1] + y1 * (view[3] - view[1])];
    const v = [];
    for (let y = 0; y < GY; y++) for (let x = 0; x < GX; x++) if ((x + 1) / GX > a + 1e-6 && x / GX < c - 1e-6 && (y + 1) / GY > b + 1e-6 && y / GY < d - 1e-6) v.push(parseInt(grid[y * GX + x], 36));
    if (!v.length) return 0;   // beside the picture
    v.sort((p, q) => p - q);
    const light = (v[Math.floor((v.length - 1) * 0.85)] / 35) * 255 * dim;
    return light > BRIGHT ? Math.max(0, r2(1 - most / light)) : 0;
  };
  return Object.fromEntries(Object.entries(texts).map(([k, at]) => [k, grid ? of(at) : 0]));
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
  const n = profile.length, at = [...profile].map((c) => parseInt(c, 36)), win = Math.max(1, Math.round(n * frac));
  let best = -1, bestS = -1;
  for (let s = 0; s + win <= n; s++) {
    let sum = 0;
    for (let i = s; i < s + win; i++) sum += at[i];
    const centre = s + win / 2, off = Math.abs(centre - n / 2) / (n / 2);
    sum *= 1 - 0.45 * off;
    if (sum > bestS) { bestS = sum; best = s; }
  }
  const room = n - win;
  return room > 0 ? Math.max(lo, Math.min(hi, Math.round((best / room) * 100))) : dflt;
}

/** Was the middle of `img` cut out for this window (hex-store images.rs cut_for)? `c`: the picture's entry in `heroes`. */
const isCut = (img, c) => !!c && c.width > 0 && c.height > 0 && img.naturalWidth / img.naturalHeight < (c.width / c.height) * 0.97;

/** How a picture fills the window: { x, y } is its object-position, `view` the part that is seen (for `brightness`), `origin` where it grows from.
 *  A wide one shows its most detailed part, but no more than 15 % off the middle; one that was cut has only that part left. A tall one keeps its top (heads). */
export function framing(img, a, c) {
  const ia = img.naturalWidth / img.naturalHeight, va = innerWidth / innerHeight, cut = isCut(img, c);
  const x = ia > va && a ? focusPos(a.p[0], va / ia, 50, cut ? 0 : 35, cut ? 100 : 65) : 50;
  const y = ia < va && a ? focusPos(a.p[1], ia / va, 30, 0, 22) : 40;
  const fx = Math.min(1, va / ia), fy = Math.min(1, ia / va), x0 = ((1 - fx) * x) / 100, y0 = ((1 - fy) * y) / 100;
  return { x, y, view: [x0, y0, x0 + fx, y0 + fy], origin: `${cut ? 35 + x * 0.3 : Math.max(30, Math.min(70, x))}% 45%` };
}
/** Places a loaded picture that fills the window; `c`: its entry in `heroes`. Returns what was measured (`a`, may be null) and the framing (`f`). */
export function frameHero(img, src, c) {
  const a = analyze(img, 'h:' + src), f = framing(img, a, c);
  img.style.objectPosition = `${f.x}% ${f.y}%`;
  return { a, f };
}
/** The entry in the game's art of the picture at the address `src`. */
export const heroEntry = (game, src) => ((game && game.heroes) || []).find((c) => fullSrc(c.path) === src);

/** Picks the art that needs the least enlargement for this window (device px). Key art beats screenshots while <= 2.5x. */
export function pickHero(game, vw = innerWidth * devicePixelRatio, vh = innerHeight * devicePixelRatio) {
  const list = (game.heroes && game.heroes.length ? game.heroes : (game.hero ? [{ path: game.hero, width: 0, height: 0, kind: 'hero' }] : []));
  if (!list.length) return null;
  const up = (c) => (c.width && c.height ? Math.max(vw / c.width, vh / c.height) : 1);
  let scored = list.map((c, i) => ({ c, i, up: up(c), shot: c.kind === 'screenshot', made: c.kind === 'upscaled' || c.kind === 'lanczos' }));
  // an upscaled copy (AI or Lanczos) looks smeared: the original wins while it needs at most 2.5x
  // (a 1920x620 Steam hero on a 1440p screen); the copy is only for art stretched further
  const orig = scored.filter((s) => !s.shot && !s.made);
  if (orig.length && Math.min(...orig.map((s) => s.up)) <= 2.5) scored = scored.filter((s) => !s.made);
  const good = scored.filter((s) => !s.shot && s.up <= 2.5);
  const pool = good.length ? good : scored;
  // below 1.3x the difference is not visible, so the backend's quality order decides
  pool.sort((a, b) => (Math.max(1.3, a.up) - Math.max(1.3, b.up)) || (a.i - b.i));
  return pool[0].c.path;
}

/** Other key art good enough to rotate as the backdrop: originals enlarged at most 1.6x, without the `pickHero` one,
 *  derived copies or screenshots. */
export function rotationArt(game, vw = innerWidth * devicePixelRatio, vh = innerHeight * devicePixelRatio) {
  const first = pickHero(game, vw, vh);
  return (game.heroes || [])
    .filter((c) => c.path !== first && c.width && c.height && !['screenshot', 'upscaled', 'lanczos'].includes(c.kind))
    .filter((c) => Math.max(vw / c.width, vh / c.height) <= 1.6 && c.width / c.height >= 1.3)
    .map((c) => c.path);
}

/** Device pixels for the heximg width hint, so the backend serves a copy that size instead of the original: `frac` of the window width. */
export const devW = (frac = 1) => Math.round(innerWidth * (window.devicePixelRatio || 1) * frac);
/** The address of a picture that fills the window. Whoever loads one ahead has to ask with the very same address. `w`, `h`: a window that is about to have that size. */
export const fullSrc = (path, w = innerWidth, h = innerHeight) => imgUrl(path, devW(w / innerWidth), Math.round(h * (window.devicePixelRatio || 1)));
/** The tiles of the Home rows are 452u wide, so their covers are asked for that much larger. */
export const ROW_TILE = 1.5;
/** Device pixels of a tile face (241u wide) with headroom for the focus zoom; `k` times that for art cropped to fit. */
export const tileW = (k = 1) => Math.round(241 * unitPx() * (window.devicePixelRatio || 1) * 1.25 * k);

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

const HELD_MOST = 3;       // window-sized: 8 MB each at 1080p, 15 at 1440p
const held = new Map();    // address -> its picture on the way, decoded and measured
/** Loads a backdrop ahead of time (parts/nextup.js). */
export function holdHero(src) {
  if (held.has(src)) return held.get(src);
  const p = loadImg(src).then(async (img) => { await img.decode?.().catch(() => {}); analyze(img, 'h:' + src); return img; });
  p.catch(() => { if (held.get(src) === p) held.delete(src); });
  held.set(src, p);
  while (held.size > HELD_MOST) held.delete(held.keys().next().value);
  return p.catch(() => null);
}
/** The picture at `src`: the one that was held, else loaded now. It belongs to the caller from then on. */
export function takeHero(src) {
  const p = held.get(src);
  held.delete(src);
  return p || loadImg(src);
}
export const releaseHeroes = () => held.clear();

// Steam logos are 1280x720 canvases with transparent margins: this finds the box of the visible part.
const logoCache = new Map();
/** Drawn for a light page (Cult of the Lamb: black with red signs): on the dark pictures of Hex nobody could read it. `d`: its pixels. */
export function darkLogo(d) {
  let seen = 0, dark = 0, bright = 0;
  for (let i = 0; i < d.length; i += 4) {
    if (d[i + 3] < 128) continue;
    const l = 0.299 * d[i] + 0.587 * d[i + 1] + 0.114 * d[i + 2];
    seen++;
    if (l < 60) dark++; else if (l > 150) bright++;
  }
  return seen > 0 && dark / seen > 0.6 && bright / seen < 0.08;
}
/** What was measured holds only for a picture of that size: a sharper one may have come under the same address. */
export const logoFits = (box, img) => !!box && box.nw === img.naturalWidth && box.nh === img.naturalHeight && 'dark' in box;
export async function logoInfo(path) {
  const src = imgUrl(path);
  if (!src) return null;
  if (logoCache.has(src)) return logoCache.get(src);
  const p = (async () => {
    const img = await loadImg(src);
    const key = 'logo:' + src;
    let box = known(key);
    if (!logoFits(box, img)) {
      let dark = false;
      box = { x: 0, y: 0, w: img.naturalWidth, h: img.naturalHeight };
      try {
        const sc = Math.min(1, 320 / Math.max(img.naturalWidth, img.naturalHeight));
        const w = Math.max(1, Math.round(img.naturalWidth * sc)), hh = Math.max(1, Math.round(img.naturalHeight * sc)), kx = img.naturalWidth / w, ky = img.naturalHeight / hh;
        const d = draw(img, w, hh);
        dark = darkLogo(d);
        let x0 = w, y0 = hh, x1 = -1, y1 = -1;
        for (let y = 0; y < hh; y++) for (let x = 0; x < w; x++) {
          if (d[(y * w + x) * 4 + 3] > 24) { if (x < x0) x0 = x; if (x > x1) x1 = x; if (y < y0) y0 = y; if (y > y1) y1 = y; }
        }
        if (x1 >= x0 && y1 >= y0) {   // read on a small copy, so with one of its pixels to spare on every side
          if (sc < 1) { x0 = Math.max(0, x0 - 1); y0 = Math.max(0, y0 - 1); x1 = Math.min(w - 1, x1 + 1); y1 = Math.min(hh - 1, y1 + 1); }
          box = { x: Math.round(x0 * kx), y: Math.round(y0 * ky), w: Math.round((x1 - x0 + 1) * kx), h: Math.round((y1 - y0 + 1) * ky) };
        }
      } catch { /* tainted canvas: show the whole picture */ }
      Object.assign(box, { nw: img.naturalWidth, nh: img.naturalHeight, dark });
      remember(key, box);
    }
    return { src, nw: img.naturalWidth, nh: img.naturalHeight, box };
  })().catch(() => { if (logoCache.get(src) === p) logoCache.delete(src); return null; });   // a failure may be temporary: retry later
  logoCache.set(src, p);
  return p;
}

/** A tile without a picture: the title; a group tile (Minecraft) and a Minecraft instance also carry the logo of their family. */
function placeholder(title, game) {
  const glyph = !game ? null : game.source === 'thirdparty' ? launcherGlyph(game.id.slice('thirdparty:'.length), 'ph-glyph') : game.source === 'prism' ? launcherGlyph('prism', 'ph-glyph') : null;
  return h('span', { class: 'ph' + (glyph ? ' has-glyph' : ''), dataset: { i: ([...String(title || '').trim()][0] || '').toUpperCase() } }, glyph, h('span', null, title));
}

/** Art candidates of a game for a tile, best first. Art of another shape is cropped to fit rather than shown as a text tile. */
function candidates(game, square, wide, k = 1) {
  if (!game) return [];
  const sq = game.square ? { src: imgUrl(game.square, tileW(k)), kind: 'square' } : null;
  const cv = game.cover ? { src: imgUrl(game.cover, tileW(k)), kind: 'cover' } : null;
  const hp = game.hero || (game.heroes && game.heroes[0] && game.heroes[0].path) || null;
  const hr = hp ? { src: imgUrl(hp, tileW(3)), kind: 'hero' } : null;
  // a wide card: a tall cover would lose its lettering there
  if (wide) return [hr, sq, cv].filter((c) => c && c.src);
  // a square home tile prefers the square art; the library prefers the cover
  return (square ? [sq, cv, hr] : [cv, sq, hr]).filter((c) => c && c.src);
}

/** Fills `face` with the square art (`square`), the wide art (`wide`) or the cover of `game`, or the placeholder. The crop keeps the most detailed part of a tall cover in view. */
export function fillFace(face, game, { lazy = true, square = false, wide = false, ratio = 0, k = 1 } = {}) {
  face.textContent = '';
  const list = candidates(game, square, wide, k);
  let there = false;   // decoded before: shown in the same frame, no fade
  const shown = (img) => { if (!there && !face.closest('.quick')) img.classList.add('fade-in'); };   // .quick: the focus is held through the tiles (views/grid.js)
  const next = (i) => {
    face.classList.remove('fit');
    for (const el of [...face.children]) if (el.matches('img, .fit-bg, .ph')) el.remove();   // the caller's ring and marks stay
    if (i >= list.length) { face.prepend(placeholder(game ? game.title : '', game)); return; }
    const { src, kind } = list[i];
    const own = kind === 'square' && square;   // final as is: no crop analysis or bars
    const img = h('img', { alt: '', draggable: 'false', decoding: 'async', loading: lazy ? 'lazy' : 'eager', crossorigin: CORS ? 'anonymous' : null });
    img.addEventListener('error', () => next(i + 1), { once: true });
    img.addEventListener('load', () => {
      if (own) { shown(img); return; }
      const ar = img.naturalWidth / img.naturalHeight;
      const box = ratio ? null : face.getBoundingClientRect();   // measuring makes the browser lay the page out once per picture
      const boxAr = ratio || (box.height > 0 ? box.width / box.height : 1);
      const crop = kind !== 'cover' || ar < 0.95 || boxAr < 0.9;
      if (kind === 'cover' && boxAr < 0.9 && ar > boxAr * 1.6) {
        // only a wide Steam header in a portrait tile is shown whole over its blurred copy; blurred side bars
        // look broken in a square tile, so a portrait cover there is cropped instead
        face.classList.add('fit');
        const bg = h('img', { class: 'fit-bg', alt: '', draggable: 'false', 'aria-hidden': 'true', crossorigin: CORS ? 'anonymous' : null });
        bg.src = src;
        face.insertBefore(bg, img);
      } else if (crop && Math.abs(ar - boxAr) > 0.02) {
        // crop around the most detailed part (the logo)
        const a = analyze(img, 'c:' + src);
        if (ar < boxAr) img.style.objectPosition = `50% ${a ? focusPos(a.p[1], ar / boxAr, 30) : 30}%`;
        else img.style.objectPosition = `${a ? focusPos(a.p[0], boxAr / ar, 50) : 50}% ${kind === 'cover' ? 0 : 50}%`;
      }
      // a cover that says nothing (blank, or a lone glyph on flat colour) falls through to the next candidate
      const a = img.naturalWidth >= 24 ? analyze(img, 'c:' + src) : null;
      if (isEdited(game, 'cover') && kind === 'cover') { shown(img); return; }   // the user chose it: shown as it is
      if (img.naturalWidth < 24 || (a && a.sd < 9 && a.detail < 0.02)) { next(i + 1); return; }
      shown(img);
    }, { once: true });
    img.src = src;
    there = img.complete && img.naturalWidth > 0;
    face.prepend(img);
  };
  next(0);
  return face;
}

/** The small picture before a game's name in a list: its icon, else its tile art, else the mark of its store. `id`: of a game that may have left the library. */
export function gameIcon(g, id = '') {
  const p = g && (g.icon || g.square || g.cover), el = h('span', { class: 'gicon' + (g && g.icon ? '' : ' art'), 'aria-hidden': 'true' });
  const mark = () => el.replaceChildren(launcherMark(g ? g.addon ? 'addon' : g.source : String(id).split(':')[0]));
  if (p) { const img = h('img', { alt: '', draggable: 'false', decoding: 'async', loading: 'lazy', src: imgUrl(p, 96) }); img.onerror = mark; el.append(img); } else mark();
  return el;
}

/** The same picture for a row of a list (parts/rows.js); the mark of the store stands there when there is none or it does not load. */
export function gameThumb(g) {
  const p = g.square || g.icon || g.cover;
  return { lead: g.addon ? 'addon' : g.source, ...(p ? { thumb: imgUrl(p, 160), shape: 'game' } : {}) };
}

/** The first picture a tile of `game` would load, so it can be warmed up ahead of time. */
export function tileSrc(game, square = false, k = 1) {
  const c = candidates(game, square, false, k)[0];
  return c ? c.src : null;
}
/** The window-sized hero url `background.js` asks for, or null. */
export function heroSrc(game) {
  const p = game ? pickHero(game) : null;
  return p ? fullSrc(p) : null;
}
