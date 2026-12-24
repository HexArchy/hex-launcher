// The pictures Hex gives its own entry in Steam (crates/hex-app/src/steamentry.rs), drawn from docs/media/logo.svg on the dark room of the
// installer. Sizes are those of Valve's library assets. The results are committed; a build needs none of this.
//   node tools/steam-art.mjs [<folder for the result>]
// Every file carries the words "Hex Launcher artwork" near its start: that is how Hex later tells its own pictures from the user's.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { serve, launch } from './site/cdp.mjs';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const OUT = path.resolve(process.argv[2] || path.join(ROOT, 'crates/hex-app/steam'));
const MARK = 'Hex Launcher artwork';
const logo = fs.readFileSync(path.join(ROOT, 'docs/media/logo.svg'), 'utf8').replace(/^[\s\S]*?<svg[^>]*>|<\/svg>\s*$/g, '');

const HEX = 'M50 6 88 28V72L50 94 12 72V28z';
const mark = (x, y, s) => `<g transform="translate(${x - s / 2} ${y - s / 2}) scale(${s / 100})">${logo}</g>`;
const ring = (x, y, s, o) => `<path transform="translate(${x - s / 2} ${y - s / 2}) scale(${s / 100})" d="${HEX}" fill="url(#in)" fill-opacity="${o * 0.5}" stroke="url(#edge)" stroke-opacity="${o}" stroke-width="1.6" vector-effect="non-scaling-stroke"/>`;
const word = (x, y, size, anchor = 'middle') => `<text x="${x}" y="${y}" text-anchor="${anchor}" font-family="Segoe UI Variable Display, Segoe UI, sans-serif" font-size="${size}" font-weight="700" fill="#fff">hex</text>`;
/** The dark room: light in the middle of the shapes, large outlines of the logo around it. */
const room = (w, h, x, y, s) => `<defs>
<radialGradient id="glow" gradientUnits="userSpaceOnUse" cx="${x}" cy="${y}" r="${s * 2.6}"><stop offset="0" stop-color="#3a2f48"/><stop offset=".35" stop-color="#1d1a29"/><stop offset=".7" stop-color="#0e0e16"/><stop offset="1" stop-color="#07080b"/></radialGradient>
<linearGradient id="edge" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#cfc8dc"/><stop offset=".8" stop-color="#cfc8dc" stop-opacity="0"/></linearGradient>
<linearGradient id="in" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#8d86a6" stop-opacity=".16"/><stop offset="1" stop-color="#8d86a6" stop-opacity="0"/></linearGradient></defs>
<rect width="${w}" height="${h}" fill="url(#glow)"/>${[5.2, 3.6, 2.2].map((k, i) => ring(x, y, s * k, [0.14, 0.2, 0.3][i])).join('')}`;

const PICTURES = {
  // name: [width, height, drawing]
  'cover.jpg': [600, 900, room(600, 900, 300, 370, 290) + mark(300, 370, 290) + word(300, 700, 130)],
  'wide.jpg': [920, 430, room(920, 430, 265, 215, 210) + mark(265, 215, 210) + word(466, 262, 148, 'start')],
  'hero.jpg': [1920, 620, room(1920, 620, 1180, 300, 300) + mark(1180, 300, 300)],   // no text: Steam lays the logo over it
  'logo.png': [640, 240, mark(120, 120, 220) + word(262, 172, 168, 'start')],
  'icon.png': [256, 256, mark(128, 128, 250)],
};

const png = (b) => {   // a tEXt chunk right behind IHDR
  const body = Buffer.from('tEXtComment\0' + MARK, 'latin1'), len = Buffer.alloc(4), crc = Buffer.alloc(4);
  let c = ~0;
  for (const x of body) { c ^= x; for (let i = 0; i < 8; i++) c = c & 1 ? (c >>> 1) ^ 0xedb88320 : c >>> 1; }
  len.writeUInt32BE(body.length - 4); crc.writeUInt32BE(~c >>> 0);
  return Buffer.concat([b.subarray(0, 33), len, body, crc, b.subarray(33)]);
};
const jpg = (b) => {   // a comment right behind the start
  const len = Buffer.alloc(2); len.writeUInt16BE(MARK.length + 2);
  return Buffer.concat([b.subarray(0, 2), Buffer.from([0xff, 0xfe]), len, Buffer.from(MARK, 'latin1'), b.subarray(2)]);
};

const srv = await serve(path.join(ROOT, 'docs/media'), { port: 8976, base: '/' });
const b = await launch({ port: 8977, browser: 'edge', width: 1920, height: 900 });
fs.mkdirSync(OUT, { recursive: true });
try {
  await b.go('http://127.0.0.1:8976/logo.svg', 300);
  await b.go('about:blank', 200);
  await b.send('Emulation.setDefaultBackgroundColorOverride', { color: { r: 0, g: 0, b: 0, a: 0 } });
  for (const [name, [w, h, svg]] of Object.entries(PICTURES)) {
    await b.js(`document.body.style.margin = 0; document.body.innerHTML = ${JSON.stringify(`<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}" style="display:block">${svg}</svg>`)}; 0`);
    const jpeg = name.endsWith('.jpg');
    const r = await b.send('Page.captureScreenshot', { format: jpeg ? 'jpeg' : 'png', ...(jpeg ? { quality: 92 } : {}), clip: { x: 0, y: 0, width: w, height: h, scale: 1 } });
    const data = (jpeg ? jpg : png)(Buffer.from(r.result.data, 'base64'));
    fs.writeFileSync(path.join(OUT, name), data);
    console.log(name, `${w}x${h}`, Math.round(data.length / 1024) + ' KB');
  }
} finally { b.close(); srv.close(); setTimeout(() => process.exit(), 1200); }
