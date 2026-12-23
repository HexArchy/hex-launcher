// The picture to keep at the end of "Your year in games": drawn here on a canvas from what is on the screen anyway, never sent anywhere.
// With the names of games hidden their art goes too (it would tell the name); a few of its colours stay as a soft backdrop.
import { analyze, focusPos } from './art.js';

export const SHAPES = { tall: [1080, 1350], wide: [1920, 1080] };

const FONT = '"Segoe UI Variable Display", "Segoe UI", system-ui, -apple-system, "SF Pro Display", Cantarell, "Noto Sans", sans-serif';
const font = (px, weight) => `${weight} ${px}px ${FONT}`;

/** Fills the box with the picture, cropped around its most detailed part. */
function cover(c, img, w, h, src) {
  const k = Math.max(w / img.naturalWidth, h / img.naturalHeight), dw = img.naturalWidth * k, dh = img.naturalHeight * k;
  const a = src ? analyze(img, 'c:' + src) : null;
  const x = a && dw > w * 1.02 ? focusPos(a.p[0], w / dw, 50) / 100 : 0.5;
  c.drawImage(img, (w - dw) * x, (h - dh) * 0.35, dw, dh);
}

/** The colours of the picture without anything recognisable: a dozen points blown up. (`ctx.filter` does not exist in WebKit.) */
function haze(c, img, w, h) {
  let from = img, fw = img.naturalWidth, fh = img.naturalHeight;
  for (const n of [32, 5]) {   // in steps: one big step would pick single points
    const s = document.createElement('canvas');
    s.width = n; s.height = Math.max(3, Math.round(n * h / w));
    const x = s.getContext('2d');
    x.imageSmoothingQuality = 'high';
    x.drawImage(from, 0, 0, fw, fh, 0, 0, s.width, s.height);
    from = s; fw = s.width; fh = s.height;
  }
  c.imageSmoothingQuality = 'high';
  c.drawImage(from, 0.5, 0.5, fw - 1, fh - 1, 0, 0, w, h);
}

/** Lines of at most `width`, at most `most` of them, the last one shortened. */
export function wrap(measure, text, width, most) {
  const lines = [];
  let line = '';
  for (const word of String(text).split(/\s+/).filter(Boolean)) {
    const next = line ? line + ' ' + word : word;
    if (!line || measure(next) <= width) line = next;
    else { lines.push(line); line = word; }
  }
  if (line) lines.push(line);
  const out = lines.slice(0, most);
  const cut = lines.length > most;
  return out.map((l, i) => {
    let s = cut && i === most - 1 ? l + '…' : l;
    while (s.length > 2 && measure(s) > width) s = s.replace(/.…?$/u, '').trimEnd() + '…';
    return s;
  });
}

/**
 * `card`: { over, title, big, unit, facts, label, game, foot }, every text ready; an empty one is left out.
 * `art`: { img, src } or null.
 */
export function drawCard(shape, card, art) {
  const [w, h] = SHAPES[shape], wide = shape === 'wide';
  const canvas = document.createElement('canvas');
  canvas.width = w; canvas.height = h;
  const c = canvas.getContext('2d');
  c.fillStyle = '#11151c';
  c.fillRect(0, 0, w, h);
  if (art) { if (card.game) cover(c, art.img, w, h, art.src); else haze(c, art.img, w, h); }
  const shade = (g, stops) => { for (const [at, a] of stops) g.addColorStop(at, `rgba(6,8,13,${a})`); c.fillStyle = g; c.fillRect(0, 0, w, h); };
  shade(c.createLinearGradient(0, 0, 0, h), wide ? [[0, .5], [.3, .16], [.6, .3], [1, .78]] : [[0, .62], [.24, .2], [.42, .22], [.62, .74], [1, .95]]);
  if (wide) shade(c.createLinearGradient(0, 0, w, 0), [[0, .86], [.4, .6], [.75, .08], [1, 0]]);

  const x = wide ? 110 : 84, room = wide ? w * 0.6 : w - x * 2;
  c.textBaseline = 'alphabetic';
  const put = (text, y, px, weight, alpha = 1, at = x) => { c.font = font(px, weight); c.fillStyle = `rgba(255,255,255,${alpha})`; c.fillText(text, at, y); return c.measureText(text).width; };
  const fit = (text, px, weight, width) => { let p = px; for (c.font = font(p, weight); p > 40 && c.measureText(text).width > width; c.font = font(p, weight)) p -= 4; return p; };

  put(card.over, wide ? 150 : 140, wide ? 40 : 42, 500, .92);
  put(card.title, wide ? 270 : 262, fit(card.title, wide ? 124 : 128, 300, room), 300);

  // from the bottom edge up, so a missing fact leaves no hole
  let y = h - (wide ? 84 : 84);
  if (card.foot) { put(card.foot, y, 28, 400, .78); y -= wide ? 84 : 92; }
  if (card.game) {
    const px = 68;
    c.font = font(px, 600);
    const lines = wrap((s) => c.measureText(s).width, card.game, room, 2);
    for (const l of lines.reverse()) { put(l, y, px, 600); y -= px * 1.16; }
    y -= 2;
    put(card.label, y, 34, 400, .84);
    y -= wide ? 88 : 96;
  }
  if (card.facts) { put(card.facts, y, fit(card.facts, 40, 400, room), 400, .92); y -= wide ? 74 : 82; }
  if (card.big) {
    const px = fit(card.big, wide ? 230 : 250, 300, room * 0.62);
    const n = put(card.big, y, px, 300);
    put(card.unit, y, fit(card.unit, 64, 400, room - n - 24), 400, .95, x + n + 24);
  }
  return canvas;
}

/** The picture as base64 PNG. */
export const pngOf = (canvas) => new Promise((res, rej) => {
  canvas.toBlob((b) => {
    if (!b) { rej(new Error('no picture')); return; }
    const r = new FileReader();
    r.onload = () => res(String(r.result).split(',')[1]);
    r.onerror = () => rej(r.error);
    r.readAsDataURL(b);
  }, 'image/png');
});
